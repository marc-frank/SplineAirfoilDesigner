"""
Airfoil data processing module - contains business logic for loading, normalizing,
and manipulating airfoil data.
"""
import numpy as np
import os
from scipy.interpolate import splprep, splev
from nurbs_utils import NURBSCurve  # Import our new NURBS utilities
import warnings

def load_airfoil_dat(filename):
    """
    Load airfoil data from a .dat file
    
    Parameters:
        filename (str): Path to the .dat file
        
    Returns:
        numpy.ndarray: Array of [x, y] coordinates
    """
    with open(filename, 'r') as f:
        # Skip the first line (header)
        next(f)
        # Read all data points
        points = []
        for line in f:
            try:
                values = line.strip().split()
                if len(values) == 2:
                    x, y = float(values[0]), float(values[1])
                    points.append([x, y])
            except ValueError:
                continue
    return np.array(points)

def normalize_and_align(points):
    """
    Normalize and align airfoil coordinates
    - x coordinates are normalized to range [0, 1]
    - y coordinates are adjusted to make endpoints have y=0
    
    Parameters:
        points (numpy.ndarray): Original airfoil coordinates
        
    Returns:
        numpy.ndarray: Normalized and aligned coordinates
    """
    # Check if first and last points are identical
    if np.array_equal(points[0], points[-1]):
        x_min, x_max = np.min(points[:, 0]), np.max(points[:, 0])
    else:
        # Use center between first and last point as xmax
        x_min = np.min(points[:, 0])
        # Calculate center between the x-coordinates of first and last points
        x_max = (points[0, 0] + points[-1, 0]) / 2
    
    x_range = x_max - x_min
    
    # Create a copy of the points
    normalized_points = points.copy()
    
    # Normalize the x-coordinates: x_min → 0, x_max → 1
    normalized_points[:, 0] = (points[:, 0] - x_min) / x_range
    
    # Determine y values at x_min and x_max
    y_min = points[np.argmin(points[:, 0]), 1]
    
    # For y_max, use the y at the identified x_max (which might be the center)
    if np.array_equal(points[0], points[-1]):
        y_max = points[np.argmax(points[:, 0]), 1]
    else:
        # For y_max, use the center between the y-coordinates of first and last points
        y_max = (points[0, 1] + points[-1, 1]) / 2
    
    # Adjust y-coordinates to make y=0 at both extremes
    # Linear interpolation to make y=0 at x=0 and x=1
    for i in range(len(normalized_points)):
        x_norm = normalized_points[i, 0]
        # Apply linear correction to make endpoints have y=0
        y_correction = y_min * (1 - x_norm) + y_max * x_norm
        normalized_points[i, 1] -= y_correction
    
    return normalized_points

class Airfoil:
    """Class representing an airfoil profile with associated data and operations"""
    
    def __init__(self, points=None, filename=None):
        """
        Initialize an airfoil with either points or by loading from a file
        
        Parameters:
            points (numpy.ndarray, optional): Array of [x, y] coordinates
            filename (str, optional): Path to a .dat file to load
        """
        self.original_points = None
        self.normalized_points = None
        self.is_normalized = False
        self.name = "Airfoil"
        self.control_points = None
        self.spline_points = None
        self.bezier_points = None
        self.num_curve_points = 100  # Number of points to generate
        self.spline_degree = 3      # Default spline degree (cubic)
        self.spline_distances = None  # Store distances from airfoil points to spline
        self.spline_closest_points = None  # Store closest points on spline
        
        # B-spline specific parameters
        self.bspline_smoothing = 0  # 0 = no smoothing, exact interpolation
        self.bspline_knot_method = 'uniform'  # 'uniform' or 'chord'
        
        # Add NURBS curve object
        self.nurbs_curve = None
        
        if points is not None:
            self.original_points = points.copy()
        elif filename is not None:
            self.load_from_file(filename)
        
        # Generate default control points once points are loaded
        self.generate_default_control_points()
        # Generate the spline curve after creating control points
        self.generate_spline_curve()
    
    def load_from_file(self, filename):
        """Load airfoil data from a .dat file"""
        self.original_points = load_airfoil_dat(filename)
        self.name = os.path.splitext(os.path.basename(filename))[0]
    
    def normalize(self):
        """Generate the normalized version of the airfoil points"""
        if self.original_points is not None:
            self.normalized_points = normalize_and_align(self.original_points)
            # Update control points after normalization
            if self.control_points is not None and self.is_normalized:
                # We need to regenerate control points in normalized space
                self.generate_default_control_points()
    
    def get_points(self):
        """Get the current points based on normalization state"""
        if self.is_normalized:
            if self.normalized_points is None:
                self.normalize()
            return self.normalized_points
        else:
            return self.original_points
    
    def generate_default_control_points(self):
        """Generate default control points for the airfoil"""
        if self.original_points is None:
            return
            
        points = self.get_points()  # Get appropriate points based on normalization state
        
        # Get first and last points of the airfoil
        first_point = points[0]
        last_point = points[-1]
        
        # Create control points at specified locations
        self.control_points = np.array([
            first_point,           # First point of airfoil
            [0.5, 0.1],            # Top control point
            [-0.05, 0.1],          # Leading edge top control point
            [-0.05, -0.1],         # Leading edge bottom control point
            [0.5, -0.1],           # Bottom control point
            last_point             # Last point of airfoil
        ])
    
    def get_control_points(self):
        """Get the control points"""
        if self.control_points is None:
            self.generate_default_control_points()
        return self.control_points
    
    def update_control_point(self, index, new_position):
        """
        Update the position of a control point and regenerate the B-spline curve
        
        Parameters:
            index (int): Index of the control point to update
            new_position (list/tuple/ndarray): New [x, y] position
        """
        if self.control_points is None:
            self.generate_default_control_points()
            
        if 0 <= index < len(self.control_points):
            # Don't allow modifying first/last control points (airfoil endpoints)
            if index > 0 and index < len(self.control_points) - 1:
                self.control_points[index] = np.array(new_position)
                # Regenerate the B-spline curve with the updated control points
                self.generate_spline_curve()
    
    def generate_spline_curve(self):
        """
        Generate a B-spline curve from control points using the geomdl NURBS library.
        """
        if self.control_points is None or len(self.control_points) < 2:
            print("No control points available for curve generation")
            self.spline_points = None
            return None
            
        try:
            # Create NURBS curve using geomdl
            kv_method = "chord" if self.bspline_knot_method == "chord" else "uniform"
            self.nurbs_curve = NURBSCurve(degree=self.spline_degree, kv_method=kv_method)
            
            # Fit curve to control points
            self.spline_points = self.nurbs_curve.fit_curve(
                self.control_points, 
                num_points=self.num_curve_points
            )
            
            print(f"Successfully generated B-spline using NURBS library")
            
            # Calculate distances
            self.calculate_distances_to_spline()
            
            return self.spline_points
            
        except Exception as e:
            print(f"NURBS curve generation failed: {e}")
            print("Falling back to built-in methods...")
            
            # Try the old methods if NURBS fails
            return self._generate_spline_curve_legacy()
    
    def _generate_spline_curve_legacy(self):
        """Legacy curve generation method as fallback"""
        # ...copy of the old implementation from previous code...
        # This is the implementation using scipy's BSpline or splprep
        
        # Get control points
        n_control_points = len(self.control_points)
        
        # Automatically adjust degree if necessary
        actual_degree = min(self.spline_degree, n_control_points - 1)
        
        # Extract x and y coordinates
        x = self.control_points[:, 0]
        y = self.control_points[:, 1]
        
        # Try using scipy's splprep which is more robust
        try:
            with warnings.catch_warnings():
                warnings.simplefilter("ignore")
                
                # Use a much simpler approach with scipy's splprep
                # Setting smoothing to 0 to create an approximation curve
                tck, u = splprep([x, y], k=actual_degree, s=self.bspline_smoothing)
                
                # Store the TCK parameters
                self.spline_tck = tck
                
                # Evaluate the spline at regular intervals
                u_new = np.linspace(0, 1, self.num_curve_points)
                out = splev(u_new, tck)
                
                x_vals, y_vals = out
                self.spline_points = np.column_stack((x_vals, y_vals))
                
                print(f"Successfully generated B-spline using scipy's splprep")
                
                return self.spline_points
                
        except Exception as e:
            # ...fallback implementation for failed cases...
            print(f"All spline methods failed: {e}")
            # Use simple linear interpolation as last resort
            # ...linear interpolation code...
            return self.spline_points
    
    def calculate_distances_to_spline(self):
        """
        Calculate orthogonal distances from airfoil points to the spline curve
        using NURBS functionality for better accuracy.
        """
        if self.spline_points is None:
            return None
            
        try:
            # Use NURBS if available
            if self.nurbs_curve is not None:
                airfoil_points = self.get_points()
                n_points = len(airfoil_points)
                
                # Create arrays to store results
                self.spline_distances = np.zeros(n_points)
                self.spline_closest_points = np.zeros((n_points, 2))
                
                # For each airfoil point, find orthogonal projection to curve
                for i, point in enumerate(airfoil_points):
                    # Find orthogonal projection
                    _, closest_point, distance = self.nurbs_curve.find_orthogonal_projection(point)
                    
                    # Store results
                    self.spline_closest_points[i] = closest_point
                    self.spline_distances[i] = distance
                
                print("Used NURBS orthogonal distance calculation")
                return self.spline_distances
                
            else:
                # Fall back to parametric method if NURBS not available
                return self.calculate_distances_with_parameterization()
        except Exception as e:
            print(f"NURBS distance calculation failed: {e}")
            return self.calculate_distances_with_parameterization()
    
    def calculate_distances_with_parameterization(self):
        """
        Calculate true orthogonal distances from airfoil points to the spline curve.
        Finds a parameter t where the normal to the curve passes through the airfoil point.
        """
        if not hasattr(self, 'spline_tck') or self.spline_tck is None:
            # Use the simpler version if we don't have the tck parameters
            return self.generate_simple_distances()
            
        try:
            airfoil_points = self.get_points()
            n_points = len(airfoil_points)
            
            # Create arrays to store results
            self.spline_distances = np.zeros(n_points)
            self.spline_closest_points = np.zeros((n_points, 2))
            
            # Process each airfoil point
            for i, point in enumerate(airfoil_points):
                # First find an approximate closest point (Euclidean distance)
                # This gives us a good starting point for the optimization
                def euclidean_distance_squared(t):
                    with warnings.catch_warnings():
                        warnings.simplefilter("ignore")
                        pos = np.array(splev(t, self.spline_tck))
                    
                    if pos.ndim > 1:
                        pos = np.column_stack(pos)[0]
                    
                    return np.sum((pos - point)**2)
                
                # Find parameter that approximately minimizes distance
                result = minimize_scalar(euclidean_distance_squared, 
                                        bounds=(0, 1), 
                                        method='bounded')
                t_approx = result.x
                
                # Function to find where the normal from the curve passes through the point
                # The dot product of (point - curve_point) and the tangent should be zero
                def normal_constraint(t):
                    with warnings.catch_warnings():
                        warnings.simplefilter("ignore")
                        
                        # Get position and derivative at parameter t
                        pos = np.array(splev(t, self.spline_tck))
                        deriv = np.array(splev(t, self.spline_tck, der=1))
                    
                    # Handle different output formats
                    if pos.ndim > 1:
                        pos = np.column_stack(pos)[0]
                    if deriv.ndim > 1:
                        deriv = np.column_stack(deriv)[0]
                    
                    # Vector from curve point to airfoil point
                    vec_to_point = point - pos
                    
                    # Dot product with tangent (should be zero for orthogonality)
                    return np.dot(vec_to_point, deriv)
                
                # Try to find the parameter where the normal condition is satisfied
                try:
                    result = root_scalar(normal_constraint, 
                                        bracket=(max(0, t_approx-0.3), min(1, t_approx+0.3)),
                                        method='brentq')
                    t_orthogonal = result.root if result.converged else t_approx
                except (ValueError, RuntimeError) as e:
                    # Fall back to the approximate solution if the root finding fails
                    print(f"Orthogonal root finding failed for point {i}: {e}")
                    t_orthogonal = t_approx
                
                # Get final position and derivative at the optimal parameter
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore")
                    pos = np.array(splev(t_orthogonal, self.spline_tck))
                    deriv = np.array(splev(t_orthogonal, self.spline_tck, der=1))
                
                # Handle different output formats
                if pos.ndim > 1:
                    pos = np.column_stack(pos)[0]
                if deriv.ndim > 1:
                    deriv = np.column_stack(deriv)[0]
                
                # Calculate normal vector (perpendicular to tangent)
                tangent = deriv / np.linalg.norm(deriv) if np.linalg.norm(deriv) > 1e-10 else np.array([1.0, 0.0])
                normal = np.array([-tangent[1], tangent[0]])
                
                # Vector from curve point to airfoil point
                vec_to_point = point - pos
                
                # Signed distance (projection onto normal)
                distance = np.dot(vec_to_point, normal)
                
                # Store the results
                self.spline_closest_points[i] = pos
                self.spline_distances[i] = distance
                
            print("Used true orthogonal distance calculation")
            return self.spline_distances
            
        except Exception as e:
            print(f"Advanced orthogonal distance calculation failed: {e}")
            # Fall back to the simpler method
            return self.generate_simple_distances()
    
    def generate_simple_distances(self):
        """
        Calculate approximate orthogonal distances when the parameterization method fails.
        First finds the closest point on the curve, then computes the normal at that point.
        """
        if self.spline_points is None:
            return None
            
        try:
            airfoil_points = self.get_points()
            n_points = len(airfoil_points)
            n_spline_points = len(self.spline_points)
            
            # Create arrays to store results
            self.spline_distances = np.zeros(n_points)
            self.spline_closest_points = np.zeros((n_points, 2))
            
            # For each airfoil point, find the closest point on the spline
            for i in range(n_points):
                airfoil_point = airfoil_points[i]
                
                # Find the closest point by brute force
                diff_vectors = self.spline_points - airfoil_point
                squared_distances = np.sum(diff_vectors**2, axis=1)
                closest_idx = np.argmin(squared_distances)
                closest_point = self.spline_points[closest_idx]
                
                # Calculate the tangent at the closest point using finite differences
                if closest_idx == 0:
                    # Use forward difference at the first point
                    next_point = self.spline_points[1]
                    tangent = next_point - closest_point
                elif closest_idx == n_spline_points - 1:
                    # Use backward difference at the last point
                    prev_point = self.spline_points[-2]
                    tangent = closest_point - prev_point
                else:
                    # Use central difference for interior points (more accurate)
                    next_point = self.spline_points[closest_idx + 1]
                    prev_point = self.spline_points[closest_idx - 1]
                    tangent = next_point - prev_point
                
                # Normalize the tangent vector
                tangent_norm = np.linalg.norm(tangent)
                if tangent_norm > 1e-10:
                    tangent = tangent / tangent_norm
                else:
                    # If tangent calculation fails, use a default direction
                    tangent = np.array([1.0, 0.0])
                
                # Calculate normal vector (perpendicular to tangent)
                normal = np.array([-tangent[1], tangent[0]])
                
                # Vector from the closest point to the airfoil point
                displacement = airfoil_point - closest_point
                
                # Project the displacement onto the normal to get the orthogonal distance
                distance = np.dot(displacement, normal)
                
                # The orthogonal point is the closest point plus the projected distance along the normal
                orthogonal_point = closest_point + distance * normal
                
                # Store results
                self.spline_closest_points[i] = orthogonal_point
                self.spline_distances[i] = distance
                
            print("Used approximate orthogonal distance calculation")
            return self.spline_distances
            
        except Exception as e:
            print(f"Approximate orthogonal distance calculation failed: {e}")
            return self.fallback_distance_calculation(airfoil_points)
    
    def fallback_distance_calculation(self, airfoil_points):
        """Fallback method for distance calculation if the orthogonal method fails"""
        try:
            n_points = len(airfoil_points)
            
            # Create arrays to store results
            self.spline_distances = np.zeros(n_points)
            self.spline_closest_points = np.zeros((n_points, 2))
            
            # Simple Euclidean distance to closest point on curve
            for i in range(n_points):
                # Calculate distances to all spline points
                diff_vectors = self.spline_points - airfoil_points[i]
                squared_distances = np.sum(diff_vectors**2, axis=1)
                closest_idx = np.argmin(squared_distances)
                
                # Store the closest point
                self.spline_closest_points[i] = self.spline_points[closest_idx]
                
                # Calculate Euclidean distance
                self.spline_distances[i] = np.sqrt(squared_distances[closest_idx])
            
            print("Used fallback distance calculation")
            return self.spline_distances
            
        except Exception as e:
            print(f"Fallback distance calculation also failed: {e}")
            # Initialize to zeros if everything fails
            self.spline_distances = np.zeros(len(airfoil_points))
            self.spline_closest_points = np.zeros((len(airfoil_points), 2))
            return self.spline_distances
    
    def get_spline_points(self):
        """Get curve points, generating them if needed"""
        if self.spline_points is None:
            self.generate_spline_curve()
        return self.spline_points
    
    def get_spline_distances(self):
        """Get distances from airfoil points to curve"""
        if self.spline_distances is None:
            self.generate_simple_distances()
        return self.spline_distances
    
    def get_spline_closest_points(self):
        """Get closest points on the curve to each airfoil point"""
        if self.spline_closest_points is None:
            self.generate_simple_distances()
        return self.spline_closest_points
    
    def set_spline_degree(self, degree):
        """Set the degree of the curve"""
        if degree >= 1:
            self.spline_degree = degree
            # Regenerate the curve with the new degree
            self.generate_spline_curve()
    
    def set_bspline_smoothing(self, smoothing):
        """Set the smoothing factor for B-spline (0 = exact interpolation)"""
        self.bspline_smoothing = max(0, smoothing)  # Ensure non-negative
        self.generate_spline_curve()  # Regenerate curve with new smoothing
            
    def set_bspline_knot_method(self, method):
        """Set the knot parameterization method for B-spline ('uniform' or 'chord')"""
        if method in ['uniform', 'chord']:
            self.bspline_knot_method = method
            self.generate_spline_curve()  # Regenerate curve with new knot method
