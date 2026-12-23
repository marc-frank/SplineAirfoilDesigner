# Building, testing and releasing

How to build the workspace, run its tests, make the packages and publish
the browser version. The app itself is described in the
[README](../README.md) and the [guide](guide.md).

## Building and running

Requires a Rust toolchain (1.95 or later, `rust-version` in
[`Cargo.toml`](../Cargo.toml)).

```bash
cargo run --release -p spline-airfoil-designer-gui
```

The binary is `target/release/SplineAirfoilDesigner` (`SplineAirfoilDesigner.exe` on Windows). Tests:

```bash
cargo test --workspace
```

The free-knot and tolerance-search reference fits take from seconds to
minutes and are ignored by default:

```bash
cargo test --release -p bspline-varpro -- --ignored
```

Projects of your own are imported, saved and opened again by ignored tests
named by environment variables (the files are only read):
`SPLINE_AIRFOIL_DESIGNER_LIBRARY` names a project of format 1 or 2 (also opened and
saved, as a copy, in the window) and `SPLINE_AIRFOIL_DESIGNER_AG25` one whose runs
used retired optimizers; `SPLINE_AIRFOIL_DESIGNER_AIRFOILS` names a folder of `.dat`
files for the zoom to every mistake in them. Give absolute paths: cargo
runs a test in the folder of its crate, where a relative one is looked for.

```bash
SPLINE_AIRFOIL_DESIGNER_LIBRARY="$PWD/library.asfproj" cargo test --release -p spline-airfoil-designer -p spline-airfoil-designer-gui -- --ignored real_project --nocapture
```

Building the workspace needs Python 3.9 or later installed, for the Python
module's crate.

The window's tests drive the real window headlessly
(`crates/spline-airfoil-designer-gui/src/ui_tests.rs`, egui_kittest). A
test window reads and writes files in one go, where the app spreads long
file work over its frames behind a progress bar (the tests of the bar set
a time of their own), so a busy computer does not put the bar in place of
what a test waits for. It plays no sound: the chimes it asks for are kept
for the tests to read. Set
`SPLINE_AIRFOIL_DESIGNER_SHOTS` to a folder (an absolute path too) to save a screenshot of each step; the
ignored test `readme_media` makes the README's pictures and video frames,
and takes a relative folder from the workspace's root
([media/README.md](media/README.md)). The Python module's tests are run
with pytest ([its README](../crates/bspline-varpro-py/README.md)).

What the page's scripts do (`web/fs.js`, `web/sw.js`) is tested by
`cargo test -p spline-airfoil-designer-gui --test page`, which runs them
with [Node](https://nodejs.org) and nothing where there is none.

The browser build is checked with

```bash
cargo check -p spline-airfoil-designer-gui --target wasm32-unknown-unknown
```

The Tests workflow ([`.github/workflows/tests.yml`](../.github/workflows/tests.yml))
runs on every push and pull request: `cargo test --workspace` on Windows,
the same without the window's crate on Linux and macOS, the check of the
browser build (the window and the worker), and the Python module, built
with maturin and tested with pytest. The release workflow runs it too.

## Workspace

| Crate | Purpose |
|---|---|
| [`bspline-varpro`](../crates/bspline-varpro) | The fitting library: knots and basis, variable projection, Levenberg-Marquardt, tolerance search, free knots, diagnostics, airfoil helpers, STEP/IGES/DXF export. No GUI. |
| [`spline-airfoil-designer`](../crates/spline-airfoil-designer) | The application core: airfoil and spline files, section splitting, fit settings, the VarPro and Direct LSQ adapters, the fit report, project files, spline file naming, optimizer logs, the runs table (the log's columns) and its Parquet export. |
| [`spline-airfoil-designer-gui`](../crates/spline-airfoil-designer-gui) | The desktop application (egui): sidebar, plots, run log, dialogs. |
| [`bspline-varpro-py`](../crates/bspline-varpro-py) | The Python module `bspline_varpro` (PyO3): reading, fitting, measuring and exporting from scripts and notebooks. |
| [`spline-airfoil-designer-worker`](../crates/spline-airfoil-designer-worker) | The browser version's web worker, which runs its fits off the page's thread. |

## Packages and releases

The release workflow ([`.github/workflows/release.yml`](../.github/workflows/release.yml))
builds every package when the `release` branch is pushed and, once the
tests have passed, attaches them to a draft GitHub release:

| Platform | Files, each `SplineAirfoilDesigner-<version>-<system>-<arch>` |
| --- | --- |
| Windows x64, x86, arm64 | `.msi` installer and `.exe` that runs as it is |
| macOS (universal) | `.dmg` (ad-hoc signed: allowed once under System Settings > Privacy & Security > Open Anyway after a first try, on macOS 14 and earlier with right-click > Open) |
| Linux x86_64, aarch64 | AppImage and `.deb` |

Twelve files with the checksums; the browser version is not one of them (it
is published on GitHub Pages, see below).

The version is `version` under `[workspace.package]` in
[`Cargo.toml`](../Cargo.toml): the app shows it, and the files and the
release are named after it. One with a suffix (`2.1.0-rc.1`) makes a
pre-release, which the app offers nobody as an update and the browser
version does not take.

Each package can also be built locally with its script in
[`packaging/`](../packaging), for example
`powershell -File packaging/windows/package.ps1 -Arch x64` (needs WiX 5) or
`packaging/linux/package.sh`; the files land in `dist/release/`.

## The browser version

The same app runs in the browser: [Trunk](https://trunkrs.dev) builds it to
WebAssembly (`cd crates/spline-airfoil-designer-gui && trunk serve` for a local copy),
and the Pages workflow ([`.github/workflows/pages.yml`](../.github/workflows/pages.yml))
publishes it on GitHub Pages with every release that is no pre-release: after
the release workflow has built a push to `release`, from that commit (once
Settings > Pages > Source is set to GitHub Actions). Started by hand (Actions >
Pages > Run workflow) it publishes the branch chosen, whatever its version. What the browser version can and cannot do is in [browser.md](browser.md).
