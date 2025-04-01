"""
Reference points widget module for SplineAirfoilDesigner.

This module contains the ReferencePointsWidget class which provides the UI for
loading and manipulating airfoil reference points from .dat files.
"""

import os
import numpy as np
from PyQt5.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QPushButton, 
                           QLabel, QLineEdit, QFileDialog, QGroupBox)
from PyQt5.QtCore import pyqtSignal

# Import geometry utilities
try:
    from utils.geometry import normalize_airfoil, align_to_chord
except ImportError:
    # Fallback implementations if the module isn't available
    def normalize_airfoil(x, y):
        """Normalize airfoil coordinates to chord length 1"""
        x_min = np.min(x)
        x_max = np.max(x)
        x_norm = x - x_min
        chord = x_max - x_min
        if chord > 0:
            return x_norm / chord, y / chord
        return x_norm, y
        
    def align_to_chord(x, y):
        """Align airfoil to chord line"""
        le_idx = np.argmin(x)
        te_idx = np.argmax(x)
        dx = x[te_idx] - x[le_idx]
        dy = y[te_idx] - y[le_idx]
        angle = np.arctan2(dy, dx)
        cos_a = np.cos(-angle)
        sin_a = np.sin(-angle)
        return x * cos_a - y * sin_a, x * sin_a + y * cos_a

class ReferencePointsWidget(QWidget):
    """Widget for loading and manipulating reference points from .dat files"""

    reference_points_changed = pyqtSignal(dict)
    create_control_points_requested = pyqtSignal() # New signal

    def __init__(self):
        super().__init__()
        
        # Set up the layout
        layout = QVBoxLayout()
        self.setLayout(layout)
        
        # File selection section
        file_group = QGroupBox("Reference Point File")
        file_layout = QVBoxLayout()
        file_group.setLayout(file_layout)
        
        # File path display and browse button
        file_path_layout = QHBoxLayout()
        self.file_path_edit = QLineEdit()
        self.file_path_edit.setReadOnly(True)
        self.file_path_edit.setPlaceholderText("Select a .dat file containing airfoil coordinates")
        
        browse_button = QPushButton("Browse...")
        browse_button.clicked.connect(self.on_browse_clicked)
        
        file_path_layout.addWidget(self.file_path_edit)
        file_path_layout.addWidget(browse_button)
        file_layout.addLayout(file_path_layout)
        
        # Load button
        load_button = QPushButton("Load Points")
        load_button.clicked.connect(self.on_load_clicked)
        file_layout.addWidget(load_button)
        
        # Add the file group to the main layout
        layout.addWidget(file_group)
        
        # Processing options section
        processing_group = QGroupBox("Processing Options")
        processing_layout = QVBoxLayout()
        processing_group.setLayout(processing_layout)
        
        # Alignment button
        align_button = QPushButton("Align to X-Axis")
        align_button.setToolTip("Align the airfoil so the chord line is parallel to the X-axis")
        align_button.clicked.connect(self.on_align_clicked)
        processing_layout.addWidget(align_button)
        
        # Normalization button
        normalize_button = QPushButton("Normalize Coordinates")
        normalize_button.setToolTip("Scale and translate coordinates so the airfoil has chord length 1 with leading edge at origin")
        normalize_button.clicked.connect(self.on_normalize_clicked)
        processing_layout.addWidget(normalize_button)
        
        # Coordinate info display
        self.info_label = QLabel("No reference points loaded")
        processing_layout.addWidget(self.info_label)
        
        # Add the processing group to the main layout
        layout.addWidget(processing_group)
        
        # Create control points button
        create_controls_button = QPushButton("Create Control Points from Reference")
        create_controls_button.clicked.connect(self.on_create_controls_clicked)
        layout.addWidget(create_controls_button)
        
        # Status and info
        self.status_label = QLabel("")
        layout.addWidget(self.status_label)
        
        # Add a stretch to push everything to the top
        layout.addStretch()
        
        # Internal storage for reference points
        self.reference_points = {"x": np.array([]), "y": np.array([])}
        self.current_file = ""
        
    def on_browse_clicked(self):
        """Open file dialog to select a .dat file"""
        file_name, _ = QFileDialog.getOpenFileName(
            self, "Open Airfoil Data File", "", 
            "DAT Files (*.dat);;All Files (*)")
        
        if file_name:
            self.file_path_edit.setText(file_name)
            self.current_file = file_name
            self.status_label.setText(f"Selected file: {os.path.basename(file_name)}")
    
    def on_load_clicked(self):
        """Load reference points from the selected file"""
        if not self.current_file or not os.path.exists(self.current_file):
            self.status_label.setText("No valid file selected")
            return
        
        try:
            # Read the file
            with open(self.current_file, 'r') as f:
                lines = f.readlines()
            
            # Skip header lines (usually start with comment character or contain non-numeric data)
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
            self.reference_points["x"] = np.array(x_coords)
            self.reference_points["y"] = np.array(y_coords)
            
            # Update info label
            self.info_label.setText(f"Loaded {len(x_coords)} reference points")
            self.status_label.setText(f"Successfully loaded points from {os.path.basename(self.current_file)}")
            
            # Emit signal with the new data
            self.reference_points_changed.emit(self.reference_points)
            
        except Exception as e:
            self.status_label.setText(f"Error loading file: {e}")
    
    def on_align_clicked(self):
        """Align the airfoil to the x-axis"""
        if len(self.reference_points["x"]) < 2:
            self.status_label.setText("Not enough reference points to align")
            return
        
        try:
            # Use the geometry util function
            aligned_x, aligned_y = align_to_chord(self.reference_points["x"], self.reference_points["y"])
            
            # Update reference points
            self.reference_points["x"] = aligned_x
            self.reference_points["y"] = aligned_y
            
            # Emit signal with the new data
            self.reference_points_changed.emit(self.reference_points)
            
            self.status_label.setText("Airfoil aligned to X-axis")
            
        except Exception as e:
            self.status_label.setText(f"Error during alignment: {e}")
    
    def on_normalize_clicked(self):
        """Normalize airfoil coordinates to [0,1] range"""
        if len(self.reference_points["x"]) < 2:
            self.status_label.setText("Not enough reference points to normalize")
            return
        
        try:
            # Use the geometry util function
            normalized_x, normalized_y = normalize_airfoil(self.reference_points["x"], self.reference_points["y"])
            
            # Update reference points
            self.reference_points["x"] = normalized_x
            self.reference_points["y"] = normalized_y
            
            # Emit signal with the new data
            self.reference_points_changed.emit(self.reference_points)
            
            self.status_label.setText("Airfoil normalized to chord length 1 with leading edge at origin")
            
        except Exception as e:
            self.status_label.setText(f"Error during normalization: {e}")
    
    def on_create_controls_clicked(self):
        """Create control points from the reference points"""
        if len(self.reference_points["x"]) < 4:
            self.status_label.setText("Not enough reference points to create control points")
            return

        # Emit the new signal to request control point creation
        self.create_control_points_requested.emit()
        self.status_label.setText("Requesting control point creation...")
