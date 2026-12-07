//! The sidebar: data, method, curve and advanced settings, and the run bar.

use eframe::egui::{self, Align, Layout, RichText, Ui};
use spline_fitter::bspline_varpro::KnotPlacement;
use spline_fitter::formatting::number;
use spline_fitter::geometry::{corners, find_leading_edge_index, split_into_sections, Corner};
use spline_fitter::models::{OptimizerType, Parameterization, ToleranceMetric};
use spline_fitter::Vec2;

use crate::app::App;
use crate::settings::{Change, IntSweep};
use crate::job::LiveMode;
use crate::theme::{size, typeface, Glyph, Palette, SettingsGrid, SETTINGS_CHOICES, SETTINGS_LABELS};
use crate::widgets::{self, caption, muted, Field, IntOptions};

/// The tooltip of the Data section's Open button: it opens either kind of
/// file the app opens.
const OPEN_TIP: &str = "Open an airfoil coordinate file or a project";

/// A section's margins; the bottom one holds the rule below it (Qt draws
/// a border inside the margin).
const SECTION_MARGIN: egui::Margin = egui::Margin { left: 12, right: 12, top: 10, bottom: 11 };

/// A section of the sidebar: caption, content, bottom rule.
fn section(ui: &mut Ui, p: &Palette, title: &str, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().inner_margin(SECTION_MARGIN).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        let caption = caption(ui, p, title);
        // The caption takes a line of its own, a group's space above the content.
        ui.add_space(typeface::BASE_LINE - caption.rect.height() + size::LABEL_GAP - size::CONTROL_GAP);
        content(ui);
    });
    widgets::rule(ui, p);
}

/// The control column's width: the room right of the label column and its
/// gap, less the trailing slot (a gap and one icon button) that sweep
/// icons stand in, so that every control ends on one right edge.
fn field_width(ui: &Ui) -> f32 {
    (ui.available_width() - SettingsGrid::of(ui.ctx()).label - size::LABEL_GAP - SLOT).max(size::FIELD_MIN_WIDTH)
}

/// The trailing slot of the settings grid: a gap and one icon button.
const SLOT: f32 = size::CONTROL_GAP + size::CONTROL_HEIGHT;

/// A settings row. Its label is one of those the settings grid is
/// measured from, so a new or longer label widens the grid.
fn row<R>(ui: &mut Ui, p: &Palette, label: &str, enabled: bool, field: impl FnOnce(&mut Ui) -> R) -> R {
    debug_assert!(SETTINGS_LABELS.contains(&label), "{label:?} is not in theme::SETTINGS_LABELS");
    widgets::form_row(ui, p, label, enabled, "", field)
}

/// A settings row holding a checkbox, its label measured as [`row`]'s.
fn check<R>(ui: &mut Ui, p: &Palette, label: &str, enabled: bool, field: impl FnOnce(&mut Ui) -> R) -> R {
    debug_assert!(SETTINGS_LABELS.contains(&label), "{label:?} is not in theme::SETTINGS_LABELS");
    widgets::check_row(ui, p, label, enabled, field)
}

/// A segmented choice of the settings column. Its choices are among
/// those the grid is measured from, so a wider one widens the column.
fn choice<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32) -> bool {
    debug_assert!(
        SETTINGS_CHOICES.iter().any(|c| c.len() == items.len() && c.iter().zip(items).all(|(a, (_, b, _))| a == b)),
        "{:?} is not in theme::SETTINGS_CHOICES",
        items.iter().map(|i| i.1).collect::<Vec<_>>()
    );
    widgets::segmented(ui, p, value, items, width)
}

/// Where the junctions of `sections` sections sit on a corner of the
/// outline, as the points show them: the text beside the Corners check
/// box, and what it says on hover. Empty without any corner. Read from the
/// points alone, no fit.
fn corners_found(coords: &[Vec2], sections: usize) -> (String, String) {
    let found = corners(coords);
    let junctions = split_into_sections(coords, sections).map(|s| s.1).unwrap_or_default();
    let le = find_leading_edge_index(coords).unwrap_or(0);
    let places = |corners: &[&Corner]| {
        let mut places: Vec<String> = vec![];
        for c in corners {
            let place = if c.index == le { "the leading edge".to_string() } else { format!("x {}", number(coords[c.index].x, ".3f")) };
            if !places.contains(&place) {
                places.push(place);
            }
        }
        match places.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => places.concat(),
        }
    };
    let (clear, sparse): (Vec<&Corner>, Vec<&Corner>) = found.iter().partition(|c| !c.sparse);
    let joined: Vec<&Corner> = clear.iter().copied().filter(|c| junctions.contains(&c.index)).collect();
    if !joined.is_empty() {
        return (format!("At {}", places(&joined)), "A junction sits on a point where the points bend sharply, far more than beside it.".into());
    }
    if sparse.iter().any(|c| junctions.contains(&c.index)) {
        return (
            "Unclear, sparse points".into(),
            "The points bend sharply at a junction, but they are more than 1 % of
the chord apart there, and the sides do not meet at the point: too
few to tell a corner from a tight bend. Not joined with G0."
                .into(),
        );
    }
    if clear.is_empty() {
        return (String::new(), String::new());
    }
    (
        "No junction on a corner".into(),
        format!("The points have a corner at {}, where the Sections setting places
no junction: it is fitted like the rest of its side.", places(&clear)),
    )
}

/// The Corners row: whether a junction that sits on a corner of the data
/// is joined with G0, and where the open airfoil has such junctions with
/// the Sections setting.
fn corners_row(ui: &mut Ui, p: &Palette, s: &mut crate::settings::Settings, airfoil: Option<&spline_fitter::geometry::AirfoilData>) {
    let sections = s.sections.value.value.max(1) as usize;
    let (found, found_tip) = airfoil.map_or((String::new(), String::new()), |a| corners_found(&a.coordinates, sections));
    let tip = "Join the sections with G0 (C0 with parametric continuity) at a junction
that sits on a corner of the data, whatever Continuity is set for it:
one smooth curve squeezes a corner into a curvature spike. With two
sections that is a sharp nose. The Sections setting alone places the
junctions; a corner without a junction on it is fitted like the rest
of its side. Per junction in the run table says what each run had.
Off: every junction has the Continuity set.";
    check(ui, p, "Corners", true, |ui| {
        widgets::checkbox(ui, p, &mut s.corners, "Join with G0").on_hover_text(tip);
    });
    // Where the corners are: a note under the checkbox, wrapped, never cut
    // short; its hover text says what it means.
    if !found.is_empty() {
        widgets::note_row(ui, p, &found).on_hover_text(found_tip);
    }
}

/// An integer spin box with its sweep toggle in the trailing slot, and
/// its end box beside it while swept: the boxes share the control column.
fn sweep_field(ui: &mut Ui, p: &Palette, id: &str, sweep: &mut IntSweep, width: f32, tooltip: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        let boxes = if sweep.active { 2.0 } else { 1.0 };
        let each = ((width - (boxes - 1.0) * size::CONTROL_GAP) / boxes).max(48.0);
        let v = &mut sweep.value;
        widgets::int_field(ui, p, (id, "value"), &mut v.value, (v.min, v.max), Field::new(each, tooltip), IntOptions::default());
        if sweep.active {
            let e = &mut sweep.end;
            widgets::int_field(ui, p, (id, "end"), &mut e.value, (e.min, e.max), Field::new(each, ""), IntOptions::default());
        }
        let mut active = sweep.active;
        if widgets::sweep_toggle(ui, p, &mut active, sweep.allowed) {
            sweep.toggle(active);
        }
    });
}

impl App {
    /// The settings column: its top row, the settings of the next fit (they
    /// scroll), and the Fit area pinned under them, whose last control is
    /// Fit spline.
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let frame = egui::Frame::new().fill(p.frame);
        // Room for the settings grid as B612 lays it out: its least width,
        // which is also its default.
        let least = SettingsGrid::of(ui.ctx()).sidebar_min();
        let mut panel = egui::Panel::left("sidebar")
            .resizable(true)
            .default_size((self.store.float("panels/sidebar_width", f64::from(least)) as f32).clamp(least, size::SIDEBAR_MAX_WIDTH))
            .min_size(least)
            .max_size(size::SIDEBAR_MAX_WIDTH)
            .frame(frame);
        if std::mem::take(&mut self.reset_sidebar) {
            panel = panel.exact_size(least);
        }
        let shown = panel.show(ui, |ui| {
            let head = egui::Panel::top("settings_head")
                .exact_size(size::BAR_HEIGHT)
                .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin::symmetric(size::INSET as i8, 0)))
                .show(ui, |ui| self.settings_head(ui));
            let r = head.response.rect;
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
            let area = egui::Panel::bottom("fit_area")
                .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 8 }))
                .show(ui, |ui| self.fit_area(ui));
            let top = area.response.rect;
            ui.painter().hline(top.x_range(), top.top(), egui::Stroke::new(1.0, p.rule));
            // The form's scroll bar floats in the column's right inset, at
            // the place a solid one takes, so the form keeps its width
            // whether it scrolls or not: its controls end on the Fit
            // area's right edge either way.
            ui.spacing_mut().scroll = egui::style::ScrollStyle {
                floating: true,
                floating_width: ui.spacing().scroll.bar_width,
                floating_allocated_width: 0.0,
                dormant_background_opacity: 1.0,
                active_background_opacity: 1.0,
                interact_background_opacity: 1.0,
                dormant_handle_opacity: 1.0,
                active_handle_opacity: 1.0,
                interact_handle_opacity: 1.0,
                ..ui.spacing().scroll
            };
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // Sections and their rules follow without gaps.
                ui.spacing_mut().item_spacing.y = 0.0;
                self.data_card(ui);
                let fitting = self.fitting();
                widgets::lock_form(ui, fitting, |ui| {
                    self.method_section(ui);
                    self.curve_section(ui);
                });
                self.advanced_section(ui);
            });
        });
        let rect = shown.response.rect;
        self.sidebar_rect = rect;
        self.remember_width(ui.ctx(), "panels/sidebar_width", rect.width());
        // Double-clicking the edge puts the default width back.
        if widgets::edge_double_clicked(ui.ctx(), rect, rect.right()) {
            self.reset_sidebar = true;
            ui.ctx().request_repaint();
        }
    }

    /// The column's top row: its name, Load settings ending on the control
    /// column's edge, and in the trailing slot the button that hides it.
    fn settings_head(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            widgets::caption(ui, &p, "Fit settings");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, "Hide the sidebar (Ctrl+B)").clicked() {
                    self.set_sidebar_visible(false);
                }
                let k = self.projects.selected.len();
                let row = self.projects.selected.iter().next().copied().filter(|_| k == 1);
                let tip = match row {
                    Some(crate::explorer::Row::Run(n)) => format!("Load the settings of run {n} into these fields (or double-click the run)"),
                    Some(crate::explorer::Row::Search(n)) => format!("Load the settings of search {n} into these fields (or double-click it)"),
                    None => "Load the settings of the selected run into these fields: select one run".to_string(),
                };
                if widgets::named_icon_button(ui, &p, Glyph::LoadSettings, row.is_some() && !self.fitting(), "Load settings", &tip).clicked() {
                    if let Some(row) = row {
                        self.load_settings(row);
                    }
                }
            });
        });
    }

    /// The hidden sidebar: a rail with the button that shows it.
    pub fn sidebar_rail(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::Panel::left("sidebar_rail")
            .resizable(false)
            .exact_size(size::RAIL)
            .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin { left: 1, right: 1, top: 2, bottom: 2 }))
            .show(ui, |ui| {
                if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, "Show the sidebar (Ctrl+B)").clicked() {
                    self.set_sidebar_visible(true);
                }
            });
    }

    fn data_card(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let fitting = self.fitting();
        section(ui, &p, "Data", |ui| {
            ui.horizontal(|ui| {
                let (name, detail) = match &self.airfoil {
                    Some(a) => (a.display_name().to_string(), format!("{} points, {} decimals", a.coordinates.len(), a.precision)),
                    None => ("No airfoil loaded".to_string(), "Open a .dat file or a project".to_string()),
                };
                // The tooltip: what the file says of its airfoil in its first
                // line, and where the file is.
                let source = self.airfoil_source();
                let said = self.airfoil.as_ref().and_then(|a| a.description());
                let tip = [said.unwrap_or(""), crate::store::shown_path(&source)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 80.0 - SLOT);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let r = ui.add(
                        egui::Label::new(RichText::new(name).font(crate::fonts::bold_id(typeface::BASE)).color(p.ink)).truncate(),
                    );
                    let m = muted(ui, &p, detail);
                    if !tip.is_empty() {
                        r.on_hover_text(&tip);
                        m.on_hover_text(&tip);
                    }
                });
                // Ending on the control column's edge, centred on the two
                // lines of text: their 16 and 15 points, the rest halved
                // and rounded down.
                let row = ui.max_rect();
                let width = widgets::push_button_width(ui, "Open...");
                let drop = ((16.0 + 15.0 - size::CONTROL_HEIGHT) / 2.0_f32).floor();
                let rect = egui::Rect::from_min_size(
                    egui::pos2(row.right() - SLOT - width, row.top() + drop),
                    egui::vec2(width, size::CONTROL_HEIGHT),
                );
                let mut place = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                if widgets::push_button(&mut place, &p, !fitting, "Open...").on_hover_text(OPEN_TIP).clicked() {
                    self.on_open();
                }
            });
        });
    }

    fn method_section(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        section(ui, &p, "Method", |ui| {
            let s = &mut self.settings;
            let width = field_width(ui);
            row(ui, &p, "Optimizer", true, |ui| {
                choice(
                    ui,
                    &p,
                    &mut s.optimizer,
                    &[
                        (OptimizerType::VarPro, "VarPro LM", OptimizerType::VarPro.tooltip()),
                        (OptimizerType::DirectLsq, "Direct LSQ", OptimizerType::DirectLsq.tooltip()),
                    ],
                    width,
                );
            });
            let view = s.view(false);
            if view.varpro {
                row(ui, &p, "Goal", true, |ui| {
                    choice(
                        ui,
                        &p,
                        &mut s.tolerance_goal,
                        &[
                            (false, "Fixed count", "Fit the given number of control points per section."),
                            (true, "Tolerance", "Find the fewest control points that keep\nevery data point within the tolerance."),
                        ],
                        width,
                    );
                });
                row(ui, &p, "Target", view.tolerance_mode, |ui| {
                    ui.add_enabled_ui(view.tolerance_mode, |ui| {
                        choice(
                            ui,
                            &p,
                            &mut s.tolerance_metric,
                            &[
                                (
                                    ToleranceMetric::MaxDeviation,
                                    ToleranceMetric::MaxDeviation.name(),
                                    "Every data point within the tolerance of the curve.",
                                ),
                                (
                                    ToleranceMetric::RmsDeviation,
                                    ToleranceMetric::RmsDeviation.name(),
                                    "The root mean square of the points' distances to the\ncurve within the tolerance: single points may lie farther.",
                                ),
                            ],
                            width,
                        );
                    });
                });
                // Named for what it limits.
                let tolerance_tip = match s.tolerance_metric {
                    ToleranceMetric::MaxDeviation => "Maximum orthogonal distance of any data point to the curve.",
                    ToleranceMetric::RmsDeviation => "Root mean square of the orthogonal distances of the data points to the curve.",
                };
                let tolerance_label = s.tolerance_metric.name();
                row(ui, &p, tolerance_label, view.tolerance_mode, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                        let auto_w = widgets::checkbox_width(ui, "Auto");
                        ui.add_enabled_ui(view.tolerance_mode && !s.auto_tolerance, |ui| {
                            widgets::scientific_field(
                                ui,
                                &p,
                                "tolerance",
                                &mut s.tolerance,
                                (1e-9, f64::INFINITY),
                                1e-6,
                                Field::new(width - auto_w - size::CONTROL_GAP, tolerance_tip),
                            );
                        });
                        ui.add_enabled_ui(view.tolerance_mode, |ui| {
                            widgets::checkbox(ui, &p, &mut s.auto_tolerance, "Auto").on_hover_text(
                                "Derive the tolerance from the decimal precision of the file and\nthe estimated noise of the points.",
                            );
                        });
                    });
                });
                row(ui, &p, "Knots", true, |ui| {
                    choice(
                        ui,
                        &p,
                        &mut s.knot_placement,
                        &[
                            (KnotPlacement::Uniform, "Uniform", "Knots stay evenly spaced in the curve parameter."),
                            (KnotPlacement::Free, "Free", "Knots move to where they reduce the error most."),
                        ],
                        width,
                    );
                });
                let view = s.view(false);
                row(ui, &p, "Knot spacing", view.free_knots, |ui| {
                    ui.add_enabled_ui(view.knot_gap_enabled, |ui| knot_gap_field(ui, &p, &mut s.knot_gap, width));
                });
            } else {
                row(ui, &p, "Parameterization", true, |ui| {
                    choice(ui, &p, &mut s.parameterization, &[
                        (Parameterization::Centripetal, "Centripetal", "Space the data parameters by the square root of the point distances.\nFollows tight curvature, such as the leading edge, more closely."),
                        (Parameterization::ArcLength, "Arc length", "Space the data parameters by the distance along the data."),
                    ], width);
                });
            }
        });
    }

    fn curve_section(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        section(ui, &p, "Curve", |ui| {
            let s = &mut self.settings;
            let view = s.view(false);
            let width = field_width(ui);
            row(ui, &p, "Degree", true, |ui| {
                sweep_field(
                    ui,
                    &p,
                    "degree",
                    &mut s.degree,
                    width,
                    "Polynomial degree of B-spline basis functions.\nTypical: 3 (cubic), 4, or 5 (quintic).",
                );
            });
            let count_label = if view.tolerance_mode { "Start count" } else { "Control points" };
            row(ui, &p, count_label, true, |ui| {
                ui.add_enabled_ui(true, |ui| {
                    sweep_field(
                        ui,
                        &p,
                        "count",
                        &mut s.control_points,
                        width,
                        "Control points per section.\nMore = more flexibility but more variables.",
                    );
                });
            });
            check(ui, &p, "Bézier", true, |ui| {
                widgets::checkbox(ui, &p, &mut s.bezier, "Single span").on_hover_text(
                    "On: every section is one Bézier curve, a single span whose control\npoints are one more than its degree. Setting the degree sets the\ncontrol points and the other way round, a sweep of one sweeps both,\nand a tolerance search raises and lowers the degree with the count.\nOff: degree and control points are set apart, and a section can have\nseveral spans.",
                );
            });
            row(ui, &p, "Sections", true, |ui| {
                sweep_field(ui, &p, "sections", &mut s.sections, width, "Number of sections, each its own spline, joined at junctions.\n2 (default) splits upper and lower surface at the leading edge.");
            });
            let letter = s.continuity_letter();
            let labels: Vec<String> = (0..4).map(|i| format!("{letter}{i}")).collect();
            let tips = [
                "Position matches across junctions",
                "Tangent matches across junctions",
                "Curvature matches across junctions",
                "Curvature rate matches across junctions",
            ];
            row(ui, &p, "Continuity", view.has_junctions, |ui| {
                ui.add_enabled_ui(view.has_junctions, |ui| {
                    let items: Vec<(usize, &str, &str)> = (0..4).map(|i| (i, labels[i].as_str(), tips[i])).collect();
                    choice(ui, &p, &mut s.continuity, &items, width);
                });
            });
            corners_row(ui, &p, s, self.airfoil.as_ref());
            if view.varpro {
                row(ui, &p, "Type", view.has_junctions, |ui| {
                    ui.add_enabled_ui(view.has_junctions, |ui| {
                        let tip = "Geometric: tangent direction, curvature and curvature rate match\nacross the junction (what CAD calls G1/G2/G3).\nParametric: the derivative vectors themselves match (C1/C2/C3),\nwhich is stricter and needs more control points.\nOnly VarPro LM supports geometric continuity; other optimizers\nalways use parametric.";
                        choice(ui, &p, &mut s.geometric, &[(true, "Geometric", tip), (false, "Parametric", tip)], width);
                    });
                });
            }
        });
    }

    fn advanced_section(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let (badge, badge_tip) = self.baseline.badge(&self.settings);
        let fitting = self.fitting();
        egui::Frame::new().inner_margin(SECTION_MARGIN).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
            widgets::collapsible_header(ui, &p, "Advanced", &mut self.advanced_open, &badge, &badge_tip);
            if !self.advanced_open {
                return;
            }
            ui.add_space(size::LABEL_GAP - size::CONTROL_GAP);
            widgets::lock_form(ui, fitting, |ui| {
                let s = &mut self.settings;
                let view = s.view(false);
                let width = field_width(ui);
                if view.varpro {
                    let response = row(ui, &p, "Per junction", view.has_junctions, |ui| {
                        ui.add_enabled_ui(view.has_junctions, |ui| {
                            widgets::text_field(ui, &p, "per_junction", &mut s.per_junction, width, "G2, C1  (blank = same everywhere)", 0)
                                .on_hover_text("Continuity of each junction in order, overriding the Continuity\nsetting. One entry per junction (sections - 1), each G0-G3 or C0-C3.\nVarPro LM only.")
                        })
                        .inner
                    });
                    if response.lost_focus() {
                        s.keep_curve_valid(Change::Other);
                    }
                    row(ui, &p, "Smoothing", view.smoothing_enabled, |ui| {
                        ui.add_enabled_ui(view.smoothing_enabled, |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                                    let sm = &mut s.smoothing;
                                    let boxes = if sm.active { 2.0 } else { 1.0 };
                                    let each = ((width - size::CONTROL_GAP * (boxes - 1.0)) / boxes).max(56.0);
                                    widgets::scientific_field(ui, &p, "smoothing", &mut sm.value, (0.0, f64::INFINITY), 1e-3, Field::new(each, "Bending energy weight for VarPro LM (0 turns it off; default 0.001)."));
                                    if sm.active {
                                        widgets::scientific_field(ui, &p, "smoothing_end", &mut sm.end, (0.0, f64::INFINITY), 1e-3, Field::new(each, ""));
                                    }
                                    let mut active = sm.active;
                                    if widgets::sweep_toggle(ui, &p, &mut active, true) {
                                        sm.toggle(active);
                                    }
                                });
                                if s.smoothing.active {
                                    ui.horizontal(|ui| {
                                        let label = ui.label(RichText::new("Step").color(p.pencil)).rect.width();
                                        let sm = &mut s.smoothing;
                                        let min = sm.single_step / 1000.0;
                                        // Ending on the control column's edge, as every field.
                                        let field = (width - label - ui.spacing().item_spacing.x).max(60.0);
                                        widgets::scientific_field(ui, &p, "smoothing_step", &mut sm.step, (min, f64::INFINITY), 1e-3, Field::new(field, "Distance between the swept values"));
                                    });
                                }
                            });
                        });
                    });
                }
                check(ui, &p, "Junctions", view.has_junctions, |ui| {
                    ui.add_enabled_ui(view.has_junctions, |ui| {
                        widgets::checkbox(ui, &p, &mut s.optimize_junctions, "Optimize positions").on_hover_text("Optimize the position of every junction, instead of keeping the\nsection split points fixed. The split points are where the junctions\nstart; the data is fitted by the whole curve, so points move between\nsections with them.");
                    });
                });
            });
        });
        widgets::rule(ui, &p);
    }

    /// Stops the running fit (or the one about to start).
    pub fn on_cancel(&mut self) {
        if let Some(r) = &self.running {
            r.cancel();
            self.set_status("Cancelling... please wait");
        } else if self.preparing.take().is_some() {
            // Not started yet: nothing to wait for.
            self.set_status("Cancelled");
        }
    }

    /// The Fit area, pinned under the settings: the plan line, Live
    /// preview, then Fit spline, the column's last control (Cancel takes
    /// its place while a fit runs). Both end on the control column's edge.
    fn fit_area(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let width = ui.available_width() - SLOT;
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        let plan = self.plan_line();
        ui.scope(|ui| {
            ui.set_max_width(width);
            ui.add(egui::Label::new(RichText::new(plan).size(typeface::MICRO).color(p.pencil)).wrap());
        });
        ui.add_space(size::CELL_PADDING - size::CONTROL_GAP);
        // About the fit in progress: live while it runs.
        let field = field_width(ui);
        row(ui, &p, "Live preview", true, |ui| {
            let mut mode = self.live_mode as usize;
            let tip = "How often the plots update while fitting.\nMinimal: only at the end. Moderate: once a second.\nDetailed: every iteration (slower).";
            if widgets::named_combo(ui, &p, "live_mode", "Live preview", &mut mode, &LiveMode::LABELS, field, tip) {
                self.live_mode = LiveMode::ALL[mode];
                if let Some(live) = self.running.as_ref().map(|r| r.live()) {
                    live.set_mode(self.live_mode);
                }
            }
        });
        if self.fitting() {
            if ui.add_sized([width, size::CONTROL_HEIGHT], egui::Button::new("Cancel")).on_hover_text("Stop the fit (Esc)").clicked() {
                self.on_cancel();
            }
        } else {
            // Without an airfoil there is nothing to fit: the plan line
            // says how to start.
            let ready = self.airfoil.is_some();
            let tip = if ready { "Fit the spline (Ctrl+Enter)" } else { "Open an airfoil to fit it (Ctrl+O)" };
            if widgets::primary_button(ui, &p, "Fit spline", "Ctrl+Enter", width, ready).on_hover_text(tip).clicked() {
                self.on_fit();
            }
        }
    }

    /// What Fit spline will do, in a sentence (or that a fit runs).
    pub(crate) fn plan_line(&self) -> String {
        if self.fitting() {
            return "Fitting with these settings. Esc cancels.".into();
        }
        if self.airfoil.is_none() {
            return "Open an airfoil to fit it (Ctrl+O)".into();
        }
        let s = &self.settings;
        let sections = s.sections.value.value.max(1);
        let joined = if sections > 1 { format!(", {}{}", s.continuity_letter(), s.continuity) } else { String::new() };
        let degree = s.degree.value.value;
        if s.sweeping() {
            let axes = crate::settings::sweep_axes(s);
            let fits = crate::settings::combinations(&axes).len();
            let ranges: Vec<String> = axes
                .iter()
                .map(|(axis, values)| {
                    let (first, last) = (values.first().map(|v| v.label()).unwrap_or_default(), values.last().map(|v| v.label()).unwrap_or_default());
                    format!("{} {first} to {last}", axis.name().to_lowercase())
                })
                .collect();
            let fixed_degree = if s.degree.active { String::new() } else { format!(", degree {degree}") };
            return format!("{} fit{}: {}{fixed_degree}{joined}.", fits, if fits == 1 { "" } else { "s" }, ranges.join(", "));
        }
        if s.tolerance_mode() {
            let within = match s.tolerance_metric {
                ToleranceMetric::MaxDeviation => "keep every point within",
                ToleranceMetric::RmsDeviation => "keep the RMS deviation within",
            };
            let start = s.control_points.value.value;
            return format!("Tolerance search: the fewest control points, from {start}, that {within} {}.", number(s.tolerance, ".3g"));
        }
        let count = s.control_points.value.value;
        let count = if sections > 1 { format!("{sections} × {count}") } else { count.to_string() };
        format!("Fit {count} control points, degree {degree}{joined}.")
    }
}

/// The Knot spacing field: three decimals, 0 to 0.5 in steps of 0.01.
fn knot_gap_field(ui: &mut Ui, p: &Palette, value: &mut f64, width: f32) {
    let format = |v: f64| spline_fitter::formatting::number(v, ".3f");
    let parse = |t: &str| widgets::parse_scientific(t).map(|v| (v * 1000.0).round() / 1000.0);
    let step = |v: f64, k: i32| ((v + 0.01 * k as f64) * 1000.0).round() / 1000.0;
    let fmt = widgets::NumberFormat { format: &format, parse: &parse, step: &step };
    let tooltip = "Smallest spacing of free knots, as a fraction of a section.\nCloser knots follow the data more tightly but can bend the\ncurve sharply between the points, and fits take longer.";
    widgets::number_field(ui, p, "knot_gap", value, (0.0, 0.5), Field::new(width, tooltip), &fmt);
}

/// Control points per section as one readout: "25", "2 × 10" for equal
/// sections, else the curve's count, each junction point once (as the
/// status text and the runs plot count them).
pub(crate) fn count_text(counts: &[usize]) -> String {
    match counts {
        [one] => one.to_string(),
        [first, ..] if counts.iter().all(|c| c == first) => format!("{} × {first}", counts.len()),
        _ => (counts.iter().sum::<usize>() + 1 - counts.len()).to_string(),
    }
}
