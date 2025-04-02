"""
Airfoil model for SplineAirfoilDesigner.

This module contains the AirfoilModel class which represents an airfoil and its
properties including control points, reference points, etc.
"""

import numpy as np
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple, Union, Any

class AirfoilModel:
    """
    Represents an airfoil with its control points, reference points, and other properties.
    """
    
    def __init__(self, name: str):
        """
        Initialize a new airfoil model.
        
        Args:
            name: The name of the airfoil
        """
        self.name = name
        self.visible = True
        
        # Control points (can be continuous or separate upper/lower)
        self.control_points = {
            'control_x': np.array([]),
            'control_y': np.array([]),
            'control_x_upper': np.array([]),
            'control_y_upper': np.array([]),
            'control_x_lower': np.array([]),
            'control_y_lower': np.array([])
        }
        
        # Control points for multi-segment representation
        self.segments = {}  # Will contain control_x_segment_N, control_y_segment_N arrays
        
        # Reference points (from data files)
        self.reference_points = {
            'x': np.array([]),
            'y': np.array([])
        }
        
        # Optimization settings
        self.objective_settings = {}
        
    @classmethod
    def create_empty_airfoil(cls, name: str, num_points: int = 16) -> 'AirfoilModel':
        """
        Create an empty airfoil with a straight line.
        
        Args:
            name: Name for the new airfoil
            num_points: Number of control points to generate
            
        Returns:
            A new AirfoilModel instance with a straight line
        """
        airfoil = cls(name)
        
        x = np.linspace(0, 1, num_points)
        y = np.zeros_like(x)
        
        airfoil.control_points['control_x'] = x
        airfoil.control_points['control_y'] = y
        
        return airfoil
    
    def update_control_points(self, control_points: Dict[str, List[float]]):
        """
        Update the control points for this airfoil.
        
        Args:
            control_points: Dictionary containing control point arrays
        """
        # Update all control point arrays that are present in the input
        for key, value in control_points.items():
            if key in self.control_points or key.startswith('control_x_segment_') or key.startswith('control_y_segment_'):
                # Convert to numpy array if needed
                if not isinstance(value, np.ndarray):
                    value = np.array(value)
                
                # Store in the appropriate collection
                if key.startswith('control_x_segment_') or key.startswith('control_y_segment_'):
                    self.segments[key] = value
                else:
                    self.control_points[key] = value
    
    def update_reference_points(self, x: np.ndarray, y: np.ndarray):
        """
        Update the reference points for this airfoil.
        
        Args:
            x: X coordinates of reference points
            y: Y coordinates of reference points
        """
        self.reference_points['x'] = x
        self.reference_points['y'] = y
    
    def get_all_data(self) -> Dict[str, Any]:
        """
        Get all airfoil data as a dictionary (for backward compatibility).
        
        Returns:
            Dictionary containing all airfoil data
        """
        data = {
            'visible': self.visible,
            **self.control_points,
            **self.segments,
            'ref_x': self.reference_points['x'],
            'ref_y': self.reference_points['y']
        }
        
        if self.objective_settings:
            data['objective_settings'] = self.objective_settings
            
        return data
