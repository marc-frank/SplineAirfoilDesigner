"""
Control tabs widget module for SplineAirfoilDesigner.

This module contains the ControlTabWidget class which provides the tabbed
interface for all control panels on the right side of the application.
"""

from PyQt5.QtWidgets import (QTabWidget, QWidget, QVBoxLayout, QHBoxLayout, 
                           QGroupBox, QRadioButton, QButtonGroup)
from PyQt5.QtCore import pyqtSignal

# Import tab components
try:
    from ui.control_points import ControlPointsTableWidget
    from ui.reference_points import ReferencePointsWidget
    from ui.optimizer_tab import OptimizerWidget
    from ui.objective_tab import ObjectiveFunctionWidget
    from ui.spline_settings import SplineSettingsWidget
except ImportError:
    # Fallback imports during transition
    try:
        from control_points import ControlPointsTableWidget
        from reference_points import ReferencePointsWidget
        from optimizer_tab import OptimizerWidget
        from objective_tab import ObjectiveFunctionWidget
        from spline_settings import SplineSettingsWidget
    except ImportError:
        print("Warning: Could not import control components")
        # We'll define placeholders if needed

class ControlTabWidget(QTabWidget):
    """Tab widget containing all control panels for the application"""
    
    # Define signals
    objective_function_changed = pyqtSignal(dict)
    reference_points_changed = pyqtSignal(dict)
    
    def __init__(self):
        super().__init__()
        
        # --- Create Reference Points Tab FIRST ---
        try:
            self.ref_points_widget = ReferencePointsWidget()
            self.ref_points_widget.reference_points_changed.connect(self.on_reference_points_changed)
            self.addTab(self.ref_points_widget, "Reference Points")
        except Exception as e:
            print(f"Could not create reference points widget: {e}")
            # Add a placeholder tab if needed
            self.addTab(QWidget(), "Reference Points")
            # Make sure self.ref_points_widget exists even if creation failed, to avoid later errors
            self.ref_points_widget = QWidget() 
        
        # --- Create Control Points Tab SECOND ---
        self.control_points_tab = QWidget()
        control_layout = QVBoxLayout(self.control_points_tab)
        
        # Add curve type selection
        curve_group = QGroupBox("Curve Type")
        curve_layout = QHBoxLayout()
        
        self.continuous_radio = QRadioButton("Continuous")
        self.continuous_radio.setChecked(True)
        
        self.separate_radio = QRadioButton("Separate Upper/Lower")
        
        # Group the radiobuttons
        self.curve_type_group = QButtonGroup()
        self.curve_type_group.addButton(self.continuous_radio)
        self.curve_type_group.addButton(self.separate_radio)
        
        curve_layout.addWidget(self.continuous_radio)
        curve_layout.addWidget(self.separate_radio)
        curve_group.setLayout(curve_layout)
        
        # Add the group to the layout
        control_layout.addWidget(curve_group)
        
        # Create the control points table
        self.control_points_table = ControlPointsTableWidget()
        control_layout.addWidget(self.control_points_table)
        
        # Connect signals
        self.continuous_radio.toggled.connect(self.on_curve_type_changed)
        
        # Add the tab
        self.addTab(self.control_points_tab, "Control Points")
        
        # --- Add Objective Function Tab THIRD ---
        try:
            self.objective_function_widget = ObjectiveFunctionWidget()
            self.objective_function_widget.objective_function_changed.connect(self.on_objective_function_changed)
            self.addTab(self.objective_function_widget, "Objective Function")
        except Exception as e:
            print(f"Could not create objective function widget: {e}")
            # Add a placeholder tab if needed
            self.addTab(QWidget(), "Objective Function")
            self.objective_function_widget = QWidget() # Placeholder
        
        # --- Add Optimizer Tab FOURTH ---
        try:
            self.optimizer_widget = OptimizerWidget()
            self.addTab(self.optimizer_widget, "Optimizer")
        except Exception as e:
            print(f"Could not create optimizer widget: {e}")
            # Add a placeholder tab if needed
            self.addTab(QWidget(), "Optimizer")
            self.optimizer_widget = QWidget() # Placeholder
        
        # --- Add Spline Settings Tab FIFTH ---
        try:
            self.spline_settings_widget = SplineSettingsWidget()
            self.addTab(self.spline_settings_widget, "Spline Settings")
        except Exception as e:
            print(f"Could not create spline settings widget: {e}")
            # Add a placeholder tab if needed
            self.addTab(QWidget(), "Spline Settings")
            self.spline_settings_widget = QWidget() # Placeholder
    
    def on_curve_type_changed(self, checked):
        """Handle change in curve type"""
        if checked:  # Continuous mode
            try:
                self.control_points_table.set_curve_mode("continuous")
            except Exception as e:
                print(f"Error setting curve mode: {e}")
        else:  # Separate mode
            try:
                self.control_points_table.set_curve_mode("separate")
            except Exception as e:
                print(f"Error setting curve mode: {e}")
    
    def update_control_points_display(self, airfoil_data):
        """Update the control points table with data from the selected airfoil"""
        try:
            self.control_points_table.update_control_points(airfoil_data)
        except Exception as e:
            print(f"Error updating control points display: {e}")
        
        # Also update the reference points display if data exists
        if 'ref_x' in airfoil_data and 'ref_y' in airfoil_data:
            self.ref_points_widget.update_reference_points(airfoil_data['ref_x'], airfoil_data['ref_y'])
        else:
            self.ref_points_widget.clear_table()
        
        # Update spline settings tab as well
        num_points = len(airfoil_data.get('control_x', [])) # Get current number of points
        degree = airfoil_data.get('degree', 3) # Get degree or default
        if num_points < degree + 1:
             num_points = degree + 1 # Ensure minimum points
        self.spline_settings_widget.set_values(num_points, degree)
    
    def on_reference_points_changed(self, ref_points):
        """Forward the reference points changed signal"""
        self.reference_points_changed.emit(ref_points)
    
    def on_objective_function_changed(self, objective_settings):
        """Forward the objective function changed signal"""
        self.objective_function_changed.emit(objective_settings)

    # --- Add methods to access the new widget if needed ---
    def get_spline_settings_widget(self):
        return self.spline_settings_widget
