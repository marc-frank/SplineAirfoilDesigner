//! The Mixing view's body (specification 19.25), framed as the Fitting
//! view's: the sheet (its title row with the mix's name, the profile of the
//! mix over its sources, the legend strip) over the list of the mixes the
//! project holds (a row a mix: its profile, name, run, what it is mixed of,
//! its max thickness and camber with where they are, its nose radius; a
//! click opens it), past the draggable rule the two views share. Nothing
//! chosen, an invitation to add airfoils takes the sheet's place. The radar
//! chart of the weights and the airfoils mixed stand in the mix column
//! ([`crate::mixing`], [`crate::mix_rows`]).

use std::time::Duration;

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui, Vec2};
use spline_airfoil_designer::formatting::number as format_number;
use spline_airfoil_designer::project::{MixSource, Run};

use crate::app::App;
use crate::i18n;
use crate::mixing::Shape;
use crate::radar::{RadarChart, RadarTexts};
use crate::sheet::Regions;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// The Add airfoil list: as wide as this, and this many rows in view.
const LIST_WIDTH: f32 = 380.0;
const LIST_ROWS: usize = 12;

/// The most room a mix's name takes, and the least what it is mixed of
/// takes before a column of values goes.
const NAME_MAX: f32 = 240.0;
const MADE_MIN: f32 = 140.0;

/// A cell that does not apply: an en dash, as the log's.
const NOT_USED: &str = "\u{2013}";

/// How long a frame measures mixes of the list at most (one at
/// least): the rows' values come in over the next frames.
const MEASURING: Duration = Duration::from_millis(8);

/// The table's columns of values: the max thickness, where it is, the max
/// camber, where it is, the leading-edge radius.
const VALUES: usize = 5;

/// Their heads.
const HEADS: [&str; VALUES] = ["mixing-head-thickness", "mixing-head-thickness-at", "mixing-head-camber", "mixing-head-camber-at", "mixing-head-radius"];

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

/// Where the list's columns stand across a row: the name (after the
/// profile where there is room), the run, what the mix is made of and the
/// values there is room for ([`Shown`]), packed from the left as the log's
/// columns are.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Columns {
    profile: bool,
    shown: Shown,
    name: (f32, f32),
    run: (f32, f32),
    made: (f32, f32),
    values: [Option<(f32, f32)>; VALUES],
}

impl Columns {
    /// The columns of rows from `left` to `right` whose names are `name`
    /// wide at most, their runs `run`, what they are made of `made` and
    /// the values `widths`. Where the row is narrow, what a mix is made of
    /// is cut first, to [`MADE_MIN`]; then the places and the radius go,
    /// then the other values, then the profile.
    fn of(left: f32, right: f32, name: f32, run: f32, made: f32, widths: &[f32; VALUES]) -> Columns {
        let name = |profile: bool| name.min(NAME_MAX) + if profile { size::PROFILE[0] + size::LABEL_GAP } else { 0.0 };
        let values = |shown: Shown| (0..VALUES).filter(|&k| shown.has(k)).map(|k| size::INSET + widths[k]).sum::<f32>();
        let room = |shown: Shown, profile: bool| right - left - name(profile) - size::INSET - run - size::INSET - values(shown);
        let ways = [(Shown::All, true), (Shown::Largest, true), (Shown::None, true), (Shown::None, false)];
        let (shown, profile) = ways.into_iter().find(|&(s, p)| room(s, p) >= made.min(MADE_MIN)).unwrap_or((Shown::None, false));
        let after = |x: (f32, f32), width: f32| (x.1 + size::INSET, x.1 + size::INSET + width);
        let made_width = made.min(room(shown, profile)).max(0.0);
        let name = (left, left + name(profile));
        let run = after(name, run);
        let made = after(run, made_width);
        let mut last = made;
        let mut values = [None; VALUES];
        for k in (0..VALUES).filter(|&k| shown.has(k)) {
            last = after(last, widths[k]);
            values[k] = Some(last);
        }
        Columns { profile, shown, name, run, made, values }
    }
}

/// A mix the project holds, as its row says it.
struct StoredMix {
    run: std::sync::Arc<Run>,
    name: String,
    /// "Run 5", and "naca2412 0.60, naca0012 0.40".
    number: String,
    made: String,
}

/// Runs `add` in `rect`, left to right with no spacing, centred on it.
pub(crate) fn place<R>(ui: &mut Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 0.0;
    add(&mut child)
}

/// A share of the chord in percent: "12.0%".
fn percent(v: f64) -> String {
    i18n::tf("dialogs-percent", &[("percent", format_number(100.0 * v, ".1f").into())])
}

/// A leading-edge radius in chords: "0.0158", or "sharp".
fn radius(v: f64) -> String {
    crate::mixing::radius_text(v, ".4f")
}

impl Shape {
    /// The list's values of it, as its columns show them. A symmetric
    /// airfoil has no place of its max camber.
    fn cells(&self) -> [Option<String>; VALUES] {
        let (t, c) = (self.thickness, self.camber);
        [t.map(|v| percent(v.0)), t.map(|v| percent(v.1)), c.map(|v| percent(v.0)), c.filter(|v| v.0 != 0.0).map(|v| percent(v.1)), self.radius.map(radius)]
    }

    /// The same in words, a line a measure: "Max thickness 12.0%".
    pub(crate) fn lines(&self) -> Vec<String> {
        HEADS.into_iter().zip(self.cells()).filter_map(|(id, value)| Some(format!("{} {}", i18n::s(id), value?))).collect()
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
            let column_add = self.mix.add_button.take();
            let sheet = self.split_body(ui, body, &mut regions, |app, ui, rect| app.mixes_table(ui, rect));
            let invitation_add = self.mix_sheet(ui, sheet, &mut regions);
            // One Add airfoil list, under the button that opened it (the
            // invitation's, or the column's once an airfoil is chosen).
            if invitation_add.as_ref().is_some_and(|b| b.clicked()) {
                self.mix.add_from_invitation = true;
            } else if column_add.as_ref().is_some_and(|b| b.clicked()) {
                self.mix.add_from_invitation = false;
            }
            // Neither on screen (the invitation gone with the first airfoil
            // chosen, the column hidden): where the list was, while open.
            let button = if self.mix.add_from_invitation { invitation_add.or(column_add) } else { column_add.or(invitation_add) };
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
            // In words: the plus of the column adds an airfoil to this mix.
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

    /// The list of the mixes the project holds, under the sheet as the log
    /// is in Fitting: its bar row (the title, the count and the chevron
    /// that hides it), the heads, then a row a mix, the newest first. The
    /// one the sheet shows is selected; a click on another opens it
    /// ([`App::adjust_mix`]).
    fn mixes_table(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(bar, 0.0, p.frame);
        let mixes = self.project_mixes();
        self.mixes_bar(ui, bar, mixes.len());
        let below = Rect::from_min_max(egui::pos2(rect.left(), bar.bottom()), rect.max);
        if below.height() < 1.0 {
            return;
        }
        ui.painter().rect_filled(below, 0.0, p.sheet);
        let mut table = ui.new_child(egui::UiBuilder::new().id_salt("mixes_table").max_rect(below).layout(Layout::top_down(Align::Min)));
        table.set_clip_rect(below.intersect(ui.clip_rect()));
        table.spacing_mut().item_spacing.y = 0.0;
        let ui = &mut table;
        let heads = HEADS.map(i18n::s);
        let font = egui::FontId::proportional(typeface::BASE);
        let measure = |t: &str| crate::fonts::layout_width(ui, t, &font);
        // As wide as the widest value there is: "100.0%", a radius.
        let (share, length) = (measure(&percent(1.0)), measure(&radius(0.0)).max(measure(&radius(0.1))));
        let widest = |head: &'static str, of: fn(&StoredMix) -> &str| mixes.iter().map(|m| measure(of(m))).fold(measure(i18n::s(head)), f32::max).ceil();
        let (name, run, made) = (widest("mixing-head-mix", |m| &m.name), widest("mixing-head-run", |m| &m.number), widest("mixing-airfoils", |m| &m.made));
        let columns = |heads: &[(Vec<String>, f32); VALUES]| {
            let widths: [f32; VALUES] = std::array::from_fn(|k| heads[k].1.max(if k == 4 { length } else { share }).ceil());
            Columns::of(below.left() + size::INSET, below.right() - size::INSET, name, run, made, &widths)
        };
        // On one line each where the list has the room for all of them,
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
        if mixes.is_empty() {
            let rows = Rect::from_min_max(egui::pos2(below.left(), head.bottom()), below.max);
            crate::plots::centred_hint(ui.painter(), rows, i18n::s("mixing-mixes-none"), p.pencil, size::INSET);
            return;
        }
        let shown = self.mix_shown();
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("mixes_rows").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // The rows in view, and one past either end for Tab to reach.
            let in_view = ui.clip_rect().expand(size::BAR_HEIGHT);
            let mut measuring = MEASURING;
            for (i, mix) in mixes.iter().enumerate() {
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
                if in_view.intersects(row) && self.stored_mix_row(ui, row, i, &cols, mix, shown == Some(mix.run.number), &mut measuring) {
                    open = Some(mix.run.number);
                }
            }
        });
        // The one being adjusted is open already: its changes stay.
        if let Some(number) = open.filter(|&n| self.mix.adjusting.is_none_or(|a| a.run != n)) {
            self.adjust_mix(number);
        }
    }

    /// The mixes the project holds, newest first, as their rows say them.
    fn project_mixes(&self) -> Vec<StoredMix> {
        self.stored_mixes()
            .into_iter()
            .filter_map(|(number, name)| {
                let run = self.projects.run_arc(number)?.clone();
                let part = |s: &MixSource| i18n::tf("mixing-composition-part", &[("name", s.name.as_str().into()), ("weight", format_number(s.weight, ".2f").into())]);
                let made = run.mix.iter().flatten().map(part).collect::<Vec<_>>().join(", ");
                Some(StoredMix { run, name, number: i18n::tf("mixing-run", &[("run", number.into())]), made })
            })
            .collect()
    }

    /// The list's bar row: "Mixes" in Base Bold and its count in pencil;
    /// at the right the chevron that hides it (as the log's).
    fn mixes_bar(&mut self, ui: &mut Ui, bar: Rect, count: usize) {
        let p = self.palette.clone();
        let mut row = ui.new_child(egui::UiBuilder::new().id_salt("mixes_bar").max_rect(bar.shrink2(Vec2::new(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(bar.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::LABEL_GAP;
        row.add(egui::Label::new(RichText::new(i18n::s("mixing-mixes")).font(crate::fonts::bold_id(typeface::BASE)).color(p.ink)).selectable(false));
        if count > 0 {
            let words = i18n::tf("mixing-mixes-count", &[("count", count.into())]);
            row.add(egui::Label::new(RichText::new(words).color(p.pencil)).selectable(false));
        }
        row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronDown, i18n::s("mixing-hide-table")).clicked() {
                self.set_explorer_visible(false);
            }
        });
    }

    /// The list's heads in `rect` on the frame, in the log's style: Base
    /// ink on one line where there is room for all, else on up to two, left
    /// over text and right over numbers, a 16-point rule between them.
    fn mix_heads(&self, ui: &Ui, rect: Rect, cols: &Columns, values: &[Vec<String>; VALUES]) {
        let p = &self.palette;
        ui.painter().rect_filled(rect, 0.0, p.frame);
        let font = egui::FontId::proportional(typeface::BASE);
        let line = typeface::BASE_LINE;
        let mut heads: Vec<(Vec<String>, f32, bool)> = vec![
            (vec![i18n::t("mixing-head-mix")], cols.name.0, false),
            (vec![i18n::t("mixing-head-run")], cols.run.0, false),
            (vec![i18n::t("mixing-airfoils")], cols.made.0, false),
        ];
        let mut dividers = vec![cols.run.0 - size::INSET / 2.0, cols.made.0 - size::INSET / 2.0];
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

    /// A row of the list, selected where the sheet shows its mix: the
    /// profile, the name, the run, what it is mixed of and its values
    /// (blank until they are measured, in one of the next frames: this one
    /// has `measuring` left for it); a right-click, what else there is to
    /// do with it. True where it is to be opened.
    #[allow(clippy::too_many_arguments)]
    fn stored_mix_row(&mut self, ui: &mut Ui, row: Rect, i: usize, cols: &Columns, mix: &StoredMix, selected: bool, measuring: &mut Duration) -> bool {
        let p = self.palette.clone();
        let response = ui.interact(row, ui.make_persistent_id(("mixes_row", mix.run.number)), Sense::click());
        let label = i18n::tf("mixing-stored-item", &[("name", mix.name.as_str().into()), ("run", mix.run.number.into())]);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label));
        if let Some(fill) = crate::log::row_fill(&p, i, selected, response.hovered()) {
            ui.painter().rect_filled(row, 0.0, fill);
        }
        if response.has_focus() {
            ui.painter().add(widgets::focus_border(&p, row, egui::CornerRadius::ZERO));
        }
        let [w, h] = size::PROFILE;
        let mut x = cols.name.0;
        if cols.profile {
            if let Some(outline) = self.projects.airfoil_arc(mix.run.airfoil).cloned().map(|a| self.explorer.outlines.of(&a)) {
                let color = if selected { p.ink } else { p.pencil };
                crate::profiles::paint(ui.painter(), Rect::from_min_size(egui::pos2(x, row.center().y - h / 2.0), Vec2::new(w, h)), &outline, color);
            }
            x += w + size::LABEL_GAP;
        }
        let font = egui::FontId::proportional(typeface::BASE);
        let text = |x: (f32, f32), text: &str, color| {
            let words = widgets::elided(ui, text, &font, x.1 - x.0);
            ui.painter().text(egui::pos2(x.0, row.center().y), egui::Align2::LEFT_CENTER, words, font.clone(), color);
        };
        text((x, cols.name.1), &mix.name, p.ink);
        text(cols.run, &mix.number, p.ink);
        text(cols.made, &mix.made, p.pencil);
        if cols.shown != Shown::None {
            match self.run_shape(&mix.run, measuring) {
                Some(shape) => {
                    for (value, x) in shape.cells().into_iter().zip(cols.values) {
                        let Some(x) = x else { continue };
                        let (words, color) = match &value {
                            Some(v) => (v.as_str(), p.ink),
                            None => (NOT_USED, p.pencil),
                        };
                        ui.painter().text(egui::pos2(x.1, row.center().y), egui::Align2::RIGHT_CENTER, words, font.clone(), color);
                    }
                }
                None => ui.ctx().request_repaint(),
            }
        }
        let mut open = response.clicked();
        let mut show = false;
        egui::Popup::context_menu(&response).style(crate::app::menu_items_style(&p)).show(|ui| {
            let entries = [(i18n::s("mixing-menu-adjust-row"), ""), (i18n::s("mixing-show-in-project"), "")];
            let m = crate::app::MenuLayout::of(ui, &entries);
            open |= m.item_why(ui, &p, entries[0], None);
            show = m.item_why(ui, &p, entries[1], None);
        });
        if show {
            self.show_in_project(mix.run.number);
        }
        response.on_hover_text(format!("{label}\n{}", mix.made));
        open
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
        // column's once an airfoil is chosen), so it stays open meanwhile.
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
        // Not while the list under the sheet shows them.
        let stored = if self.explorer_visible { vec![] } else { self.stored_mixes() };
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

    /// The columns are packed from the left; a narrowing list cuts what
    /// the mixes are made of first, then gives up the places and the
    /// radius, then the other values, then the profile.
    #[test]
    fn the_list_drops_columns_as_it_narrows() {
        let (name, run, made, widths) = (90.0, 40.0, 300.0, &[60.0; VALUES]);
        let of = |width: f32| Columns::of(0.0, width, name, run, made, widths);
        let wide = of(1400.0);
        assert!(wide.shown == Shown::All && wide.profile, "{wide:?}");
        assert_eq!(wide.made.1 - wide.made.0, made, "what it is made of whole");
        let mut last = wide.made.1;
        for x in wide.values {
            let x = x.expect("every value where there is room");
            assert_eq!((x.0 - last, x.1 - x.0), (size::INSET, 60.0));
            last = x.1;
        }
        // Every width: nothing past the right edge, the parts in order,
        // and the columns go in the order said.
        let rank = |c: &Columns| match (c.shown, c.profile) {
            (Shown::All, _) => 3,
            (Shown::Largest, _) => 2,
            (Shown::None, true) => 1,
            (Shown::None, false) => 0,
        };
        let mut before = rank(&wide);
        for width in (200..1400).rev() {
            let c = of(width as f32);
            let end = c.values.iter().flatten().last().map_or(c.made.1, |x| x.1);
            assert!(end <= width as f32 + 0.01, "{width}: {c:?}");
            assert!(c.name.1 < c.run.0 && c.run.1 < c.made.0);
            assert!(rank(&c) == 0 || c.made.1 - c.made.0 >= MADE_MIN, "{width}: {c:?}");
            assert!(rank(&c) <= before && before - rank(&c) <= 1, "{width}: {c:?}");
            before = rank(&c);
        }
        assert_eq!(before, 0);
    }
}
