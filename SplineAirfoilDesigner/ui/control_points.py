"""
Control points widget module for SplineAirfoilDesigner.

This module contains the ControlPointsTableWidget class which provides the table
for displaying and editing control points for airfoils.
"""

import numpy as np
from PyQt5.QtWidgets import (QTableWidget, QTableWidgetItem, QHeaderView,
                           QWidget, QVBoxLayout, QHBoxLayout, QLabel, QSpinBox) # Added imports
from PyQt5.QtCore import pyqtSignal, Qt

class ControlPointsTableWidget(QWidget): # Changed base class to QWidget
    """Widget containing the table for editing control points"""

    control_points_changed = pyqtSignal(dict)

    def __init__(self):
        super().__init__()

        # Main layout for this widget
        main_layout = QVBoxLayout()
        self.setLayout(main_layout)

        # --- Control Points Table ---
        self.table = QTableWidget() # Create table internally
        main_layout.addWidget(self.table)

        # Set default to continuous curve mode
        self.curve_mode = "continuous"  # "continuous" or "separate"

        # Set up the table with 2 columns initially (X, Y for continuous curve)
        self.table.setColumnCount(2)
        self.table.setHorizontalHeaderLabels(['X', 'Y'])

        # Set the columns to stretch to fill the available space
        header = self.table.horizontalHeader()
        for i in range(2):
            header.setSectionResizeMode(i, QHeaderView.Stretch)

        # Connect the cellChanged signal to update control points
        self.table.cellChanged.connect(self.on_cell_changed)

        # Flag to prevent recursive signal handling when updating table
        self.updating_table = False

    def set_curve_mode(self, mode):
        """Set the curve mode (continuous or separate upper/lower)"""
        if mode not in ["continuous", "separate"]:
            return
        
        if self.curve_mode == mode:
            return

        self.curve_mode = mode
        self.updating_table = True

        if mode == "continuous":
            # Change to 2 columns (X, Y)
            self.table.setColumnCount(2)
            self.table.setHorizontalHeaderLabels(['X', 'Y'])
        else:  # separate mode
            # Change to 4 columns (X Upper, Y Upper, X Lower, Y Lower)
            self.table.setColumnCount(4)
            self.table.setHorizontalHeaderLabels(['X Upper', 'Y Upper', 'X Lower', 'Y Lower'])

        # Update the header to stretch
        header = self.table.horizontalHeader()
        for i in range(self.table.columnCount()):
            header.setSectionResizeMode(i, QHeaderView.Stretch)

        self.updating_table = False
        # Re-populate table with current data in the new mode
        # self.update_control_points(self.current_airfoil_data) # Need a way to access current data

    def update_control_points(self, airfoil_data):
        """
        Update the table with control points from the current airfoil
        
        Parameters:
        airfoil_data (dict): Dictionary with control point arrays
        """
        # Store current data for potential mode switch repopulation
        self.current_airfoil_data = airfoil_data

        # Set the updating flag to prevent triggering cellChanged signals
        self.updating_table = True

        if self.curve_mode == "continuous":
            # Get control points data for continuous curve
            x = airfoil_data.get('control_x', [])
            y = airfoil_data.get('control_y', [])
            
            # If data is in separate format, convert to continuous
            if len(x) == 0 and len(y) == 0:  # Use length instead of truthiness for numpy arrays
                x_upper = airfoil_data.get('control_x_upper', [])
                y_upper = airfoil_data.get('control_y_upper', [])
                x_lower = airfoil_data.get('control_x_lower', [])
                y_lower = airfoil_data.get('control_y_lower', [])
                
                # Convert to continuous format (if data exists)
                if len(x_upper) > 0 and len(y_upper) > 0 and len(x_lower) > 0 and len(y_lower) > 0:
                    # Concatenate upper curve (reversed) and lower curve
                    x = np.concatenate([x_upper[::-1], x_lower[1:]])
                    y = np.concatenate([y_upper[::-1], y_lower[1:]])
            
            # Set up the table for continuous mode
            self.table.setColumnCount(2)
            self.table.setHorizontalHeaderLabels(['X', 'Y'])

            # Calculate number of points
            num_points = len(x)

            # Set the number of rows
            self.table.setRowCount(num_points)

            # Fill the table with control point values
            for i in range(num_points):
                if i < len(x):
                    self.table.setItem(i, 0, QTableWidgetItem(f"{x[i]:.6f}"))
                else:
                    self.table.setItem(i, 0, QTableWidgetItem(""))

                if i < len(y):
                    self.table.setItem(i, 1, QTableWidgetItem(f"{y[i]:.6f}"))
                else:
                    self.table.setItem(i, 1, QTableWidgetItem(""))

        else:  # separate mode
            # Get control points data
            x_upper = airfoil_data.get('control_x_upper', [])
            y_upper = airfoil_data.get('control_y_upper', [])
            x_lower = airfoil_data.get('control_x_lower', [])
            y_lower = airfoil_data.get('control_y_lower', [])
            
            # If data is in continuous format, convert to separate
            if len(x_upper) == 0 and len(y_upper) == 0 and len(x_lower) == 0 and len(y_lower) == 0:
                x = airfoil_data.get('control_x', [])
                y = airfoil_data.get('control_y', [])
                
                # Split into upper and lower curves (if data exists)
                if len(x) > 0 and len(y) > 0:
                    # Find the leading edge (minimum x)
                    le_idx = np.argmin(x)
                    
                    # Split at the leading edge
                    x_upper = x[:le_idx+1][::-1]  # Reverse to go from LE to TE
                    y_upper = y[:le_idx+1][::-1]
                    x_lower = x[le_idx:]          # LE to TE
                    y_lower = y[le_idx:]
            
            # Set up the table for separate mode
            self.table.setColumnCount(4)
            self.table.setHorizontalHeaderLabels(['X Upper', 'Y Upper', 'X Lower', 'Y Lower'])

            # Calculate the maximum number of points (rows needed)
            num_rows = max(len(x_upper), len(x_lower))
            self.table.setRowCount(num_rows)

            # Fill the table
            for i in range(num_rows):
                if i < len(x_upper):
                    self.table.setItem(i, 0, QTableWidgetItem(f"{x_upper[i]:.6f}"))
                else:
                    self.table.setItem(i, 0, QTableWidgetItem(""))

                if i < len(y_upper):
                    self.table.setItem(i, 1, QTableWidgetItem(f"{y_upper[i]:.6f}"))
                else:
                    self.table.setItem(i, 1, QTableWidgetItem(""))

                if i < len(x_lower):
                    self.table.setItem(i, 2, QTableWidgetItem(f"{x_lower[i]:.6f}"))
                else:
                    self.table.setItem(i, 2, QTableWidgetItem(""))

                if i < len(y_lower):
                    self.table.setItem(i, 3, QTableWidgetItem(f"{y_lower[i]:.6f}"))
                else:
                    self.table.setItem(i, 3, QTableWidgetItem(""))

        # Reset the updating flag
        self.updating_table = False

    def on_cell_changed(self, row, column):
        """Handle user edits to control point values in the table."""
        # Prevent recursive calls if the table is being updated programmatically
        if self.updating_table:
            return

        control_points = {}
        num_rows = self.table.rowCount()

        try:
            if self.curve_mode == "continuous":
                control_points = {'control_x': [], 'control_y': []}
                for r in range(num_rows):
                    x_item = self.table.item(r, 0)
                    y_item = self.table.item(r, 1)
                    # Only append if the cell is not empty and represents a valid float
                    if x_item and x_item.text().strip():
                        control_points['control_x'].append(float(x_item.text()))
                    if y_item and y_item.text().strip():
                        control_points['control_y'].append(float(y_item.text()))
                # Ensure lists have consistent length if one is partially filled? 
                # For now, just send what was successfully parsed.

            else: # separate mode
                control_points = {'control_x_upper': [], 'control_y_upper': [], 
                                  'control_x_lower': [], 'control_y_lower': []}
                for r in range(num_rows):
                    xu_item = self.table.item(r, 0)
                    yu_item = self.table.item(r, 1)
                    xl_item = self.table.item(r, 2)
                    yl_item = self.table.item(r, 3)
                    
                    if xu_item and xu_item.text().strip():
                        control_points['control_x_upper'].append(float(xu_item.text()))
                    if yu_item and yu_item.text().strip():
                        control_points['control_y_upper'].append(float(yu_item.text()))
                    if xl_item and xl_item.text().strip():
                        control_points['control_x_lower'].append(float(xl_item.text()))
                    if yl_item and yl_item.text().strip():
                        control_points['control_y_lower'].append(float(yl_item.text()))

            # Convert lists to numpy arrays before emitting
            for key in control_points:
                control_points[key] = np.array(control_points[key])
            
            # Emit the signal with the updated control points
            self.control_points_changed.emit(control_points)

        except ValueError:
            print(f"Invalid numeric value entered in cell ({row}, {column}). Change not emitted.")
            # Optionally, revert the cell change or show a message box
        except Exception as e:
            print(f"Error processing cell change: {e}")

# If running this file directly for testing
if __name__ == '__main__':
    import sys
    from PyQt5.QtWidgets import QApplication

    app = QApplication(sys.argv)
    widget = ControlPointsTableWidget()
    
    # Example data
    dummy_data = {
        'control_x': np.linspace(0, 1, 10),
        'control_y': np.sin(np.linspace(0, np.pi, 10)) * 0.1
    }
    widget.update_control_points(dummy_data)
    
    widget.show()
    sys.exit(app.exec_())
