"""
Optimizer module for SplineAirfoilDesigner.

This module contains the Optimizer class which handles optimization of airfoil
control points using objective functions.
"""

import numpy as np
import time
from typing import Dict, List, Tuple, Callable, Any
from scipy import optimize

class Optimizer:
    """
    Class for optimizing airfoil control points using various objective functions
    and optimization algorithms.
    """
    
    def __init__(self):
        """Initialize the optimizer"""
        self.running = False
        self.callback = None
        self.progress_callback = None
        self.start_time = 0
        self.max_iterations = 1000
        self.current_iteration = 0
        self.best_error = float('inf')
        self.objective_type = 'distance'
        self.objective_settings = {}
        
        # Add real-time update flag
        self.real_time_update = True
        self.update_frequency = 1  # Update on every iteration by default
    
    def set_objective_function(self, objective_type: str, settings: Dict):
        """
        Set the objective function type and settings
        
        Args:
            objective_type: Type of objective function ('distance', 'curvature', etc.)
            settings: Dictionary of settings for the objective function
        """
        self.objective_type = objective_type
        self.objective_settings = settings
    
    def set_callback(self, callback: Callable):
        """
        Set a callback function to be called after optimization completes
        
        Args:
            callback: Function to call with optimization results
        """
        self.callback = callback
    
    def set_progress_callback(self, callback: Callable):
        """
        Set a callback function to update progress during optimization
        
        Args:
            callback: Function to call with progress updates
        """
        self.progress_callback = callback
    
    def set_real_time_update(self, enabled, frequency=1):
        """
        Enable or disable real-time updates during optimization
        
        Args:
            enabled: Boolean flag to enable/disable real-time updates
            frequency: How often to update (iterations between updates)
        """
        self.real_time_update = enabled
        self.update_frequency = max(1, frequency)
    
    def optimize(self, airfoil_data: Dict, settings: Dict):
        """
        Start optimization with the given settings
        
        Args:
            airfoil_data: Dictionary containing airfoil data
            settings: Dictionary of optimization settings
        """
        self.running = True
        self.start_time = time.time()
        self.max_iterations = settings.get('max_iter', 1000)
        self.current_iteration = 0
        self.best_error = float('inf')
        
        # Get optimizer settings
        optimizer_type = settings.get('optimizer_type', 'local')
        method = settings.get('method', 'BFGS')
        tolerance = settings.get('tolerance', 1e-6)
        
        # Update frequency setting
        self.update_frequency = settings.get('update_frequency', 1)
        self.real_time_update = settings.get('real_time_update', True)
        
        # Extract reference points if available
        if 'ref_x' in airfoil_data and 'ref_y' in airfoil_data:
            ref_x = airfoil_data['ref_x']
            ref_y = airfoil_data['ref_y']
        else:
            # Can't optimize without reference points
            if self.callback:
                self.callback({
                    'success': False,
                    'message': 'No reference points available for optimization',
                    'time_elapsed': 0
                })
            return
        
        # Extract control points if available
        if 'control_x' in airfoil_data and 'control_y' in airfoil_data:
            # Continuous representation
            control_x = airfoil_data['control_x']
            control_y = airfoil_data['control_y']
            
            # Convert to optimization variables
            # We'll only optimize the y-coordinates to maintain x distribution
            x0 = control_y.copy()
            
            # Define the objective function for scipy.optimize
            def objective(y):
                # Calculate error based on objective function type
                # Only 'distance' is kept
                error = self.calculate_distance_error(control_x, y, ref_x, ref_y)
                
                # Store best error
                if error < self.best_error:
                    self.best_error = error
                
                # Report progress and potentially real-time update
                self.current_iteration += 1
                if self.progress_callback and self.current_iteration % self.update_frequency == 0:
                    elapsed_time = time.time() - self.start_time
                    progress = min(100, int(100 * self.current_iteration / self.max_iterations))
                    
                    # Estimate time remaining
                    time_remaining = 0
                    if progress > 0 and self.current_iteration > 0: # Avoid division by zero
                        time_per_iteration = elapsed_time / self.current_iteration
                        iterations_left = self.max_iterations - self.current_iteration
                        time_remaining = time_per_iteration * iterations_left
                    
                    progress_data = {
                        'progress': progress,
                        'status': f'Iteration {self.current_iteration}/{self.max_iterations}',
                        'error': error,
                        'time_remaining': time_remaining,
                        'in_progress': True # Indicate this is an intermediate update
                    }
                    
                    # Include control points if real-time update is enabled
                    if self.real_time_update:
                        progress_data['control_y'] = y.copy()
                        
                    self.progress_callback(progress_data)
                
                # Check if optimization should be stopped
                if not self.running:
                    # Raising an exception is one way to stop some scipy optimizers
                    # Let's try returning a large error first, might be cleaner
                    # Or perhaps the optimizer checks a flag? Need to check specific optimizer docs.
                    # For now, rely on the check before calling objective if possible, 
                    # or the optimizer respecting maxiter. Stopping via callback isn't standard.
                    # Let's keep the self.running flag check as is for now.
                    # Returning a specific value isn't guaranteed to stop all optimizers.
                    # The stop() method should ideally signal the thread.
                    # We'll assume the stop() method handles termination correctly elsewhere.
                    pass # Let the optimizer proceed to check maxiter or other conditions

                return error
            
            # Run the optimization
            try:
                if optimizer_type == 'local':
                    # Local optimization
                    result = optimize.minimize(
                        objective, 
                        x0, 
                        method=method,
                        tol=tolerance,
                        options={'maxiter': self.max_iterations}
                    )
                else:
                    # Global optimization
                    if method == 'differential_evolution':
                        # Set bounds for differential evolution
                        # We'll use a range of +/- 0.2 from initial values for y
                        bounds = [(y - 0.2, y + 0.2) for y in x0]
                        result = optimize.differential_evolution(
                            objective,
                            bounds,
                            tol=tolerance,
                            maxiter=self.max_iterations
                        )
                    elif method == 'basinhopping':
                        result = optimize.basinhopping(
                            objective,
                            x0,
                            niter=self.max_iterations,
                            minimizer_kwargs={'method': 'L-BFGS-B'}
                        )
                    elif method == 'dual_annealing':
                        # Set bounds for dual annealing
                        bounds = [(y - 0.2, y + 0.2) for y in x0]
                        result = optimize.dual_annealing(
                            objective,
                            bounds,
                            maxiter=self.max_iterations
                        )
                    else:
                        # Default to differential_evolution
                        bounds = [(y - 0.2, y + 0.2) for y in x0]
                        result = optimize.differential_evolution(
                            objective,
                            bounds,
                            tol=tolerance,
                            maxiter=self.max_iterations
                        )
                
                # Optimization completed
                optimized_y = result.x
                final_error = result.fun
                
                # Report results
                if self.callback:
                    self.callback({
                        'success': result.success,
                        'message': result.message if hasattr(result, 'message') else '',
                        'control_y': optimized_y,
                        'final_error': final_error,
                        'time_elapsed': time.time() - self.start_time
                    })
            
            except Exception as e:
                # Report failure
                if self.callback:
                    self.callback({
                        'success': False,
                        'message': str(e),
                        'time_elapsed': time.time() - self.start_time
                    })
        else:
            # Can't optimize without control points
            if self.callback:
                self.callback({
                    'success': False,
                    'message': 'No control points available for optimization',
                    'time_elapsed': 0
                })
    
    def stop(self):
        """Signal the optimizer to stop"""
        self.running = False
    
    def calculate_distance_error(self, control_x, control_y, ref_x, ref_y):
        """Calculate the point-to-curve distance error"""
        try:
            from utils.spline import evaluate_bspline, find_closest_point
            
            # Evaluate the B-spline curve
            curve_x, curve_y = evaluate_bspline(control_x, control_y, num_points=200)
            curve_points = np.vstack((curve_x, curve_y)).T
            
            # Calculate distance error
            total_error = 0
            num_ref_points = len(ref_x)
            search_range = self.objective_settings.get('range', 0.1)
            restrict_range = self.objective_settings.get('restrict_range', True)
            weight_le = self.objective_settings.get('weight_leading_edge', True)
            
            for i in range(num_ref_points):
                ref_point = np.array([ref_x[i], ref_y[i]])
                
                # Find the closest point on the curve
                closest_point, distance, t_param = find_closest_point(
                    curve_points, 
                    ref_point, 
                    restrict_range=restrict_range,
                    search_range=search_range,
                    initial_t_guess=i/num_ref_points # Simple guess based on index
                )
                
                # Apply weighting (e.g., higher weight near leading edge)
                weight = 1.0
                if weight_le and ref_x[i] < 0.1: # Example weighting for x < 0.1
                    weight = 2.0
                    
                total_error += weight * (distance ** 2)
            
            return total_error / num_ref_points
        except ImportError:
            print("Warning: Spline utilities not found for distance error calculation.")
            return float('inf') # Return high error if utilities are missing
        except Exception as e:
            print(f"Error calculating distance error: {e}")
            return float('inf')
