"""
Objective function tab module for SplineAirfoilDesigner.

This module contains the ObjectiveFunctionWidget class which provides UI for 
configuring the objective function used in optimization.
"""

from PyQt5.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QGroupBox, 
                           QRadioButton, QComboBox, QLabel, QPushButton, 
                           QSpinBox, QDoubleSpinBox, QFormLayout, QCheckBox)
from PyQt5.QtCore import Qt, pyqtSignal

class ObjectiveFunctionWidget(QWidget):
    """Widget for configuring the objective function for optimization"""
    
    objective_function_changed = pyqtSignal(dict)
    
    def __init__(self):
        super().__init__()
        
        # Set up the layout
        layout = QVBoxLayout()
        self.setLayout(layout)
        
        # Point-to-curve distance options (always visible)
        self.distance_options_group = QGroupBox("Point-to-Curve Distance Options")
        distance_options_layout = QVBoxLayout()
        
        # Option to restrict search range
        self.restrict_range_check = QCheckBox("Restrict parameter search range")
        self.restrict_range_check.setChecked(True)
        self.restrict_range_check.toggled.connect(self.update_range_spin_state)
        distance_options_layout.addWidget(self.restrict_range_check)
        
        # Parameter range settings
        range_layout = QFormLayout()
        
        # Search range
        self.range_spin = QDoubleSpinBox()
        self.range_spin.setRange(0.01, 0.5)
        self.range_spin.setValue(0.1)
        self.range_spin.setSingleStep(0.01)
        self.range_spin.setDecimals(2)
        range_layout.addRow("Parameter search range:", self.range_spin)
        
        # Weighting options
        self.weight_leading_edge_check = QCheckBox("Higher weight for leading edge region")
        self.weight_leading_edge_check.setChecked(True)
        range_layout.addRow(self.weight_leading_edge_check)
        
        distance_options_layout.addLayout(range_layout)
        self.distance_options_group.setLayout(distance_options_layout)
        layout.addWidget(self.distance_options_group)
        
        # Apply button
        apply_button = QPushButton("Apply")
        apply_button.clicked.connect(self.on_apply_clicked)
        layout.addWidget(apply_button)
        
        # Add a stretch to push everything to the top
        layout.addStretch()
        
        # Initialize state of range spinner
        self.update_range_spin_state()
    
    def update_range_spin_state(self):
        """Enable/disable range spin box based on checkbox state."""
        self.range_spin.setEnabled(self.restrict_range_check.isChecked())
    
    def on_apply_clicked(self):
        """Apply the objective function configuration"""
        # Create a dictionary with the objective function settings
        settings = {
            'type': self.get_objective_type(),
            'settings': self.get_objective_settings()
        }
        
        # Emit signal with the settings
        self.objective_function_changed.emit(settings)
    
    def get_objective_type(self):
        """Get the selected objective function type (always distance)."""
        return 'distance'
    
    def get_objective_settings(self):
        """Get the settings for the distance objective function type."""
        return {
            'restrict_range': self.restrict_range_check.isChecked(),
            'range': self.range_spin.value(),
            'weight_leading_edge': self.weight_leading_edge_check.isChecked()
        }
