"""
Optimizer tab module for SplineAirfoilDesigner.

This module contains the OptimizerWidget class that provides a user interface for
configuring and running optimization of airfoil control points.
"""

from PyQt5.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QGroupBox, 
                           QRadioButton, QComboBox, QLabel, QPushButton, 
                           QSpinBox, QDoubleSpinBox, QFormLayout, QProgressBar)
from PyQt5.QtCore import Qt, pyqtSignal, QObject

class OptimizerWidget(QWidget):
    """Widget for configuring and running optimization"""
    
    optimization_started = pyqtSignal(dict)
    optimization_stopped = pyqtSignal()
    
    def __init__(self):
        super().__init__()
        
        # Set up the layout
        layout = QVBoxLayout()
        self.setLayout(layout)
        
        # Optimizer type selection
        optimizer_group = QGroupBox("Optimizer Type")
        optimizer_layout = QVBoxLayout()
        
        # Local optimizer radio button
        self.local_radio = QRadioButton("Local Optimizer")
        self.local_radio.setChecked(True)
        self.local_radio.toggled.connect(self.update_optimizer_options)
        optimizer_layout.addWidget(self.local_radio)
        
        # Local optimizer selection combo box
        local_layout = QHBoxLayout()
        local_layout.addWidget(QLabel("Method:"))
        self.local_optimizer_combo = QComboBox()
        self.local_optimizer_combo.addItems([
            'Nelder-Mead', 'Powell', 'CG', 'BFGS', 'Newton-CG',
            'L-BFGS-B', 'TNC', 'COBYLA', 'SLSQP', 'trust-constr',
            'dogleg', 'trust-ncg', 'trust-krylov', 'trust-exact'
        ])
        local_layout.addWidget(self.local_optimizer_combo)
        optimizer_layout.addLayout(local_layout)
        
        # Global optimizer radio button
        self.global_radio = QRadioButton("Global Optimizer")
        self.global_radio.toggled.connect(self.update_optimizer_options)
        optimizer_layout.addWidget(self.global_radio)
        
        # Global optimizer selection combo box
        global_layout = QHBoxLayout()
        global_layout.addWidget(QLabel("Method:"))
        self.global_optimizer_combo = QComboBox()
        self.global_optimizer_combo.addItems([
            'differential_evolution', 'basinhopping', 'brute',
            'shgo', 'dual_annealing', 'direct'
        ])
        global_layout.addWidget(self.global_optimizer_combo)
        optimizer_layout.addLayout(global_layout)
        
        optimizer_group.setLayout(optimizer_layout)
        layout.addWidget(optimizer_group)
        
        # Optimization parameters
        params_group = QGroupBox("Optimization Parameters")
        params_layout = QFormLayout()
        
        # Maximum iterations
        self.max_iter_spin = QSpinBox()
        self.max_iter_spin.setRange(10, 10000)
        self.max_iter_spin.setValue(1000)
        self.max_iter_spin.setSingleStep(100)
        params_layout.addRow("Max Iterations:", self.max_iter_spin)
        
        # Tolerance
        self.tol_spin = QDoubleSpinBox()
        self.tol_spin.setRange(1e-10, 1e-1)
        self.tol_spin.setValue(1e-6)
        self.tol_spin.setDecimals(10)
        self.tol_spin.setSingleStep(1e-7)
        params_layout.addRow("Tolerance:", self.tol_spin)
        
        # Update frequency
        self.update_freq_spin = QSpinBox()
        self.update_freq_spin.setRange(1, 100)
        self.update_freq_spin.setValue(10)
        params_layout.addRow("UI Update Frequency:", self.update_freq_spin)
        
        params_group.setLayout(params_layout)
        layout.addWidget(params_group)
        
        # Progress section
        progress_group = QGroupBox("Progress")
        progress_layout = QVBoxLayout()
        
        # Progress bar
        self.progress_bar = QProgressBar()
        self.progress_bar.setRange(0, 100)
        self.progress_bar.setValue(0)
        progress_layout.addWidget(self.progress_bar)
        
        # Status label
        self.status_label = QLabel("Ready")
        progress_layout.addWidget(self.status_label)
        
        # Error display
        self.error_label = QLabel("Current Error: -")
        progress_layout.addWidget(self.error_label)
        
        # Estimated time remaining
        self.time_label = QLabel("Estimated Time: -")
        progress_layout.addWidget(self.time_label)
        
        progress_group.setLayout(progress_layout)
        layout.addWidget(progress_group)
        
        # Control buttons
        buttons_layout = QHBoxLayout()
        
        # Start button
        self.start_button = QPushButton("Start Optimization")
        self.start_button.clicked.connect(self.on_start_clicked)
        buttons_layout.addWidget(self.start_button)
        
        # Stop button
        self.stop_button = QPushButton("Stop")
        self.stop_button.setEnabled(False)
        self.stop_button.clicked.connect(self.on_stop_clicked)
        buttons_layout.addWidget(self.stop_button)
        
        layout.addLayout(buttons_layout)
        
        # Add stretch to push everything to the top
        layout.addStretch()
        
        # Update the UI initially
        self.update_optimizer_options()
    
    def update_optimizer_options(self):
        """Update which optimizer options are enabled based on the selected type"""
        local_selected = self.local_radio.isChecked()
        
        # Enable/disable the appropriate optimizer selection
        self.local_optimizer_combo.setEnabled(local_selected)
        self.global_optimizer_combo.setEnabled(not local_selected)
    
    def on_start_clicked(self):
        """Handle start optimization button click"""
        # Get the optimizer settings
        settings = {
            'optimizer_type': 'local' if self.local_radio.isChecked() else 'global',
            'method': self.local_optimizer_combo.currentText() if self.local_radio.isChecked() else self.global_optimizer_combo.currentText(),
            'max_iter': self.max_iter_spin.value(),
            'tolerance': self.tol_spin.value(),
            'update_frequency': self.update_freq_spin.value()
        }
        
        # Update UI state
        self.start_button.setEnabled(False)
        self.stop_button.setEnabled(True)
        self.progress_bar.setValue(0)
        self.status_label.setText("Optimizing...")
        
        # Emit signal to start optimization
        self.optimization_started.emit(settings)
    
    def on_stop_clicked(self):
        """Handle stop optimization button click"""
        # Update UI state
        self.start_button.setEnabled(True)
        self.stop_button.setEnabled(False)
        self.status_label.setText("Optimization stopped")
        
        # Emit signal to stop optimization
        self.optimization_stopped.emit()
    
    def update_progress(self, progress_data):
        """Update the optimization progress display"""
        # Update progress bar
        self.progress_bar.setValue(progress_data.get('progress', 0))
        
        # Update status message
        if 'status' in progress_data:
            self.status_label.setText(progress_data['status'])
        
        # Update error value
        if 'error' in progress_data:
            self.error_label.setText(f"Current Error: {progress_data['error']:.6e}")
        
        # Update estimated time
        if 'time_remaining' in progress_data:
            minutes = int(progress_data['time_remaining'] / 60)
            seconds = int(progress_data['time_remaining'] % 60)
            self.time_label.setText(f"Estimated Time: {minutes:02d}:{seconds:02d}")
    
    def optimization_complete(self, result_data):
        """Handle completion of optimization"""
        # Update UI state
        self.start_button.setEnabled(True)
        self.stop_button.setEnabled(False)
        self.progress_bar.setValue(100)
        
        # Update status with result
        if result_data.get('success', False):
            self.status_label.setText("Optimization completed successfully")
        else:
            self.status_label.setText(f"Optimization failed: {result_data.get('message', 'Unknown error')}")
        
        # Update final error
        if 'final_error' in result_data:
            self.error_label.setText(f"Final Error: {result_data['final_error']:.6e}")
        
        # Clear time estimate
        self.time_label.setText("Time Elapsed: {:.1f}s".format(result_data.get('time_elapsed', 0)))
