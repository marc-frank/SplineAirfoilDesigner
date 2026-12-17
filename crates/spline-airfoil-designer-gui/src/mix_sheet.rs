//! The Mixing view's body (specification 19.25), framed as the Fitting
//! view's: the sheet (its title row with the mix's name, the profile of the
//! mix over its sources, the legend strip) over the table of the airfoils
//! mixed (a row an airfoil: its profile, name, fit, weight, lock, its max
//! thickness and camber with where they are, its nose radius, remove), past the draggable rule the two views
//! share. Nothing chosen, an invitation to add airfoils takes the sheet's
//! place. The radar chart of the weights stands in the mix column
//! ([`crate::mixing`]).

use std::time::Duration;

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui, Vec2};
use spline_airfoil_designer::formatting::number;

use crate::app::App;
use crate::i18n;
use crate::mixing::Shape;
use crate::radar::{RadarChart, RadarTexts};
use crate::report::{Notice, NoticeAction};
use crate::sheet::Regions;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, Field, NumberFormat};

/// The Add airfoil list: as wide as this, and this many rows in view.
const LIST_WIDTH: f32 = 380.0;
const LIST_ROWS: usize = 12;

/// The weight field's width.
const WEIGHT_WIDTH: f32 = 84.0;

/// The least room of a row's name.
const NAME_MIN: f32 = 60.0;

/// A cell that does not apply: an en dash, as the log's.
const NOT_USED: &str = "\u{2013}";

/// The side of the mark after the name of an airfoil that lies off unit
/// chord.
const MARK: f32 = 14.0;

/// How long a frame measures fits of the table at most (one fit at
/// least): the rows' values come in over the next frames.
const MEASURING: Duration = Duration::from_millis(8);

/// The table's columns of values: the max thickness, where it is, the max
/// camber, where it is, the leading-edge radius.
const VALUES: usize = 5;

/// Which of them a table as wide as it is has room for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    All,
    /// The max thickness and the max camber, without their places and the
    /// radius.
    Largest,
    None,
}

impl Shown {
    fn has(self, k: usize) -> bool {
        match self {
            Shown::All => true,
            Shown::Largest => k == 0 || k == 2,
            Shown::None => false,
        }
    }
}

/// Where the table's columns stand across a row, from `left` to `right`:
/// the name (after the profile where there is room) as wide as the
/// longest, then the fit dropdown (long or short items), the weight, the
/// lock and the values there is room for ([`Shown`]), packed from the left
/// as the log's columns are; what is left over stands before remove at the
/// right edge.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Columns {
    profile: bool,
    short: bool,
    shown: Shown,
    name: (f32, f32),
    fit: (f32, f32),
    weight: (f32, f32),
    lock: (f32, f32),
    values: [Option<(f32, f32)>; VALUES],
    remove: (f32, f32),
}

impl Columns {
    /// The columns of a row from `left` to `right` with a name `name`
    /// wide, a fit dropdown `fit` wide (of long items) and values `widths`
    /// wide, with or without the profile and the values.
    fn build(left: f32, right: f32, name: f32, fit: f32, widths: &[f32; VALUES], profile: bool, shown: Shown) -> Columns {
        let icon = size::CONTROL_HEIGHT;
        let after = |x: (f32, f32), gap: f32, width: f32| (x.1 + gap, x.1 + gap + width);
        let name = (left, left + if profile { size::PROFILE[0] + size::LABEL_GAP } else { 0.0 } + name);
        let fit = after(name, size::LABEL_GAP, fit);
        let weight = after(fit, size::CONTROL_GAP, WEIGHT_WIDTH);
        let lock = after(weight, size::CONTROL_GAP, icon);
        let mut last = lock;
        let mut values = [None; VALUES];
        for k in (0..VALUES).filter(|&k| shown.has(k)) {
            last = after(last, size::INSET, widths[k]);
            values[k] = Some(last);
        }
        Columns { profile, short: false, shown, name, fit, weight, lock, values, remove: (right - icon, right) }
    }

    /// The room the name has after the profile.
    #[cfg(test)]
    fn name_room(&self) -> f32 {
        self.name.1 - self.name.0 - if self.profile { size::PROFILE[0] + size::LABEL_GAP } else { 0.0 }
    }

    /// The room left over before remove.
    fn spare(&self) -> f32 {
        let end = match self.values.iter().flatten().last() {
            Some(last) => last.1 + size::INSET,
            None => self.lock.1 + size::CONTROL_GAP,
        };
        self.remove.0 - end
    }

    /// The columns of rows from `left` to `right` whose names are `name`
    /// wide at most, their fits' items `full` wide at most (`short` the
    /// short ones), the values `widths` wide: the name as wide as the
    /// longest. Where the row is narrow the places and the radius go
    /// first, before a name is cut; then the names are cut, but not below
    /// [`NAME_MIN`]; before that the other values go, then the profile,
    /// and the short items are squeezed last.
    fn of(left: f32, right: f32, name: f32, full: f32, short: f32, widths: &[f32; VALUES]) -> Columns {
        let least = name.min(NAME_MIN);
        for (shown, profile, needed) in [(Shown::All, true, name), (Shown::Largest, true, least), (Shown::None, true, least), (Shown::None, false, least)] {
            let room = Self::build(left, right, 0.0, full, widths, profile, shown).spare();
            if room >= needed {
                return Self::build(left, right, name.min(room), full, widths, profile, shown);
            }
        }
        let room = Self::build(left, right, 0.0, 0.0, widths, false, Shown::None).spare();
        let fit = short.min(room - least).max(size::FIELD_MIN_WIDTH);
        let name = name.min(Self::build(left, right, 0.0, fit, widths, false, Shown::None).spare()).max(0.0);
        Columns { short: true, ..Self::build(left, right, name, fit, widths, false, Shown::None) }
    }
}

/// What a row of the table shows of its airfoil, found once a frame for
/// all rows: every weight is of the others too.
#[derive(Debug, Clone, Copy, Default)]
struct RowFacts {
    /// The fit mixed; none, left out.
    fit: Option<u32>,
    /// The weight and lock as mixed.
    weight: f64,
    locked: bool,
    /// Its weight may be locked (two others stay unlocked).
    may_lock: bool,
    /// Its place in the mix.
    place: usize,
    /// It lies off unit chord and is not aligned.
    off_chord: bool,
}

/// Runs `add` in `rect`, left to right with no spacing, centred on it.
fn place<R>(ui: &mut Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 0.0;
    add(&mut child)
}

/// The span `x` across `row`.
fn span(row: Rect, x: (f32, f32)) -> Rect {
    Rect::from_x_y_ranges(x.0..=x.1, row.y_range())
}

/// A share of the chord in percent: "12.0%".
fn percent(v: f64) -> String {
    i18n::tf("dialogs-percent", &[("percent", number(100.0 * v, ".1f").into())])
}

/// A leading-edge radius in chords: "0.0158", or "sharp".
fn radius(v: f64) -> String {
    crate::mixing::radius_text(v, ".4f")
}

impl Shape {
    /// The table's values of it, as its columns show them. A symmetric
    /// airfoil has no place of its max camber.
    fn cells(&self) -> [Option<String>; VALUES] {
        let (t, c) = (self.thickness, self.camber);
        [t.map(|v| percent(v.0)), t.map(|v| percent(v.1)), c.map(|v| percent(v.0)), c.filter(|v| v.0 != 0.0).map(|v| percent(v.1)), self.radius.map(radius)]
    }
}

impl App {
    /// Starts a frame of the Mixing view: the mix brought up to date with
    /// the project, and this frame's changes and pointer not yet seen.
    pub fn begin_mix_frame(&mut self) {
        self.mix.changed = false;
        self.mix.gesture = Default::default();
        self.mix.hover_now = None;
        self.refresh_mix();
    }

    /// The body in Mixing, split as Fitting's: the mix's sheet over the
    /// table of its airfoils, past the rule the two views share (the
    /// table hidden with the log, Ctrl+Shift+E). The fitting body's
    /// per-frame resets happen here too (its readouts and the log's row
    /// under the pointer are not on screen).
    pub fn mix_body(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.frame)).show(ui, |ui| {
            let body = ui.max_rect();
            let window = ui.ctx().content_rect().width();
            let mut regions = Regions { body, ..Default::default() };
            self.convergence_seen = None;
            self.explorer.hovered_row = None;
            self.explorer.follow.frame_done(false);
            self.explorer.points_rect = Rect::NOTHING;
            self.explorer.points_have_keys = false;
            self.probe.settle();
            let mut table_add = None;
            let sheet = self.split_body(ui, body, &mut regions, |app, ui, rect| table_add = app.mix_table(ui, rect));
            let invitation_add = self.mix_sheet(ui, sheet, &mut regions);
            // One Add airfoil list, under the button that opened it (the
            // invitation's, or the table's once an airfoil is chosen).
            if invitation_add.as_ref().is_some_and(|b| b.clicked()) {
                self.mix.add_from_invitation = true;
            } else if table_add.as_ref().is_some_and(|b| b.clicked()) {
                self.mix.add_from_invitation = false;
            }
            // Neither on screen (the invitation gone with the first airfoil
            // chosen, the table hidden): where the list was, while open.
            let button = if self.mix.add_from_invitation { invitation_add.or(table_add) } else { table_add.or(invitation_add) };
            self.add_list(ui, button.as_ref());
            // Where the body is, for what reads it in either mode (the drop
            // overlay, View > Report column): the report column would fit
            // as it would in Fitting.
            regions.column_fits = self.report_column_width(regions.sheet.width(), window).is_some();
            self.regions = regions;
            if self.mix.hover_now != self.mix.hovered {
                self.mix.hovered = self.mix.hover_now;
                ui.ctx().request_repaint();
            }
        });
    }

    /// The sheet: the title row, then the profile of the mix over the
    /// legend strip, or the invitation while nothing is chosen (its Add
    /// airfoil button, which opens the list).
    fn mix_sheet(&mut self, ui: &mut Ui, rect: Rect, regions: &mut Regions) -> Option<egui::Response> {
        let p = self.palette.clone();
        regions.sheet = rect;
        let title = Rect::from_min_size(rect.min, Vec2::new(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        regions.title = title;
        self.mix_title_row(ui, title);
        ui.painter().hline(title.x_range(), title.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let below = Rect::from_min_max(egui::pos2(rect.left(), title.bottom()), rect.max);
        if below.height() < 1.0 {
            return None;
        }
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            regions.profile = below;
            ui.painter().rect_filled(below, 0.0, p.sheet);
            return Some(self.mix_invitation(ui, below));
        }
        let strip = size::BAR_HEIGHT.min(below.height());
        let profile = Rect::from_min_max(below.min, egui::pos2(below.right(), below.bottom() - strip));
        let legend = Rect::from_min_max(egui::pos2(below.left(), profile.bottom()), below.max);
        regions.profile = profile;
        regions.legend = legend;
        self.mix_profile(ui, profile);
        ui.painter().hline(legend.x_range(), legend.top() + 0.5, egui::Stroke::new(1.0, p.rule));
        self.legend_strip(ui, legend, true);
        // The toggles' choices are Fitting's too.
        self.main_plot.take_display(&self.mix.plot);
        None
    }

    /// The title row: the mix's name in Title Bold (what it is made of on
    /// hover), how many airfoils it mixes or the stored mix adjusted in
    /// pencil; at the right Export (the mix, as File's exports in Mixing),
    /// before it New mix while there is one to let go, and before that,
    /// while a stored mix is adjusted, Stop adjusting.
    fn mix_title_row(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.frame);
        let mut row = ui.new_child(egui::UiBuilder::new().id_salt("mix_title").max_rect(rect.shrink2(Vec2::new(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(rect.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::LABEL_GAP;
        let right = row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            let why = self.mix_why_not();
            let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-export-tip"));
            self.export_menu(ui, why.is_none(), &tip);
            // In words: the plus under it adds an airfoil to this mix.
            if !(self.mix.chosen.is_empty() && self.mix.missing.is_empty()) && widgets::push_button(ui, &p, true, i18n::s("mixing-new")).on_hover_text(i18n::s("mixing-new-tip")).clicked() {
                self.new_mix();
            }
            if let Some(a) = self.mix.adjusting {
                let tip = i18n::tf("mixing-stop-adjusting-tip", &[("run", a.run.into())]);
                if widgets::named_icon_button(ui, &p, Glyph::Cross, true, i18n::s("mixing-stop-adjusting"), &tip).clicked() {
                    self.stop_adjusting();
                }
            }
            ui.min_rect().width()
        });
        let room = (rect.width() - 2.0 * size::INSET - right.inner - size::LABEL_GAP).max(0.0);
        let mut left = row.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(row.max_rect().min, Vec2::new(room, row.max_rect().height()))).layout(Layout::left_to_right(Align::Center)),
        );
        left.spacing_mut().item_spacing.x = size::LABEL_GAP;
        let words = match self.mix.adjusting {
            Some(a) => i18n::tf("mixing-title-adjusting", &[("run", a.run.into())]),
            None if self.mix.chosen.is_empty() => String::new(),
            None => i18n::tf("mixing-title-count", &[("airfoils", self.mix_active().len().into())]),
        };
        let title_font = crate::fonts::bold_id(typeface::TITLE);
        let base = egui::FontId::proportional(typeface::BASE);
        let words_width = if words.is_empty() { 0.0 } else { crate::fonts::layout_width(&left, &words, &base) + size::LABEL_GAP };
        let name = self.mix_name();
        let composition = self.mix_composition();
        left.scope(|ui| {
            ui.set_max_width((room - words_width).max(0.0));
            let label = ui.add(egui::Label::new(RichText::new(name).font(title_font).color(p.ink)).truncate());
            if !composition.is_empty() {
                label.on_hover_text(&composition);
            }
        });
        if !words.is_empty() {
            left.add(egui::Label::new(RichText::new(words).color(p.pencil)).truncate());
        }
    }

    /// The profile of the mix: the Fitting view's profile, the mix as its
    /// curve and the fits mixed under it, the one lit (its row or spoke
    /// under the pointer, or its own line) in ink. A source line under the
    /// pointer lights its row and its spoke.
    fn mix_profile(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        self.plot_mix();
        let active = self.mix_active();
        self.mix.plot.compared_ink = self.mix.hovered.and_then(|i| active.iter().position(|&(k, _)| k == i));
        if rect.height() < 1.0 {
            return;
        }
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut inside = ui.new_child(egui::UiBuilder::new().id_salt("mix_profile").max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        self.mix.plot.show(&mut inside, &p, self.zoom_ms, &crate::plots::ProfileFacts::default());
        if let Some(k) = self.mix.plot.drawn.compared_hover {
            self.mix.hover_now = active.get(k).map(|&(i, _)| i);
        }
    }

    /// The radar chart of the weights of the airfoils mixed, in `rect` of
    /// the mix column; a note where fewer than two are. A spoke under the
    /// pointer lights its row and its source line.
    pub(crate) fn mix_chart(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        self.mix.lit_spoke = None;
        self.mix.chart_rects = None;
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        let active = self.mix_weights();
        if active.len() < 2 {
            crate::plots::centred_hint(ui.painter(), rect, i18n::s("mixing-needs-two"), p.pencil, 0.0);
            return;
        }
        let names: Vec<String> = active.iter().map(|m| self.mix.chosen[m.0].name.clone()).collect();
        let handles: Vec<String> = names.iter().map(|n| i18n::tf("mixing-handle", &[("name", n.as_str().into())])).collect();
        let mut weights: Vec<f64> = active.iter().map(|m| m.2).collect();
        let locked: Vec<bool> = active.iter().map(|m| m.3).collect();
        let highlight = self.mix.hovered.and_then(|i| active.iter().position(|m| m.0 == i));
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
        self.mix.chart_rects = Some((r.rect, r.drawn));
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
            self.mix.hover_now = Some(active[k].0);
        }
        self.mix.lit_spoke = r.hovered.or(highlight);
    }

    /// The table of the airfoils in the mix, under the sheet as the log is
    /// in Fitting: its bar row (the title, the count, Add airfoil and the
    /// chevron that hides it), the notices, the heads, then a row an
    /// airfoil in the chart's order. Add airfoil's button, which opens the
    /// list.
    fn mix_table(&mut self, ui: &mut Ui, rect: Rect) -> Option<egui::Response> {
        let p = self.palette.clone();
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(bar, 0.0, p.frame);
        let add = self.mix_table_bar(ui, bar);
        let below = Rect::from_min_max(egui::pos2(rect.left(), bar.bottom()), rect.max);
        if below.height() < 1.0 {
            return Some(add);
        }
        ui.painter().rect_filled(below, 0.0, p.sheet);
        let mut table = ui.new_child(egui::UiBuilder::new().id_salt("mix_table").max_rect(below).layout(Layout::top_down(Align::Min)));
        table.set_clip_rect(below.intersect(ui.clip_rect()));
        table.spacing_mut().item_spacing.y = 0.0;
        let ui = &mut table;
        self.mix_notices(ui, below);
        let (full, short) = self.fit_item_widths(ui);
        let facts = self.row_facts();
        let heads = ["mixing-head-thickness", "mixing-head-thickness-at", "mixing-head-camber", "mixing-head-camber-at", "mixing-head-radius"].map(i18n::s);
        let font = egui::FontId::proportional(typeface::BASE);
        let measure = |t: &str| crate::fonts::layout_width(ui, t, &font);
        // As wide as the widest value there is: "100.0%", a radius.
        let (share, length) = (measure(&percent(1.0)), measure(&radius(0.0)).max(measure(&radius(0.1))));
        let name = self.name_width(ui, &facts);
        let columns = |heads: &[(Vec<String>, f32); VALUES]| {
            let widths: [f32; VALUES] = std::array::from_fn(|k| heads[k].1.max(if k == 4 { length } else { share }).ceil());
            Columns::of(below.left() + size::INSET, below.right() - size::INSET, name, full, short, &widths)
        };
        // On one line each where the table has the room for all of them,
        // else broken where they are narrowest, as the log's.
        let mut heads_lines = heads.map(|h| (vec![h.to_string()], measure(h)));
        let mut cols = columns(&heads_lines);
        if cols.shown != Shown::All {
            heads_lines = heads.map(|h| crate::log::head_lines(h, &measure));
            cols = columns(&heads_lines);
        }
        let lines = heads_lines.map(|h| h.0);
        // The heads, on the frame as the log's, a rule under them.
        let (head, _) = ui.allocate_exact_size(Vec2::new(below.width(), size::HEAD_HEIGHT), Sense::hover());
        self.mix_heads(ui, head, &cols, &lines);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            let rows = Rect::from_min_max(egui::pos2(below.left(), head.bottom()), below.max);
            crate::plots::centred_hint(ui.painter(), rows, i18n::s("mixing-state-empty"), p.pencil, size::INSET);
            return Some(add);
        }
        egui::ScrollArea::vertical().id_salt("mix_rows").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut remove = None;
            let many = facts.iter().filter(|f| f.fit.is_some()).count() >= 2;
            // The rows in view, and one past either end for Tab to reach.
            let in_view = ui.clip_rect().expand(size::BAR_HEIGHT);
            let mut measuring = MEASURING;
            for (i, of_row) in facts.iter().enumerate() {
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
                if !in_view.intersects(row) {
                    continue;
                }
                let pointer = ui.rect_contains_pointer(row);
                if pointer {
                    self.mix.hover_now = Some(i);
                }
                let lit = pointer || self.mix.hovered == Some(i);
                if let Some(fill) = crate::log::row_fill(&p, i, false, lit) {
                    ui.painter().rect_filled(row, 0.0, fill);
                }
                if self.airfoil_row(ui, row, i, cols, lit, of_row, many, &mut measuring) {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                self.remove_chosen(i);
            }
            let mut remove = None;
            for k in 0..self.mix.missing.len() {
                let index = self.mix.chosen.len() + k;
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
                if let Some(fill) = crate::log::row_fill(&p, index, false, ui.rect_contains_pointer(row)) {
                    ui.painter().rect_filled(row, 0.0, fill);
                }
                if self.missing_row(ui, row, k, cols) {
                    remove = Some(k);
                }
            }
            if let Some(k) = remove {
                self.remove_missing(k);
            }
        });
        Some(add)
    }

    /// The table's bar row: "Airfoils" in Base Bold and its count in
    /// pencil ("3 airfoils, 1 left out"); at the right Add airfoil and,
    /// apart, the chevron that hides the table (as the log's). Add
    /// airfoil's button.
    fn mix_table_bar(&mut self, ui: &mut Ui, bar: Rect) -> egui::Response {
        let p = self.palette.clone();
        let mut row = ui.new_child(egui::UiBuilder::new().id_salt("mix_table_bar").max_rect(bar.shrink2(Vec2::new(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(bar.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::LABEL_GAP;
        let mut add = None;
        let right = row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronDown, i18n::s("mixing-hide-table")).clicked() {
                self.set_explorer_visible(false);
            }
            ui.add_space(size::LABEL_GAP - size::CONTROL_GAP);
            let why = self.add_airfoil_why_not();
            let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-add-airfoil-tip"));
            add = Some(widgets::named_icon_button(ui, &p, Glyph::Plus, why.is_none(), i18n::s("mixing-add-airfoil"), &tip));
            ui.min_rect().width()
        });
        let room = (bar.width() - 2.0 * size::INSET - right.inner - size::LABEL_GAP).max(0.0);
        let mut left = row.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(row.max_rect().min, Vec2::new(room, row.max_rect().height()))).layout(Layout::left_to_right(Align::Center)),
        );
        left.spacing_mut().item_spacing.x = size::LABEL_GAP;
        left.add(egui::Label::new(RichText::new(i18n::s("mixing-airfoils")).font(crate::fonts::bold_id(typeface::BASE)).color(p.ink)).selectable(false));
        let listed = self.mix.chosen.len() + self.mix.missing.len();
        if listed > 0 {
            let out = self.mix_unfitted().len() + self.mix.missing.len();
            let count = i18n::tf("mixing-table-count", &[("airfoils", listed.into()), ("out", out.into())]);
            left.add(egui::Label::new(RichText::new(count).color(p.pencil)).truncate().selectable(false));
        }
        // How many of the airfoils mixed lie off unit chord, in alert as
        // the mix takes them so: the mark of their rows, and what to do on
        // hover.
        let off = match self.current_mix() {
            Some(Ok(mix)) => mix.off_chord.iter().filter(|o| **o).count(),
            _ => 0,
        };
        if off > 0 {
            let words = i18n::tf("mixing-off-chord", &[("count", off.into())]);
            let (mark, response) = left.allocate_exact_size(Vec2::splat(MARK), Sense::hover());
            Glyph::Align.paint(left.painter(), mark.center(), MARK, p.alert);
            response.on_hover_text(i18n::s("mixing-off-chord-tip"));
            left.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            left.add(egui::Label::new(RichText::new(words).color(p.ink)).truncate().selectable(false)).on_hover_text(i18n::s("mixing-off-chord-tip"));
        }
        add.expect("the Add airfoil button")
    }

    /// The table's notices, over its heads: the fits a stored mix named
    /// that are gone; the airfoils without a fit of the group and the
    /// sources gone from the project, with Remove them; the fits whose
    /// continuity the mix does not keep ([`Self::rough_fits`]).
    fn mix_notices(&mut self, ui: &mut Ui, area: Rect) {
        let p = self.palette.clone();
        let margin = egui::Margin { left: size::INSET as i8, right: size::INSET as i8, top: size::LABEL_GAP as i8, bottom: size::LABEL_GAP as i8 };
        let width = area.width();
        let gone: Vec<String> = self.mix.chosen.iter().filter(|c| c.gone.is_some()).map(|c| c.name.clone()).collect();
        if let (false, Some(a)) = (gone.is_empty(), self.mix.adjusting) {
            let text = i18n::tf("mixing-gone", &[("n", gone.len().into()), ("names", gone.join(", ").into()), ("run", a.run.into())]);
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(width - 2.0 * size::INSET);
                crate::report::notice_block(ui, &p, &Notice { text, actions: vec![] }, Some(3));
            });
        }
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
            let action = egui::Frame::new()
                .inner_margin(margin)
                .show(ui, |ui| {
                    ui.set_width(width - 2.0 * size::INSET);
                    crate::report::notice_block(ui, &p, &notice, Some(3))
                })
                .inner;
            if action == Some(NoticeAction::RemoveUnfitted) {
                self.remove_unfitted();
            }
        }
        let (rough, best) = self.rough_fits();
        if !rough.is_empty() {
            let text = i18n::tf("mixing-rough", &[("n", rough.len().into()), ("best", format!("C{best}").into()), ("names", rough.join(", ").into())]);
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(width - 2.0 * size::INSET);
                crate::report::notice_block(ui, &p, &Notice { text, actions: vec![] }, Some(3));
            });
        }
    }

    /// The airfoils mixed whose fits are not joined so that a mix keeps it
    /// ([`spline_airfoil_designer::mixing::keeps_continuity`]), and the
    /// order of C continuity that would be. None with fewer than two
    /// airfoils mixed: one alone is its fit.
    fn rough_fits(&mut self) -> (Vec<String>, usize) {
        let (keeps, degree) = match self.current_mix() {
            Some(Ok(mix)) if mix.keeps.len() >= 2 => (mix.keeps.clone(), mix.fit.degree),
            _ => return (vec![], 0),
        };
        let active = self.mix_active();
        let rough = active.iter().zip(keeps).filter(|(_, keeps)| !keeps).map(|(&(i, _), _)| self.mix.chosen[i].name.clone()).collect();
        (rough, spline_airfoil_designer::mixing::best_order(degree))
    }

    /// The table's heads in `rect` on the frame, in the log's style: Base
    /// ink on one line where there is room for all, else on up to two, left
    /// over text and right over numbers, a 16-point rule between them; the lock and remove have none. Not
    /// sorted: the rows keep the spokes' order.
    fn mix_heads(&self, ui: &Ui, rect: Rect, cols: &Columns, values: &[Vec<String>; VALUES]) {
        let p = &self.palette;
        ui.painter().rect_filled(rect, 0.0, p.frame);
        let font = egui::FontId::proportional(typeface::BASE);
        let line = typeface::BASE_LINE;
        let mut heads: Vec<(Vec<String>, f32, bool)> = vec![
            (vec![i18n::t("mixing-head-airfoil")], cols.name.0, false),
            (vec![i18n::t("mixing-head-fit")], cols.fit.0 + size::CELL_PADDING, false),
            (vec![i18n::t("mixing-head-weight")], cols.weight.0 + size::CELL_PADDING, false),
        ];
        let mut dividers = vec![cols.fit.0 - size::LABEL_GAP / 2.0, cols.weight.0 - size::CONTROL_GAP / 2.0];
        for (lines, x) in values.iter().zip(cols.values) {
            if let Some((left, right)) = x {
                heads.push((lines.clone(), right, true));
                dividers.push(left - size::INSET / 2.0);
            }
        }
        for (lines, x, right) in heads {
            // Two lines stand in the middle; one where the second would.
            let n = lines.len() as f32;
            let top = rect.center().y + line * (1.0 - n);
            let mut whole = Rect::NOTHING;
            for (k, text) in lines.iter().enumerate() {
                let y = top + line * (k as f32 + 0.5);
                let align = if right { egui::Align2::RIGHT_CENTER } else { egui::Align2::LEFT_CENTER };
                whole = whole.union(ui.painter().text(egui::pos2(x, y), align, text, font.clone(), p.ink));
            }
            let response = ui.interact(whole, ui.scope_id().with(("mix_head", x as i32)), Sense::hover());
            let name = lines.join(" ");
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
        }
        let half = size::HEAD_DIVIDER / 2.0;
        for x in dividers {
            ui.painter().vline(x.round() + 0.5, egui::Rangef::new(rect.center().y - half, rect.center().y + half), egui::Stroke::new(1.0, p.rule));
        }
    }

    /// What every chosen airfoil's row shows ([`RowFacts`]), in their order.
    fn row_facts(&mut self) -> Vec<RowFacts> {
        let mut facts: Vec<RowFacts> = self.mix.chosen.iter().map(|c| RowFacts { weight: c.weight, locked: c.locked, ..Default::default() }).collect();
        let mixed = self.mix_weights();
        let locked: Vec<bool> = mixed.iter().map(|m| m.3).collect();
        for (k, &(i, fit, weight, lock)) in mixed.iter().enumerate() {
            facts[i] = RowFacts { fit: Some(fit), weight, locked: lock, may_lock: lock || crate::radar::may_lock(&locked, k), place: k, ..Default::default() };
        }
        // The mix's fits are the same airfoils', in the same order.
        if let Some(Ok(mix)) = self.current_mix() {
            for (k, m) in mixed.iter().enumerate() {
                facts[m.0].off_chord = mix.off_chord[k];
            }
        }
        facts
    }

    /// The names' width: of the longest name of the rows, with the lamp
    /// of one left out before it or the mark of one off unit chord after.
    fn name_width(&self, ui: &Ui, facts: &[RowFacts]) -> f32 {
        let font = egui::FontId::proportional(typeface::BASE);
        let lamp = size::LAMP + size::CONTROL_GAP;
        let more = |f: &RowFacts| match (f.fit, f.off_chord) {
            (None, _) => lamp,
            (_, true) => size::CONTROL_GAP + MARK,
            _ => 0.0,
        };
        let chosen = self.mix.chosen.iter().zip(facts).map(|(c, f)| (c.name.as_str(), more(f)));
        let missing = self.mix.missing.iter().map(|s| (s.name.as_str(), lamp));
        chosen.chain(missing).map(|(name, more)| crate::fonts::layout_width(ui, name, &font) + more).fold(0.0, f32::max).ceil()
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
    pub(crate) fn fit_items(&self, i: usize, short: bool) -> Vec<(u32, String)> {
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

    /// The value cells of a row: each a label of the toolkit's
    /// (selectable), right-aligned in its column; a pencil en dash where
    /// there is none.
    fn value_cells(ui: &mut Ui, p: &Palette, row: Rect, cols: &Columns, shape: &Shape, salt: impl std::hash::Hash + std::fmt::Debug + Copy) {
        if cols.shown == Shown::None {
            return;
        }
        for (k, (value, x)) in shape.cells().into_iter().zip(cols.values).enumerate() {
            let Some(x) = x else { continue };
            let mut cell = ui.new_child(egui::UiBuilder::new().id_salt(("mix_value", k, salt)).max_rect(span(row, x)).layout(Layout::right_to_left(Align::Center)));
            let label = match value {
                Some(v) => egui::Label::new(RichText::new(v).color(p.ink)).selectable(true),
                None => egui::Label::new(RichText::new(NOT_USED).color(p.pencil)).selectable(false),
            };
            cell.add(label.extend());
        }
    }

    /// A row of the table: the profile, the name, the fit, the weight, the
    /// lock, the values of the fit mixed and remove. One without a fit of
    /// the group is dimmed after an alert lamp, left out of the mix; one
    /// off unit chord has an alert mark after its name. `lit`: its row, spoke or
    /// source line is under the pointer (its profile in ink). `many`: two
    /// airfoils or more are mixed. `measuring`: the time this frame has
    /// left to measure fits. True where remove was clicked.
    #[allow(clippy::too_many_arguments)]
    fn airfoil_row(&mut self, ui: &mut Ui, row: Rect, i: usize, cols: Columns, lit: bool, facts: &RowFacts, many: bool, measuring: &mut Duration) -> bool {
        let p = self.palette.clone();
        let c = self.mix.chosen[i].clone();
        // The weight and lock as mixed (settled), the user's for one left
        // out.
        let RowFacts { fit, weight: mixed, locked, .. } = *facts;
        let active = fit.is_some();
        let [w, h] = size::PROFILE;
        let control = |x: (f32, f32)| Rect::from_x_y_ranges(x.0..=x.1, egui::Rangef::new(row.center().y - size::CONTROL_HEIGHT / 2.0, row.center().y + size::CONTROL_HEIGHT / 2.0));
        let mut x = cols.name.0;
        if cols.profile {
            let outline = self.projects.airfoil_arc(c.airfoil).cloned().map(|a| self.explorer.outlines.of(&a));
            if let Some(outline) = outline {
                let color = match (active, lit) {
                    (false, _) => p.disabled,
                    (true, true) => p.ink,
                    (true, false) => p.pencil,
                };
                crate::profiles::paint(ui.painter(), Rect::from_min_size(egui::pos2(x, row.center().y - h / 2.0), Vec2::new(w, h)), &outline, color);
            }
            x += w + size::LABEL_GAP;
        }
        // The name, after the lamp of one left out.
        if !active {
            Glyph::LampMissed.paint(ui.painter(), egui::pos2(x + size::LAMP / 2.0, row.center().y), size::LAMP, p.alert);
            x += size::LAMP + size::CONTROL_GAP;
        }
        let marked = active && facts.off_chord;
        let room = (cols.name.1 - x - if marked { size::CONTROL_GAP + MARK } else { 0.0 }).max(0.0);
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
        if marked {
            let mark = Rect::from_center_size(egui::pos2(name_rect.right() + size::CONTROL_GAP + MARK / 2.0, row.center().y), Vec2::splat(MARK));
            Glyph::Align.paint(ui.painter(), mark.center(), MARK, p.alert);
            let response = ui.interact(mark, ui.make_persistent_id(("mix_off_chord", c.airfoil.0)), Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, i18n::s("mixing-off-chord-row")));
            response.on_hover_text(i18n::s("mixing-off-chord-tip"));
        }
        // The fit.
        let fit_rect = control(cols.fit);
        let items = self.fit_items(i, cols.short);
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
        let typed = place(ui, control(cols.weight), ("mix_weight", c.airfoil.0), |ui| {
            ui.add_enabled_ui(editable, |ui| widgets::number_field(ui, &p, ("mix_weight", c.airfoil.0), &mut value, (0.0, 1.0), field, &fmt)).inner
        });
        if typed && editable {
            self.set_mix_weight(i, value);
        }
        // The lock: refused where it would leave fewer than two unlocked.
        let lock_name = i18n::tf("mixing-lock", &[("name", c.name.as_str().into())]);
        let refused = match &why_out {
            Some(why) => Some(why.clone()),
            None => (!facts.may_lock).then(|| i18n::t("mixing-lock-refused")),
        };
        let clicked = place(ui, control(cols.lock), ("mix_lock", c.airfoil.0), |ui| match &refused {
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
        // What the fit mixed measures, in chords: blank until it is
        // measured, in one of the next frames.
        let shape = if active && cols.shown != Shown::None { self.mixed_shape(facts.place, measuring) } else { Some(Shape::default()) };
        match shape {
            Some(shape) => Self::value_cells(ui, &p, row, &cols, &shape, ("chosen", c.airfoil.0)),
            None => ui.ctx().request_repaint(),
        }
        // Remove.
        let remove_name = i18n::tf("mixing-remove", &[("name", c.name.as_str().into())]);
        place(ui, control(cols.remove), ("mix_remove", c.airfoil.0), |ui| widgets::named_icon_button(ui, &p, Glyph::Delete, true, &remove_name, i18n::s("mixing-remove-tip"))).clicked()
    }

    /// A row of a source of the stored mix being adjusted whose airfoil
    /// the project no longer holds: as a row without a fit of the group,
    /// its name dimmed after the alert lamp, its controls not available
    /// but remove. True where remove was clicked.
    fn missing_row(&mut self, ui: &mut Ui, row: Rect, k: usize, cols: Columns) -> bool {
        let p = self.palette.clone();
        let source = self.mix.missing[k].clone();
        let why = i18n::t("mixing-missing-row");
        let control = |x: (f32, f32)| Rect::from_x_y_ranges(x.0..=x.1, egui::Rangef::new(row.center().y - size::CONTROL_HEIGHT / 2.0, row.center().y + size::CONTROL_HEIGHT / 2.0));
        let mut x = cols.name.0;
        if cols.profile {
            x += size::PROFILE[0] + size::LABEL_GAP;
        }
        Glyph::LampMissed.paint(ui.painter(), egui::pos2(x + size::LAMP / 2.0, row.center().y), size::LAMP, p.alert);
        x += size::LAMP + size::CONTROL_GAP;
        let mut job = egui::text::LayoutJob::simple_singleline(source.name.clone(), egui::FontId::proportional(typeface::BASE), p.disabled);
        job.wrap = egui::text::TextWrapping::truncate_at_width((cols.name.1 - x).max(0.0));
        let galley = ui.painter().layout_job(job);
        let name_rect = Rect::from_min_size(egui::pos2(x, row.center().y - galley.size().y / 2.0), galley.size());
        ui.painter().galley(name_rect.min, galley, p.disabled);
        let name_response = ui.interact(name_rect, ui.make_persistent_id(("mix_missing_name", k)), Sense::hover());
        name_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &source.name));
        name_response.on_hover_text(&why);
        let fit_rect = control(cols.fit);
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
        place(ui, control(cols.weight), ("mix_missing_weight", k), |ui| ui.add_enabled_ui(false, |ui| widgets::number_field(ui, &p, ("mix_missing_weight", k), &mut value, (0.0, 1.0), field, &fmt)));
        let lock_name = i18n::tf("mixing-lock", &[("name", source.name.as_str().into())]);
        place(ui, control(cols.lock), ("mix_missing_lock", k), |ui| widgets::named_icon_button(ui, &p, Glyph::Lock, false, &lock_name, &why));
        Self::value_cells(ui, &p, row, &cols, &Shape::default(), ("missing", k));
        let remove_name = i18n::tf("mixing-remove", &[("name", source.name.as_str().into())]);
        place(ui, control(cols.remove), ("mix_missing_remove", k), |ui| widgets::named_icon_button(ui, &p, Glyph::Delete, true, &remove_name, i18n::s("mixing-remove-tip"))).clicked()
    }

    /// Why Add airfoil is not available: no project, or no fits.
    pub fn add_airfoil_why_not(&self) -> Option<String> {
        if self.projects.file.is_none() {
            return Some(i18n::t("mixing-why-no-project"));
        }
        if self.mix_group().is_none() {
            return Some(i18n::t("mixing-why-no-fits"));
        }
        None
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
    /// airfoils are added, also where no button is on screen any more
    /// (where the last one was); Enter in the search adds the first that
    /// can be.
    fn add_list(&mut self, ui: &mut Ui, button: Option<&egui::Response>) {
        let p = self.palette.clone();
        // One list whichever button opened it (the invitation's, then the
        // table's once an airfoil is chosen), so it stays open meanwhile.
        let popup_id = egui::Id::unique("mix_add_list");
        let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let opened_id = popup_id.with("opened");
        if !open {
            ui.data_mut(|d| d.remove::<bool>(opened_id));
        }
        let (popup, anchor) = match (button, self.mix.add_anchor) {
            (Some(button), _) => (egui::Popup::from_toggle_button_response(button), button.rect),
            (None, Some(anchor)) if open => (egui::Popup::new(popup_id, ui.ctx().clone(), anchor, ui.layer_id()).open_memory(None), anchor),
            _ => return,
        };
        self.mix.add_anchor = Some(anchor);
        let frame = egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(size::CONTROL_GAP as i8));
        popup.id(popup_id).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            let width = LIST_WIDTH.max(anchor.width() - 2.0 * size::CONTROL_GAP);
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
    /// to mix", what a mix is, and Add airfoil, whose button it gives.
    fn mix_invitation(&mut self, ui: &mut Ui, rect: Rect) -> egui::Response {
        let p = self.palette.clone();
        let width = size::INVITATION_WIDTH.min(rect.width() - 2.0 * size::INSET).max(0.0);
        let why = self.add_airfoil_why_not();
        let text = why.clone().unwrap_or_else(|| i18n::t("mixing-invitation-text"));
        let galley = ui.painter().layout(text.clone(), egui::FontId::proportional(typeface::BASE), p.pencil, width);
        let heading = i18n::s("mixing-invitation");
        let heading_height = ui.painter().layout_no_wrap(heading.to_string(), egui::FontId::proportional(typeface::DISPLAY), p.ink).size().y;
        let stored = self.stored_mixes();
        let more = if stored.is_empty() { 0.0 } else { size::LABEL_GAP + size::CONTROL_HEIGHT };
        let height = heading_height + size::INSET + galley.size().y + size::INSET + size::CONTROL_HEIGHT + more;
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
        // A project with stored mixes: the list of them, to adjust one.
        if !stored.is_empty() {
            ui.add_space(size::LABEL_GAP);
            let open = widgets::push_button_sized(&mut ui, &p, true, i18n::s("mixing-open-stored"), width).on_hover_text(i18n::s("mixing-open-stored-tip"));
            self.stored_list(&open, &stored, width);
        }
        match &why {
            Some(why) => button.on_disabled_hover_text(why).on_hover_text(why),
            None => button.on_hover_text(i18n::s("mixing-add-airfoil-tip")),
        }
    }

    /// The stored mixes under `button`, newest first; the one clicked is
    /// opened (Adjust mix).
    fn stored_list(&mut self, button: &egui::Response, stored: &[(u32, String)], width: f32) {
        let p = self.palette.clone();
        let mut chosen = None;
        egui::Popup::menu(button).style(crate::app::menu_items_style(&p)).show(|ui| {
            ui.set_width(width);
            let items: Vec<String> = stored.iter().map(|(run, name)| i18n::tf("mixing-stored-item", &[("name", name.replace('&', "&&").into()), ("run", (*run).into())])).collect();
            let entries: Vec<(&str, &str)> = items.iter().map(|t| (t.as_str(), "")).collect();
            let m = crate::app::MenuLayout::of(ui, &entries);
            egui::ScrollArea::vertical().id_salt("mix_stored").max_height(size::CONTROL_HEIGHT * LIST_ROWS as f32).show(ui, |ui| {
                for (entry, (run, _)) in entries.iter().zip(stored) {
                    if m.item_why(ui, &p, *entry, None) {
                        chosen = Some(*run);
                    }
                }
            });
        });
        if let Some(run) = chosen {
            self.adjust_mix(run);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The columns are packed from the left, the name as wide as the
    /// longest, what is left over before remove at the right edge; a
    /// narrowing table gives up the places and the radius first, then cuts
    /// the names, then gives up the other values, then the profile, and
    /// only then shortens the fit items.
    #[test]
    fn the_table_drops_columns_as_it_narrows() {
        let (name, full, short, widths) = (90.0, 200.0, 110.0, &[60.0; VALUES]);
        let wide = Columns::of(0.0, 1400.0, name, full, short, widths);
        assert!(wide.shown == Shown::All && wide.profile && !wide.short, "{wide:?}");
        assert_eq!(wide.name_room(), name, "the name as wide as the longest");
        assert_eq!(wide.fit.0, wide.name.1 + size::LABEL_GAP, "the fit after the name");
        assert!(wide.weight.0 > wide.fit.1 && wide.lock.0 > wide.weight.1);
        let mut last = wide.lock.1;
        for x in wide.values {
            let x = x.expect("every value where there is room");
            assert_eq!((x.0 - last, x.1 - x.0), (size::INSET, 60.0));
            last = x.1;
        }
        assert_eq!(wide.remove.1, 1400.0, "remove at the right edge");
        assert!(wide.spare() > 400.0, "what is left over stands before remove: {wide:?}");
        // As wide as the name at its least needs.
        let need = |name: f32, shown: Shown, profile: bool| 2000.0 - Columns::build(0.0, 2000.0, name, full, widths, profile, shown).spare();
        let c = Columns::of(0.0, need(name, Shown::All, true), name, full, short, widths);
        assert!(c.shown == Shown::All && c.name_room() == name, "{c:?}");
        let c = Columns::of(0.0, need(name, Shown::All, true) - 1.0, name, full, short, widths);
        assert!(c.shown == Shown::Largest && c.name_room() == name, "the places and the radius go before a name is cut: {c:?}");
        let c = Columns::of(0.0, need(NAME_MIN, Shown::Largest, true), name, full, short, widths);
        assert!(c.shown == Shown::Largest && c.profile && c.name_room() == NAME_MIN, "then the name is cut, to its least: {c:?}");
        let c = Columns::of(0.0, need(NAME_MIN, Shown::Largest, true) - 1.0, name, full, short, widths);
        assert!(c.shown == Shown::None && c.profile && !c.short, "then the other values go: {c:?}");
        let c = Columns::of(0.0, need(NAME_MIN, Shown::None, true) - 1.0, name, full, short, widths);
        assert!(c.shown == Shown::None && !c.profile && !c.short, "then the profile: {c:?}");
        let c = Columns::of(0.0, need(NAME_MIN, Shown::None, false) - 1.0, name, full, short, widths);
        assert!(c.short && c.fit.1 - c.fit.0 <= short, "then the short items: {c:?}");
        assert!(c.name_room() >= NAME_MIN - 1.0 && c.spare() >= -0.5, "{c:?}");
        for c in [wide, c] {
            assert_eq!(c.remove.1, c.remove.0 + size::CONTROL_HEIGHT);
        }
    }
}
