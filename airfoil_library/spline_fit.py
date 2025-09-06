import os
import sys
import math
import time
import pyqtgraph as pg
from PyQt6.QtCore import Qt, QDir
from PyQt6.QtWidgets import (
	QApplication,
	QMainWindow,
	QSplitter,
	QWidget,
	QVBoxLayout,
	QPushButton,
	QLabel,
	QFileDialog,
	QHBoxLayout,
	QSpinBox,
	QComboBox,  # added
	QCheckBox,  # added
)
from airfoil_parser import parse_airfoil_data, export_airfoil_data
from scipy.optimize import differential_evolution
from skopt import gp_minimize
import numpy as np
from scipy.interpolate import BSpline as SciBS
from typing import Any, Callable, Dict, Optional, Sequence, Tuple, NamedTuple

# --- Optimizer infrastructure (pluggable) ---

class OptimResult(NamedTuple):
	"""Standardized optimizer result used by the app."""
	x: np.ndarray
	fun: float
	nit: int

# Registry of optimizers: key -> runner function
# Signature: runner(objective, bounds, args, iter_callback, options) -> OptimResult
_OPTIMIZERS: Dict[str, Callable[..., OptimResult]] = {}

def _register_optimizer(name: str):
	def _decorator(fn: Callable[..., OptimResult]):
		_OPTIMIZERS[name] = fn
		return fn
	return _decorator

def _run_optimizer(
	name: str,
	objective: Callable[..., float],
	bounds: Sequence[Tuple[float, float]],
	args: Tuple[Any, ...],
	iter_callback: Optional[Callable[[np.ndarray, float], bool]],
	options: Dict[str, Any],
) -> OptimResult:
	runner = _OPTIMIZERS.get(name)
	if runner is None:
		raise ValueError(f"Unknown optimizer: {name}")
	return runner(objective, bounds, args, iter_callback, options)

@_register_optimizer("de")
def _optimizer_de(
	objective: Callable[..., float],
	bounds: Sequence[Tuple[float, float]],
	args: Tuple[Any, ...],
	iter_callback: Optional[Callable[[np.ndarray, float], bool]],
	options: Dict[str, Any],
) -> OptimResult:
	# Map generic options to SciPy DE parameters; keep sensible defaults.
	res = differential_evolution(
		objective,
		bounds=bounds,
		args=args,
		callback=iter_callback,
		maxiter=options.get("maxiter", 10000),
		seed=options.get("seed", None),
		workers=options.get("workers", -1),
		updating=options.get("updating", "deferred"),
		polish=options.get("polish", False),
		tol=options.get("tol", 1e-4),
		disp=False,
	)
	nit = int(getattr(res, "nit", 0))
	x = np.asarray(getattr(res, "x", []), dtype=float)
	fun_raw = getattr(res, "fun", np.inf)
	fun = float(fun_raw) if np.isfinite(fun_raw) else float("inf")
	return OptimResult(x=x, fun=fun, nit=nit)

# NEW: Bayesian optimizer (Gaussian Process) via skopt.gp_minimize
@_register_optimizer("bo")
def _optimizer_bo(
	objective: Callable[..., float],
	bounds: Sequence[Tuple[float, float]],
	args: Tuple[Any, ...],
	iter_callback: Optional[Callable[[np.ndarray, float], bool]],
	options: Dict[str, Any],
) -> OptimResult:
	# Dimensions can be simple (low, high) tuples for Real variables.
	dimensions = [(float(lo), float(hi)) for (lo, hi) in bounds]

	# Track best-so-far when stopping early from inside objective.
	class _EarlyStop(Exception):
		pass

	best_x = [None]
	best_f = [float("inf")]

	def _wrapped_obj(x_list):
		x = np.asarray(x_list, dtype=float)
		val = float(objective(x, *args))
		# track best
		if math.isfinite(val) and val < best_f[0]:
			best_f[0] = val
			best_x[0] = x.copy()
		# live updates even within an iteration (optional)
		if iter_callback is not None:
			try:
				should_stop = bool(iter_callback(x, 0.0))
				if should_stop:
					raise _EarlyStop()
			except _EarlyStop:
				raise
			except Exception:
				# ignore UI issues
				pass
		return val

	def _cb_sk(res):
		# Called after each iteration; can stop optimization by returning True.
		try:
			if iter_callback is None:
				return False
			if not getattr(res, "x_iters", None) or not getattr(res, "func_vals", None):
				return False
			xk = np.asarray(res.x_iters[-1], dtype=float)
			return bool(iter_callback(xk, 0.0))
		except Exception:
			return False

	n_calls = int(options.get("maxiter", 100))
	seed = options.get("seed", None)
	n_initial_points = int(options.get("n_initial_points", 15))
	acq_func = options.get("acq_func", "gp_hedge")

	res = None
	try:
		res = gp_minimize(
			_wrapped_obj,
			dimensions=dimensions,
			n_calls=n_calls,
			random_state=seed,
			n_initial_points=n_initial_points,
			acq_func=acq_func,
			callback=[_cb_sk],
		)
	except _EarlyStop:
		# Graceful early stop; fall back to best-so-far tracked in wrapper.
		pass

	if res is not None and getattr(res, "x", None) is not None and math.isfinite(getattr(res, "fun", float("inf"))):
		x = np.asarray(res.x, dtype=float)
		fun = float(res.fun)
		nit = int(len(getattr(res, "x_iters", []) or []))
		return OptimResult(x=x, fun=fun, nit=nit)

	# Fallback if stopped early or failed: use best-so-far
	x = np.asarray(best_x[0] if best_x[0] is not None else [], dtype=float)
	fun = float(best_f[0]) if best_x[0] is not None else float("inf")
	nit = int(len(getattr(res, "x_iters", []) or [])) if res is not None else 0
	return OptimResult(x=x, fun=fun, nit=nit)

# --- End optimizer infrastructure ---

def _format_error(val) -> str:
	# Format small/large numbers as mantissa*10^exp; otherwise fixed-point
	try:
		val_disp = float(val)
	except Exception:
		return str(val)
	if not math.isfinite(val_disp):
		return str(val_disp)
	a = abs(val_disp)
	if (0 < a < 1e-3) or (a >= 1e4):
		exp = int(math.floor(math.log10(a)))
		mant = val_disp / (10 ** exp)
		return f"{mant:.3f}*10^{exp}"
	return f"{val_disp:.6f}"

def _format_duration(seconds: float) -> str:
	# Friendly duration formatting
	if seconds < 1e-3:
		return f"{seconds*1e6:.0f} µs"
	if seconds < 1.0:
		return f"{seconds*1e3:.0f} ms"
	if seconds < 60.0:
		return f"{seconds:.2f} s"
	m, s = divmod(seconds, 60.0)
	if m < 60:
		return f"{int(m)}m {int(s)}s"
	h, m = divmod(int(m), 60)
	return f"{int(h)}h {int(m)}m {int(s)}s"

def _knot_open_uniform(degree, n_ctrl):
    # Open-uniform normalized knot vector on [0, 1]
    p = degree
    n = n_ctrl
    if n <= p:
        raise ValueError("n_ctrl must be > degree")
    interior = n - p - 1
    kv = [0.0] * (p + 1)
    if interior > 0:
        step = 1.0 / (n - p)
        # include all interior knots i=1..(n-p-1)
        kv += [i * step for i in range(1, interior + 1)]
    kv += [1.0] * (p + 1)
    # sanity check: length must be n + p + 1
    assert len(kv) == n + p + 1, f"Invalid knot vector length: {len(kv)} != {n + p + 1}"
    return np.asarray(kv, dtype=float)

class _Curve2D:
    def __init__(self, degree, ctrlpts):
        self.degree = degree
        self.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
        self.knotvector = _knot_open_uniform(degree, len(ctrlpts))
        cx = np.asarray([c[0] for c in self.ctrlpts], dtype=float)
        cy = np.asarray([c[1] for c in self.ctrlpts], dtype=float)
        self._sx = SciBS(self.knotvector, cx, degree, extrapolate=False)
        self._sy = SciBS(self.knotvector, cy, degree, extrapolate=False)

    def evaluate_vector(self, t_vec):
        t = np.asarray(t_vec, dtype=float)
        return self._sx(t), self._sy(t)

def _build_curve(degree, ctrlpts):
    return _Curve2D(degree, ctrlpts)

def _split_and_center(coords):
	# Split at LE only; parser already normalized so LE ~= (0,0). No translation here.
	if not coords:
		return [], [], [], -1
	# Find index closest to (0,0) as LE
	le_idx = min(range(len(coords)), key=lambda i: coords[i][0]*coords[i][0] + coords[i][1]*coords[i][1])
	upper = coords[:le_idx+1]   # top TE -> LE
	lower = coords[le_idx:]	 # LE -> bottom TE
	return coords, upper, lower, le_idx

def _ctrlpts_from_vars(mode, flat_vars, up_coords, lo_coords, degree, n_ctrl):
	"""
	Returns (ctrl_u, ctrl_l) given:
	- mode in {'G0','G1','G2','G3'}
	Variable layout per mode:
	- G0: [upper_free (2*(n_ctrl-2)), lower_free (2*(n_ctrl-2))]
	- G1: [upper_free (2*(n_ctrl-3)), lower_free (2*(n_ctrl-3)), theta, s_u, s_l]
	- G2 (geometric): [upper_free (2*(n_ctrl-4)), lower_free (2*(n_ctrl-4)),
					   D1x, D1y, D2x, D2y, lambda, mu]
	- G3 (geometric): [upper_free (2*(n_ctrl-5)), lower_free (2*(n_ctrl-5)),
					   D1x, D1y, D2x, D2y, D3x, D3y, lambda, mu, nu]
	Notes:
	- lambda > 0 scales speed on the lower curve.
	- mu, nu are reparameterization coefficients for G2/G3.
	"""
	p = degree
	te_top = up_coords[0]
	le = (0.0, 0.0)
	te_bot = lo_coords[-1]

	# Open-uniform end span for endpoint derivative relations
	du = 1.0 / (n_ctrl - p)
	lam_end = du / p if p > 0 else 0.0
	alpha2 = (du * du) / (p * (p - 1)) if p > 1 else 0.0
	alpha3 = (du * du * du) / (p * (p - 1) * (p - 2)) if p > 2 else 0.0

	def pts_from_flat(arr):
		return [(arr[i], arr[i+1]) for i in range(0, len(arr), 2)]

	if mode == "G0":
		n_free = max(0, n_ctrl - 2)
		f2 = 2 * n_free
		u_free = flat_vars[:f2]
		l_free = flat_vars[f2: 2*f2]
		up_free_pts = pts_from_flat(u_free)
		lo_free_pts = pts_from_flat(l_free)
		ctrl_u = [te_top] + up_free_pts + [le]
		ctrl_l = [le] + lo_free_pts + [te_bot]
		return ctrl_u, ctrl_l

	if mode == "G1":
		n_free = max(0, n_ctrl - 3)
		f2 = 2 * n_free
		u_free = flat_vars[:f2]
		l_free = flat_vars[f2: 2*f2]
		theta, s_u, s_l = flat_vars[2*f2 : 2*f2 + 3]
		T = (math.cos(theta), math.sin(theta))
		up_free_pts = pts_from_flat(u_free)
		lo_free_pts = pts_from_flat(l_free)
		Pu_nm1 = (le[0] - s_u * T[0], le[1] - s_u * T[1])
		Pl_1   = (le[0] + s_l * T[0], le[1] + s_l * T[1])
		ctrl_u = [te_top] + up_free_pts + [Pu_nm1, le]
		ctrl_l = [le, Pl_1] + lo_free_pts + [te_bot]
		return ctrl_u, ctrl_l

	if mode == "G3":
		# Geometric G3: relate lower derivatives to upper via lambda, mu, nu
		n_free = max(0, n_ctrl - 5)
		f2 = 2 * n_free
		u_free = flat_vars[:f2]
		l_free = flat_vars[f2: 2*f2]
		d1x, d1y, d2x, d2y, d3x, d3y, lmbda, mu, nu = flat_vars[2*f2: 2*f2 + 9]
		D1u = (d1x, d1y); D2u = (d2x, d2y); D3u = (d3x, d3y)
		# right/lower derivatives by reparameterization
		D1l = (lmbda * D1u[0], lmbda * D1u[1])
		D2l = (lmbda*lmbda * D2u[0] + mu * D1u[0],
			   lmbda*lmbda * D2u[1] + mu * D1u[1])
		D3l = (lmbda*lmbda*lmbda * D3u[0] + 3.0*lmbda*mu * D2u[0] + nu * D1u[0],
			   lmbda*lmbda*lmbda * D3u[1] + 3.0*lmbda*mu * D2u[1] + nu * D1u[1])

		up_free_pts = pts_from_flat(u_free)
		lo_free_pts = pts_from_flat(l_free)

		# Upper end CPs (ending at LE)
		Pu_nm1 = (le[0] - lam_end * D1u[0], le[1] - lam_end * D1u[1])
		Pu_nm2 = (le[0] - 2.0 * lam_end * D1u[0] + alpha2 * D2u[0],
				  le[1] - 2.0 * lam_end * D1u[1] + alpha2 * D2u[1])
		Pu_nm3 = (le[0] - 3.0 * lam_end * D1u[0] + 3.0 * alpha2 * D2u[0] - alpha3 * D3u[0],
				  le[1] - 3.0 * lam_end * D1u[1] + 3.0 * alpha2 * D2u[1] - alpha3 * D3u[1])

		# Lower start CPs (starting at LE)
		Pl_1   = (le[0] + lam_end * D1l[0], le[1] + lam_end * D1l[1])
		Pl_2   = (le[0] + 2.0 * lam_end * D1l[0] + alpha2 * D2l[0],
				  le[1] + 2.0 * lam_end * D1l[1] + alpha2 * D2l[1])
		Pl_3   = (le[0] + 3.0 * lam_end * D1l[0] + 3.0 * alpha2 * D2l[0] + alpha3 * D3l[0],
				  le[1] + 3.0 * lam_end * D1l[1] + 3.0 * alpha2 * D2l[1] + alpha3 * D3l[1])

		ctrl_u = [te_top] + up_free_pts + [Pu_nm3, Pu_nm2, Pu_nm1, le]
		ctrl_l = [le, Pl_1, Pl_2, Pl_3] + lo_free_pts + [te_bot]
		return ctrl_u, ctrl_l

	# G2: geometric (Alias-style) via lambda/mu mapping between sides
	n_free = max(0, n_ctrl - 4)
	f2 = 2 * n_free
	u_free = flat_vars[:f2]
	l_free = flat_vars[f2: 2*f2]
	d1x, d1y, d2x, d2y, lmbda, mu = flat_vars[2*f2: 2*f2 + 6]
	D1u = (d1x, d1y)
	D2u = (d2x, d2y)
	# lower derivatives via reparameterization
	D1l = (lmbda * D1u[0], lmbda * D1u[1])
	D2l = (lmbda*lmbda * D2u[0] + mu * D1u[0],
		   lmbda*lmbda * D2u[1] + mu * D1u[1])

	up_free_pts = pts_from_flat(u_free)
	lo_free_pts = pts_from_flat(l_free)

	Pu_nm1 = (le[0] - lam_end * D1u[0], le[1] - lam_end * D1u[1])
	Pu_nm2 = (le[0] - 2.0 * lam_end * D1u[0] + alpha2 * D2u[0],
			  le[1] - 2.0 * lam_end * D1u[1] + alpha2 * D2u[1])
	Pl_1   = (le[0] + lam_end * D1l[0], le[1] + lam_end * D1l[1])
	Pl_2   = (le[0] + 2.0 * lam_end * D1l[0] + alpha2 * D2l[0],
			  le[1] + 2.0 * lam_end * D1l[1] + alpha2 * D2l[1])

	ctrl_u = [te_top] + up_free_pts + [Pu_nm2, Pu_nm1, le]
	ctrl_l = [le, Pl_1, Pl_2] + lo_free_pts + [te_bot]
	return ctrl_u, ctrl_l

def _objective_two_splines(
	flat_vars,
	up_coords,
	lo_coords,
	t_up,
	t_lo,
	degree,
	n_ctrl,
	mode,
):
	"""Scalar objective used by the optimizer.

	Accepts optional weighting/robustness/regularization args but works fine if they are omitted.
	Returns a finite float; on failure, returns a large penalty.
	"""
	try:
		# Build curves from current variables
		ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, flat_vars, up_coords, lo_coords, degree, n_ctrl)
		curve_u = _build_curve(degree, ctrl_u)
		curve_l = _build_curve(degree, ctrl_l)

		# Evaluate splines at given parameters
		tu = np.asarray(t_up, dtype=float)
		tl = np.asarray(t_lo, dtype=float)
		sux, suy = curve_u.evaluate_vector(tu)
		slx, sly = curve_l.evaluate_vector(tl)

		up_arr = np.asarray(up_coords, dtype=float)
		lo_arr = np.asarray(lo_coords, dtype=float)

		# Pointwise Euclidean errors -> scalar objective (sum)
		err_u = np.hypot(sux - up_arr[:, 0], suy - up_arr[:, 1])
		err_l = np.hypot(slx - lo_arr[:, 0], sly - lo_arr[:, 1])
		total = float(np.sum(err_u) + np.sum(err_l))
		if not np.isfinite(total):
			return 1e6
		return total
	except Exception:
		# Penalize invalid parameter sets
		return 1e6

class MainWindow(QMainWindow):
	def __init__(self):
		super().__init__()
		self.setWindowTitle("Airfoil Spline Fitter")
		self._build_ui()
		# hold current airfoil and fitted spline
		self.coords = None
		# replace single-curve items with two-curve items
		self.spline_curve_item_upper = None
		self.spline_curve_item_lower = None
		# loss tracking
		self.loss_curve = None
		self.loss_x = []
		self.loss_y = []
		self._eval_count = 0
		# live evaluation curve
		self.live_curve_item_upper = None
		self.live_curve_item_lower = None
		# add: control points plot items (upper/lower)
		self.control_points_item_upper = None
		self.control_points_item_lower = None
		self.live_control_item_upper = None
		self.live_control_item_lower = None
		# store split coords
		self.upper_coords = None
		self.lower_coords = None
		# fitting state
		self._is_fitting = False
		self._cancel = False
		self._iter_count = 0
		# metadata and final-fit storage for export
		self.filename_name = None
		self.content_name = None
		self.max_precision = 6
		self.final_ctrl_upper = None
		self.final_ctrl_lower = None
		self.final_degree = None
		# optimizer ui state
		self.combo_opt = None


	def _build_ui(self):
		splitter = QSplitter(Qt.Orientation.Horizontal, self)

		# Left: simple panel with a file dialog button
		left_panel = QWidget(self)
		left_layout = QVBoxLayout(left_panel)
		self.open_btn = QPushButton("Open File...", left_panel)
		self.path_label = QLabel("No file selected", left_panel)
		self.path_label.setWordWrap(True)
		self.open_btn.clicked.connect(self._open_file_dialog)
		left_layout.addWidget(self.open_btn)
		left_layout.addWidget(self.path_label)

		# Add Save button (disabled until a successful fit)
		self.save_btn = QPushButton("Save Fitted...", left_panel)
		self.save_btn.setEnabled(False)
		self.save_btn.clicked.connect(self._save_fitted)
		left_layout.addWidget(self.save_btn)

		# Degree spinner
		row_deg = QHBoxLayout()
		row_deg.addWidget(QLabel("Degree:", left_panel))
		self.spin_degree = QSpinBox(left_panel)
		self.spin_degree.setRange(1, 10)
		self.spin_degree.setValue(5)
		row_deg.addWidget(self.spin_degree)
		left_layout.addLayout(row_deg)

		# Control points spinner
		row_cp = QHBoxLayout()
		row_cp.addWidget(QLabel("Control points:", left_panel))
		self.spin_ctrl = QSpinBox(left_panel)
		# start with a wide range; the minimum will be updated dynamically
		self.spin_ctrl.setRange(2, 200)
		self.spin_ctrl.setValue(25)
		row_cp.addWidget(self.spin_ctrl)
		left_layout.addLayout(row_cp)

		# Continuity picker (standard CAD/NURBS: G0/G1/G2, default G1)
		row_cont = QHBoxLayout()
		row_cont.addWidget(QLabel("LE continuity:", left_panel))
		self.combo_cont = QComboBox(left_panel)
		self.combo_cont.addItem("G0 (position)", userData="G0")
		self.combo_cont.addItem("G1 (tangent)", userData="G1")
		self.combo_cont.addItem("G2 (curvature)", userData="G2")
		self.combo_cont.addItem("G3 (curvature rate)", userData="G3")
		self.combo_cont.setCurrentIndex(1)  # default G1
		row_cont.addWidget(self.combo_cont)
		# FIX: add the continuity row to the left layout
		left_layout.addLayout(row_cont)

		# Live preview toggle
		self.check_live = QCheckBox("Live preview", left_panel)
		self.check_live.setChecked(True)
		left_layout.addWidget(self.check_live)

		# Seed selector (-1 = random)
		row_seed = QHBoxLayout()
		row_seed.addWidget(QLabel("Seed:", left_panel))
		self.spin_seed = QSpinBox(left_panel)
		self.spin_seed.setRange(-1, 2**31 - 1)
		self.spin_seed.setValue(-1)
		row_seed.addWidget(self.spin_seed)
		left_layout.addLayout(row_seed)

		# Max iterations
		row_maxiter = QHBoxLayout()
		row_maxiter.addWidget(QLabel("Max iterations:", left_panel))
		self.spin_maxiter = QSpinBox(left_panel)
		self.spin_maxiter.setRange(10, 1000000000)
		self.spin_maxiter.setValue(10000)
		row_maxiter.addWidget(self.spin_maxiter)
		left_layout.addLayout(row_maxiter)

		# NEW: Optimizer selector (keep combobox, add DE and Bayesian GP)
		row_opt = QHBoxLayout()
		row_opt.addWidget(QLabel("Optimizer:", left_panel))
		self.combo_opt = QComboBox(left_panel)
		self.combo_opt.addItem("DE (global)", userData="de")
		self.combo_opt.addItem("Bayesian (GP)", userData="bo")  # new option
		# Keep DE as default
		# self.combo_opt.setCurrentIndex(0)
		row_opt.addWidget(self.combo_opt)
		left_layout.addLayout(row_opt)


		# Fit button
		self.fit_btn = QPushButton("Fit Spline", left_panel)
		self.fit_btn.clicked.connect(self._fit_spline)
		left_layout.addWidget(self.fit_btn)

		# Cancel button
		self.cancel_btn = QPushButton("Cancel", left_panel)
		self.cancel_btn.setEnabled(False)
		self.cancel_btn.clicked.connect(self._cancel_fit)
		left_layout.addWidget(self.cancel_btn)

		left_layout.addStretch()

		# Right: two stacked plots (airfoil + live loss)
		right_panel = QWidget(self)
		right_layout = QVBoxLayout(right_panel)

		# FIX: parent plot widgets to the right_panel for proper sizing inside the splitter
		self.plot = pg.PlotWidget(parent=right_panel)
		self.plot.showGrid(x=True, y=True, alpha=0.25)
		self.plot.getPlotItem().setAspectLocked(True, ratio=1)
		self.plot.setLabel("bottom", "x")
		self.plot.setLabel("left", "y")
		right_layout.addWidget(self.plot, stretch=3)

		self.loss_plot = pg.PlotWidget(parent=right_panel)
		self.loss_plot.showGrid(x=True, y=True, alpha=0.25)
		self.loss_plot.setLabel("bottom", "Iterations")
		self.loss_plot.setLabel("left", "Error")
		self.loss_plot.getPlotItem().setLogMode(x=False, y=True)
		# initialize empty loss series (will be re-created on reset too)
		self.loss_curve = self.loss_plot.plot([], [], pen=None, symbol='o', symbolSize=5, symbolBrush=(100, 200, 255), symbolPen=None)
		right_layout.addWidget(self.loss_plot, stretch=2)

		splitter.addWidget(left_panel)
		splitter.addWidget(right_panel)
		# Improve initial sizing and avoid accidental collapse of the left panel
		left_panel.setMinimumWidth(260)
		splitter.setCollapsible(0, False)
		splitter.setCollapsible(1, False)
		splitter.setStretchFactor(0, 0)
		splitter.setStretchFactor(1, 1)
		splitter.setSizes([320, 800])

		self.setCentralWidget(splitter)
		self.statusBar().showMessage("Ready")

		# Keep the control-points minimum coherent with degree and continuity
		self.spin_degree.valueChanged.connect(self._update_ctrl_minimum)
		self.combo_cont.currentIndexChanged.connect(self._update_ctrl_minimum)
		self._update_ctrl_minimum()


	def _set_fitting_ui(self, fitting: bool):
		self._is_fitting = fitting
		self.fit_btn.setEnabled(not fitting)
		self.cancel_btn.setEnabled(fitting)
		self.open_btn.setEnabled(not fitting)
		self.spin_degree.setEnabled(not fitting)
		self.spin_ctrl.setEnabled(not fitting)
		self.combo_cont.setEnabled(not fitting)
		if self.combo_opt is not None:
			self.combo_opt.setEnabled(not fitting)
		# Disable save while fitting; re-enable only if we have a final fit afterwards
		if hasattr(self, "save_btn"):
			self.save_btn.setEnabled(False if fitting else (self.final_ctrl_upper is not None))

	def _cancel_fit(self):
		self._cancel = True
		self.statusBar().showMessage("Cancelling optimization...")

	def _update_ctrl_minimum(self):
		try:
			degree = int(self.spin_degree.value())
			mode = self.combo_cont.currentData() or "G1"
		except Exception:
			return
		req_map = {"G0": 2, "G1": 3, "G2": 4, "G3": 5}
		min_ctrl = max(degree + 1, req_map.get(mode, 3))
		self.spin_ctrl.setMinimum(min_ctrl)
		if self.spin_ctrl.value() < min_ctrl:
			self.spin_ctrl.setValue(min_ctrl)

	def _open_file_dialog(self):
		path, _ = QFileDialog.getOpenFileName(
			self,
			"Open Airfoil .dat",
			QDir.homePath(),
			"Airfoil Data (*.dat)",  # only .dat files
		)
		if path:
			self.path_label.setText(path)
			self._load_and_plot(path)

	def _load_and_plot(self, path: str):
		ext = os.path.splitext(path)[1].lower()
		if ext != ".dat":
			self.statusBar().showMessage(f"Unsupported file type: {ext}. Please select a .dat airfoil file.")
			return
		try:
			filename_name, content_name, coords, max_precision = parse_airfoil_data(path)
			if not coords:
				self.statusBar().showMessage("Failed to parse airfoil data.")
				return

			# Split at LE (parser already normalized; LE ~ (0,0))
			shifted, upper, lower, le_idx = _split_and_center(coords)
			if le_idx < 0 or not upper or not lower:
				self.statusBar().showMessage("Failed to split airfoil at leading edge.")
				return

			self.coords = coords
			self.upper_coords = upper
			self.lower_coords = lower
			# reset export-related metadata and final-fit storage
			self.filename_name = filename_name
			self.content_name = content_name
			self.max_precision = max_precision if isinstance(max_precision, int) and max_precision >= 0 else 6
			self.final_ctrl_upper = None
			self.final_ctrl_lower = None
			self.final_degree = None
			if hasattr(self, "save_btn"):
				self.save_btn.setEnabled(False)
			# ...existing plotting code...
			x = [p[0] for p in coords]
			y = [p[1] for p in coords]

			self.plot.clear()
			# draw input airfoil coordinates as dots only (no connecting line)
			self.plot.plot(
				x, y,
				pen=None,  # no line
				symbol='o',
				symbolSize=5,
				symbolBrush=(255, 165, 0),
				symbolPen=None,
			)
			# Auto-range to make the initial view clean
			self.plot.autoRange()
			self.plot.setLabel("bottom", "x")
			self.plot.setLabel("left", "y")
			self.statusBar().showMessage(f"Plotted airfoil: {content_name or filename_name}")
		except Exception as e:
			self.statusBar().showMessage(f"Failed to parse: {os.path.basename(path)} ({e})")

	def _reset_loss_plot(self):
		self.loss_x = []
		self.loss_y = []
		self._eval_count = 0
		# Clean previous items to avoid duplicates
		self.loss_plot.clear()
		# ensure log mode after clear
		self.loss_plot.getPlotItem().setLogMode(x=False, y=True)
		self.loss_curve = self.loss_plot.plot([], [], pen=None, symbol='o', symbolSize=5, symbolBrush=(100, 200, 255), symbolPen=None)

	# Compute normalized piecewise-linear parameter t per point
	def _compute_t_params(self, coords):
		if not coords or len(coords) < 2:
			return [0.0] * len(coords)
		dists = [0.0]
		total = 0.0
		for i in range(1, len(coords)):
			dx = coords[i][0] - coords[i-1][0]
			dy = coords[i][1] - coords[i-1][1]
			seg = (dx*dx + dy*dy) ** 0.5
			total += seg
			dists.append(total)
		if total <= 0:
			return [0.0] * len(coords)
		return [d / total for d in dists]

	def _fit_spline(self):
		# Require split coords prepared
		if not self.upper_coords or not self.lower_coords:
			self.statusBar().showMessage("Load an airfoil first (need upper/lower split).")
			return
		self._reset_loss_plot()

		# remove any previous live curve/control points
		for item_attr in [
			"live_curve_item_upper", "live_curve_item_lower",
			"live_control_item_upper", "live_control_item_lower",
		]:
			item = getattr(self, item_attr)
			if item is not None:
				try: self.plot.removeItem(item)
				except Exception: pass
				setattr(self, item_attr, None)

		# also remove any previous final curves/control points to avoid over-plotting between fits
		for item_attr in [
			"spline_curve_item_upper", "spline_curve_item_lower",
			"control_points_item_upper", "control_points_item_lower",
		]:
			item = getattr(self, item_attr)
			if item is not None:
				try: self.plot.removeItem(item)
				except Exception: pass
				setattr(self, item_attr, None)

		degree = int(self.spin_degree.value())
		n_ctrl = int(self.spin_ctrl.value())
		mode = self.combo_cont.currentData() or "G1"
		# new: read optimizer controls (DE only)
		seed_val = int(self.spin_seed.value()) if hasattr(self, "spin_seed") else -1
		max_iters = int(self.spin_maxiter.value()) if hasattr(self, "spin_maxiter") else 10000
		# opt_mode restricted to DE; no restarts UI

		# Validate per continuity mode (CAD-style)
		if mode == "G0":
			min_deg, min_ctrl = 1, max(degree + 1, 2)
		elif mode == "G1":
			min_deg, min_ctrl = 1, max(degree + 1, 3)
		elif mode == "G2":
			min_deg, min_ctrl = 2, max(degree + 1, 4)
		else:  # G3
			min_deg, min_ctrl = 3, max(degree + 1, 5)

		if degree < min_deg or n_ctrl < min_ctrl:
			self.statusBar().showMessage(f"{mode} requires degree >= {min_deg} and control points >= {min_ctrl}.")
			return

		up_coords = self.upper_coords
		lo_coords = self.lower_coords
		t_up = self._compute_t_params(up_coords)
		t_lo = self._compute_t_params(lo_coords)

		# Bounds over a 3x-expanded bbox of all points
		allc = self.coords
		min_x = min(p[0] for p in allc); max_x = max(p[0] for p in allc)
		min_y = min(p[1] for p in allc); max_y = max(p[1] for p in allc)
		cx = 0.5 * (min_x + max_x); cy = 0.5 * (min_y + max_y)
		w = max_x - min_x; h = max_y - min_y
		base_w = w if w > 0 else 1.0; base_h = h if h > 0 else 1.0
		half_w_3x = 1.5 * base_w; half_h_3x = 1.5 * base_h
		x_lo, x_hi = cx - half_w_3x, cx + half_w_3x
		y_lo, y_hi = cy - half_h_3x, cy + half_h_3x

		# Bounds for free variables per mode (no duplicates)
		bounds = []
		def add_point_bounds(n_points):
			for _ in range(n_points):
				bounds.extend([(x_lo, x_hi), (y_lo, y_hi)])

		if mode == "G0":
			n_free = max(0, n_ctrl - 2)
			# upper free points + lower free points
			add_point_bounds(n_free)
			add_point_bounds(n_free)
		elif mode == "G1":
			n_free = max(0, n_ctrl - 3)
			# upper free points + lower free points
			add_point_bounds(n_free)
			add_point_bounds(n_free)
			# theta, s_u, s_l
			smax = 3.0 * max(base_w, base_h)
			bounds.extend([(-math.pi, math.pi), (0.0, smax), (0.0, smax)])
		elif mode == "G2":
			n_free = max(0, n_ctrl - 4)
			# upper free points + lower free points
			add_point_bounds(n_free)
			add_point_bounds(n_free)
			# D1, D2 (upper), lambda, mu
			bounds.extend([
				(-3.0 * base_w, 3.0 * base_w), (-3.0 * base_h, 3.0 * base_h),	# D1u
				(-10.0 * base_w, 10.0 * base_w), (-10.0 * base_h, 10.0 * base_h),# D2u
				(0.05, 20.0),   # lambda > 0
				(-100.0, 100.0) # mu
			])
		else:  # G3
			n_free = max(0, n_ctrl - 5)
			# upper free points + lower free points
			add_point_bounds(n_free)
			add_point_bounds(n_free)
			# D1u, D2u, D3u, lambda, mu, nu
			bounds.extend([
				(-3.0 * base_w, 3.0 * base_w), (-3.0 * base_h, 3.0 * base_h),	 # D1u
				(-10.0 * base_w, 10.0 * base_w), (-10.0 * base_h, 10.0 * base_h), # D2u
				(-50.0 * base_w, 50.0 * base_w), (-50.0 * base_h, 50.0 * base_h), # D3u
				(0.05, 20.0),   # lambda > 0
				(-100.0, 100.0),# mu
				(-1000.0, 1000.0) # nu
			])

		# Bounds ready for optimizer

		opt_index = 1
		if self.combo_opt is not None:
			opt_index = self.combo_opt.currentIndex()
		
		# Index 0 = DE, Index 1 = Bayesian
		if opt_index == 1:
			opt_key = "bo"
			opt_label = "Bayesian (GP)"
		else:
			opt_key = "de" 
			opt_label = "DE (global)"

		self.statusBar().showMessage(
			f"Fitting two-segment spline [{opt_label}] ({mode} at LE, maxiter={max_iters})..."
		)
		self._cancel = False
		self._iter_count = 0
		self._set_fitting_ui(True)
		_fit_start_time = time.perf_counter()

		def iter_callback(xk, convergence):
			# Early cancel
			if self._cancel:
				return True
			val = _objective_two_splines(
				xk, up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode
			)
			self._eval_count += 1
			self._iter_count += 1
			self.loss_x.append(self._eval_count)
			self.loss_y.append(max(val, 1e-12))

			# Throttle UI updates to reduce overhead
			live_on = True
			try:
				live_on = self.check_live.isChecked()
			except Exception:
				pass
			should_update = live_on and (self._iter_count % 3 == 0)

			if should_update and self.loss_curve is not None:
				self.loss_curve.setData(self.loss_x, self.loss_y)
				# Nicely format small/large errors as mantissa*10^exp
				err_str = _format_error(val)
				elapsed = time.perf_counter() - _fit_start_time
				self.statusBar().showMessage(
					f"[{opt_label}] t={_format_duration(elapsed)} | Iter {self._iter_count} | Error ~ {err_str}"
				)

			# Live curves (throttled)
			if should_update:
				try:
					ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, xk, up_coords, lo_coords, degree, n_ctrl)
					curve_u = _build_curve(degree, ctrl_u)
					curve_l = _build_curve(degree, ctrl_l)
					def _plot_live(which, curve):
						# more samples for smoother live preview
						num_samp = 1000
						ts = np.linspace(0.0, 1.0, num_samp)
						sx, sy = curve.evaluate_vector(ts)
						old = getattr(self, f"live_curve_item_{which}")
						if old is not None:
							try: self.plot.removeItem(old)
							except Exception: pass
						# orange live preview curve
						live_pen = pg.mkPen(color=(255, 165, 0), width=2)
						setattr(self, f"live_curve_item_{which}", self.plot.plot(sx, sy, pen=live_pen))
						# dashed grey control polygon (no symbols)
						cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
						oldc = getattr(self, f"live_control_item_{which}")
						if oldc is not None:
							try: self.plot.removeItem(oldc)
							except Exception: pass
						ctrl_pen = pg.mkPen(color=(160, 160, 160), width=1, style=Qt.PenStyle.DashLine)
						setattr(self, f"live_control_item_{which}", self.plot.plot(cxv, cyv, pen=ctrl_pen, symbol='o', symbolSize=5, symbolBrush=(160, 160, 160), symbolPen=None))
					_plot_live("upper", curve_u)
					_plot_live("lower", curve_l)
				except Exception:
					pass

			QApplication.processEvents()
			return False

		# Caveman approach: explicitly branch and call the chosen optimizer directly
		try:
			best_x = None
			best_f = None
			n_iter = 0

			if opt_key == "de":
				# Differential Evolution (SciPy)
				de_res = differential_evolution(
					lambda x: _objective_two_splines(
						x,
						up_coords,
						lo_coords,
						t_up,
						t_lo,
						degree,
						n_ctrl,
						mode,
					),
					bounds=bounds,
					callback=iter_callback,
					maxiter=max_iters,
					seed=(None if seed_val < 0 else seed_val),
					workers=-1,
					updating="deferred",
					polish=False,
					tol=1e-4,
					disp=False,
				)
				n_iter = int(getattr(de_res, "nit", self._iter_count))
				best_x = np.asarray(getattr(de_res, "x", []), dtype=float)
				fun_raw = getattr(de_res, "fun", np.inf)
				best_f = float(fun_raw) if np.isfinite(fun_raw) else float("inf")

			elif opt_key == "bo":
				# Bayesian optimizer via skopt.gp_minimize
				dimensions = [(float(lo), float(hi)) for (lo, hi) in bounds]

				class _EarlyStop(Exception):
					pass

				best_x_local = [None]
				best_f_local = [float("inf")]

				def _wrapped_obj(x_list):
					x = np.asarray(x_list, dtype=float)
					val = float(_objective_two_splines(
						x,
						up_coords,
						lo_coords,
						t_up,
						t_lo,
						degree,
						n_ctrl,
						mode,
					))
					if math.isfinite(val) and val < best_f_local[0]:
						best_f_local[0] = val
						best_x_local[0] = x.copy()
					# Use existing UI callback for live updates and cancellation
					try:
						if bool(iter_callback(x, 0.0)):
							raise _EarlyStop()
					except _EarlyStop:
						raise
					except Exception:
						pass
					return val

				n_calls = int(max(1, max_iters))
				rnd = (None if seed_val < 0 else seed_val)
				bo_res = None
				try:
					bo_res = gp_minimize(
						_wrapped_obj,
						dimensions=dimensions,
						n_calls=n_calls,
						random_state=rnd,
						n_initial_points=15,
						acq_func="gp_hedge",
					)
				except _EarlyStop:
					# Early cancellation - fall back to best-so-far
					pass

				if bo_res is not None and getattr(bo_res, "x", None) is not None and math.isfinite(getattr(bo_res, "fun", float("inf"))):
					best_x = np.asarray(bo_res.x, dtype=float)
					best_f = float(bo_res.fun)
					n_iter = int(len(getattr(bo_res, "x_iters", []) or []))
				else:
					best_x = np.asarray(best_x_local[0] if best_x_local[0] is not None else [], dtype=float)
					best_f = float(best_f_local[0]) if best_x_local[0] is not None else float("inf")
					n_iter = self._iter_count
					
			else:
				# Should not happen
				self.statusBar().showMessage(f"Unknown optimizer key: {opt_key}")
				return
			
			elapsed_total = time.perf_counter() - _fit_start_time
			# Build final curves from result (if available)
			if best_x is not None and getattr(best_x, "size", 0) > 0:
				try:
					ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, best_x, up_coords, lo_coords, degree, n_ctrl)
					curve_u = _build_curve(degree, ctrl_u)
					curve_l = _build_curve(degree, ctrl_l)
					# Remove live items before plotting final
					for item_attr in [
						"live_curve_item_upper", "live_curve_item_lower",
						"live_control_item_upper", "live_control_item_lower",
					]:
						item = getattr(self, item_attr)
						if item is not None:
							try: self.plot.removeItem(item)
							except Exception: pass
							setattr(self, item_attr, None)

					# Plot final smooth curves using the same style as live preview (orange + grey)
					def _plot_final(which, curve, color=(50, 200, 120)):
						ts = np.linspace(0.0, 1.0, 1000)
						sx, sy = curve.evaluate_vector(ts)
						pen = pg.mkPen(color=(255, 165, 0), width=2)
						setattr(self, f"spline_curve_item_{which}", self.plot.plot(sx, sy, pen=pen))
						cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
						ctrl_pen = pg.mkPen(color=(160, 160, 160), width=1, style=Qt.PenStyle.DashLine)
						setattr(self, f"control_points_item_{which}", self.plot.plot(
							cxv, cyv,
							pen=ctrl_pen,
							symbol='o',
							symbolSize=5,
							symbolBrush=(160, 160, 160),
							symbolPen=None
						))

					_plot_final("upper", curve_u)
					_plot_final("lower", curve_l)

					# Store for saving
					self.final_ctrl_upper = ctrl_u
					self.final_ctrl_lower = ctrl_l
					self.final_degree = degree
					if hasattr(self, "save_btn"):
						self.save_btn.setEnabled(True)
				except Exception:
					pass

			# Compose completion message with timer
			if self._cancel:
				msg = f"[{opt_label}] Cancelled after {n_iter} iters, elapsed { _format_duration(elapsed_total) }"
			else:
				err_str = (_format_error(best_f) if best_f is not None else "n/a")
				msg = f"[{opt_label}] Done in { _format_duration(elapsed_total) } | Iters {n_iter} | Final error ~ {err_str}"
			self.statusBar().showMessage(msg)
		finally:
			self._set_fitting_ui(False)

	def _save_fitted(self):
		# Require a successful fit
		if not self.final_ctrl_upper or not self.final_ctrl_lower or self.final_degree is None:
			self.statusBar().showMessage("No fitted spline to save. Fit first.")
			return

		# Rebuild curves from stored control points
		try:
			curve_u = _build_curve(self.final_degree, self.final_ctrl_upper)
			curve_l = _build_curve(self.final_degree, self.final_ctrl_lower)
		except Exception as e:
			self.statusBar().showMessage(f"Failed to rebuild fitted curves: {e}")
			return

		# Sample counts based on original split sizes (fallbacks provided)
		n_u = max(2, len(self.upper_coords) if self.upper_coords else 200)
		n_l = max(2, len(self.lower_coords) if self.lower_coords else 200)
		ts_u = np.linspace(0.0, 1.0, n_u)
		ts_l = np.linspace(0.0, 1.0, n_l)
		sux, suy = curve_u.evaluate_vector(ts_u)  # upper: TE -> LE
		slx, sly = curve_l.evaluate_vector(ts_l)  # lower: LE -> TE

		# Build Selig-order list: upper TE->LE + lower LE->TE (skip duplicate LE)
		coords_out = [(float(x), float(y)) for x, y in zip(sux, suy)]
		coords_out += [(float(x), float(y)) for x, y in zip(slx[1:], sly[1:])]

		# File dialog
		default_name = self.content_name or self.filename_name or "airfoil"
		default_path = os.path.join(QDir.homePath(), f"{default_name}_fitted.dat")
		save_path, _ = QFileDialog.getSaveFileName(
			self,
			"Save Fitted Airfoil",
			default_path,
			"Airfoil Data (*.dat)"
		)
		if not save_path:
			self.statusBar().showMessage("Save cancelled.")
			return

		try:
			export_airfoil_data(
				save_path,
				coords_out,
				name=default_name,
				precision=(self.max_precision if isinstance(self.max_precision, int) else 6),
			)
			self.statusBar().showMessage(f"Saved fitted airfoil to: {save_path}")
		except Exception as e:
			self.statusBar().showMessage(f"Failed to save: {e}")

if __name__ == "__main__":
	app = QApplication(sys.argv)
	win = MainWindow()
	win.resize(1000, 600)
	win.show()
	sys.exit(app.exec())
