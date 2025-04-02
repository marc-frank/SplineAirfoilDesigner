"""
Dialog widgets module for SplineAirfoilDesigner.

This module contains dialog classes for various operations like
creating new airfoils, settings, etc.
"""

from PyQt5.QtWidgets import (QDialog, QVBoxLayout, QHBoxLayout, QFormLayout,
                             QLineEdit, QSpinBox, QRadioButton, QGroupBox,
                             QDialogButtonBox, QLabel, QButtonGroup)
from PyQt5.QtCore import Qt

class NewAirfoilDialog(QDialog):
    """Dialog for creating a new airfoil with options for templates"""
    
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setWindowTitle("Create New Airfoil")
        self.setMinimumWidth(350)
        
        layout = QVBoxLayout()
        self.setLayout(layout)
        
        # Airfoil name input
        name_layout = QFormLayout()
        self.name_input = QLineEdit()
        self.name_input.setPlaceholderText("Enter airfoil name...")
        name_layout.addRow("Name:", self.name_input)
        layout.addLayout(name_layout)
        
        # Settings group (no longer template options)
        settings_group = QGroupBox("Settings")
        settings_layout = QFormLayout()
        
        # Control points count
        self.control_points_count = QSpinBox()
        self.control_points_count.setRange(4, 50)
        self.control_points_count.setValue(16)
        self.control_points_count.setSingleStep(2)  # Increment by 2 for symmetry
        settings_layout.addRow("Control points:", self.control_points_count)
        
        settings_group.setLayout(settings_layout)
        layout.addWidget(settings_group)
        
        # OK and Cancel buttons
        buttons = QDialogButtonBox(
            QDialogButtonBox.Ok | QDialogButtonBox.Cancel,
            Qt.Horizontal, self)
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)
    
    def get_airfoil_data(self):
        """Get the airfoil data from the dialog inputs"""
        # Get name (use default if empty)
        name = self.name_input.text().strip()
        if not name:
            name = "New Airfoil"
        
        # Template is always 'empty' now
        template_type = "empty"
        control_points = self.control_points_count.value()
        
        return {
            "name": name,
            "template_type": template_type,
            "control_points": control_points,
        }

class ExportDialog(QDialog):
    """Dialog for exporting airfoil data to various file formats"""
    
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setWindowTitle("Export Airfoil")
        self.setMinimumWidth(400)
        
        layout = QVBoxLayout()
        self.setLayout(layout)
        
        # Format selection
        format_group = QGroupBox("Export Format")
        format_layout = QVBoxLayout()
        
        self.dat_radio = QRadioButton("Airfoil DAT file (.dat)")
        self.dat_radio.setChecked(True)
        
        self.csv_radio = QRadioButton("CSV file (.csv)")
        self.dxf_radio = QRadioButton("DXF file (.dxf)")
        
        format_layout.addWidget(self.dat_radio)
        format_layout.addWidget(self.csv_radio)
        format_layout.addWidget(self.dxf_radio)
        
        format_group.setLayout(format_layout)
        layout.addWidget(format_group)
        
        # Options group
        options_group = QGroupBox("Export Options")
        options_layout = QFormLayout()
        
        # Precision
        self.precision_spin = QSpinBox()
        self.precision_spin.setRange(1, 16)
        self.precision_spin.setValue(6)
        options_layout.addRow("Decimal precision:", self.precision_spin)
        
        # Control points or curve points
        self.points_group = QButtonGroup()
        self.control_points_radio = QRadioButton("Export control points")
        self.curve_points_radio = QRadioButton("Export curve points")
        self.reference_points_radio = QRadioButton("Export reference points")
        self.curve_points_radio.setChecked(True)
        
        self.points_group.addButton(self.control_points_radio)
        self.points_group.addButton(self.curve_points_radio)
        self.points_group.addButton(self.reference_points_radio)
        
        points_layout = QVBoxLayout()
        points_layout.addWidget(self.control_points_radio)
        points_layout.addWidget(self.curve_points_radio)
        points_layout.addWidget(self.reference_points_radio)
        
        options_layout.addRow("Points to export:", points_layout)
        
        # Number of curve points if needed
        self.num_points_spin = QSpinBox()
        self.num_points_spin.setRange(10, 1000)
        self.num_points_spin.setValue(200)
        options_layout.addRow("Number of curve points:", self.num_points_spin)
        
        options_group.setLayout(options_layout)
        layout.addWidget(options_group)
        
        # OK and Cancel buttons
        buttons = QDialogButtonBox(
            QDialogButtonBox.Ok | QDialogButtonBox.Cancel,
            Qt.Horizontal, self)
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)
        
        # Connect radio buttons for format selection
        self.dat_radio.toggled.connect(self.update_options)
        self.csv_radio.toggled.connect(self.update_options)
        self.dxf_radio.toggled.connect(self.update_options)
        
        # Connect radio buttons for points selection
        self.curve_points_radio.toggled.connect(self.update_num_points_state)
        
        # Initial update
        self.update_options()
        self.update_num_points_state()
    
    def update_options(self):
        """Update dialog options based on selected format"""
        if self.dat_radio.isChecked():
            # DAT files typically contain curve points, not control points
            self.control_points_radio.setEnabled(False)
            self.curve_points_radio.setChecked(True)
            self.reference_points_radio.setEnabled(True)
        elif self.csv_radio.isChecked():
            # CSV can contain any type of points
            self.control_points_radio.setEnabled(True)
            self.reference_points_radio.setEnabled(True)
        elif self.dxf_radio.isChecked():
            # DXF typically contains curve points for smooth representation
            self.control_points_radio.setEnabled(True)
            self.reference_points_radio.setEnabled(True)
    
    def update_num_points_state(self):
        """Enable/disable number of points spinner based on selection"""
        self.num_points_spin.setEnabled(self.curve_points_radio.isChecked())
    
    def get_export_settings(self):
        """Get the export settings from the dialog inputs"""
        # Determine format
        if self.dat_radio.isChecked():
            format_type = "dat"
        elif self.csv_radio.isChecked():
            format_type = "csv"
        else:
            format_type = "dxf"
        
        # Determine point type
        if self.control_points_radio.isChecked():
            point_type = "control"
        elif self.curve_points_radio.isChecked():
            point_type = "curve"
        else:
            point_type = "reference"
        
        return {
            "format": format_type,
            "point_type": point_type,
            "precision": self.precision_spin.value(),
            "num_points": self.num_points_spin.value()
        }
