import os
import sys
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
)
from airfoil_parser import parse_airfoil_data  # added
from geomdl import BSpline, utilities  # added
from scipy.optimize import differential_evolution  # added

# --- added: top-level objective for parallel execution ---
def _de_objective(flat_vars, coords, t_vals, degree):
	# Pure compute, no GUI calls. Safe for multiprocessing.
	try:
		curve = BSpline.Curve()
		curve.degree = degree
		ctrlpts = [coords[0]] + [(flat_vars[i], flat_vars[i+1]) for i in range(0, len(flat_vars), 2)] + [coords[-1]]
		curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
		curve.knotvector = utilities.generate_knot_vector(degree, len(ctrlpts))
		err_sum = 0.0
		for (x_i, y_i), t in zip(coords, t_vals):
			sx, sy = curve.evaluate_single(t)[:2]
			dx = sx - x_i
			dy = sy - y_i
			err_sum += (dx*dx + dy*dy) ** 0.5
		return err_sum / len(coords)
	except Exception:
		return 1e6

class MainWindow(QMainWindow):
	def __init__(self):
		super().__init__()
		self.setWindowTitle("File Picker + Plot")
		self._build_ui()
		# hold current airfoil and fitted spline
		self.coords = None
		self.spline_curve_item = None
		# loss tracking
		self.loss_curve = None
		self.loss_x = []
		self.loss_y = []
		self._eval_count = 0
		# live evaluation curve
		self.live_curve_item = None
		# add: control points plot items
		self.control_points_item = None
		self.live_control_item = None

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

		# Keep n_ctrl >= degree + 1
		self.spin_degree.valueChanged.connect(
			lambda v: self.spin_ctrl.setMinimum(v + 1)
		)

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

			self.coords = coords  # store for fitting
			# reset loss plot on new data
			self._reset_loss_plot()
			# remove previous fitted spline if present
			if self.spline_curve_item is not None:
				try:
					self.plot.removeItem(self.spline_curve_item)
				except Exception:
					pass
				self.spline_curve_item = None
			# remove live evaluation curve if present
			if self.live_curve_item is not None:
				try:
					self.plot.removeItem(self.live_curve_item)
				except Exception:
					pass
				self.live_curve_item = None
			# also remove any control points items
			if self.control_points_item is not None:
				try:
					self.plot.removeItem(self.control_points_item)
				except Exception:
					pass
				self.control_points_item = None
			if self.live_control_item is not None:
				try:
					self.plot.removeItem(self.live_control_item)
				except Exception:
					pass
				self.live_control_item = None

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
		if not self.coords or len(self.coords) < 4:
			self.statusBar().showMessage("Load an airfoil first (need at least 4 points).")
			return
		# reset loss plot for a new run
		self._reset_loss_plot()
		# remove any previous live curve/control points
		if self.live_curve_item is not None:
			try:
				self.plot.removeItem(self.live_curve_item)
			except Exception:
				pass
			self.live_curve_item = None
		if self.live_control_item is not None:
			try:
				self.plot.removeItem(self.live_control_item)
			except Exception:
				pass
			self.live_control_item = None

		degree = int(self.spin_degree.value())
		n_ctrl = int(self.spin_ctrl.value())
		if n_ctrl < degree + 1:
			self.statusBar().showMessage("Invalid settings: control points must be >= degree + 1.")
			return

		coords = self.coords
		t_vals = self._compute_t_params(coords)

		# Bounds for interior control points within a 3x-expanded bbox (centered on data)
		min_x = min(p[0] for p in coords)
		max_x = max(p[0] for p in coords)
		min_y = min(p[1] for p in coords)
		max_y = max(p[1] for p in coords)

		cx = 0.5 * (min_x + max_x)
		cy = 0.5 * (min_y + max_y)

		w = max_x - min_x
		h = max_y - min_y
		base_w = w if w > 0 else 1.0
		base_h = h if h > 0 else 1.0

		half_w_3x = 1.5 * base_w
		half_h_3x = 1.5 * base_h

		x_lo, x_hi = cx - half_w_3x, cx + half_w_3x
		y_lo, y_hi = cy - half_h_3x, cy + half_h_3x

		# Variable vector packs interior control points: [x1, y1, x2, y2, ...]
		n_interior = max(0, n_ctrl - 2)
		var_count = 2 * n_interior

		# Special case: no interior control points -> straight segment
		if var_count == 0:
			ctrlpts = [coords[0], coords[-1]]
			try:
				curve = BSpline.Curve()
				curve.degree = min(degree, 1)  # line
				curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
				curve.knotvector = utilities.generate_knot_vector(curve.degree, len(ctrlpts))
				# sample and plot
				num_samp = 400
				ts = [i / (num_samp - 1) for i in range(num_samp)]
				samples = [curve.evaluate_single(t) for t in ts]
				sx = [p[0] for p in samples]
				sy = [p[1] for p in samples]
				if self.spline_curve_item is not None:
					try:
						self.plot.removeItem(self.spline_curve_item)
					except Exception:
						pass
				# spline in orange
				self.spline_curve_item = self.plot.plot(sx, sy, pen=pg.mkPen(255, 165, 0, width=2))
				# plot control points as grey dots (no line)
				if self.control_points_item is not None:
					try:
						self.plot.removeItem(self.control_points_item)
					except Exception:
						pass
				cx = [p[0] for p in ctrlpts]
				cy = [p[1] for p in ctrlpts]
				self.control_points_item = self.plot.plot(cx, cy, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None)
				self.statusBar().showMessage("Fitted straight-line spline (no interior control points).")
			except Exception as e:
				self.statusBar().showMessage(f"Spline fit failed: {e}")
			return

		bounds = []
		for _ in range(n_interior):
			bounds.extend([(x_lo, x_hi), (y_lo, y_hi)])

		# Choose parallel path when multiple CPUs available
		use_parallel = (os.cpu_count() or 1) > 1

		if not use_parallel:
			# --- existing single-worker path with per-evaluation live updates ---
			def objective(flat_vars):
				interior = [(flat_vars[i], flat_vars[i+1]) for i in range(0, len(flat_vars), 2)]
				ctrlpts = [coords[0]] + interior + [coords[-1]]
				try:
					curve = BSpline.Curve()
					curve.degree = degree
					curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
					curve.knotvector = utilities.generate_knot_vector(degree, len(ctrlpts))
					err_sum = 0.0
					for (x_i, y_i), t in zip(coords, t_vals):
						sx, sy = curve.evaluate_single(t)[:2]
						dx = sx - x_i
						dy = sy - y_i
						err_sum += (dx*dx + dy*dy) ** 0.5
					val = err_sum / len(coords)

					# live plot of current spline (semi-transparent)
					num_samp = 250
					ts = [i / (num_samp - 1) for i in range(num_samp)]
					samples = [curve.evaluate_single(t) for t in ts]
					sx = [p[0] for p in samples]
					sy = [p[1] for p in samples]
					if self.live_curve_item is not None:
						try:
							self.plot.removeItem(self.live_curve_item)
						except Exception:
							pass
					live_pen = pg.mkPen(100, 150, 255, 120, width=1)
					self.live_curve_item = self.plot.plot(sx, sy, pen=live_pen)

					# live plot of control points (grey dots, no line)
					if self.live_control_item is not None:
						try:
							self.plot.removeItem(self.live_control_item)
						except Exception:
							pass
					cx = [p[0] for p in ctrlpts]
					cy = [p[1] for p in ctrlpts]
					self.live_control_item = self.plot.plot(cx, cy, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None)

				except Exception:
					val = 1e6

				# log and live update scatter (no line), clamp to avoid log(0)
				self._eval_count += 1
				self.loss_x.append(self._eval_count)
				plot_val = max(val, 1e-12)
				self.loss_y.append(plot_val)
				if self.loss_curve is not None:
					self.loss_curve.setData(self.loss_x, self.loss_y)
				QApplication.processEvents()
				return val

			self.statusBar().showMessage("Fitting spline (single-core)...")
			try:
				result = differential_evolution(
					objective,
					bounds=bounds,
					strategy="best1bin",
					maxiter=100000,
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

				interior = [(result.x[i], result.x[i+1]) for i in range(0, len(result.x), 2)]
				ctrlpts = [coords[0]] + interior + [coords[-1]]

				curve = BSpline.Curve()
				curve.degree = degree
				curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
				curve.knotvector = utilities.generate_knot_vector(degree, len(ctrlpts))

				# remove live visuals
				if self.live_curve_item is not None:
					try:
						self.plot.removeItem(self.live_curve_item)
					except Exception:
						pass
					self.live_curve_item = None
				if self.live_control_item is not None:
					try:
						self.plot.removeItem(self.live_control_item)
					except Exception:
						pass
					self.live_control_item = None

				# sample and overlay final
				num_samp = 600
				ts = [i / (num_samp - 1) for i in range(num_samp)]
				samples = [curve.evaluate_single(t) for t in ts]
				sx = [p[0] for p in samples]
				sy = [p[1] for p in samples]

				if self.spline_curve_item is not None:
					try:
						self.plot.removeItem(self.spline_curve_item)
					except Exception:
						pass
				# spline in orange
				self.spline_curve_item = self.plot.plot(sx, sy, pen=pg.mkPen(255, 165, 0, width=2))

				# final control points as grey dots (no line)
				if self.control_points_item is not None:
					try:
						self.plot.removeItem(self.control_points_item)
					except Exception:
						pass
				cx = [p[0] for p in ctrlpts]
				cy = [p[1] for p in ctrlpts]
				self.control_points_item = self.plot.plot(cx, cy, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None)

				self.statusBar().showMessage(f"Spline fit complete. Avg error ~ {result.fun:.6f}")
			except Exception as e:
				self.statusBar().showMessage(f"Spline fit failed: {e}")
			return

		# --- Parallel path: use all CPUs and update GUI once per iteration via callback ---
		self.statusBar().showMessage("Fitting spline (parallel, all cores)...")

		def iter_callback(xk, convergence):
			# Update loss (best-so-far) and live visuals on main thread
			val = _de_objective(xk, coords, t_vals, degree)
			self._eval_count += 1
			self.loss_x.append(self._eval_count)
			plot_val = max(val, 1e-12)
			self.loss_y.append(plot_val)
			if self.loss_curve is not None:
				self.loss_curve.setData(self.loss_x, self.loss_y)

			# Live curve from xk
			interior = [(xk[i], xk[i+1]) for i in range(0, len(xk), 2)]
			ctrlpts = [coords[0]] + interior + [coords[-1]]

			try:
				curve = BSpline.Curve()
				curve.degree = degree
				curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
				curve.knotvector = utilities.generate_knot_vector(degree, len(ctrlpts))

				num_samp = 250
				ts = [i / (num_samp - 1) for i in range(num_samp)]
				samples = [curve.evaluate_single(t) for t in ts]
				sx = [p[0] for p in samples]
				sy = [p[1] for p in samples]

				if self.live_curve_item is not None:
					try:
						self.plot.removeItem(self.live_curve_item)
					except Exception:
						pass
				live_pen = pg.mkPen(100, 150, 255, 120, width=1)
				self.live_curve_item = self.plot.plot(sx, sy, pen=live_pen)

				if self.live_control_item is not None:
					try:
						self.plot.removeItem(self.live_control_item)
					except Exception:
						pass
				cx = [p[0] for p in ctrlpts]
				cy = [p[1] for p in ctrlpts]
				self.live_control_item = self.plot.plot(cx, cy, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None)
			except Exception:
				pass

			QApplication.processEvents()
			return False  # continue

		try:
			result = None
			try:
				result = differential_evolution(
					_de_objective,
					bounds=bounds,
					args=(coords, t_vals, degree),
					strategy="best1bin",
					maxiter=1000000,
					popsize=5,
					tol=1e-6,
					polish=True,
					disp=False,
					updating='deferred',
					workers=-1,  # all available CPUs
					callback=iter_callback,
				)
			except TypeError:
				# SciPy too old for workers/updating -> fallback to single-core path
				return self._fit_spline()

			if not result.success:
				self.statusBar().showMessage(f"Spline fit did not converge: {result.message}")
				return

			interior = [(result.x[i], result.x[i+1]) for i in range(0, len(result.x), 2)]
			ctrlpts = [coords[0]] + interior + [coords[-1]]

			curve = BSpline.Curve()
			curve.degree = degree
			curve.ctrlpts = [[c[0], c[1]] for c in ctrlpts]
			curve.knotvector = utilities.generate_knot_vector(degree, len(ctrlpts))

			# remove live visuals
			if self.live_curve_item is not None:
				try:
					self.plot.removeItem(self.live_curve_item)
				except Exception:
					pass
				self.live_curve_item = None
			if self.live_control_item is not None:
				try:
					self.plot.removeItem(self.live_control_item)
				except Exception:
					pass
				self.live_control_item = None

			# sample and overlay final
			num_samp = 600
			ts = [i / (num_samp - 1) for i in range(num_samp)]
			samples = [curve.evaluate_single(t) for t in ts]
			sx = [p[0] for p in samples]
			sy = [p[1] for p in samples]

			if self.spline_curve_item is not None:
				try:
					self.plot.removeItem(self.spline_curve_item)
				except Exception:
					pass
			# spline in orange
			self.spline_curve_item = self.plot.plot(sx, sy, pen=pg.mkPen(255, 165, 0, width=2))

			# final control points as grey dots (no line)
			if self.control_points_item is not None:
				try:
					self.plot.removeItem(self.control_points_item)
				except Exception:
					pass
			cx = [p[0] for p in ctrlpts]
			cy = [p[1] for p in ctrlpts]
			self.control_points_item = self.plot.plot(cx, cy, pen=None, symbol='o', symbolSize=6, symbolBrush=(160,160,160), symbolPen=None)

			self.statusBar().showMessage(f"Spline fit complete. Avg error ~ {result.fun:.6f}")
		except Exception as e:
			self.statusBar().showMessage(f"Spline fit failed: {e}")

if __name__ == "__main__":
	app = QApplication(sys.argv)
	win = MainWindow()
	win.resize(1000, 600)
	win.show()
	sys.exit(app.exec())
