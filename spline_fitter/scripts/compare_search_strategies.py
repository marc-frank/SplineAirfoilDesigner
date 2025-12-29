#!/usr/bin/env python3
"""
Compare Search Strategies for Finding Optimal Control Points
=============================================================

Analyzes project files to compare two strategies for finding the minimum
number of control points where error drops below 1e-5:

1. LINEAR: Start at minimum and increment by 1 until threshold reached
2. BINARY: Jump by 100, then binary search to find exact threshold

Usage:
    python scripts/compare_search_strategies.py <project.asfproj> [--threshold 1e-5]

Example:
    python scripts/compare_search_strategies.py my_project.asfproj
    python scripts/compare_search_strategies.py my_project.asfproj --threshold 1e-6
"""

import sys
import json
import argparse
from pathlib import Path
from typing import Dict, Any, List, Tuple, Optional
from collections import defaultdict
from dataclasses import dataclass


@dataclass
class SearchResult:
    """Result of a search strategy simulation."""
    found: bool
    control_points: Optional[int]
    fits_required: int
    search_path: List[int]  # Control points tested in order


def linear_search(
    runs: List[Tuple[int, float]],  # (control_points, error) sorted by control_points
    threshold: float,
    min_ctrl: int,
) -> SearchResult:
    """
    Simulate linear search starting from min_ctrl.
    
    Args:
        runs: List of (control_points, error) tuples, sorted by control_points
        threshold: Error threshold to find (e.g., 1e-5)
        min_ctrl: Minimum control points to start from
        
    Returns:
        SearchResult with number of fits required
    """
    # Build lookup dict
    error_by_ctrl = {ctrl: err for ctrl, err in runs}
    max_ctrl = max(ctrl for ctrl, _ in runs)
    
    search_path = []
    fits = 0
    
    for ctrl in range(min_ctrl, max_ctrl + 1):
        if ctrl in error_by_ctrl:
            fits += 1
            search_path.append(ctrl)
            if error_by_ctrl[ctrl] < threshold:
                return SearchResult(
                    found=True,
                    control_points=ctrl,
                    fits_required=fits,
                    search_path=search_path,
                )
    
    return SearchResult(
        found=False,
        control_points=None,
        fits_required=fits,
        search_path=search_path,
    )


def binary_search_with_jumps(
    runs: List[Tuple[int, float]],  # (control_points, error) sorted by control_points
    threshold: float,
    min_ctrl: int,
    jump_size: int = 100,
) -> SearchResult:
    """
    Simulate binary search with initial large jumps.
    
    Strategy:
    1. Start at min_ctrl
    2. Jump by jump_size, testing each position
    3. If ANY test shows error < threshold, do binary search in that region
    4. Binary search between last "bad" and first "good" to find exact threshold
    
    Note: This assumes error generally decreases with more control points,
    but handles non-monotonic behavior by checking all jump points.
    
    Args:
        runs: List of (control_points, error) tuples, sorted by control_points
        threshold: Error threshold to find (e.g., 1e-5)
        min_ctrl: Minimum control points to start from
        jump_size: Initial jump size (default 100)
        
    Returns:
        SearchResult with number of fits required
    """
    # Build lookup dict and get available control point values
    error_by_ctrl = {ctrl: err for ctrl, err in runs}
    available_ctrls = sorted(error_by_ctrl.keys())
    max_ctrl = max(available_ctrls)
    min_available = min(available_ctrls)
    
    search_path = []
    tested = set()
    
    def test(ctrl: int) -> Tuple[int, Optional[float]]:
        """Test a control point count and record it. Returns (actual_ctrl, error)."""
        # Clamp to available range
        if ctrl < min_available:
            ctrl = min_available
        elif ctrl > max_ctrl:
            ctrl = max_ctrl
        # Find exact match or skip
        if ctrl not in error_by_ctrl:
            return ctrl, None
        if ctrl not in tested:
            tested.add(ctrl)
            search_path.append(ctrl)
        return ctrl, error_by_ctrl[ctrl]
    
    # Phase 1: Jump by jump_size, collecting info about each region
    current = max(min_ctrl, min_available)
    jump_points = []  # List of (ctrl, error) at jump points
    
    while current <= max_ctrl:
        actual, err = test(current)
        if err is not None:
            jump_points.append((actual, err))
        current += jump_size
    
    # Also test the max if not already tested
    if max_ctrl not in tested:
        actual, err = test(max_ctrl)
        if err is not None:
            jump_points.append((actual, err))
    
    # Check if any jump point found error < threshold
    good_points = [(c, e) for c, e in jump_points if e < threshold]
    if not good_points:
        return SearchResult(
            found=False,
            control_points=None,
            fits_required=len(search_path),
            search_path=search_path,
        )
    
    # Find the region to binary search: between the lowest "good" jump point
    # and the previous jump point (which should be "bad" or before it)
    first_good_jump = min(good_points, key=lambda x: x[0])
    first_good_ctrl = first_good_jump[0]
    
    # Find the previous jump point (last "bad" before first good)
    prev_points = [(c, e) for c, e in jump_points if c < first_good_ctrl]
    if prev_points:
        last_bad = max(prev_points, key=lambda x: x[0])[0]
    else:
        last_bad = min_available
    
    # Phase 2: Binary search between last_bad and first_good_ctrl
    low = last_bad
    high = first_good_ctrl
    
    while high - low > 1:
        mid = (low + high) // 2
        
        actual, err = test(mid)
        
        if err is None:
            # No data at this point, find nearest available
            candidates = [c for c in available_ctrls if low < c < high and c not in tested]
            if not candidates:
                break
            mid = candidates[len(candidates) // 2]
            actual, err = test(mid)
            if err is None:
                break
        
        if err < threshold:
            high = actual
        else:
            low = actual
    
    # high is now the first control point where error < threshold
    return SearchResult(
        found=True,
        control_points=high,
        fits_required=len(search_path),
        search_path=search_path,
    )


def analyze_project(data: Dict[str, Any], threshold: float) -> Dict[str, Any]:
    """
    Analyze all run groups in a project.
    
    Groups runs by: optimizer -> degree -> sections -> continuity
    For each group, simulates both search strategies.
    """
    runs = data.get("optimization_runs", [])
    
    # Group runs
    groups = defaultdict(list)
    for run in runs:
        opt = run["optimization_config"]["optimizer"]
        cfg = run["spline_config"]
        degree = cfg["degree"]
        sections = cfg.get("num_sections", 2)
        continuity = cfg["continuity"]
        cont_type = cfg["continuity_type"]
        
        key = (opt, degree, sections, continuity, cont_type)
        ctrl = cfg["num_control_points"]
        error = run["result"]["final_error"]
        groups[key].append((ctrl, error))
    
    results = []
    
    for key, run_data in sorted(groups.items()):
        opt, degree, sections, continuity, cont_type = key
        
        # Sort by control points
        run_data.sort(key=lambda x: x[0])
        
        # Calculate minimum control points for this config
        # G0=1, G1=2, G2=3, G3=4 constrained points
        cont_level = int(continuity[1]) if len(continuity) > 1 else 1
        min_ctrl = degree + 1 + cont_level
        
        # Run both strategies
        linear_result = linear_search(run_data, threshold, min_ctrl)
        binary_result = binary_search_with_jumps(run_data, threshold, min_ctrl)
        
        # Find actual minimum (ground truth)
        actual_min = None
        for ctrl, err in run_data:
            if err < threshold:
                actual_min = ctrl
                break
        
        results.append({
            "optimizer": opt,
            "degree": degree,
            "sections": sections,
            "continuity": f"{continuity} ({cont_type[0]})",
            "num_runs": len(run_data),
            "ctrl_range": f"{run_data[0][0]}-{run_data[-1][0]}",
            "actual_minimum": actual_min,
            "linear": {
                "found": linear_result.found,
                "control_points": linear_result.control_points,
                "fits_required": linear_result.fits_required,
            },
            "binary": {
                "found": binary_result.found,
                "control_points": binary_result.control_points,
                "fits_required": binary_result.fits_required,
            },
            "speedup": (
                linear_result.fits_required / binary_result.fits_required
                if binary_result.fits_required > 0 else 0
            ),
        })
    
    return results


def print_results(results: List[Dict], threshold: float):
    """Print analysis results in a formatted table."""
    print(f"\n{'='*100}")
    print(f"SEARCH STRATEGY COMPARISON (threshold: {threshold:.0e})")
    print(f"{'='*100}")
    
    # Header
    print(f"\n{'Config':<40} {'Runs':>6} {'Actual':>8} {'Linear':>10} {'Binary':>10} {'Speedup':>8}")
    print(f"{'':<40} {'':>6} {'Min':>8} {'Fits':>10} {'Fits':>10} {'':>8}")
    print("-" * 100)
    
    total_linear = 0
    total_binary = 0
    found_count = 0
    
    for r in results:
        config = f"{r['optimizer'][:15]}, d{r['degree']}, {r['sections']}s, {r['continuity']}"
        
        actual = str(r['actual_minimum']) if r['actual_minimum'] else "N/A"
        linear_fits = r['linear']['fits_required']
        binary_fits = r['binary']['fits_required']
        speedup = r['speedup']
        
        if r['linear']['found']:
            total_linear += linear_fits
            total_binary += binary_fits
            found_count += 1
            speedup_str = f"{speedup:.1f}x"
        else:
            speedup_str = "N/A"
        
        print(f"{config:<40} {r['num_runs']:>6} {actual:>8} {linear_fits:>10} {binary_fits:>10} {speedup_str:>8}")
    
    print("-" * 100)
    
    if found_count > 0:
        avg_speedup = total_linear / total_binary if total_binary > 0 else 0
        print(f"{'TOTAL (groups where threshold found)':<40} {found_count:>6} {'':<8} {total_linear:>10} {total_binary:>10} {avg_speedup:.1f}x")
    
    print(f"\n{'='*100}")
    print("SUMMARY")
    print(f"{'='*100}")
    print(f"  Groups analyzed: {len(results)}")
    print(f"  Groups where threshold reached: {found_count}")
    if found_count > 0:
        print(f"  Total fits (linear): {total_linear}")
        print(f"  Total fits (binary): {total_binary}")
        print(f"  Overall speedup: {total_linear / total_binary:.1f}x")
        print(f"  Fits saved: {total_linear - total_binary}")


def main():
    parser = argparse.ArgumentParser(
        description="Compare linear vs binary search for finding optimal control points"
    )
    parser.add_argument("project", help="Path to .asfproj file")
    parser.add_argument(
        "--threshold", "-t",
        type=float,
        default=1e-5,
        help="Error threshold to find (default: 1e-5)"
    )
    
    args = parser.parse_args()
    
    project_path = Path(args.project)
    if not project_path.exists():
        print(f"Error: File not found: {project_path}")
        sys.exit(1)
    
    print(f"Loading: {project_path}")
    with open(project_path, 'r', encoding='utf-8') as f:
        data = json.load(f)
    
    print(f"Analyzing {len(data.get('optimization_runs', []))} runs...")
    
    results = analyze_project(data, args.threshold)
    print_results(results, args.threshold)


if __name__ == "__main__":
    main()
