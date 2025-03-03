"""
Utility functions for calculating metrics of curve quality
"""

import numpy as np
from matplotlib import pyplot as plt

class CurveMetrics:
    """Class for calculating and visualizing metrics related to curve quality"""
    
    @staticmethod
    def calculate_error_statistics(distances):
        """Calculate error statistics from distance array"""
        if distances is None or len(distances) == 0:
            return {
                'max': 0,
                'mean': 0,
                'rms': 0,
                'std': 0
            }
            
        abs_distances = np.abs(distances)
        return {
            'max': np.max(abs_distances),
            'mean': np.mean(abs_distances),
            'rms': np.sqrt(np.mean(np.square(distances))),
            'std': np.std(abs_distances)
        }
    
    @staticmethod
    def plot_distance_histogram(distances, ax=None, color='blue', bins=20):
        """Plot a histogram of distances"""
        if ax is None:
            fig, ax = plt.subplots()
            
        if distances is None or len(distances) == 0:
            return ax
            
        ax.hist(distances, bins=bins, color=color, alpha=0.7)
        ax.set_xlabel('Distance')
        ax.set_ylabel('Frequency')
        ax.set_title('Distance Distribution')
        
        return ax
        
    @staticmethod
    def calculate_curvature(points):
        """Calculate the curvature at each point of a curve"""
        if points is None or len(points) < 3:
            return None
            
        # Get first derivatives
        dx_dt = np.gradient(points[:, 0])
        dy_dt = np.gradient(points[:, 1])
        
        # Get second derivatives
        d2x_dt2 = np.gradient(dx_dt)
        d2y_dt2 = np.gradient(dy_dt)
        
        # Calculate curvature
        curvature = np.abs(dx_dt * d2y_dt2 - dy_dt * d2x_dt2) / (dx_dt**2 + dy_dt**2)**1.5
        
        return curvature
        
    @staticmethod
    def plot_curvature_profile(points, ax=None, color='green'):
        """Plot the curvature profile along a curve"""
        if ax is None:
            fig, ax = plt.subplots()
            
        curvature = CurveMetrics.calculate_curvature(points)
        if curvature is None:
            return ax
            
        ax.plot(range(len(curvature)), curvature, color=color)
        ax.set_xlabel('Point Index')
        ax.set_ylabel('Curvature')
        ax.set_title('Curvature Profile')
        
        return ax
