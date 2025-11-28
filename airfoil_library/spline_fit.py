import os
import sys
import math
import time
import pyqtgraph as pg
from PyQt6.QtCore import Qt, QDir, QSettings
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
	QDoubleSpinBox,
	QComboBox,
	QCheckBox,
	QScrollArea,
	QGroupBox,
	QFormLayout,
)
from airfoil_parser import parse_airfoil_data, export_airfoil_data, export_spline_data
from scipy.optimize import differential_evolution
import numpy as np
from scipy.interpolate import BSpline as SciBS
from typing import Any, Callable, Optional, Sequence, Tuple, NamedTuple
from datetime import datetime
import traceback
import multiprocessing as mp
import atexit

# --- Global evaluation tracking for plotting ---
_EVAL_COUNTER = 0
_EVAL_HISTORY = []  # list of (eval_count, error) tuples

def _reset_eval_tracking():
	global _EVAL_COUNTER, _EVAL_HISTORY
	_EVAL_COUNTER = 0
	_EVAL_HISTORY = []

def _get_eval_count():
	global _EVAL_COUNTER
	return _EVAL_COUNTER

def _get_eval_history():
	global _EVAL_HISTORY
	return _EVAL_HISTORY

# --- Multiprocessing support for orthogonal distance projection ---
_MP_POOL = None
_MP_POOL_SIZE = None

def _get_mp_pool(n_procs: int | None = None):
	"""Lazily create (and reuse) a process pool used for orthogonal distance projection.

	We intentionally manage our own pool instead of relying on SciPy's optimizer
	"workers" argument so that the *optimizer* stays single‑threaded (per user
	requirement) while the expensive per-iteration orthogonal point projections
	are parallelized.
	"""
	global _MP_POOL, _MP_POOL_SIZE
	if _MP_POOL is not None:
		return _MP_POOL
	# Use all logical CPUs unless user sets AIRFOIL_MP_PROCS env var
	try:
		if n_procs is None:
			env_val = os.environ.get("AIRFOIL_MP_PROCS", "")
			if env_val.strip():
				n_procs = max(1, int(env_val))
			else:
				n_procs = max(1, mp.cpu_count())
	except Exception:
		n_procs = max(1, (mp.cpu_count() if hasattr(mp, 'cpu_count') else 1))
	_MP_POOL_SIZE = n_procs
	# On Windows the default start method is spawn (good). Just create pool.
	_MP_POOL = mp.Pool(processes=n_procs)
	return _MP_POOL

def _shutdown_mp_pool():
	global _MP_POOL, _MP_POOL_SIZE
	if _MP_POOL is not None:
		try:
			_MP_POOL.close()
			_MP_POOL.join()
		except Exception:
			pass
		_MP_POOL = None
		_MP_POOL_SIZE = None

@atexit.register
def _cleanup_at_exit():  # pragma: no cover - best effort cleanup
	_shutdown_mp_pool()

def _orth_point_distance_task(args):
	"""Worker task: compute orthogonal distance from a single point to a spline curve.

	Args tuple:
	(knot, cx, cy, degree, px, py, bounds, xatol)
	"""
	from scipy.optimize import minimize_scalar
	try:
		knot, cx, cy, degree, px, py, bounds, xatol = args
		# Rebuild BSpline objects locally (lightweight compared to scalar minimizer calls)
		sx = SciBS(knot, cx, degree, extrapolate=False)
		sy = SciBS(knot, cy, degree, extrapolate=False)
		def d2(t):
			_sx = sx([t])[0]; _sy = sy([t])[0]
			dx = _sx - px; dy = _sy - py
			return dx*dx + dy*dy
		res = minimize_scalar(d2, bounds=bounds, method='bounded', options={'xatol': xatol})
		dval = res.fun if getattr(res, 'success', False) else d2(min(max(getattr(res, 'x', 0.5), bounds[0]), bounds[1]))
		if not math.isfinite(dval):
			return float('inf')
		return math.sqrt(max(0.0, dval))
	except Exception:
		return float('inf')

# --- Helpers for local optimizers (initial guess and early stop) ---
class _EarlyStop(Exception):
	pass

def _clamp_to_bounds(vec, bounds):
	out = []
	for i, v in enumerate(vec):
		lo, hi = bounds[i]
		if lo is None:
			lo = -float("inf")
		if hi is None:
			hi = float("inf")
		out.append(min(max(float(v), float(lo)), float(hi)))
	return out

def _interp_by_t(coords, t_coords, t_values):
	"""Linear interpolation along a polyline given normalized t per point (0..1)."""
	pts = []
	if not coords:
		return [(0.0, 0.0) for _ in t_values]
	n = len(coords)
	t_arr = np.asarray(t_coords, dtype=float) if len(t_coords) == n else np.linspace(0.0, 1.0, n)
	for tv in t_values:
		if tv <= t_arr[0]:
			pts.append((float(coords[0][0]), float(coords[0][1])))
			continue
		if tv >= t_arr[-1]:
			pts.append((float(coords[-1][0]), float(coords[-1][1])))
			continue
		idx = int(np.searchsorted(t_arr, tv) - 1)
		if idx < 0:
			idx = 0
		if idx >= n - 1:
			idx = n - 2
		t0, t1 = t_arr[idx], t_arr[idx + 1]
		p0x, p0y = coords[idx]
		p1x, p1y = coords[idx + 1]
		w = 0.0 if t1 == t0 else float((tv - t0) / (t1 - t0))
		x = p0x + w * (p1x - p0x)
		y = p0y + w * (p1y - p0y)
		pts.append((float(x), float(y)))
	return pts

def _initial_guess(mode, up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, bounds):
	"""Construct a reasonable x0 by distributing control points along the polylines
	and estimating LE derivatives from neighboring points."""
	p = int(degree)
	le = (0.0, 0.0)
	# Knot scaling terms (match _ctrlpts_from_vars)
	du = 1.0 / (n_ctrl - p)
	lam_end = du / p if p > 0 else 0.0
	alpha2 = (du * du) / (p * (p - 1)) if p > 1 else 0.0
	alpha3 = (du * du * du) / (p * (p - 1) * (p - 2)) if p > 2 else 0.0

	def flat(pts):
		arr = []
		for x, y in pts:
			arr.extend([float(x), float(y)])
		return arr

	# Utility: vectors near LE
	def _vec(a, b):
		return np.array([a[0] - b[0], a[1] - b[1]], dtype=float)

	# Sample helpers for interior free points per side
	if mode == "G0":
		n_free = max(0, n_ctrl - 2)
		# interior locations between endpoints (TE..LE for upper, LE..TE for lower)
		t_int = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 1)]
		up_free = _interp_by_t(up_coords, t_up, t_int)
		lo_free = _interp_by_t(lo_coords, t_lo, t_int)
		x0 = flat(up_free) + flat(lo_free)
		return np.asarray(_clamp_to_bounds(x0, bounds), dtype=float)

	if mode == "G1":
		n_free = max(0, n_ctrl - 3)
		t_int = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 2)]  # len = n_ctrl-3
		up_free = _interp_by_t(up_coords, t_up, t_int)
		lo_free = _interp_by_t(lo_coords, t_lo, t_int)
		# Tangent direction at LE as blended upper/lower directions
		vu = _vec(le, up_coords[-2]) if len(up_coords) >= 2 else np.array([1.0, 0.0])
		vl = _vec(lo_coords[1], le) if len(lo_coords) >= 2 else np.array([1.0, 0.0])
		# Normalize
		def _safe_norm(v):
			m = float(np.hypot(v[0], v[1]))
			return (v / m) if m > 1e-12 else np.array([1.0, 0.0])
		tu = _safe_norm(vu)
		tl = _safe_norm(vl)
		T = tu + tl
		mT = float(np.hypot(T[0], T[1]))
		if mT <= 1e-12:
			T = tl if float(np.hypot(tl[0], tl[1])) > 1e-12 else tu
			theta = math.atan2(T[1], T[0])
		else:
			theta = math.atan2(T[1] / mT, T[0] / mT)
		s_u = float(np.hypot(vu[0], vu[1]))
		s_l = float(np.hypot(vl[0], vl[1]))
		x0 = flat(up_free) + flat(lo_free) + [theta, s_u, s_l]
		return np.asarray(_clamp_to_bounds(x0, bounds), dtype=float)

	if mode == "G2":
		n_free = max(0, n_ctrl - 4)
		t_int = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 3)]  # len = n_ctrl-4
		up_free = _interp_by_t(up_coords, t_up, t_int)
		lo_free = _interp_by_t(lo_coords, t_lo, t_int)
		# D1u from near-LE point
		vu = _vec(le, up_coords[-2]) if len(up_coords) >= 2 else np.array([1.0, 0.0])
		D1u = vu / lam_end if lam_end > 1e-12 else vu
		# D2u to roughly hit the second-nearest point
		if alpha2 > 1e-12 and len(up_coords) >= 3:
			A = np.array(up_coords[-3], dtype=float)
			LE = np.array(le, dtype=float)
			D2u = (A - LE + 2.0 * lam_end * D1u) / alpha2
		else:
			D2u = np.array([0.0, 0.0], dtype=float)
		lmbda = 1.0
		mu = 0.0
		x0 = flat(up_free) + flat(lo_free) + [float(D1u[0]), float(D1u[1]), float(D2u[0]), float(D2u[1]), lmbda, mu]
		return np.asarray(_clamp_to_bounds(x0, bounds), dtype=float)

	# G3
	n_free = max(0, n_ctrl - 5)
	t_int = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 4)]  # len = n_ctrl-5
	up_free = _interp_by_t(up_coords, t_up, t_int)
	lo_free = _interp_by_t(lo_coords, t_lo, t_int)
	vu = _vec(le, up_coords[-2]) if len(up_coords) >= 2 else np.array([1.0, 0.0])
	D1u = vu / lam_end if lam_end > 1e-12 else vu
	if alpha2 > 1e-12 and len(up_coords) >= 3:
		A = np.array(up_coords[-3], dtype=float)
		LE = np.array(le, dtype=float)
		D2u = (A - LE + 2.0 * lam_end * D1u) / alpha2
	else:
		D2u = np.array([0.0, 0.0], dtype=float)
	if alpha3 > 1e-12 and len(up_coords) >= 4:
		B = np.array(up_coords[-4], dtype=float)
		LE = np.array(le, dtype=float)
		# From Pu_nm3 formula: B ≈ LE - 3*lam_end*D1u + 3*alpha2*D2u - alpha3*D3u
		D3u = (LE - B + 3.0 * lam_end * D1u - 3.0 * alpha2 * D2u) / alpha3
	else:
		D3u = np.array([0.0, 0.0], dtype=float)
	lmbda = 1.0
	mu = 0.0
	nu = 0.0
	x0 = flat(up_free) + flat(lo_free) + [float(D1u[0]), float(D1u[1]), float(D2u[0]), float(D2u[1]), float(D3u[0]), float(D3u[1]), lmbda, mu, nu]
	return np.asarray(_clamp_to_bounds(x0, bounds), dtype=float)

class OptimResult(NamedTuple):
	"""Minimal optimizer result."""
	x: np.ndarray
	fun: float
	nit: int

def run_optimizer(
	opt_key: str,
	objective: Callable[..., float],
	bounds: Sequence[Tuple[float, float]],
	args: Tuple[Any, ...],
	iter_callback: Optional[Callable[[np.ndarray, float], bool]],
	options: dict,
) -> OptimResult:
	"""Run a selected SciPy optimizer in the simplest possible way.

	opt_key: 'de' for Differential Evolution, 'da' for Dual Annealing, 'bh' for Basin-hopping.
	"""
	opt = (opt_key or "de").lower()
	if opt == "da":
		# Dual Annealing (no workers/updating/polish params)
		from scipy.optimize import dual_annealing

		def _cb(x, f, context):
			if iter_callback is None:
				return False
			try:
				return bool(iter_callback(np.asarray(x, dtype=float), float(f)))
			except Exception:
				return False

		res = dual_annealing(
			objective,
			bounds=bounds,
			args=args,
			callback=_cb,
			maxiter=options.get("maxiter", 1000),
			seed=options.get("seed", None),
		)
		return OptimResult(
			x=np.asarray(getattr(res, "x", []), dtype=float),
			fun=float(getattr(res, "fun", np.inf)),
			nit=int(getattr(res, "nit", 0)),
		)

	if opt == "bh":
# Basin-hopping with SLSQP local minimizer and bounds
		from scipy.optimize import basinhopping

		def _cb(x, f, accept):
			if iter_callback is None:
				return False
			try:
				return bool(iter_callback(np.asarray(x, dtype=float), float(f)))
			except Exception:
				return False

		# Mid-point initialization within bounds
		x0 = np.asarray([(lo + hi) * 0.5 for (lo, hi) in bounds], dtype=float)

		res = basinhopping(
			objective,
			x0=x0,
			niter=options.get("maxiter", 1000),
			callback=_cb,
			seed=options.get("seed", None),
			minimizer_kwargs={
				"method": "SLSQP",
				"bounds": bounds,
				"args": args,
			},
			disp=False,
		)
		return OptimResult(
			x=np.asarray(getattr(res, "x", []), dtype=float),
			fun=float(getattr(res, "fun", np.inf)),
			nit=int(getattr(res, "niter", 0)),
		)

	# Generic local optimizers via scipy.optimize.minimize
	local_methods_map = {
		"nelder-mead": "Nelder-Mead",
		"powell": "Powell",
		"cg": "CG",
		"bfgs": "BFGS",
		"newton-cg": "Newton-CG",
		"l-bfgs-b": "L-BFGS-B",
		"tnc": "TNC",
		"cobyla": "COBYLA",
		"slsqp": "SLSQP",
		"trust-constr": "trust-constr",
		"dogleg": "dogleg",
		"trust-ncg": "trust-ncg",
		"trust-krylov": "trust-krylov",
		"trust-exact": "trust-exact",
	}
	if opt in local_methods_map:
		from scipy.optimize import minimize
		method_name = local_methods_map[opt]

		# Build x0: use provided if any, else generate data-driven initial guess
		x0 = options.get("x0", None)
		if x0 is None:
			try:
				# args = (up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode)
				x0 = _initial_guess(args[6], args[0], args[1], args[2], args[3], args[4], args[5], bounds)
			except Exception:
				x0 = np.asarray([(lo + hi) * 0.5 for (lo, hi) in bounds], dtype=float)
		x0 = np.asarray(_clamp_to_bounds(x0, bounds), dtype=float)

		last_x = None
		def _cb_loc(xk):
			nonlocal last_x
			last_x = np.asarray(xk, dtype=float)
			if iter_callback is None:
				return
			try:
				fval = float(objective(last_x, *args))
				if bool(iter_callback(last_x, fval)):
					raise _EarlyStop("stop")
			except _EarlyStop:
				raise
			except Exception:
				return

		try:
			opt_kwargs = {"maxiter": options.get("maxiter", 1000), "disp": False}
			if method_name == "SLSQP":
				opt_kwargs["ftol"] = options.get("tol", 0)
			res = minimize(
				lambda x: objective(x, *args),
				x0=x0,
				method=method_name,
				# bounds=bounds,
				callback=_cb_loc,
				tol=options.get("tol", 0),
				options=opt_kwargs,
			)
			return OptimResult(
				x=np.asarray(getattr(res, "x", x0), dtype=float),
				fun=float(getattr(res, "fun", objective(np.asarray(getattr(res, "x", x0), dtype=float), *args))),
				nit=int(getattr(res, "nit", 0)),
			)
		except _EarlyStop:
			xbest = np.asarray(last_x if last_x is not None else x0, dtype=float)
			try:
				fbest = float(objective(xbest, *args))
			except Exception:
				fbest = float("inf")
			return OptimResult(x=xbest, fun=fbest, nit=int(options.get("maxiter", 0)))

	if opt == "bh":
# Basin-hopping with SLSQP local minimizer and bounds
		from scipy.optimize import basinhopping

		def _cb(x, f, accept):
			if iter_callback is None:
				return False
			try:
				return bool(iter_callback(np.asarray(x, dtype=float), float(f)))
			except Exception:
				return False

		# Mid-point initialization within bounds
		x0 = np.asarray([(lo + hi) * 0.5 for (lo, hi) in bounds], dtype=float)

		res = basinhopping(
			objective,
			x0=x0,
			niter=options.get("maxiter", 1000),
			callback=_cb,
			seed=options.get("seed", None),
			minimizer_kwargs={
				"method": "SLSQP",
				"bounds": bounds,
				"args": args,
			},
			disp=False,
		)
		return OptimResult(
			x=np.asarray(getattr(res, "x", []), dtype=float),
			fun=float(getattr(res, "fun", np.inf)),
			nit=int(getattr(res, "niter", 0)),
		)

	if opt == "slsqp":
		# Local SLSQP; requires an initial guess
		from scipy.optimize import minimize

		# Build x0: use provided if any, else generate data-driven initial guess
		x0 = options.get("x0", None)
		if x0 is None:
			try:
				# args = (up_coords, lo_coords, t_up, t_lo, degree, n_ctrl, mode)
				x0 = _initial_guess(args[6], args[0], args[1], args[2], args[3], args[4], args[5], bounds)
			except Exception:
				x0 = np.asarray([(lo + hi) * 0.5 for (lo, hi) in bounds], dtype=float)
		x0 = np.asarray(_clamp_to_bounds(x0, bounds), dtype=float)

		last_x = None
		def _cb_loc(xk):
			nonlocal last_x
			last_x = np.asarray(xk, dtype=float)
			if iter_callback is None:
				return
			try:
				fval = float(objective(last_x, *args))
				# If callback requests stop, raise to abort SLSQP cleanly
				if bool(iter_callback(last_x, fval)):
					raise _EarlyStop("stop")
			except _EarlyStop:
				raise
			except Exception:
				return

		try:
			res = minimize(
				lambda x: objective(x, *args),
				x0=x0,
				method="SLSQP",
				bounds=bounds,
				callback=_cb_loc,
				options={
					"maxiter": options.get("maxiter", 1000),
					"ftol": options.get("tol", 0),
					"disp": False,
				},
			)
			return OptimResult(
				x=np.asarray(getattr(res, "x", x0), dtype=float),
				fun=float(getattr(res, "fun", objective(np.asarray(getattr(res, "x", x0), dtype=float), *args))),
				nit=int(getattr(res, "nit", 0)),
			)
		except _EarlyStop:
			xbest = np.asarray(last_x if last_x is not None else x0, dtype=float)
			try:
				fbest = float(objective(xbest, *args))
			except Exception:
				fbest = float("inf")
			return OptimResult(x=xbest, fun=fbest, nit=int(options.get("maxiter", 0)))

	# Default: Differential Evolution
	# Force single-threaded DE so our internal orthogonal projection pool provides parallelism.
	res = differential_evolution(
		objective,
		bounds=bounds,
		args=args,
		callback=iter_callback,
		maxiter=options.get("maxiter", 10000),
		seed=options.get("seed", None),
		workers=1,
		updating=options.get("updating", "deferred"),
		polish=options.get("polish", False),
		tol=options.get("tol", 0),
		disp=False,
	)
	fun_val = getattr(res, "fun", np.inf)
	return OptimResult(
		x=np.asarray(getattr(res, "x", []), dtype=float),
		fun=float(fun_val) if np.isfinite(fun_val) else float("inf"),
		nit=int(getattr(res, "nit", 0)),
	)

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

# --- Optimizer error logging ---
_OPTIMIZER_LOG_FOLDER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "optimizer_logs")

class OptimizerErrorLogger:
	"""Logs error vs iteration/evaluation for each optimizer run to a separate file."""
	
	def __init__(self, run_name: str = None):
		"""Initialize logger for a new optimizer run.
		
		Args:
			run_name: Optional descriptive name for the run (e.g., airfoil name)
		"""
		self.iterations = []
		self.evaluations = []
		self.errors = []
		self.run_name = run_name or "unnamed"
		self.start_time = datetime.now()
		self._file_path = None
	
	def log(self, iteration: int, evaluation: int, error: float):
		"""Log an iteration, evaluation count, and its error value."""
		self.iterations.append(iteration)
		self.evaluations.append(evaluation)
		self.errors.append(error)
	
	def save(self, optimizer_key: str = "unknown", extra_info: str = ""):
		"""Save the logged data to a file.
		
		Args:
			optimizer_key: Name of the optimizer used
			extra_info: Additional info to include in the file header
		"""
		if not self.iterations:
			return None
		
		# Ensure log folder exists
		os.makedirs(_OPTIMIZER_LOG_FOLDER, exist_ok=True)
		
		# Generate filename with timestamp
		timestamp = self.start_time.strftime("%Y%m%d_%H%M%S")
		safe_name = "".join(c if c.isalnum() or c in "_-" else "_" for c in self.run_name)
		filename = f"{timestamp}_{safe_name}_{optimizer_key}.csv"
		self._file_path = os.path.join(_OPTIMIZER_LOG_FOLDER, filename)
		
		try:
			with open(self._file_path, "w", encoding="utf-8") as f:
				# Write header comment
				f.write(f"# Optimizer Error Log\n")
				f.write(f"# Run: {self.run_name}\n")
				f.write(f"# Optimizer: {optimizer_key}\n")
				f.write(f"# Start Time: {self.start_time.isoformat()}\n")
				if extra_info:
					f.write(f"# Info: {extra_info}\n")
				f.write(f"# Total Iterations: {len(self.iterations)}\n")
				if self.evaluations:
					f.write(f"# Total Evaluations: {self.evaluations[-1]}\n")
				if self.errors:
					f.write(f"# Final Error: {self.errors[-1]:.12e}\n")
					f.write(f"# Min Error: {min(self.errors):.12e}\n")
				f.write("#\n")
				f.write("iteration,evaluation,error\n")
				for it, ev, err in zip(self.iterations, self.evaluations, self.errors):
					f.write(f"{it},{ev},{err:.12e}\n")
			return self._file_path
		except Exception as e:
			print(f"Failed to save optimizer log: {e}")
			return None

	def get_file_path(self) -> Optional[str]:
		"""Return the path of the saved log file, or None if not saved yet."""
		return self._file_path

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
	metric="avg_point",
	# NEW: GUI-provided fairness weights tuple (w_lenvar, w_bend, w_short, w_tangent, w_curv, w_grad)
	reg_weights=None,
):
	"""Scalar objective used by the optimizer.

	metric options:
	- 'avg_point': average parametric pointwise distance (current param t supplied)
	- 'orthogonal': average global orthogonal (closest-point) distance, each point projects over t in [0,1]
	- 'orthogonal_local': average local orthogonal distance; each point projects only within the span of its two neighboring sample parameters to avoid crossing large spans.
	"""
	global _EVAL_COUNTER, _EVAL_HISTORY
	_EVAL_COUNTER += 1
	
	try:
		# Build curves from current variables
		ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, flat_vars, up_coords, lo_coords, degree, n_ctrl)
		curve_u = _build_curve(degree, ctrl_u)
		curve_l = _build_curve(degree, ctrl_l)

		up_arr = np.asarray(up_coords, dtype=float)
		lo_arr = np.asarray(lo_coords, dtype=float)

		# --- compute data-fit error into data_err (no early returns) ---
		data_err = 1e6
		if metric in ("orthogonal", "orthogonal_local"):
			local = (metric == "orthogonal_local")
			knot_u = curve_u.knotvector; knot_l = curve_l.knotvector
			cx_u = np.asarray([p[0] for p in curve_u.ctrlpts], dtype=float)
			cy_u = np.asarray([p[1] for p in curve_u.ctrlpts], dtype=float)
			cx_l = np.asarray([p[0] for p in curve_l.ctrlpts], dtype=float)
			cy_l = np.asarray([p[1] for p in curve_l.ctrlpts], dtype=float)
			deg = int(curve_u.degree)
			args_u = []
			if local:
				t_params_u = np.asarray(t_up, dtype=float)
				N = len(up_arr)
				for i, (px, py) in enumerate(up_arr):
					if N >= 2:
						if i == 0:
							a = float(t_params_u[0]); b = float(t_params_u[1]) if N > 1 else a
						elif i == N - 1:
							a = float(t_params_u[-2]); b = float(t_params_u[-1])
						else:
							a = float(t_params_u[i-1]); b = float(t_params_u[i+1])
						if b < a: a, b = b, a
						if (b - a) < 1e-6:
							# Degenerate span: just use midpoint as a fixed eval by setting tight bounds.
							mid = 0.5 * (a + b)
							a = max(0.0, min(1.0, mid - 5e-7))
							b = max(0.0, min(1.0, mid + 5e-7))
					else:
						a, b = 0.0, 1.0
					args_u.append((knot_u, cx_u, cy_u, deg, float(px), float(py), (max(0.0, a), min(1.0, b)), 1e-4))
			else:
				for (px, py) in up_arr:
					args_u.append((knot_u, cx_u, cy_u, deg, float(px), float(py), (0.0, 1.0), 1e-4))
			args_l = []
			if local:
				t_params_l = np.asarray(t_lo, dtype=float)
				N = len(lo_arr)
				for i, (px, py) in enumerate(lo_arr):
					if N >= 2:
						if i == 0:
							a = float(t_params_l[0]); b = float(t_params_l[1]) if N > 1 else a
						elif i == N - 1:
							a = float(t_params_l[-2]); b = float(t_params_l[-1])
						else:
							a = float(t_params_l[i-1]); b = float(t_params_l[i+1])
						if b < a: a, b = b, a
						if (b - a) < 1e-6:
							mid = 0.5 * (a + b)
							a = max(0.0, min(1.0, mid - 5e-7))
							b = max(0.0, min(1.0, mid + 5e-7))
					else:
						a, b = 0.0, 1.0
					args_l.append((knot_l, cx_l, cy_l, deg, float(px), float(py), (max(0.0, a), min(1.0, b)), 1e-4))
			else:
				for (px, py) in lo_arr:
					args_l.append((knot_l, cx_l, cy_l, deg, float(px), float(py), (0.0, 1.0), 1e-4))
			# Acquire shared pool
			pool = _get_mp_pool()
			try:
				# Map in two batches to overlap some scheduling latency (could also concatenate).
				res_u = pool.map(_orth_point_distance_task, args_u)
				res_l = pool.map(_orth_point_distance_task, args_l)
				if (not res_u) or (not res_l) or any((not math.isfinite(r)) for r in res_u + res_l):
					data_err = 1e6
				else:
					du = float(sum(res_u) / len(res_u))
					dl = float(sum(res_l) / len(res_l))
					data_err = (du + dl) * 0.5
			except Exception:
				data_err = 1e6
		else:
			# Default: average parametric pointwise distance
			tu = np.asarray(t_up, dtype=float)
			tl = np.asarray(t_lo, dtype=float)
			sux, suy = curve_u.evaluate_vector(tu)
			slx, sly = curve_l.evaluate_vector(tl)
			err_u = np.hypot(sux - up_arr[:, 0], suy - up_arr[:, 1])
			err_l = np.hypot(slx - lo_arr[:, 0], sly - lo_arr[:, 1])
			n_tot = int(up_arr.shape[0] + lo_arr.shape[0])
			total_sum = float(np.sum(err_u) + np.sum(err_l))
			data_err = total_sum / float(n_tot) if (np.isfinite(total_sum) and n_tot > 0) else 1e6

		# --- Add fairness regularization from GUI weights ---
		reg = 0.0
		try:
			if reg_weights is not None:
				reg = _fairness_regularizer(ctrl_u, ctrl_l, curve_u, curve_l, reg_weights)
		except Exception:
			reg = 0.0

		result = float(data_err) + float(reg)
		_EVAL_HISTORY.append((_EVAL_COUNTER, result))
		return result
	except Exception:
		_EVAL_HISTORY.append((_EVAL_COUNTER, 1e6))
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
		# curvature comb items and cached curves
		self.curvature_comb_item_upper = None
		self.curvature_comb_item_lower = None
		self.curvature_comb_tips_item_upper = None
		self.curvature_comb_tips_item_lower = None
		self._last_live_curve_upper = None
		self._last_live_curve_lower = None
		# optimizer ui state
		self._optimizer_key = "de" # 'de' or 'da'
		# batch conversion state
		self.batch_src_dir = ""
		self.batch_dst_dir = ""
		# internal stop-state flags
		self._early_stop_interactive = False
		# error metric key
		self._error_metric_key = "avg_point"

		# UI elements are created in _build_ui; don't overwrite them here

	def _on_optimizer_changed(self, index):
		self._optimizer_key = self.combo_opt.currentData() or "de"
		# sync error metric key when selector exists
		try:
			if hasattr(self, 'combo_err'):
				self._error_metric_key = self.combo_err.currentData() or 'avg_point'
		except Exception:
			pass

	def _build_ui(self):
		splitter = QSplitter(Qt.Orientation.Horizontal, self)
		# Left column: scrollable panel with grouped controls
		left_scroll = QScrollArea(self)
		left_scroll.setWidgetResizable(True)
		left_panel = QWidget()
		left_scroll.setWidget(left_panel)
		left_layout = QVBoxLayout(left_panel)
		left_layout.setContentsMargins(8, 8, 8, 8)
		left_layout.setSpacing(12)

		file_group = QGroupBox("Airfoil File", left_panel)
		file_layout = QVBoxLayout(file_group)
		open_row = QHBoxLayout()
		self.open_btn = QPushButton("Open File...", file_group)
		self.open_btn.clicked.connect(self._open_file_dialog)
		open_row.addWidget(self.open_btn)
		open_row.addStretch()
		file_layout.addLayout(open_row)
		self.path_label = QLabel("No file selected", file_group)
		self.path_label.setWordWrap(True)
		file_layout.addWidget(self.path_label)
		save_row = QHBoxLayout()
		self.save_btn = QPushButton("Save Fitted (.dat)...", file_group)
		self.save_btn.setEnabled(False)
		self.save_btn.clicked.connect(self._save_fitted)
		save_row.addWidget(self.save_btn)
		save_row.addStretch()
		file_layout.addLayout(save_row)
		save_spline_row = QHBoxLayout()
		self.save_spline_btn = QPushButton("Save Spline (.spline.dat)...", file_group)
		self.save_spline_btn.setEnabled(False)
		self.save_spline_btn.clicked.connect(self._save_spline)
		save_spline_row.addWidget(self.save_spline_btn)
		save_spline_row.addStretch()
		file_layout.addLayout(save_spline_row)
		left_layout.addWidget(file_group)

		batch_group = QGroupBox("Batch Conversion", left_panel)
		batch_layout = QVBoxLayout(batch_group)
		src_row = QHBoxLayout()
		self.src_btn = QPushButton("Choose source...", batch_group)
		self.src_btn.clicked.connect(self._select_source_dir)
		src_row.addWidget(self.src_btn)
		src_row.addStretch()
		batch_layout.addLayout(src_row)
		self.src_label = QLabel("Not set", batch_group)
		self.src_label.setWordWrap(True)
		batch_layout.addWidget(self.src_label)
		dst_row = QHBoxLayout()
		self.dst_btn = QPushButton("Choose target...", batch_group)
		self.dst_btn.clicked.connect(self._select_target_dir)
		dst_row.addWidget(self.dst_btn)
		dst_row.addStretch()
		batch_layout.addLayout(dst_row)
		self.dst_label = QLabel("Not set", batch_group)
		self.dst_label.setWordWrap(True)
		batch_layout.addWidget(self.dst_label)
		batch_convert_row = QHBoxLayout()
		self.batch_btn = QPushButton("Batch Convert (.dat -> .spline.dat)", batch_group)
		self.batch_btn.clicked.connect(self._batch_convert)
		batch_convert_row.addWidget(self.batch_btn)
		batch_convert_row.addStretch()
		batch_layout.addLayout(batch_convert_row)
		left_layout.addWidget(batch_group)

		setup_group = QGroupBox("Spline Setup", left_panel)
		setup_form = QFormLayout(setup_group)
		setup_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)
		self.spin_degree = QSpinBox(setup_group)
		self.spin_degree.setRange(1, 10)
		self.spin_degree.setValue(5)
		setup_form.addRow("Degree:", self.spin_degree)
		self.spin_ctrl = QSpinBox(setup_group)
		self.spin_ctrl.setRange(2, 200)
		self.spin_ctrl.setValue(25)
		setup_form.addRow("Control points:", self.spin_ctrl)
		self.combo_cont = QComboBox(setup_group)
		self.combo_cont.addItem("G0 (position)", userData="G0")
		self.combo_cont.addItem("G1 (tangent)", userData="G1")
		self.combo_cont.addItem("G2 (curvature)", userData="G2")
		self.combo_cont.addItem("G3 (curvature rate)", userData="G3")
		self.combo_cont.setCurrentIndex(1)
		setup_form.addRow("LE continuity:", self.combo_cont)
		self.spin_bbox_scale = QDoubleSpinBox(setup_group)
		self.spin_bbox_scale.setRange(1.0, 100.0)
		self.spin_bbox_scale.setDecimals(2)
		self.spin_bbox_scale.setSingleStep(0.1)
		self.spin_bbox_scale.setValue(3.0)
		setup_form.addRow("BBox scale:", self.spin_bbox_scale)
		left_layout.addWidget(setup_group)

		opt_group = QGroupBox("Optimization", left_panel)
		opt_form = QFormLayout(opt_group)
		opt_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)
		self.combo_opt = QComboBox(opt_group)
		self.combo_opt.addItem("Differential Evolution", userData="de")
		self.combo_opt.addItem("Dual Annealing", userData="da")
		self.combo_opt.addItem("Basin-hopping", userData="bh")
		self.combo_opt.addItem("Nelder-Mead (local)", userData="nelder-mead")
		self.combo_opt.addItem("Powell (local)", userData="powell")
		self.combo_opt.addItem("CG (local)", userData="cg")
		self.combo_opt.addItem("BFGS (local)", userData="bfgs")
		self.combo_opt.addItem("L-BFGS-B (local)", userData="l-bfgs-b")
		self.combo_opt.addItem("TNC (local)", userData="tnc")
		self.combo_opt.addItem("COBYLA (local)", userData="cobyla")
		self.combo_opt.addItem("SLSQP (local)", userData="slsqp")
		self.combo_opt.setCurrentIndex(0)
		self.combo_opt.currentIndexChanged.connect(self._on_optimizer_changed)
		opt_form.addRow("Optimizer:", self.combo_opt)
		self.combo_err = QComboBox(opt_group)
		self.combo_err.addItem("Avg pointwise", userData="avg_point")
		self.combo_err.addItem("Avg orthogonal", userData="orthogonal")
		self.combo_err.addItem("Avg orthogonal (local)", userData="orthogonal_local")
		self.combo_err.setCurrentIndex(0)
		opt_form.addRow("Error metric:", self.combo_err)
		self.spin_seed = QSpinBox(opt_group)
		self.spin_seed.setRange(-1, 2**31 - 1)
		self.spin_seed.setValue(-1)
		opt_form.addRow("Seed:", self.spin_seed)
		self.spin_maxiter = QSpinBox(opt_group)
		self.spin_maxiter.setRange(10, 1_000_000_000)
		self.spin_maxiter.setValue(10000)
		opt_form.addRow("Max iterations:", self.spin_maxiter)
		left_layout.addWidget(opt_group)

		display_group = QGroupBox("Display", left_panel)
		display_layout = QVBoxLayout(display_group)
		display_layout.setSpacing(8)
		self.check_live = QCheckBox("Live preview", display_group)
		self.check_live.setChecked(True)
		display_layout.addWidget(self.check_live)
		comb_row = QHBoxLayout()
		comb_row.setSpacing(6)
		self.check_curv = QCheckBox("Curvature comb", display_group)
		self.check_curv.setChecked(False)
		self.check_curv.stateChanged.connect(self._update_curvature_comb_visibility)
		comb_row.addWidget(self.check_curv)
		comb_row.addWidget(QLabel("Show", display_group))
		self.combo_curv_qty = QComboBox(display_group)
		self.combo_curv_qty.addItem("Curvature", userData=0)
		self.combo_curv_qty.addItem("Gradient", userData=1)
		self.combo_curv_qty.addItem("Acceleration", userData=2)
		self.combo_curv_qty.addItem("Jerk", userData=3)
		self.combo_curv_qty.setCurrentIndex(0)
		self.combo_curv_qty.currentIndexChanged.connect(self._refresh_curvature_comb)
		comb_row.addWidget(self.combo_curv_qty)
		comb_row.addStretch()
		display_layout.addLayout(comb_row)
		comb_row2 = QHBoxLayout()
		comb_row2.setSpacing(6)
		comb_row2.addWidget(QLabel("Scale", display_group))
		self.spin_curv_scale = QDoubleSpinBox(display_group)
		self.spin_curv_scale.setRange(0.0, 1000.0)
		self.spin_curv_scale.setDecimals(4)
		self.spin_curv_scale.setSingleStep(0.01)
		self.spin_curv_scale.setValue(0.05)
		self.spin_curv_scale.valueChanged.connect(self._refresh_curvature_comb)
		comb_row2.addWidget(self.spin_curv_scale)
		comb_row2.addWidget(QLabel("Pts", display_group))
		self.spin_curv_density = QSpinBox(display_group)
		self.spin_curv_density.setRange(5, 2000)
		self.spin_curv_density.setValue(120)
		self.spin_curv_density.valueChanged.connect(self._refresh_curvature_comb)
		comb_row2.addWidget(self.spin_curv_density)
		comb_row2.addStretch()
		display_layout.addLayout(comb_row2)
		left_layout.addWidget(display_group)

		fair_group = QGroupBox("Fairness Regularization", left_panel)
		fair_layout = QVBoxLayout(fair_group)
		fair_layout.setSpacing(6)
		self.check_fair = QCheckBox("Enable fairness", fair_group)
		self.check_fair.setChecked(False)
		self.check_fair.toggled.connect(self._update_fairness_enabled_state)
		fair_layout.addWidget(self.check_fair)
		self._fairness_weights_container = QWidget(fair_group)
		weights_form = QFormLayout(self._fairness_weights_container)
		weights_form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)
		self.spin_w_lenvar = QDoubleSpinBox(self._fairness_weights_container)
		self.spin_w_lenvar.setRange(0.0, 1.0)
		self.spin_w_lenvar.setDecimals(4)
		self.spin_w_lenvar.setSingleStep(0.001)
		self.spin_w_lenvar.setValue(0.0)
		weights_form.addRow("Even spacing (lenvar):", self.spin_w_lenvar)
		self.spin_w_bend = QDoubleSpinBox(self._fairness_weights_container)
		self.spin_w_bend.setRange(0.0, 1.0)
		self.spin_w_bend.setDecimals(4)
		self.spin_w_bend.setSingleStep(0.001)
		self.spin_w_bend.setValue(0.0)
		weights_form.addRow("Polygon fairness (bend):", self.spin_w_bend)
		self.spin_w_short = QDoubleSpinBox(self._fairness_weights_container)
		self.spin_w_short.setRange(0.0, 1.0)
		self.spin_w_short.setDecimals(4)
		self.spin_w_short.setSingleStep(0.001)
		self.spin_w_short.setValue(0.0)
		weights_form.addRow("Anti-bunching (short):", self.spin_w_short)
		self.spin_w_tangent = QDoubleSpinBox(self._fairness_weights_container)
		self.spin_w_tangent.setRange(0.0, 1.0)
		self.spin_w_tangent.setDecimals(4)
		self.spin_w_tangent.setSingleStep(0.001)
		self.spin_w_tangent.setValue(0.0)
		weights_form.addRow("LE handle (tangent):", self.spin_w_tangent)
		self.spin_w_curv = QDoubleSpinBox(self._fairness_weights_container)
		self.spin_w_curv.setRange(0.0, 1.0)
		self.spin_w_curv.setDecimals(4)
		self.spin_w_curv.setSingleStep(0.001)
		self.spin_w_curv.setValue(0.0)
		weights_form.addRow("Curvature^2 (curv):", self.spin_w_curv)
		self.spin_w_grad = QDoubleSpinBox(self._fairness_weights_container)
		self.spin_w_grad.setRange(0.0, 1.0)
		self.spin_w_grad.setDecimals(4)
		self.spin_w_grad.setSingleStep(0.001)
		self.spin_w_grad.setValue(0.0)
		weights_form.addRow("Grad(k)^2 (wiggle):", self.spin_w_grad)
		fair_layout.addWidget(self._fairness_weights_container)
		left_layout.addWidget(fair_group)
		self._update_fairness_enabled_state(self.check_fair.isChecked())

		run_group = QGroupBox("Run", left_panel)
		run_layout = QHBoxLayout(run_group)
		run_layout.setSpacing(8)
		self.fit_btn = QPushButton("Fit Spline", run_group)
		self.fit_btn.clicked.connect(self._fit_spline)
		run_layout.addWidget(self.fit_btn)
		self.cancel_btn = QPushButton("Cancel", run_group)
		self.cancel_btn.setEnabled(False)
		self.cancel_btn.clicked.connect(self._cancel_fit)
		run_layout.addWidget(self.cancel_btn)
		run_layout.addStretch()
		left_layout.addWidget(run_group)
		left_layout.addStretch()

		right_panel = QWidget(self)
		right_layout = QVBoxLayout(right_panel)
		self.plot = pg.PlotWidget(parent=right_panel)
		self.plot.showGrid(x=True, y=True, alpha=0.25)
		self.plot.getPlotItem().setAspectLocked(True, ratio=1)
		self.plot.setLabel("bottom", "x")
		self.plot.setLabel("left", "y")
		right_layout.addWidget(self.plot, stretch=3)
		self.loss_plot = pg.PlotWidget(parent=right_panel)
		self.loss_plot.showGrid(x=True, y=True, alpha=0.25)
		self.loss_plot.setLabel("bottom", "Evaluations")
		self.loss_plot.setLabel("left", "Error")
		self.loss_plot.getPlotItem().setLogMode(x=False, y=True)
		self.loss_curve = self.loss_plot.plot([], [], pen=None, symbol='o', symbolSize=5, symbolBrush=(100, 200, 255), symbolPen=None)
		right_layout.addWidget(self.loss_plot, stretch=2)

		splitter.addWidget(left_scroll)
		splitter.addWidget(right_panel)
		left_scroll.setMinimumWidth(300)
		splitter.setCollapsible(0, False)
		splitter.setCollapsible(1, False)
		splitter.setStretchFactor(0, 0)
		splitter.setStretchFactor(1, 1)
		splitter.setSizes([360, 800])

		self.setCentralWidget(splitter)
		self.statusBar().showMessage("Ready")

		self.spin_degree.valueChanged.connect(self._update_ctrl_minimum)
		self.combo_cont.currentIndexChanged.connect(self._update_ctrl_minimum)
		self._update_ctrl_minimum()

		self._settings = None
		try:
			self._settings = QSettings("MSFra", "AirfoilSplineFitter")
			if hasattr(self, "spin_bbox_scale"):
				val = self._settings.value("bbox_scale", 3.0, type=float)
				if val is not None:
					self.spin_bbox_scale.setValue(float(val))
				self.spin_bbox_scale.valueChanged.connect(self._on_bbox_scale_changed)
		except Exception:
			pass

	def _update_fairness_enabled_state(self, enabled: bool):
		container = getattr(self, '_fairness_weights_container', None)
		if container is not None:
			container.setEnabled(bool(enabled))

	def _get_reg_weights(self):
		"""Return a tuple of GUI weights or all zeros if fairness disabled."""
		try:
			if hasattr(self, "check_fair") and self.check_fair.isChecked():
				return (
					float(self.spin_w_lenvar.value()) if hasattr(self, "spin_w_lenvar") else 0.0,
					float(self.spin_w_bend.value()) if hasattr(self, "spin_w_bend") else 0.0,
					float(self.spin_w_short.value()) if hasattr(self, "spin_w_short") else 0.0,
					float(self.spin_w_tangent.value()) if hasattr(self, "spin_w_tangent") else 0.0,
					float(self.spin_w_curv.value()) if hasattr(self, "spin_w_curv") else 0.0,
					float(self.spin_w_grad.value()) if hasattr(self, "spin_w_grad") else 0.0,
				)
		except Exception:
			pass
		return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)


	def _on_bbox_scale_changed(self, val: float):
		try:
			if getattr(self, "_settings", None) is not None:
				self._settings.setValue("bbox_scale", float(val))
		except Exception:
			pass

	def _compute_curve_derivatives(self, curve: _Curve2D, t: np.ndarray):
		"""Return x,y and first & second derivatives for curvature computation.
		We evaluate derivative splines by constructing derivative BSplines from the original coefficients.
		"""
		try:
			p = curve.degree
			# SciPy BSpline derivative convenience: the .derivative() method returns new BSpline
			sx = curve._sx
			sy = curve._sy
			d1x = sx.derivative(1)(t)
			d1y = sy.derivative(1)(t)
			d2x = sx.derivative(2)(t)
			d2y = sy.derivative(2)(t)
			xv, yv = sx(t), sy(t)
			return xv, yv, d1x, d1y, d2x, d2y
		except Exception:
			# Fallback zeros if derivative fails
			t = np.asarray(t, dtype=float)
			z = np.zeros_like(t)
			return z, z, z, z, z, z

	def _compute_curvature(self, d1x, d1y, d2x, d2y):
		# kappa = (x'y'' - y'x'') / ( (x'^2 + y'^2)^(3/2) )
		num = d1x * d2y - d1y * d2x
		den = (d1x * d1x + d1y * d1y) ** 1.5
		with np.errstate(divide='ignore', invalid='ignore'):
			kappa = np.where(den > 1e-12, num / den, 0.0)
		return kappa

	def _update_curvature_comb_visibility(self):
		show = self.check_curv.isChecked() if hasattr(self, 'check_curv') else False
		if not show:
			# remove existing items (lines and tips)
			for attr in [
				"curvature_comb_item_upper", "curvature_comb_item_lower",
				"curvature_comb_tips_item_upper", "curvature_comb_tips_item_lower",
			]:
				item = getattr(self, attr, None)
				if item is not None:
					try: self.plot.removeItem(item)
					except Exception: pass
					setattr(self, attr, None)
		else:
			# (re)draw comb for last known curves (final if available else live)
			self._refresh_curvature_comb()
			# Also connect selection change if not already connected (idempotent)
			if getattr(self, 'combo_curv_qty', None) is not None:
				try:
					self.combo_curv_qty.currentIndexChanged.disconnect(self._refresh_curvature_comb)
				except Exception:
					pass
				self.combo_curv_qty.currentIndexChanged.connect(self._refresh_curvature_comb)

	def _refresh_curvature_comb(self):
		# Called when scale changes or visibility toggled; uses available curve objects.
		if not hasattr(self, 'check_curv') or not self.check_curv.isChecked():
			return
		# Determine source curves: prefer final, else last live
		curves = []
		if self.final_ctrl_upper is not None and self.final_ctrl_lower is not None and self.final_degree is not None:
			try:
				cu = _build_curve(self.final_degree, self.final_ctrl_upper)
				cl = _build_curve(self.final_degree, self.final_ctrl_lower)
				curves = [("upper", cu), ("lower", cl)]
			except Exception:
				curves = []
		elif self._last_live_curve_upper is not None and self._last_live_curve_lower is not None:
			curves = [("upper", self._last_live_curve_upper), ("lower", self._last_live_curve_lower)]
		if not curves:
			return
		# Remove old items first
		for attr in ["curvature_comb_item_upper", "curvature_comb_item_lower", "curvature_comb_tips_item_upper", "curvature_comb_tips_item_lower"]:
			item = getattr(self, attr, None)
			if item is not None:
				try: self.plot.removeItem(item)
				except Exception: pass
				setattr(self, attr, None)
		scale = float(self.spin_curv_scale.value()) if hasattr(self, 'spin_curv_scale') else 0.05
		density = int(self.spin_curv_density.value()) if hasattr(self, 'spin_curv_density') else 120
		# Derivative order: 0=Curvature, 1=Gradient, 2=Acceleration, 3=Jerk
		try:
			qty = int(self.combo_curv_qty.currentIndex()) if self.combo_curv_qty is not None else 0
		except Exception:
			qty = 0
		for which, curve in curves:
			try:
				# sample 'density' points
				density = max(5, density)
				ts = np.linspace(0.0, 1.0, density)
				xv, yv, d1x, d1y, d2x, d2y = self._compute_curve_derivatives(curve, ts)
				kappa = self._compute_curvature(d1x, d1y, d2x, d2y)
				# arc-length parameter s(t) via trapezoidal integration of speed
				spd = np.hypot(d1x, d1y)
				dt = float(ts[1] - ts[0]) if len(ts) > 1 else 1.0
				ds = np.empty_like(spd)
				ds[0] = 0.0
				if len(spd) > 1:
					seg = 0.5 * (spd[1:] + spd[:-1]) * dt
					# ensure non-negative
					seg = np.maximum(seg, 0.0)
					ds[1:] = seg
				s = np.cumsum(ds)
				# guard strictly increasing s for numerical derivatives
				if len(s) >= 2:
					# add tiny epsilon where plateaus occur
					mask = (np.diff(s) <= 1e-14)
					if np.any(mask):
						# spread a tiny ramp over zeros to avoid identical spacing
						fix = np.maximum(np.diff(s), 0.0)
						fix[mask] = 1e-12
						s[1:] = s[0] + np.cumsum(fix)

				# compute quantity along s
				val = kappa
				try:
					if qty >= 1:
						# dk/ds
						dk_ds = np.gradient(kappa, s, edge_order=2)
						val = dk_ds
					if qty >= 2:
						# d2k/ds2
						d2k_ds2 = np.gradient(dk_ds, s, edge_order=2)
						val = d2k_ds2
					if qty >= 3:
						# d3k/ds3
						d3k_ds3 = np.gradient(d2k_ds2, s, edge_order=2)
						val = d3k_ds3
				except Exception:
					# fallback: simple uniform-grid gradients if s misbehaves
				
					if qty >= 1:
						val = np.gradient(kappa, edge_order=2)
					if qty >= 2:
						val = np.gradient(val, edge_order=2)
					if qty >= 3:
						val = np.gradient(val, edge_order=2)

				# normal direction from tangent
				mag = np.hypot(d1x, d1y)
				with np.errstate(divide='ignore', invalid='ignore'):
					nx = np.where(mag > 1e-12, d1y / mag, 0.0)
					ny = np.where(mag > 1e-12, -d1x / mag, 0.0)
				# offset tips
				cx = xv + nx * val * scale
				cy = yv + ny * val * scale
				# Build comb segments with NaN separators
				seg_x = []
				seg_y = []
				for x0, y0, x1, y1 in zip(xv, yv, cx, cy):
					seg_x.extend([x0, x1, np.nan])
					seg_y.extend([y0, y1, np.nan])
				pen = pg.mkPen(color=(200, 0, 200) if which == 'upper' else (0, 120, 255), width=1)
				item = self.plot.plot(seg_x, seg_y, pen=pen)
				setattr(self, f"curvature_comb_item_{which}", item)
				# connect tips with polyline
				pen_tips = pg.mkPen(color=(130, 0, 130) if which == 'upper' else (0, 70, 180), width=1, style=Qt.PenStyle.DashLine)
				tips_item = self.plot.plot(cx, cy, pen=pen_tips)
				setattr(self, f"curvature_comb_tips_item_{which}", tips_item)
			except Exception:
				pass

	def _set_fitting_ui(self, fitting: bool):
		self._is_fitting = fitting
		self.fit_btn.setEnabled(not fitting)
		self.cancel_btn.setEnabled(fitting)
		self.open_btn.setEnabled(not fitting)
		self.spin_degree.setEnabled(not fitting)
		self.spin_ctrl.setEnabled(not fitting)
		self.combo_cont.setEnabled(not fitting)
		self.combo_opt.setEnabled(not fitting)
		# Disable batch controls as well
		if hasattr(self, "src_btn"):
			self.src_btn.setEnabled(not fitting)
		if hasattr(self, "dst_btn"):
			self.dst_btn.setEnabled(not fitting)
		if hasattr(self, "batch_btn"):
			self.batch_btn.setEnabled(not fitting)
		if hasattr(self, "check_live"):
			self.check_live.setEnabled(not fitting)
		# Disable save while fitting; re-enable only if we have a final fit afterwards
		if hasattr(self, "save_btn"):
			self.save_btn.setEnabled(False if fitting else (self.final_ctrl_upper is not None))
		if hasattr(self, "save_spline_btn"):
			self.save_spline_btn.setEnabled(False if fitting else (self.final_ctrl_upper is not None))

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
			if hasattr(self, "save_spline_btn"):
				self.save_spline_btn.setEnabled(False)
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
		self._iter_count = 0
		# Reset global evaluation tracking
		_reset_eval_tracking()
		# Clean previous items to avoid duplicates
		self.loss_plot.clear()
		# ensure log mode after clear
		self.loss_plot.getPlotItem().setLogMode(x=False, y=True)
		self.loss_curve = self.loss_plot.plot([], [], pen=None, symbol='o', symbolSize=3, symbolBrush=(100, 200, 255), symbolPen=None)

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
			"curvature_comb_item_upper", "curvature_comb_item_lower",
			"curvature_comb_tips_item_upper", "curvature_comb_tips_item_lower",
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
		reg_weights = self._get_reg_weights()
		# error metric selection
		if hasattr(self, 'combo_err'):
			self._error_metric_key = self.combo_err.currentData() or 'avg_point'
		metric_key = self._error_metric_key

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

		# Bounds over an expanded bbox of all points (configurable scale)
		allc = self.coords
		min_x = min(p[0] for p in allc); max_x = max(p[0] for p in allc)
		min_y = min(p[1] for p in allc); max_y = max(p[1] for p in allc)
		cx = 0.5 * (min_x + max_x); cy = 0.5 * (min_y + max_y)
		w = max_x - min_x; h = max_y - min_y
		base_w = w if w > 0 else 1.0; base_h = h if h > 0 else 1.0
		bbox_scale = float(self.spin_bbox_scale.value()) if hasattr(self, "spin_bbox_scale") else 3.0
		half_w = 0.5 * bbox_scale * base_w; half_h = 0.5 * bbox_scale * base_h
		x_lo, x_hi = cx - half_w, cx + half_w
		y_lo, y_hi = cy - half_h, cy + half_h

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
		elif mode == "G2":
			n_free = max(0, n_ctrl - 4)
			add_point_bounds(2 * n_free)  # upper + lower
			# D1, D2 (upper), lambda, mu
			bounds.extend([
				(-3.0 * base_w, 3.0 * base_w), (-3.0 * base_h, 3.0 * base_h),	# D1u
				(-10.0 * base_w, 10.0 * base_w), (-10.0 * base_h, 10.0 * base_h),# D2u
				(0.05, 20.0),   # lambda > 0
				(-100.0, 100.0) # mu
			])
		else:  # G3
			n_free = max(0, n_ctrl - 5)
			add_point_bounds(2 * n_free)  # upper + lower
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

		# Use optimizer selected in combobox (defaults to 'de')
		opt_key = self._optimizer_key
		self.statusBar().showMessage(
			f"Fitting two-segment spline [{opt_key}] ({mode} at LE, maxiter={max_iters}, metric={metric_key})..."
		)
		self._cancel = False
		self._iter_count = 0
		self._set_fitting_ui(True)
		_fit_start_time = time.perf_counter()

		# Initialize error logger for this run
		run_name = getattr(self, 'content_name', None) or getattr(self, 'filename_name', None) or "interactive"
		error_logger = OptimizerErrorLogger(run_name=run_name)

		# Early-stop settings independent of absolute error magnitude
		rel_improve_tol = 1e-6  # relative improvement threshold
		patience = max(50, max_iters // 20)  # generations without significant improvement
		best_val = float("inf")
		no_improve = 0
		self._early_stop_interactive = False

		def iter_callback(xk, convergence):
			# Early cancel
			if self._cancel:
				return True
			
			# Get current evaluation count and history from global tracker
			current_eval = _get_eval_count()
			history = _get_eval_history()
			
			self._iter_count += 1
			
			# Update loss plot with all evaluations
			if history:
				self.loss_x = [h[0] for h in history]
				self.loss_y = [max(h[1], 1e-12) for h in history]
			
			# Get the best (minimum) error so far for status display
			val = history[-1][1] if history else float('inf')
			best_val_so_far = min(h[1] for h in history) if history else float('inf')

			# Log error for this iteration (with evaluation count)
			error_logger.log(self._iter_count, current_eval, val)

			# Magnitude-independent plateau detection (relative improvement with patience)
			nonlocal best_val, no_improve
			if math.isfinite(best_val_so_far):
				rel_prev = abs(best_val) if math.isfinite(best_val) and abs(best_val) > 0 else None
				improved = False
				if rel_prev is None or best_val_so_far < best_val:
					# Evaluate relative improvement only if we had a previous finite best
					if rel_prev is not None:
						rel_improve = (best_val - best_val_so_far) / rel_prev
						improved = rel_improve > rel_improve_tol
					# Update best regardless
					best_val = best_val_so_far
					no_improve = 0 if improved else 0  # reset on any new best
				else:
					# No new best; consider as no significant improvement
					no_improve += 1
				# Trigger early stop on prolonged plateau
				if no_improve >= patience:
					self._early_stop_interactive = True
					return True

			# Throttle UI updates to reduce overhead
			live_on = True
			try:
				live_on = self.check_live.isChecked()
			except Exception:
				pass
			
			should_update = live_on and True # (self._iter_count % 3 == 0)

			if should_update and self.loss_curve is not None:
				self.loss_curve.setData(self.loss_x, self.loss_y)
				# Nicely format small/large errors as mantissa*10^exp
				err_str = _format_error(best_val_so_far)
				elapsed = time.perf_counter() - _fit_start_time
				self.statusBar().showMessage(
					f"Fitting [{opt_key}]... t={_format_duration(elapsed)} | Evals {current_eval} | Best ~ {err_str}"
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

		try:
			res = run_optimizer(
				opt_key,
				_objective_two_splines,
				bounds,
				args=(
					up_coords,
					lo_coords,
					t_up,
					t_lo,
					degree,
					n_ctrl,
					mode,
					metric_key,
					reg_weights,  # NEW
				),
				iter_callback=iter_callback,
				options={
					"maxiter": max_iters,
					"seed": (None if seed_val < 0 else seed_val),
					"workers": 1,
					"updating": "deferred",
					"polish": False,
					"tol": 0,
				},
			)
			elapsed_total = time.perf_counter() - _fit_start_time
			best_x = res.x if res and res.x is not None else None
			best_f = float(res.fun) if res and math.isfinite(res.fun) else None
			n_iter = int(res.nit if res else self._iter_count)
			# Build final curves from result (if available)
			if best_x is not None:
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

					# Plot final smooth curves
					def _plot_final(which, curve, color=(255, 165, 0)):
						# Match live preview sampling for identical look
						ts = np.linspace(0.0, 1.0, 1000)
						sx, sy = curve.evaluate_vector(ts)
						# Orange spline curve, same as live preview
						pen = pg.mkPen(color=color, width=2)
						setattr(self, f"spline_curve_item_{which}", self.plot.plot(sx, sy, pen=pen))
						# Grey dashed control polygon with small circle symbols, same as live preview
						cxv = [p[0] for p in curve.ctrlpts]; cyv = [p[1] for p in curve.ctrlpts]
						cpen = pg.mkPen(color=(160, 160, 160), width=1, style=Qt.PenStyle.DashLine)
						setattr(self, f"control_points_item_{which}", self.plot.plot(cxv, cyv, pen=cpen, symbol='o', symbolSize=5, symbolBrush=(160,160,160), symbolPen=None))

					_plot_final("upper", curve_u)
					_plot_final("lower", curve_l)

					# update curvature comb if enabled
					self._last_live_curve_upper = curve_u
					self._last_live_curve_lower = curve_l
					self._refresh_curvature_comb()

					# Store for saving
					self.final_ctrl_upper = ctrl_u
					self.final_ctrl_lower = ctrl_l
					self.final_degree = degree
					if hasattr(self, "save_btn"):
						self.save_btn.setEnabled(True)
					if hasattr(self, "save_spline_btn"):
						self.save_spline_btn.setEnabled(True)
				except Exception:
					pass

			# Compose completion message with timer
			final_eval_count = _get_eval_count()
			if self._cancel:
				msg = f"Cancelled after {final_eval_count} evals, elapsed { _format_duration(elapsed_total) }"
			elif getattr(self, "_early_stop_interactive", False):
				msg = f"Early stop (plateau) after {final_eval_count} evals, elapsed { _format_duration(elapsed_total) } | Final error ~ { _format_error(best_f) if best_f is not None else 'n/a' }"
			else:
				err_str = (_format_error(best_f) if best_f is not None else "n/a")
				msg = f"Done in { _format_duration(elapsed_total) } | Evals {final_eval_count} | Final error ~ {err_str}"
			self.statusBar().showMessage(msg)

			# Save optimizer error log
			extra_info = f"mode={mode}, degree={degree}, n_ctrl={n_ctrl}, metric={metric_key}"
			log_path = error_logger.save(optimizer_key=opt_key, extra_info=extra_info)
			if log_path:
				print(f"Optimizer log saved: {log_path}")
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

	def _save_spline(self):
		# Require a successful fit
		if not self.final_ctrl_upper or not self.final_ctrl_lower or self.final_degree is None:
			self.statusBar().showMessage("No fitted spline to save. Fit first.")
			return

		# Build default filename using original filename base and degree in extension
		base_name = self.filename_name or self.content_name or "airfoil"
		header_name = self.content_name or self.filename_name or base_name
		default_path = os.path.join(QDir.homePath(), f"{base_name}.deg{int(self.final_degree)}.spline.dat")

		# File dialog
		save_path, _ = QFileDialog.getSaveFileName(
			self,
			"Save Spline Control Points",
			default_path,
			"Spline Data (*.spline.dat)"
		)
		if not save_path:
			self.statusBar().showMessage("Save cancelled.")
			return

		try:
			export_spline_data(
				save_path,
				self.final_degree,
				self.final_ctrl_upper,
				self.final_ctrl_lower,
				name=header_name,
				precision=8,
			)
			self.statusBar().showMessage(f"Saved spline data to: {save_path}")
		except Exception as e:
			self.statusBar().showMessage(f"Failed to save spline: {e}")

	def _select_source_dir(self):
		path = QFileDialog.getExistingDirectory(self, "Select source directory", QDir.homePath())
		if path:
			self.batch_src_dir = path
			self.src_label.setText(path)
			self.statusBar().showMessage(f"Source set: {path}")

	def _select_target_dir(self):
		path = QFileDialog.getExistingDirectory(self, "Select target directory", QDir.homePath())
		if path:
			self.batch_dst_dir = path
			self.dst_label.setText(path)
			self.statusBar().showMessage(f"Target set: {path}")

	def _batch_convert(self):
		# Validate directories
		src = getattr(self, "batch_src_dir", "") or ""
		dst = getattr(self, "batch_dst_dir", "") or ""
		if not src or not os.path.isdir(src):
			self.statusBar().showMessage("Set a valid source directory.")
			return
		if not dst or not os.path.isdir(dst):
			self.statusBar().showMessage("Set a valid target directory.")
			return

		# Validate settings
		degree = int(self.spin_degree.value())
		n_ctrl = int(self.spin_ctrl.value())
		mode = self.combo_cont.currentData() or "G1"
		if mode == "G0":
			min_deg, min_ctrl = 1, max(degree + 1, 2)
		elif mode == "G1":
			min_deg, min_ctrl = 1, max(degree + 1, 3)
		elif mode == "G2":
			min_deg, min_ctrl = 2, max(degree + 1, 4)
		else:
			min_deg, min_ctrl = 3, max(degree + 1, 5)
		if degree < min_deg or n_ctrl < min_ctrl:
			self.statusBar().showMessage(f"{mode} requires degree >= {min_deg} and control points >= {min_ctrl}.")
			return

		# Optimizer settings
		seed_val = int(self.spin_seed.value()) if hasattr(self, "spin_seed") else -1
		max_iters = int(self.spin_maxiter.value()) if hasattr(self, "spin_maxiter") else 10000
		reg_weights = self._get_reg_weights()
		opt_key = self._optimizer_key
		if hasattr(self, 'combo_err'):
			self._error_metric_key = self.combo_err.currentData() or 'avg_point'
		metric_key = self._error_metric_key

		# Gather source files
		files = [f for f in sorted(os.listdir(src)) if f.lower().endswith('.dat') and '.spline.' not in f.lower()]
		if not files:
			self.statusBar().showMessage("No .dat files found in source.")
			return

		# Per-file logging (one log per airfoil). current_log_path updated each iteration.
		current_log_path = None
		def log(msg: str):
			if not current_log_path:
				return
			try:
				with open(current_log_path, 'a', encoding='utf-8') as lf:
					lf.write(f"[{datetime.now().strftime('%Y-%m-%d %H:%M:%S')}] {msg}\n")
			except Exception:
				pass

		self._cancel = False
		self._set_fitting_ui(True)
		start_all = time.perf_counter()
		done = 0
		failed = 0
		for idx, fname in enumerate(files, 1):
			if self._cancel:
				# user requested cancellation
				break
			fpath = os.path.join(src, fname)
			filename_name = content_name = None  # ensure defined for exception scope
			try:
				filename_name, content_name, coords, max_precision = parse_airfoil_data(fpath)
				if not coords:
					raise RuntimeError("parse failed: empty coordinates")
				_, upper, lower, le_idx = _split_and_center(coords)
				if le_idx < 0 or not upper or not lower:
					raise RuntimeError("split failed: invalid LE or sides")

				base_name = filename_name or content_name or os.path.splitext(fname)[0]
				header_name = content_name or filename_name or base_name
				out_path = os.path.join(dst, f"{base_name}.deg{int(degree)}.spline.dat")

				# Set up per-airfoil log path and write header (overwrite if exists)
				current_log_path = os.path.join(dst, f"{base_name}.deg{int(degree)}.fit.log")
				try:
					with open(current_log_path, 'w', encoding='utf-8') as lf:
						lf.write(f"Airfoil spline fit log\nFile: {fname}\nBase name: {base_name}\n")
				except Exception:
					pass
				log(f"Settings -> degree={degree}, ctrl_pts={n_ctrl}, mode={mode}, optimizer={opt_key}, metric={metric_key}, seed={seed_val}, maxiter={max_iters}")

				if os.path.exists(out_path):
					msg_skip = f"[{idx}/{len(files)}] Skip exists: {out_path}"
					self.statusBar().showMessage(msg_skip)
					log(msg_skip)
					QApplication.processEvents()
					continue

				t_up = self._compute_t_params(upper)
				t_lo = self._compute_t_params(lower)
				log(f"Parsed: filename_name={filename_name}, content_name={content_name}, points={len(coords)}, upper_pts={len(upper)}, lower_pts={len(lower)}")
				log(f"t params: upper_n={len(t_up)}, lower_n={len(t_lo)}")

				min_x = min(p[0] for p in coords); max_x = max(p[0] for p in coords)
				min_y = min(p[1] for p in coords); max_y = max(p[1] for p in coords)
				cx = 0.5 * (min_x + max_x); cy = 0.5 * (min_y + max_y)
				w = max_x - min_x; h = max_y - min_y
				base_w = w if w > 0 else 1.0; base_h = h if h > 0 else 1.0
				bbox_scale = float(self.spin_bbox_scale.value()) if hasattr(self, "spin_bbox_scale") else 3.0
				half_w = 0.5 * bbox_scale * base_w; half_h = 0.5 * bbox_scale * base_h
				x_lo, x_hi = cx - half_w, cx + half_w
				y_lo, y_hi = cy - half_h, cy + half_h
				log(f"bbox: min=({min_x:.6f},{min_y:.6f}), max=({max_x:.6f},{max_y:.6f}), center=({cx:.6f},{cy:.6f}), size=({w:.6f},{h:.6f}), scale={bbox_scale}")

				bounds = []
				def add_point_bounds(n_points):
					for _ in range(n_points):
						bounds.extend([(x_lo, x_hi), (y_lo, y_hi)])

				if mode == "G0":
					n_free = max(0, n_ctrl - 2)
					add_point_bounds(2 * n_free)
				elif mode == "G1":
					n_free = max(0, n_ctrl - 3)
					add_point_bounds(2 * n_free)
					smax = 3.0 * max(base_w, base_h)
					bounds.extend([(-math.pi, math.pi), (0.0, smax), (0.0, smax)])
				elif mode == "G2":
					n_free = max(0, n_ctrl -  4)
					add_point_bounds(2 * n_free)
					bounds.extend([
						(-3.0 * base_w, 3.0 * base_w), (-3.0 * base_h, 3.0 * base_h),
						(-10.0 * base_w, 10.0 * base_w), (-10.0 * base_h, 10.0 * base_h),
						(0.05, 20.0),
						(-100.0, 100.0)
					])
				else:  # G3
					n_free = max(0, n_ctrl - 5)
					add_point_bounds(2 * n_free)
					bounds.extend([
						(-3.0 * base_w, 3.0 * base_w), (-3.0 * base_h, 3.0 * base_h),
						(-10.0 * base_w, 10.0 * base_w), (-10.0 * base_h, 10.0 * base_h),
						(-50.0 * base_w, 50.0 * base_w), (-50.0 * base_h, 50.0 * base_h),
						(0.05, 20.0),
						(-100.0, 100.0),
						(-1000.0, 1000.0)
					])
				log(f"bounds: count={len(bounds)}")

				self.statusBar().showMessage(f"[{idx}/{len(files)}] Fitting {fname} with {opt_key}...")
				log("Optimization start")
				QApplication.processEvents()

				file_start = time.perf_counter()
				self._eval_count = 0
				self._iter_count = 0

				# Initialize error logger for this batch run
				batch_error_logger = OptimizerErrorLogger(run_name=fname)

				# Plateau detection (relative improvement) per file
				rel_improve_tol = 1e-16
				patience = max(50, max_iters // 20)
				best_val = float("inf")
				no_improve = 0
				early_stop_batch = False
		
				def iter_callback(xk, conv):
					if self._cancel:
						log("Cancellation requested during optimization; early stop.")
						return True
					val = _objective_two_splines(xk, upper, lower, t_up, t_lo, degree, n_ctrl, mode, metric_key, reg_weights)
					nonlocal best_val, no_improve, early_stop_batch

					# Increment eval count before logging
					self._eval_count += 1

					# Log error for this iteration (with evaluation count)
					batch_error_logger.log(self._iter_count + 1, self._eval_count, val)

					if math.isfinite(val):
						if not math.isfinite(best_val) or val < best_val:
							best_val = val
							no_improve = 0
						else:
							no_improve += 1
							if no_improve >= patience:
								early_stop_batch = True
								log("Early stop (plateau)")
								return True
					if (self._iter_count % 10) == 0:
						elapsed = time.perf_counter() - file_start
						msg = f"[{idx}/{len(files)}] {fname}: it {self._iter_count} | err ~ {_format_error(val)} | t={_format_duration(elapsed)}"
						self.statusBar().showMessage(msg)
						log(f"progress: iter={self._iter_count}, err={val:.12e}, elapsed={elapsed:.3f}s")
						QApplication.processEvents()
					self._iter_count += 1
					return False

				res = run_optimizer(
					opt_key,
					_objective_two_splines,
					bounds,
					args=(upper, lower, t_up, t_lo, degree, n_ctrl, mode, metric_key),
					iter_callback=iter_callback,
					options={
						"maxiter": max_iters,
						"seed": (None if seed_val < 0 else seed_val),
						"workers": 1,
						"updating": "deferred",
						"polish": False,
						"tol": 0,
					},
				)

				elapsed = time.perf_counter() - file_start
				log(f"Optimization end: nit={getattr(res, 'nit', None)}, fun={getattr(res, 'fun', None)}, elapsed={elapsed:.3f}s")

				# Save optimizer error log for this batch file
				extra_info = f"mode={mode}, degree={degree}, n_ctrl={n_ctrl}, metric={metric_key}"
				batch_log_path = batch_error_logger.save(optimizer_key=opt_key, extra_info=extra_info)
				if batch_log_path:
					log(f"Optimizer log saved: {batch_log_path}")

				if res and isinstance(res.nit, int) and res.nit >= max_iters and not early_stop_batch:
					failed += 1
					msg = f"[{idx}/{len(files)}] Max iterations reached for {fname}; skipping save."
					self.statusBar().showMessage(msg)
					log(msg)
					QApplication.processEvents()
					continue

				best_x = res.x if res and res.x is not None else None
				if best_x is None:
					raise RuntimeError("no solution from optimizer")

				ctrl_u, ctrl_l = _ctrlpts_from_vars(mode, best_x, upper, lower, degree, n_ctrl)
				log(f"solution: ctrl_upper={len(ctrl_u)} pts, ctrl_lower={len(ctrl_l)} pts, degree={degree}")
				export_spline_data(out_path, degree, ctrl_u, ctrl_l, name=header_name, precision=8)
				done += 1
				msg = f"[{idx}/{len(files)}] Saved: {out_path}"
				self.statusBar().showMessage(msg)
				log(msg)
				QApplication.processEvents()
			except Exception as e:
				failed += 1
				self.statusBar().showMessage(f"[{idx}/{len(files)}] Failed: {fname}")
				log(f"ERROR processing {fname}: {e}")
				log(traceback.format_exc())
				QApplication.processEvents()
			finally:
				log("--- END file ---")

		elapsed_all = time.perf_counter() - start_all
		if self._cancel:
			msg = f"Batch cancelled. Done {done}, failed {failed}. Elapsed { _format_duration(elapsed_all) }"
			self.statusBar().showMessage(msg)
		else:
			msg = f"Batch complete. Done {done}, failed {failed}. Elapsed { _format_duration(elapsed_all) }"
			self.statusBar().showMessage(msg)
		self._set_fitting_ui(False)

# --- Fairness regularization helpers (GUI-controlled weights) ---
def _ctrl_polygon_metrics(ctrlpts):
	"""Return normalized control-polygon metrics used for fairness weights."""
	arr = np.asarray(ctrlpts, dtype=float)
	out = {"lenvar": 0.0, "short": 0.0, "bend": 0.0, "end_handle": 0.0}
	if arr.shape[0] < 2:
		return out
	diff = arr[1:] - arr[:-1]
	edge_len = np.hypot(diff[:, 0], diff[:, 1])
	mask = np.isfinite(edge_len)
	if not np.any(mask):
		return out
	edge_len = edge_len[mask]
	mean_len = float(np.mean(edge_len))
	if (not np.isfinite(mean_len)) or mean_len < 1e-12:
		mean_len = 1.0
	coeff_var = float(np.std(edge_len) / mean_len)
	out["lenvar"] = coeff_var * coeff_var
	ratio = edge_len / mean_len
	out["short"] = float(np.mean(np.maximum(0.0, 0.5 - ratio) ** 2))
	if arr.shape[0] >= 3:
		d2 = arr[:-2] - 2.0 * arr[1:-1] + arr[2:]
		mag_sq = np.sum(d2 * d2, axis=1)
		mag_sq = mag_sq[np.isfinite(mag_sq)]
		if mag_sq.size:
			out["bend"] = float(np.mean(mag_sq) / (mean_len * mean_len))
	if edge_len.size:
		front = edge_len[0] / mean_len
		back = edge_len[-1] / mean_len
		out["end_handle"] = float(0.5 * ((front - 1.0) ** 2 + (back - 1.0) ** 2))
	return out

_GAUSS_CACHE = {}

def _gauss_legendre_nodes_weights(order=5):
	order = max(2, int(order))
	cache = _GAUSS_CACHE.get(order)
	if cache is not None:
		return cache
	nodes, weights = np.polynomial.legendre.leggauss(order)
	nodes = nodes.astype(float)
	weights = weights.astype(float)
	_GAUSS_CACHE[order] = (nodes, weights)
	return nodes, weights

def _curve_energy_terms(curve, samples_per_span=5):
	"""Return length-normalized curvature energies for a spline curve."""
	if curve is None:
		return {"length": 0.0, "curv2": 0.0, "grad2": 0.0}
	try:
		kv = np.asarray(curve.knotvector, dtype=float)
		if kv.size < 2 or not np.all(np.isfinite(kv)):
			return {"length": 0.0, "curv2": 0.0, "grad2": 0.0}
		nodes, weights = _gauss_legendre_nodes_weights(max(3, samples_per_span))
		sx = curve._sx
		sy = curve._sy
		d1x_spl = sx.derivative(1)
		d1y_spl = sy.derivative(1)
		degree = int(getattr(curve, "degree", 0))
		d2x_spl = sx.derivative(2) if degree >= 2 else None
		d2y_spl = sy.derivative(2) if degree >= 2 else None
		d3x_spl = sx.derivative(3) if degree >= 3 else None
		d3y_spl = sy.derivative(3) if degree >= 3 else None
		length = 0.0
		curv_int = 0.0
		grad_int = 0.0
		for a, b in zip(kv[:-1], kv[1:]):
			if not (np.isfinite(a) and np.isfinite(b)):
				continue
			if b <= a + 1e-12:
				continue
			half = 0.5 * (b - a)
			mid = 0.5 * (a + b)
			ts = mid + half * nodes
			vx = d1x_spl(ts)
			vy = d1y_spl(ts)
			speed = np.hypot(vx, vy)
			speed = np.where(np.isfinite(speed), speed, 0.0)
			speed = np.maximum(speed, 1e-12)
			weight = weights * half
			length += float(np.sum(weight * speed))
			if d2x_spl is None or d2y_spl is None:
				continue
			ax = d2x_spl(ts)
			ay = d2y_spl(ts)
			cross = vx * ay - vy * ax
			kappa = cross / (speed ** 3)
			curv_int += float(np.sum(weight * (kappa * kappa) * speed))
			if d3x_spl is None or d3y_spl is None:
				continue
			jx = d3x_spl(ts)
			jy = d3y_spl(ts)
			cross_prime = vx * jy - vy * jx
			dot = vx * ax + vy * ay
			num = cross_prime * (speed ** 2) - 3.0 * cross * dot
			dkds = num / (speed ** 6)
			grad_int += float(np.sum(weight * (dkds * dkds) * speed))
		length = float(length)
		if length <= 1e-12 or not math.isfinite(length):
			return {"length": 0.0, "curv2": 0.0, "grad2": 0.0}
		curv2 = float(curv_int / length) if curv_int > 0.0 else 0.0
		grad2 = float(grad_int / length) if grad_int > 0.0 else 0.0
		return {"length": length, "curv2": curv2, "grad2": grad2}
	except Exception:
		return {"length": 0.0, "curv2": 0.0, "grad2": 0.0}

def _fairness_regularizer(ctrl_u, ctrl_l, curve_u, curve_l, weights_tuple):
	"""Combine fairness terms with GUI weights."""
	if not weights_tuple:
		return 0.0
	w_lenvar, w_bend, w_short, w_tangent, w_curv, w_grad = [float(x) for x in weights_tuple]
	if (w_lenvar + w_bend + w_short + w_tangent + w_curv + w_grad) <= 0.0:
		return 0.0
	metrics_u = _ctrl_polygon_metrics(ctrl_u)
	metrics_l = _ctrl_polygon_metrics(ctrl_l)
	energy_u = _curve_energy_terms(curve_u)
	energy_l = _curve_energy_terms(curve_l)
	lengths = [energy_u.get("length", 0.0), energy_l.get("length", 0.0)]
	valid_lengths = [v for v in lengths if v > 1e-12 and math.isfinite(v)]
	length_scale = float(np.mean(valid_lengths)) if valid_lengths else 0.0
	combined = ctrl_u + ctrl_l
	bbox_scale = 0.0
	if combined:
		arr = np.asarray(combined, dtype=float)
		if arr.size >= 2 and np.all(np.isfinite(arr)):
			xspan = float(np.max(arr[:, 0]) - np.min(arr[:, 0]))
			yspan = float(np.max(arr[:, 1]) - np.min(arr[:, 1]))
			bbox_scale = max(xspan, yspan)
	scale = max(length_scale, bbox_scale, 1e-6)
	lenvar = 0.5 * (metrics_u["lenvar"] + metrics_l["lenvar"])
	bend = 0.5 * (metrics_u["bend"] + metrics_l["bend"])
	short = 0.5 * (metrics_u["short"] + metrics_l["short"])
	tangent = 0.5 * (metrics_u["end_handle"] + metrics_l["end_handle"])
	curv = 0.5 * (energy_u.get("curv2", 0.0) + energy_l.get("curv2", 0.0)) * (scale * scale)
	grad = 0.5 * (energy_u.get("grad2", 0.0) + energy_l.get("grad2", 0.0)) * (scale ** 4)
	terms = [lenvar, bend, short, tangent, curv, grad]
	for i, val in enumerate(terms):
		if not math.isfinite(val) or val < 0.0:
			terms[i] = 0.0
	lenvar, bend, short, tangent, curv, grad = terms
	reg = 0.0
	reg += w_lenvar * lenvar
	reg += w_bend * bend
	reg += w_short * short
	reg += w_tangent * tangent
	reg += w_curv * curv
	reg += w_grad * grad
	return float(reg)

if __name__ == "__main__":
	# Optional CLI override for bbox scale: --bbox-scale <float> or --bbox-scale=<float>
	_bbox_override = None
	try:
		_args = sys.argv[1:]
		for i, tok in enumerate(_args):
			if tok == "--bbox-scale" and i + 1 < len(_args):
				try:
					_bbox_override = float(_args[i + 1])
				except Exception:
					pass
			elif tok.startswith("--bbox-scale="):
				try:
					_bbox_override = float(tok.split("=", 1)[1])
				except Exception:
					pass
	except Exception:
		pass

	app = QApplication(sys.argv)
	win = MainWindow()
	try:
		if _bbox_override is not None and hasattr(win, "spin_bbox_scale"):
			win.spin_bbox_scale.setValue(float(_bbox_override))
	except Exception:
		pass
	win.resize(1000, 600)
	win.show()
	sys.exit(app.exec())
