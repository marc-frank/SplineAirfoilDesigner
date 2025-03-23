"""
View options dialog for SplineAirfoilDesigner.

This module contains the ViewOptionsDialog class which provides UI for
configuring visualization options for the plot.
"""

from PyQt5.QtWidgets import (QDialog, QVBoxLayout, QCheckBox, QPushButton,
                            QDialogButtonBox, QGroupBox, QLabel)
from PyQt5.QtCore import Qt

class ViewOptionsDialog(QDialog):
    """Dialog for configuring plot visualization options"""
    
    def __init__(self, parent=None, current_options=None):
        super().__init__(parent)
        self.setWindowTitle("View Options")
        self.setMinimumWidth(300)
        
        # Initialize with default options if none provided
        if current_options is None:
            current_options = {
                'show_distances': False,
                'show_curvature': False,
                'show_thickness': False,
                'show_camber': False,
                'show_nose_radius': False
            }
        
        # Create the layout
        layout = QVBoxLayout()
        self.setLayout(layout)
        
        # Add a brief description
        description = QLabel("Select which visualization elements to display:")
        layout.addWidget(description)
        
        # Create visualization options group
        viz_group = QGroupBox("Visualization Options")
        viz_layout = QVBoxLayout()
        
        # Create checkboxes for each option
        self.distance_check = QCheckBox("Show distance lines")
        self.distance_check.setChecked(current_options.get('show_distances', False))
        viz_layout.addWidget(self.distance_check)
        
        self.curvature_check = QCheckBox("Show curvature distribution")
        self.curvature_check.setChecked(current_options.get('show_curvature', False))
        viz_layout.addWidget(self.curvature_check)
        
        self.thickness_check = QCheckBox("Show thickness distribution")
        self.thickness_check.setChecked(current_options.get('show_thickness', False))
        viz_layout.addWidget(self.thickness_check)
        
        self.camber_check = QCheckBox("Show camber line")
        self.camber_check.setChecked(current_options.get('show_camber', False))
        viz_layout.addWidget(self.camber_check)
        
        self.nose_radius_check = QCheckBox("Show nose radius")
        self.nose_radius_check.setChecked(current_options.get('show_nose_radius', False))
        viz_layout.addWidget(self.nose_radius_check)
        
        # Add group to layout
        viz_group.setLayout(viz_layout)
        layout.addWidget(viz_group)
        
        # Add standard dialog buttons
        buttons = QDialogButtonBox(
            QDialogButtonBox.Ok | QDialogButtonBox.Cancel,
            Qt.Horizontal, self)
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)
    
    def get_options(self):
        """Get the selected options from the dialog"""
        return {
            'show_distances': self.distance_check.isChecked(),
            'show_curvature': self.curvature_check.isChecked(),
            'show_thickness': self.thickness_check.isChecked(),
            'show_camber': self.camber_check.isChecked(),
            'show_nose_radius': self.nose_radius_check.isChecked()
        }
