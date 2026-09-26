"""Airfoil helpers: analytic NACA sections for testing and benchmarking."""

from __future__ import annotations

from typing import Tuple

import numpy as np


class NACA4:
    """Analytic NACA 4-digit section with a smooth leading-edge parameterization.

    Each surface is parameterized by ``sigma = sqrt(x)`` in [0, 1], which makes the
    thickness distribution a polynomial and the surfaces analytic at the leading
    edge. ``closed_te`` selects the modified coefficient (-0.1036) for a sharp
    trailing edge; otherwise the original open coefficient (-0.1015) is used.
    """

    def __init__(self, code: str = "0012", closed_te: bool = True):
        if len(code) != 4 or not code.isdigit():
            raise ValueError("NACA 4-digit code must have four digits.")
        self.code = code
        self.m = int(code[0]) / 100.0
        self.p = int(code[1]) / 10.0
        self.t = int(code[2:]) / 100.0
        self.closed_te = closed_te
        self._a4 = -0.1036 if closed_te else -0.1015

    def _thickness(self, sigma: np.ndarray) -> np.ndarray:
        x = sigma * sigma
        return 5 * self.t * (0.2969 * sigma - 0.1260 * x - 0.3516 * x ** 2
                             + 0.2843 * x ** 3 + self._a4 * x ** 4)

    def _camber(self, x: np.ndarray) -> Tuple[np.ndarray, np.ndarray]:
        m, p = self.m, self.p
        if m == 0 or p == 0:
            return np.zeros_like(x), np.zeros_like(x)
        front = x < p
        yc = np.where(front, m / p ** 2 * (2 * p * x - x ** 2),
                      m / (1 - p) ** 2 * ((1 - 2 * p) + 2 * p * x - x ** 2))
        slope = np.where(front, 2 * m / p ** 2 * (p - x), 2 * m / (1 - p) ** 2 * (p - x))
        return yc, slope

    def surface(self, sigma: np.ndarray, upper: bool = True) -> np.ndarray:
        """Points on the upper or lower surface at ``sigma = sqrt(x)``."""
        sigma = np.asarray(sigma, dtype=np.float64)
        x = sigma * sigma
        yt = self._thickness(sigma) * (1.0 if upper else -1.0)
        yc, slope = self._camber(x)
        theta = np.arctan(slope)
        return np.stack([x - yt * np.sin(theta), yc + yt * np.cos(theta)], axis=-1)

    def points(self, n_per_side: int = 81, spacing: str = "cosine") -> np.ndarray:
        """Selig-ordered coordinates: upper TE -> LE -> lower TE (LE point shared)."""
        if spacing == "cosine":
            beta = np.linspace(0.0, np.pi, n_per_side)
            sigma = np.sin(beta / 2)
        elif spacing == "uniform":
            sigma = np.sqrt(np.linspace(0.0, 1.0, n_per_side))
        else:
            raise ValueError("spacing must be 'cosine' or 'uniform'.")
        upper = self.surface(sigma[::-1], upper=True)
        lower = self.surface(sigma[1:], upper=False)
        return np.vstack([upper, lower])

    def leading_edge_curvature(self, upper: bool = True) -> float:
        """Curvature magnitude at the leading edge (x = 0), as the one-sided limit.

        Each surface polynomial continues analytically to negative ``sigma``, so
        central differences there give the exact one-sided limit.
        """
        h = 1e-4
        pts = self.surface(np.array([-h, 0.0, h]), upper=upper)
        d1 = (pts[2] - pts[0]) / (2 * h)
        d2 = (pts[2] - 2 * pts[1] + pts[0]) / h ** 2
        return float(abs(d1[0] * d2[1] - d1[1] * d2[0]) / np.linalg.norm(d1) ** 3)
