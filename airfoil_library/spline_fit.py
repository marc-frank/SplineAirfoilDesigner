import os
import sys
import math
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
)
from airfoil_parser import parse_airfoil_data
from geomdl import NURBS, utilities  # changed
from scipy.optimize import differential_evolution

# --- helpers for two-curve fitting with selectable continuity at LE (0,0) ---

def _build_curve(degree, ctrlpts):
	# switch to NURBS with unit weights (align with CAD/NURBS terminology)
	curve = NURBS.Curve()
	curve.degree = degree
	curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
	curve.weights = [1.0] * len(ctrlpts)
	curve.knotvector = utilities.generate_knot_vector(degree, len(ctrlpts))
	return curve

def _curvature_from_derivs(d1, d2, eps=1e-12):
	# 2D signed curvature: k = (x' y'' - y' x'') / (x'^2 + y'^2)^(3/2)
	x1, y1 = d1[0], d1[1]
	x2, y2 = d2[0], d2[1]
	den = (x1*x1 + y1*y1)
	if den < eps:
		return 0.0
	return (x1*y2 - y1*x2) / max(den * math.sqrt(den), eps)

def _split_and_center(coords):
	# Split at LE only; parser already normalized so LE ~= (0,0). No translation here.
	if not coords:
		return [], [], [], -1
	# Find index closest to (0,0) as LE
	le_idx = min(range(len(coords)), key=lambda i: coords[i][0]*coords[i][0] + coords[i][1]*coords[i][1])
	upper = coords[:le_idx+1]   # top TE -> LE
	lower = coords[le_idx:]     # LE -> bottom TE
	return coords, upper, lower, le_idx

def _ctrlpts_from_vars(mode, flat_vars, up_coords, lo_coords, degree, n_ctrl):
	"""
	Returns (ctrl_u, ctrl_l) given:
	- mode in {'G0','G1','G2'}  (standard CAD/NURBS geometric continuity)
	Variable layout per mode:
	- G0: [upper_free (2*(n_ctrl-2)), lower_free (2*(n_ctrl-2))]
	- G1: [upper_free (2*(n_ctrl-3)), lower_free (2*(n_ctrl-3)), theta, s_u, s_l]
	- G2: [upper_free (2*(n_ctrl-4)), lower_free (2*(n_ctrl-4)), D1x, D1y, D2x, D2y]
	      (constructed via shared D1/D2 ⇒ at least G2 by enforcing parametric C2)
	"""
	p = degree
	te_top = up_coords[0]
	le = (0.0, 0.0)
	te_bot = lo_coords[-1]

	# Open-uniform end span for endpoint derivative relations
	du = 1.0 / (n_ctrl - p)
	lam = du / p if p > 0 else 0.0
	alpha2 = (du * du) / (p * (p - 1)) if p > 1 else 0.0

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

	# G2: enforce at least curvature continuity by shared D1/D2 (parametric C2 at LE)
	n_free = max(0, n_ctrl - 4)
	f2 = 2 * n_free
	u_free = flat_vars[:f2]
	l_free = flat_vars[f2: 2*f2]
	d1x, d1y, d2x, d2y = flat_vars[2*f2: 2*f2 + 4]
	D1 = (d1x, d1y)
	D2 = (d2x, d2y)
	up_free_pts = pts_from_flat(u_free)
	lo_free_pts = pts_from_flat(l_free)
	Pu_nm1 = (le[0] - lam * D1[0], le[1] - lam * D1[1])
	Pu_nm2 = (le[0] - 2.0 * lam * D1[0] + alpha2 * D2[0],
	          le[1] - 2.0 * lam * D1[1] + alpha2 * D2[1])
	Pl_1   = (le[0] + lam * D1[0], le[1] + lam * D1[1])
	Pl_2   = (le[0] + 2.0 * lam * D1[0] + alpha2 * D2[0],
	          le[1] + 2.0 * lam * D1[1] + alpha2 * D2[1])
	ctrl_u = [te_top] + up_free_pts + [Pu_nm2, Pu_nm1, le]
	ctrl_l = [le, Pl_1, Pl_2] + lo_free_pts + [te_bot]
	return ctrl_u, ctrl_l

def _objective_two_splines(flat_vars, up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode):
	# Build curves from variables deterministically per mode and return pure data error
	try:
		ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, flat_vars, up_coords, lo_coords, degree, n_ctrl)
		curve_u = _build_curve(degree, ctrl_u)
		curve_l = _build_curve(degree, ctrl_l)
		err_sum = 0.0
		for (x_i, y_i), t in zip(up_coords, t_up):
			sx, sy = curve_u.evaluate_single(t)[:2]
			err_sum += math.hypot(sx - x_i, sy - y_i)
		for (x_i, y_i), t in zip(lo_coords, t_lo):
			sx, sy = curve_l.evaluate_single(t)[:2]
			err_sum += math.hypot(sx - x_i, sy - y_i)
		n_pts = max(1, len(up_coords) + len(lo_coords))
		return err_sum / n_pts
	except Exception:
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
		self.spin_ctrl.setRange(self.spin_degree.value() + 1, 200)
		self.spin_ctrl.setValue(10)
		row_cp.addWidget(self.spin_ctrl)
		left_layout.addLayout(row_cp)

		# Continuity picker (standard CAD/NURBS: G0/G1/G2, default G1)
		row_cont = QHBoxLayout()
		row_cont.addWidget(QLabel("LE continuity:", self))
		self.combo_cont = QComboBox(self)
		self.combo_cont.addItem("G0 (position)", userData="G0")
		self.combo_cont.addItem("G1 (tangent)", userData="G1")
		self.combo_cont.addItem("G2 (curvature)", userData="G2")
		self.combo_cont.setCurrentIndex(1)  # default G1
		row_cont.addWidget(self.combo_cont)
		left_layout.addLayout(row_cont)

		# Fit button
		self.fit_btn = QPushButton("Fit Spline", left_panel)
		self.fit_btn.clicked.connect(self._fit_spline)
		left_layout.addWidget(self.fit_btn)

		left_layout.addStretch()

		# Right: two stacked plots (airfoil + live loss)
		right_panel = QWidget(self)
		right_layout = QVBoxLayout(right_panel)

		self.plot = pg.PlotWidget(parent=self)
		self.plot.showGrid(x=True, y=True, alpha=0.25)
		# Make grid square (equal x/y scale)
		self.plot.getPlotItem().setAspectLocked(True, ratio=1)
		self.plot.setLabel("bottom", "x")
		self.plot.setLabel("left", "y")
		right_layout.addWidget(self.plot, stretch=3)

		self.loss_plot = pg.PlotWidget(parent=self)
		self.loss_plot.showGrid(x=True, y=True, alpha=0.25)
		self.loss_plot.setLabel("bottom", "evaluation")
		self.loss_plot.setLabel("left", "loss")
		# make loss y-axis logarithmic
		self.loss_plot.getPlotItem().setLogMode(x=False, y=True)
		# create an empty scatter (no line)
		self.loss_curve = self.loss_plot.plot([], [], pen=None, symbol='o', symbolSize=5, symbolBrush=(100, 200, 255), symbolPen=None)
		right_layout.addWidget(self.loss_plot, stretch=2)

		splitter.addWidget(left_panel)
		splitter.addWidget(right_panel)
		splitter.setStretchFactor(0, 0)
		splitter.setStretchFactor(1, 1)

		self.setCentralWidget(splitter)
		self.statusBar().showMessage("Ready")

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

			# reset loss plot and remove any previous curve/control items
			self._reset_loss_plot()
			for item_attr in [
				"spline_curve_item_upper", "spline_curve_item_lower",
				"live_curve_item_upper", "live_curve_item_lower",
				"control_points_item_upper", "control_points_item_lower",
				"live_control_item_upper", "live_control_item_lower",
			]:
				item = getattr(self, item_attr)
				if item is not None:
					try:
						self.plot.removeItem(item)
					except Exception:
						pass
					setattr(self, item_attr, None)

			x = [p[0] for p in coords]
			y = [p[1] for p in coords]

			self.plot.clear()
			orange_pen = pg.mkPen(color=(255, 165, 0), width=2)
			self.plot.plot(
				x, y,
				pen=orange_pen,
				symbol='o',
				symbolSize=5,
				symbolBrush=(255, 165, 0),
				symbolPen=None,
			)
			self.plot.setLabel("bottom", "x")
			self.plot.setLabel("left", "y")
			self.statusBar().showMessage(f"Plotted airfoil: {content_name or filename_name}")
		except Exception as e:
			self.statusBar().showMessage(f"Failed to parse: {os.path.basename(path)} ({e})")

	def _reset_loss_plot(self):
		self.loss_x = []
		self.loss_y = []
		self._eval_count = 0
		self.loss_curve = None
		# if loss_curve item exists, remove it
		if self.loss_curve is None:
			self.loss_curve = self.loss_plot.plot([], [], pen=None, symbol='o', symbolSize=5, symbolBrush=(100, 200, 255), symbolPen=None)
		else:
			self.loss_curve.setData([], [])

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

		degree = int(self.spin_degree.value())
		n_ctrl = int(self.spin_ctrl.value())
		mode = self.combo_cont.currentData() or "G1"

		# Validate per continuity mode (CAD-style)
		if mode == "G0":
			min_deg, min_ctrl = 1, max(degree + 1, 2)
		elif mode == "G1":
			min_deg, min_ctrl = 1, max(degree + 1, 3)
		else:  # G2
			min_deg, min_ctrl = 2, max(degree + 1, 4)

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
			add_point_bounds(2 * n_free)  # upper + lower
		elif mode == "G1":
			n_free = max(0, n_ctrl - 3)
			add_point_bounds(2 * n_free)  # upper + lower
			# theta, s_u, s_l
			smax = 3.0 * max(base_w, base_h)
			bounds.extend([(-math.pi, math.pi), (0.0, smax), (0.0, smax)])
		else:  # G2
			n_free = max(0, n_ctrl - 4)
			add_point_bounds(2 * n_free)  # upper + lower
			# D1, D2
			bounds.extend([
				(-3.0 * base_w, 3.0 * base_w), (-3.0 * base_h, 3.0 * base_h),   # D1
				(-10.0 * base_w, 10.0 * base_w), (-10.0 * base_h, 10.0 * base_h) # D2
			])

		use_parallel = (os.cpu_count() or 1) > 1

		if not use_parallel:
			def objective(flat_vars):
				val = _objective_two_splines(flat_vars, up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode)
				# Live curves
				try:
					ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, flat_vars, up_coords, lo_coords, degree, n_ctrl)
					curve_u = _build_curve(degree, ctrl_u)
					curve_l = _build_curve(degree, ctrl_l)
					def _plot_live(which, curve):
						# ...existing code to sample and plot live curves and control points...
						num_samp = 250
						ts = [i / (num_samp - 1) for i in range(num_samp)]
						samples = [curve.evaluate_single(t) for t in ts]
						sx = [p[0] for p in samples]; sy = [p[1] for p in samples]
						old = getattr(self, f"live_curve_item_{which}")
						if old is not None:
							try: self.plot.removeItem(old)
							except Exception: pass
						live_pen = pg.mkPen(100, 150, 255, 120, width=1)
						setattr(self, f"live_curve_item_{which}", self.plot.plot(sx, sy, pen=live_pen))
						cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
						oldc = getattr(self, f"live_control_item_{which}")
						if oldc is not None:
							try: self.plot.removeItem(oldc)
							except Exception: pass
						setattr(self, f"live_control_item_{which}", self.plot.plot(cxv, cyv, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None))
					_plot_live("upper", curve_u)
					_plot_live("lower", curve_l)
				except Exception:
					pass
				# ...existing code to update loss plot...
				self._eval_count += 1
				self.loss_x.append(self._eval_count)
				self.loss_y.append(max(val, 1e-12))
				if self.loss_curve is not None:
					self.loss_curve.setData(self.loss_x, self.loss_y)
				QApplication.processEvents()
				return val

			self.statusBar().showMessage(f"Fitting two-segment spline (single-core, {mode} at LE)...")
			try:
				result = differential_evolution(
					objective,
					bounds=bounds,
					strategy="best1bin",
					maxiter=10000,
					popsize=15,
					tol=1e-4,
					polish=True,
					disp=False,
					updating='immediate',
					workers=1,
				)
				if not result.success:
					self.statusBar().showMessage(f"Spline fit did not converge: {result.message}")
					return

				# Build final curves from best vars
				ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, result.x, up_coords, lo_coords, degree, n_ctrl)
				curve_u = _build_curve(degree, ctrl_u); curve_l = _build_curve(degree, ctrl_l)

				# remove live visuals
				for item_attr in [
					"live_curve_item_upper", "live_curve_item_lower",
					"live_control_item_upper", "live_control_item_lower",
				]:
					item = getattr(self, item_attr)
					if item is not None:
						try: self.plot.removeItem(item)
						except Exception: pass
						setattr(self, item_attr, None)

				# plot final curves and control points
				def _plot_final(which, curve):
					num_samp = 600
					ts = [i / (num_samp - 1) for i in range(num_samp)]
					samples = [curve.evaluate_single(t) for t in ts]
					sx = [p[0] for p in samples]; sy = [p[1] for p in samples]
					old = getattr(self, f"spline_curve_item_{which}")
					if old is not None:
						try: self.plot.removeItem(old)
						except Exception: pass
					setattr(self, f"spline_curve_item_{which}", self.plot.plot(sx, sy, pen=pg.mkPen(255, 165, 0, width=2)))
					cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
					oldc = getattr(self, f"control_points_item_{which}")
					if oldc is not None:
						try: self.plot.removeItem(oldc)
						except Exception: pass
					setattr(self, f"control_points_item_{which}", self.plot.plot(cxv, cyv, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None))

				_plot_final("upper", curve_u)
				_plot_final("lower", curve_l)

				self.statusBar().showMessage(f"Spline fit complete. Avg error ~ {result.fun:.6f} ({mode} at LE)")
			except Exception as e:
				self.statusBar().showMessage(f"Spline fit failed: {e}")
			return

		# Parallel path: all cores, GUI updates via callback
		self.statusBar().showMessage(f"Fitting two-segment spline (parallel, {mode} at LE)...")

		def iter_callback(xk, convergence):
			val = _objective_two_splines(xk, up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode)
			self._eval_count += 1
			self.loss_x.append(self._eval_count)
			self.loss_y.append(max(val, 1e-12))
			if self.loss_curve is not None:
				self.loss_curve.setData(self.loss_x, self.loss_y)
			# Live curves
			try:
				ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, xk, up_coords, lo_coords, degree, n_ctrl)
				curve_u = _build_curve(degree, ctrl_u)
				curve_l = _build_curve(degree, ctrl_l)
				def _plot_live(which, curve):
					# ...existing code to sample and plot live curves and control points...
					num_samp = 250
					ts = [i / (num_samp - 1) for i in range(num_samp)]
					samples = [curve.evaluate_single(t) for t in ts]
					sx = [p[0] for p in samples]; sy = [p[1] for p in samples]
					old = getattr(self, f"live_curve_item_{which}")
					if old is not None:
						try: self.plot.removeItem(old)
						except Exception: pass
					live_pen = pg.mkPen(100, 150, 255, 120, width=1)
					setattr(self, f"live_curve_item_{which}", self.plot.plot(sx, sy, pen=live_pen))
					cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
					oldc = getattr(self, f"live_control_item_{which}")
					if oldc is not None:
						try: self.plot.removeItem(oldc)
						except Exception: pass
					setattr(self, f"live_control_item_{which}", self.plot.plot(cxv, cyv, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None))
				_plot_live("upper", curve_u)
				_plot_live("lower", curve_l)
			except Exception:
				pass

			QApplication.processEvents()
			return False

		try:
			result = None
			try:
				# try real parallel run
				result = differential_evolution(
					_objective_two_splines,
					bounds=bounds,
					args=(up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode),  # pass mode
					strategy="best1bin",
					maxiter=10000,
					popsize=15,
					tol=1e-4,
					polish=True,
					disp=False,
					updating='deferred',
					workers=(os.cpu_count() or 1),  # int workers
					callback=iter_callback,
				)
			except (TypeError, ValueError):
				# Fallback: older SciPy or map-like workers error => single-core
				result = differential_evolution(
					_objective_two_splines,
					bounds=bounds,
					args=(up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode),
					strategy="best1bin",
					maxiter=10000,
					popsize=15,
					tol=1e-4,
					polish=True,
					disp=False,
					updating='immediate',
					workers=1,
					callback=iter_callback,
				)

			if not result.success:
				self.statusBar().showMessage(f"Spline fit did not converge: {result.message}")
				return

			# Final curves
			ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, result.x, up_coords, lo_coords, degree, n_ctrl)
			curve_u = _build_curve(degree, ctrl_u); curve_l = _build_curve(degree, ctrl_l)

			# remove live visuals
			for item_attr in [
				"live_curve_item_upper", "live_curve_item_lower",
				"live_control_item_upper", "live_control_item_lower",
			]:
				item = getattr(self, item_attr)
				if item is not None:
					try: self.plot.removeItem(item)
					except Exception: pass
					setattr(self, item_attr, None)

			# plot final curves and controls
			def _plot_final(which, curve):
				num_samp = 600
				ts = [i / (num_samp - 1) for i in range(num_samp)]
				samples = [curve.evaluate_single(t) for t in ts]
				sx = [p[0] for p in samples]; sy = [p[1] for p in samples]
				old = getattr(self, f"spline_curve_item_{which}")
				if old is not None:
					try: self.plot.removeItem(old)
					except Exception: pass
				setattr(self, f"spline_curve_item_{which}", self.plot.plot(sx, sy, pen=pg.mkPen(255, 165, 0, width=2)))
				cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
				oldc = getattr(self, f"control_points_item_{which}")
				if oldc is not None:
					try: self.plot.removeItem(oldc)
					except Exception: pass
				setattr(self, f"control_points_item_{which}", self.plot.plot(cxv, cyv, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None))

			_plot_final("upper", curve_u)
			_plot_final("lower", curve_l)

			self.statusBar().showMessage(f"Spline fit complete. Avg error ~ {result.fun:.6f} ({mode} at LE)")
		except Exception as e:
			self.statusBar().showMessage(f"Spline fit failed: {e}")

if __name__ == "__main__":
	app = QApplication(sys.argv)
	win = MainWindow()
	win.resize(1000, 600)
	win.show()
	sys.exit(app.exec())
