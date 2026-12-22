//! The Columns view of a [`Grid`] (the table pivoted): a column per row of
//! the list and a row per column of the table, the runs' numbers in a head
//! row and the rows' names at the left, both in view while the rest
//! scrolls. Rows that agree in every run shown are in pencil, rows that
//! differ in ink; "Only differences" hides the first.

use std::rc::Rc;

use eframe::egui::{self, Align, FontId, Layout, Rect, Sense, Ui};

use super::{hint, name_cell, row_fill, scroll_pinned, Draw, Grid, List, Look, Place, RowKey, RowsDrawn, RunInset, HEAD, HEAD_EXTRA, NOT_USED, ROW};
use crate::i18n;
use crate::menu;
use crate::runs::{Cell, AIRFOIL_COLUMN, RUN_COLUMN};
use crate::store::Store;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// Where each run's column begins, the last ending where the list does,
/// and the most items a cell of the table's listed column has.
pub(super) struct Across {
    lefts: Rc<Vec<f32>>,
    items: usize,
}

/// What [`Across`] was worked out for: the font scale, the rows shown and
/// whether profiles are drawn.
pub(super) type AcrossKey = (u32, Vec<usize>, bool);

/// Where the Columns view's parts are in its box.
pub(crate) struct LaidColumns {
    /// The table's columns, here the rows, and where each begins, the last
    /// ending where they do.
    settings: Vec<usize>,
    /// Only differences hides them all.
    agree: bool,
    tops: Vec<f32>,
    /// Where each run's column begins, and the last ends.
    pub lefts: Rc<Vec<f32>>,
    profiles: bool,
    /// The width of the rows' names.
    names: f32,
    area: Rect,
    head: Rect,
    body: Rect,
    pub content: egui::Vec2,
    /// Whether it scrolls sideways, and down.
    bars: [bool; 2],
    pub viewport: Rect,
}

impl<R: RowKey> Grid<R> {
    /// The Columns view hides its rows that say the same for every run
    /// shown, or not; kept between sessions.
    pub fn set_only_differences(&mut self, store: &mut Store, on: bool) {
        self.only_differences = on;
        store.set_bool(&format!("{}/only_differences", self.spec.store), on);
    }

    /// Where the parts of the Columns view are in `area`: the corner (Only
    /// differences, and `corner` points more at its right end), the rows'
    /// names under it, the runs' columns under their heads. Paints their
    /// grounds.
    #[allow(clippy::too_many_arguments)]
    pub fn lay_columns(&mut self, ui: &Ui, p: &Palette, area: Rect, list: &List<R>, look: &impl Look<R>, inset: RunInset, profiles: bool, corner: f32) -> LaidColumns {
        let (pinned, rest) = self.shown_columns();
        self.begin_heads();
        let mut settings: Vec<usize> = pinned.into_iter().chain(rest).filter(|&c| c != RUN_COLUMN).collect();
        // One run, or none, has no other to differ from.
        let only = self.only_differences && list.compared >= 2;
        if only {
            settings.retain(|&c| list.differs[c]);
        }
        let agree = only && settings.is_empty();
        let widths = self.widths(ui, list, inset, profiles, false);
        let corner = widgets::checkbox_width(ui, i18n::s("runlog-only-differences")) + 2.0 * size::CELL_PADDING + corner;
        let names = settings.iter().map(|&c| widths.names[c] + HEAD_EXTRA).fold(corner, f32::max).ceil();
        let (lefts, items) = self.across(ui, list, look, &settings, profiles);
        let mut tops = vec![0.0];
        for &c in &settings {
            let height = match c {
                AIRFOIL_COLUMN if profiles => size::PROFILE_ROW,
                _ if self.spec.items == Some(c) => ROW + items.saturating_sub(1) as f32 * typeface::BASE_LINE,
                _ => ROW,
            };
            tops.push(tops.last().unwrap() + height);
        }
        let content = egui::vec2(*lefts.last().unwrap(), *tops.last().unwrap());
        ui.painter().rect_filled(area, 0.0, p.sheet);
        let head = Rect::from_min_size(area.min, egui::vec2(area.width(), HEAD.min(area.height())));
        ui.painter().rect_filled(head, 0.0, p.frame);
        let body = Rect::from_min_max(egui::pos2(area.left(), head.bottom()), area.max.max(head.left_bottom()));
        self.names = egui::vec2(names, 0.0);
        let mut bars = [false; 2];
        for _ in 0..2 {
            bars[0] = content.x > body.width() - names - if bars[1] { size::SCROLL_BAR } else { 0.0 };
            bars[1] = content.y > body.height() - if bars[0] { size::SCROLL_BAR } else { 0.0 };
        }
        let right = (body.right() - if bars[1] { size::SCROLL_BAR } else { 0.0 }).max(body.left());
        let bottom = (body.bottom() - if bars[0] { size::SCROLL_BAR } else { 0.0 }).max(body.top());
        let viewport = Rect::from_min_max(egui::pos2((body.left() + names).min(right), body.top()), egui::pos2(right, bottom));
        LaidColumns { settings, agree, tops, lefts, profiles, names, area, head, body, content, bars, viewport }
    }

    /// Where each run's column begins: as wide as its widest cell (the
    /// profile in the Airfoil row, the widest item of a listed cell), or its
    /// number in bold with its lamp and a folder's chevron, and 12 between
    /// columns. The cells are measured once; which rows show only picks
    /// among them.
    fn across(&mut self, ui: &Ui, list: &List<R>, look: &impl Look<R>, settings: &[usize], profiles: bool) -> (Rc<Vec<f32>>, usize) {
        let key: AcrossKey = (ui.ctx().pixels_per_point().to_bits(), settings.to_vec(), profiles);
        if let Some((_, across)) = list.across.borrow().as_ref().filter(|(k, _)| *k == key) {
            return (across.lefts.clone(), across.items);
        }
        let font = FontId::proportional(typeface::BASE);
        let cells = self.cell_widths(ui, list);
        let listed = self.spec.items.filter(|c| settings.contains(c));
        let mut most = 1;
        let mut lefts = Vec::with_capacity(list.rows.len() + 1);
        let mut at = 0.0;
        lefts.push(at);
        for (i, widths) in cells.chunks_exact(self.spec.columns).enumerate() {
            let chevron = if look.opens(i) { size::ROW_CHEVRON + size::CONTROL_GAP } else { 0.0 };
            let head = widths[RUN_COLUMN] + chevron + 2.0 * (size::LAMP + size::CONTROL_GAP);
            let wide = |c: usize| match c {
                AIRFOIL_COLUMN => widths[c].min(self.spec.name_max).max(if profiles { size::PROFILE[0] } else { 0.0 }),
                _ => widths[c],
            };
            let mut widest = settings.iter().filter(|&&c| listed != Some(c)).map(|&c| wide(c)).fold(head, f32::max);
            if listed.is_some() {
                let items = look.items(i);
                most = most.max(items.len());
                widest = items.iter().map(|item| crate::fonts::layout_width(ui, item, &font)).fold(widest, f32::max);
            }
            at += (widest + size::RUN_COLUMN_GAP).ceil();
            lefts.push(at);
        }
        let lefts = Rc::new(lefts);
        *list.across.borrow_mut() = Some((key, Across { lefts: lefts.clone(), items: most }));
        (lefts, most)
    }

    /// The Columns view, as `laid`. Only the runs' columns in view are
    /// drawn.
    pub fn show_columns(&mut self, ui: &mut Ui, p: &Palette, store: &mut Store, laid: &LaidColumns, draw: Draw<R>, look: &mut impl Look<R>) -> RowsDrawn<R> {
        let LaidColumns { settings, agree, tops, lefts, profiles, names, area, head, body, content, bars, viewport } = laid;
        let (profiles, names, area, head, body, content, bars, viewport) = (*profiles, *names, *area, *head, *body, *content, *bars, *viewport);
        let Draw { list, selected, shown, linked, reveal, scroll } = draw;
        let spec = self.spec;
        let runs = list.rows.len();
        let font = FontId::proportional(typeface::BASE);
        let bold = crate::fonts::bold_id(typeface::BASE);
        let heads = Rect::from_min_max(egui::pos2(viewport.left(), head.top()), egui::pos2(viewport.right(), head.bottom()));
        // The wheel scrolls through the runs: sideways, where the rows all
        // show and there is nothing to scroll down to.
        if !bars[1] && ui.rect_contains_pointer(area) {
            ui.input_mut(|i| {
                if i.smooth_scroll_delta.x == 0.0 {
                    i.smooth_scroll_delta = egui::vec2(i.smooth_scroll_delta.y, 0.0);
                }
            });
        }
        let grid = ui.scope_id().with((spec.id, "columns"));
        let mut area_ = egui::ScrollArea::both()
            .id_salt((spec.id, "columns"))
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        // Never past the end, as the rows' ([`Grid::show`]).
        let most = (content - viewport.size()).max(egui::Vec2::ZERO);
        let last = self.offsets[1];
        if let Some(x) = self.scroll_to[0].take().or(scroll).or(Some(last.x).filter(|&x| x > most.x)) {
            area_ = area_.horizontal_scroll_offset(x.clamp(0.0, most.x));
        }
        if let Some(y) = self.scroll_to[1].take().or(Some(last.y).filter(|&y| y > most.y)) {
            area_ = area_.vertical_scroll_offset(y.clamp(0.0, most.y));
        }
        let focused = ui.memory(|m| m.has_focus(spec.focus()));
        let current = self.focus_place(list, shown);
        let menu = self.menu_place(ui.ctx(), list);
        let columns_area = Rect::from_min_max(heads.min, viewport.max);
        let mut drawn = egui::Vec2::ZERO;
        let mut hovered = None;
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
        cells_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let run_at = |x: f32, offset: f32| column_at(lefts, x - viewport.left() + offset);
        let fill_of = |i: usize, hovered: Option<usize>| (selected.contains(&list.rows[i].0) && linked != Some(i), menu.or(hovered) == Some(i) || linked == Some(i));
        let scrolled = area_.show_viewport(&mut cells_ui, |ui, visible| {
            scroll_pinned(ui, area, viewport);
            drawn = visible.min.to_vec2();
            let (all, _) = ui.allocate_exact_size(content, Sense::hover());
            // Under the cells, so that theirs are the tooltips.
            let response = ui.interact(viewport, grid.with("cells"), Sense::CLICK);
            let over = |r: Rect| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
            hovered = ui.ctx().pointer_hover_pos().filter(|_| over(columns_area)).and_then(|q| run_at(q.x, drawn.x));
            let first = lefts.partition_point(|&x| x <= visible.left()).saturating_sub(1).min(runs);
            let end = lefts.partition_point(|&x| x < visible.right()).min(runs);
            let rows = tops.partition_point(|&y| y <= visible.top()).saturating_sub(1).min(settings.len())..tops.partition_point(|&y| y < visible.bottom()).min(settings.len());
            // The bands of the rows, then the runs' fills over them.
            for k in rows.clone() {
                if (k / 3) % 2 == 1 {
                    let band = Rect::from_min_max(egui::pos2(viewport.left(), all.top() + tops[k]), egui::pos2(viewport.right(), all.top() + tops[k + 1]));
                    ui.painter().rect_filled(band, 0.0, p.band);
                }
            }
            for i in first..end {
                let (id, cells) = &list.rows[i];
                let column = Rect::from_min_max(egui::pos2(all.left() + lefts[i], viewport.top()), egui::pos2(all.left() + lefts[i + 1], viewport.bottom()));
                let (selected, hovered) = fill_of(i, hovered);
                if let Some(fill) = row_fill(p, 0, selected, hovered) {
                    ui.painter().rect_filled(column, 0.0, fill);
                }
                for k in rows.clone() {
                    let c = settings[k];
                    let rect = Rect::from_min_max(egui::pos2(column.left(), all.top() + tops[k]), egui::pos2(column.right(), all.top() + tops[k + 1]));
                    let color = if list.differs[c] { p.ink } else { p.pencil };
                    let cell = &cells[c];
                    let (text, color) = if cell.0 == Cell::Empty { (NOT_USED, p.pencil) } else { (cell.1.as_str(), color) };
                    let mut cut = false;
                    if spec.items == Some(c) {
                        // An item a line, from the top; their ends under
                        // each other, so that numbers at the end line up.
                        let items = look.items(i);
                        let wide = items.iter().map(|item| crate::fonts::layout_width(ui, item, &font)).fold(0.0, f32::max);
                        for (line, item) in items.iter().enumerate() {
                            let at = egui::pos2((rect.center().x + wide / 2.0).round(), rect.top() + ROW / 2.0 + line as f32 * typeface::BASE_LINE);
                            ui.painter().text(at, egui::Align2::RIGHT_CENTER, item, font.clone(), color);
                        }
                    } else if c == AIRFOIL_COLUMN {
                        let mut middle = rect.center().y;
                        if profiles {
                            middle = rect.bottom() - ROW / 2.0;
                            // The profile centred over the name: the outline,
                            // not its box, which a thick one does not fill.
                            if let Some(outline) = look.profile(i) {
                                let [pw, ph] = size::PROFILE;
                                let left = rect.center().x - crate::profiles::width(&outline) / 2.0;
                                let profile = Rect::from_min_size(egui::pos2(left, rect.top() + size::CONTROL_GAP), egui::vec2(pw, ph));
                                let own = shown == Some(i) && !look.sums_up(i);
                                crate::profiles::paint(ui.painter(), profile, &outline, if own { p.ink } else { p.pencil });
                                ui.interact(profile, grid.with(("profile", id)), Sense::hover()).on_hover_text(i18n::s("log-profiles-tip"));
                            }
                        }
                        let name = if spec.name_max.is_finite() { widgets::elided(ui, text, &font, rect.width() - size::RUN_COLUMN_GAP + 1.0) } else { text.to_string() };
                        cut = name != text;
                        ui.painter().text(egui::pos2(rect.center().x, middle), egui::Align2::CENTER_CENTER, name, font.clone(), color);
                    } else {
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font.clone(), color);
                    }
                    if let Some(name) = name_cell(ui, spec, grid.with((id, c)), rect, viewport, cell).filter(|_| cut) {
                        name.on_hover_text(&cell.1);
                    }
                }
            }
            if let Some(i) = reveal.filter(|&i| i < runs) {
                let line = Rect::from_min_size(egui::pos2(all.left() + lefts[i], all.top() + visible.center().y), egui::vec2(lefts[i + 1] - lefts[i], 0.0));
                ui.scroll_to_rect(line, None);
            }
            response
        });
        let offset = scrolled.state.clamped_offset();
        (self.scrolled, self.scrolled_across) = (offset.x, offset.y);
        self.offsets[1] = offset;
        self.hovered_row = hovered.and_then(|i| list.order.get(i).copied());
        // A click anywhere in a run's column, its head too, picks it.
        let responses = vec![scrolled.inner, ui.interact(heads, grid.with("heads"), Sense::CLICK)];
        let pointed = |response: &egui::Response| response.interact_pointer_pos().and_then(|q| run_at(q.x, drawn.x));
        let clicked = responses.iter().find(|r| r.clicked()).and_then(pointed).map(|i| (i, ui.input(|i| i.modifiers)));
        let double = responses.iter().find(|r| r.double_clicked()).and_then(pointed);
        // The head row: the runs' numbers, the shown run's in bold under an
        // ink bar, each with its lamp; a folder (an airfoil, its run count
        // in pencil, or a search) with its chevron before its name, which
        // opens it to its runs, as columns after it.
        let painter = ui.painter().with_clip_rect(heads.intersect(ui.clip_rect()));
        let first = lefts.partition_point(|&x| x <= drawn.x).saturating_sub(1).min(runs);
        let end = lefts.partition_point(|&x| x < drawn.x + viewport.width()).min(runs);
        let mut toggle: Option<(R, bool)> = None;
        // The chevron the folders' menu is asked for on.
        let mut fold_menu = None;
        for i in first..end {
            let (id, cells) = &list.rows[i];
            let rect = Rect::from_min_max(egui::pos2(viewport.left() + lefts[i] - drawn.x, head.top()), egui::pos2(viewport.left() + lefts[i + 1] - drawn.x, head.bottom()));
            match fill_of(i, hovered) {
                (true, _) => {
                    painter.rect_filled(rect, 0.0, p.selected);
                }
                (false, true) => {
                    painter.rect_filled(rect, 0.0, p.raised);
                }
                (false, false) => {}
            }
            if shown == Some(i) {
                painter.rect_filled(Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::SHOWN_BAR)), 0.0, p.ink);
            }
            // The shown run's own column in bold; a folder it stands inside
            // wears the bar only.
            let sums_up = look.sums_up(i);
            let f = if shown == Some(i) && !sums_up { bold.clone() } else { font.clone() };
            let color = if sums_up { p.pencil } else { p.ink };
            match look.fold(i, true) {
                Some((open, tip)) => {
                    let galley = painter.layout_no_wrap(cells[RUN_COLUMN].1.clone(), f, color);
                    let group = size::ROW_CHEVRON + size::CONTROL_GAP + galley.size().x;
                    let left = (rect.center().x - group / 2.0).round();
                    let centre = egui::pos2(left + size::ROW_CHEVRON / 2.0, rect.center().y);
                    let hit = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON + size::CONTROL_GAP, HEAD)).intersect(heads);
                    let chevron = ui.interact(hit, grid.with(("open_column", id)), Sense::click());
                    let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
                    glyph.paint(&painter, centre, size::ROW_CHEVRON, if chevron.hovered() { p.ink } else { p.pencil });
                    if chevron.has_focus() {
                        let around = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON, HEAD - 2.0 * size::CONTROL_GAP)).intersect(hit);
                        painter.add(widgets::focus_border(p, around, widgets::control_radius()));
                    }
                    let x = left + size::ROW_CHEVRON + size::CONTROL_GAP;
                    painter.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
                    if chevron.secondary_clicked() {
                        fold_menu = Some(*id);
                    }
                    if chevron.on_hover_text(tip).clicked() {
                        toggle = Some((*id, !open));
                    }
                }
                None => {
                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, &cells[RUN_COLUMN].1, f, color);
                }
            }
            if let Some(lamp) = look.lamp(i) {
                let color = if lamp.alert() { p.alert } else { p.pencil };
                lamp.glyph().paint(&painter, egui::pos2(rect.left() + size::RUN_COLUMN_GAP / 2.0 + size::LAMP / 2.0, rect.center().y), size::LAMP, color);
            }
            name_cell(ui, spec, grid.with((id, RUN_COLUMN)), rect, heads, &cells[RUN_COLUMN]);
        }
        // The focus column: the same outline inside it.
        if let Some(i) = current.filter(|_| focused && content.x > 0.0) {
            let rect = Rect::from_min_max(egui::pos2(viewport.left() + lefts[i] - drawn.x, head.top()), egui::pos2(viewport.left() + lefts[i + 1] - drawn.x, viewport.bottom()));
            ui.painter().with_clip_rect(columns_area.intersect(ui.clip_rect())).add(widgets::focus_border(p, rect, egui::CornerRadius::ZERO));
        }
        // The corner: Only differences, and on a right-click, over the box
        // too, the menu of the run numbers, whose row has no name to click.
        let corner = Rect::from_min_max(head.min, egui::pos2(viewport.left(), head.bottom()));
        let ground = ui.interact(corner, grid.with("corner"), Sense::CLICK);
        let mut corner_ui = ui.new_child(egui::UiBuilder::new().max_rect(corner.shrink2(egui::vec2(size::CELL_PADDING, 0.0))).layout(Layout::left_to_right(Align::Center)));
        corner_ui.set_clip_rect(corner.intersect(ui.clip_rect()));
        let mut only = self.only_differences;
        let tip = i18n::s(spec.texts.only_differences_tip);
        let only_box = widgets::checkbox(&mut corner_ui, p, &mut only, i18n::s("runlog-only-differences")).on_hover_text(tip);
        if only_box.changed() {
            self.set_only_differences(store, only);
        }
        let corner_menu = egui::Popup::context_menu(&ground.union(only_box));
        let mut asked = menu::popup(corner_menu, p, || self.corner_menu(corner)).and_then(|does| does(self, store));
        // The rows' names, as heads: a click sorts, the funnel filters.
        let names_rect = Rect::from_min_max(body.min, egui::pos2(viewport.left(), viewport.bottom()));
        for (k, &c) in settings.iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(body.left(), body.top() + tops[k] - drawn.y), egui::vec2(names, tops[k + 1] - tops[k]));
            if !rect.intersects(names_rect) {
                continue;
            }
            // The rows' band of three reaches across their names.
            if (k / 3) % 2 == 1 {
                ui.painter().with_clip_rect(names_rect.intersect(ui.clip_rect())).rect_filled(rect, 0.0, p.band);
            }
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(names_rect.intersect(ui.clip_rect()));
            asked = self.head_cell(&mut cell, p, store, c, true, false, 0.0, &[(spec.label)(c).to_string()]).or(asked);
        }
        self.drop_head(ui.ctx(), store, true);
        let rule = egui::Stroke::new(1.0, p.rule);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, rule);
        ui.painter().vline(viewport.left() - 0.5, egui::Rangef::new(head.top(), viewport.bottom()), rule);
        let tracks = [
            // Along the whole box, under the row names too (as in the rows).
            Rect::from_min_max(egui::pos2(body.left(), viewport.bottom()), egui::pos2(viewport.right(), body.bottom())),
            Rect::from_min_max(egui::pos2(viewport.right(), body.top()), egui::pos2(body.right(), viewport.bottom())),
        ];
        for (axis, sideways) in [(0, true), (1, false)] {
            if !bars[axis] {
                continue;
            }
            let (at, all, view) = if sideways { (offset.x, content.x, viewport.width()) } else { (offset.y, content.y, viewport.height()) };
            if let Some(to) = widgets::scroll_bar(ui, p, grid.with(("bar", axis)), tracks[axis], at, all, view, sideways) {
                self.scroll_to[axis] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        if *agree {
            hint(ui, viewport, viewport, i18n::s(spec.texts.no_differences), p.pencil);
        }
        let after = (viewport.left() + content.x - drawn.x).clamp(viewport.left(), viewport.right());
        RowsDrawn {
            responses,
            clicked,
            double,
            toggle,
            fold_menu,
            head: asked,
            offset,
            run_head: (corner, corner),
            rest: Rect::from_min_max(egui::pos2(after, viewport.top()), viewport.max),
            place: Place::Across { left: viewport.left() - drawn.x, lefts: lefts.clone() },
        }
    }
}

/// The run's column `x` along them.
pub(super) fn column_at(lefts: &[f32], x: f32) -> Option<usize> {
    let i = lefts.partition_point(|&l| l <= x);
    (i >= 1 && i < lefts.len()).then(|| i - 1)
}
