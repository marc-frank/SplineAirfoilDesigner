"""
Spline Settings Widget Module for SplineAirfoilDesigner.

This module contains the SplineSettingsWidget class which provides controls
for setting the number of control points and the degree of the B-spline.
"""

from PyQt5.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QLabel, QSpinBox, QGroupBox)
from PyQt5.QtCore import pyqtSignal, Qt

class SplineSettingsWidget(QWidget):
    """Widget for configuring B-spline parameters."""

    # Signals emitting the new values
    num_control_points_changed = pyqtSignal(int)
    degree_changed = pyqtSignal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self._init_ui()
        self._block_signals = False # Flag to prevent emitting signals during programmatic updates

    def _init_ui(self):
        """Initialize the UI elements."""
        main_layout = QVBoxLayout()
        self.setLayout(main_layout)

        settings_group = QGroupBox("B-Spline Parameters")
        group_layout = QVBoxLayout()
        settings_group.setLayout(group_layout)
        main_layout.addWidget(settings_group)

        # --- Number of Control Points ---
        n_cpts_layout = QHBoxLayout()
        n_cpts_label = QLabel("Number of Points:")
        self.num_control_points_spinbox = QSpinBox()
        self.num_control_points_spinbox.setRange(4, 200) # Min degree+1, reasonable max
        self.num_control_points_spinbox.setValue(16) # Default
        self.num_control_points_spinbox.valueChanged.connect(self._emit_num_control_points)
        n_cpts_layout.addWidget(n_cpts_label)
        n_cpts_layout.addWidget(self.num_control_points_spinbox)
        n_cpts_layout.addStretch()
        group_layout.addLayout(n_cpts_layout)

        # --- Spline Degree ---
        degree_layout = QHBoxLayout()
        degree_label = QLabel("Spline Degree:")
        self.degree_spinbox = QSpinBox()
        self.degree_spinbox.setRange(1, 10) # Min 1 (linear), practical max
        self.degree_spinbox.setValue(3) # Default (cubic)
        self.degree_spinbox.valueChanged.connect(self._emit_degree)
        degree_layout.addWidget(degree_label)
        degree_layout.addWidget(self.degree_spinbox)
        degree_layout.addStretch()
        group_layout.addLayout(degree_layout)

        main_layout.addStretch() # Push group to the top

    def _emit_num_control_points(self, value):
        """Emit signal for number of control points change if not blocked."""
        min_points = self.degree_spinbox.value() + 1
        if value < min_points:
            # Prevent setting fewer points than degree+1
            self.num_control_points_spinbox.blockSignals(True)
            self.num_control_points_spinbox.setValue(min_points)
            self.num_control_points_spinbox.blockSignals(False)
            # Re-emit with the corrected value if it changed
            if value != min_points and not self._block_signals:
                 self.num_control_points_changed.emit(min_points)
        elif not self._block_signals:
            self.num_control_points_changed.emit(value)

    def _emit_degree(self, value):
        """Emit signal for degree change if not blocked and adjust min num_control_points."""
        # Adjust minimum number of control points based on new degree
        min_cpts = value + 1
        current_cpts = self.num_control_points_spinbox.value()
        self.num_control_points_spinbox.setMinimum(min_cpts)
        if current_cpts < min_cpts:
             # Need to increase num_control_points as well
             self.num_control_points_spinbox.setValue(min_cpts) # This will trigger its signal

        if not self._block_signals:
            self.degree_changed.emit(value)

    def set_values(self, num_points: int, degree: int):
        """Set the values of the spin boxes without emitting signals."""
        self._block_signals = True
        try:
            self.degree_spinbox.setValue(degree)
             # Set degree first as it affects the minimum for num_points
            self.num_control_points_spinbox.setMinimum(degree + 1)
            self.num_control_points_spinbox.setValue(num_points)
        finally:
            self._block_signals = False

    def get_values(self) -> tuple[int, int]:
        """Return the current values of num_points and degree."""
        return self.num_control_points_spinbox.value(), self.degree_spinbox.value()

    def get_num_control_points(self) -> int:
         """Return the current number of control points."""
         return self.num_control_points_spinbox.value()

    def get_spline_degree(self) -> int:
         """Return the current spline degree."""
         return self.degree_spinbox.value() 