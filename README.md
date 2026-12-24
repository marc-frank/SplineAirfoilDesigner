<div align="center">

<img alt="SplineAirfoilDesigner" width="120" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/icon.png">

# SplineAirfoilDesigner

Fit airfoil coordinates with smooth B-spline curves using the fewest control points that meet your tolerance, inspect curvature and deviation, and export exact curves to STEP, IGES and DXF.

**[Open in the browser](https://marc-frank.github.io/SplineAirfoilDesigner/)** ·
**[Download](https://github.com/marc-frank/SplineAirfoilDesigner/releases/latest)** ·
**[Python module](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/crates/bspline-varpro-py/README.md)** ·
**[Documentation](#documentation)**

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/fit-dark.png">
  <img alt="NACA 2412 after a tolerance search: the data points, the fitted curve with its curvature comb, the deviation trace under it and the report with its verdict" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/fit-light.png">
</picture>

<p align="center">
  <em>NACA 2412 (81 points per side) after a tolerance search to 1e-5 chords: fitted curve, curvature comb, deviation trace and report verdict.</em>
</p>

## What it does

- **Messy airfoil files handled cleanly** — reads Selig and Lednicer files, previews corrections (duplicate points, repeated outlines, stray or mistyped points) before loading, and preserves original units, position and tilt.
- **Minimal control points for your tolerance** — fits by variable projection with Levenberg-Marquardt (`VarPro LM`) or direct least squares, either to a target tolerance or a fixed control-point count, with uniform or free knots.
- **Controlled junction continuity** — joins sections with G0–G3 or C0–C3 continuity (C3 by default), and with G0 where a junction sits on a sharp corner of the data, such as a sharp nose.
- **Fairness and deviation inspection** — curvature comb, curvature extrema and inflections, and an unrolled deviation and curvature trace linked to the profile and Points table.
- **Multi-airfoil projects, alignment and sweeps** — keeps every fit as a run in a `.splineairfoil` project, opens several projects at once in tabs, aligns all or selected airfoils and runs at any time (original file coordinates, data chord or fitted curve) without altering stored points, runs parameter sweeps and batch fits across airfoils, and compares runs in a filterable table or chart.
- **Exact mixing of airfoils** — combines any number of fitted airfoils sharing a degree and section count by weight on a radar chart into one spline on the union of their knots, stores the mix as an airfoil in the project, and keeps C1–C3 continuity at the junctions (G1–G3 fits in general keep only the junction point).
- **Exact CAD export** — writes B-spline curves (not polylines) to STEP AP214, IGES 5.3 and DXF R2000, per section or merged into one curve.
- **Desktop, browser and Python** — native app for Windows, macOS and Linux, a zero-install WebAssembly browser version, and the `bspline_varpro` Python module.

## Screenshots

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/leading-edge-dark.png">
  <img alt="The same fit zoomed to the leading edge: the curvature comb round the nose and the junction's continuity in the report" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/leading-edge-light.png">
</picture>

<p align="center">
  <em>Leading edge up close: curvature comb around the nose and junction continuity metrics in the report.</em>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/compare-dark.png">
  <img alt="A project of three NACA airfoils, each fitted over a sweep of control points, with the runs compared in the log's Chart view" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/compare-light.png">
</picture>

<p align="center">
  <em>Comparing control-point sweeps across three airfoils in the run log's Chart view.</em>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/mixing-dark.png">
  <img alt="Mixing view: NACA 0012, 4415 and 2412 weighted on a radar chart, the resulting mix over its source outlines with its curvature comb and curvature trace, and the Mixes table below" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/mixing-light.png">
</picture>

<p align="center">
  <em>Mixing NACA 0012, 4415 and 2412 (weights 0.2, 0.3 and 0.5): the resulting spline over its sources, its curvature trace and the project's Mixes table.</em>
</p>

## Get it

| Platform | Download |
| --- | --- |
| **Browser** | [marc-frank.github.io/SplineAirfoilDesigner](https://marc-frank.github.io/SplineAirfoilDesigner/) (Chrome and Edge support local folder access) |
| **Windows** | `.msi` installer or standalone `.exe` (x64, x86, arm64) from [Releases](https://github.com/marc-frank/SplineAirfoilDesigner/releases/latest) |
| **macOS** | Universal `.dmg` (Apple silicon & Intel) from [Releases](https://github.com/marc-frank/SplineAirfoilDesigner/releases/latest) |
| **Linux** | AppImage or `.deb` (x86_64, aarch64) from [Releases](https://github.com/marc-frank/SplineAirfoilDesigner/releases/latest) |

The desktop binaries are unsigned. On Windows, choose **More info → Run anyway** if SmartScreen prompts; on macOS, try to open the app once, then allow it under **System Settings → Privacy & Security → Open Anyway** (on macOS 14 and earlier: **right-click → Open**).

*Upgrading from Airfoil Spline Fitter (≤ 0.2.1):* existing settings carry over automatically, `.msi` and `.deb` packages replace the old installation, and older `.asfproj` files still open directly (new projects save as `.splineairfoil`).

*Upgrading from 0.3:* 0.4 opens projects from all earlier versions (including `.asfproj`) and saves them in format 4, which 0.3 and older cannot open. Keep a copy of any project you still need in 0.3. The default continuity for new settings changed from G3 to C3 so mixes keep junction continuity (existing saved settings keep G3).

## Python

Install the `bspline_varpro` module from a clone of this repository (requires a Rust toolchain):

```bash
pip install ./crates/bspline-varpro-py
```

```python
import bspline_varpro as bv

points = bv.naca("2412")                  # 4- or 5-digit NACA, or from a file:
# name, points, decimals = bv.read_airfoil("naca2412.dat")
fit = bv.fit_airfoil(points)              # the app's tolerance search
print(fit)                                # control points, RMS error, max deviation
fit.export("naca2412.step", scale=100.0, units="mm", merge=True)
```

Full reference: [crates/bspline-varpro-py/README.md](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/crates/bspline-varpro-py/README.md).

## Build from source

```bash
cargo run --release -p spline-airfoil-designer-gui
cargo test --workspace
```

Toolchain setup, ignored tests, packaging and the browser build are covered in [docs/building.md](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/building.md).

## Documentation

- [Guide](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/guide.md) — feature-by-feature walkthrough
- [Building](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/building.md) — toolchain, tests, packages and releases
- [Browser](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/browser.md) — browser version capabilities and limits
- [File formats](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/file-formats.md) — `.spline.dat` and `.splineairfoil` (`.asfproj`)
- [Python API](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/crates/bspline-varpro-py/README.md) — the `bspline_varpro` module
- [Specification](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/spec.md) — numerical rules, constants and behavior
- [Design language](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/design-language.md) — the Logbook interface design

## How it was written

The app was written with AI coding tools (GitHub Copilot, Cursor, Codex and Claude Code); the git history goes back to the first experiments and names the agent and model of each commit where they are recorded. The chart below shows this project's share of what was really paid — each subscription's fee divided over the use made of it in each week, plus usage charges on top of the plans — rather than API list prices.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/cost-dark.png">
  <img alt="Chart of the running total of AI coding tool costs across 1,267 prompts from 28 February 2025 to 24 December 2026, plotting one point per prompt colored by tool and reaching €367 in total (VAT included: Copilot €71, Cursor €39, Codex €14 and Claude Code €243, rounded)" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/cost-light.png">
</picture>

<p align="center">
  <em>Running total of AI tool costs across 1,267 prompts from 28 February 2025 to 24 December 2026 (€367 total, VAT included; per-tool totals rounded): one point per prompt colored by tool, with the horizontal axis counting prompts so months with many prompts are wider.</em>
</p>

## License

[GPL-3.0-or-later](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/LICENSE). You may use the app for any work, commercial work included: the airfoils you design and the files you export are yours. Anyone who redistributes the app, modified or unmodified, must do so under the same license with source.
