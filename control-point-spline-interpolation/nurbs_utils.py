"""
NURBS utilities for airfoil modeling using the geomdl library.
Provides improved B-spline curve generation and distance calculations.
"""

import numpy as np
from geomdl import BSpline
from geomdl import utilities
from geomdl import operations
from geomdl import fitting
from scipy.optimize import minimize_scalar
import warnings

class NURBSCurve:
    """
    Wrapper class for geomdl B-spline curves with additional functionality
    for airfoil-specific operations
    """
    def __init__(self, degree=3, kv_method="uniform"):
        """
        Initialize a NURBS curve
        
        Parameters:
            degree (int): Degree of the curve (default: 3)
            kv_method (str): Knot vector generation method ('uniform' or 'chord')
        """
        self.curve = BSpline.Curve()
        self.curve.degree = degree
        self.kv_method = kv_method
    
    def fit_curve(self, control_points, num_points=100):
        """
        Create a B-spline curve from control points
        
        Parameters:
            control_points (numpy.ndarray): Control points array of shape (n, 2)
            num_points (int): Number of points to evaluate on the curve
            
        Returns:
            numpy.ndarray: Array of points on the curve
        """
        # Convert to format expected by geomdl
        cp_list = control_points.tolist()
        
        # Set control points
        self.curve.ctrlpts = cp_list
        
        # Generate a proper knot vector based on the method
        if self.kv_method == "chord":
            self.curve.knotvector = utilities.generate_knot_vector(
                self.curve.degree, 
                len(cp_list),
                params="chord"
            )
        else:  # Default to uniform
            self.curve.knotvector = utilities.generate_knot_vector(
                self.curve.degree, 
                len(cp_list)
            )
        
        # Set the delta for curve evaluation (used to compute points on the curve)
        self.curve.delta = 1.0 / (num_points - 1)
        
        # Evaluate curve
        self.curve.evaluate()
        
        # Convert evaluated points to numpy array
        curve_points = np.array(self.curve.evalpts)
        
        return curve_points
    
    def find_closest_point(self, point, initial_guess=0.5):
        """
        Find parameter value of the closest point on the curve to the given point
        using an optimization approach
        
        Parameters:
            point (numpy.ndarray): Point to find closest position to
            initial_guess (float): Initial parameter value between 0 and 1
            
        Returns:
            tuple: (closest parameter, closest point on curve, distance)
        """
        # Define distance function
        def distance(t):
            # Evaluate curve at parameter t
            pt = np.array(self.curve.evaluate_single(t))
            # Return squared distance
            return np.sum((pt - point) ** 2)
        
        # Find optimal parameter value
        result = minimize_scalar(distance, bounds=(0, 1), method='bounded')
        t_opt = result.x
        
        # Get the closest point
        closest = np.array(self.curve.evaluate_single(t_opt))
        
        # Calculate distance
        dist = np.sqrt(np.sum((closest - point) ** 2))
        
        return t_opt, closest, dist
    
    def find_orthogonal_projection(self, point, initial_guess=None):
        """
        Find orthogonal projection of point onto the curve
        
        Parameters:
            point (numpy.ndarray): Point to project
            initial_guess (float): Initial parameter for optimization
            
        Returns:
            tuple: (parameter, projected point, signed distance)
        """
        # First find an approximate closest point as initial guess
        if initial_guess is None:
            initial_t, _, _ = self.find_closest_point(point)
        else:
            initial_t = initial_guess
        
        # Define a function whose root we're seeking:
        # The dot product of (curve_tangent, point-curve_point) should be zero
        def dot_with_tangent(t):
            with warnings.catch_warnings():
                warnings.simplefilter("ignore")
                # Evaluate curve and derivative at t
                pt = np.array(self.curve.evaluate_single(t))
                deriv = np.array(self.curve.derivatives(t, order=1)[1])  # First derivative
                
            # Vector from curve to point
            vec = point - pt
            
            # Dot product (should be zero when orthogonal)
            return np.dot(vec, deriv)
        
        # Use a numerical approach to find the root within reasonable bounds
        try:
            from scipy.optimize import root_scalar
            
            # Try to bracket the root around initial guess
            # with bounds clamped to [0, 1] (valid parameter range)
            t_lower = max(0.0, initial_t - 0.3)
            t_upper = min(1.0, initial_t + 0.3)
            
            # Attempt to find the root
            result = root_scalar(dot_with_tangent, 
                                bracket=(t_lower, t_upper), 
                                method='brentq')
                                
            if result.converged:
                t_opt = result.root
            else:
                t_opt = initial_t  # Fall back to initial guess
                
        except Exception as e:
            # If optimization fails, use the initial guess
            print(f"Orthogonal projection failed: {e}")
            t_opt = initial_t
        
        # Evaluate the curve at the optimal parameter
        proj_point = np.array(self.curve.evaluate_single(t_opt))
        
        # Get the tangent at this point
        tangent = np.array(self.curve.derivatives(t_opt, order=1)[1])
        tangent_norm = np.linalg.norm(tangent)
        
        if tangent_norm > 1e-10:
            tangent = tangent / tangent_norm
            # Calculate normal vector (perpendicular to tangent)
            normal = np.array([-tangent[1], tangent[0]])
            
            # Calculate signed distance as projection onto the normal
            vec = point - proj_point
            signed_distance = np.dot(vec, normal)
        else:
            # If tangent calculation fails, just use Euclidean distance
            signed_distance = np.linalg.norm(point - proj_point)
        
        return t_opt, proj_point, signed_distance
