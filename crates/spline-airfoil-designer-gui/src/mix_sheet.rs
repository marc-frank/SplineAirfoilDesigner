//! The Mixing view's sheet (specification 19.25): the title row with the
//! mix's name, the profile of the mix over the full width, and under it
//! the radar chart of the weights beside the Airfoils block (a row an
//! airfoil: its profile, name, fit, weight, lock and remove). Nothing
//! chosen, an invitation to add airfoils takes the sheet's place.

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui, Vec2};
use spline_airfoil_designer::formatting::number;

use crate::app::App;
use crate::i18n;
use crate::radar::{RadarChart, RadarTexts};
use crate::report::{Notice, NoticeAction};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, Field, NumberFormat};

/// The Add airfoil list: as wide as this, and this many rows in view.
const LIST_WIDTH: f32 = 380.0;
const LIST_ROWS: usize = 12;

/// The band under the profile (the chart beside the Airfoils block): its
/// share of the sheet below the title row, its least and its most.
const BAND_SHARE: f32 = 0.5;
const BAND_MIN: f32 = 240.0;
const BAND_MAX: f32 = 440.0;

/// The weight field's width.
const WEIGHT_WIDTH: f32 = 84.0;

/// The least room of a row's name, and of the chart (smaller, it is not
/// drawn: the weights are typed).
const NAME_MIN: f32 = 60.0;
const CHART_MIN: f32 = 120.0;

/// How a row of the Airfoils block is laid out in its width: with the
/// profile or without, the fit dropdown's width and whether its items
/// are the short ones ("Run 12, 2 × 7").
#[derive(Debug, Clone, Copy, PartialEq)]
struct RowLayout {
    profile: bool,
    fit: f32,
    short: bool,
}

impl RowLayout {
    /// What a row holds besides its name and fit: its padding, the gap
    /// after the name, the weight, lock and remove and their gaps.
    const FIXED: f32 = size::CONTROL_GAP + size::LABEL_GAP + WEIGHT_WIDTH + 2.0 * size::CONTROL_HEIGHT + 3.0 * size::CONTROL_GAP;

    /// The layout of rows `width` wide whose fits' items are `full` wide
    /// at most (`short` the short ones): the profile goes first, then the
    /// long items; the short ones are squeezed last.
    fn of(width: f32, full: f32, short: f32) -> RowLayout {
        let room = width - Self::FIXED - NAME_MIN;
        let profile = size::PROFILE[0] + size::LABEL_GAP;
        if room >= full + profile {
            RowLayout { profile: true, fit: full, short: false }
        } else if room >= full {
            RowLayout { profile: false, fit: full, short: false }
        } else {
            RowLayout { profile: false, fit: short.min(room).max(size::FIELD_MIN_WIDTH), short: true }
        }
    }

    /// The least width of rows: a name, the short items and the rest.
    fn least(short: f32) -> f32 {
        Self::FIXED + NAME_MIN + short
    }
}

/// Runs `add` in `rect`, left to right with no spacing, centred on it.
fn place<R>(ui: &mut Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 0.0;
    add(&mut child)
}

impl App {
    /// Starts a frame of the Mixing view: the mix brought up to date with
    /// the project, and this frame's changes not yet made.
    pub fn begin_mix_frame(&mut self) {
        self.mix.changed = false;
        self.mix.gesture = Default::default();
        self.refresh_mix();
    }

    /// The body in Mixing: the mix's sheet over the whole of it. The
    /// fitting body's per-frame resets happen here too (its readouts and
    /// the log's row under the pointer are not on screen).
    pub fn mix_body(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.frame)).show(ui, |ui| {
            let body = ui.max_rect();
            // Where the body is, for what reads it in either mode (the drop
            // overlay, View > Report column): the sheet is the whole of it,
            // and the report column would fit as it would in Fitting.
            let window = ui.ctx().content_rect().width();
            let column_fits = self.report_column_width(body.width(), window).is_some();
            self.regions = crate::sheet::Regions { body, sheet: body, column_fits, ..Default::default() };
            self.convergence_seen = None;
            self.explorer.hovered_row = None;
            self.explorer.follow.frame_done(false);
            self.explorer.points_rect = Rect::NOTHING;
            self.explorer.points_have_keys = false;
            self.probe.settle();
            self.mix_sheet(ui, body);
        });
    }

    fn mix_sheet(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let title = Rect::from_min_size(rect.min, Vec2::new(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        self.mix_title_row(ui, title);
        ui.painter().hline(title.x_range(), title.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let below = Rect::from_min_max(egui::pos2(rect.left(), title.bottom()), rect.max);
        if below.height() < 1.0 {
            return;
        }
        ui.painter().rect_filled(below, 0.0, p.sheet);
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            self.mix.plot.clear();
            self.mix_invitation(ui, below);
            return;
        }
        let band = (below.height() * BAND_SHARE).clamp(BAND_MIN.min(below.height()), BAND_MAX);
        let profile = Rect::from_min_max(below.min, egui::pos2(below.right(), below.bottom() - band));
        let lower = Rect::from_min_max(egui::pos2(below.left(), profile.bottom()), below.max);
        let hovered = self.mix.hovered;
        self.mix_profile(ui, profile, hovered);
        ui.painter().hline(lower.x_range(), lower.top() + 0.5, egui::Stroke::new(1.0, p.rule));
        // The chart square, as large as the band holds and the rows leave
        // it; too small, it is not drawn.
        let (_, short) = self.fit_item_widths(ui);
        let side = (lower.height() - 2.0 * size::INSET).min(lower.width() * 0.45).min(lower.width() - 2.0 * size::INSET - size::WIDE_GAP - RowLayout::least(short));
        let side = if side < CHART_MIN { 0.0 } else { side };
        let chart = Rect::from_min_size(lower.min + Vec2::splat(size::INSET), Vec2::splat(side));
        let left = if side > 0.0 { chart.right() + size::WIDE_GAP } else { lower.left() + size::INSET };
        let block = Rect::from_min_max(egui::pos2(left, lower.top() + size::CONTROL_GAP), lower.max - Vec2::new(size::INSET, size::CONTROL_GAP));
        let mut now = None;
        self.mix_chart(ui, chart, hovered, &mut now);
        self.airfoils_block(ui, block, &mut now);
        if now != self.mix.hovered {
            self.mix.hovered = now;
            ui.ctx().request_repaint();
        }
    }

    /// The title row: the mix's name in Title Bold; while a stored mix is
    /// adjusted, Stop adjusting at its right.
    fn mix_title_row(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.frame);
        let mut inner = rect.shrink2(Vec2::new(size::INSET, 2.0));
        if let Some(a) = self.mix.adjusting {
            let icon = Rect::from_center_size(egui::pos2(inner.right() - size::CONTROL_HEIGHT / 2.0, rect.center().y), Vec2::splat(size::CONTROL_HEIGHT));
            let tip = i18n::tf("mixing-stop-adjusting-tip", &[("run", a.run.into())]);
            if place(ui, icon, "mix_stop_adjusting", |ui| widgets::named_icon_button(ui, &p, Glyph::Cross, true, i18n::s("mixing-stop-adjusting"), &tip)).clicked() {
                self.stop_adjusting();
            }
            inner.max.x = icon.left() - size::CONTROL_GAP;
        }
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(rect.intersect(ui.clip_rect()));
        row.set_max_width(inner.width());
        let name = self.mix_name();
        row.add(egui::Label::new(RichText::new(name).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink)).truncate());
    }

    /// The profile of the mix: its curve, the fits mixed and its polygon.
    fn mix_profile(&mut self, ui: &mut Ui, rect: Rect, hovered: Option<usize>) {
        let p = self.palette.clone();
        let density = self.main_plot.curve_density;
        let active = self.mix_active();
        let highlight = hovered.and_then(|i| active.iter().position(|&(k, _)| k == i));
        self.plot_mix(density);
        self.mix.plot.highlight = highlight;
        if rect.height() < 1.0 {
            return;
        }
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        self.mix.plot.show(&mut inside, &p, self.zoom_ms);
    }

    /// The radar chart of the weights of the airfoils mixed; a note where
    /// fewer than two are.
    fn mix_chart(&mut self, ui: &mut Ui, rect: Rect, hovered: Option<usize>, now: &mut Option<usize>) {
        let p = self.palette.clone();
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        let active = self.mix_weights();
        if active.len() < 2 {
            crate::plots::centred_hint(ui.painter(), rect, i18n::s("mixing-needs-two"), p.pencil, size::INSET);
            return;
        }
        let names: Vec<String> = active.iter().map(|m| self.mix.chosen[m.0].name.clone()).collect();
        let handles: Vec<String> = names.iter().map(|n| i18n::tf("mixing-handle", &[("name", n.as_str().into())])).collect();
        let mut weights: Vec<f64> = active.iter().map(|m| m.2).collect();
        let locked: Vec<bool> = active.iter().map(|m| m.3).collect();
        let highlight = hovered.and_then(|i| active.iter().position(|m| m.0 == i));
        let texts = RadarTexts {
            handle_names: &handles,
            handle_tip: i18n::s("mixing-handle-tip"),
            locked_tip: i18n::s("mixing-handle-locked-tip"),
            centre_name: i18n::s("mixing-centre"),
            centre_tip: i18n::s("mixing-centre-tip"),
        };
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("mix_chart").max_rect(rect));
        let chart = RadarChart { id: egui::Id::unique("mix_radar"), names: &names, weights: &mut weights, locked: &locked, highlight, texts };
        let r = chart.show(&mut child, &p, rect.size());
        // A drag is one step of the mix's history, from where it started
        // to where it ended; a key on a handle is a step of its own.
        let keyed = r.changed && !r.dragging && !r.drag_stopped;
        if r.drag_started || keyed {
            self.mix_quietly();
        }
        if r.changed {
            for (k, m) in active.iter().enumerate() {
                (self.mix.chosen[m.0].weight, self.mix.chosen[m.0].locked) = (weights[k], locked[k]);
            }
        }
        if r.drag_stopped || keyed {
            self.mix_step_taken();
        }
        self.mix.gesture.started |= r.drag_started;
        self.mix.gesture.ongoing |= r.dragging;
        self.mix.gesture.ended |= r.drag_stopped;
        if let Some(k) = r.hovered {
            *now = Some(active[k].0);
        }
    }

    /// The Airfoils block: its head with Equal weights and Add airfoil at
    /// the top right, the notice of airfoils without a fit of the group,
    /// then a row an airfoil.
    fn airfoils_block(&mut self, ui: &mut Ui, rect: Rect, now: &mut Option<usize>) {
        let p = self.palette.clone();
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        let mut block = ui.new_child(egui::UiBuilder::new().id_salt("airfoils_block").max_rect(rect).layout(Layout::top_down(Align::Min)));
        block.set_clip_rect(rect.expand(1.0).intersect(ui.clip_rect()));
        block.spacing_mut().item_spacing.y = 0.0;
        let ui = &mut block;
        let (head, _) = ui.allocate_exact_size(Vec2::new(rect.width(), size::BAR_HEIGHT), Sense::hover());
        ui.painter().text(head.left_center(), egui::Align2::LEFT_CENTER, i18n::s("mixing-airfoils"), crate::fonts::bold_id(typeface::BASE), p.ink);
        let add = Rect::from_x_y_ranges(head.right() - size::CONTROL_HEIGHT..=head.right(), head.y_range());
        let equal = add.translate(Vec2::new(-(size::CONTROL_HEIGHT + size::CONTROL_GAP), 0.0));
        let equal_why = self.equal_why_not();
        let equal_tip = equal_why.clone().unwrap_or_else(|| i18n::t("mixing-equal-tip"));
        if place(ui, equal, "mix_equal", |ui| widgets::named_icon_button(ui, &p, Glyph::Equal, equal_why.is_none(), i18n::s("mixing-equal"), &equal_tip)).clicked() {
            self.equal_mix_weights();
        }
        let add_why = self.add_airfoil_why_not();
        let add_tip = add_why.clone().unwrap_or_else(|| i18n::t("mixing-add-airfoil-tip"));
        let button = place(ui, add, "mix_add", |ui| widgets::named_icon_button(ui, &p, Glyph::Plus, add_why.is_none(), i18n::s("mixing-add-airfoil"), &add_tip));
        self.add_list(ui, &button);
        // The fits a stored mix named that are gone: the notice.
        let gone: Vec<String> = self.mix.chosen.iter().filter(|c| c.gone.is_some()).map(|c| c.name.clone()).collect();
        if let (false, Some(a)) = (gone.is_empty(), self.mix.adjusting) {
            let text = i18n::tf("mixing-gone", &[("n", gone.len().into()), ("names", gone.join(", ").into()), ("run", a.run.into())]);
            ui.add_space(size::CONTROL_GAP);
            crate::report::notice_block(ui, &p, &Notice { text, actions: vec![] }, Some(3));
            ui.add_space(size::LABEL_GAP);
        }
        // The airfoils without a fit of the group, and the sources of a
        // stored mix the project no longer holds, each said for what it
        // is: the notice, and its fix.
        let unfitted = self.mix_unfitted();
        let missing = self.mix.missing.len();
        if let (false, Some(group)) = (unfitted.is_empty() && missing == 0, self.mix_group()) {
            let names: Vec<String> = unfitted.iter().map(|&i| self.mix.chosen[i].name.clone()).collect();
            let listed = self.mix.chosen.len() + missing;
            let no_fit = (!unfitted.is_empty()).then(|| {
                let more = [("n", unfitted.len().into()), ("m", listed.into()), ("names", names.join(", ").into())];
                self.group_words("mixing-unfitted", group, &more)
            });
            let gone = (missing > 0).then(|| {
                let names: Vec<&str> = self.mix.missing.iter().map(|s| s.name.as_str()).collect();
                i18n::tf("mixing-missing-notice", &[("n", missing.into()), ("names", names.join(", ").into())])
            });
            let text = match (no_fit, gone) {
                (Some(a), Some(b)) => i18n::tf("mixing-notice-both", &[("unfitted", a.into()), ("missing", b.into())]),
                (a, b) => a.or(b).unwrap_or_default(),
            };
            let notice = Notice { text, actions: vec![(i18n::t("mixing-remove-them"), NoticeAction::RemoveUnfitted)] };
            ui.add_space(size::CONTROL_GAP);
            if crate::report::notice_block(ui, &p, &notice, Some(3)) == Some(NoticeAction::RemoveUnfitted) {
                self.remove_unfitted();
            }
            ui.add_space(size::LABEL_GAP);
        }
        egui::ScrollArea::vertical().id_salt("mix_rows").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
            let width = ui.available_width();
            let (full, short) = self.fit_item_widths(ui);
            let layout = RowLayout::of(width, full, short);
            let mut remove = None;
            for i in 0..self.mix.chosen.len() {
                let (row, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
                if ui.rect_contains_pointer(row) {
                    *now = Some(i);
                }
                if self.airfoil_row(ui, row, i, layout, *now == Some(i) || self.mix.hovered == Some(i)) {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                self.remove_chosen(i);
            }
            let mut remove = None;
            for k in 0..self.mix.missing.len() {
                let (row, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
                if self.missing_row(ui, row, k, layout) {
                    remove = Some(k);
                }
            }
            if let Some(k) = remove {
                self.remove_missing(k);
            }
        });
    }

    /// The fit dropdowns' widths: of their longest items, long and short
    /// ([`Self::fit_items`]).
    fn fit_item_widths(&self, ui: &Ui) -> (f32, f32) {
        let width = |short: bool| {
            let mut items: Vec<String> = (0..self.mix.chosen.len()).flat_map(|i| self.fit_items(i, short).into_iter().map(|(_, t)| t)).collect();
            items.push(i18n::t("mixing-no-fit"));
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            widgets::combo_width(ui, &refs)
        };
        (width(false), width(true))
    }

    /// The items of chosen airfoil `i`'s fit dropdown: its fits of the
    /// group, newest first, "Run 12, 2 × 7 control points", or `short`
    /// "Run 12, 2 × 7"; none without.
    fn fit_items(&self, i: usize, short: bool) -> Vec<(u32, String)> {
        let Some(c) = self.mix.chosen.get(i) else { return vec![] };
        self.mix_fits_of(c.airfoil)
            .into_iter()
            .filter_map(|n| {
                let run = self.projects.run(n)?;
                let counts: Vec<usize> = run.result.section_control_points.iter().map(Vec::len).collect();
                let total: usize = counts.iter().sum();
                let points = crate::sidebar::count_text(&counts);
                let id = if short { "mixing-fit-item-short" } else { "mixing-fit-item" };
                Some((n, i18n::tf(id, &[("run", n.into()), ("points", points.into()), ("count", total.into())])))
            })
            .collect()
    }

    /// A row of the Airfoils block: the profile, the name, the fit, the
    /// weight, the lock and remove. One without a fit of the group is
    /// dimmed after an alert lamp, left out of the mix. True where remove
    /// was clicked.
    fn airfoil_row(&mut self, ui: &mut Ui, row: Rect, i: usize, layout: RowLayout, hovered: bool) -> bool {
        let p = self.palette.clone();
        if hovered {
            ui.painter().rect_filled(row, egui::CornerRadius::same(size::CONTROL_RADIUS), p.hover);
        }
        let c = self.mix.chosen[i].clone();
        let fit = self.mix_fit(i);
        let active = fit.is_some();
        // The weight and lock as mixed (settled), the user's for one left
        // out.
        let (mixed, locked) = self.mix_weight(i).unwrap_or((c.weight, c.locked));
        let [w, h] = size::PROFILE;
        let mut x = row.left() + size::CONTROL_GAP;
        if layout.profile {
            let outline = self.projects.airfoil_arc(c.airfoil).cloned().map(|a| self.explorer.outlines.of(&a));
            if let Some(outline) = outline {
                let color = if active { p.ink } else { p.disabled };
                crate::profiles::paint(ui.painter(), Rect::from_min_size(egui::pos2(x, row.center().y - h / 2.0), Vec2::new(w, h)), &outline, color);
            }
            x += w + size::LABEL_GAP;
        }
        let fit_width = layout.fit;
        // From the right: remove, lock, weight, fit.
        let slot = |k: f32| row.right() - k * (size::CONTROL_HEIGHT + size::CONTROL_GAP) + size::CONTROL_GAP;
        let remove = Rect::from_min_size(egui::pos2(slot(1.0), row.top()), Vec2::splat(size::CONTROL_HEIGHT));
        let lock = Rect::from_min_size(egui::pos2(slot(2.0), row.top()), Vec2::splat(size::CONTROL_HEIGHT));
        let weight = Rect::from_min_max(egui::pos2(lock.left() - size::CONTROL_GAP - WEIGHT_WIDTH, row.top()), egui::pos2(lock.left() - size::CONTROL_GAP, row.bottom()));
        let fit_rect = Rect::from_min_max(egui::pos2(weight.left() - size::CONTROL_GAP - fit_width, row.top()), egui::pos2(weight.left() - size::CONTROL_GAP, row.bottom()));
        // The name, after the lamp of one left out.
        if !active {
            Glyph::LampMissed.paint(ui.painter(), egui::pos2(x + size::LAMP / 2.0, row.center().y), size::LAMP, p.alert);
            x += size::LAMP + size::CONTROL_GAP;
        }
        let room = (fit_rect.left() - size::LABEL_GAP - x).max(0.0);
        let font = egui::FontId::proportional(typeface::BASE);
        let mut job = egui::text::LayoutJob::simple_singleline(c.name.clone(), font, if active { p.ink } else { p.disabled });
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = ui.painter().layout_job(job);
        let name_rect = Rect::from_min_size(egui::pos2(x, row.center().y - galley.size().y / 2.0), galley.size());
        ui.painter().galley(name_rect.min, galley, p.ink);
        let why_out = (!active).then(|| self.mix_group().map(|g| self.group_words("mixing-unfitted-row", g, &[])).unwrap_or_default());
        let name_response = ui.interact(name_rect, ui.make_persistent_id(("mix_name", c.airfoil.0)), Sense::hover());
        name_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &c.name));
        if let Some(why) = &why_out {
            name_response.on_hover_text(why);
        }
        // The fit.
        let items = self.fit_items(i, layout.short);
        let fit_name = i18n::tf("mixing-fit-name", &[("name", c.name.as_str().into())]);
        let no_fit = [i18n::s("mixing-no-fit")];
        let texts: Vec<&str> = if items.is_empty() { no_fit.to_vec() } else { items.iter().map(|(_, t)| t.as_str()).collect() };
        let mut selected = items.iter().position(|(n, _)| Some(*n) == fit).unwrap_or(0);
        let fit_tip = why_out.clone().unwrap_or_else(|| i18n::t("mixing-fit-tip"));
        let picked = place(ui, fit_rect, ("mix_fit", c.airfoil.0), |ui| {
            ui.add_enabled_ui(active, |ui| widgets::named_combo(ui, &p, ("mix_fit", c.airfoil.0), &fit_name, &mut selected, &texts, fit_rect.width(), &fit_tip)).inner
        });
        if picked {
            // The newest is taken as "the newest", so a newer fit follows.
            let run = items.get(selected).map(|(n, _)| *n).filter(|_| selected > 0);
            self.set_mix_run(i, run);
        }
        // The weight.
        let format = |v: f64| number(v, ".3f");
        let parse = |t: &str| widgets::parse_scientific(t).map(|v| (v * 1000.0).round() / 1000.0);
        let step = |v: f64, k: i32| ((v + 0.01 * k as f64) * 1000.0).round() / 1000.0;
        let fmt = NumberFormat { format: &format, parse: &parse, step: &step };
        let many = self.mix_active().len() >= 2;
        let editable = active && !locked && many;
        let weight_tip = if !active {
            why_out.clone().unwrap_or_default()
        } else if locked {
            i18n::t("mixing-weight-locked")
        } else if !many {
            i18n::t("mixing-needs-two")
        } else {
            i18n::t("mixing-weight-tip")
        };
        let mut value = if active { mixed } else { 0.0 };
        let weight_name = i18n::tf("mixing-weight-name", &[("name", c.name.as_str().into())]);
        let field = Field::new(WEIGHT_WIDTH, &weight_tip).with_name(&weight_name);
        let typed = place(ui, weight, ("mix_weight", c.airfoil.0), |ui| {
            ui.add_enabled_ui(editable, |ui| widgets::number_field(ui, &p, ("mix_weight", c.airfoil.0), &mut value, (0.0, 1.0), field, &fmt)).inner
        });
        if typed && editable {
            self.set_mix_weight(i, value);
        }
        // The lock: refused where it would leave fewer than two unlocked.
        let lock_name = i18n::tf("mixing-lock", &[("name", c.name.as_str().into())]);
        let refused = self.lock_why_not(i);
        let clicked = place(ui, lock, ("mix_lock", c.airfoil.0), |ui| match &refused {
            Some(why) => widgets::named_icon_button(ui, &p, Glyph::Lock, false, &lock_name, why),
            None => {
                let tip = if locked { i18n::s("mixing-unlock-tip") } else { i18n::s("mixing-lock-tip") };
                widgets::named_icon_toggle(ui, &p, Glyph::Lock, locked, &lock_name, tip)
            }
        })
        .clicked();
        if clicked && refused.is_none() {
            self.set_mix_locked(i, !locked);
        }
        // Remove.
        let remove_name = i18n::tf("mixing-remove", &[("name", c.name.as_str().into())]);
        place(ui, remove, ("mix_remove", c.airfoil.0), |ui| widgets::named_icon_button(ui, &p, Glyph::Minus, true, &remove_name, i18n::s("mixing-remove-tip"))).clicked()
    }

    /// A row of a source of the stored mix being adjusted whose airfoil
    /// the project no longer holds: as a row without a fit of the group,
    /// its name dimmed after the alert lamp, its controls not available
    /// but remove. True where remove was clicked.
    fn missing_row(&mut self, ui: &mut Ui, row: Rect, k: usize, layout: RowLayout) -> bool {
        let p = self.palette.clone();
        let source = self.mix.missing[k].clone();
        let why = i18n::t("mixing-missing-row");
        let slot = |n: f32| row.right() - n * (size::CONTROL_HEIGHT + size::CONTROL_GAP) + size::CONTROL_GAP;
        let remove = Rect::from_min_size(egui::pos2(slot(1.0), row.top()), Vec2::splat(size::CONTROL_HEIGHT));
        let lock = Rect::from_min_size(egui::pos2(slot(2.0), row.top()), Vec2::splat(size::CONTROL_HEIGHT));
        let weight = Rect::from_min_max(egui::pos2(lock.left() - size::CONTROL_GAP - WEIGHT_WIDTH, row.top()), egui::pos2(lock.left() - size::CONTROL_GAP, row.bottom()));
        let fit_rect = Rect::from_min_max(egui::pos2(weight.left() - size::CONTROL_GAP - layout.fit, row.top()), egui::pos2(weight.left() - size::CONTROL_GAP, row.bottom()));
        let mut x = row.left() + size::CONTROL_GAP;
        if layout.profile {
            x += size::PROFILE[0] + size::LABEL_GAP;
        }
        Glyph::LampMissed.paint(ui.painter(), egui::pos2(x + size::LAMP / 2.0, row.center().y), size::LAMP, p.alert);
        x += size::LAMP + size::CONTROL_GAP;
        let mut job = egui::text::LayoutJob::simple_singleline(source.name.clone(), egui::FontId::proportional(typeface::BASE), p.disabled);
        job.wrap = egui::text::TextWrapping::truncate_at_width((fit_rect.left() - size::LABEL_GAP - x).max(0.0));
        let galley = ui.painter().layout_job(job);
        let name_rect = Rect::from_min_size(egui::pos2(x, row.center().y - galley.size().y / 2.0), galley.size());
        ui.painter().galley(name_rect.min, galley, p.disabled);
        let name_response = ui.interact(name_rect, ui.make_persistent_id(("mix_missing_name", k)), Sense::hover());
        name_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &source.name));
        name_response.on_hover_text(&why);
        let fit_name = i18n::tf("mixing-fit-name", &[("name", source.name.as_str().into())]);
        let mut selected = 0;
        let items = [i18n::s("mixing-missing")];
        place(ui, fit_rect, ("mix_missing_fit", k), |ui| ui.add_enabled_ui(false, |ui| widgets::named_combo(ui, &p, ("mix_missing_fit", k), &fit_name, &mut selected, &items, fit_rect.width(), &why)));
        let format = |v: f64| number(v, ".3f");
        let parse = |t: &str| widgets::parse_scientific(t);
        let step = |v: f64, _: i32| v;
        let fmt = NumberFormat { format: &format, parse: &parse, step: &step };
        let mut value = 0.0;
        let weight_name = i18n::tf("mixing-weight-name", &[("name", source.name.as_str().into())]);
        let field = Field::new(WEIGHT_WIDTH, &why).with_name(&weight_name);
        place(ui, weight, ("mix_missing_weight", k), |ui| ui.add_enabled_ui(false, |ui| widgets::number_field(ui, &p, ("mix_missing_weight", k), &mut value, (0.0, 1.0), field, &fmt)));
        let lock_name = i18n::tf("mixing-lock", &[("name", source.name.as_str().into())]);
        place(ui, lock, ("mix_missing_lock", k), |ui| widgets::named_icon_button(ui, &p, Glyph::Lock, false, &lock_name, &why));
        let remove_name = i18n::tf("mixing-remove", &[("name", source.name.as_str().into())]);
        place(ui, remove, ("mix_missing_remove", k), |ui| widgets::named_icon_button(ui, &p, Glyph::Minus, true, &remove_name, i18n::s("mixing-remove-tip"))).clicked()
    }

    /// Why Add airfoil is not available: no project, no fits, or the mix
    /// is full.
    pub fn add_airfoil_why_not(&self) -> Option<String> {
        if self.projects.file.is_none() {
            return Some(i18n::t("mixing-why-no-project"));
        }
        if self.mix_group().is_none() {
            return Some(i18n::t("mixing-why-no-fits"));
        }
        (self.mix.chosen.len() >= crate::mixing::MAX_AIRFOILS).then(|| i18n::tf("mixing-add-limit", &[("count", crate::mixing::MAX_AIRFOILS.into())]))
    }

    /// The places in the project of the airfoils whose names hold every
    /// word of the search, kept while the project and the search stay.
    fn found_airfoils(&mut self) -> Vec<usize> {
        let (stamp, search, group) = (self.projects.stamp, self.mix.search.clone(), self.mix_group());
        if let Some((s, t, g, found)) = &self.mix.found {
            if *s == stamp && *t == search && *g == group {
                return found.clone();
            }
        }
        let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
        let found: Vec<usize> = self
            .projects
            .airfoils()
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                let name = a.outline.display_name().to_lowercase();
                words.iter().all(|w| name.contains(w.as_str()))
            })
            .map(|(k, _)| k)
            .collect();
        self.mix.found = Some((stamp, search, group, found.clone()));
        found
    }

    /// The Add airfoil list, opened by `button`: a search field, then the
    /// project's airfoils whose names match (only those in view drawn),
    /// each with its profile and how many fits of the group it has; one
    /// that cannot be added is dimmed and says why. It stays open while
    /// airfoils are added; Enter in the search adds the first that can be.
    fn add_list(&mut self, ui: &mut Ui, button: &egui::Response) {
        let p = self.palette.clone();
        // One list whichever button opened it (the invitation's, then the
        // block's once an airfoil is chosen), so it stays open meanwhile.
        let popup_id = egui::Id::unique("mix_add_list");
        let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let opened_id = popup_id.with("opened");
        if !open {
            ui.data_mut(|d| d.remove::<bool>(opened_id));
        }
        let frame = egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(size::CONTROL_GAP as i8));
        egui::Popup::from_toggle_button_response(button).id(popup_id).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            let width = LIST_WIDTH.max(button.rect.width() - 2.0 * size::CONTROL_GAP);
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut search = self.mix.search.clone();
            let (field, cleared) = widgets::clearable_field(ui, &p, "mix_search", &mut search, width, i18n::s("mixing-search"));
            if cleared {
                search.clear();
            }
            self.mix.search = search;
            // Focused on opening: asked again until it has the keys (the
            // popup's first frame only sizes it, and drops a request).
            if ui.data(|d| d.get_temp::<bool>(opened_id)).is_none() {
                if field.has_focus() {
                    ui.data_mut(|d| d.insert_temp(opened_id, true));
                } else {
                    field.request_focus();
                }
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(size::CONTROL_GAP);
            let found = self.found_airfoils();
            if found.is_empty() {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
                ui.painter().text(egui::pos2(rect.left() + size::CELL_PADDING, rect.center().y), egui::Align2::LEFT_CENTER, i18n::s("mixing-popup-none"), egui::FontId::proportional(typeface::BASE), p.pencil);
                return;
            }
            let mut chosen = None;
            if enter {
                chosen = found.iter().map(|&k| self.projects.airfoils()[k].key).find(|&key| self.mix_add_refusal(key).is_none());
            }
            let height = size::CONTROL_HEIGHT * LIST_ROWS.min(found.len()) as f32;
            egui::ScrollArea::vertical().id_salt("mix_add_rows").max_height(height).auto_shrink([false, true]).show_rows(ui, size::CONTROL_HEIGHT, found.len(), |ui, range| {
                for k in range {
                    let Some(airfoil) = self.projects.airfoils().get(found[k]).cloned() else { continue };
                    if self.add_list_row(ui, &p, &airfoil) {
                        chosen = Some(airfoil.key);
                    }
                }
            });
            if let Some(key) = chosen {
                self.choose_airfoil(key);
            }
        });
    }

    /// A row of the Add airfoil list; true where it was clicked.
    fn add_list_row(&mut self, ui: &mut Ui, p: &Palette, airfoil: &std::sync::Arc<spline_airfoil_designer::project::ProjectAirfoil>) -> bool {
        let why = self.mix_add_refusal(airfoil.key);
        let enabled = why.is_none();
        let (row, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), if enabled { Sense::click() } else { Sense::hover() });
        if enabled && response.hovered() {
            ui.painter().rect_filled(row, egui::CornerRadius::same(size::CONTROL_RADIUS), p.raised);
        }
        if enabled && response.has_focus() {
            ui.painter().add(widgets::focus_border(p, row, egui::CornerRadius::same(size::CONTROL_RADIUS)));
        }
        let color = if enabled { p.ink } else { p.disabled };
        let [w, h] = size::PROFILE;
        let x = row.left() + size::CELL_PADDING;
        let outline = self.explorer.outlines.of(airfoil);
        crate::profiles::paint(ui.painter(), Rect::from_min_size(egui::pos2(x, row.center().y - h / 2.0), Vec2::new(w, h)), &outline, color);
        let name = airfoil.outline.display_name();
        let fits = self.mix_fits_of(airfoil.key).len();
        let count = i18n::tf("mixing-popup-fits", &[("count", fits.into())]);
        let font = egui::FontId::proportional(typeface::BASE);
        let count_width = crate::fonts::layout_width(ui, &count, &font);
        let right = row.right() - size::CELL_PADDING;
        ui.painter().text(egui::pos2(right, row.center().y), egui::Align2::RIGHT_CENTER, &count, font.clone(), if enabled { p.pencil } else { p.disabled });
        let at = x + w + size::LABEL_GAP;
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - count_width - size::LABEL_GAP - at).max(0.0));
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(egui::pos2(at, row.center().y - galley.size().y / 2.0), galley, color);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
        match why {
            Some(why) => {
                response.on_hover_text(why);
                false
            }
            None => response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(),
        }
    }

    /// Nothing chosen: the invitation, centred on the sheet: "Add airfoils
    /// to mix", what a mix is, and Add airfoil.
    fn mix_invitation(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let width = size::INVITATION_WIDTH.min(rect.width() - 2.0 * size::INSET).max(0.0);
        let why = self.add_airfoil_why_not();
        let text = why.clone().unwrap_or_else(|| i18n::t("mixing-invitation-text"));
        let galley = ui.painter().layout(text.clone(), egui::FontId::proportional(typeface::BASE), p.pencil, width);
        let heading = i18n::s("mixing-invitation");
        let heading_height = ui.painter().layout_no_wrap(heading.to_string(), egui::FontId::proportional(typeface::DISPLAY), p.ink).size().y;
        let height = heading_height + size::INSET + galley.size().y + size::INSET + size::CONTROL_HEIGHT;
        let top = (rect.center().y - height / 2.0).max(rect.top() + size::INSET);
        let block = Rect::from_min_size(egui::pos2(rect.center().x - width / 2.0, top), Vec2::new(width, height));
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("mix_invitation").max_rect(block).layout(Layout::top_down(Align::Min)));
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(heading).size(typeface::DISPLAY).color(p.ink));
        ui.add_space(size::INSET);
        ui.add(egui::Label::new(galley).selectable(false));
        ui.add_space(size::INSET);
        let button = widgets::push_button_sized(&mut ui, &p, why.is_none(), i18n::s("mixing-add-airfoil"), width);
        let button = match &why {
            Some(why) => button.on_disabled_hover_text(why).on_hover_text(why),
            None => button.on_hover_text(i18n::s("mixing-add-airfoil-tip")),
        };
        self.add_list(&mut ui, &button);
    }
}
