//! The Airfoils group of the mix column (specification 19.25): a row an
//! airfoil of the mix, under the chart of its weights, with its profile,
//! name, weight, lock and remove; a chevron chooses its fit where it has
//! several of the group. Under the rows, what the user should know of them:
//! the ones off unit chord, and the notices.

use std::time::Duration;

use eframe::egui::{self, Rect, RichText, Sense, Ui, Vec2};
use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::mixing::is_cancelled;

use crate::app::App;
use crate::i18n;
use crate::mix_sheet::place;
use crate::report::{Notice, NoticeAction};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, Field, NumberFormat};

/// The weight field's width.
const WEIGHT_WIDTH: f32 = size::FIELD_MIN_WIDTH;

/// The side of the mark after the name of an airfoil that lies off unit
/// chord.
const MARK: f32 = 14.0;

/// The lines a notice takes in the column at most; the rest on hover.
const NOTICE_LINES: usize = 6;

/// What a row shows of its airfoil, found once a frame for all rows: every
/// weight is of the others too.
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

/// What a row's lock or remove asks for: the weight locked (true) or
/// unlocked, the airfoil out of the mix.
#[derive(Debug, Clone, Copy)]
enum RowAction {
    Lock(bool),
    Remove,
}

/// Where a row's parts stand, from its right edge: remove, the lock, the
/// weight, the fit's chevron (where a row has one); the profile and the
/// name take the rest from the left.
#[derive(Debug, Clone, Copy)]
struct Parts {
    profile: Rect,
    name: Rect,
    fit: Rect,
    weight: Rect,
    lock: Rect,
    remove: Rect,
}

impl Parts {
    fn of(row: Rect, left: f32, right: f32, chevrons: bool) -> Parts {
        let y = egui::Rangef::new(row.center().y - size::CONTROL_HEIGHT / 2.0, row.center().y + size::CONTROL_HEIGHT / 2.0);
        let before = |x: f32, width: f32| Rect::from_x_y_ranges(x - width..=x, y);
        let icon = size::CONTROL_HEIGHT;
        let remove = before(right, icon);
        let lock = before(remove.left(), icon);
        let weight = before(lock.left() - size::CONTROL_GAP, WEIGHT_WIDTH);
        let fit = before(weight.left() - size::CONTROL_GAP, if chevrons { icon } else { 0.0 });
        let [w, h] = size::PROFILE;
        let profile = Rect::from_min_size(egui::pos2(left, row.center().y - h / 2.0), Vec2::new(w, h));
        let from = profile.right() + size::LABEL_GAP;
        let name = Rect::from_x_y_ranges(from..=(fit.left() - size::CONTROL_GAP).max(from), y);
        Parts { profile, name, fit, weight, lock, remove }
    }
}

impl App {
    /// The Airfoils group: its head with Add airfoil at the right, a row
    /// an airfoil in the chart's order, the sources of a stored mix whose
    /// airfoils are gone after them, then what there is to say of them. A
    /// row under the pointer lights its spoke and its source line.
    pub(crate) fn mix_airfoils_group(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let head = Self::mix_group_head(ui, &p, i18n::s("mixing-airfoils"));
        let why = self.add_airfoil_why_not();
        let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-add-airfoil-tip"));
        let add = crate::sidebar::place(ui, head.slot, "mix_add", |ui| widgets::named_icon_button(ui, &p, Glyph::Plus, why.is_none(), i18n::s("mixing-add-airfoil"), &tip));
        self.mix.add_button = Some(add);
        let (left, right) = (head.label.left(), head.slot.right());
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            let galley = crate::sidebar::wrapped(ui, i18n::s("mixing-state-empty"), right - left, 1, p.pencil);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
            ui.painter().galley(egui::pos2(left, rect.top()), galley, p.pencil);
            ui.add_space(size::INSET);
            return;
        }
        let facts = self.row_facts();
        let many = facts.iter().filter(|f| f.fit.is_some()).count() >= 2;
        let chevrons = (0..self.mix.chosen.len()).any(|i| self.mix_fits_of(self.mix.chosen[i].airfoil).len() > 1);
        // A lock or remove clicked acts after the rows: a weight typed into
        // a row below is taken first.
        let mut action = None;
        // The rows in view, and one past either end for Tab to reach.
        let in_view = ui.clip_rect().expand(size::BAR_HEIGHT);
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
            if lit {
                ui.painter().rect_filled(row, 0.0, p.raised);
            }
            if let Some(a) = self.airfoil_row(ui, Parts::of(row, left, right, chevrons), i, lit, of_row, many) {
                action = Some((i, a));
            }
        }
        match action {
            Some((i, RowAction::Lock(locked))) => {
                self.set_mix_locked(i, locked);
            }
            Some((i, RowAction::Remove)) => self.remove_chosen(i),
            None => {}
        }
        if action.is_some() {
            ui.ctx().request_repaint();
        }
        let mut remove = None;
        for k in 0..self.mix.missing.len() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
            if self.missing_row(ui, Parts::of(row, left, right, chevrons), k) {
                remove = Some(k);
            }
        }
        if let Some(k) = remove {
            self.remove_missing(k);
        }
        self.off_chord_line(ui, left, right);
        self.mix_notices(ui, left, right);
        ui.add_space(size::INSET);
    }

    /// How many of the airfoils mixed lie off unit chord, as the mix takes
    /// them so: the mark of their rows, and what to do on hover.
    fn off_chord_line(&mut self, ui: &mut Ui, left: f32, right: f32) {
        let p = self.palette.clone();
        let off = match self.current_mix() {
            Some(Ok(mix)) => mix.off_chord.iter().filter(|o| **o).count(),
            _ => 0,
        };
        if off == 0 {
            return;
        }
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let mark = Rect::from_center_size(egui::pos2(left + MARK / 2.0, row.center().y), Vec2::splat(MARK));
        Glyph::Align.paint(ui.painter(), mark.center(), MARK, p.alert);
        let words = i18n::tf("mixing-off-chord", &[("count", off.into())]);
        let room = Rect::from_x_y_ranges(mark.right() + size::CONTROL_GAP..=right, row.y_range());
        let label = place(ui, room, "mix_off_chord_line", |ui| ui.add(egui::Label::new(RichText::new(words).color(p.ink)).truncate().selectable(false)));
        label.on_hover_text(i18n::s("mixing-off-chord-tip"));
    }

    /// The notices under the rows: the fits a stored mix named that are
    /// gone; the airfoils without a fit of the group and the sources gone
    /// from the project, with Remove them; the fits whose continuity the
    /// mix does not keep ([`Self::rough_fits`]).
    fn mix_notices(&mut self, ui: &mut Ui, left: f32, right: f32) {
        let p = self.palette.clone();
        let mut notices = Vec::new();
        let gone: Vec<String> = self.mix.chosen.iter().filter(|c| c.gone.is_some()).map(|c| c.name.clone()).collect();
        if let (false, Some(a)) = (gone.is_empty(), self.mix.entry) {
            let text = i18n::tf("mixing-gone", &[("n", gone.len().into()), ("names", gone.join(", ").into()), ("run", a.run.into())]);
            notices.push(Notice { text, actions: vec![] });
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
            notices.push(Notice { text, actions: vec![(i18n::t("mixing-remove-them"), NoticeAction::RemoveUnfitted)] });
        }
        let (rough, best) = self.rough_fits();
        if !rough.is_empty() {
            let names = rough.iter().map(|&i| self.mix.chosen[i].name.as_str()).collect::<Vec<_>>().join(", ");
            let text = i18n::tf("mixing-rough", &[("n", rough.len().into()), ("best", format!("C{best}").into()), ("names", names.into())]);
            // Fitted again already: the fits that are joined so.
            let actions = if self.smooth_fits().is_empty() { vec![] } else { vec![(i18n::t("mixing-newer-fits"), NoticeAction::MixSmoothFits)] };
            notices.push(Notice { text, actions });
        }
        for notice in notices {
            ui.add_space(size::LABEL_GAP);
            let action = ui
                .horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(left - ui.max_rect().left());
                    ui.vertical(|ui| {
                        ui.set_width(right - left);
                        crate::report::notice_block(ui, &p, &notice, Some(NOTICE_LINES))
                    })
                    .inner
                })
                .inner;
            match action {
                Some(NoticeAction::RemoveUnfitted) => self.remove_unfitted(),
                Some(NoticeAction::MixSmoothFits) => self.mix_smooth_fits(),
                _ => {}
            }
        }
    }

    /// The places of the airfoils mixed whose fits are not joined so that a
    /// mix keeps it ([`spline_airfoil_designer::mixing::keeps_continuity`]),
    /// and the order of C continuity that would be. None with fewer than two
    /// airfoils mixed: one alone is its fit.
    fn rough_fits(&mut self) -> (Vec<usize>, usize) {
        let (keeps, degree) = match self.current_mix() {
            Some(Ok(mix)) if mix.keeps.len() >= 2 => (mix.keeps.clone(), mix.fit.degree),
            _ => return (vec![], 0),
        };
        let active = self.mix_active();
        let rough = active.iter().zip(keeps).filter(|(_, keeps)| !keeps).map(|(&(i, _), _)| i).collect();
        (rough, spline_airfoil_designer::mixing::best_order(degree))
    }

    /// The airfoils of [`Self::rough_fits`] that have a fit of the group
    /// whose continuity a mix keeps, each with the newest one.
    fn smooth_fits(&mut self) -> Vec<(usize, u32)> {
        let (rough, _) = self.rough_fits();
        let smooth = |n: &u32| self.projects.run(*n).is_some_and(spline_airfoil_designer::mixing::keeps_continuity);
        rough.into_iter().filter_map(|i| self.mix_fits_of(self.mix.chosen[i].airfoil).into_iter().find(smooth).map(|n| (i, n))).collect()
    }

    /// Mix the fits with ...: those fits in place of the ones mixed. One
    /// step of the mix's history.
    pub(crate) fn mix_smooth_fits(&mut self) {
        let fits = self.smooth_fits();
        self.set_mix_runs(&fits);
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

    /// The fits of chosen airfoil `i` in the group, newest first, as its
    /// chevron lists them: "Run 12, 2 × 7 control points", and of a fit
    /// that counts as cancelled ([`is_cancelled`]) why it comes last:
    /// "..., cancelled", "..., of a cancelled search".
    pub(crate) fn fit_items(&self, i: usize) -> Vec<(u32, String)> {
        let (Some(c), Some(file)) = (self.mix.chosen.get(i), self.projects.file.as_ref()) else { return vec![] };
        self.mix_fits_of(c.airfoil)
            .into_iter()
            .filter_map(|n| {
                let run = self.projects.run(n)?;
                let counts: Vec<usize> = run.result.section_control_points.iter().map(Vec::len).collect();
                let total: usize = counts.iter().sum();
                let points = crate::sidebar::count_text(&counts);
                let item = i18n::tf("mixing-fit-item", &[("run", n.into()), ("points", points.into()), ("count", total.into())]);
                let item = match (run.result.cancelled, is_cancelled(run, file)) {
                    (true, _) => i18n::tf("mixing-fit-item-cancelled", &[("item", item.into())]),
                    (false, true) => i18n::tf("mixing-fit-item-search-cancelled", &[("item", item.into())]),
                    (false, false) => item,
                };
                Some((n, item))
            })
            .collect()
    }

    /// The name of a row in `room`, cut with an ellipsis, after the alert
    /// lamp of one left out of the mix; its place, to say more on hover.
    fn row_name(ui: &mut Ui, p: &Palette, room: Rect, name: &str, active: bool, id: egui::Id) -> egui::Response {
        let mut x = room.left();
        if !active {
            Glyph::LampMissed.paint(ui.painter(), egui::pos2(x + size::LAMP / 2.0, room.center().y), size::LAMP, p.alert);
            x += size::LAMP + size::CONTROL_GAP;
        }
        let color = if active { p.ink } else { p.disabled };
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), egui::FontId::proportional(typeface::BASE), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width((room.right() - x).max(0.0));
        let galley = ui.painter().layout_job(job);
        let rect = Rect::from_min_size(egui::pos2(x, room.center().y - galley.size().y / 2.0), galley.size());
        ui.painter().galley(rect.min, galley, color);
        let response = ui.interact(rect, id, Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
        response
    }

    /// What an airfoil's name says on hover: its whole name, the fit mixed
    /// and what it measures.
    fn row_tip(&mut self, i: usize, facts: &RowFacts) -> String {
        let fit = self.fit_items(i).into_iter().find(|(n, _)| Some(*n) == facts.fit).map(|(_, t)| t).unwrap_or_default();
        let mut lines = vec![self.mix.chosen[i].name.clone(), fit];
        if let Some(shape) = self.mixed_shape(facts.place, &mut Duration::from_secs(1)) {
            lines.extend(shape.lines());
        }
        lines.join("\n")
    }

    /// An airfoil's row: the profile, the name, the chevron of its fits
    /// where it has several, the weight, the lock and remove. One without
    /// a fit of the group is dimmed after an alert lamp, left out of the
    /// mix; one off unit chord has an alert mark after its name. `lit`: its
    /// row, spoke or source line is under the pointer (its profile in ink).
    /// `many`: two airfoils or more are mixed. What its lock or remove asks
    /// for, where one was clicked.
    fn airfoil_row(&mut self, ui: &mut Ui, at: Parts, i: usize, lit: bool, facts: &RowFacts, many: bool) -> Option<RowAction> {
        let p = self.palette.clone();
        let c = self.mix.chosen[i].clone();
        let key = c.airfoil.0;
        // The weight and lock as mixed (settled), the user's for one left
        // out.
        let RowFacts { fit, weight: mixed, locked, .. } = *facts;
        let active = fit.is_some();
        if let Some(outline) = self.projects.airfoil_arc(c.airfoil).cloned().map(|a| self.explorer.outlines.of(&a)) {
            let color = match (active, lit) {
                (false, _) => p.disabled,
                (true, true) => p.ink,
                (true, false) => p.pencil,
            };
            crate::profiles::paint(ui.painter(), at.profile, &outline, color);
        }
        let why_out = (!active).then(|| self.mix_group().map(|g| self.group_words("mixing-unfitted-row", g, &[])).unwrap_or_default());
        let marked = active && facts.off_chord;
        let items = self.fit_items(i);
        let mut room = at.name;
        if items.len() < 2 {
            // No chevron: its room is the name's.
            room.max.x = at.weight.left() - size::CONTROL_GAP;
        }
        if marked {
            room.max.x -= size::CONTROL_GAP + MARK;
        }
        let name = Self::row_name(ui, &p, room, &c.name, active, ui.make_persistent_id(("mix_name", key)));
        let name_rect = name.rect;
        if name.hovered() {
            let tip = why_out.clone().unwrap_or_else(|| self.row_tip(i, facts));
            name.on_hover_text(tip);
        }
        if marked {
            let mark = Rect::from_center_size(egui::pos2(name_rect.right() + size::CONTROL_GAP + MARK / 2.0, name_rect.center().y), Vec2::splat(MARK));
            Glyph::Align.paint(ui.painter(), mark.center(), MARK, p.alert);
            let response = ui.interact(mark, ui.make_persistent_id(("mix_off_chord", key)), Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, i18n::s("mixing-off-chord-row")));
            response.on_hover_text(i18n::s("mixing-off-chord-tip"));
        }
        // The icon buttons on a lit row, which is raised: under the pointer
        // or on, a step further, as a legend toggle that is on.
        let on_row = if lit { Palette { raised: p.selected, ..p.clone() } } else { p.clone() };
        // The fit, where there is one to choose.
        if items.len() > 1 {
            let fit_name = i18n::tf("mixing-fit-name", &[("name", c.name.as_str().into())]);
            let button = place(ui, at.fit, ("mix_fit", key), |ui| widgets::named_icon_button(ui, &on_row, Glyph::ChevronDown, true, &fit_name, i18n::s("mixing-fit-tip")));
            let mut picked = None;
            egui::Popup::menu(&button).style(crate::app::menu_items_style(&p)).show(|ui| {
                let entries: Vec<(&str, &str)> = items.iter().map(|(_, t)| (t.as_str(), "")).collect();
                let m = crate::app::MenuLayout::of(ui, &entries);
                for (k, entry) in entries.iter().enumerate() {
                    if m.item(ui, &p, *entry, true, Some(Some(items[k].0) == fit)) {
                        picked = Some(k);
                    }
                }
            });
            if let Some(k) = picked {
                self.set_mix_runs(&[(i, items[k].0)]);
            }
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
        let typed = place(ui, at.weight, ("mix_weight", key), |ui| {
            ui.add_enabled_ui(editable, |ui| widgets::number_field(ui, &p, ("mix_weight", key), &mut value, (0.0, 1.0), field, &fmt)).inner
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
        let clicked = place(ui, at.lock, ("mix_lock", key), |ui| match &refused {
            Some(why) => widgets::named_icon_button(ui, &on_row, Glyph::Lock, false, &lock_name, why),
            None => {
                let tip = if locked { i18n::s("mixing-unlock-tip") } else { i18n::s("mixing-lock-tip") };
                widgets::named_icon_toggle(ui, &on_row, Glyph::Lock, locked, &lock_name, tip)
            }
        })
        .clicked();
        if Self::remove_button(ui, &on_row, at.remove, &c.name, ("mix_remove", key)) {
            Some(RowAction::Remove)
        } else {
            (clicked && refused.is_none()).then_some(RowAction::Lock(!locked))
        }
    }

    /// A row's remove; true where it was clicked.
    fn remove_button(ui: &mut Ui, p: &Palette, rect: Rect, name: &str, salt: impl std::hash::Hash + std::fmt::Debug) -> bool {
        let name = i18n::tf("mixing-remove", &[("name", name.into())]);
        place(ui, rect, salt, |ui| widgets::named_icon_button(ui, p, Glyph::Delete, true, &name, i18n::s("mixing-remove-tip"))).clicked()
    }

    /// A row of a source of the stored mix whose airfoil the project no
    /// longer holds: its name dimmed after the alert lamp,
    /// and remove. True where remove was clicked.
    fn missing_row(&mut self, ui: &mut Ui, at: Parts, k: usize) -> bool {
        let p = self.palette.clone();
        let name = self.mix.missing[k].name.clone();
        let room = Rect::from_min_max(at.name.min, egui::pos2(at.lock.right(), at.name.bottom()));
        let response = Self::row_name(ui, &p, room, &name, false, ui.make_persistent_id(("mix_missing_name", k)));
        response.on_hover_text(i18n::s("mixing-missing-row"));
        Self::remove_button(ui, &p, at.remove, &name, ("mix_missing_remove", k))
    }
}
