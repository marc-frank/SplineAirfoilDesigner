"""
Tests for spline utilities.
"""
import unittest
import numpy as np
from utils.spline import evaluate_bspline, evaluate_bspline_point

class TestSplineUtils(unittest.TestCase):
    """Test case for spline utilities."""
    
    def test_evaluate_bspline(self):
        """Test evaluate_bspline function."""
        # Create simple control points - a line from (0,0) to (1,1)
        control_x = np.array([0.0, 1.0])
        control_y = np.array([0.0, 1.0])
        
        # Evaluate curve with 5 points
        curve_x, curve_y = evaluate_bspline(control_x, control_y, num_points=5, degree=1)
        
        # For a straight line, curve points should follow linear interpolation
        expected_x = np.linspace(0, 1, 5)
        expected_y = np.linspace(0, 1, 5)
        
        # Compare arrays
        np.testing.assert_allclose(curve_x, expected_x, rtol=1e-5)
        np.testing.assert_allclose(curve_y, expected_y, rtol=1e-5)
    
    def test_evaluate_bspline_degree_too_high(self):
        """Test evaluate_bspline with degree higher than number of control points."""
        # Create simple control points - only 2 points
        control_x = np.array([0.0, 1.0])
        control_y = np.array([0.0, 1.0])
        
        # Try to evaluate with degree 3 (should fallback to linear)
        curve_x, curve_y = evaluate_bspline(control_x, control_y, num_points=5, degree=3)
        
        # Should get the control points back
        np.testing.assert_array_equal(curve_x, control_x.tolist())
        np.testing.assert_array_equal(curve_y, control_y.tolist())
    
    def test_evaluate_bspline_point(self):
        """Test evaluate_bspline_point function."""
        # Create control points for a line from (0,0) to (1,1)
        control_x = np.array([0.0, 1.0])
        control_y = np.array([0.0, 1.0])
        
        # Evaluate at t=0.5 (should be (0.5, 0.5))
        x, y = evaluate_bspline_point(control_x, control_y, 0.5, degree=1)
        
        # Check result
        self.assertAlmostEqual(x, 0.5)
        self.assertAlmostEqual(y, 0.5)

if __name__ == '__main__':
    unittest.main()
