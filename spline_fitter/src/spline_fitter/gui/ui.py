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
from typing import Optional

import pyqtgraph as pg
from PyQt6.QtCore import Qt, QDir, QSettings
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
    QDialogButtonBox,
    QTextBrowser,
    QTreeWidget,
    QLineEdit,
    QInputDialog,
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
)
from ..geometry import create_airfoil_data
from ..io import parse_airfoil_data, export_airfoil_data, export_spline_data
from ..analysis import default_tolerance, fit_report, format_report_html, scipy_curves

from .widgets import Colors, CollapsibleSection, SweepableSpinBox, SweepableDoubleSpinBox
from .plotting import PlotManager
from .project import ProjectManager
from .fitting import FittingController
from .batch import BatchController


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

        # Settings persistence
        self._settings = QSettings("MSFra", "AirfoilSplineFitter")

        # Sweep group (mutual exclusion for parameter sweep toggles)
        self._sweep_group: list = []

        # Build UI
        self._build_ui()

        # Create plot manager (after UI is built, owns all plot state)
        self._plot_manager = PlotManager(
            self._plot, self._loss_plot, self._comparison_plot,
        )

        # Create controllers
        self._project_manager = ProjectManager(self)
        self._fitting_controller = FittingController(self)
        self._batch_controller = BatchController(self)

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
        loss_layout.addWidget(self._loss_plot)
        bottom_plots_layout.addWidget(loss_container, stretch=1)

        # Comparison plot (error vs control points)
        self._comparison_plot = pg.PlotWidget(parent=bottom_plots)
        self._comparison_plot.showGrid(x=True, y=True, alpha=0.25)
        self._comparison_plot.setLabel("bottom", "Control Points")
        self._comparison_plot.setLabel("left", "Error")
        self._comparison_plot.getPlotItem().setLogMode(x=False, y=True)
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

        file_menu.addSeparator()
        self._action_save_dat = file_menu.addAction("Save Fitted (.dat)...")
        self._action_save_dat.setEnabled(False)
        self._action_save_spline = file_menu.addAction("Save Spline (.spline.dat)...")
        self._action_save_spline.setEnabled(False)
        self._action_export_cad = file_menu.addAction("Export CAD (STEP/IGES/DXF)...")
        self._action_export_cad.setShortcut("Ctrl+E")
        self._action_export_cad.setEnabled(False)

        file_menu.addSeparator()
        self._action_open_project = file_menu.addAction("Open &Project...")
        self._action_save_project = file_menu.addAction("&Save Project")
        self._action_save_project.setShortcut("Ctrl+S")
        self._action_save_project.setEnabled(False)
        self._action_save_project_as = file_menu.addAction("Save Project &As...")
        self._action_save_project_as.setEnabled(False)

        file_menu.addSeparator()
        self._action_batch = file_menu.addAction("&Batch Convert...")

        file_menu.addSeparator()
        exit_action = file_menu.addAction("E&xit")
        exit_action.setShortcut("Alt+F4")
        exit_action.triggered.connect(self.close)

        # View menu
        view_menu = menubar.addMenu("&View")
        self._action_fit_report = view_menu.addAction("&Fit Report...")
        self._action_fit_report.setShortcut("Ctrl+R")
        self._action_fit_report.setEnabled(False)
        self._action_view_report = view_menu.addAction("&Benchmark Report...")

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
        self._btn_save_spline.setToolTip("Save spline control points and knots (.spline.dat)")
        save_row.addWidget(self._btn_save_spline)
        self._btn_export_cad = QPushButton("Export CAD")
        self._btn_export_cad.setEnabled(False)
        self._btn_export_cad.setToolTip("Export the exact B-spline curves as STEP, IGES or DXF")
        save_row.addWidget(self._btn_export_cad)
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
        self._combo_cont.addItem("0 - Position", userData=ContinuityMode.G0)
        self._combo_cont.addItem("1 - Tangent", userData=ContinuityMode.G1)
        self._combo_cont.addItem("2 - Curvature", userData=ContinuityMode.G2)
        self._combo_cont.addItem("3 - Curvature rate", userData=ContinuityMode.G3)
        self._combo_cont.setCurrentIndex(2)
        self._combo_cont.setToolTip(
            "Smoothness at junctions:\n"
            "0 = Position only, 1 = Tangent,\n"
            "2 = Curvature, 3 = Curvature rate"
        )
        form.addRow("Smoothness:", self._combo_cont)

        self._combo_cont_kind = QComboBox()
        self._combo_cont_kind.addItem("Geometric (G)", userData=True)
        self._combo_cont_kind.addItem("Parametric (C)", userData=False)
        self._combo_cont_kind.setToolTip(
            "Geometric: tangent direction, curvature and curvature rate match\n"
            "across the junction (what CAD calls G1/G2/G3).\n"
            "Parametric: the derivative vectors themselves match (C1/C2/C3),\n"
            "which is stricter and needs more control points.\n"
            "Only VarPro LM supports geometric continuity; other optimizers\n"
            "always use parametric."
        )
        form.addRow("Continuity Type:", self._combo_cont_kind)

        self._edit_junctions = QLineEdit()
        self._edit_junctions.setPlaceholderText("e.g. G2, C1  (blank = same everywhere)")
        self._edit_junctions.setToolTip(
            "Continuity of each junction in order, overriding the two settings\n"
            "above. One entry per junction (sections - 1), each G0-G3 or C0-C3.\n"
            "VarPro LM only."
        )
        form.addRow("Per Junction:", self._edit_junctions)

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

        # VarPro tolerance mode
        self._tolerance_container = QWidget()
        tol_form = QFormLayout(self._tolerance_container)
        tol_form.setContentsMargins(0, 0, 0, 0)
        tol_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)

        self._check_tolerance_mode = QCheckBox("Tolerance mode")
        self._check_tolerance_mode.setChecked(True)
        self._check_tolerance_mode.setToolTip(
            "Find the fewest control points (with non-uniform knots) that keep\n"
            "every data point within the tolerance. The control point count\n"
            "setting is ignored."
        )
        tol_form.addRow("", self._check_tolerance_mode)

        tol_row = QHBoxLayout()
        tol_row.setSpacing(4)
        self._spin_tolerance = QDoubleSpinBox()
        self._spin_tolerance.setRange(1e-9, 1.0)
        self._spin_tolerance.setDecimals(9)
        self._spin_tolerance.setSingleStep(1e-6)
        self._spin_tolerance.setValue(1e-5)
        self._spin_tolerance.setToolTip("Maximum orthogonal distance of any data point to the curve.")
        tol_row.addWidget(self._spin_tolerance, stretch=1)
        self._check_auto_tolerance = QCheckBox("Auto")
        self._check_auto_tolerance.setChecked(True)
        self._check_auto_tolerance.setToolTip(
            "Derive the tolerance from the decimal precision of the file and\n"
            "the estimated noise of the points."
        )
        tol_row.addWidget(self._check_auto_tolerance)
        tol_form.addRow("Tolerance:", tol_row)

        self._check_fairing = QCheckBox("Fair within tolerance")
        self._check_fairing.setChecked(True)
        self._check_fairing.setToolTip(
            "Use the remaining tolerance to smooth the curvature distribution\n"
            "(minimizes the integral of (d\u03ba/ds)\u00b2)."
        )
        tol_form.addRow("", self._check_fairing)
        self._tolerance_container.setVisible(False)
        section.add_widget(self._tolerance_container)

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

        # Bending energy weight (GN-VarPro, sweepable)
        self._lbl_smoothing_weight = QLabel("Smoothing Weight:")
        self._spin_smoothing_weight = QDoubleSpinBox()
        self._spin_smoothing_weight.setRange(0.0, 1e12)
        self._spin_smoothing_weight.setDecimals(12)
        self._spin_smoothing_weight.setSingleStep(0.001)
        self._spin_smoothing_weight.setValue(0.001)
        self._spin_smoothing_weight.setToolTip("Bending energy weight for GN-VarPro (0=off, 1e-3=default).")
        self._sweep_smoothing_weight = SweepableDoubleSpinBox(
            self._spin_smoothing_weight, group=self._sweep_group, default_steps=10,
        )
        self._lbl_smoothing_weight.setVisible(False)
        self._sweep_smoothing_weight.setVisible(False)
        adv_form.addRow(self._lbl_smoothing_weight, self._sweep_smoothing_weight)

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

        self._check_knots = QCheckBox("Show Knots")
        self._check_knots.setChecked(False)
        self._check_knots.setToolTip("Mark the curve points at the knots of every section.")
        layout.addWidget(self._check_knots)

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
        tolerance_mode = is_gn_varpro and self._check_tolerance_mode.isChecked()
        self._tolerance_container.setVisible(is_gn_varpro)
        self._spin_tolerance.setEnabled(tolerance_mode and not self._check_auto_tolerance.isChecked())
        self._check_auto_tolerance.setEnabled(tolerance_mode)
        self._check_fairing.setEnabled(tolerance_mode)
        self._lbl_smoothing_weight.setVisible(is_gn_varpro and not tolerance_mode)
        self._sweep_smoothing_weight.setVisible(is_gn_varpro and not tolerance_mode)
        if tolerance_mode:
            for sweep_box in (self._sweep_ctrl, self._sweep_smoothing_weight):
                if sweep_box.is_sweep_active:
                    sweep_box.stop_sweep()
        self._sweep_ctrl.setEnabled(not self._is_fitting and not tolerance_mode)
        self._sweep_smoothing_weight.setEnabled(not self._is_fitting)
        self._param_opt_container.setVisible(is_param_opt)
        self._check_orth_lsq_local_bounds.setVisible(
            opt_type == OptimizerType.ORTHOGONAL_LSQ
        )
        geometric_ok = is_gn_varpro
        self._combo_cont_kind.setEnabled(geometric_ok and not self._is_fitting)
        self._edit_junctions.setEnabled(geometric_ok and not self._is_fitting)

    def _update_auto_tolerance(self):
        """Fill in the automatic tolerance for the loaded airfoil."""
        if self._airfoil is None or not self._check_auto_tolerance.isChecked():
            return
        try:
            tol = default_tolerance(self._airfoil.coordinates, self._airfoil.precision)
            self._spin_tolerance.setValue(tol)
        except Exception:
            pass

    # -------------------------------------------------------------------------
    # Signal Connections
    # -------------------------------------------------------------------------

    def _connect_signals(self):
        """Connect UI signals to handlers."""
        # Menu bar actions
        self._action_open.triggered.connect(self._on_open_file)
        self._action_save_dat.triggered.connect(self._on_save_fitted)
        self._action_save_spline.triggered.connect(self._on_save_spline)
        self._action_open_project.triggered.connect(self._project_manager.on_open_project)
        self._action_save_project.triggered.connect(self._project_manager.on_save_project)
        self._action_save_project_as.triggered.connect(self._project_manager.on_save_project_as)
        self._action_batch.triggered.connect(self._batch_controller.on_batch_dialog)
        self._action_view_report.triggered.connect(self._on_view_report)
        self._action_export_cad.triggered.connect(self._on_export_cad)
        self._action_fit_report.triggered.connect(self._on_fit_report)

        # Save buttons
        self._btn_save_dat.clicked.connect(self._on_save_fitted)
        self._btn_save_spline.clicked.connect(self._on_save_spline)
        self._btn_export_cad.clicked.connect(self._on_export_cad)

        # Tolerance mode
        self._check_tolerance_mode.toggled.connect(
            lambda _: self._on_optimizer_changed(self._combo_opt.currentIndex())
        )
        self._check_auto_tolerance.toggled.connect(
            lambda _: (self._update_auto_tolerance(),
                       self._on_optimizer_changed(self._combo_opt.currentIndex()))
        )

        # Spline configuration
        self._spin_degree.valueChanged.connect(self._update_ctrl_minimum)
        self._combo_cont.currentIndexChanged.connect(self._update_ctrl_minimum)

        # Display options
        self._slider_live.valueChanged.connect(self._update_live_mode_label)
        self._combo_loss_x.currentIndexChanged.connect(self._update_loss_plot_axis)
        self._combo_log_scale.currentIndexChanged.connect(self._update_loss_plot_log_scale)
        self._check_comb.stateChanged.connect(self._update_curvature_comb)
        self._check_knots.toggled.connect(self._update_knots)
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
        self._btn_fit.clicked.connect(self._fitting_controller.on_fit)
        self._btn_cancel.clicked.connect(self._fitting_controller.on_cancel)

        # Settings persistence
        self._spin_bbox.valueChanged.connect(self._save_settings)

        # Project explorer
        self._btn_toggle_explorer.clicked.connect(self._project_manager.on_toggle_explorer)
        self._project_tree.itemSelectionChanged.connect(self._project_manager.on_tree_selection_changed)
        self._project_tree.itemDoubleClicked.connect(self._project_manager.on_tree_item_double_clicked)
        self._btn_delete_run.clicked.connect(self._project_manager.on_delete_selected_runs)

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
        is_gn_varpro = self._combo_opt.currentData() == OptimizerType.GN_VARPRO
        junctions = ()
        if is_gn_varpro:
            text = self._edit_junctions.text().replace(",", " ").replace(";", " ")
            junctions = tuple(text.split())
        return SplineConfig(
            degree=self._spin_degree.value(),
            num_control_points=self._spin_ctrl.value(),
            num_sections=self._spin_sections.value(),
            continuity=self._combo_cont.currentData(),
            bbox_scale=self._spin_bbox.value(),
            geometric_continuity=is_gn_varpro and bool(self._combo_cont_kind.currentData()),
            junction_continuity=junctions,
        )

    def _get_optimization_config(self) -> OptimizationConfig:
        """Build OptimizationConfig from current UI state."""
        opt_type = self._combo_opt.currentData()

        # Get smoothing factor for algebraic methods
        smoothing = None
        if opt_type.is_algebraic:
            smoothing = self._spin_smoothing.value()

        tolerance = None
        if opt_type == OptimizerType.GN_VARPRO and self._check_tolerance_mode.isChecked():
            if self._check_auto_tolerance.isChecked() and self._airfoil is not None:
                self._update_auto_tolerance()
            tolerance = float(self._spin_tolerance.value())

        return OptimizationConfig(
            optimizer=opt_type,
            metric=self._combo_err.currentData(),
            max_iterations=self._spin_maxiter.value(),
            seed=self._spin_seed.value(),
            optimize_le_position=self._check_optimize_le.isChecked(),
            smoothing_factor=smoothing,
            smoothing_weight=self._spin_smoothing_weight.value(),
            tolerance=tolerance,
            fairing=self._check_fairing.isChecked(),
        )

    def _apply_run_config(self, cfg: SplineConfig, opt: OptimizationConfig) -> None:
        """Show the continuity and tolerance settings of a stored run."""
        for i in range(self._combo_cont_kind.count()):
            if self._combo_cont_kind.itemData(i) == cfg.geometric_continuity:
                self._combo_cont_kind.setCurrentIndex(i)
                break
        self._edit_junctions.setText(", ".join(cfg.junction_continuity))
        self._check_tolerance_mode.setChecked(opt.tolerance is not None)
        if opt.tolerance is not None:
            self._check_auto_tolerance.setChecked(False)
            self._spin_tolerance.setValue(opt.tolerance)
        self._check_fairing.setChecked(opt.fairing)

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
            self._plot_manager.plot_airfoil(self._airfoil.coordinates)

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
            self._plot_manager.set_loss_x_label("Iterations")
        else:  # time
            self._plot_manager.set_loss_x_label("Time (s)")
        self._plot_manager.set_loss_curve_data(mode)

    def _update_loss_plot_log_scale(self):
        """Update loss plot log scale based on combo selection."""
        scale = self._combo_log_scale.currentData()
        log_x = scale in ("both", "x")
        log_y = scale in ("both", "y")
        self._plot_manager.set_loss_log_scale(log_x, log_y)

    # -------------------------------------------------------------------------
    # UI State Management
    # -------------------------------------------------------------------------

    def _set_save_enabled(self, enabled: bool):
        """Enable/disable all save-related controls."""
        self._btn_save_dat.setEnabled(enabled)
        self._btn_save_spline.setEnabled(enabled)
        self._btn_export_cad.setEnabled(enabled)
        self._action_save_dat.setEnabled(enabled)
        self._action_save_spline.setEnabled(enabled)
        self._action_export_cad.setEnabled(enabled)
        self._action_fit_report.setEnabled(enabled)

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
        self._tolerance_container.setEnabled(not fitting)
        self._on_optimizer_changed(self._combo_opt.currentIndex())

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
                marker = "\u2022" if list_match.group(2) in "-*+" else list_match.group(2)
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
        # Superscript for scientific notation (×10⁵ etc already in Unicode)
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
            self._project_manager.reset()

            # Update path label
            self._lbl_path.setText(path)

            # Plot airfoil
            self._plot_manager.plot_airfoil(coords)
            self._update_auto_tolerance()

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
            from bspline_varpro.airfoil import resample

            default_n = max(20, (self._airfoil.num_points + 1) // 2)
            n_per_side, ok = QInputDialog.getInt(
                self, "Save Fitted Airfoil",
                "Points per side (cosine spacing, clustered at LE and TE):",
                default_n, 3, 100000,
            )
            if not ok:
                self.statusBar().showMessage("Save cancelled.")
                return
            points = resample(scipy_curves(self._fit_result), n_per_side, spacing="cosine")
            coords = [(float(x), float(y)) for x, y in points]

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
                precision=max(6, self._airfoil.precision),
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

            try:
                continuity = self._get_spline_config().junction_specs()
            except ValueError:
                continuity = None
            export_spline_data(
                save_path,
                degree,
                self._fit_result.section_control_points,
                name=header_name,
                precision=12,
                section_knots=[self._fit_result.knots(i).tolist()
                               for i in range(len(self._fit_result.section_control_points))],
                continuity=continuity,
            )

            self.statusBar().showMessage(f"Saved: {save_path}")

        except Exception as e:
            self.statusBar().showMessage(f"Save failed: {e}")
            self._play_error_chime()

    def _on_export_cad(self):
        """Export the exact B-spline curves to STEP, IGES or DXF."""
        if self._fit_result is None or self._airfoil is None:
            self.statusBar().showMessage("No fitted spline to export.")
            return

        dialog = QDialog(self)
        dialog.setWindowTitle("Export CAD")
        form = QFormLayout(dialog)
        combo_format = QComboBox()
        combo_format.addItem("STEP AP214 (*.step)", userData=".step")
        combo_format.addItem("IGES 5.3 (*.igs)", userData=".igs")
        combo_format.addItem("DXF R2000 (*.dxf)", userData=".dxf")
        combo_format.setCurrentIndex(self._settings.value("cad_format", 0, type=int))
        form.addRow("Format:", combo_format)
        combo_units = QComboBox()
        for units in ("mm", "m", "inch"):
            combo_units.addItem(units, userData=units)
        combo_units.setCurrentIndex(max(0, combo_units.findData(self._settings.value("cad_units", "mm"))))
        form.addRow("Units:", combo_units)
        spin_scale = QDoubleSpinBox()
        spin_scale.setRange(1e-6, 1e9)
        spin_scale.setDecimals(6)
        spin_scale.setValue(self._settings.value("cad_scale", 1.0, type=float))
        spin_scale.setToolTip("Coordinates are multiplied by this factor (e.g. the chord length).")
        form.addRow("Scale (chord):", spin_scale)
        check_merge = QCheckBox("Merge sections into one curve")
        check_merge.setChecked(self._settings.value("cad_merge", False, type=bool))
        check_merge.setToolTip(
            "Write the whole chain as a single B-spline (junctions become knots).\n"
            "Otherwise every section is its own curve."
        )
        form.addRow("", check_merge)
        check_te = QCheckBox("Close blunt trailing edge with a line")
        check_te.setChecked(self._settings.value("cad_close_te", True, type=bool))
        form.addRow("", check_te)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok
                                   | QDialogButtonBox.StandardButton.Cancel)
        buttons.accepted.connect(dialog.accept)
        buttons.rejected.connect(dialog.reject)
        form.addRow(buttons)
        if dialog.exec() != QDialog.DialogCode.Accepted:
            self.statusBar().showMessage("Export cancelled.")
            return

        suffix = combo_format.currentData()
        self._settings.setValue("cad_format", combo_format.currentIndex())
        self._settings.setValue("cad_units", combo_units.currentData())
        self._settings.setValue("cad_scale", spin_scale.value())
        self._settings.setValue("cad_merge", check_merge.isChecked())
        self._settings.setValue("cad_close_te", check_te.isChecked())

        base_name = self._airfoil.filename or self._airfoil.name or "airfoil"
        save_path, _ = QFileDialog.getSaveFileName(
            self, "Export CAD", os.path.join(QDir.homePath(), base_name + suffix),
            combo_format.currentText(),
        )
        if not save_path:
            self.statusBar().showMessage("Export cancelled.")
            return
        try:
            path = self.export_cad(save_path, units=combo_units.currentData(),
                                   scale=spin_scale.value(), merge=check_merge.isChecked(),
                                   close_trailing_edge=check_te.isChecked())
            self.statusBar().showMessage(f"Exported: {path}")
        except Exception as e:
            self.statusBar().showMessage(f"Export failed: {e}")
            self._play_error_chime()

    def export_cad(self, path: str, units: str = "mm", scale: float = 1.0,
                   merge: bool = False, close_trailing_edge: bool = True) -> str:
        """Write the current fit to ``path`` (format from the suffix)."""
        from bspline_varpro import export
        from bspline_varpro.airfoil import trailing_edge_segment

        curves = scipy_curves(self._fit_result)
        if merge:
            curves = [export.merge_curves(curves)]
        if close_trailing_edge:
            segment = trailing_edge_segment(curves)
            if segment is not None:
                curves.append(segment)
        name = self._airfoil.name or self._airfoil.filename or "airfoil"
        return str(export.write(path, curves, name=name, units=units, scale=scale))

    def _on_fit_report(self):
        """Show deviation, curvature and junction measurements of the current fit."""
        if self._fit_result is None or self._airfoil is None:
            self.statusBar().showMessage("No fitted spline.")
            return
        try:
            report = self._fit_result.report
            if report is None:
                report = fit_report(self._airfoil.sections, self._fit_result,
                                    precision=self._airfoil.precision)
                self._fit_result.report = report
            dialog = QDialog(self)
            dialog.setWindowTitle("Fit Report")
            dialog.resize(560, 520)
            layout = QVBoxLayout(dialog)
            browser = QTextBrowser()
            title = self._airfoil.name or self._airfoil.filename or "Fit report"
            browser.setHtml(format_report_html(report, title))
            layout.addWidget(browser)
            close_btn = QPushButton("Close")
            close_btn.clicked.connect(dialog.accept)
            layout.addWidget(close_btn)
            dialog.exec()
        except Exception as e:
            self.statusBar().showMessage(f"Report failed: {e}")
            self._play_error_chime()

    def _update_knots(self):
        """Show or hide the knot markers."""
        self._plot_manager.show_knots = self._check_knots.isChecked()
        self._plot_manager.refresh_knots(self._fit_result)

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
    # Visualization (thin wrappers — logic in PlotManager)
    # -------------------------------------------------------------------------

    def _update_curvature_comb(self):
        """Show or hide curvature comb based on checkbox."""
        if not self._check_comb.isChecked():
            self._plot_manager.clear_comb_items()
        else:
            self._refresh_curvature_comb()

    def _refresh_curvature_comb(self):
        """Refresh the curvature comb visualization."""
        if not self._check_comb.isChecked():
            return
        self._plot_manager.refresh_curvature_comb(
            self._fit_result,
            self._spin_comb_scale.value(),
            self._spin_comb_density.value(),
            self._combo_comb_qty.currentData() or 0,
        )
