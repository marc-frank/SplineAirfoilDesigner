//! The Airfoils group of the mix column (specification 19.25): a row an
//! airfoil of the mix, under the chart of its weights, with its profile,
//! name, the continuity of the fit mixed, weight, lock and remove; the
//! continuity is a dropdown of the airfoil's fits that mix. Under the rows, what the user should know of them:
//! the ones off unit chord, and the notices.

use eframe::egui::{self, Rect, RichText, Sense, Ui, Vec2};
use spline_airfoil_designer::mixing::{is_cancelled, MixGroup};

use crate::align::Scope;
use crate::app::{Act, App};
use crate::i18n;
use crate::menu;
use crate::mix::{group_words, Shape};
use crate::mixing::Smooth;
use crate::report::{Notice, NoticeAction};
use crate::sidebar::place;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, Field};

/// The weight field's width.
const WEIGHT_WIDTH: f32 = size::FIELD_MIN_WIDTH;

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
    /// It lies off unit chord and is not aligned.
    off_chord: bool,
}

/// What a row's buttons ask for: the weight locked (true) or unlocked, the
/// airfoil out of the mix, aligned as an item of its mark's menu says.
enum RowAction {
    Lock(bool),
    Remove,
    Align(Act),
}

/// Where a row's parts stand, from its right edge: remove, the lock, the
/// weight, the fit's dropdown (where a row has one); the profile and the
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
    fn of(row: Rect, left: f32, right: f32, fit_width: f32) -> Parts {
        let y = egui::Rangef::new(row.center().y - size::CONTROL_HEIGHT / 2.0, row.center().y + size::CONTROL_HEIGHT / 2.0);
        let before = |x: f32, width: f32| Rect::from_x_y_ranges(x - width..=x, y);
        let icon = size::CONTROL_HEIGHT;
        let remove = before(right, icon);
        let lock = before(remove.left(), icon);
        let weight = before(lock.left() - size::CONTROL_GAP, WEIGHT_WIDTH);
        let fit = before(weight.left() - size::CONTROL_GAP, fit_width);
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
        let add = place(ui, head.slot, "mix_add", |ui| {
            let open = egui::Popup::is_id_open(ui.ctx(), crate::mix_sheet::add_list_id());
            widgets::popover_icon_button(ui, &p, Glyph::Plus, why.is_none(), open, 0.0, i18n::s("mixing-add-airfoil"), &tip)
        });
        self.mix_view.add_button = Some(add);
        let (left, right) = (head.label.left(), head.slot.right());
        // (The state line says that none is chosen.)
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            return;
        }
        let facts = self.row_facts();
        let many = facts.iter().filter(|f| f.fit.is_some()).count() >= 2;
        let fit_width = self.fit_width(ui);
        // What was clicked acts after the rows: a weight typed into a row
        // below is taken first.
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
                self.mix_view.hover_now = Some(self.mix.chosen[i].airfoil);
            }
            let lit = pointer || self.mix_view.hovered == Some(self.mix.chosen[i].airfoil);
            if lit {
                ui.painter().rect_filled(widgets::row_ground(row), widgets::control_radius(), p.raised);
            }
            if let Some(a) = self.airfoil_row(ui, Parts::of(row, left, right, fit_width), i, lit, of_row, many) {
                action = Some((i, a));
            }
        }
        if action.is_some() {
            ui.ctx().request_repaint();
        }
        match action {
            Some((i, RowAction::Lock(locked))) => {
                self.set_mix_locked(i, locked);
            }
            Some((i, RowAction::Remove)) => self.remove_chosen(i),
            Some((_, RowAction::Align(act))) => act(self, ui.ctx()),
            None => {}
        }
        let mut remove = None;
        for k in 0..self.mix.missing.len() {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
            if self.missing_row(ui, Parts::of(row, left, right, fit_width), k) {
                remove = Some(k);
            }
        }
        if let Some(k) = remove {
            self.change_mix(|mix, work| mix.remove_missing(work, k));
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
        let mark = Rect::from_center_size(egui::pos2(left + size::OFF_CHORD_MARK / 2.0, row.center().y), Vec2::splat(size::OFF_CHORD_MARK));
        Glyph::Align.paint(ui.painter(), mark.center(), size::OFF_CHORD_MARK, p.alert);
        let words = i18n::tf("mixing-off-chord", &[("count", i18n::count(off))]);
        let room = Rect::from_x_y_ranges(mark.right() + size::CONTROL_GAP..=right, row.y_range());
        let label = place(ui, room, "mix_off_chord_line", |ui| ui.add(egui::Label::new(RichText::new(words).color(p.ink)).truncate().selectable(false)));
        label.on_hover_text(i18n::s("mixing-off-chord-tip"));
    }

    /// The notices under the rows: the fits a stored mix named that are
    /// gone, where another is mixed in their place; the airfoils without a
    /// fit of the group and the sources gone from the project, with Remove
    /// them; the fits whose continuity the mix does not keep
    /// ([`Self::rough_fits`]).
    fn mix_notices(&mut self, ui: &mut Ui, left: f32, right: f32) {
        let p = self.palette.clone();
        let mut notices = Vec::new();
        let gone: Vec<String> = self.mix_active().iter().map(|&(i, _)| &self.mix.chosen[i]).filter(|c| c.fit_gone()).map(|c| c.name.clone()).collect();
        if let (false, Some(a)) = (gone.is_empty(), self.mix.entry) {
            let text = i18n::tf("mixing-gone", &[("n", i18n::count(gone.len())), ("names", gone.join(", ").into()), ("run", a.run.into())]);
            notices.push(Notice::new(text, vec![]));
        }
        let unfitted = self.mix_unfitted();
        let missing = self.mix.missing.len();
        if let (false, Some(group)) = (unfitted.is_empty() && missing == 0, self.mix_group()) {
            let names: Vec<String> = unfitted.iter().map(|&i| self.mix.chosen[i].name.clone()).collect();
            let listed = self.mix.chosen.len() + missing;
            let no_fit = (!unfitted.is_empty()).then(|| {
                let more = [("n", i18n::count(unfitted.len())), ("m", i18n::count(listed)), ("names", names.join(", ").into())];
                group_words("mixing-unfitted", group, &more)
            });
            let gone = (missing > 0).then(|| {
                let names: Vec<&str> = self.mix.missing.iter().map(|s| s.name.as_str()).collect();
                i18n::tf("mixing-missing-notice", &[("n", i18n::count(missing)), ("names", names.join(", ").into())])
            });
            let text = match (no_fit, gone) {
                (Some(a), Some(b)) => i18n::tf("mixing-notice-both", &[("unfitted", a.into()), ("missing", b.into())]),
                (a, b) => a.or(b).unwrap_or_default(),
            };
            notices.push(Notice::new(text, vec![(i18n::t("mixing-remove-them"), NoticeAction::RemoveUnfitted)]));
        }
        let (rough, best) = self.rough_fits();
        if !rough.is_empty() {
            let names = rough.iter().map(|&i| self.mix.chosen[i].name.as_str()).collect::<Vec<_>>().join(", ");
            let text = i18n::tf("mixing-rough", &[("n", i18n::count(rough.len())), ("best", format!("C{best}").into()), ("names", names.into())]);
            // Fitted again already: the fits that are joined so.
            let actions = if self.smooth_fits().is_empty() { vec![] } else { vec![(i18n::t("mixing-newer-fits"), NoticeAction::MixSmoothFits)] };
            notices.push(Notice::new(text, actions));
        }
        for notice in notices {
            ui.add_space(size::LABEL_GAP);
            let action = ui
                .horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(left - ui.max_rect().left());
                    ui.vertical(|ui| {
                        ui.set_width(right - left);
                        crate::report::notice_block(ui, &p, &notice, Some(size::NOTICE_LINES))
                    })
                    .inner
                })
                .inner;
            if let Some(action) = action {
                self.notice_action(action);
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

    /// The airfoils of [`Self::rough_fits`] that have a fit of the group's
    /// degree and sections whose continuity a mix keeps, each with the
    /// newest one. Looked for
    /// once: the notice asks every frame, and each fit looked at has its
    /// curves made.
    fn smooth_fits(&mut self) -> Vec<(usize, u32)> {
        let rough = self.rough_fits().0.into_iter().map(|i| self.mix.chosen[i].airfoil).collect();
        let of = (self.projects.stamp, self.mix.entry, self.mix_group(), rough);
        if self.mix_view.smooth.as_ref().is_none_or(|s| s.of != of) {
            let smooth = |n: &u32| self.mix.may_mix(&self.projects, *n) && self.projects.run(*n).is_some_and(spline_airfoil_designer::mixing::keeps_continuity);
            let fits = of.3.iter().filter_map(|&a| Some((a, self.mix.mixable(&self.projects, a).into_iter().find(smooth)?))).collect();
            self.mix_view.smooth = Some(Smooth { of, fits });
        }
        let found = self.mix_view.smooth.iter().flat_map(|s| &s.fits);
        found.filter_map(|(a, n)| Some((self.mix.chosen.iter().position(|c| c.airfoil == *a)?, *n))).collect()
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
        let locked = self.mix.locks_counted(&self.projects);
        for (k, &(i, fit, weight, lock)) in mixed.iter().enumerate() {
            facts[i] = RowFacts { fit: Some(fit), weight, locked: lock, may_lock: lock || crate::radar::may_lock(&locked, k), ..Default::default() };
        }
        // The mix's fits are the same airfoils', in the same order.
        if let Some(Ok(mix)) = self.current_mix() {
            for (k, m) in mixed.iter().enumerate() {
                facts[m.0].off_chord = mix.off_chord[k];
            }
        }
        facts
    }

    /// How wide the rows' dropdowns of the fits are: as a continuity needs,
    /// of one section, which has none, a run's number; 0 where no row has
    /// one ([`Self::offers_fits`]).
    fn fit_width(&self, ui: &Ui) -> f32 {
        let offers = self.mix.chosen.iter().any(|c| self.offers_fits(self.mix.mixable(&self.projects, c.airfoil).len()));
        let widest = if self.joined() { "G3" } else { "00000" };
        if offers { widgets::combo_width(ui, &[widest]).ceil() } else { 0.0 }
    }

    /// Whether the fits mixed have junctions, and so a continuity.
    fn joined(&self) -> bool {
        self.mix_group().is_some_and(|g| g.sections > 1)
    }

    /// Whether the row of an airfoil with `fits` that mix has the dropdown
    /// of them: it says the continuity of the only one, too.
    fn offers_fits(&self, fits: usize) -> bool {
        fits > 1 || (fits == 1 && self.joined())
    }

    /// The fits of chosen airfoil `i` that mix with those of the group,
    /// whatever their continuity, newest first, as its dropdown lists them:
    /// each run with its continuity ([`Self::fit_value`]) and the fit in words.
    pub(crate) fn fit_items(&self, i: usize) -> Vec<(u32, String, String)> {
        let Some(c) = self.mix.chosen.get(i) else { return vec![] };
        let item = |n| Some((n, self.fit_value(n), self.fit_words(n, false)?));
        self.mix.mixable(&self.projects, c.airfoil).into_iter().filter_map(item).collect()
    }

    /// What the dropdown of the fits shows of run `number`: the continuity
    /// it was set to be joined with, of one section the run's number.
    fn fit_value(&self, number: u32) -> String {
        match self.projects.run(number) {
            Some(run) if self.joined() => run.continuity_set().to_string(),
            _ => number.to_string(),
        }
    }

    /// The fit of run `number` in words: "Run 12, 2 × 7 control points", in
    /// the group of any continuity with its own ("..., C3"), and
    /// where it counts as cancelled ([`is_cancelled`]) why its airfoil's
    /// others come before it: "..., cancelled", "..., of a cancelled search".
    pub(crate) fn fit_text(&self, number: u32) -> Option<String> {
        self.fit_words(number, matches!(self.mix_group(), Some(MixGroup { sections: 2.., continuity: None, .. })))
    }

    /// [`Self::fit_text`], with its own continuity where `joined`.
    fn fit_words(&self, number: u32, joined: bool) -> Option<String> {
        let (run, file) = (self.projects.run(number)?, self.projects.file.as_ref()?);
        let counts: Vec<usize> = run.result.section_control_points.iter().map(Vec::len).collect();
        let total: usize = counts.iter().sum();
        let points = crate::sidebar::count_text(&counts);
        let item = i18n::tf("mixing-fit-item", &[("run", number.into()), ("points", points.into()), ("count", i18n::count(total))]);
        let item = if joined { i18n::tf("mixing-fit-item-joined", &[("item", item.into()), ("continuity", run.continuity_set().into())]) } else { item };
        Some(match (run.result.cancelled, is_cancelled(run, file)) {
            (true, _) => i18n::tf("mixing-fit-item-cancelled", &[("item", item.into())]),
            (false, true) => i18n::tf("mixing-fit-item-search-cancelled", &[("item", item.into())]),
            (false, false) => item,
        })
    }

    /// The name of a row in `room`, cut with an ellipsis, after the alert
    /// lamp of one left out of the mix; its place, to say more on hover.
    fn row_name(ui: &mut Ui, p: &Palette, room: Rect, name: &str, active: bool, id: egui::Id) -> egui::Response {
        let mut x = room.left();
        if !active {
            Glyph::LampMissed.paint_lamp(ui.painter(), p, egui::pos2(x + size::LAMP / 2.0, room.center().y));
            x += size::LAMP + size::CONTROL_GAP;
        }
        let color = if active { p.ink } else { p.disabled };
        let galley = widgets::line_in(ui.painter(), egui::pos2(x, room.center().y), room.right() - x, name, egui::FontId::proportional(typeface::BASE), color);
        let rect = Rect::from_min_size(egui::pos2(x, room.center().y - galley.size().y / 2.0), galley.size());
        let response = ui.interact(rect, id, Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
        response
    }

    /// What an airfoil's name says on hover: its whole name, the fit mixed
    /// and what its report measures.
    fn row_tip(&self, i: usize, facts: &RowFacts) -> String {
        let fit = facts.fit.and_then(|n| self.fit_text(n)).unwrap_or_default();
        let mut lines = vec![self.mix.chosen[i].name.clone(), fit];
        lines.extend(facts.fit.and_then(|n| self.projects.run(n)).and_then(Shape::of_run).iter().flat_map(Shape::lines));
        lines.join("\n")
    }

    /// An airfoil's row: the profile, the name, the dropdown of its fits,
    /// the weight, the lock and remove. One without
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
        let why_out = (!active).then(|| match self.mix_group() {
            Some(group) => group_words("mixing-unfitted-row", group, &[]),
            None => i18n::t("mixing-why-no-fits"),
        });
        let marked = active && facts.off_chord;
        let fits = self.mix.mixable(&self.projects, c.airfoil);
        let offers = self.offers_fits(fits.len());
        let mut room = at.name;
        if !offers {
            // No dropdown: its room is the name's.
            room.max.x = at.weight.left() - size::CONTROL_GAP;
        }
        if marked {
            room.max.x -= size::CONTROL_HEIGHT;
        }
        let name = Self::row_name(ui, &p, room, &c.name, active, ui.make_persistent_id(("mix_name", key)));
        let name_rect = name.rect;
        if name.hovered() {
            let tip = why_out.clone().unwrap_or_else(|| self.row_tip(i, facts));
            name.on_hover_text(tip);
        }
        // The icon buttons on a lit row, which is raised: under the pointer
        // or on, a step further, as a legend toggle that is on.
        let on_row = if lit { Palette { raised: p.selected, ..p.clone() } } else { p.clone() };
        // The mark of an airfoil off unit chord, in alert, opens the choices
        // that align it.
        let mut aligned = None;
        if marked {
            let mark = Rect::from_center_size(egui::pos2(name_rect.right() + size::CONTROL_HEIGHT / 2.0, name_rect.center().y), Vec2::splat(size::CONTROL_HEIGHT));
            let align_name = i18n::tf("mixing-off-chord-row", &[("name", c.name.as_str().into())]);
            let alert = Palette { ink: p.alert, ..on_row.clone() };
            let button = place(ui, mark, ("mix_off_chord", key), |ui| widgets::named_icon_button(ui, &alert, Glyph::Align, true, &align_name, i18n::s("mixing-off-chord-row-tip")));
            aligned = menu::popup(egui::Popup::menu(&button), &p, || self.align_menu(Scope::Airfoil(c.airfoil)));
        }
        // The fit, said by its continuity, also of an airfoil left out: it
        // may have one of another. The only fit is said, not chosen.
        if offers {
            let fit_name = i18n::tf("mixing-fit-name", &[("name", c.name.as_str().into())]);
            let several = fits.len() > 1 || !active;
            let tip = i18n::s(if several { "mixing-fit-tip" } else { "mixing-fit-only-tip" });
            let value = fit.map(|n| self.fit_value(n)).unwrap_or_default();
            let current = fits.iter().position(|run| Some(*run) == fit);
            let list = || self.fit_items(i).into_iter().map(|(_, value, words)| (value, Some(words))).collect();
            let chosen = place(ui, at.fit, ("mix_fit", key), |ui| {
                ui.add_enabled_ui(several, |ui| widgets::listed_combo(ui, &p, ("mix_fit", key), &fit_name, &value, current, fits.len(), at.fit.width(), tip, list)).inner
            });
            if let Some(k) = chosen {
                self.set_mix_runs(&[(i, fits[k])]);
            }
        }
        // The weight.
        let editable = active && !locked && many;
        let weight_tip = if !active {
            why_out.clone().unwrap_or_default()
        } else if locked {
            i18n::t("mixing-weight-locked")
        } else if !many {
            self.mix.needs_two(&self.projects).to_string()
        } else {
            i18n::t("mixing-weight-tip")
        };
        let mut value = if active { mixed } else { 0.0 };
        let weight_name = i18n::tf("mixing-weight-name", &[("name", c.name.as_str().into())]);
        let field = Field::new(WEIGHT_WIDTH, &weight_tip).with_name(&weight_name);
        let typed = place(ui, at.weight, ("mix_weight", key), |ui| {
            ui.add_enabled_ui(editable, |ui| widgets::decimal_field(ui, &p, ("mix_weight", key), &mut value, (0.0, 1.0), field)).inner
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
        let lock_tip = refused.as_deref().unwrap_or(i18n::s(if locked { "mixing-unlock-tip" } else { "mixing-lock-tip" }));
        let clicked = place(ui, at.lock, ("mix_lock", key), |ui| widgets::named_icon_toggle(ui, &on_row, Glyph::Lock, refused.is_none(), locked, &lock_name, lock_tip)).clicked();
        if Self::remove_button(ui, &on_row, at.remove, &c.name, ("mix_remove", key)) {
            Some(RowAction::Remove)
        } else if clicked {
            Some(RowAction::Lock(!locked))
        } else {
            aligned.map(RowAction::Align)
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
