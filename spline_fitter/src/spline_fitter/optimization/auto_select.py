"""
Automatic Control Point Selection
==================================

Selects the optimal number of control points using the Bayesian Information
Criterion (BIC) over a sweep of fast Direct LSQ fits.

The BIC balances data fidelity (RSS) against model complexity (number of
free parameters), automatically finding the "elbow" where adding more
control points no longer meaningfully improves the fit.

Algorithm
---------
1. Sweep m (number of control points) over a reasonable range
2. For each m, run a Direct LSQ fit (centripetal parameterization, ~1ms)
3. Compute BIC(m) = n * ln(RSS/n) + k * ln(n)
   where k = 2 * (m * num_sections - num_constraints) is the effective DOF
4. Return the m that minimizes BIC

References
----------
- Schwarz (1978): "Estimating the Dimension of a Model"
- Akaike (1974): "A new look at the statistical model identification"
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import List, Optional, Tuple, TYPE_CHECKING

import numpy as np

if TYPE_CHECKING:
    from .models import AirfoilData, ContinuityMode, SplineConfig


@dataclass
class AutoSelectResult:
    """
    Result of automatic control point selection.
    
    Attributes:
        optimal_m: Optimal number of control points
        m_values: All m values tested
        bic_values: BIC value for each m
        rss_values: Residual sum of squares for each m
        dof_values: Effective degrees of freedom (k) for each m
    """
    optimal_m: int
    m_values: List[int]
    bic_values: List[float]
    rss_values: List[float]
    dof_values: List[int]


def _count_constraints(
    continuity: "ContinuityMode",
    num_sections: int,
    n_ctrl: int,
) -> int:
    """
    Count the number of linear constraints for given configuration.
    
    Constraints per junction:
        G0: position continuity (1) + fixed junction (1) = 2
        G1: G0 + tangent (1) = 3
        G2: G1 + curvature (1) = 4
        G3: G2 + curvature-rate (1) = 5
    
    Plus 2 endpoint constraints (TE start and TE end, always present).
    
    Args:
        continuity: Continuity mode at junctions
        num_sections: Number of spline sections
        n_ctrl: Number of control points per section
        
    Returns:
        Total number of constraint equations
    """
    from .models import ContinuityMode
    
    # Endpoint constraints: first CP of first section + last CP of last section
    n_constraints = 2
    
    num_junctions = num_sections - 1
    
    for _ in range(num_junctions):
        # G0: position continuity + fixed junction position
        n_constraints += 2
        
        # G1: tangent continuity
        if continuity in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
            n_constraints += 1
        
        # G2: curvature continuity
        if continuity in (ContinuityMode.G2, ContinuityMode.G3) and n_ctrl >= 3:
            n_constraints += 1
        
        # G3: curvature-rate continuity
        if continuity == ContinuityMode.G3 and n_ctrl >= 4:
            n_constraints += 1
    
    return n_constraints


def select_num_control_points(
    airfoil: "AirfoilData",
    degree: int = 5,
    continuity: "ContinuityMode" = None,
    m_min: Optional[int] = None,
    m_max: Optional[int] = None,
    m_step: int = 1,
) -> AutoSelectResult:
    """
    Select the optimal number of control points using BIC.
    
    Sweeps m over a range, performs a fast Direct LSQ fit for each,
    and returns the m that minimizes the Bayesian Information Criterion.
    
    Args:
        airfoil: Airfoil data to fit
        degree: Spline degree (default 5)
        continuity: Continuity mode (default G1)
        m_min: Minimum m to test (default: degree + 2)
        m_max: Maximum m to test (default: min(n_min_section // 2, 50))
        m_step: Step size for m sweep (default 1)
        
    Returns:
        AutoSelectResult with optimal m and sweep data
    """
    from .models import ContinuityMode, SplineConfig, OptimizationConfig, OptimizerType
    from .optimizers.direct_lsq import DirectLSQOptimizer
    from ..spline.spline import create_open_uniform_knots
    from ..geometry import centripetal_parametrize
    from scipy.interpolate import BSpline as ScipyBSpline
    
    if continuity is None:
        continuity = ContinuityMode.G1
    
    num_sections = airfoil.num_sections
    section_sizes = [len(sec) for sec in airfoil.sections]
    n_total = sum(section_sizes)
    n_min_section = min(section_sizes)
    
    # Determine sweep range
    min_for_continuity = continuity.minimum_control_points(degree)
    if m_min is None:
        m_min = max(degree + 2, min_for_continuity)
    else:
        m_min = max(m_min, min_for_continuity)
    
    if m_max is None:
        # Don't exceed half the smallest section (overdetermined requirement)
        # or 50 (diminishing returns beyond that for airfoils)
        m_max = min(n_min_section // 2, 50)
    
    # Ensure valid range
    m_max = max(m_max, m_min)
    
    # DirectLSQ optimizer (centripetal parameterization)
    optimizer = DirectLSQOptimizer(alpha=0.5)
    
    m_values = []
    bic_values = []
    rss_values = []
    dof_values = []
    
    for m in range(m_min, m_max + 1, m_step):
        config = SplineConfig(
            degree=degree,
            num_control_points=m,
            num_sections=num_sections,
            continuity=continuity,
        )
        
        opt_config = OptimizationConfig(
            optimizer=OptimizerType.DIRECT_LSQ,
            max_iterations=1,
        )
        
        try:
            result = optimizer.fit(config, opt_config, airfoil)
        except Exception:
            # Skip m values that cause solver failures (e.g. too few CPs
            # for the constraint count, singular KKT system)
            continue
        
        # Compute RSS from the result's control points
        rss = 0.0
        for sec_idx, sec in enumerate(airfoil.sections):
            pts = np.array(sec, dtype=np.float64)
            ctrl_pts = np.array(result.section_control_points[sec_idx])
            
            knots = create_open_uniform_knots(degree, m)
            t = np.array(centripetal_parametrize(list(sec)), dtype=np.float64)
            N = ScipyBSpline.design_matrix(t, knots, degree).toarray()
            
            pred = N @ ctrl_pts  # (n_pts, 2)
            rss += float(np.sum((pred - pts) ** 2))
        
        # Effective degrees of freedom: 2 coordinates * (total CPs - constraints)
        n_constraints = _count_constraints(continuity, num_sections, m)
        k = 2 * (m * num_sections) - n_constraints
        k = max(k, 1)  # Safety floor
        
        # BIC = n * ln(RSS/n) + k * ln(n)
        rss_safe = max(rss, 1e-300)  # Prevent log(0)
        bic = n_total * np.log(rss_safe / n_total) + k * np.log(n_total)
        
        m_values.append(m)
        bic_values.append(float(bic))
        rss_values.append(float(rss))
        dof_values.append(k)
    
    if not m_values:
        # Fallback if everything failed
        return AutoSelectResult(
            optimal_m=max(degree + 2, min_for_continuity),
            m_values=[],
            bic_values=[],
            rss_values=[],
            dof_values=[],
        )
    
    # Pick m with lowest BIC
    best_idx = int(np.argmin(bic_values))
    optimal_m = m_values[best_idx]
    
    return AutoSelectResult(
        optimal_m=optimal_m,
        m_values=m_values,
        bic_values=bic_values,
        rss_values=rss_values,
        dof_values=dof_values,
    )
