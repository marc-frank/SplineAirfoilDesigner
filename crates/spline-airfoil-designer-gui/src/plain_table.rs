//! A small table of a dialog: the load window's list of files and its table
//! of mistakes. A head on the frame, rows of 22 banded in threes, numbers
//! at the right of columns as wide as their widest text, a rule round it
//! all. A click or the keys select a row; it neither sorts nor filters nor
//! moves columns, as [`crate::grid`] does. The Points tab, where cells are
//! selected and not rows, draws its own rows under this table's head
//! ([`head_band`]) and moves among them with its keys ([`row_keys`]).

use eframe::egui::{self, Key, Rect, Ui};

use crate::grid::{band, row_fill, state_fill};
use crate::theme::{size, typeface, Palette};
use crate::widgets::{self, row_blocks};

/// The height of the head.
pub const HEAD: f32 = size::CONTROL_HEIGHT;
const ROW: f32 = size::ROW_HEIGHT;

/// A column: numbers at the right of `width`, or text at the left of what
/// the columns with a width leave (one column has none).
pub struct Column<'a> {
    pub head: &'a str,
    pub width: Option<f32>,
}

/// The width of a column of numbers under `head`: its widest text and a gap.
/// The digits are tabular, so the longest of `texts` is measured alone.
pub fn numbers_width<'a>(ui: &Ui, head: &str, texts: impl Iterator<Item = &'a str>) -> f32 {
    let longest = texts.max_by_key(|t| t.chars().count()).unwrap_or_default();
    let font = egui::FontId::proportional(typeface::BASE);
    let text = crate::fonts::layout_width(ui, longest, &font);
    text.max(crate::fonts::layout_width(ui, head, &font)) + size::INSET
}

/// The band of a table's head, over a rule.
pub fn head_band(ui: &mut Ui, p: &Palette) -> Rect {
    let (band, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEAD), egui::Sense::hover());
    ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
    band
}

/// The row of `rows` that Up, Down, Page Up, Page Down, Home and End move to
/// from `current`, where one was pressed; the press is used up. A page is
/// what a `view` this tall holds. Where the current row is not `selected`,
/// an arrow or a page goes to it first.
pub fn row_keys(ui: &Ui, current: usize, selected: bool, rows: usize, view: f32) -> Option<usize> {
    let (last, page) = (rows.checked_sub(1)?, ((view / ROW).floor() as usize).max(1));
    let to = |step: usize, down: bool| match (selected, down) {
        (false, _) => current,
        (true, true) => (current + step).min(last),
        (true, false) => current.saturating_sub(step),
    };
    let targets = [
        (Key::ArrowDown, to(1, true)),
        (Key::ArrowUp, to(1, false)),
        (Key::PageDown, to(page, true)),
        (Key::PageUp, to(page, false)),
        (Key::Home, 0),
        (Key::End, last),
    ];
    let pressed = ui.input_mut(|i| targets.into_iter().filter(|(key, _)| i.consume_key(egui::Modifiers::NONE, *key)).last());
    if pressed.is_some() {
        // An arrow moves egui's focus too: not from here.
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    }
    pressed.map(|(_, to)| to)
}

/// What a row shows: a text and its colour per column, what a screen reader
/// calls it, and its tooltip.
pub struct Row<'a> {
    pub cells: Vec<(String, egui::Color32)>,
    pub name: String,
    pub tip: &'a str,
}

/// A check box before each row, and one in the head for all of them, with
/// their tooltips.
pub struct Checks<'a> {
    pub checked: &'a mut [bool],
    pub all_tip: &'a str,
    pub one_tip: &'a str,
}

pub struct PlainTable<'a> {
    pub id: &'a str,
    pub columns: &'a [Column<'a>],
    pub rows: usize,
    /// The height of the rows in view, under the head.
    pub view: f32,
    /// The row that takes the keys, and whether it is selected.
    pub current: usize,
    pub selected: bool,
}

impl PlainTable<'_> {
    /// Draws the table, `row` saying what a row shows (the room of the
    /// column without a width with it). The row clicked, or the one the keys
    /// select: Up, Down, Page Up, Page Down, Home and End move from the
    /// current row while it has them (an arrow or a page selects it first
    /// where it is not selected), and Space checks and clears its box. The
    /// current row is the table's one Tab stop beside the boxes; it keeps
    /// the keys where it is scrolled out of view.
    pub fn show<'r>(self, ui: &mut Ui, p: &Palette, mut checks: Option<Checks>, row: impl Fn(&Ui, usize, f32) -> Row<'r>) -> Option<usize> {
        let PlainTable { id, columns, rows, view, current, selected } = self;
        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
        let width = ui.available_width();
        let outline = Rect::from_min_size(ui.cursor().min, egui::vec2(width, HEAD + view));
        let boxes = if checks.is_some() { size::CONTROL_HEIGHT } else { 0.0 };
        // The rows end where the scroll bar begins, and the head's texts
        // with them.
        let bar = if rows as f32 * ROW > view { ui.spacing().scroll.allocated_width() } else { 0.0 };
        let rest = (width - 2.0 * size::ROW_INSET - bar - boxes - columns.iter().filter_map(|c| c.width).sum::<f32>()).max(0.0);
        let room = (rest - 2.0 * size::CELL_PADDING).max(0.0);
        let font = egui::FontId::proportional(typeface::BASE);
        // The text cut short, where one was.
        let paint = |ui: &Ui, rect: Rect, cells: &[(String, egui::Color32)]| {
            let mut cut = None;
            let mut x = rect.left() + size::ROW_INSET + boxes;
            for (column, (text, color)) in columns.iter().zip(cells) {
                match column.width {
                    Some(width) => {
                        let at = egui::pos2(x + width - size::CELL_PADDING, rect.center().y);
                        ui.painter().text(at, egui::Align2::RIGHT_CENTER, text, font.clone(), *color);
                    }
                    None => {
                        let at = egui::pos2(x + size::CELL_PADDING, rect.center().y);
                        if widgets::line_in(ui.painter(), at, room, text, font.clone(), *color).elided {
                            cut = Some(text.clone());
                        }
                    }
                }
                x += column.width.unwrap_or(rest);
            }
            cut
        };
        let box_rect = |r: Rect| {
            let at = egui::pos2(r.left() + size::ROW_INSET + (boxes - size::CHECK_BOX) / 2.0, r.center().y - size::CHECK_BOX / 2.0);
            Rect::from_min_size(at, egui::Vec2::splat(size::CHECK_BOX))
        };

        let head = head_band(ui, p);
        if let Some(checks) = &mut checks {
            let mut every = checks.checked.iter().all(|c| *c);
            let partly = !every && checks.checked.iter().any(|c| *c);
            let all = widgets::on_top(ui, box_rect(head), (id, "check_all"), |ui| widgets::tristate_checkbox(ui, p, &mut every, partly, "")).accessible_name(checks.all_tip);
            if all.on_hover_text(checks.all_tip).changed() {
                checks.checked.fill(every);
            }
        }
        let heads: Vec<_> = columns.iter().map(|c| (c.head.to_string(), p.ink)).collect();
        paint(ui, head, &heads);

        let scope = ui.scope_id();
        let row_id = move |i: usize| scope.with((id, "row", i));
        let mut moved = None;
        if rows > 0 && ui.memory(|m| m.has_focus(row_id(current))) {
            moved = row_keys(ui, current, selected, rows, view);
            let space = checks.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space));
            if let (true, Some(checks)) = (space, &mut checks) {
                checks.checked[current] = !checks.checked[current];
            }
            if let Some(to) = moved {
                ui.memory_mut(|m| m.request_focus(row_id(to)));
            }
        }
        let (current, selected) = (moved.unwrap_or(current), selected || moved.is_some());

        let mut clicked = None;
        let mut focused = None;
        let area = egui::ScrollArea::vertical().id_salt(id).max_height(view).min_scrolled_height(view).auto_shrink([false, false]);
        let shown = area.show_rows(ui, ROW, rows, |ui, range| {
            let (_, drawn) = ui.allocate_space(egui::vec2(ui.available_width(), range.len() as f32 * ROW));
            let top = drawn.top() - range.start as f32 * ROW;
            let rect_of = |i: usize| Rect::from_min_size(egui::pos2(drawn.left(), top + i as f32 * ROW), egui::vec2(drawn.width(), ROW));
            // Out of view, the current row is there for the keys alone.
            let hidden = (rows > 0 && !range.contains(&current)).then_some(current);
            row_blocks(ui.painter(), range.clone(), rows, |i| widgets::row_ground(rect_of(i)), |i| band(p, i));
            for i in range.chain(hidden) {
                let rect = rect_of(i);
                let sense = if i == current { egui::Sense::click() } else { egui::Sense::CLICK };
                let mut response = ui.interact(rect, row_id(i), sense);
                let is_selected = selected && i == current;
                let state = (is_selected, response.hovered());
                if let Some(fill) = state_fill(p, state) {
                    ui.painter().rect_filled(widgets::row_ground(rect), widgets::control_radius(), fill);
                }
                if response.has_focus() {
                    focused = Some((widgets::row_ground(rect), row_fill(p, i, state).unwrap_or(p.sheet)));
                }
                let Row { cells, name, tip } = row(ui, i, room);
                if let Some(whole) = paint(ui, rect, &cells) {
                    response = response.on_hover_text(whole);
                }
                if let Some(checks) = checks.as_mut().filter(|_| hidden != Some(i)) {
                    let one = widgets::on_top(ui, box_rect(rect), (id, "check", i), |ui| widgets::checkbox(ui, p, &mut checks.checked[i], ""));
                    one.accessible_name(&name).on_hover_text(checks.one_tip);
                }
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, is_selected, &name));
                if response.on_hover_text(tip).clicked() {
                    clicked = Some(i);
                }
            }
            if moved.is_some() {
                ui.scroll_to_rect_animation(rect_of(current), None, egui::style::ScrollAnimation::none());
            }
        });
        if let Some(i) = clicked {
            ui.memory_mut(|m| m.request_focus(row_id(i)));
        }
        ui.painter().rect_stroke(outline, widgets::menu_radius(), egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
        // With the keys, the row's focus border, whole over the rule round the table.
        if let Some((rect, ground)) = focused {
            ui.painter().with_clip_rect(shown.inner_rect.intersect(ui.clip_rect())).add(widgets::focus_border(p, rect, widgets::control_radius(), ground));
        }
        ui.spacing_mut().item_spacing.y = gap;
        clicked.or(moved.filter(|&to| to != self.current || !self.selected))
    }
}
