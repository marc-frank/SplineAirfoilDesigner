import sys
import math
from typing import List, Tuple, Optional

from airfoil_parser import parse_airfoil_data


Point = Tuple[float, float]


def chord_length_parameterization(coords: List[Point]) -> List[float]:
    if not coords:
        return []
    t = [0.0]
    for i in range(1, len(coords)):
        dx = coords[i][0] - coords[i - 1][0]
        dy = coords[i][1] - coords[i - 1][1]
        t.append(t[-1] + math.hypot(dx, dy))
    # Normalize to [0, 1] to keep numbers well-scaled
    if t[-1] > 0:
        t = [ti / t[-1] for ti in t]
    return t


def _solve_tridiagonal(a: List[float], b: List[float], c: List[float], d: List[float]) -> List[float]:
    """
    Thomas algorithm for tridiagonal systems.
    a: sub-diagonal (len n-1), b: main diagonal (len n), c: super-diagonal (len n-1), d: RHS (len n)
    Returns the solution x (len n).
    """
    n = len(b)
    cp = [0.0] * (n - 1)
    dp = [0.0] * n

    # Forward sweep
    denom = b[0]
    if abs(denom) < 1e-14:
        raise ZeroDivisionError("Singular tridiagonal system")
    cp[0] = c[0] / denom
    dp[0] = d[0] / denom
    for i in range(1, n - 1):
        denom = b[i] - a[i - 1] * cp[i - 1]
        if abs(denom) < 1e-14:
            raise ZeroDivisionError("Singular tridiagonal system")
        cp[i] = c[i] / denom
        dp[i] = (d[i] - a[i - 1] * dp[i - 1]) / denom
    denom = b[n - 1] - a[n - 2] * cp[n - 2]
    if abs(denom) < 1e-14:
        raise ZeroDivisionError("Singular tridiagonal system")
    dp[n - 1] = (d[n - 1] - a[n - 2] * dp[n - 2]) / denom

    # Back substitution
    x = [0.0] * n
    x[n - 1] = dp[n - 1]
    for i in range(n - 2, -1, -1):
        x[i] = dp[i] - cp[i] * x[i + 1]
    return x


def compute_natural_cubic_second_derivatives(t: List[float], y: List[float]) -> List[float]:
    """
    Natural cubic spline second derivatives at knots for 1D data.
    """
    n = len(y)
    if n < 3:
        return [0.0] * n

    h = [t[i + 1] - t[i] for i in range(n - 1)]
    # Build tridiagonal system for interior points 1..n-2
    a = []
    b = []
    c = []
    d = []
    for i in range(1, n - 1):
        him1 = h[i - 1]
        hi = h[i]
        a.append(him1)
        b.append(2.0 * (him1 + hi))
        c.append(hi)
        d.append(6.0 * ((y[i + 1] - y[i]) / hi - (y[i] - y[i - 1]) / him1))

    # Solve for interior second derivatives
    M_interior = _solve_tridiagonal(a, b, c, d)

    M = [0.0] * n
    for i in range(1, n - 1):
        M[i] = M_interior[i - 1]
    return M


def _find_segment(t: List[float], tq: float) -> int:
    # Binary search for right segment index i with t[i] <= tq <= t[i+1]
    lo, hi = 0, len(t) - 2
    while lo <= hi:
        mid = (lo + hi) // 2
        if t[mid] <= tq <= t[mid + 1]:
            return mid
        if tq < t[mid]:
            hi = mid - 1
        else:
            lo = mid + 1
    return max(0, min(len(t) - 2, lo))


def eval_natural_cubic_spline(t: List[float], y: List[float], M: List[float], tq: float) -> float:
    tq = max(t[0], min(t[-1], tq))
    i = _find_segment(t, tq)
    h = t[i + 1] - t[i]
    if h <= 0:
        return y[i]
    s1 = t[i + 1] - tq
    s2 = tq - t[i]
    term1 = (M[i] * s1**3 + M[i + 1] * s2**3) / (6.0 * h)
    term2 = (y[i] - (M[i] * h * h) / 6.0) * (s1 / h)
    term3 = (y[i + 1] - (M[i + 1] * h * h) / 6.0) * (s2 / h)
    return term1 + term2 + term3


def sample_parametric_spline(coords: List[Point], n_samples: int = 200) -> List[Point]:
    if not coords:
        return []
    if len(coords) == 1:
        return coords * n_samples
    t = chord_length_parameterization(coords)
    x = [p[0] for p in coords]
    y = [p[1] for p in coords]
    Mx = compute_natural_cubic_second_derivatives(t, x)
    My = compute_natural_cubic_second_derivatives(t, y)

    samples: List[Point] = []
    t0, t1 = t[0], t[-1]
    if n_samples <= 1:
        n_samples = 2
    dt = (t1 - t0) / (n_samples - 1)
    for k in range(n_samples):
        tq = t0 + k * dt
        sx = eval_natural_cubic_spline(t, x, Mx, tq)
        sy = eval_natural_cubic_spline(t, y, My, tq)
        samples.append((sx, sy))
    return samples


def fit_airfoil_spline(filepath: str, n_samples: int = 200) -> Tuple[Optional[str], Optional[str], List[Point], int]:
    """
    Uses the parser to load and normalize the airfoil, then returns sampled spline points.
    Returns (filename_name, content_name, spline_points, max_precision)
    """
    filename_name, content_name, coords, max_precision = parse_airfoil_data(filepath)
    if not coords:
        return None, None, [], 0
    samples = sample_parametric_spline(coords, n_samples=n_samples)
    return filename_name, content_name, samples, max_precision


def _fmt_number(val: float, precision: int) -> str:
    precision = max(6, precision)
    return f"{val:.{precision}f}"


def main(argv: List[str]) -> int:
    if len(argv) < 2:
        print("Usage: python spline_fit.py <airfoil_file> [n_samples]")
        return 1
    path = argv[1]
    try:
        n_samples = int(argv[2]) if len(argv) > 2 else 200
    except ValueError:
        print("n_samples must be an integer")
        return 1

    fname, cname, samples, prec = fit_airfoil_spline(path, n_samples=n_samples)
    if not samples:
        print("Failed to parse or fit spline for the provided file.")
        return 2

    if fname:
        print(f"# Airfoil file: {fname}")
    if cname:
        print(f"# Airfoil name (content): {cname}")
    print(f"# Samples: {len(samples)}")
    print("# Columns: x y")
    for x, y in samples:
        print(f"{_fmt_number(x, prec)} {_fmt_number(y, prec)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
