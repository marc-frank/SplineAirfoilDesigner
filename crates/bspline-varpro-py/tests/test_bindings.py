"""The Python module: `maturin develop` in crates/bspline-varpro-py, then pytest."""
import _thread
import json
import math
import signal
import threading
import warnings
from datetime import datetime, timedelta, timezone
from pathlib import Path

import pytest

import bspline_varpro as bv


@pytest.fixture(scope="module")
def naca2412():
    return [(round(x, 6), round(y, 6)) for x, y in bv.naca4("2412", 81)]


def test_a_mean_line_has_no_leading_edge():
    line = [(1 - i / 40, 0.2 * (i / 40) * (1 - i / 40)) for i in range(41)]
    fit = bv.fit([line[:21], line[20:]], 8)
    points = [tuple(p) for p in fit.resample(50)]
    assert len(points) == 99 and len(set(points)) == 99
    measured = fit.measure()
    assert "leading_edge_radius" not in measured and "max_thickness" not in measured


def test_naca_points_in_selig_order(naca2412):
    assert len(naca2412) == 161
    assert naca2412[0] == pytest.approx((1.0, 0.0), abs=1e-9)
    assert naca2412[80] == pytest.approx((0.0, 0.0), abs=1e-9)


def test_fit_airfoil_meets_the_tolerance_as_the_app_does(naca2412):
    fit = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    assert fit.success and fit.message.startswith("Within tolerance")
    assert fit.max_deviation <= 1e-5
    assert fit.measure(naca2412)["max_deviation"] == pytest.approx(fit.max_deviation)
    assert len(fit.control_points) == 2 and fit.degree == 5
    assert fit.num_control_points[0] == fit.num_control_points[1]


def test_fit_airfoil_reports_a_tolerance_it_misses_as_the_app_does(naca2412):
    # The default smoothing (5e-12, kept for tolerance runs by the owner's
    # decision) pulls the curve by the same weight at every count, so on
    # these points, rounded to six decimals, no count keeps every point
    # within the rounding's tolerance: the search ends on its closest fit
    # and says so, as the application's does.
    tolerance = bv.default_tolerance(naca2412, 6, per_chord=True)
    fit = bv.fit_airfoil(naca2412, tolerance, decimals=6)
    assert not fit.success and fit.message.startswith("Tolerance not reached")
    assert tolerance < fit.max_deviation < 1.1 * tolerance
    assert fit.measure(naca2412)["max_deviation"] == pytest.approx(fit.max_deviation)


def test_fit_airfoil_searches_bezier_curves_by_degree(naca2412):
    fit = bv.fit_airfoil(naca2412, 1e-4, degree=5, decimals=6, bezier=True)
    assert fit.success and fit.max_deviation <= 1e-4
    assert fit.degree > 5
    assert fit.num_control_points == [fit.degree + 1] * 2
    # A single span: the knots are the ends alone.
    assert all(len(k) == 2 * (fit.degree + 1) for k in fit.knots)
    # From above it ends on the same degree.
    again = bv.fit_airfoil(naca2412, 1e-4, degree=fit.degree + 4, decimals=6, bezier=True)
    assert again.degree == fit.degree


def test_measure_reports_thickness_camber_and_junctions(naca2412):
    fit = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    m = fit.measure()
    assert m["max_thickness"] == pytest.approx(0.12, abs=1e-4)
    # Along the chord from the point farthest from the trailing edge, which
    # on this cambered nose is 0.0016 above the mean line's start: the
    # chord is turned by 0.09 degrees from the x axis, and the camber of
    # NACA 2412 measured from it is 1.907 % at 41.7 % (2 % at 40 % from
    # the x axis).
    assert m["max_camber"] == pytest.approx(0.0191, abs=1e-4)
    assert 0.40 < m["max_camber_x"] < 0.43
    assert len(m["junctions"]) == 1 and m["junctions"][0]["gap"] < 1e-12
    # The size of the curvature and its slope at the junction, at the nose:
    # the curvature there is about 1 / the leading-edge radius.
    nose = m["junctions"][0]
    assert nose["curvature"] == pytest.approx(1 / m["leading_edge_radius"], rel=0.05)
    assert nose["curvature_slope"] >= 0
    assert m["leading_edge_radius"] > 0
    # The inflections the application's report counts; without points no
    # deviation and no worst point.
    assert isinstance(m["inflections"], int) and m["inflections"] >= 0
    assert "worst_point" not in m


def test_measure_gives_the_leading_edge_radius_of_one_section(naca2412):
    # NACA 2412's is 1.1019 * 0.12^2 of its chord.
    m = bv.fit_airfoil(naca2412, 1e-4, sections=1, decimals=6).measure()
    assert m["leading_edge_radius"] == pytest.approx(0.0159, rel=0.1)


def test_measure_gives_the_worst_point_of_the_points(naca2412):
    fit = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    moved = list(naca2412)
    moved[120] = (moved[120][0], moved[120][1] - 0.01)
    m = fit.measure(moved)
    assert m["worst_point"] == 120
    assert m["max_deviation"] == pytest.approx(fit.deviations(moved)[120])


def test_fixed_count_fit_with_continuity_per_junction(naca2412):
    sections = bv.split_sections(naca2412, 4)
    assert len(sections) == 4
    fit = bv.fit(sections, [10, 11, 11, 10], continuity=["G2", "C2", "G2"])
    assert fit.num_control_points == [10, 11, 11, 10]
    assert all(len(k) == n + 6 for k, n in zip(fit.knots, fit.num_control_points))
    assert fit.rms_error < 1e-4


def test_a_fit_starts_from_the_parameters_given_in_either_form(naca2412):
    sections = bv.split_sections(naca2412, 2)
    # Chord-length parameters, where the default is centripetal.
    local = []
    for section in sections:
        lengths = [0.0]
        for a, b in zip(section, section[1:]):
            lengths.append(lengths[-1] + math.dist(a, b))
        local.append([v / lengths[-1] for v in lengths[:-1]] + [1.0])
    # The junction's point is one point of the chain.
    chain = local[0] + [1.0 + v for v in local[1][1:]]
    default = bv.fit(sections, 10, max_nfev=1)
    by_section = bv.fit(sections, 10, max_nfev=1, initial_parameters=local)
    by_chain = bv.fit(sections, 10, max_nfev=1, initial_parameters=chain)
    assert by_section.rms_error == pytest.approx(by_chain.rms_error, rel=1e-9)
    assert by_section.rms_error != pytest.approx(default.rms_error, rel=1e-3)
    assert bv.fit_to_tolerance(sections, 1e-4, initial_parameters=local).success


def test_refine_keeps_the_curve(naca2412):
    fit = bv.fit(bv.split_sections(naca2412, 2), 10, degree=5)
    finer = [sorted(list(k) + [0.05, 0.5, 0.95]) for k in fit.knots]
    refined = fit.refine(finer)
    assert refined.num_control_points == [13, 13]
    assert [list(k) for k in refined.knots] == finer
    u = [i / 200 for i in range(401)]
    assert [v for p in refined.evaluate(u) for v in p] == pytest.approx([v for p in fit.evaluate(u) for v in p], abs=1e-12)
    with pytest.raises(ValueError, match="hold every knot"):
        fit.refine([k[1:] for k in finer])


def test_mix_is_the_weighted_sum_of_the_fits(naca2412):
    naca0012 = [(round(x, 6), round(y, 6)) for x, y in bv.naca4("0012", 81)]
    # Free knots: each fit has its own, so knots are inserted.
    a = bv.fit(bv.split_sections(naca2412, 2), 10, knots="free")
    b = bv.fit(bv.split_sections(naca0012, 2), 9, knots="free")
    m = bv.mix([a, b], [0.25, 0.75], align=True)
    assert m.success and m.message == "Mixed from 2 fits by weight." and math.isnan(m.rms_error)
    assert all(n >= 10 for n in m.num_control_points)
    (pa, _), (pb, _) = a.normalized_and_aligned(), b.normalized_and_aligned()
    u = [i / 100 for i in range(201)]
    expected = [(0.25 * p[0] + 0.75 * q[0], 0.25 * p[1] + 0.75 * q[1]) for p, q in zip(pa.evaluate(u), pb.evaluate(u))]
    assert [v for p in m.evaluate(u) for v in p] == pytest.approx([v for p in expected for v in p], abs=1e-12)
    # Weight 0 adds nothing: the first fit on its own chord, as it is.
    alone = bv.mix([a, b], [1.0, 0.0], align=True)
    assert [list(k) for k in alone.knots] == [list(k) for k in pa.knots]
    # Where they lie, the default: the weighted sum of the fits.
    raw = bv.mix([a, b], [0.5, 0.5])
    expected = [(0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])) for p, q in zip(a.evaluate(u), b.evaluate(u))]
    assert [v for p in raw.evaluate(u) for v in p] == pytest.approx([v for p in expected for v in p], abs=1e-12)
    # Parametric continuity is kept by the mix: equal derivatives.
    c3 = bv.mix([bv.fit(bv.split_sections(p, 2), 10, continuity="C3") for p in (naca2412, naca0012)], [0.3, 0.7])
    assert c3.measure()["junctions"][0]["tangent_angle"] < 1e-10
    # Points listed clockwise: the fit is mixed in Selig order all the same.
    clockwise = bv.fit(bv.split_sections(naca0012[::-1], 2), 9, knots="free")
    turned = bv.mix([a, clockwise], [0.25, 0.75], align=True)
    assert [v for p in turned.evaluate(u) for v in p] == pytest.approx([v for p in m.evaluate(u) for v in p], abs=1e-4)
    with pytest.raises(ValueError, match="add up to 1"):
        bv.mix([a, b], [0.5, 0.6])
    with pytest.raises(ValueError, match="same number of sections"):
        bv.mix([a, bv.fit(bv.split_sections(naca0012, 4), 8)], [0.5, 0.5])


def test_only_fits_of_sections_have_parameters(naca2412):
    sections = bv.split_sections(naca2412, 2)
    fit = bv.fit(sections, 10)
    # One a point, the shared junction point once.
    assert len(fit.parameters) == len(naca2412)
    assert [v for p in fit.evaluate(fit.parameters) for v in p] == pytest.approx([v for p in naca2412 for v in p], abs=1e-3)
    assert len(bv.fit_to_tolerance(sections, 1e-3).parameters) == len(naca2412)
    # The application's fits and mixes have none: not an empty array.
    assert bv.fit_airfoil(naca2412, 1e-4).parameters is None
    assert bv.mix([fit, fit], [0.5, 0.5]).parameters is None


def test_export_writes_every_format(naca2412, tmp_path):
    fit = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    for suffix, marker in ((".step", "B_SPLINE_CURVE_WITH_KNOTS"), (".igs", "126,"), (".dxf", "SPLINE")):
        path = fit.export(tmp_path / f"a{suffix}", scale=100.0, merge=True)
        assert marker in open(path).read()


def test_read_airfoil_keeps_the_file_values(naca2412, tmp_path):
    path = tmp_path / "naca2412.dat"
    path.write_text("NACA 2412\n" + "".join(f"{x:.6f} {y:.6f}\n" for x, y in naca2412))
    name, points, precision = bv.read_airfoil(path)
    # A path as text names the same file.
    assert bv.read_airfoil(str(path))[0] == name
    assert name == "NACA 2412" and precision == 6
    assert len(points) == len(naca2412)
    assert [v for p in points for v in p] == pytest.approx([v for p in naca2412 for v in p])


def test_read_airfoil_says_which_points_it_removes(naca2412, tmp_path):
    lines = ["NACA 2412"] + [f"{x:.6f} {y:.6f}" for x, y in naca2412]
    path = tmp_path / "clean.dat"
    path.write_text("\n".join(lines))
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        clean = bv.read_airfoil(path)
    # Line 42 twice more, and a line of zeros at the end.
    lines[42:42] = [lines[41]] * 2
    path = tmp_path / "mistakes.dat"
    path.write_text("\n".join(lines + ["0 0"]))
    with pytest.warns(UserWarning) as caught:
        read = bv.read_airfoil(path)
    assert [tuple(p) for p in read[1]] == [tuple(p) for p in clean[1]]
    assert len(caught) == 1 and caught[0].filename == __file__
    message = str(caught[0].message)
    assert "mistakes.dat: 3 points removed" in message and "correct=False" in message
    assert "line 43 and 1 more: Written 3 times in a row" in message
    assert "line 165: A stray point after the closing trailing edge" in message
    # As the file has them, when asked: every point, and nothing to say.
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        _, points, precision = bv.read_airfoil(path, correct=False)
    assert len(points) == len(naca2412) + 3 and tuple(points[-1]) == (0.0, 0.0) and precision == 6


def test_read_airfoil_places_the_points_only_when_asked(naca2412, tmp_path):
    # A chord of 250 mm, turned by 0.2 rad about a leading edge at (40, -12),
    # written with three decimals.
    c, s = math.cos(0.2), math.sin(0.2)
    drawn = [(40 + 250 * (c * x - s * y), -12 + 250 * (s * x + c * y)) for x, y in naca2412]
    path = tmp_path / "drawn.dat"
    path.write_text("Drawn\n" + "".join(f"{x:.3f} {y:.3f}\n" for x, y in drawn))
    _, points, precision = bv.read_airfoil(path)
    assert precision == 3 and points[80] == pytest.approx((40.0, -12.0))
    assert points[0] == pytest.approx(drawn[0], abs=1e-3)
    # Turned level about the leading edge, in millimetres.
    _, points, precision = bv.read_airfoil(path, align=True)
    assert precision == 3 and points[80] == pytest.approx((40.0, -12.0))
    assert points[0] == pytest.approx((290.0, -12.0), abs=2e-3)
    # A unit chord from (0, 0) to (1, 0), with the decimals scaled.
    _, points, precision = bv.read_airfoil(path, normalize=True, align=True)
    assert precision == 5 and tuple(points[80]) == (0.0, 0.0)
    assert points[0] == pytest.approx((1.0, 0.0), abs=1e-5)


def test_read_airfoil_keeps_a_percent_file_unless_asked(naca2412, tmp_path):
    # In percent of the chord, with two decimals, level.
    path = tmp_path / "percent.dat"
    path.write_text("Percent\n" + "".join(f"{100 * x:.2f} {100 * y:.2f}\n" for x, y in naca2412))
    _, points, precision = bv.read_airfoil(path)
    assert precision == 2 and tuple(points[0]) == (100.0, 0.0) and tuple(points[80]) == (0.0, 0.0)

    def chord(points):
        te = ((points[0][0] + points[-1][0]) / 2, (points[0][1] + points[-1][1]) / 2)
        return max(points, key=lambda p: math.dist(p, te)), te

    # Align turns it about the leading edge (the point farthest from the
    # trailing edge, above the nose on this camber) until the trailing
    # edge is exactly level with it, in percent still.
    _, aligned, precision = bv.read_airfoil(path, align=True)
    le, te = chord(aligned)
    assert precision == 2 and te[1] == pytest.approx(le[1], abs=1e-12) and te[1] != 0
    assert math.dist(le, te) == pytest.approx(100, abs=0.1)
    # Divided by 100, the leading edge exactly at (0, 0), the chord 1
    # long: the decimals with it.
    _, points, precision = bv.read_airfoil(path, normalize=True)
    le, te = chord(points)
    assert precision == 4 and tuple(le) == (0.0, 0.0) and math.dist(le, te) == pytest.approx(1, abs=1e-12)
    assert points[40] == pytest.approx(naca2412[40], abs=5e-3)
    # With both, from (0, 0) to (1, 0) exactly, tilted and moved or not.
    turn = math.radians(3)
    tilted = [(5 + x * math.cos(turn) - y * math.sin(turn), 2 + x * math.sin(turn) + y * math.cos(turn)) for x, y in naca2412]
    for name, outline in [("Level", naca2412), ("Tilted", tilted)]:
        path.write_text(f"{name}\n" + "".join(f"{100 * x:.2f} {100 * y:.2f}\n" for x, y in outline))
        _, both, precision = bv.read_airfoil(path, normalize=True, align=True)
        le, te = chord(both)
        assert precision == 4 and le == pytest.approx((0, 0), abs=1e-12) and te == pytest.approx((1, 0), abs=1e-12)


def test_fit_airfoil_measures_in_chords_in_any_units(naca2412):
    # The airfoil in millimetres, a chord of 250 moved off the origin: the
    # tolerance, the errors and the place the message names are in chords,
    # so it fits as the airfoil at unit chord does.
    mm = [(30 + 250 * x, -12.5 + 250 * y) for x, y in naca2412]
    unit = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    big = bv.fit_airfoil(mm, 1e-5)
    assert big.success and big.num_control_points == unit.num_control_points
    assert big.max_deviation == pytest.approx(unit.max_deviation, rel=1e-6)
    assert big.rms_error == pytest.approx(unit.rms_error, rel=1e-6)
    assert big.measure(mm)["max_deviation"] == pytest.approx(250 * big.max_deviation, rel=1e-9)
    assert big.measure()["chord"] == pytest.approx(250 * unit.measure()["chord"], rel=1e-6)
    # The default tolerance too: the points' own, in chords.
    default = bv.fit_airfoil(mm)
    assert default.max_deviation < 1e-4
    # default_tolerance gives it in the units of the points, as fit and
    # fit_to_tolerance take it, or per chord, as fit_airfoil takes it.
    tolerance = bv.default_tolerance(mm, per_chord=True)
    assert bv.default_tolerance(mm) == pytest.approx(250 * tolerance, rel=1e-9)
    again = bv.fit_airfoil(mm, tolerance)
    assert again.num_control_points == default.num_control_points
    assert again.max_deviation == default.max_deviation



def test_a_fit_is_normalized_and_aligned_on_its_curves_chord(naca2412):
    # A cambered section in millimetres, turned: its curve's chord runs
    # from its nose on the curve (the point farthest from the midpoint of
    # its ends) to that midpoint. Normalized and aligned on it, the nose is
    # at (0, 0) and the trailing edge at (1, 0); the data go with the same
    # map, and the deviations in chords hold.
    turn = math.radians(4)
    points = [(round(x, 6), round(y, 6)) for x, y in bv.naca4("4415", 41)]
    mm = [(30 + 250 * (x * math.cos(turn) - y * math.sin(turn)), 8 + 250 * (x * math.sin(turn) + y * math.cos(turn))) for x, y in points]
    for fit, per_chord in [(bv.fit_airfoil(mm, 1e-5), True), (bv.fit(bv.split_sections(mm, 2), 12), False)]:
        le, te = fit.chord
        assert math.dist(le, te) == pytest.approx(250, rel=1e-3)
        placed, data = fit.normalized_and_aligned(mm)
        le, te = placed.chord
        assert tuple(le) == pytest.approx((0, 0), abs=1e-12) and tuple(te) == pytest.approx((1, 0), abs=1e-12)
        assert [len(k) for k in placed.knots] == [len(k) for k in fit.knots]
        before, after = fit.measure(mm)["max_deviation"], placed.measure(data)["max_deviation"]
        assert after == pytest.approx(before / 250.12, rel=1e-3) and after * math.dist(*fit.chord) == pytest.approx(before, rel=1e-9)
        if per_chord:
            assert placed.max_deviation == fit.max_deviation
        else:
            assert placed.rms_error == pytest.approx(fit.rms_error / math.dist(*fit.chord), rel=1e-12)
        assert placed.normalized_and_aligned()[1] is None

def wedge(kink=None, step=0.005):
    """Straight sides meeting at a point, with a kink on the lower side."""
    xs = [1.0 - i * step for i in range(round(1 / step) + 1)]
    half = lambda x: 0.1 * min(x, 1 - x) + 0.02 * x
    lower = lambda x: -half(x) - (0.5 * max(x - kink, 0.0) if kink else 0.0)
    return [(x, half(x)) for x in xs] + [(x, lower(x)) for x in reversed(xs[:-1])]


def test_corners_are_read_from_any_points(naca2412):
    assert bv.corners(naca2412) == []
    points = wedge(kink=0.75)
    found = bv.corners(points)
    # The nose and the kink, both clear.
    assert [(i, clear) for i, _, clear in found] == [(200, True), (350, True)]
    assert points[200][0] == pytest.approx(0.0, abs=1e-12) and points[350][0] == pytest.approx(0.75)
    assert found[0][1] > 150 and 20 < found[1][1] < 30
    sections = bv.split_at_corners(points)
    assert [len(s) for s in sections] == [201, 151, 51]
    fit = bv.fit(sections, 8, continuity="G0")
    assert fit.rms_error < 2e-4
    # The same corners with the points turned and scaled.
    turned = [(300 * (0.6 * x - 0.8 * y), 300 * (0.8 * x + 0.6 * y)) for x, y in points]
    assert [i for i, _, _ in bv.corners(turned)] == [200, 350]


def test_fit_airfoil_joins_a_junction_on_a_corner_with_g0():
    points = wedge()
    fit = bv.fit_airfoil(points, 1e-4)
    assert fit.max_deviation <= 1e-4 and len(fit.control_points) == 2
    # The curve turns at the nose as the points do: the junction of two
    # sections sits on that corner.
    turns = [math.degrees(abs(j["tangent_angle"])) for j in fit.measure()["junctions"]]
    assert turns[0] > 150
    # The count alone places the junctions: a kink behind the nose is a
    # corner of the points (corners, split_at_corners) without a junction.
    kinked = wedge(kink=0.75)
    assert [len(s) for s in bv.split_sections(kinked, 2)] == [201, 201]
    assert [len(s) for s in bv.split_sections(kinked, 1)] == [401]


def test_points_that_tie_for_the_nose_meet_between_them():
    # NACA 0012 without its nose point: the two points beside it are as far
    # from the trailing edge as each other. The sections end on one point
    # between them, on the axis, whichever way the points are listed.
    points = [tuple(p) for p in bv.naca4("0012", 81)]
    del points[80]
    upper, lower = bv.split_sections(points, 2)
    assert (len(upper), len(lower)) == (81, 81)
    assert tuple(upper[-1]) == tuple(lower[0])
    x, y = upper[-1]
    assert y == 0.0 and 0.0 < x < points[79][0]
    back = bv.split_sections(points[::-1], 2)
    assert tuple(back[0][-1]) == (x, y)


def test_few_points_get_company_on_their_smoothest_curve():
    line = bv.smoothest_through([(0.0, 0.0), (1.0, 2.0)], 5)
    assert len(line) == 5
    for i, (x, y) in enumerate(line):
        assert (x, y) == pytest.approx((0.25 * i, 0.5 * i))
    assert len(bv.smoothest_through([(0, 0), (1, 1), (3, 0)], 7)) == 7
    # Gaps of the same spacing get a point each: count is a lower bound.
    assert len(bv.smoothest_through([(0, 0), (1, 0), (2, 0)], 6)) == 7


def knot_spacing(fit):
    return min(b - a for k in fit.knots for a, b in zip(k, k[1:]) if b > a)


@pytest.mark.parametrize("fitted", [
    lambda points, **kw: bv.fit(bv.split_sections(points, 2), 12, **kw),
    lambda points, **kw: bv.fit_to_tolerance(bv.split_sections(points, 2), 3e-5, **kw),
    lambda points, **kw: bv.fit_airfoil(points, 3e-5, decimals=6, **kw),
], ids=["fit", "fit_to_tolerance", "fit_airfoil"])
def test_free_knots_keep_the_spacing_asked_for(naca2412, fitted):
    default = fitted(naca2412, knots="free")
    assert 0.0499 < knot_spacing(default) < 0.06
    wide = fitted(naca2412, knots="free", min_knot_gap=0.065)
    assert knot_spacing(wide) > 0.0649
    with pytest.raises(ValueError, match="0.5"):
        fitted(naca2412, knots="free", min_knot_gap=0.6)


def test_fit_airfoil_takes_the_apps_tolerance_metric(naca2412):
    # The RMS deviation within the tolerance, not the largest.
    largest = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    rms = bv.fit_airfoil(naca2412, 1e-5, decimals=6, metric="rms")
    m = rms.measure(naca2412)
    assert rms.success and m["rms_deviation"] <= 1e-5 < m["max_deviation"]
    assert rms.num_control_points[0] < largest.num_control_points[0]
    with pytest.raises(ValueError, match="'max' or 'rms'"):
        bv.fit_airfoil(naca2412, 1e-5, metric="mean")


def test_fit_airfoil_fits_the_junctions_when_asked(naca2412):
    pinned = bv.fit_airfoil(naca2412, 1e-5, decimals=6)
    assert tuple(pinned.control_points[0][-1]) == pytest.approx(naca2412[80], abs=1e-12)
    fitted = bv.fit_airfoil(naca2412, 1e-5, decimals=6, fix_junctions=False)
    assert fitted.success
    assert math.dist(fitted.control_points[0][-1], naca2412[80]) > 1e-9
    assert tuple(fitted.control_points[0][-1]) == tuple(fitted.control_points[1][0])


def test_fit_to_tolerance_keeps_its_limits(naca2412):
    sections = bv.split_sections(naca2412, 2)
    fit = bv.fit_to_tolerance(sections, 1e-4, knots="uniform")
    assert fit.success and fit.max_deviation <= 1e-4
    # A start above the limit begins at the limit, and a search that misses
    # ends on its closest fit and says why.
    fit = bv.fit_to_tolerance(sections, 1e-6, knots="uniform", initial_control_points=15, max_control_points=9)
    assert not fit.success
    assert fit.num_control_points == [9, 9]
    assert "section 1: 10 of at most 9" in fit.message


@pytest.mark.parametrize("fitted", [
    lambda points: bv.fit(bv.split_sections(points, 2), 60, knots="free", smoothing=0.0),
    lambda points: bv.fit_to_tolerance(bv.split_sections(points, 2), 1e-6),
    lambda points: bv.fit_airfoil(points, 1e-9, knots="free"),
], ids=["fit", "fit_to_tolerance", "fit_airfoil"])
def test_an_interrupt_ends_a_fit(naca2412, fitted):
    # Ctrl+C, or a notebook's Interrupt, every 0.2 s while the fit runs. Its
    # handler raises at the second: one that runs only once the fit has
    # ended comes too late for that.
    seen, ended = [], threading.Event()

    def interrupted(signum, frame):
        seen.append(signum)
        if len(seen) == 2:
            raise KeyboardInterrupt

    def press():
        while not ended.wait(0.2):
            _thread.interrupt_main()

    before = signal.signal(signal.SIGINT, interrupted)
    presses = threading.Thread(target=press)
    presses.start()
    try:
        with pytest.raises(KeyboardInterrupt):
            fitted(naca2412)
            ended.set()
    finally:
        ended.set()
        presses.join()
        signal.signal(signal.SIGINT, before)


@pytest.mark.parametrize("call, message", [
    (lambda s: bv.fit_to_tolerance(s, 1e-4, smoothing=-1.0), "Smoothing weight must be finite and nonnegative"),
    (lambda s: bv.fit(s, 3), r"degree \+ 1"),
    (lambda s: bv.fit(s, 10, continuity="X9"), "Invalid continuity"),
    (lambda s: bv.fit(s, 10, knots="random"), "uniform"),
    (lambda s: bv.fit(s, 10, initial_parameters=[0.0, 2.0]), "one value per point"),
    (lambda s: bv.fit(s, 10, initial_parameters=[[0.0, 1.0], [0.0, 1.0]]), "match each section"),
])
def test_bad_input_raises_value_error(naca2412, call, message):
    with pytest.raises(ValueError, match=message):
        call(bv.split_sections(naca2412))


FIXTURES = Path(__file__).resolve().parents[2] / "spline-airfoil-designer" / "tests" / "fixtures"


def test_runs_table_writes_the_logs_table_as_parquet(tmp_path):
    project = FIXTURES / "format3.asfproj"
    out = tmp_path / "runs.parquet"
    table = bv.runs_table(project, out)
    assert out.exists()
    pa = pytest.importorskip("pyarrow")
    assert table is not None and table.num_rows >= 3
    assert table.column_names[:4] == ["Run", "Airfoil", "Max deviation", "RMS deviation"]
    assert "Worst point side" in table.column_names
    assert table.schema.field("Run").type == pa.uint32()
    assert table.schema.field("Degree").type == pa.int64()
    assert table.schema.field("Converged").type == pa.bool_()
    assert table.schema.field("Date").type == pa.timestamp("us", tz="UTC")
    counts = table.schema.field("Control points").type
    assert pa.types.is_list(counts) and counts.value_type == pa.int64()
    stored = json.loads(project.read_text(encoding="utf-8"))
    # The dates as microseconds (UTC): pyarrow turns a zoned timestamp into
    # a datetime only with a time zone database, which Windows lacks.
    micros = table.column("Date").cast(pa.int64()).to_pylist()
    rows = {row["Run"]: (row, at) for row, at in zip(table.drop_columns(["Date"]).to_pylist(), micros)}
    epoch = datetime(1970, 1, 1, tzinfo=timezone.utc)
    for airfoil in stored["airfoils"]:
        for run in airfoil["runs"]:
            row, at = rows[run["number"]]
            assert row["Airfoil"] in (airfoil["name"], airfoil["file"])
            assert row["Degree"] == run["settings"]["degree"]
            # Bit for bit as the project keeps it.
            assert row["Max deviation"] == run["report"]["max_deviation"]
            assert row["RMS deviation"] == run["report"]["rms_deviation"]
            assert at == (datetime.fromisoformat(run["date"]) - epoch) // timedelta(microseconds=1)
            # A setting the run did not use: null.
            if row["Optimizer"] == "Direct LSQ":
                assert row["Parameterization"] is not None and row["Knots"] is None
            else:
                assert row["Parameterization"] is None and row["Knots"] is not None
