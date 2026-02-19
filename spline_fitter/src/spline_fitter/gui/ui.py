"""
User Interface Components
=========================

PyQt6-based graphical user interface for the spline fitter.

This module provides:
    - SplineFitterWindow: Main application window
    - UI building utilities for consistent widget creation
    - Event handlers for user interactions
    - Live visualization during optimization
"""

from __future__ import annotations

import os
import time
import math
from typing import Optional, List, Tuple
import numpy as np

import pyqtgraph as pg
from PyQt6.QtCore import Qt, QDir, QSettings
from PyQt6.QtGui import QAction
from PyQt6.QtWidgets import (
    QApplication,
    QMainWindow,
    QSplitter,
    QWidget,
    QVBoxLayout,
    QHBoxLayout,
    QPushButton,
    QLabel,
    QFileDialog,
    QSpinBox,
    QDoubleSpinBox,
    QComboBox,
    QCheckBox,
    QScrollArea,
    QGroupBox,
    QFormLayout,
    QSlider,
    QDialog,
    QTextBrowser,
    QTreeWidget,
    QTreeWidgetItem,
)

from ..optimization.models import (
    AirfoilData,
    SplineConfig,
    OptimizationConfig,
    FairnessWeights,
    FitResult,
    ContinuityMode,
    OptimizerType,
    ErrorMetric,
    Point2D,
    PointList,
    IterationRecord,
    OptimizationRun,
    ProjectFile,
)
from ..spline import BSplineCurve2D, compute_signed_curvature
from ..geometry import (
    create_airfoil_data,
    compute_arc_length_parameters,
    compute_optimization_bounds,
)
from ..optimization import (
    run_optimization,
    construct_control_points,
    reset_iteration_tracking,
    get_evaluation_count,
    increment_iteration,
    OptimizerErrorLogger,
)
from ..formatting import format_error, format_duration

from ..io import parse_airfoil_data, export_airfoil_data, export_spline_data
from ..project_io import (
    save_project,
    load_project,
    create_project,
    create_optimization_run,
    get_run_summary,
)


# =============================================================================
# Constants
# =============================================================================

# Maximum number of points to plot in the loss graph (to prevent UI freeze)
MAX_PLOT_POINTS = 100_000


# =============================================================================
# UI Color Scheme
# =============================================================================

class Colors:
    """Application color constants."""
    
    # Data points
    AIRFOIL_POINTS = (255, 165, 0)  # Orange
    
    # Curves
    SPLINE_CURVE = (255, 165, 0)  # Orange
    CONTROL_POLYGON = (160, 160, 160)  # Gray
    
    # Curvature comb
    COMB_UPPER = (200, 0, 200)  # Purple
    COMB_LOWER = (0, 120, 255)  # Blue
    COMB_TIPS_UPPER = (130, 0, 130)  # Dark purple
    COMB_TIPS_LOWER = (0, 70, 180)  # Dark blue
    
    # Loss plot
    LOSS_POINTS = (100, 200, 255)  # Light blue


# =============================================================================
# Collapsible Section Widget
# =============================================================================

class CollapsibleSection(QWidget):
    """A collapsible section with a clickable header that toggles content visibility."""

    def __init__(self, title: str, parent=None, expanded: bool = True):
        super().__init__(parent)
        self._title = title
        self._expanded = expanded

        main_layout = QVBoxLayout(self)
        main_layout.setContentsMargins(0, 0, 0, 0)
        main_layout.setSpacing(0)

        # Header button
        self._toggle_btn = QPushButton(self._header_text())
        self._toggle_btn.setStyleSheet(
            "QPushButton { text-align: left; font-weight: bold; padding: 6px 8px; "
            "border: none; border-radius: 3px; background: palette(midlight); }"
            "QPushButton:hover { background: palette(mid); }"
        )
        self._toggle_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._toggle_btn.clicked.connect(self._on_toggle)
        main_layout.addWidget(self._toggle_btn)

        # Content area
        self._content = QWidget()
        self._content_layout = QVBoxLayout(self._content)
        self._content_layout.setContentsMargins(8, 4, 4, 8)
        self._content_layout.setSpacing(6)
        self._content.setVisible(expanded)
        main_layout.addWidget(self._content)

    def _header_text(self) -> str:
        arrow = "\u25BC" if self._expanded else "\u25B6"
        return f"{arrow}  {self._title}"

    def _on_toggle(self):
        self._expanded = not self._expanded
        self._content.setVisible(self._expanded)
        self._toggle_btn.setText(self._header_text())

    def content_layout(self) -> QVBoxLayout:
        """Return the layout for adding child widgets."""
        return self._content_layout

    def add_widget(self, widget: QWidget):
        """Add a widget to the content area."""
        self._content_layout.addWidget(widget)

    def add_layout(self, layout):
        """Add a layout to the content area."""
        self._content_layout.addLayout(layout)

    def set_expanded(self, expanded: bool):
        """Programmatically expand or collapse."""
        self._expanded = expanded
        self._content.setVisible(expanded)
        self._toggle_btn.setText(self._header_text())


# =============================================================================
# Sweepable SpinBox Widget
# =============================================================================

class SweepableSpinBox(QWidget):
    """A spinbox with an inline sweep-range toggle button.

    When the [\u2194] button is toggled, a \u2192 [max] field appears, turning
    the single value into a range for parameter sweeps.  Only one
    SweepableSpinBox in a *group* can be active at a time.
    """

    def __init__(self, spin_box: QSpinBox, group: Optional[list] = None, parent=None):
        super().__init__(parent)
        self._sweep_active = False
        self._group = group
        if group is not None:
            group.append(self)

        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(4)

        self._spin = spin_box
        lay.addWidget(self._spin, stretch=1)

        self._btn_sweep = QPushButton("\u2194")
        self._btn_sweep.setFixedSize(28, 28)
        self._btn_sweep.setToolTip("Toggle parameter sweep range")
        self._btn_sweep.setCheckable(True)
        self._btn_sweep.setStyleSheet(
            "QPushButton { font-size: 14px; border: 1px solid palette(mid); border-radius: 3px; }"
            "QPushButton:checked { background: palette(highlight); color: palette(highlighted-text); }"
        )
        self._btn_sweep.clicked.connect(self._on_toggle_sweep)
        lay.addWidget(self._btn_sweep)

        self._lbl_arrow = QLabel("\u2192")
        self._lbl_arrow.setVisible(False)
        lay.addWidget(self._lbl_arrow)

        self._spin_max = QSpinBox()
        self._spin_max.setRange(self._spin.minimum(), self._spin.maximum())
        self._spin_max.setSingleStep(self._spin.singleStep())
        self._spin_max.setValue(min(self._spin.value() * 2, self._spin.maximum()))
        self._spin_max.setVisible(False)
        lay.addWidget(self._spin_max, stretch=1)

    # ------------------------------------------------------------------
    def _on_toggle_sweep(self, checked: bool):
        if checked and self._group:
            for other in self._group:
                if other is not self and other._sweep_active:
                    other._btn_sweep.setChecked(False)
                    other._sweep_active = False
                    other._lbl_arrow.setVisible(False)
                    other._spin_max.setVisible(False)
        self._sweep_active = checked
        self._lbl_arrow.setVisible(checked)
        self._spin_max.setVisible(checked)
        if checked:
            self._spin_max.setMinimum(self._spin.minimum())
            self._spin_max.setValue(min(self._spin.value() * 2, self._spin.maximum()))

    @property
    def is_sweep_active(self) -> bool:
        return self._sweep_active

    @property
    def sweep_range(self) -> Tuple[int, int]:
        """Return (min_val, max_val) for the sweep."""
        return (self._spin.value(), self._spin_max.value())

    @property
    def spinbox(self) -> QSpinBox:
        return self._spin


# =============================================================================
# Main Window
# =============================================================================

class SplineFitterWindow(QMainWindow):
    """
    Main application window for airfoil spline fitting.
    
    Provides:
        - File loading and saving
        - Spline parameter configuration
        - Optimization control
        - Real-time visualization
        - Batch processing
    """
    
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Airfoil Spline Fitter")
        
        # Application state
        self._airfoil: Optional[AirfoilData] = None
        self._fit_result: Optional[FitResult] = None
        self._is_fitting = False
        self._cancel_requested = False
        
        # Project state
        self._project: Optional[ProjectFile] = None
        self._project_path: Optional[str] = None
        self._project_modified = False
        
        # Sweep results: list of (num_ctrl, FitResult) tuples
        self._sweep_results: List[Tuple[int, FitResult]] = []
        self._sweep_mode = False  # True when displaying sweep results
        
        # Plot items (will be created as needed)
        self._curve_items = {}
        self._loss_curve = None
        self._loss_x_iters: List[float] = []  # Iteration numbers  
        self._loss_x_time: List[float] = []   # Elapsed time in seconds
        self._loss_y: List[float] = []
        
        # Curvature comb items
        self._comb_items = {}
        
        # Batch processing state
        self._batch_src_dir = ""
        self._batch_dst_dir = ""
        
        # Project explorer state
        self._selected_runs: List[OptimizationRun] = []
        self._comparison_curve = None
        self._comparison_marker = None
        
        # Settings persistence
        self._settings = QSettings("MSFra", "AirfoilSplineFitter")
        
        # Sweep group (mutual exclusion for parameter sweep toggles)
        self._sweep_group: list = []
        
        # Build UI
        self._build_ui()
        self._connect_signals()
        self._restore_settings()
    
    # -------------------------------------------------------------------------
    # UI Construction
    # -------------------------------------------------------------------------
    
    def _build_ui(self):
        """Build the main window layout."""
        # Menu bar
        self._build_menu_bar()

        # Main horizontal splitter: [Controls] | [Plots] | [Explorer]
        self._main_splitter = QSplitter(Qt.Orientation.Horizontal, self)

        # Left panel container (scroll area + fixed run controls)
        left_container = QWidget(self)
        left_container_layout = QVBoxLayout(left_container)
        left_container_layout.setContentsMargins(0, 0, 0, 0)
        left_container_layout.setSpacing(0)

        # Scrollable area for controls
        left_scroll = QScrollArea(self)
        left_scroll.setWidgetResizable(True)
        left_panel = QWidget()
        left_scroll.setWidget(left_panel)
        left_layout = QVBoxLayout(left_panel)
        left_layout.setContentsMargins(8, 8, 8, 8)
        left_layout.setSpacing(4)

        # File info bar (compact, always visible)
        left_layout.addWidget(self._build_file_info())

        # Collapsible sections
        left_layout.addWidget(self._build_curve_section())           # expanded
        left_layout.addWidget(self._build_optimizer_section())       # expanded
        left_layout.addWidget(self._build_regularization_section())  # collapsed
        left_layout.addWidget(self._build_visualization_section())   # collapsed
        left_layout.addStretch()

        # Add scroll area to container
        left_container_layout.addWidget(left_scroll, stretch=1)

        # Fixed run controls at bottom (outside scroll area)
        left_container_layout.addWidget(self._build_run_group())

        # Center panel: Plots
        center_panel = QWidget(self)
        center_layout = QVBoxLayout(center_panel)

        # Main plot (airfoil visualization) — full width at top
        self._plot = pg.PlotWidget(parent=center_panel)
        self._plot.showGrid(x=True, y=True, alpha=0.25)
        self._plot.getPlotItem().setAspectLocked(True, ratio=1)
        self._plot.setLabel("bottom", "x")
        self._plot.setLabel("left", "y")
        center_layout.addWidget(self._plot, stretch=3)

        # Bottom row: Loss plot (with inline toolbar) and Comparison plot
        bottom_plots = QWidget()
        bottom_plots_layout = QHBoxLayout(bottom_plots)
        bottom_plots_layout.setContentsMargins(0, 0, 0, 0)
        bottom_plots_layout.setSpacing(4)

        # Loss plot with inline axis controls
        loss_container = QWidget()
        loss_layout = QVBoxLayout(loss_container)
        loss_layout.setContentsMargins(0, 0, 0, 0)
        loss_layout.setSpacing(2)
        loss_layout.addLayout(self._build_loss_toolbar())

        self._loss_plot = pg.PlotWidget(parent=loss_container)
        self._loss_plot.showGrid(x=True, y=True, alpha=0.25)
        self._loss_plot.setLabel("bottom", "Evaluations")
        self._loss_plot.setLabel("left", "Error")
        self._loss_plot.getPlotItem().setLogMode(x=True, y=True)
        self._loss_curve = self._loss_plot.plot(
            [], [], pen=None, symbol='o', symbolSize=3,
            symbolBrush=Colors.LOSS_POINTS, symbolPen=None,
        )
        loss_layout.addWidget(self._loss_plot)
        bottom_plots_layout.addWidget(loss_container, stretch=1)

        # Comparison plot (error vs control points)
        self._comparison_plot = pg.PlotWidget(parent=bottom_plots)
        self._comparison_plot.showGrid(x=True, y=True, alpha=0.25)
        self._comparison_plot.setLabel("bottom", "Control Points")
        self._comparison_plot.setLabel("left", "Error")
        self._comparison_plot.getPlotItem().setLogMode(x=False, y=True)
        self._comparison_curve = self._comparison_plot.plot(
            [], [], pen=pg.mkPen(color=(100, 200, 255), width=2),
            symbol='o', symbolSize=8,
            symbolBrush=(100, 200, 255), symbolPen=None,
        )
        self._comparison_marker = self._comparison_plot.plot(
            [], [], pen=None, symbol='o', symbolSize=14,
            symbolBrush=(255, 165, 0),
            symbolPen=pg.mkPen(color=(255, 255, 255), width=2),
        )
        bottom_plots_layout.addWidget(self._comparison_plot, stretch=1)

        center_layout.addWidget(bottom_plots, stretch=2)

        # Right panel: Project Explorer
        explorer_panel = self._build_project_explorer()

        # Configure splitter
        self._main_splitter.addWidget(left_container)
        self._main_splitter.addWidget(center_panel)
        self._main_splitter.addWidget(explorer_panel)
        left_container.setMinimumWidth(300)
        explorer_panel.setMinimumWidth(0)
        self._main_splitter.setCollapsible(0, False)
        self._main_splitter.setCollapsible(1, False)
        self._main_splitter.setCollapsible(2, True)
        self._main_splitter.setStretchFactor(0, 0)
        self._main_splitter.setStretchFactor(1, 1)
        self._main_splitter.setStretchFactor(2, 0)
        self._main_splitter.setSizes([360, 700, 280])

        self.setCentralWidget(self._main_splitter)
        self.statusBar().showMessage("Ready")

    # -- Menu Bar ----------------------------------------------------------

    def _build_menu_bar(self):
        """Build the application menu bar (File / View / Help)."""
        menubar = self.menuBar()

        # File menu
        file_menu = menubar.addMenu("&File")
        self._action_open = file_menu.addAction("&Open Airfoil...")
        self._action_open.setShortcut("Ctrl+O")
        self._action_open.triggered.connect(self._on_open_file)

        file_menu.addSeparator()
        self._action_save_dat = file_menu.addAction("Save Fitted (.dat)...")
        self._action_save_dat.setEnabled(False)
        self._action_save_dat.triggered.connect(self._on_save_fitted)
        self._action_save_spline = file_menu.addAction("Save Spline (.spline.dat)...")
        self._action_save_spline.setEnabled(False)
        self._action_save_spline.triggered.connect(self._on_save_spline)

        file_menu.addSeparator()
        self._action_open_project = file_menu.addAction("Open &Project...")
        self._action_open_project.triggered.connect(self._on_open_project)
        self._action_save_project = file_menu.addAction("&Save Project")
        self._action_save_project.setShortcut("Ctrl+S")
        self._action_save_project.setEnabled(False)
        self._action_save_project.triggered.connect(self._on_save_project)
        self._action_save_project_as = file_menu.addAction("Save Project &As...")
        self._action_save_project_as.setEnabled(False)
        self._action_save_project_as.triggered.connect(self._on_save_project_as)

        file_menu.addSeparator()
        self._action_batch = file_menu.addAction("&Batch Convert...")
        self._action_batch.triggered.connect(self._on_batch_dialog)

        file_menu.addSeparator()
        exit_action = file_menu.addAction("E&xit")
        exit_action.setShortcut("Alt+F4")
        exit_action.triggered.connect(self.close)

        # View menu
        view_menu = menubar.addMenu("&View")
        view_menu.addAction("&Benchmark Report...").triggered.connect(self._on_view_report)

        # Help menu
        help_menu = menubar.addMenu("&Help")
        help_menu.addAction("&About").triggered.connect(
            lambda: self.statusBar().showMessage("Airfoil Spline Fitter v1.0")
        )

    # -- File Info Bar -----------------------------------------------------

    def _build_file_info(self) -> QWidget:
        """Build the compact file-info area at the top of the left panel."""
        widget = QWidget()
        layout = QVBoxLayout(widget)
        layout.setContentsMargins(4, 4, 4, 8)
        layout.setSpacing(4)

        self._lbl_path = QLabel("No file loaded \u2014 use File \u2192 Open Airfoil")
        self._lbl_path.setWordWrap(True)
        self._lbl_path.setStyleSheet("font-size: 11px; color: gray;")
        layout.addWidget(self._lbl_path)

        save_row = QHBoxLayout()
        save_row.setSpacing(4)
        self._btn_save_dat = QPushButton("Save Fitted")
        self._btn_save_dat.setEnabled(False)
        self._btn_save_dat.setToolTip("Save fitted airfoil coordinates (.dat)")
        save_row.addWidget(self._btn_save_dat)
        self._btn_save_spline = QPushButton("Save Spline")
        self._btn_save_spline.setEnabled(False)
        self._btn_save_spline.setToolTip("Save spline control points (.spline.dat)")
        save_row.addWidget(self._btn_save_spline)
        save_row.addStretch()
        layout.addLayout(save_row)

        return widget

    # -- Loss Toolbar ------------------------------------------------------

    def _build_loss_toolbar(self) -> QHBoxLayout:
        """Build the inline toolbar above the loss/convergence plot."""
        toolbar = QHBoxLayout()
        toolbar.setSpacing(4)
        toolbar.setContentsMargins(0, 0, 0, 0)

        toolbar.addWidget(QLabel("X:"))
        self._combo_loss_x = QComboBox()
        self._combo_loss_x.addItem("Iterations", userData="iters")
        self._combo_loss_x.addItem("Time (s)", userData="time")
        self._combo_loss_x.setCurrentIndex(0)
        self._combo_loss_x.setFixedWidth(90)
        toolbar.addWidget(self._combo_loss_x)

        toolbar.addWidget(QLabel("Scale:"))
        self._combo_log_scale = QComboBox()
        self._combo_log_scale.addItem("Y only", userData="y")
        self._combo_log_scale.addItem("Both", userData="both")
        self._combo_log_scale.addItem("None", userData="none")
        self._combo_log_scale.addItem("X only", userData="x")
        self._combo_log_scale.setCurrentIndex(0)
        self._combo_log_scale.setFixedWidth(70)
        toolbar.addWidget(self._combo_log_scale)

        toolbar.addStretch()
        return toolbar

    # -- Project Explorer --------------------------------------------------

    def _build_project_explorer(self) -> QWidget:
        """Build the project explorer panel with tree view."""
        panel = QWidget()
        layout = QVBoxLayout(panel)
        layout.setContentsMargins(4, 4, 4, 4)
        layout.setSpacing(8)

        # Header with toggle button
        header = QHBoxLayout()
        header.addWidget(QLabel("<b>Project Explorer</b>"))
        header.addStretch()
        self._btn_toggle_explorer = QPushButton("\u25C0")
        self._btn_toggle_explorer.setFixedWidth(24)
        self._btn_toggle_explorer.setToolTip("Collapse explorer panel")
        header.addWidget(self._btn_toggle_explorer)
        layout.addLayout(header)

        # Project info label (was in file tab, now lives here)
        self._lbl_project = QLabel("No project")
        self._lbl_project.setWordWrap(True)
        self._lbl_project.setStyleSheet("color: gray; font-size: 10px; padding: 2px 4px;")
        layout.addWidget(self._lbl_project)

        # Tree view for runs
        self._project_tree = QTreeWidget()
        self._project_tree.setHeaderLabels(["Optimization Runs"])
        self._project_tree.setSelectionMode(QTreeWidget.SelectionMode.ExtendedSelection)
        self._project_tree.setRootIsDecorated(True)
        self._project_tree.setAnimated(True)
        layout.addWidget(self._project_tree, stretch=1)

        # Run details label
        self._lbl_run_details = QLabel("Select a run to view details")
        self._lbl_run_details.setWordWrap(True)
        self._lbl_run_details.setStyleSheet("color: gray; font-size: 10px; padding: 4px;")
        layout.addWidget(self._lbl_run_details)

        # Action buttons
        btn_row = QHBoxLayout()
        self._btn_delete_run = QPushButton("Delete")
        self._btn_delete_run.setEnabled(False)
        self._btn_delete_run.setToolTip("Delete selected run(s) from project")
        btn_row.addWidget(self._btn_delete_run)
        btn_row.addStretch()
        layout.addLayout(btn_row)

        return panel

    # -- Curve Properties Section ------------------------------------------

    def _build_curve_section(self) -> CollapsibleSection:
        """Build the Curve Properties collapsible section."""
        section = CollapsibleSection("Curve Properties", expanded=True)
        form = QFormLayout()
        form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        # Degree (sweepable)
        self._spin_degree = QSpinBox()
        self._spin_degree.setRange(1, 10)
        self._spin_degree.setValue(5)
        self._spin_degree.setToolTip(
            "Polynomial degree of B-spline basis functions.\n"
            "Typical: 3 (cubic), 4, or 5 (quintic)."
        )
        self._sweep_degree = SweepableSpinBox(self._spin_degree, group=self._sweep_group)
        form.addRow("Degree:", self._sweep_degree)

        # Control points (sweepable)
        self._spin_ctrl = QSpinBox()
        self._spin_ctrl.setRange(2, 200)
        self._spin_ctrl.setValue(25)
        self._spin_ctrl.setToolTip(
            "Control points per section.\n"
            "More = more flexibility but more variables."
        )
        self._sweep_ctrl = SweepableSpinBox(self._spin_ctrl, group=self._sweep_group)
        form.addRow("Control Points:", self._sweep_ctrl)

        # Sections
        self._spin_sections = QSpinBox()
        self._spin_sections.setRange(1, 10)
        self._spin_sections.setValue(2)
        self._spin_sections.setToolTip(
            "Number of spline segments.\n"
            "2 = upper/lower split at leading edge (default)"
        )
        form.addRow("Sections:", self._spin_sections)

        # Smoothness
        self._combo_cont = QComboBox()
        self._combo_cont.addItem("G0 - Position", userData=ContinuityMode.G0)
        self._combo_cont.addItem("G1 - Tangent", userData=ContinuityMode.G1)
        self._combo_cont.addItem("G2 - Curvature", userData=ContinuityMode.G2)
        self._combo_cont.addItem("G3 - Torsion", userData=ContinuityMode.G3)
        self._combo_cont.setCurrentIndex(1)
        self._combo_cont.setToolTip(
            "Smoothness at junctions:\n"
            "G0 = Position only, G1 = Tangent,\n"
            "G2 = Curvature, G3 = Curvature rate"
        )
        form.addRow("Smoothness:", self._combo_cont)

        section.add_layout(form)

        # Advanced subsection (collapsed)
        adv = CollapsibleSection("Advanced", expanded=False)
        adv_form = QFormLayout()
        adv_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        self._check_optimize_le = QCheckBox("Optimize Junction Position")
        self._check_optimize_le.setChecked(False)
        self._check_optimize_le.setToolTip(
            "Allow the leading edge junction to move during optimization."
        )
        adv_form.addRow("", self._check_optimize_le)

        self._spin_bbox = QDoubleSpinBox()
        self._spin_bbox.setRange(1.0, 100.0)
        self._spin_bbox.setDecimals(2)
        self._spin_bbox.setSingleStep(0.1)
        self._spin_bbox.setValue(3.0)
        self._spin_bbox.setToolTip("Multiplier for optimization search bounds.")
        adv_form.addRow("Search Space Scale:", self._spin_bbox)

        adv.add_layout(adv_form)
        section.add_widget(adv)

        return section

    # -- Optimizer Section -------------------------------------------------

    def _build_optimizer_section(self) -> CollapsibleSection:
        """Build the Optimizer collapsible section (merged with param-opt)."""
        section = CollapsibleSection("Optimizer", expanded=True)
        form = QFormLayout()
        form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        # Algorithm
        self._combo_opt = QComboBox()
        for idx, opt_type in enumerate(OptimizerType):
            self._combo_opt.addItem(opt_type.display_name, userData=opt_type)
            self._combo_opt.setItemData(idx, opt_type.tooltip, Qt.ItemDataRole.ToolTipRole)
        self._combo_opt.setCurrentIndex(0)
        self._combo_opt.currentIndexChanged.connect(self._on_optimizer_changed)
        form.addRow("Algorithm:", self._combo_opt)

        # Error metric
        self._combo_err = QComboBox()
        for metric in ErrorMetric:
            self._combo_err.addItem(metric.display_name, userData=metric)
        self._combo_err.setCurrentIndex(0)
        form.addRow("Error Metric:", self._combo_err)

        section.add_layout(form)

        # Algorithm Settings (collapsed subsection)
        self._opt_advanced = CollapsibleSection("Algorithm Settings", expanded=False)
        adv_form = QFormLayout()
        adv_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        # Max iterations
        self._spin_maxiter = QSpinBox()
        self._spin_maxiter.setRange(10, 1_000_000_000)
        self._spin_maxiter.setValue(10000)
        self._spin_maxiter.setToolTip("Maximum optimizer iterations.")
        self._lbl_maxiter = QLabel("Iteration Limit:")
        adv_form.addRow(self._lbl_maxiter, self._spin_maxiter)

        # Random seed
        self._spin_seed = QSpinBox()
        self._spin_seed.setRange(-1, 2**31 - 1)
        self._spin_seed.setValue(-1)
        self._spin_seed.setToolTip("Random seed (-1 = system random, \u22650 = deterministic).")
        adv_form.addRow("Random Seed:", self._spin_seed)

        # Smoothing factor (algebraic methods)
        self._lbl_smoothing = QLabel("LSQ Smoothing:")
        self._spin_smoothing = QDoubleSpinBox()
        self._spin_smoothing.setRange(0.0, 1.0)
        self._spin_smoothing.setDecimals(6)
        self._spin_smoothing.setSingleStep(0.0001)
        self._spin_smoothing.setValue(0.0)
        self._spin_smoothing.setToolTip("Smoothing factor for algebraic fitting (0 = exact).")
        self._lbl_smoothing.setVisible(False)
        self._spin_smoothing.setVisible(False)
        adv_form.addRow(self._lbl_smoothing, self._spin_smoothing)

        # Bending energy weight (GN-VarPro)
        self._lbl_smoothing_weight = QLabel("Smoothing Weight:")
        self._spin_smoothing_weight = QDoubleSpinBox()
        self._spin_smoothing_weight.setRange(0.0, 1.0)
        self._spin_smoothing_weight.setDecimals(5)
        self._spin_smoothing_weight.setSingleStep(0.001)
        self._spin_smoothing_weight.setValue(0.001)
        self._spin_smoothing_weight.setToolTip("Bending energy weight for GN-VarPro (0=off, 1e-3=default).")
        self._lbl_smoothing_weight.setVisible(False)
        self._spin_smoothing_weight.setVisible(False)
        adv_form.addRow(self._lbl_smoothing_weight, self._spin_smoothing_weight)

        # Orthogonal LSQ local bounds
        self._check_orth_lsq_local_bounds = QCheckBox("Use local t bounds")
        self._check_orth_lsq_local_bounds.setChecked(False)
        self._check_orth_lsq_local_bounds.setVisible(False)
        self._check_orth_lsq_local_bounds.setToolTip("Restrict foot-point search to local bounds.")
        adv_form.addRow("", self._check_orth_lsq_local_bounds)

        # Param optimizer outer (for PARAM_OPT)
        self._param_opt_container = QWidget()
        param_lay = QFormLayout(self._param_opt_container)
        param_lay.setContentsMargins(0, 0, 0, 0)

        from ..optimization.optimizers import get_optimizer
        self._combo_param_opt_outer = QComboBox()
        for idx, opt_type in enumerate(OptimizerType):
            if opt_type.is_param_optimizer or opt_type.is_algebraic or opt_type.is_iterative_algebraic:
                continue
            try:
                opt = get_optimizer(opt_type)
                if not opt.supports_bounds:
                    continue
            except Exception:
                continue
            self._combo_param_opt_outer.addItem(opt_type.display_name, userData=opt_type)
            self._combo_param_opt_outer.setItemData(
                self._combo_param_opt_outer.count() - 1,
                opt_type.tooltip, Qt.ItemDataRole.ToolTipRole,
            )
        for i in range(self._combo_param_opt_outer.count()):
            if self._combo_param_opt_outer.itemData(i) == OptimizerType.L_BFGS_B:
                self._combo_param_opt_outer.setCurrentIndex(i)
                break
        self._combo_param_opt_outer.setToolTip("Outer-loop optimizer for parameter optimisation.")
        param_lay.addRow("Outer Optimizer:", self._combo_param_opt_outer)

        self._param_opt_container.setVisible(False)
        adv_form.addRow(self._param_opt_container)

        self._opt_advanced.add_layout(adv_form)
        section.add_widget(self._opt_advanced)

        return section

    # -- Regularization Section --------------------------------------------

    def _build_regularization_section(self) -> CollapsibleSection:
        """Build the Regularization collapsible section (collapsed)."""
        section = CollapsibleSection("Regularization", expanded=False)
        layout = QVBoxLayout()
        layout.setSpacing(6)

        self._check_fairness = QCheckBox("Enable Regularization")
        self._check_fairness.setChecked(False)
        self._check_fairness.setToolTip("Add fairness penalties to the objective function.")
        layout.addWidget(self._check_fairness)

        self._fairness_container = QWidget()
        wf = QFormLayout(self._fairness_container)
        wf.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        def _ws() -> QDoubleSpinBox:
            s = QDoubleSpinBox(); s.setRange(0.0, 1.0); s.setDecimals(4)
            s.setSingleStep(0.001); s.setValue(0.0); return s

        self._spin_w_lenvar = _ws()
        self._spin_w_lenvar.setToolTip("Penalize uneven spacing between control points")
        wf.addRow("Uniform Edge Length:", self._spin_w_lenvar)

        self._spin_w_bend = _ws()
        self._spin_w_bend.setToolTip("Penalize sharp bends in the control polygon")
        wf.addRow("Polygon Smoothness:", self._spin_w_bend)

        self._spin_w_short = _ws()
        self._spin_w_short.setToolTip("Penalize control points that are too close together")
        wf.addRow("Minimum Spacing:", self._spin_w_short)

        self._spin_w_tangent = _ws()
        self._spin_w_tangent.setToolTip("Penalize unusual edge lengths at curve endpoints")
        wf.addRow("End Handle Length:", self._spin_w_tangent)

        self._spin_w_curv = _ws()
        self._spin_w_curv.setToolTip("Minimize bending energy: \u222B\u03BA\u00B2 ds")
        wf.addRow("Bending Energy:", self._spin_w_curv)

        self._spin_w_grad = _ws()
        self._spin_w_grad.setToolTip("Minimize wiggle energy: \u222B(d\u03BA/ds)\u00B2 ds")
        wf.addRow("Wiggle Energy:", self._spin_w_grad)

        layout.addWidget(self._fairness_container)
        self._fairness_container.setEnabled(False)

        section.add_layout(layout)
        return section

    # -- Visualization Section ---------------------------------------------

    def _build_visualization_section(self) -> CollapsibleSection:
        """Build the Visualization collapsible section (collapsed)."""
        section = CollapsibleSection("Visualization", expanded=False)
        layout = QVBoxLayout()
        layout.setSpacing(6)

        # Preview frequency slider
        preview_row = QHBoxLayout()
        preview_row.setSpacing(6)
        preview_row.addWidget(QLabel("Preview:"))
        self._slider_live = QSlider(Qt.Orientation.Horizontal)
        self._slider_live.setRange(0, 2)
        self._slider_live.setValue(1)
        self._slider_live.setTickPosition(QSlider.TickPosition.TicksBelow)
        self._slider_live.setTickInterval(1)
        self._slider_live.setFixedWidth(80)
        preview_row.addWidget(self._slider_live)
        self._lbl_live_mode = QLabel("Moderate")
        self._lbl_live_mode.setFixedWidth(65)
        preview_row.addWidget(self._lbl_live_mode)
        preview_row.addStretch()
        layout.addLayout(preview_row)

        # Curvature comb toggle
        self._check_comb = QCheckBox("Show Curvature Comb")
        self._check_comb.setChecked(False)
        self._check_comb.setToolTip("Display curvature as perpendicular lines from curve.")
        layout.addWidget(self._check_comb)

        # Comb settings (nested, collapsed)
        comb_section = CollapsibleSection("Comb Settings", expanded=False)
        comb_form = QFormLayout()
        comb_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        self._combo_comb_qty = QComboBox()
        self._combo_comb_qty.addItem("Curvature (\u03BA)", userData=0)
        self._combo_comb_qty.addItem("Gradient (d\u03BA/ds)", userData=1)
        self._combo_comb_qty.addItem("Acceleration (d\u00B2\u03BA/ds\u00B2)", userData=2)
        self._combo_comb_qty.addItem("Jerk (d\u00B3\u03BA/ds\u00B3)", userData=3)
        self._combo_comb_qty.setCurrentIndex(0)
        comb_form.addRow("Quantity:", self._combo_comb_qty)

        self._spin_comb_scale = QDoubleSpinBox()
        self._spin_comb_scale.setRange(0.0, 1000.0)
        self._spin_comb_scale.setDecimals(4)
        self._spin_comb_scale.setSingleStep(0.01)
        self._spin_comb_scale.setValue(0.05)
        comb_form.addRow("Height:", self._spin_comb_scale)

        self._spin_comb_density = QSpinBox()
        self._spin_comb_density.setRange(5, 2000)
        self._spin_comb_density.setValue(120)
        comb_form.addRow("Density:", self._spin_comb_density)

        comb_section.add_layout(comb_form)
        layout.addWidget(comb_section)

        section.add_layout(layout)
        return section

    # -- Run Group ---------------------------------------------------------

    def _build_run_group(self) -> QGroupBox:
        """Build the run controls group."""
        group = QGroupBox("Run")
        layout = QHBoxLayout(group)
        layout.setSpacing(8)
        self._btn_fit = QPushButton("Fit Spline")
        layout.addWidget(self._btn_fit)
        self._btn_cancel = QPushButton("Cancel")
        self._btn_cancel.setEnabled(False)
        layout.addWidget(self._btn_cancel)
        layout.addStretch()
        return group

    # -- Optimizer Visibility Logic ----------------------------------------

    def _on_optimizer_changed(self, index: int):
        """Show/hide controls that depend on which optimizer is selected."""
        opt_type = self._combo_opt.currentData()
        is_algebraic = opt_type.is_algebraic if opt_type else False
        is_param_opt = opt_type.is_param_optimizer if opt_type else False
        is_gn_varpro = opt_type == OptimizerType.GN_VARPRO if opt_type else False

        self._lbl_maxiter.setVisible(not is_algebraic)
        self._spin_maxiter.setVisible(not is_algebraic)
        self._lbl_smoothing.setVisible(is_algebraic)
        self._spin_smoothing.setVisible(is_algebraic)
        self._lbl_smoothing_weight.setVisible(is_gn_varpro)
        self._spin_smoothing_weight.setVisible(is_gn_varpro)
        self._param_opt_container.setVisible(is_param_opt)
        self._check_orth_lsq_local_bounds.setVisible(
            opt_type == OptimizerType.ORTHOGONAL_LSQ
        )

    # -- Batch Dialog ------------------------------------------------------

    def _on_batch_dialog(self):
        """Open the batch-conversion dialog (File \u2192 Batch Convert)."""
        dialog = QDialog(self)
        dialog.setWindowTitle("Batch Convert")
        dialog.setMinimumWidth(500)
        lay = QVBoxLayout(dialog)
        lay.addWidget(QLabel("Convert all .dat files in source to .spline.dat"))
        lay.addSpacing(8)

        btn_src = QPushButton("Choose Source Directory...")
        lay.addWidget(btn_src)
        lbl_src = QLabel(self._batch_src_dir or "Not set")
        lbl_src.setWordWrap(True)
        lay.addWidget(lbl_src)

        def _on_src():
            p = QFileDialog.getExistingDirectory(dialog, "Source directory", QDir.homePath())
            if p:
                self._batch_src_dir = p
                lbl_src.setText(p)
        btn_src.clicked.connect(_on_src)

        lay.addSpacing(4)
        btn_dst = QPushButton("Choose Target Directory...")
        lay.addWidget(btn_dst)
        lbl_dst = QLabel(self._batch_dst_dir or "Not set")
        lbl_dst.setWordWrap(True)
        lay.addWidget(lbl_dst)

        def _on_dst():
            p = QFileDialog.getExistingDirectory(dialog, "Target directory", QDir.homePath())
            if p:
                self._batch_dst_dir = p
                lbl_dst.setText(p)
        btn_dst.clicked.connect(_on_dst)

        lay.addSpacing(12)
        btn_row = QHBoxLayout()
        btn_convert = QPushButton("Convert")
        btn_convert.setDefault(True)
        def _do_convert():
            dialog.accept()
            self._on_batch_convert()
        btn_convert.clicked.connect(_do_convert)
        btn_row.addWidget(btn_convert)
        btn_close = QPushButton("Close")
        btn_close.clicked.connect(dialog.reject)
        btn_row.addWidget(btn_close)
        btn_row.addStretch()
        lay.addLayout(btn_row)

        dialog.exec()

    # -------------------------------------------------------------------------
    # Signal Connections
    # -------------------------------------------------------------------------

    def _connect_signals(self):
        """Connect UI signals to handlers."""
        # Save buttons
        self._btn_save_dat.clicked.connect(self._on_save_fitted)
        self._btn_save_spline.clicked.connect(self._on_save_spline)

        # Spline configuration
        self._spin_degree.valueChanged.connect(self._update_ctrl_minimum)
        self._combo_cont.currentIndexChanged.connect(self._update_ctrl_minimum)

        # Display options
        self._slider_live.valueChanged.connect(self._update_live_mode_label)
        self._combo_loss_x.currentIndexChanged.connect(self._update_loss_plot_axis)
        self._combo_log_scale.currentIndexChanged.connect(self._update_loss_plot_log_scale)
        self._check_comb.stateChanged.connect(self._update_curvature_comb)
        self._combo_comb_qty.currentIndexChanged.connect(self._refresh_curvature_comb)
        self._spin_comb_scale.valueChanged.connect(self._refresh_curvature_comb)
        self._spin_comb_density.valueChanged.connect(self._refresh_curvature_comb)

        # Section count changes
        self._spin_sections.valueChanged.connect(self._on_sections_changed)

        # Fairness
        self._check_fairness.toggled.connect(
            lambda checked: self._fairness_container.setEnabled(checked)
        )

        # Run controls
        self._btn_fit.clicked.connect(self._on_fit)
        self._btn_cancel.clicked.connect(self._on_cancel)

        # Settings persistence
        self._spin_bbox.valueChanged.connect(self._save_settings)

        # Project explorer
        self._btn_toggle_explorer.clicked.connect(self._on_toggle_explorer)
        self._project_tree.itemSelectionChanged.connect(self._on_tree_selection_changed)
        self._project_tree.itemDoubleClicked.connect(self._on_tree_item_double_clicked)
        self._btn_delete_run.clicked.connect(self._on_delete_selected_runs)

        # Initialize optimizer-dependent UI state
        self._on_optimizer_changed(self._combo_opt.currentIndex())
    
    # -------------------------------------------------------------------------
    # Settings Persistence
    # -------------------------------------------------------------------------
    
    def _restore_settings(self):
        """Restore settings from persistent storage."""
        try:
            bbox = self._settings.value("bbox_scale", 3.0, type=float)
            if bbox is not None:
                self._spin_bbox.setValue(float(bbox))
        except Exception:
            pass
    
    def _save_settings(self):
        """Save current settings to persistent storage."""
        try:
            self._settings.setValue("bbox_scale", float(self._spin_bbox.value()))
        except Exception:
            pass
    
    # -------------------------------------------------------------------------
    # Configuration Helpers
    # -------------------------------------------------------------------------
    
    def _get_spline_config(self) -> SplineConfig:
        """Build SplineConfig from current UI state."""
        return SplineConfig(
            degree=self._spin_degree.value(),
            num_control_points=self._spin_ctrl.value(),
            num_sections=self._spin_sections.value(),
            continuity=self._combo_cont.currentData(),
            bbox_scale=self._spin_bbox.value(),
        )
    
    def _get_optimization_config(self) -> OptimizationConfig:
        """Build OptimizationConfig from current UI state."""
        opt_type = self._combo_opt.currentData()
        
        # Get smoothing factor for algebraic methods
        smoothing = None
        if opt_type.is_algebraic:
            smoothing = self._spin_smoothing.value()
        
        return OptimizationConfig(
            optimizer=opt_type,
            metric=self._combo_err.currentData(),
            max_iterations=self._spin_maxiter.value(),
            seed=self._spin_seed.value(),
            optimize_le_position=self._check_optimize_le.isChecked(),
            smoothing_factor=smoothing,
            smoothing_weight=self._spin_smoothing_weight.value(),
        )
    
    def _get_param_opt_settings(self) -> Optional[OptimizerType]:
        """Get parameterization optimizer settings from UI state.
        
        Returns:
            Outer optimizer type for param optimizer
        """
        return self._combo_param_opt_outer.currentData()
    
    def _get_fairness_weights(self) -> FairnessWeights:
        """Build FairnessWeights from current UI state."""
        if not self._check_fairness.isChecked():
            return FairnessWeights()
        
        return FairnessWeights(
            length_variance=self._spin_w_lenvar.value(),
            polygon_bend=self._spin_w_bend.value(),
            anti_bunching=self._spin_w_short.value(),
            end_handles=self._spin_w_tangent.value(),
            curvature_squared=self._spin_w_curv.value(),
            curvature_gradient=self._spin_w_grad.value(),
        )
    
    def _on_sections_changed(self):
        """Handle section count change - re-split the loaded airfoil."""
        if self._airfoil is None:
            return
        
        try:
            num_sections = self._spin_sections.value()
            
            # Re-create airfoil data with new section count
            self._airfoil = create_airfoil_data(
                list(self._airfoil.coordinates),
                filename=self._airfoil.filename,
                name=self._airfoil.name,
                precision=self._airfoil.precision,
                num_sections=num_sections,
            )
            
            # Clear previous fit (no longer valid)
            self._fit_result = None
            self._set_save_enabled(False)
            
            # Update status
            section_sizes = [len(sec) for sec in self._airfoil.sections]
            self.statusBar().showMessage(
                f"Re-split: {self._airfoil.name or self._airfoil.filename} "
                f"({self._airfoil.num_points} pts, {num_sections} sections: {section_sizes})"
            )
            
            # Refresh the plot to show the new split (clear fitted curves)
            self._plot_airfoil()
            
        except Exception as e:
            self.statusBar().showMessage(f"Failed to re-split airfoil: {e}")
            self._play_error_chime()
    
    def _update_ctrl_minimum(self):
        """Update minimum control points based on degree and continuity."""
        try:
            degree = self._spin_degree.value()
            mode = self._combo_cont.currentData()
            if mode is None:
                return
            
            min_ctrl = mode.minimum_control_points(degree)
            self._spin_ctrl.setMinimum(min_ctrl)
            
            if self._spin_ctrl.value() < min_ctrl:
                self._spin_ctrl.setValue(min_ctrl)
        except Exception:
            pass
    
    def _update_live_mode_label(self):
        """Update the live mode label when slider changes."""
        mode_names = ["Minimal", "Moderate", "Detailed"]
        value = self._slider_live.value()
        self._lbl_live_mode.setText(mode_names[value])
    
    def _update_loss_plot_axis(self):
        """Update loss plot X-axis based on combo selection."""
        mode = self._combo_loss_x.currentData()
        if mode == "iters":
            self._loss_plot.setLabel("bottom", "Iterations")
        else:  # time
            self._loss_plot.setLabel("bottom", "Time (s)")
        self._set_loss_curve_data()
    
    def _update_loss_plot_log_scale(self):
        """Update loss plot log scale based on combo selection."""
        scale = self._combo_log_scale.currentData()
        log_x = scale in ("both", "x")
        log_y = scale in ("both", "y")
        self._loss_plot.getPlotItem().setLogMode(x=log_x, y=log_y)

    # -------------------------------------------------------------------------
    # UI State Management
    # -------------------------------------------------------------------------
    
    def _set_save_enabled(self, enabled: bool):
        """Enable/disable all save-related controls."""
        self._btn_save_dat.setEnabled(enabled)
        self._btn_save_spline.setEnabled(enabled)
        self._action_save_dat.setEnabled(enabled)
        self._action_save_spline.setEnabled(enabled)

    def _set_project_save_enabled(self, enabled: bool):
        """Enable/disable project save controls."""
        self._action_save_project.setEnabled(enabled)
        self._action_save_project_as.setEnabled(enabled)

    def _get_active_sweep(self) -> Optional[SweepableSpinBox]:
        """Return the SweepableSpinBox that has sweep mode active, or None."""
        for sweep_box in self._sweep_group:
            if sweep_box.is_sweep_active:
                return sweep_box
        return None

    def _set_fitting_ui(self, fitting: bool):
        """Enable/disable UI elements during fitting."""
        self._is_fitting = fitting
        
        # Toggle buttons / menu actions
        self._btn_fit.setEnabled(not fitting)
        self._btn_cancel.setEnabled(fitting)
        self._action_open.setEnabled(not fitting)
        self._action_batch.setEnabled(not fitting)
        
        # Toggle controls
        self._spin_degree.setEnabled(not fitting)
        self._spin_ctrl.setEnabled(not fitting)
        self._spin_sections.setEnabled(not fitting)
        self._combo_cont.setEnabled(not fitting)
        self._combo_opt.setEnabled(not fitting)
        self._slider_live.setEnabled(not fitting)
        
        # Save buttons depend on fit result
        has_result = self._fit_result is not None
        self._set_save_enabled(not fitting and has_result)
    
    # -------------------------------------------------------------------------
    # File Operations
    # -------------------------------------------------------------------------
    
    def _on_open_file(self):
        """Handle open file button click."""
        path, _ = QFileDialog.getOpenFileName(
            self,
            "Open Airfoil .dat",
            QDir.homePath(),
            "Airfoil Data (*.dat)",
        )
        if path:
            self._load_airfoil(path)
    
    def _on_view_report(self):
        """Open the optimizer benchmark report in a rendered markdown viewer."""
        # Find report path relative to this module
        module_dir = os.path.dirname(os.path.dirname(os.path.dirname(__file__)))
        report_path = os.path.join(module_dir, "docs", "optimizer_benchmark_report.md")
        
        if not os.path.exists(report_path):
            self.statusBar().showMessage(f"Report not found: {report_path}")
            return
        
        try:
            with open(report_path, "r", encoding="utf-8") as f:
                markdown_text = f.read()
            
            # Convert markdown to HTML
            html = self._markdown_to_html(markdown_text)
            
            # Create and show dialog
            dialog = QDialog(self)
            dialog.setWindowTitle("Optimizer Benchmark Report")
            dialog.resize(900, 700)
            
            layout = QVBoxLayout(dialog)
            
            browser = QTextBrowser()
            browser.setOpenExternalLinks(True)
            browser.setHtml(html)
            layout.addWidget(browser)
            
            close_btn = QPushButton("Close")
            close_btn.clicked.connect(dialog.accept)
            layout.addWidget(close_btn)
            
            dialog.exec()
            
        except Exception as e:
            self.statusBar().showMessage(f"Failed to open report: {e}")
            self._play_error_chime()
    
    def _markdown_to_html(self, md: str) -> str:
        """Convert markdown to HTML for display in QTextBrowser."""
        import re
        
        # Start with basic HTML structure
        lines = md.split("\n")
        html_lines = []
        in_code_block = False
        in_table = False
        table_rows = []
        
        for line in lines:
            # Code blocks
            if line.startswith("```"):
                if in_code_block:
                    html_lines.append("</pre>")
                    in_code_block = False
                else:
                    html_lines.append('<pre style="background-color: #f4f4f4; padding: 10px; border-radius: 4px; overflow-x: auto;">')
                    in_code_block = True
                continue
            
            if in_code_block:
                html_lines.append(line.replace("<", "&lt;").replace(">", "&gt;"))
                continue
            
            # Tables
            if "|" in line and not line.strip().startswith("#"):
                cells = [c.strip() for c in line.split("|")]
                cells = [c for c in cells if c]  # Remove empty from edges
                
                # Skip separator rows
                if cells and all(set(c) <= set("-: ") for c in cells):
                    continue
                
                if not in_table:
                    html_lines.append('<table style="border-collapse: collapse; width: 100%; margin: 10px 0;">')
                    in_table = True
                    # First row is header
                    html_lines.append("<tr>")
                    for cell in cells:
                        html_lines.append(f'<th style="border: 1px solid #ddd; padding: 8px; background-color: #f0f0f0;">{self._inline_markdown(cell)}</th>')
                    html_lines.append("</tr>")
                else:
                    html_lines.append("<tr>")
                    for cell in cells:
                        html_lines.append(f'<td style="border: 1px solid #ddd; padding: 8px;">{self._inline_markdown(cell)}</td>')
                    html_lines.append("</tr>")
                continue
            elif in_table:
                html_lines.append("</table>")
                in_table = False
            
            # Headings
            if line.startswith("#"):
                level = len(line) - len(line.lstrip("#"))
                level = min(level, 6)
                text = line.lstrip("# ").strip()
                sizes = {1: "24px", 2: "20px", 3: "16px", 4: "14px", 5: "12px", 6: "11px"}
                html_lines.append(f'<h{level} style="font-size: {sizes.get(level, "14px")}; margin: 15px 0 10px 0;">{self._inline_markdown(text)}</h{level}>')
                continue
            
            # Horizontal rules
            if line.strip() in ("---", "***", "___"):
                html_lines.append('<hr style="border: none; border-top: 1px solid #ccc; margin: 15px 0;">')
                continue
            
            # Lists
            list_match = re.match(r"^(\s*)([-*+]|\d+\.)\s+(.*)$", line)
            if list_match:
                indent = len(list_match.group(1))
                content = list_match.group(3)
                marker = "•" if list_match.group(2) in "-*+" else list_match.group(2)
                padding = indent * 10 + 20
                html_lines.append(f'<div style="padding-left: {padding}px; margin: 3px 0;">{marker} {self._inline_markdown(content)}</div>')
                continue
            
            # Empty lines
            if not line.strip():
                html_lines.append("<br>")
                continue
            
            # Regular paragraphs
            html_lines.append(f"<p style=\"margin: 5px 0;\">{self._inline_markdown(line)}</p>")
        
        if in_table:
            html_lines.append("</table>")
        
        body = "\n".join(html_lines)
        return f'''
        <html>
        <head>
            <style>
                body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; padding: 20px; line-height: 1.5; }}
                pre {{ font-family: "Consolas", "Monaco", monospace; font-size: 13px; }}
            </style>
        </head>
        <body>{body}</body>
        </html>
        '''
    
    def _inline_markdown(self, text: str) -> str:
        """Convert inline markdown (bold, italic, code, links) to HTML."""
        import re
        # Code (must come first to avoid conflicts)
        text = re.sub(r"`([^`]+)`", r'<code style="background-color: #f4f4f4; padding: 2px 5px; border-radius: 3px; font-family: monospace;">\1</code>', text)
        # Bold
        text = re.sub(r"\*\*([^*]+)\*\*", r"<b>\1</b>", text)
        # Italic
        text = re.sub(r"\*([^*]+)\*", r"<i>\1</i>", text)
        # Superscript for scientific notation (×10?5 etc already in Unicode)
        return text
    
    def _load_airfoil(self, path: str):
        """Load and display an airfoil file."""
        ext = os.path.splitext(path)[1].lower()
        if ext != ".dat":
            self.statusBar().showMessage(f"Unsupported file type: {ext}")
            return
        
        self.statusBar().showMessage(f"Loading: {os.path.basename(path)}...")
        QApplication.processEvents()
        
        try:
            filename_name, content_name, coords, max_precision = parse_airfoil_data(path)
            
            if not coords:
                self.statusBar().showMessage("Failed to parse airfoil data - no coordinates found")
                self._play_error_chime()
                return
            
            # Create airfoil data object with current section count
            num_sections = self._spin_sections.value()
            self._airfoil = create_airfoil_data(
                coords,
                filename=filename_name or os.path.basename(path),
                name=content_name or filename_name or "",
                precision=max_precision if isinstance(max_precision, int) else 6,
                num_sections=num_sections,
            )
            
            # Clear previous fit
            self._fit_result = None
            self._set_save_enabled(False)
            
            # Reset project state for new airfoil
            self._project = None
            self._project_path = None
            self._project_modified = False
            self._lbl_project.setText("No project")
            self._set_project_save_enabled(False)
            
            # Update path label
            self._lbl_path.setText(path)
            
            # Plot airfoil
            self._plot_airfoil(coords)
            
            display_name = content_name or filename_name
            n_points = len(coords)
            section_sizes = [len(sec) for sec in self._airfoil.sections]
            self.statusBar().showMessage(
                f"Loaded: {display_name} ({n_points} pts, {len(section_sizes)} sections: {section_sizes})"
            )
            
        except Exception as e:
            self.statusBar().showMessage(f"Failed to load: {e}")
            self._play_error_chime()
    
    def _on_save_fitted(self):
        """Save fitted airfoil as sampled points."""
        if self._fit_result is None or self._airfoil is None:
            self.statusBar().showMessage("No fitted spline to save.")
            return
        
        try:
            # Build curves for each section
            curves = [
                BSplineCurve2D(self._fit_result.degree, ctrl_pts)
                for ctrl_pts in self._fit_result.section_control_points
            ]
            
            # Sample points for each section
            coords = []
            for section_idx, (curve, section_data) in enumerate(zip(curves, self._airfoil.sections)):
                n_pts = max(2, len(section_data))
                sx, sy = curve.sample(n_pts)
                section_coords = [(float(x), float(y)) for x, y in zip(sx, sy)]
                
                # Skip first point of subsequent sections (junction overlap)
                if section_idx > 0:
                    section_coords = section_coords[1:]
                    
                coords.extend(section_coords)
            
            # File dialog
            default_name = self._airfoil.name or self._airfoil.filename
            default_path = os.path.join(QDir.homePath(), f"{default_name}_fitted.dat")
            
            save_path, _ = QFileDialog.getSaveFileName(
                self,
                "Save Fitted Airfoil",
                default_path,
                "Airfoil Data (*.dat)",
            )
            
            if not save_path:
                self.statusBar().showMessage("Save cancelled.")
                return
            
            export_airfoil_data(
                save_path,
                coords,
                name=default_name,
                precision=self._airfoil.precision,
            )
            
            self.statusBar().showMessage(f"Saved: {save_path}")
            
        except Exception as e:
            self.statusBar().showMessage(f"Save failed: {e}")
            self._play_error_chime()
    
    def _on_save_spline(self):
        """Save spline control points."""
        if self._fit_result is None or self._airfoil is None:
            self.statusBar().showMessage("No fitted spline to save.")
            return
        
        try:
            base_name = self._airfoil.filename or self._airfoil.name
            header_name = self._airfoil.name or base_name
            degree = self._fit_result.degree
            
            default_path = os.path.join(
                QDir.homePath(),
                f"{base_name}.deg{degree}.spline.dat"
            )
            
            save_path, _ = QFileDialog.getSaveFileName(
                self,
                "Save Spline Control Points",
                default_path,
                "Spline Data (*.spline.dat)",
            )
            
            if not save_path:
                self.statusBar().showMessage("Save cancelled.")
                return
            
            export_spline_data(
                save_path,
                degree,
                self._fit_result.section_control_points,
                name=header_name,
                precision=8,
            )
            
            self.statusBar().showMessage(f"Saved: {save_path}")
            
        except Exception as e:
            self.statusBar().showMessage(f"Save failed: {e}")
            self._play_error_chime()
    
    # -------------------------------------------------------------------------
    # Project Operations
    # -------------------------------------------------------------------------
    
    def _on_open_project(self):
        """Open a project file."""
        file_path, _ = QFileDialog.getOpenFileName(
            self,
            "Open Project",
            QDir.homePath(),
            "Spline Project (*.asfproj);;All Files (*)",
        )
        
        if not file_path:
            return
        
        try:
            project = load_project(file_path)
            
            # Set project state
            self._project = project
            self._project_path = file_path
            self._project_modified = False
            
            # Load airfoil from project
            self._airfoil = project.airfoil
            
            # Update UI state
            self._lbl_path.setText(f"{project.airfoil.name} ({project.airfoil.num_points} pts)")
            self._spin_sections.setValue(project.airfoil.num_sections)
            
            # Update project info label
            n_runs = len(project.optimization_runs)
            self._lbl_project.setText(
                f"Project: {os.path.basename(file_path)}\n"
                f"{n_runs} optimization run(s)"
            )
            
            # Enable save buttons
            self._set_project_save_enabled(True)
            
            # Update visualization - plot airfoil points
            self._clear_plot_items()
            self._plot_airfoil()
            
            # If project has runs, load the last one
            if project.optimization_runs:
                last_run = project.optimization_runs[-1]
                self._fit_result = last_run.result
                
                # Restore config to UI
                cfg = last_run.spline_config
                self._spin_degree.setValue(cfg.degree)
                self._spin_ctrl.setValue(cfg.num_control_points)
                for i in range(self._combo_cont.count()):
                    if self._combo_cont.itemData(i) == cfg.continuity:
                        self._combo_cont.setCurrentIndex(i)
                        break
                
                # Restore loss history
                self._loss_x_iters = [r.iteration_number for r in last_run.loss_history]
                self._loss_x_time = [r.elapsed_seconds for r in last_run.loss_history]
                self._loss_y = [r.error_value for r in last_run.loss_history]
                
                # Update plots
                self._plot_fitted_spline()
                self._set_loss_curve_data()
                self._set_save_enabled(True)
                
                self.statusBar().showMessage(
                    f"Loaded project with {n_runs} run(s). "
                    f"Showing: {last_run.optimization_config.optimizer.display_name}"
                )
            else:
                self.statusBar().showMessage(f"Loaded project: {os.path.basename(file_path)}")
            
            # Populate the project tree
            self._populate_project_tree()
            
        except Exception as e:
            self.statusBar().showMessage(f"Failed to load project: {e}")
            self._play_error_chime()
    
    def _on_save_project(self):
        """Save project to current path."""
        if self._project is None or self._project_path is None:
            self._on_save_project_as()
            return
        
        try:
            save_project(self._project, self._project_path)
            self._project_modified = False
            n_runs = len(self._project.optimization_runs)
            self._lbl_project.setText(
                f"Project: {os.path.basename(self._project_path)}\n"
                f"{n_runs} optimization run(s)"
            )
            self.statusBar().showMessage(f"Saved: {self._project_path}")
        except Exception as e:
            self.statusBar().showMessage(f"Save failed: {e}")
            self._play_error_chime()
    
    def _on_save_project_as(self):
        """Save project to a new path."""
        if self._airfoil is None:
            self.statusBar().showMessage("No airfoil loaded to save.")
            return
        
        # Create project if needed
        if self._project is None:
            self._project = create_project(self._airfoil)
        
        default_name = self._airfoil.name or self._airfoil.filename or "project"
        default_path = os.path.join(QDir.homePath(), f"{default_name}.asfproj")
        
        save_path, _ = QFileDialog.getSaveFileName(
            self,
            "Save Project As",
            default_path,
            "Spline Project (*.asfproj)",
        )
        
        if not save_path:
            self.statusBar().showMessage("Save cancelled.")
            return
        
        try:
            save_project(self._project, save_path)
            self._project_path = save_path
            self._project_modified = False
            
            n_runs = len(self._project.optimization_runs)
            self._lbl_project.setText(
                f"Project: {os.path.basename(save_path)}\n"
                f"{n_runs} optimization run(s)"
            )
            
            # Enable save button now that we have a path
            self._set_project_save_enabled(True)
            
            self.statusBar().showMessage(f"Saved: {save_path}")
        except Exception as e:
            self.statusBar().showMessage(f"Save failed: {e}")
            self._play_error_chime()
    
    def _add_optimization_run_to_project(
        self,
        spline_config: SplineConfig,
        opt_config: OptimizationConfig,
        fairness_weights: FairnessWeights,
        result: FitResult,
        loss_history: List[IterationRecord],
    ):
        """Add a completed optimization run to the current project.
        
        If a run with identical configuration exists, it will be replaced.
        """
        if self._airfoil is None:
            return
        
        # Create project if needed
        if self._project is None:
            self._project = create_project(self._airfoil)
            self._set_project_save_enabled(True)
        
        # Create new run
        run = create_optimization_run(
            spline_config=spline_config,
            optimization_config=opt_config,
            fairness_weights=fairness_weights,
            result=result,
            loss_history=loss_history,
        )
        
        # Check for duplicate configuration and replace if found
        replaced = False
        for i, existing in enumerate(self._project.optimization_runs):
            if self._configs_match(existing, spline_config, opt_config, fairness_weights):
                self._project.optimization_runs[i] = run
                replaced = True
                break
        
        if not replaced:
            self._project.optimization_runs.append(run)
        
        self._project_modified = True
        
        # Update project info label
        n_runs = len(self._project.optimization_runs)
        proj_name = os.path.basename(self._project_path) if self._project_path else "Unsaved"
        self._lbl_project.setText(
            f"Project: {proj_name}*\n"
            f"{n_runs} optimization run(s)"
        )
        
        # Refresh the project tree
        self._populate_project_tree()
    
    def _configs_match(
        self,
        existing_run: OptimizationRun,
        spline_config: SplineConfig,
        opt_config: OptimizationConfig,
        fairness_weights: FairnessWeights,
    ) -> bool:
        """Check if an existing run has identical configuration."""
        ec = existing_run.spline_config
        eo = existing_run.optimization_config
        ef = existing_run.fairness_weights
        
        # Compare spline config
        if (ec.degree != spline_config.degree or
            ec.num_control_points != spline_config.num_control_points or
            ec.num_sections != spline_config.num_sections or
            ec.continuity != spline_config.continuity):
            return False
        
        # Compare optimization config
        if (eo.optimizer != opt_config.optimizer or
            eo.metric != opt_config.metric):
            return False
        
        # Compare fairness weights
        if (ef.length_variance != fairness_weights.length_variance or
            ef.polygon_bend != fairness_weights.polygon_bend or
            ef.anti_bunching != fairness_weights.anti_bunching or
            ef.end_handles != fairness_weights.end_handles or
            ef.curvature_squared != fairness_weights.curvature_squared or
            ef.curvature_gradient != fairness_weights.curvature_gradient):
            return False
        
        return True
    
    # -------------------------------------------------------------------------
    # Project Explorer
    # -------------------------------------------------------------------------
    
    def _on_toggle_explorer(self):
        """Toggle the project explorer panel visibility."""
        sizes = self._main_splitter.sizes()
        if sizes[2] > 0:
            # Collapse explorer
            self._explorer_saved_width = sizes[2]
            self._main_splitter.setSizes([sizes[0], sizes[1] + sizes[2], 0])
            self._btn_toggle_explorer.setText("▶")
            self._btn_toggle_explorer.setToolTip("Expand explorer panel")
        else:
            # Expand explorer
            restore_width = getattr(self, '_explorer_saved_width', 280)
            self._main_splitter.setSizes([sizes[0], sizes[1] - restore_width, restore_width])
            self._btn_toggle_explorer.setText("◀")
            self._btn_toggle_explorer.setToolTip("Collapse explorer panel")
    
    def _populate_project_tree(self):
        """Populate the project tree with optimization runs grouped hierarchically."""
        self._project_tree.clear()
        
        if self._project is None or not self._project.optimization_runs:
            return
        
        # Group runs by: optimizer -> degree -> sections -> continuity -> control points
        from collections import defaultdict
        
        # Build hierarchical structure (5 levels)
        tree_data = defaultdict(lambda: defaultdict(lambda: defaultdict(lambda: defaultdict(list))))
        
        for run in self._project.optimization_runs:
            opt_name = run.optimization_config.optimizer.display_name
            cfg = run.spline_config
            degree_key = f"Degree {cfg.degree}"
            sections_key = f"{cfg.num_sections} section{'s' if cfg.num_sections > 1 else ''}"
            cont_key = f"{cfg.continuity.name}"
            tree_data[opt_name][degree_key][sections_key][cont_key].append(run)
        
        # Build tree items
        for opt_name, degrees in sorted(tree_data.items()):
            opt_item = QTreeWidgetItem([f"🔧 {opt_name}"])
            opt_item.setData(0, Qt.ItemDataRole.UserRole, ("optimizer", opt_name))
            
            for degree_key, sections in sorted(degrees.items()):
                degree_item = QTreeWidgetItem([f"📐 {degree_key}"])
                degree_item.setData(0, Qt.ItemDataRole.UserRole, ("degree", degree_key))
                
                for sections_key, continuities in sorted(sections.items()):
                    sections_item = QTreeWidgetItem([f"📊 {sections_key}"])
                    sections_item.setData(0, Qt.ItemDataRole.UserRole, ("sections", sections_key))
                    
                    for cont_key, runs in sorted(continuities.items()):
                        cont_item = QTreeWidgetItem([f"🔗 {cont_key}"])
                        cont_item.setData(0, Qt.ItemDataRole.UserRole, ("continuity", cont_key, runs))
                        
                        # Sort runs by control points
                        runs_sorted = sorted(runs, key=lambda r: r.spline_config.num_control_points)
                        
                        for run in runs_sorted:
                            n_ctrl = run.spline_config.num_control_points
                            error = run.result.final_error
                            run_item = QTreeWidgetItem([f"📄 {n_ctrl} pts ({error:.2e})"])
                            run_item.setData(0, Qt.ItemDataRole.UserRole, ("run", run))
                            run_item.setToolTip(0, f"Time: {run.result.elapsed_seconds:.2f}s, "
                                                  f"Evals: {run.result.num_evaluations}")
                            cont_item.addChild(run_item)
                        
                        sections_item.addChild(cont_item)
                    degree_item.addChild(sections_item)
                opt_item.addChild(degree_item)
            self._project_tree.addTopLevelItem(opt_item)
        
        # Expand all by default
        self._project_tree.expandAll()
    
    def _on_tree_selection_changed(self):
        """Handle tree selection changes."""
        selected_items = self._project_tree.selectedItems()
        
        if not selected_items:
            self._selected_runs = []
            self._btn_delete_run.setEnabled(False)
            self._lbl_run_details.setText("Select a run to view details")
            self._comparison_curve.setData([], [])
            self._comparison_marker.setData([], [])
            return
        
        # Collect all selected runs (including from folder selections)
        runs = []
        for item in selected_items:
            data = item.data(0, Qt.ItemDataRole.UserRole)
            if data is None:
                continue
            
            if data[0] == "run":
                runs.append(data[1])
            elif data[0] == "continuity":
                # Clicking a continuity folder selects all its runs
                runs.extend(data[2])
        
        self._selected_runs = runs
        self._btn_delete_run.setEnabled(len(runs) > 0)
        
        if len(runs) == 0:
            self._lbl_run_details.setText("Select a run to view details")
            self._comparison_curve.setData([], [])
            self._comparison_marker.setData([], [])
        elif len(runs) == 1:
            # Single run selected - show details and update main plots
            run = runs[0]
            self._show_run_details(run)
            self._load_run_to_plots(run)
            # Update comparison plot with siblings
            self._update_comparison_plot_for_run(run)
        else:
            # Multiple runs selected - show comparison
            self._lbl_run_details.setText(f"{len(runs)} runs selected")
            self._update_comparison_plot(runs)
    
    def _on_tree_item_double_clicked(self, item: QTreeWidgetItem, column: int):
        """Handle double-click to load run settings into UI."""
        data = item.data(0, Qt.ItemDataRole.UserRole)
        if data is None or data[0] != "run":
            return
        
        run = data[1]
        cfg = run.spline_config
        opt = run.optimization_config
        
        # Load settings into UI controls
        self._spin_degree.setValue(cfg.degree)
        self._spin_ctrl.setValue(cfg.num_control_points)
        
        for i in range(self._combo_cont.count()):
            if self._combo_cont.itemData(i) == cfg.continuity:
                self._combo_cont.setCurrentIndex(i)
                break
        
        for i in range(self._combo_opt.count()):
            if self._combo_opt.itemData(i) == opt.optimizer:
                self._combo_opt.setCurrentIndex(i)
                break
        
        self.statusBar().showMessage(f"Loaded settings from run: {cfg.num_control_points} ctrl pts, {opt.optimizer.display_name}")
    
    def _show_run_details(self, run: OptimizationRun):
        """Display details for a single run."""
        cfg = run.spline_config
        opt = run.optimization_config
        res = run.result
        
        details = (
            f"<b>{opt.optimizer.display_name}</b><br>"
            f"Degree: {cfg.degree}, Ctrl pts: {cfg.num_control_points}<br>"
            f"Continuity: {cfg.continuity.name}<br>"
            f"Metric: {opt.metric.display_name}<br>"
            f"<br>"
            f"<b>Result:</b><br>"
            f"Error: {res.final_error:.4e}<br>"
            f"Iterations: {res.num_iterations}<br>"
            f"Evaluations: {res.num_evaluations}<br>"
            f"Time: {res.elapsed_seconds:.2f}s<br>"
            f"Converged: {'✓' if res.converged else '✗'}"
        )
        self._lbl_run_details.setText(details)
    
    def _load_run_to_plots(self, run: OptimizationRun):
        """Load a run's data into the main plots."""
        # Update fit result
        self._fit_result = run.result
        
        # Update loss history
        self._loss_x_iters = [r.iteration_number for r in run.loss_history]
        self._loss_x_time = [r.elapsed_seconds for r in run.loss_history]
        self._loss_y = [r.error_value for r in run.loss_history]
        
        # Update plots
        self._plot_fitted_spline()
        self._set_loss_curve_data()
        self._refresh_curvature_comb()
        
        # Enable save buttons
        self._set_save_enabled(True)
    
    def _update_comparison_plot_for_run(self, selected_run: OptimizationRun):
        """Update comparison plot showing siblings of the selected run."""
        if self._project is None:
            return
        
        # Find all runs with same optimizer, degree, sections, and continuity
        siblings = []
        for run in self._project.optimization_runs:
            if (run.optimization_config.optimizer == selected_run.optimization_config.optimizer and
                run.spline_config.degree == selected_run.spline_config.degree and
                run.spline_config.num_sections == selected_run.spline_config.num_sections and
                run.spline_config.continuity == selected_run.spline_config.continuity):
                siblings.append(run)
        
        if len(siblings) > 1:
            # Sort by control points
            siblings.sort(key=lambda r: r.spline_config.num_control_points)
            x = [r.spline_config.num_control_points for r in siblings]
            y = [r.result.final_error for r in siblings]
            self._comparison_curve.setData(x, y)
            
            # Mark selected run
            sel_x = selected_run.spline_config.num_control_points
            sel_y = selected_run.result.final_error
            self._comparison_marker.setData([sel_x], [sel_y])
        else:
            self._comparison_curve.setData([], [])
            self._comparison_marker.setData([], [])
    
    def _update_comparison_plot(self, runs: List[OptimizationRun]):
        """Update comparison plot for multiple selected runs."""
        if not runs:
            self._comparison_curve.setData([], [])
            self._comparison_marker.setData([], [])
            return
        
        # Sort by control points
        runs_sorted = sorted(runs, key=lambda r: r.spline_config.num_control_points)
        x = [r.spline_config.num_control_points for r in runs_sorted]
        y = [r.result.final_error for r in runs_sorted]
        self._comparison_curve.setData(x, y)
        self._comparison_marker.setData([], [])  # No single selection when multiple selected
    
    def _on_delete_selected_runs(self):
        """Delete selected runs from the project."""
        if not self._selected_runs or self._project is None:
            return
        
        count = len(self._selected_runs)
        
        # Remove runs from project
        for run in self._selected_runs:
            if run in self._project.optimization_runs:
                self._project.optimization_runs.remove(run)
        
        self._project_modified = True
        self._selected_runs = []
        
        # Refresh tree
        self._populate_project_tree()
        
        # Update project label
        n_runs = len(self._project.optimization_runs)
        proj_name = os.path.basename(self._project_path) if self._project_path else "Unsaved"
        self._lbl_project.setText(
            f"Project: {proj_name}*\n"
            f"{n_runs} optimization run(s)"
        )
        
        self.statusBar().showMessage(f"Deleted {count} run(s)")
    
    # -------------------------------------------------------------------------
    # Batch Operations
    # -------------------------------------------------------------------------
    
    def _on_batch_convert(self):
        """Run batch conversion."""
        # Validate directories
        if not self._batch_src_dir or not os.path.isdir(self._batch_src_dir):
            self.statusBar().showMessage("Set a valid source directory.")
            return
        if not self._batch_dst_dir or not os.path.isdir(self._batch_dst_dir):
            self.statusBar().showMessage("Set a valid target directory.")
            return
        
        # Gather .dat files
        files = [
            f for f in sorted(os.listdir(self._batch_src_dir))
            if f.lower().endswith('.dat') and '.spline.' not in f.lower()
        ]
        
        if not files:
            self.statusBar().showMessage("No .dat files found in source.")
            return
        
        # Get configuration
        try:
            config = self._get_spline_config()
            opt_config = self._get_optimization_config()
            fairness_weights = self._get_fairness_weights()
        except ValueError as e:
            self.statusBar().showMessage(str(e))
            return
        
        self._cancel_requested = False
        self._set_fitting_ui(True)
        
        start_time = time.perf_counter()
        done = 0
        failed = 0
        
        for idx, fname in enumerate(files, 1):
            if self._cancel_requested:
                break
            
            fpath = os.path.join(self._batch_src_dir, fname)
            
            try:
                # Parse airfoil
                filename_name, content_name, coords, max_precision = parse_airfoil_data(fpath)
                
                if not coords:
                    raise RuntimeError("Failed to parse")
                
                airfoil = create_airfoil_data(
                    coords,
                    filename=filename_name or fname,
                    name=content_name or filename_name or "",
                    precision=max_precision if isinstance(max_precision, int) else 6,
                    num_sections=config.num_sections,
                )
                
                # Check for existing output
                base_name = airfoil.filename or airfoil.name
                out_path = os.path.join(
                    self._batch_dst_dir,
                    f"{base_name}.deg{config.degree}.spline.dat"
                )
                
                if os.path.exists(out_path):
                    self.statusBar().showMessage(f"[{idx}/{len(files)}] Skip: {out_path}")
                    QApplication.processEvents()
                    continue
                
                # Compute bounds
                bounds = compute_optimization_bounds(
                    airfoil, config,
                    optimize_le_position=opt_config.optimize_le_position,
                )
                
                # Reset tracking
                reset_iteration_tracking()
                
                # Status update
                batch_start = time.perf_counter()
                self.statusBar().showMessage(f"[{idx}/{len(files)}] Fitting {fname}...")
                QApplication.processEvents()
                
                # Batch callback for progress updates
                batch_last_update = batch_start
                
                def batch_callback(x: np.ndarray, error: float) -> bool:
                    nonlocal batch_last_update
                    if self._cancel_requested:
                        return True
                    
                    current_time = time.perf_counter()
                    if current_time - batch_last_update >= 1.0:  # Update every 1 second
                        batch_last_update = current_time
                        eval_count = get_evaluation_count()
                        batch_elapsed = current_time - batch_start
                        self.statusBar().showMessage(
                            f"[{idx}/{len(files)}] {fname}: {eval_count} evals, "
                            f"err ˜ {format_error(error)}, t={format_duration(batch_elapsed)}"
                        )
                        QApplication.processEvents()
                    return False
                
                # Get param optimizer settings
                param_opt_outer = self._get_param_opt_settings()
                
                # Run optimization with progress callback
                result = run_optimization(
                    config,
                    opt_config,
                    airfoil,
                    fairness_weights,
                    bounds,
                    callback=batch_callback,
                    param_opt_outer_optimizer=param_opt_outer,
                    orth_lsq_use_local_bounds=self._check_orth_lsq_local_bounds.isChecked(),
                )
                
                if result.x is None:
                    raise RuntimeError("Optimization failed")
                
                # Construct control points for all sections
                section_ctrl_pts = construct_control_points(
                    result.x, config,
                    [list(sec) for sec in airfoil.sections],
                    optimize_le_position=opt_config.optimize_le_position,
                )
                
                # Export
                header_name = airfoil.name or airfoil.filename
                export_spline_data(
                    out_path,
                    config.degree,
                    section_ctrl_pts,
                    name=header_name,
                    precision=8,
                )
                
                done += 1
                batch_elapsed = time.perf_counter() - batch_start
                eval_count = get_evaluation_count()
                self.statusBar().showMessage(
                    f"[{idx}/{len(files)}] Done: {fname} | {eval_count} evals, "
                    f"err ˜ {format_error(result.fun)}, t={format_duration(batch_elapsed)}"
                )
                QApplication.processEvents()
                
            except Exception as e:
                failed += 1
                self.statusBar().showMessage(f"[{idx}/{len(files)}] Failed: {fname} - {e}")
                self._play_error_chime()
                QApplication.processEvents()
        
        elapsed = time.perf_counter() - start_time
        
        if self._cancel_requested:
            msg = f"Batch cancelled after {format_duration(elapsed)}. Completed {done}/{len(files)}, failed {failed}."
        else:
            msg = f"Batch complete! {done} files in {format_duration(elapsed)} ({failed} failed)"
        
        self.statusBar().showMessage(msg)
        self._set_fitting_ui(False)
    
    # -------------------------------------------------------------------------
    # Fitting Operation
    # -------------------------------------------------------------------------
    
    def _on_fit(self):
        """Run spline fitting on the current airfoil."""
        if self._airfoil is None:
            self.statusBar().showMessage("Load an airfoil first.")
            return
        
        try:
            config = self._get_spline_config()
            opt_config = self._get_optimization_config()
            fairness_weights = self._get_fairness_weights()
        except ValueError as e:
            self.statusBar().showMessage(str(e))
            return
        
        # Check for active parameter sweep
        active_sweep = self._get_active_sweep()
        if active_sweep is not None:
            self._run_sweep_fit(config, opt_config, fairness_weights, active_sweep)
            return
        
        # Clear sweep state when doing single fit
        self._sweep_results = []
        self._sweep_mode = False
        
        # Show setup message
        n_ctrl = config.num_control_points
        degree = config.degree
        # Format continuity as "C1", "C2" etc. (parametric continuity)
        cont_level = config.continuity.name[1]  # Extract the number from "G0", "G1", etc.
        mode = f"C{cont_level}"
        self.statusBar().showMessage(
            f"Preparing {n_ctrl} control points, degree {degree}, {mode} continuity..."
        )
        QApplication.processEvents()
        
        # Compute bounds
        bounds = compute_optimization_bounds(
            self._airfoil, config,
            optimize_le_position=opt_config.optimize_le_position,
        )
        n_vars = len(bounds)
        
        # Reset state
        self._cancel_requested = False
        self._clear_plot_items()
        self._reset_loss_plot()
        reset_iteration_tracking()
        
        self._set_fitting_ui(True)
        start_time = time.perf_counter()
        
        # Early stopping state
        best_error = float('inf')
        patience = max(50, opt_config.max_iterations // 20)
        no_improvement = 0
        early_stopped = False
        
        # Progress tracking for non-live mode
        last_status_update = start_time
        status_update_interval = 0.5  # Update status bar every 0.5 seconds

        # Initialize logger
        run_name = self._airfoil.name or self._airfoil.filename
        error_logger = OptimizerErrorLogger(run_name=run_name)
        
        # Show initial status
        opt_name = opt_config.optimizer.display_name
        metric_name = opt_config.metric.display_name
        self.statusBar().showMessage(
            f"Starting {opt_name} ({n_vars} variables, {metric_name} error)..."
        )
        QApplication.processEvents()

        def iteration_callback(x: np.ndarray, error: float) -> bool:
            """Handle optimizer iteration updates."""
            nonlocal best_error, no_improvement, early_stopped, last_status_update
            
            # Check cancellation
            if self._cancel_requested:
                return True
            
            # Get current state
            eval_count = get_evaluation_count()
            iteration = increment_iteration()
            
            # Calculate elapsed time
            current_time = time.perf_counter()
            elapsed = current_time - start_time
            
            # Log error with elapsed time
            error_logger.log(iteration, eval_count, error, elapsed)
            
            # Update loss plot data from logger (iteration-based only)
            self._loss_x_iters = list(error_logger.iterations)
            self._loss_y = [max(e, 1e-12) for e in error_logger.errors]
            self._loss_x_time = list(error_logger.elapsed_times)
            
            # Find best error
            best_so_far = min(error_logger.errors) if error_logger.errors else error
            
            # Check for improvement
            if math.isfinite(best_so_far) and best_so_far < best_error:
                if math.isfinite(best_error) and abs(best_error) > 0:
                    improvement = (best_error - best_so_far) / abs(best_error)
                else:
                    improvement = 1.0
                if improvement > 1e-6:
                    no_improvement = 0
                else:
                    no_improvement += 1
                best_error = best_so_far
            else:
                no_improvement += 1
            
            # Early stopping
            if no_improvement >= patience:
                early_stopped = True
                return True
            
            # Get live preview mode: 0=Minimal, 1=Moderate, 2=Detailed
            live_mode = self._slider_live.value()
            
            # Check if optimizer uses direct control points (iterative algebraic)
            is_direct_cp = opt_config.optimizer.is_iterative_algebraic
            
            # Build status message
            status_msg = (
                f"Fitting... t={format_duration(elapsed)} | "
                f"Iter {iteration} | Evals {eval_count} | Best ˜ {format_error(best_so_far)}"
            )
            
            if live_mode == 2:
                # Detailed: update plots on every callback
                self._update_live_plot(x, config, opt_config.optimize_le_position, is_direct_cp)
                self._set_loss_curve_data()
                self.statusBar().showMessage(status_msg)
                
            elif live_mode == 1:
                # Moderate: update plots every 1 second
                if current_time - last_status_update >= 1.0:
                    last_status_update = current_time
                    self._update_live_plot(x, config, opt_config.optimize_le_position, is_direct_cp)
                    self._set_loss_curve_data()
                    self.statusBar().showMessage(status_msg)
                    
            else:
                # Minimal: only status bar updates (every 0.5s)
                if current_time - last_status_update >= status_update_interval:
                    last_status_update = current_time
                    self.statusBar().showMessage(status_msg)
            
            QApplication.processEvents()
            return False
        
        # Get param optimizer settings
        param_opt_outer = self._get_param_opt_settings()
        
        try:
            # Run optimization
            result = run_optimization(
                config,
                opt_config,
                self._airfoil,
                fairness_weights,
                bounds,
                callback=iteration_callback,
                param_opt_outer_optimizer=param_opt_outer,
                orth_lsq_use_local_bounds=self._check_orth_lsq_local_bounds.isChecked(),
            )
            
            elapsed = time.perf_counter() - start_time
            
            if result.x is not None:
                # Build fit result
                # For algebraic methods, control points are computed directly
                if result.section_control_points is not None:
                    section_ctrl_pts = result.section_control_points
                else:
                    section_ctrl_pts = construct_control_points(
                        result.x, config,
                        [list(sec) for sec in self._airfoil.sections],
                        optimize_le_position=opt_config.optimize_le_position,
                    )
                
                self._fit_result = FitResult(
                    section_control_points=section_ctrl_pts,
                    degree=config.degree,
                    final_error=result.fun,
                    num_iterations=result.nit,
                    num_evaluations=get_evaluation_count(),
                    elapsed_seconds=elapsed,
                    converged=not (self._cancel_requested or early_stopped),
                    early_stopped=early_stopped,
                    cancelled=self._cancel_requested,
                )
                
                # Build loss history from logger (iteration-based)
                loss_history = [
                    IterationRecord(
                        iteration_number=it,
                        error_value=err,
                        elapsed_seconds=t,
                    )
                    for it, err, t in zip(
                        error_logger.iterations,
                        error_logger.errors,
                        error_logger.elapsed_times,
                    )
                ]
                
                # Add optimization run to project
                self._add_optimization_run_to_project(
                    spline_config=config,
                    opt_config=opt_config,
                    fairness_weights=fairness_weights,
                    result=self._fit_result,
                    loss_history=loss_history,
                )
                
                # Plot final result
                self._plot_fitted_spline()
                self._refresh_curvature_comb()
            
            # Always update loss plot at completion (for Minimal mode)
            if self._loss_x_iters and self._loss_y:
                self._set_loss_curve_data()
            
            # Save log
            cont_level = config.continuity.name[1]
            extra_info = f"mode=C{cont_level}, degree={config.degree}"
            log_path = error_logger.save(
                optimizer_key=opt_config.optimizer.value,
                extra_info=extra_info,
            )
            if log_path:
                print(f"Log saved: {log_path}")
            
            # Status message with detailed info
            eval_count = get_evaluation_count()
            iterations = result.nit
            opt_name = opt_config.optimizer.display_name
            
            if self._cancel_requested:
                msg = f"Cancelled: {iterations} iters, {eval_count} evals in {format_duration(elapsed)} | Best ˜ {format_error(result.fun)}"
            elif early_stopped:
                msg = f"Converged ({opt_name}): {iterations} iters, {eval_count} evals in {format_duration(elapsed)} | Error ˜ {format_error(result.fun)}"
            else:
                msg = f"Completed ({opt_name}): {iterations} iters, {eval_count} evals in {format_duration(elapsed)} | Error ˜ {format_error(result.fun)}"
            
            self.statusBar().showMessage(msg)
            
            # Play completion chime (only if not cancelled)
            if not self._cancel_requested:
                self._play_completion_chime()
        
        except ValueError as e:
            # Handle errors like "control points must be greater than degree"
            self.statusBar().showMessage(f"Fitting error: {e}")
            self._play_error_chime()
            
        finally:
            self._set_fitting_ui(False)
    
    def _on_cancel(self):
        """Handle cancel button click."""
        self._cancel_requested = True
        self.statusBar().showMessage("Cancelling... please wait")
    
    def _run_sweep_fit(
        self,
        config: SplineConfig,
        opt_config: OptimizationConfig,
        fairness_weights: FairnessWeights,
        sweep_box: Optional[SweepableSpinBox] = None,
    ):
        """Run sweep of fits with varying parameter values."""
        from dataclasses import replace as dc_replace

        if sweep_box is None:
            return

        min_val, max_val = sweep_box.sweep_range

        # Get param optimizer settings (used if PARAM_OPT selected)
        param_opt_outer = self._get_param_opt_settings()

        # Ensure min <= max
        if min_val > max_val:
            min_val, max_val = max_val, min_val

        # Determine which parameter is being swept
        if sweep_box is self._sweep_ctrl:
            param_name = "Control Points"
            # Ensure minimum is valid for degree + continuity
            actual_min = config.continuity.minimum_control_points(config.degree)
            if min_val < actual_min:
                min_val = actual_min
                self.statusBar().showMessage(
                    f"Adjusted min to {actual_min} (required for degree {config.degree}, {config.continuity.name})"
                )
                QApplication.processEvents()
            sweep_values = list(range(min_val, max_val + 1))
            def make_config(v):
                return dc_replace(config, num_control_points=v)
        elif sweep_box is self._sweep_degree:
            param_name = "Degree"
            sweep_values = list(range(min_val, max_val + 1))
            def make_config(v):
                return dc_replace(config, degree=v)
        else:
            return

        # Reset state
        self._cancel_requested = False
        self._sweep_results = []
        self._sweep_mode = True
        self._clear_plot_items()

        self._set_fitting_ui(True)
        sweep_start_time = time.perf_counter()

        total_fits = len(sweep_values)

        self.statusBar().showMessage(
            f"Sweep: fitting {total_fits} splines ({param_name} {min_val}\u2013{max_val})..."
        )
        QApplication.processEvents()

        # Perform sweep - each fit is like a manual single fit
        for idx, val in enumerate(sweep_values):
            if self._cancel_requested:
                break
            
            # Create config with current parameter value
            sweep_config = make_config(val)
            
            # Compute bounds for this config
            bounds = compute_optimization_bounds(
                self._airfoil, sweep_config,
                optimize_le_position=opt_config.optimize_le_position,
            )
            
            # Reset tracking for each fit
            reset_iteration_tracking()
            fit_start_time = time.perf_counter()
            
            # Initialize logger for this fit (same as single fit)
            run_name = self._airfoil.name or self._airfoil.filename
            error_logger = OptimizerErrorLogger(run_name=run_name)
            
            # Early stopping state for this fit
            best_error = float('inf')
            patience = max(50, opt_config.max_iterations // 20)
            no_improvement = 0
            early_stopped = False
            
            def sweep_iteration_callback(x: np.ndarray, error: float) -> bool:
                """Handle optimizer iteration updates during sweep."""
                nonlocal best_error, no_improvement, early_stopped
                
                if self._cancel_requested:
                    return True
                
                eval_count = get_evaluation_count()
                iteration = increment_iteration()
                
                current_time = time.perf_counter()
                elapsed = current_time - fit_start_time
                
                # Log error with elapsed time
                error_logger.log(iteration, eval_count, error, elapsed)
                
                # Find best error
                best_so_far = min(error_logger.errors) if error_logger.errors else error
                
                # Check for improvement
                if math.isfinite(best_so_far) and best_so_far < best_error:
                    improvement = (best_error - best_so_far) / abs(best_error) if abs(best_error) > 0 else 1.0
                    if improvement > 1e-6:
                        no_improvement = 0
                    else:
                        no_improvement += 1
                    best_error = best_so_far
                else:
                    no_improvement += 1
                
                # Early stopping
                if no_improvement >= patience:
                    early_stopped = True
                    return True
                
                return False
            
            try:
                # Run optimization with callback (same as single fit)
                result = run_optimization(
                    sweep_config,
                    opt_config,
                    self._airfoil,
                    fairness_weights,
                    bounds,
                    callback=sweep_iteration_callback,
                    param_opt_outer_optimizer=param_opt_outer,
                    orth_lsq_use_local_bounds=self._check_orth_lsq_local_bounds.isChecked(),
                )
                
                fit_elapsed = time.perf_counter() - fit_start_time
                
                if result.x is not None:
                    # For algebraic methods, control points are computed directly
                    if result.section_control_points is not None:
                        section_ctrl_pts = result.section_control_points
                    else:
                        section_ctrl_pts = construct_control_points(
                            result.x, sweep_config,
                            [list(sec) for sec in self._airfoil.sections],
                            optimize_le_position=opt_config.optimize_le_position,
                        )
                    
                    fit_result = FitResult(
                        section_control_points=section_ctrl_pts,
                        degree=sweep_config.degree,
                        final_error=result.fun,
                        num_iterations=result.nit,
                        num_evaluations=get_evaluation_count(),
                        elapsed_seconds=fit_elapsed,
                        converged=not (self._cancel_requested or early_stopped),
                        early_stopped=early_stopped,
                        cancelled=self._cancel_requested,
                    )
                    self._sweep_results.append((val, fit_result))
                    
                    # Build loss history from logger (iteration-based)
                    loss_history = [
                        IterationRecord(
                            iteration_number=it,
                            error_value=err,
                            elapsed_seconds=t,
                        )
                        for it, err, t in zip(
                            error_logger.iterations,
                            error_logger.errors,
                            error_logger.elapsed_times,
                        )
                    ]
                    
                    # Add to project (will replace if same config exists)
                    self._add_optimization_run_to_project(
                        spline_config=sweep_config,
                        opt_config=opt_config,
                        fairness_weights=fairness_weights,
                        result=fit_result,
                        loss_history=loss_history,
                    )
                    
            except Exception as e:
                print(f"Sweep fit failed for {param_name}={val}: {e}")
            
            # Update progress with error if available
            progress = (idx + 1) / total_fits * 100
            elapsed = time.perf_counter() - sweep_start_time
            if self._sweep_results and self._sweep_results[-1][0] == val:
                last_error = self._sweep_results[-1][1].final_error
                self.statusBar().showMessage(
                    f"Sweep: {idx + 1}/{total_fits} ({progress:.0f}%) | "
                    f"{param_name}={val}, err={format_error(last_error)} | t={format_duration(elapsed)}"
                )
            else:
                self.statusBar().showMessage(
                    f"Sweep: {idx + 1}/{total_fits} ({progress:.0f}%) | "
                    f"{param_name}={val} | t={format_duration(elapsed)}"
                )
            QApplication.processEvents()
        
        elapsed = time.perf_counter() - sweep_start_time
        
        if self._sweep_results:
            # Update comparison plot to show error vs parameter
            self._comparison_plot.setLabel("bottom", param_name)
            x_data = [r[0] for r in self._sweep_results]
            y_data = [r[1].final_error for r in self._sweep_results]
            self._comparison_curve.setData(x_data, y_data)
            
            # Select the fit with minimum error
            best_idx = min(range(len(self._sweep_results)), 
                          key=lambda i: self._sweep_results[i][1].final_error)
            best_val = self._sweep_results[best_idx][0]
            best_result = self._sweep_results[best_idx][1]
            
            # Mark best on comparison plot
            self._comparison_marker.setData([best_val], [best_result.final_error])
            
            # Update the swept spinner to match best result
            sweep_box.spinbox.setValue(best_val)
            
            # Set _fit_result to the best one and update plots
            self._fit_result = best_result
            self._plot_fitted_spline()
            self._refresh_curvature_comb()
            self._set_save_enabled(True)
            
            msg = (
                f"Sweep complete: {len(self._sweep_results)} fits in {format_duration(elapsed)} | "
                f"Best: {param_name}={best_val}, error ˜ {format_error(best_result.final_error)}"
            )
        else:
            msg = f"Sweep failed - no successful fits"
        
        self.statusBar().showMessage(msg)
        
        # Play completion chime
        if not self._cancel_requested and self._sweep_results:
            self._play_completion_chime()
        
        self._set_fitting_ui(False)
    
    def _play_completion_chime(self):
        """Play a chime sound to indicate optimization completion."""
        try:
            import chime
            chime.theme('material')
            chime.success()
        except Exception:
            pass  # Silently ignore if chime not installed or audio fails
    
    def _play_error_chime(self):
        """Play a chime sound to indicate an error occurred."""
        try:
            import chime
            chime.theme('material')
            chime.error()
        except Exception:
            pass  # Silently ignore if chime not installed or audio fails
    
    # -------------------------------------------------------------------------
    # Visualization
    # -------------------------------------------------------------------------
    
    def _clear_plot_items(self):
        """Remove all curve and control point items from the plot."""
        for key in list(self._curve_items.keys()):
            item = self._curve_items.pop(key)
            try:
                self._plot.removeItem(item)
            except Exception:
                pass
        
        for key in list(self._comb_items.keys()):
            item = self._comb_items.pop(key)
            try:
                self._plot.removeItem(item)
            except Exception:
                pass
    
    def _plot_airfoil(self, coords=None):
        """Plot airfoil coordinate points.
        
        Args:
            coords: Optional list of (x, y) tuples. If None, uses self._airfoil.coordinates.
        """
        if coords is None:
            if self._airfoil is None:
                return
            coords = self._airfoil.coordinates
        
        self._plot.clear()
        x = [p[0] for p in coords]
        y = [p[1] for p in coords]
        self._plot.plot(
            x, y,
            pen=None,
            symbol='o',
            symbolSize=5,
            symbolBrush=Colors.AIRFOIL_POINTS,
            symbolPen=None,
        )
        self._plot.autoRange()
    
    def _reset_loss_plot(self):
        """Clear the loss plot."""
        self._loss_x_iters = []
        self._loss_x_time = []
        self._loss_y = []
        self._loss_plot.clear()
        # Apply log scale based on current selection
        scale = self._combo_log_scale.currentData()
        log_x = scale in ("both", "x")
        log_y = scale in ("both", "y")
        self._loss_plot.getPlotItem().setLogMode(x=log_x, y=log_y)
        # Update axis label based on current selection
        mode = self._combo_loss_x.currentData()
        if mode == "iters":
            label = "Iterations"
        else:  # time
            label = "Time (s)"
        self._loss_plot.setLabel("bottom", label)
        self._loss_curve = self._loss_plot.plot(
            [], [],
            pen=None,
            symbol='o',
            symbolSize=3,
            symbolBrush=Colors.LOSS_POINTS,
            symbolPen=None,
        )
    
    def _set_loss_curve_data(self):
        """Update loss curve with data based on current X-axis selection."""
        if not self._loss_y:
            return
        
        mode = self._combo_loss_x.currentData()
        if mode == "time":
            x_data = self._loss_x_time
        else:  # iters (default)
            x_data = self._loss_x_iters
        
        y_data = self._loss_y
        
        if not x_data or not y_data:
            return
        
        # Downsample if too many points to avoid UI freeze
        n = len(x_data)
        if n > MAX_PLOT_POINTS:
            step = n // MAX_PLOT_POINTS
            x_plot = x_data[::step]
            y_plot = y_data[::step]
        else:
            x_plot = x_data
            y_plot = y_data
        
        # Ensure same length
        min_len = min(len(x_plot), len(y_plot))
        self._loss_curve.setData(x_plot[:min_len], y_plot[:min_len])
    
    def _update_live_plot(
        self,
        variables: np.ndarray,
        config: SplineConfig,
        optimize_le_position: bool = False,
        is_direct_control_points: bool = False,
    ):
        """Update the live preview during optimization.
        
        Args:
            variables: Either optimization variables OR flattened control points
            config: Spline configuration
            optimize_le_position: Whether LE position is being optimized
            is_direct_control_points: If True, variables are flattened control points
                                      (for algebraic methods like Orthogonal LSQ)
        """
        if self._airfoil is None:
            return
        
        try:
            # Build curves for all sections
            if is_direct_control_points:
                # Variables are flattened control points: [x0,y0,x1,y1,...] per section
                # Reconstruct section_ctrl_pts from flat array
                n_ctrl = config.num_control_points
                num_sections = config.num_sections
                section_ctrl_pts = []
                offset = 0
                for _ in range(num_sections):
                    pts = []
                    for i in range(n_ctrl):
                        x = float(variables[offset + 2*i])
                        y = float(variables[offset + 2*i + 1])
                        pts.append((x, y))
                    section_ctrl_pts.append(pts)
                    offset += 2 * n_ctrl
            else:
                section_ctrl_pts = construct_control_points(
                    variables, config,
                    [list(sec) for sec in self._airfoil.sections],
                    optimize_le_position=optimize_le_position,
                )
            
            # Plot each section
            for section_idx, ctrl_pts in enumerate(section_ctrl_pts):
                curve = BSplineCurve2D(config.degree, ctrl_pts)
                
                # Spline curve
                ux, uy = curve.sample(1000)
                
                key = f'live_curve_{section_idx}'
                if key in self._curve_items:
                    try:
                        self._plot.removeItem(self._curve_items[key])
                    except Exception:
                        pass
                
                pen = pg.mkPen(color=Colors.SPLINE_CURVE, width=2)
                self._curve_items[key] = self._plot.plot(ux, uy, pen=pen)
                
                # Control polygon
                cx = [p[0] for p in ctrl_pts]
                cy = [p[1] for p in ctrl_pts]
                
                key = f'live_ctrl_{section_idx}'
                if key in self._curve_items:
                    try:
                        self._plot.removeItem(self._curve_items[key])
                    except Exception:
                        pass
                
                ctrl_pen = pg.mkPen(
                    color=Colors.CONTROL_POLYGON,
                    width=1,
                    style=Qt.PenStyle.DashLine,
                )
                self._curve_items[key] = self._plot.plot(
                    cx, cy,
                    pen=ctrl_pen,
                    symbol='o',
                    symbolSize=5,
                    symbolBrush=Colors.CONTROL_POLYGON,
                    symbolPen=None,
                )
                
        except Exception:
            pass
    
    def _plot_fitted_spline(self):
        """Plot the final fitted splines."""
        if self._fit_result is None:
            return
        
        # Clear live items
        self._clear_plot_items()
        
        try:
            # Plot each section
            for section_idx, ctrl_pts in enumerate(self._fit_result.section_control_points):
                curve = BSplineCurve2D(self._fit_result.degree, ctrl_pts)
                
                # Spline curve
                sx, sy = curve.sample(1000)
                
                pen = pg.mkPen(color=Colors.SPLINE_CURVE, width=2)
                self._curve_items[f'final_curve_{section_idx}'] = self._plot.plot(sx, sy, pen=pen)
                
                # Control polygon
                cx = [p[0] for p in ctrl_pts]
                cy = [p[1] for p in ctrl_pts]
                
                ctrl_pen = pg.mkPen(
                    color=Colors.CONTROL_POLYGON,
                    width=1,
                    style=Qt.PenStyle.DashLine,
                )
                self._curve_items[f'final_ctrl_{section_idx}'] = self._plot.plot(
                    cx, cy,
                    pen=ctrl_pen,
                    symbol='o',
                    symbolSize=5,
                    symbolBrush=Colors.CONTROL_POLYGON,
                    symbolPen=None,
                )
                
        except Exception:
            pass
    
    # -------------------------------------------------------------------------
    # Curvature Comb
    # -------------------------------------------------------------------------
    
    def _update_curvature_comb(self):
        """Show or hide curvature comb based on checkbox."""
        if not self._check_comb.isChecked():
            # Remove comb items
            for key in list(self._comb_items.keys()):
                item = self._comb_items.pop(key)
                try:
                    self._plot.removeItem(item)
                except Exception:
                    pass
        else:
            self._refresh_curvature_comb()
    
    def _refresh_curvature_comb(self):
        """Refresh the curvature comb visualization."""
        if not self._check_comb.isChecked():
            return
        
        if self._fit_result is None:
            return
        
        # Clear existing comb items
        for key in list(self._comb_items.keys()):
            item = self._comb_items.pop(key)
            try:
                self._plot.removeItem(item)
            except Exception:
                pass
        
        scale = self._spin_comb_scale.value()
        density = max(5, self._spin_comb_density.value())
        qty = self._combo_comb_qty.currentData() or 0
        
        try:
            # Draw comb for each section
            for section_idx, ctrl_pts in enumerate(self._fit_result.section_control_points):
                curve = BSplineCurve2D(self._fit_result.degree, ctrl_pts)
                # Use alternating colors for different sections
                which = 'upper' if section_idx % 2 == 0 else 'lower'
                self._draw_curvature_comb(f'{which}_{section_idx}', curve, scale, density, qty)
                
        except Exception:
            pass
    
    def _draw_curvature_comb(
        self,
        which: str,
        curve: BSplineCurve2D,
        scale: float,
        density: int,
        quantity: int,
    ):
        """Draw curvature comb for a single curve."""
        t = np.linspace(0.0, 1.0, density)
        derivs = curve.evaluate_derivatives(t, max_order=min(3, curve.degree))
        
        x = derivs['x']
        y = derivs['y']
        dx = derivs.get('dx', np.zeros_like(x))
        dy = derivs.get('dy', np.zeros_like(y))
        d2x = derivs.get('d2x', np.zeros_like(x))
        d2y = derivs.get('d2y', np.zeros_like(y))
        
        # Compute curvature
        kappa = compute_signed_curvature(dx, dy, d2x, d2y)
        
        # Compute arc length
        speed = np.hypot(dx, dy)
        dt = 1.0 / (density - 1) if density > 1 else 1.0
        ds = np.maximum(0.5 * (speed[1:] + speed[:-1]) * dt, 0.0)
        s = np.zeros_like(x)
        s[1:] = np.cumsum(ds)
        
        # Ensure strictly increasing s
        mask = np.diff(s) <= 1e-14
        if np.any(mask):
            fix = np.maximum(np.diff(s), 1e-12)
            s[1:] = s[0] + np.cumsum(fix)
        
        # Compute displayed quantity
        if quantity >= 1:
            val = np.gradient(kappa, s, edge_order=2)
        else:
            val = kappa
        
        if quantity >= 2:
            val = np.gradient(val, s, edge_order=2)
        
        if quantity >= 3:
            val = np.gradient(val, s, edge_order=2)
        
        # Compute normals
        mag = np.hypot(dx, dy)
        with np.errstate(divide='ignore', invalid='ignore'):
            nx = np.where(mag > 1e-12, dy / mag, 0.0)
            ny = np.where(mag > 1e-12, -dx / mag, 0.0)
        
        # Comb tips
        cx = x + nx * val * scale
        cy = y + ny * val * scale
        
        # Build comb segments
        seg_x = []
        seg_y = []
        for x0, y0, x1, y1 in zip(x, y, cx, cy):
            seg_x.extend([x0, x1, np.nan])
            seg_y.extend([y0, y1, np.nan])
        
        # Colors based on which key (handles 'upper_0', 'lower_1', etc.)
        if which.startswith('upper'):
            comb_color = Colors.COMB_UPPER
            tips_color = Colors.COMB_TIPS_UPPER
        else:
            comb_color = Colors.COMB_LOWER
            tips_color = Colors.COMB_TIPS_LOWER
        
        # Draw comb lines
        pen = pg.mkPen(color=comb_color, width=1)
        self._comb_items[f'comb_{which}'] = self._plot.plot(seg_x, seg_y, pen=pen)
        
        # Draw tips
        tips_pen = pg.mkPen(color=tips_color, width=1, style=Qt.PenStyle.DashLine)
        self._comb_items[f'tips_{which}'] = self._plot.plot(cx, cy, pen=tips_pen)

