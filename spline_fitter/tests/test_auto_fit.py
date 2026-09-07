"""Regression tests for regularized VarPro and automatic model selection."""
from dataclasses import replace
import json
import numpy as np
import pytest
from scipy.interpolate import BSpline

from spline_fitter.optimization.models import (
    AirfoilData, SplineConfig, OptimizationConfig, ContinuityMode, OptimizerType, FairnessWeights,
)
from spline_fitter.optimization.optimizers.gn_varpro import VarProProblem, GNVarProOptimizer, GNVarProConfig
from spline_fitter.optimization.model_selection import (
    AutoFitConfig, SelectionCancelled, _fold_indices, _squared_distances, select_gn_varpro_settings,
)
from spline_fitter.spline.spline import create_open_uniform_knots


def small_airfoil(noise=0.0):
    t = np.linspace(0, np.pi, 19)
    upper = np.column_stack(((1 + np.cos(t)) / 2, 0.09 * np.sin(t)))
    lower = np.column_stack(((1 - np.cos(t)) / 2, -0.06 * np.sin(t)))
    rng = np.random.default_rng(82)
    for sec in [upper, lower]:
        sec[1:-1, 1] += rng.normal(0, noise, len(sec) - 2)
    sections = tuple(tuple(map(tuple, sec)) for sec in [upper, lower])
    return AirfoilData(sections[0] + sections[1][1:], sections, (18,), 2)


@pytest.mark.parametrize("weight", [0.0, 0.03])
@pytest.mark.parametrize("continuity", list(ContinuityMode))
def test_regularized_reduced_jacobian_and_constraints(weight, continuity):
    airfoil = small_airfoil()
    sections = [np.asarray(s) for s in airfoil.sections]
    knots = create_open_uniform_knots(3, 6)
    problem = VarProProblem(sections, knots, 3, 6, continuity, False,
                            smoothing_weight=weight)
    t = np.tile(np.linspace(0, 1, 19), 2)
    r = problem.compute_residual(t)
    jac = problem.compute_jacobian(t)
    for j in [2, 12, 23, 35]:
        step = np.zeros_like(t)
        step[j] = 1e-6
        numerical = (problem.compute_residual(t + step) - problem.compute_residual(t - step)) / 2e-6
        np.testing.assert_allclose(jac[:, j], numerical, rtol=3e-4, atol=1e-7)
    n, p, _, _ = problem._build_basis_matrices(t)
    data_r = n @ p - np.vstack(sections)
    energy = np.sum(data_r ** 2) + problem.reg * np.sum(p ** 2)
    if weight:
        energy += weight * np.sum(p * (problem._S @ p))
    assert r @ r == pytest.approx(energy, rel=1e-8)
    c, d = problem._build_constraints(sections)
    np.testing.assert_allclose(c @ p, d, atol=1e-8)


def test_folds_hold_each_interior_once_and_preserve_constraints():
    sections = [np.zeros((17, 2)), np.zeros((12, 2))]
    splits = _fold_indices(sections, 3)
    for s, sec in enumerate(sections):
        held = []
        for split in splits:
            train, validation = split[s]
            assert set(train).isdisjoint(validation)
            assert 0 in train and len(sec) - 1 in train
            assert set(train) | set(validation) == set(range(len(sec)))
            held.extend(validation)
        assert sorted(held) == list(range(1, len(sec) - 1))


def test_distance_search_finds_minimum_and_obeys_order_interval():
    cp = np.array([[0, 0], [0.9, 1], [0.1, -1], [1, 0]])
    points = np.array([[0.5, 0.4], [0.1, 0.0]])
    lo, hi = np.array([0., 0.6]), np.array([1., 0.9])
    actual = _squared_distances(points, lo, hi, cp, 3)
    curve = BSpline(create_open_uniform_knots(3, 4), cp, 3)
    expected = [np.min(np.sum((curve(np.linspace(a, b, 20001)) - p) ** 2, axis=1))
                for p, a, b in zip(points, lo, hi)]
    np.testing.assert_allclose(actual, expected, atol=1e-8)


def test_actual_selection_and_engine_refit_ignore_manual_settings():
    from spline_fitter.optimization.engine import run_optimization
    from spline_fitter.project_io import _encode_optimization_config, _decode_optimization_config
    config = SplineConfig(degree=3, num_control_points=15)
    options = OptimizationConfig(optimizer=OptimizerType.GN_VARPRO, auto_select=True,
                                 max_iterations=500, smoothing_weight=123)
    settings = AutoFitConfig(control_point_counts=(4, 6),
                             smoothing_weights=(0.0, 0.001), refinement_rounds=0)
    result = run_optimization(config, options, small_airfoil(0.001), FairnessWeights(), [],
                              auto_fit_config=settings)
    report = result.model_selection
    assert result.success
    assert len(report["candidates"]) == 4
    successful = [c for c in report["candidates"] if c["validation_mse"] is not None]
    assert len(successful) == 4
    assert report["validation_rms"] ** 2 == pytest.approx(min(c["validation_mse"] for c in successful))
    assert report["num_control_points"] in (4, 6)
    assert report["smoothing_weight"] in (0, 0.001)
    assert all(len(cp) == report["num_control_points"] for cp in result.section_control_points)
    assert all(len(p) == 19 for p in result.parameters)  # refitted on ALL points
    assert json.loads(json.dumps(report, allow_nan=False)) == report
    assert _decode_optimization_config(_encode_optimization_config(options)) == options


def test_cancellation_during_inner_fit_stops_search():
    calls = []
    def cancel(message):
        calls.append(message)
        return len(calls) >= 4
    with pytest.raises(SelectionCancelled):
        select_gn_varpro_settings(SplineConfig(degree=3), OptimizationConfig(), small_airfoil(),
                                 AutoFitConfig(control_point_counts=(4,)), cancel)
    assert len(calls) == 4


def test_underconverged_candidates_are_rejected():
    with pytest.raises(ValueError, match="No automatic fitting candidate converged"):
        select_gn_varpro_settings(SplineConfig(degree=3), OptimizationConfig(), small_airfoil(),
                                 AutoFitConfig(control_point_counts=(4,), smoothing_weights=(0.,),
                                               max_nfev=1, refinement_rounds=0))


def test_sparse_input_fails_clearly():
    foil = small_airfoil()
    sections = tuple(tuple(s[:4]) for s in foil.sections)
    with pytest.raises(ValueError, match="finite points per section"):
        select_gn_varpro_settings(SplineConfig(), OptimizationConfig(), replace(foil, sections=sections))


def test_regularization_affects_curve_but_reported_error_is_data_only():
    airfoil = small_airfoil(0.003)
    config = SplineConfig(degree=3, num_control_points=6)
    result = GNVarProOptimizer(GNVarProConfig(smoothing_weight=0.1)).fit(
        config, OptimizationConfig(max_iterations=500), airfoil)
    error = []
    for sec, cp, t in zip(airfoil.sections, result.section_control_points, result.parameters):
        curve = BSpline(create_open_uniform_knots(3, 6), cp, 3)
        error.extend(np.sum((curve(t) - sec) ** 2, axis=1))
    assert result.fun == pytest.approx(np.sqrt(np.mean(error)))


def test_gui_auto_toggle_disables_manual_controls(monkeypatch):
    import os
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PyQt6.QtWidgets import QApplication
    from spline_fitter.gui.ui import SplineFitterWindow
    app = QApplication.instance() or QApplication([])
    window = SplineFitterWindow()
    window._combo_opt.setCurrentIndex(window._combo_opt.findData(OptimizerType.GN_VARPRO))
    assert window._get_optimization_config().auto_select
    assert not window._sweep_ctrl.isEnabled()
    assert not window._sweep_smoothing_weight.isEnabled()
    window._set_fitting_ui(True)
    window._set_fitting_ui(False)
    assert not window._sweep_ctrl.isEnabled()
    window._check_auto_fit.setChecked(False)
    assert window._sweep_ctrl.isEnabled()
    assert window._sweep_smoothing_weight.isEnabled()
    window.deleteLater()
    app.processEvents()


def test_fold_fits_use_training_only_and_scale_lambda(monkeypatch):
    original = GNVarProOptimizer.fit
    captured = []
    def inspect(self, config, options, foil, callback=None):
        captured.append((options, foil))
        return original(self, config, options, foil, callback)
    monkeypatch.setattr(GNVarProOptimizer, "fit", inspect)
    foil = small_airfoil(0.001)
    select_gn_varpro_settings(
        SplineConfig(degree=3), OptimizationConfig(custom_parameters=[np.array([99])]), foil,
        AutoFitConfig(control_point_counts=(6,), smoothing_weights=(0.001,), refinement_rounds=0),
    )
    assert len(captured) == 3
    splits = _fold_indices([np.asarray(s) for s in foil.sections], 3)
    for (options, training), split in zip(captured, splits):
        assert options.custom_parameters is None
        size = sum(len(s) for s in training.sections)
        assert options.smoothing_weight == pytest.approx(0.001 * size / 38)
        for original_sec, trained_sec, (train, held) in zip(foil.sections, training.sections, split):
            np.testing.assert_array_equal(trained_sec, np.asarray(original_sec)[train])
            assert set(trained_sec).isdisjoint(original_sec[i] for i in held)


def test_gui_fits_and_saves_selected_config_and_trace(monkeypatch, tmp_path):
    import os
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PyQt6.QtWidgets import QApplication
    from spline_fitter.gui.ui import SplineFitterWindow
    from spline_fitter.gui import fitting
    from spline_fitter.project_io import save_project, load_project
    app = QApplication.instance() or QApplication([])
    window = SplineFitterWindow()
    original_run = fitting.run_optimization
    def small_search(*args, **kwargs):
        return original_run(*args, **kwargs, auto_fit_config=AutoFitConfig(
            control_point_counts=(4, 6), smoothing_weights=(0., 0.001), refinement_rounds=0))
    monkeypatch.setattr(fitting, "run_optimization", small_search)
    monkeypatch.setattr(fitting.OptimizerErrorLogger, "save", lambda *a, **k: None)
    monkeypatch.setattr(window, "_play_completion_chime", lambda: None)
    window._airfoil = small_airfoil(0.001)
    window._spin_degree.setValue(3)
    window._spin_ctrl.setValue(15)
    window._combo_opt.setCurrentIndex(window._combo_opt.findData(OptimizerType.GN_VARPRO))
    window._slider_live.setValue(2)  # exercise preview with a changed CP count
    window._fitting_controller.on_fit()
    assert window._fit_result is not None
    assert window._fit_result.converged
    report = window._fit_result.model_selection
    assert window._spin_ctrl.value() == report["num_control_points"]
    run = window._project_manager.project.optimization_runs[0]
    assert run.spline_config.num_control_points == report["num_control_points"]
    assert run.optimization_config.smoothing_weight == report["smoothing_weight"]
    assert run.optimization_config.auto_select
    assert "validation RMS=" in window.statusBar().currentMessage()
    assert window._comparison_plot.getAxis("left").labelText == "Validation RMS"
    xs, ys = window._plot_manager._comparison_curve.getData()
    assert list(xs) == [4, 6]
    assert len(ys) == 2
    save_project(window._project_manager.project, str(tmp_path / "automatic.asfproj"))
    restored = load_project(str(tmp_path / "automatic.asfproj"))
    assert restored.optimization_runs[0].result.model_selection == report
    previous = window._fit_result
    def cancelled(*args, **kwargs):
        raise SelectionCancelled("Automatic fitting cancelled; previous fit retained.")
    monkeypatch.setattr(fitting, "run_optimization", cancelled)
    window._fitting_controller.on_fit()
    assert window._fit_result is previous
    assert "previous fit retained" in window.statusBar().currentMessage()
    assert window._comparison_plot.getAxis("left").labelText == "Validation RMS"
    assert not window._is_fitting
    window.deleteLater()
    app.processEvents()
