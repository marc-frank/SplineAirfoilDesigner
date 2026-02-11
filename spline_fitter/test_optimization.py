
import time
import numpy as np
from scipy.interpolate import BSpline

def test_bspline_speed():
    degree = 3
    n_ctrl = 50
    n_pts = 300
    knots = np.concatenate([
        np.zeros(degree),
        np.linspace(0, 1, n_ctrl - degree + 1),
        np.ones(degree)
    ])
    t = np.linspace(0, 1, n_pts)
    
    # Method 1: Loop (current implementation)
    start = time.time()
    dN_loop = np.zeros((n_pts, n_ctrl))
    for j in range(n_ctrl):
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = BSpline(knots, coeffs, degree, extrapolate=False)
        basis_deriv = basis.derivative(nu=1)
        dN_loop[:, j] = basis_deriv(t)
    end = time.time()
    print(f"Loop method: {end - start:.6f}s")
    
    # Method 2: Vectorized
    start = time.time()
    c = np.eye(n_ctrl)
    global_basis = BSpline(knots, c, degree, extrapolate=False)
    global_deriv = global_basis.derivative(nu=1)
    dN_vec = global_deriv(t)
    end = time.time()
    print(f"Vectorized method: {end - start:.6f}s")
    
    # Check correctness
    # NaN replacement for equality check (BSpline extrapolate=False can yield NaNs)
    dN_loop = np.nan_to_num(dN_loop)
    dN_vec = np.nan_to_num(dN_vec)
    
    if np.allclose(dN_loop, dN_vec):
        print("Results match.")
    else:
        print("Results DO NOT match.")
        print(f"Max Diff: {np.max(np.abs(dN_loop - dN_vec))}")

if __name__ == "__main__":
    test_bspline_speed()
