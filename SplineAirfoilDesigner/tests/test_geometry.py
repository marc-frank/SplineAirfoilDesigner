"""
Tests for geometry utilities.
"""
import unittest
import numpy as np
from utils.geometry import normalize_airfoil, align_to_chord, rotate_airfoil, generate_naca_4digit

class TestGeometryUtils(unittest.TestCase):
    """Test case for geometry utilities."""
    
    def test_normalize_airfoil(self):
        """Test normalize_airfoil function."""
        # Create test data
        x = np.array([0.5, 1.5, 2.5])
        y = np.array([0.1, 0.2, 0.1])
        
        # Normalize
        x_norm, y_norm = normalize_airfoil(x, y)
        
        # Check that x range is [0, 1]
        self.assertAlmostEqual(np.min(x_norm), 0.0)
        self.assertAlmostEqual(np.max(x_norm), 1.0)
        
        # Check that y is scaled proportionally
        self.assertAlmostEqual(y_norm[1], 0.1)
    
    def test_rotate_airfoil(self):
        """Test rotate_airfoil function."""
        # Create test data - a horizontal line
        x = np.array([0.0, 1.0])
        y = np.array([0.0, 0.0])
        
        # Rotate 90 degrees
        x_rot, y_rot = rotate_airfoil(x, y, 90.0)
        
        # Should now be a vertical line
        self.assertAlmostEqual(x_rot[0], 0.0)
        self.assertAlmostEqual(x_rot[1], 0.0)
        self.assertAlmostEqual(y_rot[0], 0.0)
        self.assertAlmostEqual(y_rot[1], 1.0)
    
    def test_align_to_chord(self):
        """Test align_to_chord function."""
        # Create test data - diagonal line with slope 1
        x = np.array([0.0, 1.0])
        y = np.array([0.0, 1.0])
        
        # Align to chord (should become horizontal)
        x_aligned, y_aligned = align_to_chord(x, y)
        
        # Check that it's now horizontal (y values should be close to zero)
        self.assertAlmostEqual(y_aligned[0], 0.0, places=5)
        self.assertAlmostEqual(y_aligned[1], 0.0, places=5)
    
    def test_generate_naca_4digit(self):
        """Test generate_naca_4digit function."""
        # Generate a NACA 0012 airfoil with 20 points
        x, y = generate_naca_4digit('0012', 20)
        
        # Check that we got the right number of points
        self.assertEqual(len(x), 39)  # 20 points on each surface, minus 1 for shared LE
        self.assertEqual(len(y), 39)
        
        # Check symmetry for NACA 00xx airfoil
        # For each point on upper surface, there should be a point on lower with same x, negative y
        half = len(x) // 2
        for i in range(half):
            self.assertAlmostEqual(x[i], x[-i-1])
            self.assertAlmostEqual(y[i], -y[-i-1])

if __name__ == '__main__':
    unittest.main()
