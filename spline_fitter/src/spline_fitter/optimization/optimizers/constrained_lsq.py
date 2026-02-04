"""
Constrained Least-Squares Optimizer
===================================

Algebraic (non-iterative) spline fitting using constrained LSQ.
"""

from __future__ import annotations

from typing import Any, Dict, List, TYPE_CHECKING

import numpy as np
from scipy.interpolate import BSpline as ScipyBSpline
from scipy.linalg import solve

from .base import AlgebraicOptimizer, RawOptimResult

if TYPE_CHECKING:
    from ..models import (
        AirfoilData,
        ContinuityMode,
        ContinuityType,
        OptimizationConfig,
        PointList,
        SplineConfig,
    )


class ConstrainedLSQOptimizer(AlgebraicOptimizer):
    """
    Constrained Least-Squares spline fitting.
    
    Solves for control points algebraically (non-iterative) that:
    1. Minimize least-squares fitting error
    2. Fix TE endpoints (first CP of first section, last CP of last section)
    3. Satisfy continuity constraints at junctions (G0/G1/G2)
    
    Junction positions can be either:
    - Fixed to data points (optimize_le_position=False)
    - Free to optimize (optimize_le_position=True)
    
    This is very fast with proper constraint enforcement.
    """
    
    @property
    def name(self) -> str:
        return "Constrained LSQ"
    
    def fit(
        self,
        config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
    ) -> RawOptimResult:
        """
        Fit splines using constrained least-squares.
        
        Args:
            config: Spline configuration
            opt_config: Optimization configuration
            airfoil: Airfoil data with sections
            
        Returns:
            RawOptimResult with computed control points
        """
        from ...spline.spline import create_open_uniform_knots
        from ...geometry import compute_arc_length_parameters
        
        sections = [list(sec) for sec in airfoil.sections]
        degree = config.degree
        n_ctrl = config.num_control_points
        num_sections = len(sections)
        free_junctions = opt_config.optimize_le_position
        
        # Create knot vector (same for all sections)
        knots = create_open_uniform_knots(degree, n_ctrl)
        
        # Precompute basis functions for each section
        section_data = []
        for section_idx, section in enumerate(sections):
            pts = np.array(section, dtype=np.float64)
            n_pts = len(pts)
            
            # Parameterization: custom or arc-length
            if opt_config.custom_parameters is not None:
                if section_idx >= len(opt_config.custom_parameters):
                    raise ValueError(
                        f"custom_parameters has {len(opt_config.custom_parameters)} sections, "
                        f"but section {section_idx} requested"
                    )
                custom_t = opt_config.custom_parameters[section_idx]
                if len(custom_t) != n_pts:
                    raise ValueError(
                        f"custom_parameters[{section_idx}] has {len(custom_t)} values, "
                        f"but section has {n_pts} points"
                    )
                u = np.array(custom_t, dtype=np.float64)
            else:
                # Arc-length parameterization (default behavior)
                t_params = compute_arc_length_parameters(section)
                u = np.array(t_params, dtype=np.float64)
            
            # Build basis matrix N[j,i] = N_i(u_j)
            N = np.zeros((n_pts, n_ctrl))
            for i in range(n_ctrl):
                c = np.zeros(n_ctrl)
                c[i] = 1.0
                basis = ScipyBSpline(knots, c, degree)
                N[:, i] = basis(u)
            
            section_data.append({
                'pts': pts,
                'u': u,
                'N': N,
                'n_pts': n_pts,
            })
        
        # Solve based on number of sections
        if num_sections == 1:
            section_control_points = self._solve_single_section(
                section_data[0], sections[0], n_ctrl
            )
        else:
            section_control_points = self._solve_coupled_sections(
                section_data, sections, config, knots, free_junctions
            )
        
        # Compute final error
        total_error = 0.0
        total_points = 0
        
        for section_idx, (section, ctrl_pts) in enumerate(zip(sections, section_control_points)):
            pts = np.array(section, dtype=np.float64)
            N = section_data[section_idx]['N']
            
            ctrl_arr = np.array(ctrl_pts)
            pred_x = N @ ctrl_arr[:, 0]
            pred_y = N @ ctrl_arr[:, 1]
            
            err = np.hypot(pred_x - pts[:, 0], pred_y - pts[:, 1])
            total_error += float(np.sum(err))
            total_points += len(pts)
        
        final_error = total_error / total_points if total_points > 0 else 0.0
        
        # Flatten control points to variable vector for logging compatibility
        flat_vars = []
        for ctrl_pts in section_control_points:
            for x, y in ctrl_pts:
                flat_vars.extend([x, y])
        
        return RawOptimResult(
            x=np.array(flat_vars, dtype=np.float64),
            fun=final_error,
            nit=1,  # Single "iteration" for algebraic solve
            section_control_points=section_control_points,
        )
    
    def _solve_single_section(
        self,
        data: Dict[str, Any],
        section: "PointList",
        n_ctrl: int,
    ) -> List["PointList"]:
        """Solve single section with fixed endpoints."""
        pts = data['pts']
        N = data['N']
        
        # Endpoint constraints: P[0] = pts[0], P[-1] = pts[-1]
        C = np.zeros((2, n_ctrl))
        C[0, 0] = 1.0
        C[1, -1] = 1.0
        
        c_vals_x = np.array([pts[0, 0], pts[-1, 0]])
        c_vals_y = np.array([pts[0, 1], pts[-1, 1]])
        
        # Build KKT system
        NtN = N.T @ N + 1e-10 * np.eye(n_ctrl)
        n_c = 2
        
        KKT = np.zeros((n_ctrl + n_c, n_ctrl + n_c))
        KKT[:n_ctrl, :n_ctrl] = NtN
        KKT[:n_ctrl, n_ctrl:] = C.T
        KKT[n_ctrl:, :n_ctrl] = C
        
        rhs_x = np.concatenate([N.T @ pts[:, 0], c_vals_x])
        rhs_y = np.concatenate([N.T @ pts[:, 1], c_vals_y])
        
        sol_x = solve(KKT, rhs_x)
        sol_y = solve(KKT, rhs_y)
        
        ctrl_x = sol_x[:n_ctrl]
        ctrl_y = sol_y[:n_ctrl]
        
        ctrl_pts = [(float(ctrl_x[i]), float(ctrl_y[i])) for i in range(n_ctrl)]
        return [ctrl_pts]
    
    def _solve_coupled_sections(
        self,
        section_data: List[Dict[str, Any]],
        sections: List["PointList"],
        config: "SplineConfig",
        knots: np.ndarray,
        free_junctions: bool,
    ) -> List["PointList"]:
        """
        Solve all sections as a coupled system with continuity constraints.
        
        Supports both parametric (C^n) and geometric (G^n) continuity.
        """
        from ..models import ContinuityMode, ContinuityType
        
        degree = config.degree
        n_ctrl = config.num_control_points
        mode = config.continuity
        cont_type = config.continuity_type
        is_parametric = (cont_type == ContinuityType.PARAMETRIC)
        num_sections = len(sections)
        
        # For G1 geometric, use two-pass approach with λ scaling
        use_lambda_scaling = (mode == ContinuityMode.G1 and not is_parametric)
        lambda_values = [1.0] * (num_sections - 1)
        
        # Total unknowns: n_ctrl per section
        total_ctrl = n_ctrl * num_sections
        
        # Build block-diagonal basis matrix
        total_pts = sum(d['n_pts'] for d in section_data)
        N_full = np.zeros((total_pts, total_ctrl))
        
        pts_offset = 0
        for section_idx, data in enumerate(section_data):
            n_pts = data['n_pts']
            ctrl_offset = section_idx * n_ctrl
            N_full[pts_offset:pts_offset + n_pts, ctrl_offset:ctrl_offset + n_ctrl] = data['N']
            pts_offset += n_pts
        
        # Collect all data points
        all_pts = np.vstack([d['pts'] for d in section_data])
        
        # Build constraint equations
        C_rows = []
        c_x = []
        c_y = []
        
        # First section P[0] = TE start (always fixed)
        row = np.zeros(total_ctrl)
        row[0] = 1.0
        C_rows.append(row)
        c_x.append(sections[0][0][0])
        c_y.append(sections[0][0][1])
        
        # Last section P[-1] = TE end (always fixed)
        row = np.zeros(total_ctrl)
        row[-1] = 1.0
        C_rows.append(row)
        c_x.append(sections[-1][-1][0])
        c_y.append(sections[-1][-1][1])
        
        # Junction constraints
        coef_end_c1 = coef_start_c1 = None
        if mode in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
            coef_end_c1, coef_start_c1 = self._compute_derivative_coeffs(knots, n_ctrl, degree, 1)
        
        for j in range(num_sections - 1):
            junction_pt = np.array(sections[j][-1])
            
            ctrl_offset_j = j * n_ctrl
            ctrl_offset_j1 = (j + 1) * n_ctrl
            
            idx_end_j = ctrl_offset_j + n_ctrl - 1
            idx_start_j1 = ctrl_offset_j1
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_1_j1 = ctrl_offset_j1 + 1
            
            # Position continuity: P_j[-1] = P_{j+1}[0]
            row = np.zeros(total_ctrl)
            row[idx_end_j] = 1.0
            row[idx_start_j1] = -1.0
            C_rows.append(row)
            c_x.append(0.0)
            c_y.append(0.0)
            
            if not free_junctions:
                row = np.zeros(total_ctrl)
                row[idx_end_j] = 1.0
                C_rows.append(row)
                c_x.append(junction_pt[0])
                c_y.append(junction_pt[1])
            
            # Tangent continuity (G1+)
            if mode in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
                if is_parametric or mode in (ContinuityMode.G2, ContinuityMode.G3):
                    row = np.zeros(total_ctrl)
                    row[idx_nm1_j] = coef_end_c1[0]
                    row[idx_end_j] = coef_end_c1[1]
                    row[idx_start_j1] = -coef_start_c1[0]
                    row[idx_1_j1] = -coef_start_c1[1]
                    C_rows.append(row)
                    c_x.append(0.0)
                    c_y.append(0.0)
            
            # Curvature continuity (G2+)
            if mode in (ContinuityMode.G2, ContinuityMode.G3):
                if n_ctrl >= 3:
                    idx_nm2_j = ctrl_offset_j + n_ctrl - 3
                    idx_2_j1 = ctrl_offset_j1 + 2
                    
                    coef_end_c2, coef_start_c2 = self._compute_derivative_coeffs(knots, n_ctrl, degree, 2)
                    row = np.zeros(total_ctrl)
                    row[idx_nm2_j] = coef_end_c2[0]
                    row[idx_nm1_j] = coef_end_c2[1]
                    row[idx_end_j] = coef_end_c2[2]
                    row[idx_start_j1] = -coef_start_c2[0]
                    row[idx_1_j1] = -coef_start_c2[1]
                    row[idx_2_j1] = -coef_start_c2[2]
                    C_rows.append(row)
                    c_x.append(0.0)
                    c_y.append(0.0)
            
            # Curvature rate continuity (G3)
            if mode == ContinuityMode.G3:
                if n_ctrl >= 4:
                    idx_nm2_j = ctrl_offset_j + n_ctrl - 3
                    idx_nm3_j = ctrl_offset_j + n_ctrl - 4
                    idx_2_j1 = ctrl_offset_j1 + 2
                    idx_3_j1 = ctrl_offset_j1 + 3
                    
                    coef_end_c3, coef_start_c3 = self._compute_derivative_coeffs(knots, n_ctrl, degree, 3)
                    row = np.zeros(total_ctrl)
                    row[idx_nm3_j] = coef_end_c3[0]
                    row[idx_nm2_j] = coef_end_c3[1]
                    row[idx_nm1_j] = coef_end_c3[2]
                    row[idx_end_j] = coef_end_c3[3]
                    row[idx_start_j1] = -coef_start_c3[0]
                    row[idx_1_j1] = -coef_start_c3[1]
                    row[idx_2_j1] = -coef_start_c3[2]
                    row[idx_3_j1] = -coef_start_c3[3]
                    C_rows.append(row)
                    c_x.append(0.0)
                    c_y.append(0.0)
        
        # For G1 geometric, use two-pass approach with λ scaling
        if use_lambda_scaling:
            return self._solve_with_lambda_scaling(
                section_data, sections, config, knots, free_junctions,
                N_full, all_pts, C_rows, c_x, c_y, coef_end_c1, coef_start_c1
            )
        
        # Solve standard system
        C = np.array(C_rows)
        c_x_arr = np.array(c_x)
        c_y_arr = np.array(c_y)
        n_c = len(C_rows)
        
        NtN = N_full.T @ N_full + 1e-10 * np.eye(total_ctrl)
        
        KKT = np.zeros((total_ctrl + n_c, total_ctrl + n_c))
        KKT[:total_ctrl, :total_ctrl] = NtN
        KKT[:total_ctrl, total_ctrl:] = C.T
        KKT[total_ctrl:, :total_ctrl] = C
        
        rhs_x = np.concatenate([N_full.T @ all_pts[:, 0], c_x_arr])
        rhs_y = np.concatenate([N_full.T @ all_pts[:, 1], c_y_arr])
        
        sol_x = solve(KKT, rhs_x)
        sol_y = solve(KKT, rhs_y)
        
        # Extract control points per section
        section_control_points = []
        for section_idx in range(num_sections):
            ctrl_offset = section_idx * n_ctrl
            ctrl_x = sol_x[ctrl_offset:ctrl_offset + n_ctrl]
            ctrl_y = sol_y[ctrl_offset:ctrl_offset + n_ctrl]
            ctrl_pts = [(float(ctrl_x[i]), float(ctrl_y[i])) for i in range(n_ctrl)]
            section_control_points.append(ctrl_pts)
        
        return section_control_points
    
    def _solve_with_lambda_scaling(
        self,
        section_data: List[Dict[str, Any]],
        sections: List["PointList"],
        config: "SplineConfig",
        knots: np.ndarray,
        free_junctions: bool,
        N_full: np.ndarray,
        all_pts: np.ndarray,
        C_rows: List[np.ndarray],
        c_x: List[float],
        c_y: List[float],
        coef_end_c1: np.ndarray,
        coef_start_c1: np.ndarray,
    ) -> List["PointList"]:
        """
        Two-pass G1 geometric solve with λ scaling.
        
        Pass 1: λ=1 (parametric) to get initial solution
        Pass 2: Compute optimal λ and re-solve
        """
        n_ctrl = config.num_control_points
        num_sections = len(sections)
        total_ctrl = n_ctrl * num_sections
        
        # Pass 1: parametric solve (λ=1)
        C_rows_pass1 = list(C_rows)
        c_x_pass1 = list(c_x)
        c_y_pass1 = list(c_y)
        
        for j in range(num_sections - 1):
            ctrl_offset_j = j * n_ctrl
            ctrl_offset_j1 = (j + 1) * n_ctrl
            idx_end_j = ctrl_offset_j + n_ctrl - 1
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_start_j1 = ctrl_offset_j1
            idx_1_j1 = ctrl_offset_j1 + 1
            
            row = np.zeros(total_ctrl)
            row[idx_nm1_j] = coef_end_c1[0]
            row[idx_end_j] = coef_end_c1[1]
            row[idx_start_j1] = -coef_start_c1[0]
            row[idx_1_j1] = -coef_start_c1[1]
            C_rows_pass1.append(row)
            c_x_pass1.append(0.0)
            c_y_pass1.append(0.0)
        
        C1 = np.array(C_rows_pass1)
        c_x1 = np.array(c_x_pass1)
        c_y1 = np.array(c_y_pass1)
        n_c1 = len(C_rows_pass1)
        
        NtN = N_full.T @ N_full + 1e-10 * np.eye(total_ctrl)
        KKT1 = np.zeros((total_ctrl + n_c1, total_ctrl + n_c1))
        KKT1[:total_ctrl, :total_ctrl] = NtN
        KKT1[:total_ctrl, total_ctrl:] = C1.T
        KKT1[total_ctrl:, :total_ctrl] = C1
        
        rhs_x1 = np.concatenate([N_full.T @ all_pts[:, 0], c_x1])
        rhs_y1 = np.concatenate([N_full.T @ all_pts[:, 1], c_y1])
        
        sol_x1 = solve(KKT1, rhs_x1)
        sol_y1 = solve(KKT1, rhs_y1)
        
        # Compute optimal λ from data tangents
        lambda_values = []
        for j in range(num_sections - 1):
            t_before = np.array(sections[j][-1]) - np.array(sections[j][-2])
            t_after = np.array(sections[j+1][1]) - np.array(sections[j+1][0])
            
            norm_before = np.linalg.norm(t_before)
            norm_after = np.linalg.norm(t_after)
            
            if norm_before > 1e-10 and norm_after > 1e-10:
                lam = norm_after / norm_before
            else:
                lam = 1.0
            
            lambda_values.append(max(0.5, min(2.0, lam)))
        
        # Pass 2: solve with scaled constraints
        C_rows_pass2 = list(C_rows)
        c_x_pass2 = list(c_x)
        c_y_pass2 = list(c_y)
        
        for j in range(num_sections - 1):
            lam = lambda_values[j]
            ctrl_offset_j = j * n_ctrl
            ctrl_offset_j1 = (j + 1) * n_ctrl
            idx_end_j = ctrl_offset_j + n_ctrl - 1
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_start_j1 = ctrl_offset_j1
            idx_1_j1 = ctrl_offset_j1 + 1
            
            row = np.zeros(total_ctrl)
            row[idx_nm1_j] = lam * coef_end_c1[0]
            row[idx_end_j] = lam * coef_end_c1[1]
            row[idx_start_j1] = -coef_start_c1[0]
            row[idx_1_j1] = -coef_start_c1[1]
            C_rows_pass2.append(row)
            c_x_pass2.append(0.0)
            c_y_pass2.append(0.0)
        
        C2 = np.array(C_rows_pass2)
        c_x2 = np.array(c_x_pass2)
        c_y2 = np.array(c_y_pass2)
        n_c2 = len(C_rows_pass2)
        
        KKT2 = np.zeros((total_ctrl + n_c2, total_ctrl + n_c2))
        KKT2[:total_ctrl, :total_ctrl] = NtN
        KKT2[:total_ctrl, total_ctrl:] = C2.T
        KKT2[total_ctrl:, :total_ctrl] = C2
        
        rhs_x2 = np.concatenate([N_full.T @ all_pts[:, 0], c_x2])
        rhs_y2 = np.concatenate([N_full.T @ all_pts[:, 1], c_y2])
        
        sol_x = solve(KKT2, rhs_x2)
        sol_y = solve(KKT2, rhs_y2)
        
        # Extract control points
        section_control_points = []
        for section_idx in range(num_sections):
            ctrl_offset = section_idx * n_ctrl
            ctrl_x = sol_x[ctrl_offset:ctrl_offset + n_ctrl]
            ctrl_y = sol_y[ctrl_offset:ctrl_offset + n_ctrl]
            ctrl_pts = [(float(ctrl_x[i]), float(ctrl_y[i])) for i in range(n_ctrl)]
            section_control_points.append(ctrl_pts)
        
        return section_control_points
    
    def _compute_derivative_coeffs(
        self,
        knots: np.ndarray,
        n_ctrl: int,
        degree: int,
        order: int,
    ) -> tuple:
        """
        Compute constraint coefficients for matching k-th derivative at junction.
        
        Returns (coef_end, coef_start) for the constraint equations.
        """
        t = knots
        p = degree
        n = n_ctrl
        
        if order == 1:
            denom_start = t[p + 1] - t[1]
            denom_end = t[n + p - 1] - t[n - 1]
            
            coef_start = np.array([-p / denom_start, p / denom_start])
            coef_end = np.array([-p / denom_end, p / denom_end])
            
            return coef_end, coef_start
            
        elif order == 2:
            denom_Q0 = t[p + 1] - t[1]
            denom_Q1 = t[p + 2] - t[2]
            denom_R0 = t[p + 1] - t[2]
            
            alpha = (p - 1) * p / (denom_R0 * denom_Q1)
            beta = (p - 1) * p / (denom_R0 * denom_Q0)
            
            coef_start = np.array([beta, -alpha - beta, alpha])
            
            denom_Qnm2 = t[n + p - 1] - t[n - 1]
            denom_Qnm3 = t[n + p - 2] - t[n - 2]
            denom_Rnm3 = t[n + p - 1] - t[n - 1]
            
            gamma = (p - 1) * p / (denom_Rnm3 * denom_Qnm2)
            delta = (p - 1) * p / (denom_Rnm3 * denom_Qnm3)
            
            coef_end = np.array([delta, -gamma - delta, gamma])
            
            return coef_end, coef_start
            
        elif order == 3:
            # Start (u=0)
            denom_Q0 = t[p + 1] - t[1]
            denom_Q1 = t[p + 2] - t[2]
            denom_Q2 = t[p + 3] - t[3]
            denom_R0 = t[p + 1] - t[2]
            denom_R1 = t[p + 2] - t[3]
            denom_S0 = t[p + 1] - t[3]
            
            cQ0 = p / denom_Q0
            cQ1 = p / denom_Q1
            cQ2 = p / denom_Q2
            
            cR0_dp0 = -(p - 1) / denom_R0 * cQ0
            cR0_dp1 = (p - 1) / denom_R0 * cQ1
            cR1_dp1 = -(p - 1) / denom_R1 * cQ1
            cR1_dp2 = (p - 1) / denom_R1 * cQ2
            
            scale_S0 = (p - 2) / denom_S0
            cS0_dp0 = scale_S0 * (-cR0_dp0)
            cS0_dp1 = scale_S0 * (cR1_dp1 - cR0_dp1)
            cS0_dp2 = scale_S0 * cR1_dp2
            
            coef_start = np.array([
                -cS0_dp0,
                cS0_dp0 - cS0_dp1,
                cS0_dp1 - cS0_dp2,
                cS0_dp2
            ])
            
            # End (u=1)
            denom_Qnm2 = t[n + p - 1] - t[n - 1]
            denom_Qnm3 = t[n + p - 2] - t[n - 2]
            denom_Qnm4 = t[n + p - 3] - t[n - 3]
            denom_Rnm3 = t[n + p - 1] - t[n - 1]
            denom_Rnm4 = t[n + p - 2] - t[n - 2]
            denom_Snm4 = t[n + p - 1] - t[n - 1]
            
            cQnm2 = p / denom_Qnm2
            cQnm3 = p / denom_Qnm3
            cQnm4 = p / denom_Qnm4
            
            cRnm3_dpnm2 = (p - 1) / denom_Rnm3 * cQnm2
            cRnm3_dpnm3 = -(p - 1) / denom_Rnm3 * cQnm3
            cRnm4_dpnm3 = (p - 1) / denom_Rnm4 * cQnm3
            cRnm4_dpnm4 = -(p - 1) / denom_Rnm4 * cQnm4
            
            scale_Snm4 = (p - 2) / denom_Snm4
            cSnm4_dpnm4 = scale_Snm4 * (-cRnm4_dpnm4)
            cSnm4_dpnm3 = scale_Snm4 * (cRnm3_dpnm3 - cRnm4_dpnm3)
            cSnm4_dpnm2 = scale_Snm4 * cRnm3_dpnm2
            
            coef_end = np.array([
                -cSnm4_dpnm4,
                cSnm4_dpnm4 - cSnm4_dpnm3,
                cSnm4_dpnm3 - cSnm4_dpnm2,
                cSnm4_dpnm2
            ])
            
            return coef_end, coef_start
            
        else:
            raise ValueError(f"Derivative order {order} not supported (must be 1, 2, or 3)")
