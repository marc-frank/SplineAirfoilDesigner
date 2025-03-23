"""
I/O utility functions for SplineAirfoilDesigner.

This module contains functions for reading and writing airfoil data files
in various formats.
"""

import os
import numpy as np
from typing import Tuple, Dict, List, Optional, Union

def read_dat_file(file_path: str) -> Tuple[np.ndarray, np.ndarray]:
    """
    Read airfoil coordinates from a .dat file (Selig or Lednicer format)
    
    Args:
        file_path: Path to the .dat file
        
    Returns:
        Tuple of (x, y) coordinate arrays
    """
    if not os.path.exists(file_path):
        raise FileNotFoundError(f"File not found: {file_path}")
    
    try:
        # Read all lines from the file
        with open(file_path, 'r') as f:
            lines = f.readlines()
        
        # Skip header lines and identify data lines
        data_lines = []
        for line in lines:
            line = line.strip()
            if not line:
                continue
            if line.startswith('#'):
                continue
            # Try to parse as x,y coordinates
            try:
                parts = line.split()
                float(parts[0])  # Just to test if it's a number
                float(parts[1])  # Just to test if it's a number
                data_lines.append(line)
            except (ValueError, IndexError):
                # Not a data line, skip it
                continue
        
        # Parse coordinates
        x_coords = []
        y_coords = []
        
        for line in data_lines:
            parts = line.split()
            x_coords.append(float(parts[0]))
            y_coords.append(float(parts[1]))
        
        # Convert to numpy arrays
        x = np.array(x_coords)
        y = np.array(y_coords)
        
        return x, y
    
    except Exception as e:
        raise IOError(f"Error reading airfoil data from {file_path}: {e}")

def write_dat_file(file_path: str, x: np.ndarray, y: np.ndarray, 
                   name: Optional[str] = None, precision: int = 6) -> None:
    """
    Write airfoil coordinates to a .dat file in Selig format
    
    Args:
        file_path: Path where the .dat file will be saved
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        name: Optional name for the airfoil (used in header)
        precision: Number of decimal places for coordinate values
    """
    try:
        with open(file_path, 'w') as f:
            # Write header
            if name:
                f.write(f"{name}\n")
            else:
                # Extract filename without extension as airfoil name
                basename = os.path.basename(file_path)
                airfoil_name = os.path.splitext(basename)[0]
                f.write(f"{airfoil_name}\n")
            
            # Write coordinates
            for i in range(len(x)):
                f.write(f"{x[i]:.{precision}f}  {y[i]:.{precision}f}\n")
    
    except Exception as e:
        raise IOError(f"Error writing airfoil data to {file_path}: {e}")

def export_to_csv(file_path: str, airfoil_data: Dict) -> None:
    """
    Export airfoil data to a CSV file
    
    Args:
        file_path: Path where the CSV file will be saved
        airfoil_data: Dictionary containing airfoil data
    """
    try:
        with open(file_path, 'w') as f:
            # Write header
            f.write("# Airfoil data exported from SplineAirfoilDesigner\n")
            
            # Determine what data is available
            has_control_points = ('control_x' in airfoil_data and 'control_y' in airfoil_data)
            has_upper_lower = ('control_x_upper' in airfoil_data and 'control_y_upper' in airfoil_data and
                             'control_x_lower' in airfoil_data and 'control_y_lower' in airfoil_data)
            has_segments = any(key.startswith('control_x_segment_') for key in airfoil_data.keys())
            has_reference = ('ref_x' in airfoil_data and 'ref_y' in airfoil_data)
            
            # Write control points (continuous representation)
            if has_control_points:
                f.write("\n# Control points (continuous)\n")
                f.write("x,y\n")
                for i in range(len(airfoil_data['control_x'])):
                    f.write(f"{airfoil_data['control_x'][i]},{airfoil_data['control_y'][i]}\n")
            
            # Write upper/lower control points
            if has_upper_lower:
                f.write("\n# Upper surface control points\n")
                f.write("x,y\n")
                for i in range(len(airfoil_data['control_x_upper'])):
                    f.write(f"{airfoil_data['control_x_upper'][i]},{airfoil_data['control_y_upper'][i]}\n")
                
                f.write("\n# Lower surface control points\n")
                f.write("x,y\n")
                for i in range(len(airfoil_data['control_x_lower'])):
                    f.write(f"{airfoil_data['control_x_lower'][i]},{airfoil_data['control_y_lower'][i]}\n")
            
            # Write segment control points
            if has_segments:
                segment_indices = []
                for key in airfoil_data.keys():
                    if key.startswith('control_x_segment_'):
                        try:
                            idx = int(key.split('_')[-1])
                            segment_indices.append(idx)
                        except:
                            pass
                
                for idx in sorted(segment_indices):
                    x_key = f'control_x_segment_{idx}'
                    y_key = f'control_y_segment_{idx}'
                    
                    if x_key in airfoil_data and y_key in airfoil_data:
                        f.write(f"\n# Segment {idx} control points\n")
                        f.write("x,y\n")
                        for i in range(len(airfoil_data[x_key])):
                            f.write(f"{airfoil_data[x_key][i]},{airfoil_data[y_key][i]}\n")
            
            # Write reference points
            if has_reference:
                f.write("\n# Reference points\n")
                f.write("x,y\n")
                for i in range(len(airfoil_data['ref_x'])):
                    f.write(f"{airfoil_data['ref_x'][i]},{airfoil_data['ref_y'][i]}\n")
    
    except Exception as e:
        raise IOError(f"Error exporting airfoil data to CSV {file_path}: {e}")

def export_to_dxf(file_path: str, airfoil_data: Dict) -> None:
    """
    Export airfoil curve to a DXF file (2D drawing format)
    
    Args:
        file_path: Path where the DXF file will be saved
        airfoil_data: Dictionary containing airfoil data
    """
    try:
        # This is a minimal DXF export implementation 
        # For production use, consider using a library like ezdxf
        
        with open(file_path, 'w') as f:
            # Write DXF header
            f.write("0\nSECTION\n")
            f.write("2\nHEADER\n")
            f.write("0\nENDSEC\n")
            
            # Write entities section
            f.write("0\nSECTION\n")
            f.write("2\nENTITIES\n")
            
            # Determine which representation to use
            # Prioritize control points over reference points
            if 'control_x' in airfoil_data and 'control_y' in airfoil_data:
                x = airfoil_data['control_x']
                y = airfoil_data['control_y']
            elif 'ref_x' in airfoil_data and 'ref_y' in airfoil_data:
                x = airfoil_data['ref_x']
                y = airfoil_data['ref_y']
            else:
                raise ValueError("No valid coordinate data found for DXF export")
            
            # Write polyline as a series of line segments
            for i in range(len(x)-1):
                # Start a line entity
                f.write("0\nLINE\n")
                f.write("8\nAirfoil\n")  # Layer name
                
                # Start point
                f.write("10\n{:.6f}\n".format(float(x[i])))
                f.write("20\n{:.6f}\n".format(float(y[i])))
                f.write("30\n0.0\n")  # Z coordinate
                
                # End point
                f.write("11\n{:.6f}\n".format(float(x[i+1])))
                f.write("21\n{:.6f}\n".format(float(y[i+1])))
                f.write("31\n0.0\n")  # Z coordinate
            
            # Close the polyline by connecting last point to first point
            f.write("0\nLINE\n")
            f.write("8\nAirfoil\n")  # Layer name
            
            # Start point (last point)
            f.write("10\n{:.6f}\n".format(float(x[-1])))
            f.write("20\n{:.6f}\n".format(float(y[-1])))
            f.write("30\n0.0\n")  # Z coordinate
            
            # End point (first point)
            f.write("11\n{:.6f}\n".format(float(x[0])))
            f.write("21\n{:.6f}\n".format(float(y[0])))
            f.write("31\n0.0\n")  # Z coordinate
            
            # End entities section
            f.write("0\nENDSEC\n")
            
            # End of file
            f.write("0\nEOF\n")
    
    except Exception as e:
        raise IOError(f"Error exporting airfoil data to DXF {file_path}: {e}")
