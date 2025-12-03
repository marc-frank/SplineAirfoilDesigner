"""Tests for spline mathematics module."""
import numpy as np
import pytest

import sys
sys.path.insert(0, r'c:\Users\MSFra\Desktop\spline_fitter\src')

from spline_fitter.spline import BSplineCurve2D, create_open_uniform_knots


class TestKnotVector:
    """Tests for knot vector generation."""

    def test_open_uniform_knots_basic(self):
        """Test basic knot vector properties."""
        degree = 3
        num_ctrl = 10
        knots = create_open_uniform_knots(degree, num_ctrl)
        
        # Should have n + k + 1 knots
        assert len(knots) == num_ctrl + degree + 1
        
        # First and last k+1 knots should be equal
        assert np.allclose(knots[:degree+1], knots[0])
        assert np.allclose(knots[-(degree+1):], knots[-1])

    def test_open_uniform_knots_normalized(self):
        """Test that knot vector is normalized to [0, 1]."""
        knots = create_open_uniform_knots(5, 20)
        assert knots[0] == 0.0
        assert knots[-1] == 1.0


class TestBSplineCurve2D:
    """Tests for 2D B-spline curve evaluation."""

    def test_endpoint_interpolation(self):
        """Test that curve passes through first and last control points."""
        ctrl_pts = [(0, 0), (0.3, 0.1), (0.7, 0.1), (1, 0)]
        degree = 3
        curve = BSplineCurve2D(ctrl_pts, degree)
        
        start = curve.evaluate(0.0)
        end = curve.evaluate(1.0)
        
        assert np.allclose(start, ctrl_pts[0], atol=1e-10)
        assert np.allclose(end, ctrl_pts[-1], atol=1e-10)

    def test_curve_inside_convex_hull(self):
        """Test that curve points lie within convex hull of control points."""
        ctrl_pts = [(0, 0), (0.25, 0.2), (0.5, 0.15), (0.75, 0.1), (1, 0)]
        curve = BSplineCurve2D(ctrl_pts, 3)
        
        t_vals = np.linspace(0, 1, 100)
        for t in t_vals:
            pt = curve.evaluate(t)
            # Check y is within control point y range
            y_min = min(p[1] for p in ctrl_pts)
            y_max = max(p[1] for p in ctrl_pts)
            assert y_min - 1e-10 <= pt[1] <= y_max + 1e-10


if __name__ == '__main__':
    pytest.main([__file__, '-v'])
