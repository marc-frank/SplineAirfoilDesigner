//! Controls of the Logbook design: form rows, segmented choices, number
//! fields with step chevrons, the sweep toggle, captions and headers. Each
//! takes its colours from the palette it is given.

use eframe::egui::{self, Button, CornerRadius, FontId, Key, Response, RichText, Sense, TextEdit, Ui, Vec2};
use spline_airfoil_designer::formatting::{decimal_point, number};

use crate::theme::{size, typeface, Glyph, Line, Palette, SettingsGrid};

/// A tooltip that a control has whether it is available or not: egui shows
/// `on_hover_text` over an enabled widget only, and `on_disabled_hover_text`
/// over a disabled one only.
pub trait Tip {
    /// Says `text` where the pointer rests on it (empty: nothing).
    fn tip(self, text: &str) -> Response;
}

impl Tip for Response {
    fn tip(self, text: &str) -> Response {
        if text.is_empty() {
            self
        } else {
            self.on_hover_text(text).on_disabled_hover_text(text)
        }
    }
}

/// What a control's tooltip says: why it is not available, or while it is
/// (`why_not` empty) what it does.
pub fn why_or<'a>(why_not: &'a str, tip: &'a str) -> &'a str {
    if why_not.is_empty() {
        tip
    } else {
        why_not
    }
}

/// The corners of a control: things you press or type into.
pub(crate) fn control_radius() -> CornerRadius {
    CornerRadius::same(size::CONTROL_RADIUS)
}

/// The corners of a menu, and of a list, table or chart framed in a panel:
/// around rows [`size::ROW_INSET`] in with a control's.
pub(crate) fn menu_radius() -> CornerRadius {
    CornerRadius::same(size::MENU_RADIUS)
}

/// A caption naming a region: its name in sentence case, Base Bold, ink.
pub fn caption(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), crate::fonts::bold_id(typeface::BASE), p.ink);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(galley.size().x, typeface::BASE_LINE), Sense::hover());
    ui.painter().galley(rect.min, galley, p.ink);
    response
}

/// Tabs that choose a block's view: Base labels in pencil, the current one
/// in ink over a 2-point ink underline (never bold, so the tabs never
/// shift), ink under the pointer; true when one was clicked, also the
/// current one (what it shows may be out of view).
pub fn caption_tabs(ui: &mut Ui, p: &Palette, current: &mut usize, names: &[&str]) -> bool {
    // The tabs' wider spacing stays with them, not the rest of the row.
    ui.scope(|ui| caption_tab_row(ui, p, current, names)).inner
}

/// The width [`caption_tabs`] take for `names`.
pub fn caption_tabs_width(ui: &Ui, names: &[&str]) -> f32 {
    let font = FontId::proportional(typeface::BASE);
    let words: f32 = names.iter().map(|name| crate::fonts::layout_width(ui, name, &font)).sum();
    words + size::WIDE_GAP * names.len().saturating_sub(1) as f32
}

fn caption_tab_row(ui: &mut Ui, p: &Palette, current: &mut usize, names: &[&str]) -> bool {
    let mut clicked = false;
    ui.spacing_mut().item_spacing.x = size::WIDE_GAP;
    // A tab is a control's height and its word with room on either side,
    // the room laid in the gap the tabs keep, so the words stand where they
    // would without it: with the keys the focus border on its edge stays
    // clear of the word, its underline and the next tab.
    let room = size::CELL_PADDING;
    let id = ui.make_persistent_id(("caption_tabs", names));
    let mut words = Vec::with_capacity(names.len());
    for (i, name) in names.iter().enumerate() {
        let galley = ui.painter().layout_no_wrap(name.to_string(), FontId::proportional(typeface::BASE), egui::Color32::PLACEHOLDER);
        ui.add_space(-room);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 2.0 * room, size::CONTROL_HEIGHT), Sense::click());
        ui.add_space(-room);
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let chosen = i == *current;
        words.push(tab_word(ui, p, rect.center(), galley, chosen, response.hovered()));
        if response.has_focus() {
            ui.painter().add(focus_border(p, rect, control_radius(), p.sheet));
        }
        // Painted, not a widget of egui's: a tab, named for a screen reader here.
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, *name));
        if response.clicked() {
            *current = i;
            clicked = true;
        }
    }
    if let Some(word) = words.get(*current) {
        tab_underline(ui, p, id, *current, words[0].min, *word);
    }
    clicked
}

/// The word of a tab about `centre`, on the line of the row's other texts:
/// in pencil, in ink under the pointer and where the tab is the one
/// `chosen`. Where it is, for its underline.
pub(crate) fn tab_word(ui: &Ui, p: &Palette, centre: egui::Pos2, galley: std::sync::Arc<egui::Galley>, chosen: bool, hovered: bool) -> egui::Rect {
    let word = egui::Rect::from_center_size(centre, Vec2::new(galley.size().x, typeface::BASE_LINE));
    ui.painter().galley(centre - galley.size() / 2.0, galley, if chosen || hovered { p.ink } else { p.pencil });
    word
}

/// The underline of the tab chosen, `key` among the tabs `id` that begin at
/// `start`, below its `word`: it slides there from the one chosen before.
pub(crate) fn tab_underline(ui: &Ui, p: &Palette, id: egui::Id, key: impl std::hash::Hash, start: egui::Pos2, word: egui::Rect) {
    let under = egui::Rect::from_min_max(egui::pos2(word.left() - 4.0, word.bottom()), egui::pos2(word.right() + 4.0, word.bottom() + 2.0));
    let under = crate::motion::slide(ui.ctx(), id, key, start, under);
    ui.painter().rect_filled(under, control_radius(), p.ink);
}

/// A determinate progress bar as wide as the room: a raised track filled
/// in ink from the left as far as `share` (0 to 1) of the work is done. A
/// screen reader reads the percentage beside it, `shown`.
pub fn progress_bar(ui: &mut Ui, p: &Palette, share: f32, shown: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::PROGRESS), Sense::hover());
    ui.painter().rect_filled(rect, control_radius(), p.raised);
    let done = rect.width() * share.clamp(0.0, 1.0);
    if done > 0.0 {
        let filled = egui::Rect::from_min_size(rect.min, Vec2::new(done, size::PROGRESS));
        ui.painter().rect_filled(filled, control_radius(), p.ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, shown));
    response
}

/// A note: Micro in pencil, under what it is about.
pub fn muted(ui: &mut Ui, p: &Palette, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text.into()).size(typeface::MICRO).color(p.pencil))
}

/// Where a locked form keeps that it is locked while it is drawn.
fn locked_id() -> egui::Id {
    egui::Id::unique("form_locked")
}

/// Runs `add` with its controls locked while `locked` (a fit runs): they
/// are disabled, and draw so that their values stay readable (design language,
/// Components: Locked) rather than as not available.
pub fn lock_form<R>(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    marked_locked(ui, !locked, |before| before || locked, add)
}

/// Runs `add` with its controls available where `available`, the rule of
/// the control itself. Where it says no they look not available also while
/// the form round them is locked: the running fit does not use them.
pub fn available_ui<R>(ui: &mut Ui, available: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    marked_locked(ui, available, |before| before && available, add)
}

/// Runs `add` enabled or not, its controls marked as locked where `mark`
/// says so of whether those round them are.
fn marked_locked<R>(ui: &mut Ui, enabled: bool, mark: impl FnOnce(bool) -> bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = locked_id();
    let before = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    ui.ctx().data_mut(|d| d.insert_temp(id, mark(before)));
    let inner = ui.add_enabled_ui(enabled, add).inner;
    ui.ctx().data_mut(|d| d.insert_temp(id, before));
    inner
}

/// How a control is drawn: live, locked while a fit runs (its value stays
/// readable), or not available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Live,
    Locked,
    Off,
}

fn state(ui: &Ui) -> State {
    if ui.is_enabled() {
        State::Live
    } else if ui.ctx().data(|d| d.get_temp::<bool>(locked_id())).unwrap_or(false) {
        State::Locked
    } else {
        State::Off
    }
}

/// A control laid on a rect already taken (a tool in a group head's row, a
/// check box in a table's row): unlike `Ui::put`, the cursor stays where
/// it is.
pub fn on_top<R>(ui: &mut Ui, rect: egui::Rect, salt: impl egui::AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = egui::UiBuilder::new().id_salt(salt).max_rect(rect).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown));
    let mut child = ui.new_child(builder);
    add(&mut child)
}

/// A sheet, what is read, on the frame: `rect` in the sheet's tone, on it
/// what `add` draws, its corners rounded by the frame drawn over them.
pub(crate) fn sheet<R>(ui: &mut Ui, p: &Palette, rect: egui::Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.painter().rect_filled(rect, CornerRadius::same(size::SHEET_RADIUS), p.sheet);
    let drawn = add(ui);
    // As wide as the corner is far from its arc, less than the gap between
    // two sheets.
    let reach = (f32::from(size::SHEET_RADIUS) * (std::f32::consts::SQRT_2 - 1.0)).ceil();
    ui.painter().rect_stroke(rect, CornerRadius::same(size::SHEET_RADIUS), egui::Stroke::new(reach, p.frame), egui::StrokeKind::Outside);
    drawn
}

/// The frame of a popover, `margin` round its content: the sheet, a rule
/// border, the menus' radius and the level-1 shadow, as the theme gives
/// them (`Palette::visuals`).
pub fn popover_frame(style: &egui::Style, margin: f32) -> egui::Frame {
    egui::Frame::popup(style).inner_margin(margin)
}

/// A form row: the label column of the settings grid, then the field.
pub fn form_row<R>(ui: &mut Ui, p: &Palette, label: &str, enabled: bool, field: impl FnOnce(&mut Ui) -> R) -> R {
    let label_width = SettingsGrid::of(ui.ctx()).label;
    labelled_row(ui, p, label, label_width, enabled, field)
}

/// A form row whose label column is `label_width` wide: a dialog's, 112
/// (design language, Dialogs). The label is Base ink, dimmed when the row is
/// off; the field takes the rest of the row, and the label names it for a
/// screen reader ([`named_by`]).
pub fn labelled_row<R>(ui: &mut Ui, p: &Palette, label: &str, label_width: f32, enabled: bool, field: impl FnOnce(&mut Ui) -> R) -> R {
    // A row starts as tall as a control: the theme's interactive size.
    ui.horizontal(|ui| {
        // A label of a control that is not available dims, also while
        // the whole form is locked (a fit runs).
        let color = if enabled && ui.is_enabled() { p.ink } else { p.disabled };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(label_width, size::CONTROL_HEIGHT), Sense::hover());
        ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.x);
        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(typeface::BASE), color);
        named_by(ui, label, field)
    })
    .inner
}

/// The tag of a [`Ui`] that holds the name of its row.
const ROW_NAME: &str = "row_name";

/// Runs `add` in a part of a row that `name`, the row's label, names for a
/// screen reader: a field, a choice of several cells or a derived value in
/// it takes the name, where it is given none of its own.
pub fn named_by<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let info = egui::UiStackInfo::default().with_tag_value(ROW_NAME, name.to_string());
    ui.scope_builder(egui::UiBuilder::new().ui_stack_info(info), add).inner
}

/// The name of the row `ui` is in ([`named_by`]), if any.
pub fn row_name(ui: &Ui) -> Option<String> {
    ui.stack().iter().find_map(|s| s.info.tags.get_downcast::<String>(ROW_NAME)).filter(|name| !name.is_empty()).cloned()
}

/// A label, the value of the row `ui` is in, with the row's name for a
/// screen reader.
pub fn value_of_row(ui: &Ui, value: Response) -> Response {
    match row_name(ui) {
        Some(name) => value.accessible_name(name),
        None => value,
    }
}

/// The primary action, the one per window, as a split button: the action
/// across `width` less a chevron part a control's height wide at its
/// right, which opens a menu of more ways to take it (`more` names that
/// part for assistive tools). The action is an ink button with its label
/// in the sheet colour (Base Bold) 12 points in from the left and its
/// shortcut at the right in the key hint grey. Each part is ink (ink
/// hover, ink pressed), raised with its label in the disabled grey where
/// it is not available, and takes the pointer and the keys on its own; a
/// 1-point line in the labels' colour, 4 short of each edge, divides them.
/// `menu` shows the chevron's menu, placed as `place` says, before the
/// chevron is drawn, so it points by where that menu stands this frame
/// ([`Glyph::drop_down`]). The action's response, then the chevron's.
#[allow(clippy::too_many_arguments)]
pub fn split_primary_button(
    ui: &mut Ui,
    p: &Palette,
    text: &str,
    key: &str,
    width: f32,
    enabled: bool,
    more: &str,
    more_enabled: bool,
    place: MenuPlace,
    menu: impl FnOnce(&mut Ui, &Response),
) -> (Response, Response) {
    let (enabled, more_enabled) = (enabled && ui.is_enabled(), more_enabled && ui.is_enabled());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    let chevron = egui::Rect::from_min_max(egui::pos2(rect.right() - size::CONTROL_HEIGHT, rect.top()), rect.max);
    let main = rect.with_max_x(chevron.left());
    let sense = |on: bool| if on { Sense::click() } else { Sense::hover() };
    let id = ui.auto_id_with("split_primary");
    let main_response = ui.interact(main, id.with("main"), sense(enabled));
    let more_response = ui.interact(chevron, id.with("more"), sense(more_enabled));
    let fills = |response: &Response, on: bool| {
        if !on {
            (p.raised, p.disabled, p.disabled)
        } else if response.is_pointer_button_down_on() {
            (p.ink_pressed, p.sheet, p.key_hint)
        } else if response.hovered() {
            (p.ink_hover, p.sheet, p.key_hint_hover)
        } else {
            (p.ink, p.sheet, p.key_hint)
        }
    };
    let r = control_radius();
    let painter = ui.painter();
    let (fill, label, hint) = fills(&main_response, enabled);
    painter.rect_filled(main, CornerRadius { nw: r.nw, sw: r.sw, ne: 0, se: 0 }, fill);
    let middle = rect.center().y;
    painter.text(egui::pos2(main.left() + size::BUTTON_PADDING, middle), egui::Align2::LEFT_CENTER, text, crate::fonts::bold_id(typeface::BASE), label);
    if !key.is_empty() {
        // In the active language's key names ("Strg+Eingabe").
        let key = crate::i18n::shortcut(key);
        painter.text(egui::pos2(main.right() - size::BUTTON_PADDING, middle), egui::Align2::RIGHT_CENTER, key, FontId::proportional(typeface::BASE), hint);
    }
    let (more_fill, _, _) = fills(&more_response, more_enabled);
    painter.rect_filled(chevron, CornerRadius { nw: 0, sw: 0, ne: r.ne, se: r.se }, more_fill);
    // The divide, in the colour of the labels it stands between.
    let line = if enabled || more_enabled { p.sheet } else { p.disabled };
    let x = chevron.left() - 0.5;
    painter.vline(x, (rect.top() + size::CONTROL_GAP)..=(rect.bottom() - size::CONTROL_GAP), egui::Stroke::new(1.0, line));
    // With the keys: each part's own border, over its fill.
    for (part, response, radius, fill) in [
        (main, &main_response, CornerRadius { nw: r.nw, sw: r.sw, ne: 0, se: 0 }, fill),
        (chevron, &more_response, CornerRadius { nw: 0, sw: 0, ne: r.ne, se: r.se }, more_fill),
    ] {
        if response.has_focus() {
            painter.add(focus_border(p, part, radius, fill));
        }
    }
    // The menu, then the chevron that points by it.
    menu(ui, &more_response);
    let (_, glyph, _) = fills(&more_response, more_enabled);
    drop_down_glyph(&more_response, place).paint(ui.painter(), chevron.center(), size::GLYPH, glyph);
    // Painted, not widgets of egui's: named for a screen reader here.
    main_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    more_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, more_enabled, more));
    let main_response = if enabled { main_response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { main_response };
    let more_response = if more_enabled { more_response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { more_response };
    (main_response, more_response)
}

/// Adds a widget of egui's for its behaviour and its name for assistive
/// tools, without drawing it: the caller paints it.
fn unpainted<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.set_opacity(0.0);
        add(ui)
    })
    .inner
}

/// A secondary button: its text and 12 points each side, no fill, a rule
/// border; raised with an edge border under the pointer, the selected fill
/// pressed; with the keys, the focus border alone, as a field's.
pub fn push_button(ui: &mut Ui, p: &Palette, enabled: bool, text: &str) -> Response {
    let width = push_button_width(ui, text);
    push_button_sized(ui, p, enabled, text, width)
}

/// A secondary button `width` wide (at least its text's), its text in the
/// middle.
pub fn push_button_sized(ui: &mut Ui, p: &Palette, enabled: bool, text: &str, width: f32) -> Response {
    let padding = ui.spacing().button_padding.x;
    ui.spacing_mut().button_padding.x = 0.0;
    let button = Button::new(text).min_size(Vec2::new(width, size::CONTROL_HEIGHT));
    let live = enabled && ui.is_enabled();
    // egui's button for its behaviour and its name; painted here, so the
    // focus is not shown as pressed.
    let response = unpainted(ui, |ui| ui.add_enabled(live, button));
    ui.spacing_mut().button_padding.x = padding;
    if live {
        paint_button(ui, p, &response);
        ui.painter().text(response.rect.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(typeface::BASE), p.ink);
    } else {
        paint_disabled_button(ui, p, &response, text, control_radius());
    }
    response
}

/// The fill and the border of a secondary button that is available.
fn paint_button(ui: &Ui, p: &Palette, response: &Response) {
    let fill = if response.is_pointer_button_down_on() {
        Some(p.selected)
    } else if response.hovered() {
        Some(p.raised)
    } else {
        None
    };
    let border = match fill {
        _ if response.has_focus() => p.focus(fill.unwrap_or(p.frame)),
        Some(_) => p.edge,
        None => p.rule,
    };
    paint_fill(ui, response, response.rect, control_radius(), fill);
    ui.painter().rect_stroke(response.rect, control_radius(), egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
}

/// The fill of a control, `response`, under the pointer, pressed, or on:
/// one comes and goes softly ([`crate::motion::fade`]).
pub(crate) fn paint_fill(ui: &Ui, response: &Response, rect: egui::Rect, radius: CornerRadius, fill: Option<egui::Color32>) {
    let fill = crate::motion::fade(ui.ctx(), response.id.with("fill"), fill.unwrap_or(egui::Color32::TRANSPARENT));
    if fill != egui::Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, radius, fill);
    }
}

/// A button that is not available: no fill, a rule border, its text in
/// the disabled grey.
pub fn paint_disabled_button(ui: &Ui, p: &Palette, response: &Response, text: &str, radius: CornerRadius) {
    let painter = ui.painter();
    painter.rect_stroke(response.rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    painter.text(response.rect.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(typeface::BASE), p.disabled);
}

/// A button's width: its text and the padding beside it.
pub fn push_button_width(ctx: &egui::Context, text: &str) -> f32 {
    crate::fonts::layout_width(ctx, text, &FontId::proportional(typeface::BASE)) + 2.0 * size::BUTTON_PADDING
}

/// A secondary button `width` wide with its text at the left and its key
/// at the right in pencil, where this copy of the app has it
/// ([`crate::keys::shown`]): the empty window's ways to start.
pub fn key_button(ui: &mut Ui, p: &Palette, text: &str, key: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    paint_button(ui, p, &response);
    let painter = ui.painter();
    let middle = rect.center().y;
    let font = FontId::proportional(typeface::BASE);
    painter.text(egui::pos2(rect.left() + size::BUTTON_PADDING, middle), egui::Align2::LEFT_CENTER, text, font.clone(), p.ink);
    painter.text(egui::pos2(rect.right() - size::BUTTON_PADDING, middle), egui::Align2::RIGHT_CENTER, crate::i18n::shortcut(crate::keys::shown(key)), font, p.pencil);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The gap at each end of a toggle of the legend strip, narrower where its
/// name is shown.
fn legend_toggle_pad(show_name: bool) -> f32 {
    if show_name { size::CELL_PADDING } else { size::LABEL_GAP }
}

/// The width of a toggle of the legend strip: its swatch with a gap each
/// side, and its name when shown.
pub fn legend_toggle_width(ui: &Ui, name: &str, show_name: bool) -> f32 {
    let swatch = size::SWATCH[0] + 2.0 * legend_toggle_pad(show_name);
    if show_name {
        swatch + size::CELL_PADDING + crate::fonts::layout_width(ui, name, &FontId::proportional(typeface::BASE))
    } else {
        swatch
    }
}

/// A toggle of the legend strip: its swatch, then its name unless the strip
/// has room for swatches only. On, it is raised with an ink label and the
/// swatch in colour (under the pointer, raised a step further); off, it has
/// no fill (raised under the pointer), a pencil label and the swatch as a
/// grey outline; disabled (a disabled Ui), no fill, and the label and the
/// swatch's outline in the disabled grey. `corners` round its ends (a split arrow takes the right
/// ones). Named by `name` for a screen reader, and its tooltip names it
/// where the name is not shown. `swatch` paints the swatch at a centre, as
/// it looks.
#[allow(clippy::too_many_arguments)]
pub fn legend_toggle(
    ui: &mut Ui,
    p: &Palette,
    name: &str,
    show_name: bool,
    on: bool,
    tooltip: &str,
    corners: CornerRadius,
    swatch: impl FnOnce(&egui::Painter, egui::Pos2, crate::plots::SwatchLook),
) -> Response {
    let width = legend_toggle_width(ui, name, show_name);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    let fill = if !enabled {
        None
    } else if response.is_pointer_button_down_on() || (on && response.hovered()) {
        // Raised a step further: the next grey of the scale.
        Some(p.selected)
    } else if on || response.hovered() {
        Some(p.raised)
    } else {
        None
    };
    let painter = ui.painter();
    paint_fill(ui, &response, rect, corners, fill);
    let left = rect.left() + legend_toggle_pad(show_name);
    let centre = egui::pos2(left + size::SWATCH[0] / 2.0, rect.center().y);
    let look = crate::plots::SwatchLook { on: on && enabled, grey: if enabled { p.edge } else { p.disabled }, ground: fill.unwrap_or(p.sheet) };
    swatch(painter, centre, look);
    if show_name {
        let color = if !enabled { p.disabled } else if on { p.ink } else { p.pencil };
        let at = egui::pos2(left + size::SWATCH[0] + size::CELL_PADDING, rect.center().y);
        painter.text(at, egui::Align2::LEFT_CENTER, name, FontId::proportional(typeface::BASE), color);
    }
    if response.has_focus() {
        painter.add(focus_border(p, rect, corners, fill.unwrap_or(p.sheet)));
    }
    // Painted, not a widget of egui's: named for a screen reader here.
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    let tip = if show_name { tooltip.to_string() } else { format!("{name}\n{tooltip}") };
    response.tip(&tip)
}

/// The arrow of a split toggle in the legend strip: a drop-down's chevron
/// that opens the toggle's popover ([`Glyph::drop_down`]): closed, it
/// points the way the popover opens (`opens_upward`, asked with the
/// arrow's response: up over the profile, down where the window leaves no
/// room above), open, back toward the arrow; raised with the toggle while
/// it is on, outlined in ink while its popover is open.
pub fn legend_arrow(
    ui: &mut Ui,
    p: &Palette,
    on: bool,
    open: bool,
    tooltip: &str,
    corners: CornerRadius,
    opens_upward: impl FnOnce(&Response) -> bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(size::SPLIT_ARROW, size::CONTROL_HEIGHT), Sense::click());
    let fill = if response.is_pointer_button_down_on() || ((on || open) && response.hovered()) {
        Some(p.selected)
    } else if on || open || response.hovered() {
        Some(p.raised)
    } else {
        None
    };
    paint_fill(ui, &response, rect, corners, fill);
    if open {
        ui.painter().rect_stroke(rect, corners, egui::Stroke::new(1.0, p.ink), egui::StrokeKind::Inside);
    } else if response.has_focus() {
        ui.painter().add(focus_border(p, rect, corners, fill.unwrap_or(p.sheet)));
    }
    let glyph = Glyph::drop_down(opens_upward(&response), open);
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, if open || on { p.ink } else { p.pencil });
    // Without a text: named for assistive tools by what it opens.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip));
    response.on_hover_text(tooltip)
}

/// Where the control that answers Enter itself and had the keys last is
/// kept ([`answers_enter`]).
fn answers_enter_id() -> egui::Id {
    egui::Id::unique("answers_enter")
}

/// A control that answers Enter itself, as a click, while it has the keys
/// (a dialog's button, a link, an icon, a number field's chevron, a plot's
/// autoscale button): a dialog's default button then leaves that Enter to
/// it ([`enter_answered_by_another`]). A check box does not answer Enter.
pub(crate) fn answers_enter(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.ctx().data_mut(|d| d.insert_temp(answers_enter_id(), response.id));
    }
}

/// Whether the control with the keys answers Enter itself
/// ([`answers_enter`]) and is another than `id`.
pub(crate) fn enter_answered_by_another(ui: &Ui, id: egui::Id) -> bool {
    ui.memory(|m| m.focused()).is_some_and(|f| f != id && ui.ctx().data(|d| d.get_temp::<egui::Id>(answers_enter_id())) == Some(f))
}

/// A checkbox: a 14-point box (field fill, edge border; checked, ink with
/// a check in the sheet colour), 8 points, then its text. A click, Space
/// or a screen reader checks and clears it, not Enter: its response says
/// so by `changed` (egui's `clicked` holds on Enter too).
pub fn checkbox(ui: &mut Ui, p: &Palette, checked: &mut bool, text: impl Into<RichText>) -> Response {
    tristate_checkbox(ui, p, checked, false, text)
}

/// The width of a checkbox with `text`: its box, the gap and the text.
pub fn checkbox_width(ui: &Ui, text: &str) -> f32 {
    size::CHECK_BOX + size::LABEL_GAP + crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE))
}

/// A checkbox that can show a bar: some of what it stands for checked. It
/// is its 14 box and its text; the row it stands in is the control height.
pub fn tristate_checkbox(ui: &mut Ui, p: &Palette, checked: &mut bool, partly: bool, text: impl Into<RichText>) -> Response {
    checkbox_in(ui, p, checked, partly, text.into(), f32::INFINITY)
}

/// A checkbox at most `most` wide: a longer text is cut with an ellipsis,
/// and whole for a screen reader and on hover.
pub fn cut_checkbox(ui: &mut Ui, p: &Palette, checked: &mut bool, text: impl Into<RichText>, most: f32) -> Response {
    checkbox_in(ui, p, checked, false, text.into(), most)
}

fn checkbox_in(ui: &mut Ui, p: &Palette, checked: &mut bool, partly: bool, text: RichText, most: f32) -> Response {
    const BOX: f32 = size::CHECK_BOX;
    let state = state(ui);
    let enabled = state == State::Live;
    let width = checkbox_width(ui, text.text());
    let cut = width > most;
    let width = width.min(most);
    let color = if enabled { p.ink } else { p.disabled };
    let name = text.text().to_string();
    let wrap = if cut { egui::TextWrapMode::Truncate } else { egui::TextWrapMode::Extend };
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(wrap), width - BOX - size::LABEL_GAP, egui::TextStyle::Body);
    let height = galley.size().y.max(BOX);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    // The pointer, Space and a screen reader's click check and clear it.
    // Enter, which egui takes for a click too, does not: it is left to
    // the window the box is in (a dialog presses its default button).
    let toggled = response.clicked()
        && (response.clicked_by(egui::PointerButton::Primary)
            || ui.input(|i| i.key_pressed(Key::Space) || i.has_accesskit_action_request(response.id, egui::accesskit::Action::Click)));
    if toggled {
        *checked = !*checked;
        response.mark_changed();
    }
    // Painted, not a widget of egui's: named, with its state, here. One
    // without a state is read as partly checked.
    response.widget_info(|| match partly {
        true => egui::WidgetInfo::labeled(egui::Role::CheckBox, enabled, &name),
        false => egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *checked, &name),
    });
    let indicator = egui::Rect::from_center_size(egui::pos2(rect.left() + BOX / 2.0, rect.center().y), Vec2::splat(BOX));
    let on = *checked || partly;
    let pressed = response.is_pointer_button_down_on();
    // With the keys (Space toggles it), the box's own border shows it: ink
    // round an empty box, as under the pointer; the edge grey round a
    // checked one, as a field's, over the ink.
    let focused = response.has_focus();
    let (fill, border) = match (state, on) {
        // Locked while a fit runs: a checked box stays readable in pencil.
        (State::Locked, true) => (p.pencil, p.pencil),
        // Not available: the box in the disabled grey.
        (State::Off, true) => (p.disabled, p.disabled),
        (State::Locked | State::Off, false) => (p.field, p.disabled),
        (State::Live, true) if pressed => (p.ink_pressed, p.ink_pressed),
        (State::Live, true) if focused => (p.ink, p.edge),
        (State::Live, true) => (p.ink, p.ink),
        (State::Live, false) if pressed => (p.selected, p.ink),
        (State::Live, false) if focused || response.hovered() => (p.field, p.ink),
        (State::Live, false) => (p.field, p.edge),
    };
    let fill = crate::motion::fade(ui.ctx(), response.id.with("fill"), fill);
    ui.painter().rect(indicator, CornerRadius::same(size::INNER_RADIUS), fill, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    if partly {
        Glyph::Dash.paint(ui.painter(), indicator.center(), BOX, p.sheet);
    } else if *checked {
        Glyph::Check.paint(ui.painter(), indicator.center(), BOX, p.sheet);
    }
    ui.painter().galley(egui::pos2(indicator.right() + size::LABEL_GAP, rect.center().y - galley.size().y / 2.0), galley, color);
    let response = response.on_hover_cursor(egui::CursorIcon::Default);
    if cut {
        response.on_hover_text(name)
    } else {
        response
    }
}

/// A scroll bar in `track`, down it or (`sideways`) along it, for a view
/// showing `view` of `content` from `offset`: the scroll thumb, the edge
/// grey under the pointer. Dragging the thumb or clicking the track (a
/// page) returns the new offset. egui's own bars (`ScrollArea`) look the
/// same (`theme::install`).
#[allow(clippy::too_many_arguments)]
pub fn scroll_bar(ui: &mut Ui, p: &Palette, id: egui::Id, track: egui::Rect, offset: f32, content: f32, view: f32, sideways: bool) -> Option<f32> {
    scroll_thumb(ui, p, id, track, offset, content, view, sideways).map(|to| match to {
        ThumbMove::Dragged(to) | ThumbMove::Clicked { page: to, .. } => to,
    })
}

/// What the pointer did on a scroll bar ([`scroll_thumb`]).
enum ThumbMove {
    /// The thumb dragged, to this offset.
    Dragged(f32),
    /// The track clicked at `at` along it, where a page that way leads to
    /// the offset `page`.
    Clicked { at: f32, page: f32 },
}

/// The thumb of every scroll bar the app draws itself, and what the pointer
/// does with it.
#[allow(clippy::too_many_arguments)]
fn scroll_thumb(ui: &mut Ui, p: &Palette, id: egui::Id, track: egui::Rect, offset: f32, content: f32, view: f32, sideways: bool) -> Option<ThumbMove> {
    let range = (content - view).max(0.0);
    if range <= 0.0 {
        return None;
    }
    // Along the bar and across it.
    let along = |v: Vec2| if sideways { v.x } else { v.y };
    let place = |along: f32, across: f32| if sideways { Vec2::new(along, across) } else { Vec2::new(across, along) };
    let inner = thumb_track(track, sideways);
    let room = along(inner.size());
    let length = (room * view / content).max(size::SCROLL_HANDLE_MIN).min(room);
    let travel = (room - length).max(1.0);
    let start = travel * (offset / range).clamp(0.0, 1.0);
    let across = if sideways { inner.height() } else { inner.width() };
    let handle = egui::Rect::from_min_size(inner.min + place(start, 0.0), place(length, across));
    // Neither is a Tab stop: the keys scroll the view they belong to.
    let track_response = ui.interact(track, id.with("track"), Sense::CLICK);
    track_response.widget_info(|| egui::WidgetInfo::new(egui::Role::ScrollBar));
    let response = ui.interact(handle, id.with("handle"), Sense::DRAG);
    let color = if response.hovered() || response.dragged() { p.edge } else { p.scroll_thumb };
    ui.painter().rect_filled(handle, control_radius(), color);
    if response.dragged_by(egui::PointerButton::Primary) {
        // The thumb stays where the pointer took it, also after the pointer
        // was past the bar's end.
        let grip = response.id.with("grip");
        if let Some(pressed) = ui.input(|i| i.pointer.press_origin()).filter(|_| response.drag_started()) {
            ui.data_mut(|d| d.insert_temp(grip, along(pressed - handle.min)));
        }
        let grip: f32 = ui.data(|d| d.get_temp(grip)).unwrap_or_default();
        let to = along(response.interact_pointer_pos()? - inner.min) - grip;
        return Some(ThumbMove::Dragged((to * range / travel).clamp(0.0, range)));
    }
    if track_response.clicked() {
        let at = along(track_response.interact_pointer_pos()?.to_vec2());
        let page = if at < along(handle.min.to_vec2()) { -view } else { view };
        return Some(ThumbMove::Clicked { at, page: (offset + page).clamp(0.0, range) });
    }
    None
}

/// Where a scroll bar's thumb runs in its `track` (and a ruler's ticks
/// are): its whole length, a margin in from its sides.
pub fn thumb_track(track: egui::Rect, sideways: bool) -> egui::Rect {
    let margin = size::SCROLL_HANDLE_MARGIN;
    track.shrink2(if sideways { Vec2::new(0.0, margin) } else { Vec2::new(margin, 0.0) })
}

/// The scroll bar of a left column's form (the settings, the mix) stands in
/// the column's right inset, at the place and with the look it has
/// elsewhere, but takes no width: the form's controls end on the right edge
/// of the area pinned under it whether it scrolls or not.
pub fn scroll_in_the_inset(ui: &mut Ui) {
    let scroll = &mut ui.spacing_mut().scroll;
    *scroll = egui::style::ScrollStyle {
        // What is scrolled past the head or the area fades out there.
        fade: egui::style::ScrollFadeStyle { strength: 1.0, size: size::INSET },
        floating: true,
        floating_width: scroll.bar_width,
        floating_allocated_width: 0.0,
        dormant_handle_opacity: 1.0,
        active_handle_opacity: 1.0,
        interact_handle_opacity: 1.0,
        ..*scroll
    };
}

/// The width of a number field that can show `texts` (its least and
/// greatest values): the widest with a space after it, and the room for
/// the padding and the step chevrons.
pub fn spin_width(ui: &Ui, texts: &[&str]) -> f32 {
    let font = FontId::proportional(typeface::BASE);
    texts.iter().map(|t| crate::fonts::layout_width(ui, &format!("{t} "), &font)).fold(0.0, f32::max) + size::SPIN_EXTRA
}

/// Qt selects a field's text when the focus comes by keyboard (or with a
/// dialog's opening), not by a click: typing then replaces it.
fn select_on_focus(ui: &Ui, response: &Response, chars: usize) {
    if !response.gained_focus() || ui.input(|i| i.pointer.any_pressed() || i.pointer.any_down()) {
        return;
    }
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), response.id) {
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(chars));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), response.id);
    }
}

/// Whether a field's text or hint is wider than its `room`.
fn field_too_long(ui: &Ui, shown: &str, room: f32) -> bool {
    crate::fonts::layout_width(ui, shown, &FontId::proportional(typeface::BASE)) > room
}

/// A field's text or hint `shown` whole on hover where it is wider than
/// its `room`; the caller's own tooltip follows it. Not the description
/// for a screen reader, which is the caller's: the value is whole there.
fn whole_on_hover(ui: &Ui, response: Response, shown: &str, room: f32) -> Response {
    if !field_too_long(ui, shown, room) {
        return response;
    }
    let whole = |ui: &mut Ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(shown);
    };
    response.on_hover_ui(whole).on_disabled_hover_ui(whole)
}

/// A one-line text field (a number field's frame, without the step
/// chevrons). A text or hint longer than the field is whole on hover; the
/// hint is cut with an ellipsis, the text scrolls with the cursor.
pub fn text_field(ui: &mut Ui, p: &Palette, id_salt: &str, text: &mut String, width: f32, hint: &str) -> Response {
    field_body(ui, p, id_salt, text, width, hint, false).0
}

/// A text field with a clear button (a cross at the right while it holds
/// text); true with the response when the button was clicked. The caller
/// empties the field (it may first use what it held), which has the keys
/// then.
pub fn clearable_field(ui: &mut Ui, p: &Palette, id_salt: &str, text: &mut String, width: f32, hint: &str) -> (Response, bool) {
    field_body(ui, p, id_salt, text, width, hint, true)
}

/// What marks the id of a text field, which a number field is not.
const TEXT_FIELD: &str = "text field";

/// Whether a text field has the keys, not a number field: undo and redo
/// there step through its text.
pub fn text_field_has_keys(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused()).is_some_and(|id| ctx.data(|d| d.get_temp::<()>(id.with(TEXT_FIELD))).is_some())
}

/// Begins the text undo of the field `response` anew where it just got the
/// keys: what was in it before is not its to take back.
pub fn undo_from_here(ui: &Ui, response: &Response) {
    if !response.gained_focus() {
        return;
    }
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), response.id) {
        state.clear_undoer();
        state.store(ui.ctx(), response.id);
    }
}

/// The frame of a text or number field: the field fill, a rule on three
/// sides and an edge at the bottom (3:1 on the frame), the edge all round
/// under the pointer or with the keys. No focus ring: the caret and the
/// edge border show the focus, and nothing beside the field is covered.
/// The alert all round once Enter, Tab or a click elsewhere has met a
/// text the field cannot read, until that text is edited or dropped
/// (`alert`). Not available, it has no fill and a rule border; locked
/// while a fit runs, neither, so nothing looks editable.
fn field_frame(p: &Palette, rect: egui::Rect, state: State, hovered: bool, focused: bool, alert: bool) -> egui::Shape {
    let radius = control_radius();
    let mut shapes = Vec::new();
    match state {
        State::Locked => return egui::Shape::Noop,
        State::Off => {
            return egui::Shape::Rect(egui::epaint::RectShape::stroke(rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside));
        }
        State::Live => {}
    }
    let border = if alert { p.alert } else if hovered || focused { p.edge } else { p.rule };
    shapes.push(egui::Shape::Rect(egui::epaint::RectShape::new(rect, radius, p.field, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside)));
    if !(hovered || focused || alert) {
        shapes.push(bottom_edge(p, rect));
    }
    egui::Shape::Vec(shapes)
}

/// The edge along the bottom of a field at rest, from the middle of its one
/// lower corner to that of the other.
fn bottom_edge(p: &Palette, rect: egui::Rect) -> egui::Shape {
    const STEPS: usize = 4;
    let half = Line::Thin.width() / 2.0;
    let r = f32::from(size::CONTROL_RADIUS) - half;
    let line = rect.shrink(half);
    // Down the left corner from its middle; the right one is its mirror.
    let corner = |k: usize| std::f32::consts::FRAC_PI_4 * (1.0 + k as f32 / STEPS as f32);
    let left = (0..=STEPS).map(|k| line.left_bottom() + Vec2::new(r - r * corner(k).cos(), r * corner(k).sin() - r));
    let right = (0..=STEPS).rev().map(|k| line.right_bottom() + Vec2::new(r * corner(k).cos() - r, r * corner(k).sin() - r));
    egui::Shape::line(left.chain(right).collect(), egui::Stroke::new(Line::Thin.width(), p.edge))
}

/// A field's value: ink; locked while a fit runs, pencil, readable (it is
/// what is being fitted); not available, the disabled grey.
fn value_color(p: &Palette, state: State) -> egui::Color32 {
    match state {
        State::Live => p.ink,
        State::Locked => p.pencil,
        State::Off => p.disabled,
    }
}

/// The focus as a field shows it ([`field_frame`]): with the keys a
/// control's own border, whole, 1 point, in the edge grey, on the control's
/// edge and inside it, so it covers nothing in the control or beside it.
/// `ground` is what it is drawn on: where the edge grey does not stand out
/// there, as on a selected row, it takes another ([`Palette::focus`]).
/// A control without a border of its own (a flat icon button, a toggle of
/// the legend strip, a head, a link) takes this one in its place. A check
/// box, whose border is the edge grey already, and the track of a choice
/// (a segmented one, the continuity matrix) have it in ink instead.
pub(crate) fn focus_border(p: &Palette, rect: egui::Rect, radius: CornerRadius, ground: egui::Color32) -> egui::Shape {
    egui::Shape::Rect(egui::epaint::RectShape::stroke(rect, radius, egui::Stroke::new(Line::Thin.width(), p.focus(ground)), egui::StrokeKind::Inside))
}

#[allow(clippy::too_many_arguments)]
fn field_body(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    text: &mut String,
    width: f32,
    hint: &str,
    clearable: bool,
) -> (Response, bool) {
    let state = state(ui);
    let enabled = state == State::Live;
    let (outer, frame_response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    let show_clear = clearable && enabled && !text.is_empty();
    let edit_rect = if clearable { egui::Rect::from_min_max(outer.min, egui::pos2(outer.right() - size::FIELD_CLEAR, outer.bottom())) } else { outer };
    let background = ui.painter().add(egui::Shape::Noop);
    let padding = size::CELL_PADDING;
    let edit = TextEdit::singleline(text)
        .id(ui.make_persistent_id(id_salt))
        .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: padding as i8, right: padding as i8, top: 0, bottom: 0 }))
        .hint_text(RichText::new(hint).color(p.pencil))
        .text_color(value_color(p, state))
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(edit_rect.width() - 2.0 * padding)
        .min_size(edit_rect.size());
    let response = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect)).add(edit);
    ui.data_mut(|d| d.insert_temp(response.id.with(TEXT_FIELD), ()));
    // Named by its row for a screen reader, else by its hint; without one,
    // by its tooltip.
    if let Some(name) = row_name(ui).or_else(|| (!hint.is_empty()).then(|| hint.to_string())) {
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
    }
    let response = whole_on_hover(ui, response, if text.is_empty() { hint } else { text.as_str() }, edit_rect.width() - 2.0 * padding);
    select_on_focus(ui, &response, text.chars().count());
    let mut hovered = response.hovered() || frame_response.hovered();
    let mut cleared = false;
    if show_clear {
        let button = egui::Rect::from_min_max(egui::pos2(outer.right() - size::FIELD_CLEAR, outer.top()), outer.max);
        let clear =
            ui.interact(button, ui.make_persistent_id((id_salt, "clear")), Sense::click()).on_hover_cursor(egui::CursorIcon::Default);
        let color = if clear.hovered() { p.ink } else { p.pencil };
        Glyph::Cross.paint(ui.painter(), button.center(), size::GLYPH * 0.75, color);
        clear.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::s("window-clear-field")));
        // A Tab stop of its own: with the keys, its border, as a field's.
        if clear.has_focus() {
            ui.painter().add(focus_border(p, button, control_radius(), p.field));
        }
        // The cross is part of the field: the pointer on it is on the field,
        // and a click there leaves the keys in the text.
        hovered |= clear.hovered();
        cleared = clear.clicked();
        if cleared {
            // An Enter that pressed it is used up: the text has the keys
            // from here on, and a dialog's default would take it as its own.
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            response.request_focus();
        }
    }
    ui.painter().set(background, field_frame(p, outer, state, hovered, response.has_focus(), false));
    (response, cleared)
}

/// The temperature slider: a 4-point groove from cool to warm and a
/// 12-point round handle; values -100 to 100. The pointer within 4 of the
/// middle, dragged or clicked, gives neutral. With the keys, the handle's
/// border in the edge grey; Left and Right step 5, Page Down and Page Up 25,
/// Home and End go to the ends, 0 back to neutral.
pub fn temperature_slider(ui: &mut Ui, p: &Palette, value: &mut i32, width: f32) -> Response {
    let height = size::CONTROL_HEIGHT;
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let handle = 12.0;
    let span = (rect.left() + handle / 2.0)..=(rect.right() - handle / 2.0);
    let mut wanted = None;
    if let Some(pos) = response.interact_pointer_pos().filter(|_| response.dragged_by(egui::PointerButton::Primary) || response.clicked()) {
        let t = ((pos.x - span.start()) / (span.end() - span.start())).clamp(0.0, 1.0);
        let v = (-100.0 + 200.0 * t).round() as i32;
        wanted = Some(if v.abs() <= 4 { 0 } else { v });
    }
    if response.has_focus() {
        // The arrows are the slider's, not a move of the focus.
        let arrows = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let keys = [(Key::ArrowLeft, -5), (Key::ArrowRight, 5), (Key::PageDown, -25), (Key::PageUp, 25), (Key::Home, -200), (Key::End, 200)];
        for (key, step) in keys {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                wanted = Some((wanted.unwrap_or(*value) + step).clamp(-100, 100));
            }
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Num0)) {
            wanted = Some(0);
        }
    }
    if let Some(v) = wanted.filter(|v| v != value) {
        *value = v;
        response.mark_changed();
    }
    // The groove, exaggerated from cool to warm so it can be read.
    let groove = egui::Rect::from_center_size(rect.center(), Vec2::new(width, 4.0));
    let steps = 32;
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let color = crate::theme::temperature_groove(t);
        let x = groove.left() + t * groove.width();
        mesh.colored_vertex(egui::pos2(x, groove.top()), color);
        mesh.colored_vertex(egui::pos2(x, groove.bottom()), color);
        if i > 0 {
            let k = 2 * i as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    let x = span.start() + (*value as f32 + 100.0) / 200.0 * (span.end() - span.start());
    let fill = if response.hovered() || response.dragged() { p.ink_hover } else { p.ink };
    let centre = egui::pos2(x, rect.center().y);
    // With the keys, the handle's own border in the edge grey, as a
    // field's (the sheet colour else).
    let border = if response.has_focus() { p.edge } else { p.sheet };
    ui.painter().circle(centre, handle / 2.0, fill, egui::Stroke::new(1.0, border));
    // Painted, not a widget of egui's: a slider for a screen reader.
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), crate::i18n::s("window-temperature")));
    response
}

/// What an icon button shows of itself, beside the pointer and the keys.
struct IconLook {
    /// Not available, its glyph dims and it takes no click.
    enabled: bool,
    /// A button that is a state: whether it is on, which a screen reader
    /// says too.
    on: Option<bool>,
    /// A popover it opens is open, one that egui does not keep for it.
    open: bool,
    /// Room at its right for what the caller paints there.
    beside: f32,
}

impl IconLook {
    /// A button that acts.
    fn action(enabled: bool) -> Self {
        IconLook { enabled, on: None, open: false, beside: 0.0 }
    }
}

/// The flat icon button, 26 square, that every one but the round one is: a
/// 16-point glyph in ink with no fill until it is under the pointer, raised
/// there and while it is on, `selected` pressed and while the popover it
/// opens is open; with the keys the focus border. Named `name` for a
/// screen reader (and the tests), `tooltip` on hover.
fn icon_button(ui: &mut Ui, p: &Palette, glyph: impl Into<Option<Glyph>>, look: IconLook, name: &str, tooltip: &str) -> Response {
    let enabled = look.enabled && ui.is_enabled();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let side = size::CONTROL_HEIGHT;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(side + look.beside, side), sense);
    if enabled {
        let open = look.open || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let fill = if open || response.is_pointer_button_down_on() {
            Some(p.selected)
        } else if look.on == Some(true) || response.hovered() {
            Some(p.raised)
        } else {
            None
        };
        paint_fill(ui, &response, rect, control_radius(), fill);
        if response.has_focus() {
            ui.painter().add(focus_border(p, rect, control_radius(), fill.unwrap_or(p.frame)));
        }
    }
    let centre = egui::pos2(rect.left() + side / 2.0, rect.center().y);
    if let Some(glyph) = glyph.into() {
        glyph.paint(ui.painter(), centre, size::GLYPH, if enabled { p.ink } else { p.disabled });
    }
    response.widget_info(|| match look.on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name),
        None => egui::WidgetInfo::labeled(egui::Role::Button, enabled, name),
    });
    response.tip(tooltip)
}

/// An icon button named by its tooltip.
pub fn flat_icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, tooltip: &str) -> Response {
    icon_button(ui, p, glyph, IconLook::action(true), spoken(tooltip), tooltip)
}

/// An icon button with a name of its own, today's label of what it does:
/// "Load settings", "Delete". Not available, its tooltip says why.
pub fn named_icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, enabled: bool, name: &str, tooltip: &str) -> Response {
    icon_button(ui, p, glyph, IconLook::action(enabled), name, tooltip)
}

/// An icon button whose glyph is the chevron of the menu of `rows` items
/// that `menu` shows below it: painted once the menu is placed, so that it
/// points by it ([`drop_down_glyph`]).
pub fn menu_icon_button<R>(ui: &mut Ui, p: &Palette, name: &str, tooltip: &str, rows: usize, menu: impl FnOnce(&Response) -> R) -> R {
    let response = icon_button(ui, p, None, IconLook::action(true), name, tooltip);
    let done = menu(&response);
    drop_down_glyph(&response, MenuPlace::below(MenuPlace::menu_rows(rows))).paint(ui.painter(), response.rect.center(), size::GLYPH, p.ink);
    done
}

/// An icon button that is a state (a sweep toggle, the filter's Invert, a
/// weight's lock): raised while on, and named with its state.
pub fn named_icon_toggle(ui: &mut Ui, p: &Palette, glyph: Glyph, enabled: bool, on: bool, name: &str, tooltip: &str) -> Response {
    icon_button(ui, p, glyph, IconLook { on: Some(on), ..IconLook::action(enabled) }, name, tooltip)
}

/// An icon button of a popover that the caller knows to be `open` (the
/// message log's, and Mixing's Add airfoil list, which has an id of its
/// own), with room `beside` it for the caller's count. The others with a
/// popup need none of this: egui keeps it by the button's id.
#[allow(clippy::too_many_arguments)]
pub fn popover_icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, enabled: bool, open: bool, beside: f32, name: &str, tooltip: &str) -> Response {
    icon_button(ui, p, glyph, IconLook { open, beside, ..IconLook::action(enabled) }, name, tooltip)
}

/// A round icon button that floats beside a list's cells at `centre` (the log's,
/// that brings the newest run back into view): a 26 circle on the frame in
/// a rule border, the glyph in ink; raised under the pointer, `selected`
/// pressed; with the keys the colour of its border shows them
/// ([`Palette::focus`]). Always with its tooltip, and named by it.
pub fn round_icon_button(ui: &mut Ui, p: &Palette, id: egui::Id, centre: egui::Pos2, glyph: Glyph, tooltip: &str) -> Response {
    let side = size::CONTROL_HEIGHT;
    let rect = egui::Rect::from_center_size(centre, Vec2::splat(side));
    let response = ui.interact(rect, id, Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        p.selected
    } else if response.hovered() {
        p.raised
    } else {
        p.frame
    };
    let border = if response.has_focus() { p.focus(fill) } else { p.rule };
    let width = Line::Thin.width();
    ui.painter().circle(centre, (side - width) / 2.0, fill, egui::Stroke::new(width, border));
    glyph.paint(ui.painter(), centre, size::GLYPH, p.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, spoken(tooltip)));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tooltip)
}

/// What is dragged between two regions: a grab area along `line`
/// (horizontal or vertical), the gap between them or 1 point, at least 6
/// across, which shows the resize cursor. Under the pointer and while it is
/// dragged a line shows in its middle, short of the sheets' corners. The
/// caller moves the regions with the drag; a double-click puts them back.
pub fn drag_rule(ui: &mut Ui, p: &Palette, id: egui::Id, line: egui::Rect) -> Response {
    let across = line.width() < line.height();
    let more = |width: f32| ((size::GRAB - width) / 2.0).max(0.0);
    let grab = if across { line.expand2(Vec2::new(more(line.width()), 0.0)) } else { line.expand2(Vec2::new(0.0, more(line.height()))) };
    // Not a Tab stop: the keys do nothing with it.
    let response = ui.interact(grab, id, Sense::CLICK | Sense::DRAG);
    let cursor = if across { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
    let response = response.on_hover_cursor(cursor);
    if response.dragged_by(egui::PointerButton::Primary) {
        ui.ctx().set_cursor_icon(cursor);
    }
    let shown = crate::motion::fade(ui.ctx(), id.with("line"), if response.hovered() || response.dragged() { p.edge } else { egui::Color32::TRANSPARENT });
    if shown != egui::Color32::TRANSPARENT {
        let (long, thick) = ((line.width().max(line.height()) - 2.0 * f32::from(size::SHEET_RADIUS)).max(0.0), Line::Thick.width());
        let mark = egui::Rect::from_center_size(line.center(), if across { Vec2::new(thick, long) } else { Vec2::new(long, thick) });
        ui.painter().rect_filled(mark, control_radius(), shown);
    }
    response
}

/// What an icon button is called for a screen reader: its tooltip without
/// the shortcut in brackets at its end.
pub fn spoken(tooltip: &str) -> &str {
    match tooltip.rfind(" (") {
        Some(k) if tooltip.ends_with(')') => &tooltip[..k],
        _ => tooltip,
    }
}

/// How long a copy button shows that it copied, in seconds.
const COPIED_SHOWN: f64 = 1.5;

/// The button that copies the content of the block it stands in: a flat
/// glyph of two sheets, at the right end of the block's header row and
/// not a worded button under the block. After `mark_copied` it shows a
/// check for a moment: the answer where it was asked. Not available where
/// there is a `why_not`, which its tooltip then says.
pub fn copy_button(ui: &mut Ui, p: &Palette, why_not: Option<&str>, tooltip: &str) -> Response {
    let enabled = why_not.is_none();
    let now = ui.input(|i| i.time);
    // The id the button gets.
    let left = ui.ctx().data(|d| d.get_temp::<f64>(ui.next_auto_id())).map(|at| COPIED_SHOWN - (now - at)).filter(|left| enabled && *left > 0.0);
    if let Some(left) = left {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    // Without a text: named for assistive tools by what it does.
    let (glyph, name) = if left.is_some() { (Glyph::Copied, "window-copied") } else { (Glyph::Copy, "window-copy") };
    icon_button(ui, p, glyph, IconLook::action(enabled), crate::i18n::s(name), why_not.unwrap_or(tooltip))
}

/// The copy button `button` copied: it shows so for a moment.
pub fn mark_copied(ctx: &egui::Context, button: &Response) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(button.id, now));
    ctx.request_repaint();
}

/// A segmented choice of two to four options: cells that share `width`,
/// equal or, where a label is wider than that, each with the same room
/// around its label, on one track ([`choice_cells`]). True when the choice
/// changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32) -> bool {
    segmented_why(ui, p, value, items, width, "")
}

/// A segmented choice outside the settings column (the log's top row):
/// each cell as wide as its label with 8 each side (design language, The log:
/// Top row).
pub fn segmented_by_labels<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)]) -> bool {
    let cells = label_cells(ui, items.iter().map(|i| i.1));
    segmented_cells(ui, p, value, items, &cells, "")
}

/// The width of [`segmented_by_labels`] of these labels.
pub fn segmented_by_labels_width(ui: &Ui, labels: &[&str]) -> f32 {
    *label_cells(ui, labels.iter().copied()).last().unwrap_or(&0.0)
}

/// The left edges of cells as wide as their labels with 8 each side, and
/// last where the last ends.
fn label_cells<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str>) -> Vec<f32> {
    let font = FontId::proportional(typeface::BASE);
    let mut edges = vec![0.0];
    for label in labels {
        let width = (crate::fonts::layout_width(ui, label, &font) + 2.0 * size::LABEL_GAP).ceil();
        edges.push(edges.last().unwrap() + width);
    }
    edges
}

/// A segmented choice that says `why_not` over every cell while it is not
/// available (else each cell's own tooltip).
pub fn segmented_why<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32, why_not: &str) -> bool {
    let n = items.len();
    let width = width.round();
    let mut cells: Vec<f32> = (0..=n).map(|i| cell_edge(width, i, n)).collect();
    let font = FontId::proportional(typeface::BASE);
    let labels: Vec<f32> = items.iter().map(|i| crate::fonts::layout_width(ui, i.1, &font)).collect();
    if labels.iter().any(|&label| label > width / n as f32) {
        let room = (width - labels.iter().sum::<f32>()) / n as f32;
        for i in 1..n {
            cells[i] = (labels[..i].iter().sum::<f32>() + room * i as f32).round();
        }
    }
    segmented_cells(ui, p, value, items, &cells, why_not)
}

/// One Tab stop for a group of cells that holds one choice (a segmented
/// choice, the continuity matrix) over `whole`: the cells take clicks, the
/// group takes the focus. Whether it has the focus, and an arrow pressed
/// then, for the caller to move the choice; the arrows then move nothing
/// else. For a screen reader the
/// group is named by its row, or without one by the labels of its `cells`;
/// its value is the `chosen` one.
fn choice_focus(ui: &mut Ui, id: egui::Id, whole: egui::Rect, cells: &[&str], chosen: &str) -> (bool, Option<egui::Key>) {
    if !ui.is_enabled() {
        return (false, None);
    }
    let response = ui.interact(whole, id, Sense::FOCUSABLE);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::RadioGroup, true, row_name(ui).unwrap_or_else(|| cells.join(", "))));
    ui.ctx().accesskit_node_builder(id, |node| node.set_value(chosen));
    if !response.has_focus() {
        return (false, None);
    }
    let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
    let key = [egui::Key::ArrowLeft, egui::Key::ArrowRight, egui::Key::ArrowUp, egui::Key::ArrowDown]
        .into_iter()
        .find(|&key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)));
    (true, key)
}

/// A cell of a group that holds one choice.
struct ChoiceCell<'a> {
    rect: egui::Rect,
    id: egui::Id,
    text: &'a str,
    enabled: bool,
    tip: std::borrow::Cow<'a, str>,
}

/// Draws the group `id` of `cells` that holds one choice, the `chosen` one,
/// over `whole` ([`choice_focus`]), of a segmented choice or the continuity
/// matrix: a raised track, on it the ink marker of the cell chosen, its
/// label in the sheet colour, which slides to the next one chosen; another
/// cell is a step darker under the pointer. `focused`, the track has an ink
/// outline. Not available, there is no track but a rule outline, the labels
/// dim and the chosen cell stays readable in the edge grey. The cells take
/// clicks only, not the focus: the group is one Tab stop. The cell clicked.
fn choice_cells(ui: &Ui, p: &Palette, id: egui::Id, whole: egui::Rect, cells: &[ChoiceCell], chosen: Option<usize>, focused: bool) -> Option<usize> {
    let painter = ui.painter();
    if cells.iter().any(|cell| cell.enabled) {
        painter.rect_filled(whole, control_radius(), p.raised);
    } else {
        painter.rect_stroke(whole, control_radius(), egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    }
    let inner = CornerRadius::same(size::INNER_RADIUS);
    let mut marker = None;
    let mut clicked = None;
    for (i, cell) in cells.iter().enumerate() {
        let (enabled, checked) = (cell.enabled, chosen == Some(i));
        let response = ui.interact(cell.rect, cell.id, if enabled { Sense::CLICK } else { Sense::hover() });
        let pressed = enabled && response.is_pointer_button_down_on();
        let hovered = enabled && response.hovered();
        let ground = cell.rect.shrink(size::TRACK_INSET);
        if checked {
            marker = Some((i, ground, if !enabled { p.edge } else if pressed { p.ink_pressed } else if hovered { p.ink_hover } else { p.ink }));
        }
        let fill = (hovered && !checked).then_some(if pressed { p.rule } else { p.selected });
        paint_fill(ui, &response, ground, inner, fill);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, checked, cell.text));
        if response.tip(&cell.tip).clicked() && !checked {
            clicked = Some(i);
        }
    }
    let marker = marker.map(|(i, ground, fill)| (crate::motion::slide(ui.ctx(), id.with("marker"), i, whole.min, ground), fill));
    if let Some((at, fill)) = marker {
        painter.rect_filled(at, inner, fill);
    }
    let font = FontId::proportional(typeface::BASE);
    for cell in cells {
        // The label turns with the marker that slides over it.
        let covered = marker.map_or(0.0, |(at, _)| {
            let part = at.intersect(cell.rect).size().max(Vec2::ZERO);
            part.x * part.y / cell.rect.shrink(size::TRACK_INSET).area()
        });
        let bare = if cell.enabled { p.ink } else { p.disabled };
        let label = bare.lerp_to_gamma(p.sheet, covered.clamp(0.0, 1.0));
        painter.text(cell.rect.center(), egui::Align2::CENTER_CENTER, cell.text, font.clone(), label);
    }
    if focused {
        painter.rect_stroke(whole, control_radius(), egui::Stroke::new(1.0, p.ink), egui::StrokeKind::Inside);
    }
    clicked
}

/// A segmented choice of cells from `cells[i]` to `cells[i + 1]`.
fn segmented_cells<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], cells: &[f32], why_not: &str) -> bool {
    let mut changed = false;
    let n = items.len();
    let width = cells[n];
    let enabled = ui.is_enabled();
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    // Left and Right move the choice while the group has the focus.
    let at = items.iter().position(|(item, _, _)| *item == *value);
    let labels: Vec<&str> = items.iter().map(|i| i.1).collect();
    let group = ui.make_persistent_id(("segmented", &labels));
    let (focused, key) = choice_focus(ui, group, whole, &labels, at.map_or("", |i| labels[i]));
    let moved = match (key, at) {
        (Some(egui::Key::ArrowLeft), Some(i)) if i > 0 => Some(i - 1),
        (Some(egui::Key::ArrowRight), Some(i)) if i + 1 < n => Some(i + 1),
        _ => None,
    };
    if let Some(i) = moved {
        *value = items[i].0;
        changed = true;
    }
    let cells: Vec<ChoiceCell> = items
        .iter()
        .enumerate()
        .map(|(i, (_, text, tooltip))| ChoiceCell {
            rect: egui::Rect::from_x_y_ranges(whole.left() + cells[i]..=whole.left() + cells[i + 1], whole.y_range()),
            id: ui.make_persistent_id(("segment", text, i)),
            text,
            enabled,
            // Not available: the reason where the pointer is, on the control.
            tip: why_or(why_not, tooltip).into(),
        })
        .collect();
    let chosen = items.iter().position(|(item, _, _)| *item == *value);
    if let Some(i) = choice_cells(ui, p, group, whole, &cells, chosen, focused) {
        *value = items[i].0;
        changed = true;
    }
    changed
}

/// The left edge of cell `i` of `n` equal cells across `width`, on a whole
/// point: the cells share the width, so the last ends where it does.
fn cell_edge(width: f32, i: usize, n: usize) -> f32 {
    (width * i as f32 / n as f32).round()
}

/// Width and tooltip of a field, and its name for a screen reader where
/// its row's label ([`named_by`]) does not tell it apart.
#[derive(Debug, Clone, Copy, Default)]
pub struct Field<'a> {
    pub width: f32,
    pub tooltip: &'a str,
    pub name: &'a str,
}

impl<'a> Field<'a> {
    pub fn new(width: f32, tooltip: &'a str) -> Self {
        Field { width, tooltip, name: "" }
    }

    /// Named `name` for a screen reader in place of its row's label: a
    /// field of a list ("Weight of naca2412"), or the second of a row
    /// ("Smoothing, end value").
    pub fn with_name(self, name: &'a str) -> Self {
        Field { name, ..self }
    }
}

/// How an integer field shows its value.
#[derive(Debug, Clone, Copy)]
pub struct IntOptions<'a> {
    /// Text after the number (` points`).
    pub suffix: &'a str,
    /// Text shown in place of 0 (`Off`).
    pub zero: Option<&'a str>,
    /// Change of one arrow step.
    pub step: usize,
}

impl Default for IntOptions<'_> {
    fn default() -> Self {
        IntOptions { suffix: "", zero: None, step: 1 }
    }
}

/// How a numeric field shows, reads and steps its value.
pub struct NumberFormat<'a> {
    pub format: &'a dyn Fn(f64) -> String,
    pub parse: &'a dyn Fn(&str) -> Option<f64>,
    pub step: &'a dyn Fn(f64, i32) -> f64,
}

/// Normalize browser wheel distances to the default three-line notch.
/// Chrome on Windows sends 100 pixels for three lines. At one line per
/// notch it sends a third of that, preserving the user's scroll speed.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn wheel_as_desktop(events: &mut [egui::Event]) {
    for event in events {
        if let egui::Event::MouseWheel { unit, delta, .. } = event {
            match unit {
                egui::MouseWheelUnit::Point => {
                    *delta /= BROWSER_NOTCH_PIXELS;
                    *unit = egui::MouseWheelUnit::Line;
                }
                egui::MouseWheelUnit::Line => *delta /= BROWSER_NOTCH_LINES,
                egui::MouseWheelUnit::Page => {}
            }
        }
    }
}

/// A wheel notch at the default system speed.
const BROWSER_NOTCH_PIXELS: f32 = 100.0;
pub const BROWSER_NOTCH_LINES: f32 = 3.0;

/// Points a list scrolls for a wheel line: egui's on the desktop, set for
/// the browser too (where egui's own is a browser's line, a third of a notch).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const LINE_SCROLL: f32 = 40.0;

/// Wheel distance this frame in default-speed notches, upward positive
/// (a touchpad's pixels count as a 50-point notch, a page as three).
pub fn wheel_notches(ctx: &egui::Context) -> f64 {
    ctx.input(|i| wheel_distance(&i.events))
}

pub fn wheel_distance(events: &[egui::Event]) -> f64 {
    events.iter().map(|e| match e {
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y as f64,
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y as f64 / 50.0,
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta, .. } => delta.y as f64 * 3.0,
        _ => 0.0,
    }).sum()
}

/// A horizontal wheel moves the content by the same distance as in a list.
/// Shift can turn vertical motion into horizontal motion inside egui, but
/// the plots already use that vertical input for zooming.
pub fn wheel_pan(ctx: &egui::Context) -> f32 {
    ctx.input_mut(|i| {
        if i.modifiers.shift || i.modifiers.command {
            0.0
        } else {
            std::mem::take(&mut i.smooth_scroll_delta.x)
        }
    })
}

/// What `notches` of the wheel zoom by, as the natural logarithm of the
/// factor, on the profile, the charts and the trace.
pub fn wheel_log_zoom(notches: f64) -> f64 {
    1.02f64.ln() * 15.0 * notches
}

/// Touch has its own centre. Native trackpad zoom follows the pointer.
/// Read only Zoom events here: Ctrl+wheel is already a wheel step.
pub fn pinch(response: &egui::Response, touch: Option<egui::MultiTouchInfo>) -> Option<(egui::Pos2, f32)> {
    let (at, factor) = if let Some(t) = touch {
        (t.center_pos, t.zoom_delta)
    } else {
        let at = response.hover_pos()?;
        let factor = response.ctx.input(|i| i.events.iter().filter_map(|e| match e {
            egui::Event::Zoom(factor) => Some(*factor),
            _ => None,
        }).product());
        (at, factor)
    };
    (factor.is_finite() && factor > 0.0 && factor != 1.0).then_some((at, factor))
}

/// A touch gesture owned by this visible plot, respecting the same
/// input layers as mouse interaction (including embedded dialogs).
pub fn touch_gesture(ui: &Ui, rect: egui::Rect) -> Option<egui::MultiTouchInfo> {
    ui.input(|i| i.multi_touch()).filter(|t| {
        ui.is_enabled()
            && rect.intersect(ui.clip_rect()).contains(t.start_pos)
            && ui.ctx().layer_id_at(t.start_pos) == Some(ui.layer_id())
            && ui.ctx().memory(|m| m.allows_interaction(ui.layer_id()))
    })
}

/// What was typed into a numeric field and not yet taken: the text, the
/// value it was typed over, the pass the field was last drawn in, whether
/// it had the keys then, and whether the field found the text unreadable
/// when it was to take it (until it is edited), and whether a menu or a
/// window over the field has the keys meanwhile. It is the field's only
/// while that value stays and the field is drawn live pass after pass
/// ([`number_body`]).
#[derive(Clone)]
struct EditBuffer {
    text: String,
    over: f64,
    pass: u64,
    keys: bool,
    refused: bool,
    lent: bool,
}

/// The number fields that keep a text they cannot read (Enter, Tab or a
/// click elsewhere met it), by id: the window, the layer and the pass each
/// was last drawn in.
#[derive(Clone, Default)]
struct Unreadable(std::collections::HashMap<egui::Id, (egui::ViewportId, egui::LayerId, u64)>);

/// Where [`Unreadable`] is kept.
fn unreadable_id() -> egui::Id {
    egui::Id::unique("number_unreadable")
}

/// Drops what is being typed into numeric fields, so they show their
/// values again (as an undo or redo takes a step, or with the mix of a
/// project let go).
pub fn forget_edits(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove_by_type::<EditBuffer>();
        d.remove::<Unreadable>(unreadable_id());
    });
}

/// Whether the field that has the keys holds a number typed and not yet
/// taken, as it was drawn in the pass before.
pub fn number_typed(ctx: &egui::Context) -> bool {
    let Some(id) = ctx.memory(|m| m.focused()) else { return false };
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<EditBuffer>(id.with("buffer"))).is_some_and(|b| b.pass + 1 >= pass)
}

/// Drops the number typed into the field that has the keys and not yet
/// taken ([`number_typed`]), so that it shows its value again; whether
/// there was one. What other fields hold stays.
pub fn take_back_typed(ctx: &egui::Context) -> bool {
    let typed = ctx.memory(|m| m.focused()).filter(|_| number_typed(ctx));
    if let Some(id) = typed {
        ctx.data_mut(|d| d.remove::<EditBuffer>(id.with("buffer")));
    }
    typed.is_some()
}

/// The control that has the keys gives them up: a field being typed in
/// takes its text when it is drawn next, before what a key asked for is
/// done at the end of the frame (a fit, a save, the column hidden, the
/// mode switched) and before its window closes.
pub fn give_up_keys(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

/// A screen reader's click on another control takes the keys from a text
/// field, as a click with the mouse does, so the field takes its text when
/// it is drawn: egui leaves them where they are. Called before a window's
/// content is drawn.
pub fn click_takes_keys(ctx: &egui::Context) {
    if !ctx.text_edit_focused() {
        return;
    }
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let elsewhere = ctx.input(|i| {
        i.events.iter().any(|e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.action == egui::accesskit::Action::Click && r.target_node != id.accesskit_id()))
    });
    if elsewhere {
        give_up_keys(ctx);
    }
}

/// Where the window and the pass are kept in which Enter met a number a
/// field cannot read.
fn refused_id() -> egui::Id {
    egui::Id::unique("number_refused")
}

/// Whether Enter met a text that a number field cannot read in this pass:
/// the field kept the text and the keys, and what the key asks for besides
/// (a dialog's default button, the fit of Ctrl+Enter) is not done.
pub fn refused(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<(egui::ViewportId, u64)>(refused_id())) == Some((ctx.viewport_id(), ctx.cumulative_pass_nr()))
}

/// Whether a number field drawn on `layer` of this window, in this pass or
/// the one before, keeps a text it cannot read ([`Unreadable`]): the fits
/// (for the main window's layer: Fit spline, Fit all and Fit the selected
/// airfoils, a notice's Fit again; in Mixing what stores, shows, saves or
/// exports the mix, [`crate::app::App::holds_unreadable_weight`]) and a dialog's
/// default button (for its dialog's) do not act then. A field not available
/// or locked keeps none.
pub fn holds_unreadable(ctx: &egui::Context, layer: egui::LayerId) -> bool {
    let (viewport, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
    ctx.data(|d| d.get_temp::<Unreadable>(unreadable_id())).is_some_and(|u| u.0.values().any(|&(v, l, drawn)| v == viewport && l == layer && drawn + 1 >= pass))
}

/// A text that a field could read two ways, with a separator of thousands
/// or with a decimal sign: one sign, a point or a comma, with exactly
/// three digits after it, after a first group of one to three digits that
/// does not begin with 0 (`1,000`, `2.500`, `-12,345`, and in `1,000 ms`).
/// With an exponent after them (`2.345e-05`) the digits read one way, as
/// decimals. Its two numbers as they are written to read one way: without
/// the sign (`1000`), and with the decimal sign the app writes, the zeros
/// at its end dropped, or a zero added where three decimals would still
/// read two ways (`1`, `2.5`, `12.3450`).
pub fn thousands_or_ones(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    let minus = if t.starts_with('-') { "-" } else { "" };
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let first = &t[..digits(t)];
    if !(1..=3).contains(&first.len()) || first.starts_with('0') {
        return None;
    }
    let t = t[first.len()..].strip_prefix(['.', ','])?;
    let three = &t[..digits(t)];
    let after = &t[three.len()..];
    if three.len() != 3 || after.starts_with(['.', ',', 'e', 'E']) {
        return None;
    }
    let decimals = three.trim_end_matches('0');
    let point = decimal_point();
    let ones = match decimals.len() {
        0 => format!("{minus}{first}"),
        3 => format!("{minus}{first}{point}{decimals}0"),
        _ => format!("{minus}{first}{point}{decimals}"),
    };
    Some((format!("{minus}{first}{three}"), ones))
}

/// A spin box: a text field holding a number, with step arrows inside its
/// frame (hidden while disabled). What is typed is taken on Enter or when
/// the field lets go of the keys, and Esc drops it; until then the value
/// stays. A point and a comma are both decimal signs. A text the field
/// cannot read ([`thousands_or_ones`] among them) is kept where Enter,
/// Tab or a click elsewhere meets it, with the border in alert and the
/// reason under the field (on hover while another control has the keys),
/// and the field keeps the keys where no other control took them. Not
/// available or locked, the field keeps nothing typed and shows its
/// value. Returns true when the value changed.
pub fn number_field(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    range: (f64, f64),
    field: Field,
    fmt: &NumberFormat,
) -> bool {
    number_body(ui, p, id_salt, value, range, field, fmt, false)
}

/// [`number_field`]; `whole` when it reads whole numbers only, as its
/// reason says.
#[allow(clippy::too_many_arguments)]
fn number_body(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    range: (f64, f64),
    field: Field,
    fmt: &NumberFormat,
    whole: bool,
) -> bool {
    let Field { width, tooltip, name } = field;
    let id = ui.make_persistent_id(id_salt);
    let buffer_id = id.with("buffer");
    let mut changed = false;
    let arrows = size::STEP_STRIP;
    let state = state(ui);
    let enabled = state == State::Live;
    let (outer, frame_response) = ui.allocate_exact_size(Vec2::new(width.max(40.0), size::CONTROL_HEIGHT), Sense::hover());
    let background = ui.painter().add(egui::Shape::Noop);
    // What was typed and not yet taken, as long as the value is the one it
    // was typed over and the field was drawn in the pass before. A value
    // set since (a button, the weights chart, undo, a run's settings) is
    // newer than the text; a field not drawn meanwhile (its column hidden
    // or another mix's, its row scrolled away, its window closed) keeps
    // nothing for later. Either way the field shows its value again.
    let pass = ui.ctx().cumulative_pass_nr();
    let mut typed: Option<EditBuffer> = ui
        .data(|d| d.get_temp::<EditBuffer>(buffer_id))
        .filter(|b| b.over == *value && (b.pass == pass || b.pass + 1 == pass));
    // What a text typed reads as: the value's own text reads as nothing
    // typed, however many more digits the value has than it shows; a text
    // that reads two ways, or none, is no number (its two numbers, or
    // none).
    let read = |text: &str, value: f64| -> Result<Option<f64>, Option<(String, String)>> {
        if text == (fmt.format)(value) {
            return Ok(None);
        }
        if let Some(two) = thousands_or_ones(text) {
            return Err(Some(two));
        }
        (fmt.parse)(text).map(|v| Some(v.clamp(range.0, range.1))).ok_or(None)
    };
    // The value `k` steps on: from the number typed where one is, as if the
    // field had taken it, else from the value.
    let stepped = |typed: &Option<EditBuffer>, value: f64, k: i32| {
        let from = typed.as_ref().and_then(|b| read(&b.text, value).ok().flatten()).unwrap_or(value);
        (fmt.step)(from, k).clamp(range.0, range.1)
    };
    // Esc and Enter as they were pressed (`raw`): a window that takes Esc
    // for itself takes it before its fields are drawn.
    let pressed = |ui: &Ui, key: Key| ui.input(|i| i.raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: true, .. } if *k == key)));
    // Not available or locked (Goal's Fixed count chosen above it, its row
    // locked, a fit running), the field keeps nothing typed and shows its
    // value, as a field off the screen does; it takes no keys, so it holds
    // nothing back ([`holds_unreadable`]). Where it had the keys until now
    // (the click that made it so came while it had them), what was typed
    // is taken as where a field lets go of them, unless it cannot be read;
    // a text it kept without the keys is dropped.
    if !enabled {
        if let Some(b) = typed.take().filter(|b| b.keys && !pressed(ui, Key::Escape)) {
            if let Ok(Some(v)) = read(&b.text, *value) {
                changed |= v != *value;
                *value = v;
            }
        }
    }
    let mut text = typed.as_ref().map_or_else(|| (fmt.format)(*value), |b| b.text.clone());
    let text_rect = egui::Rect::from_min_max(outer.min, egui::pos2(outer.right() - arrows, outer.bottom()));
    let edit = TextEdit::singleline(&mut text)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: size::CELL_PADDING as i8, right: 0, top: 0, bottom: 0 }))
        .font(FontId::proportional(typeface::BASE))
        .text_color(value_color(p, state))
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(text_rect.width() - size::CELL_PADDING)
        .min_size(text_rect.size());
    // In a child, so the layout cursor stays after the whole field.
    let response = ui.new_child(egui::UiBuilder::new().max_rect(text_rect)).add(edit);
    // A spin box selects its number, not the unit after it.
    let number = if text.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        text.chars().take_while(|c| !c.is_whitespace()).count()
    } else {
        text.chars().count()
    };
    select_on_focus(ui, &response, number);
    if let Some(name) = Some(name.to_string()).filter(|name| !name.is_empty()).or_else(|| row_name(ui)) {
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
    }
    let mut response = response;
    // Only an edit of the text is typed text: the keys entering or leaving
    // the field, and the arrows, type nothing. An edit is taken where the
    // field lets go of the keys, as if it had them (a screen reader may set
    // the text of a field without them).
    if response.changed() {
        typed = Some(EditBuffer { text: text.clone(), over: *value, pass, keys: true, refused: false, lent: false });
    }
    if response.has_focus() {
        let (up, down, tab) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Tab)));
        if up || down {
            let v = stepped(&typed, *value, if up { 1 } else { -1 });
            changed |= v != *value;
            *value = v;
            typed = None;
        } else if let Some(b) = typed.as_mut() {
            // While the text cannot be read, Tab is the field's: the keys
            // stay (the filter set here in the pass before kept them), and
            // the text stays in alert, as Enter keeps it.
            let unreadable = read(&b.text, *value).is_err();
            b.refused |= tab && unreadable;
            let filter = egui::EventFilter { tab: unreadable, horizontal_arrows: true, vertical_arrows: true, escape: false };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        }
    } else if let Some(b) = typed.take() {
        if !b.keys {
            // Without the keys since it kept a text it cannot read: the text
            // stays as it is, and keys pressed elsewhere are not its own.
            // A menu had them and closed: they are the field's again.
            if b.lent && ui.memory(|m| m.focused().is_none()) {
                response.request_focus();
            }
            typed = Some(b);
        } else {
            // The field let go of the keys.
            let (esc, enter) = (pressed(ui, Key::Escape), pressed(ui, Key::Enter));
            match read(&b.text, *value) {
                // Esc: what was typed is dropped, the value stays.
                _ if esc => {}
                // Enter, Tab, a click elsewhere, a key that gives them up:
                // what was typed is taken.
                Ok(v) => {
                    if let Some(v) = v.filter(|v| *v != *value) {
                        *value = v;
                        changed = true;
                    }
                }
                // A text the field cannot read: it stays, and the field
                // takes the keys back where no other control took them (a
                // click on a button or a label). The Enter is the
                // field's: taken from the input, the pass marked
                // ([`refused`]), so nothing else acts on it (a dialog's
                // default button, the fit of Ctrl+Enter).
                Err(_) => {
                    if enter {
                        ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, .. })));
                        let viewport = ui.ctx().viewport_id();
                        ui.data_mut(|d| d.insert_temp(refused_id(), (viewport, pass)));
                    }
                    if ui.memory(|m| m.focused().is_none()) {
                        response.request_focus();
                    }
                    typed = Some(EditBuffer { refused: true, ..b });
                }
            }
        }
    }
    let mut refused = typed.as_ref().is_some_and(|b| b.refused);
    let keys = response.has_focus();
    let over = crate::dialogs::layer_with_keys(ui.ctx()).map(|layer| layer != ui.layer_id());
    ui.data_mut(|d| match &typed {
        Some(b) => {
            d.insert_temp(buffer_id, EditBuffer { pass, keys, lent: over.unwrap_or(b.lent), ..b.clone() });
        }
        None => d.remove::<EditBuffer>(buffer_id),
    });
    // Step chevrons in a strip at the right, shown while the field is under
    // the pointer or has the focus, gone while it is disabled.
    let arrow_rect = egui::Rect::from_min_max(egui::pos2(outer.right() - arrows, outer.top()), outer.max);
    let half = arrow_rect.height() / 2.0;
    let mut hovered = frame_response.hovered() || response.hovered();
    let mut steps = Vec::new();
    if enabled {
        for (k, glyph) in [(1, Glyph::ChevronUp), (-1, Glyph::ChevronDown)] {
            let r = if k == 1 {
                egui::Rect::from_min_size(arrow_rect.min, Vec2::new(arrows, half))
            } else {
                egui::Rect::from_min_size(arrow_rect.min + Vec2::new(0.0, half), Vec2::new(arrows, half))
            };
            let arrow = ui.interact(r, id.with(k), Sense::click());
            // With the keys, Enter steps it as a click does, and is its own.
            answers_enter(ui, &arrow);
            arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::s(if k == 1 { "window-step-up" } else { "window-step-down" })));
            hovered |= arrow.hovered();
            steps.push((r, glyph, arrow.is_pointer_button_down_on(), arrow.has_focus()));
            if arrow.clicked() {
                let v = stepped(&typed, *value, k);
                changed |= v != *value;
                *value = v;
                ui.data_mut(|d| d.remove::<EditBuffer>(buffer_id));
                refused = false;
            }
        }
    }
    // The wheel over the field steps it as the arrows do, focused or not,
    // one step per notch (a touchpad's fractions add up), and the panel
    // behind it does not scroll.
    if enabled && hovered {
        let notches = wheel_notches(ui.ctx());
        #[cfg(windows)]
        let notches = crate::windows_wheel::field_notches(ui.ctx(), notches);
        if notches != 0.0 {
            let wheel_id = id.with("wheel");
            let total = ui.data(|d| d.get_temp::<f64>(wheel_id)).unwrap_or(0.0) + notches;
            let steps = total.trunc();
            ui.data_mut(|d| d.insert_temp(wheel_id, total - steps));
            if steps != 0.0 {
                let v = stepped(&typed, *value, steps as i32);
                changed |= v != *value;
                *value = v;
                ui.data_mut(|d| d.remove::<EditBuffer>(buffer_id));
                refused = false;
            }
            crate::motion::cancel_scroll(ui.ctx(), true);
            ui.ctx().input_mut(|i| {
                i.smooth_scroll_delta = Vec2::ZERO;
                i.events.retain(|e| !matches!(e, egui::Event::MouseWheel { .. }));
            });
        }
    }
    ui.painter().set(background, field_frame(p, outer, state, hovered, response.has_focus(), refused));
    // Whether the field holds a text it cannot read, for what acts on the
    // fields of its layer ([`holds_unreadable`]).
    let (layer, viewport) = (ui.layer_id(), ui.ctx().viewport_id());
    ui.data_mut(|d| {
        let unreadable = &mut d.get_temp_mut_or_default::<Unreadable>(unreadable_id()).0;
        if refused {
            unreadable.insert(id, (viewport, layer, pass));
        } else {
            unreadable.remove(&id);
        }
    });
    // Why the text stays, until it is edited or dropped, in the place of the
    // field's tooltip: under the field while it has the keys, on hover while
    // another control has them. Its two numbers where the field reads both
    // (a field of whole numbers reads 2500, not 2.5).
    if refused {
        let two = typed.as_ref().and_then(|b| thousands_or_ones(&b.text)).filter(|(_, ones)| (fmt.parse)(ones).is_some());
        let reason = match two {
            Some((thousands, ones)) => crate::i18n::tf("window-number-thousands-or-ones", &[("thousands", thousands.into()), ("ones", ones.into())]),
            None if whole => crate::i18n::t("window-whole-number-unreadable"),
            None => {
                let half = spline_airfoil_designer::formatting::number(0.5, "g");
                crate::i18n::tf("window-number-unreadable", &[("half", half.into())])
            }
        };
        if response.has_focus() {
            egui::Tooltip::for_widget(&response).show(|ui| ui.label(reason));
        } else {
            response = response.tip(&reason);
        }
    } else {
        response = response.tip(tooltip);
    }
    // A chevron is a Tab stop of its own: with the keys, it shows with
    // its border, as a field's.
    let chevron_focused = steps.iter().any(|s| s.3);
    if hovered || response.has_focus() || chevron_focused {
        for (r, glyph, pressed, focused) in steps {
            if pressed {
                ui.painter().rect_filled(r.shrink(1.0), CornerRadius::same(size::INNER_RADIUS), p.selected);
            }
            if focused {
                ui.painter().add(focus_border(p, r, CornerRadius::same(size::INNER_RADIUS), if pressed { p.selected } else { p.field }));
            }
            glyph.paint(ui.painter(), r.center(), size::GLYPH, p.ink);
        }
    }
    changed
}

/// An integer field (`suffix` after the number, `zero` in place of 0).
pub fn int_field(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut usize,
    range: (usize, usize),
    field: Field,
    options: IntOptions,
) -> bool {
    let IntOptions { suffix, zero, step } = options;
    let format = |v: f64| match zero {
        Some(z) if v == 0.0 => z.to_string(),
        _ => format!("{}{suffix}", v as usize),
    };
    let parse = |t: &str| {
        let t = t.trim().trim_end_matches(suffix.trim()).trim();
        if zero.is_some_and(|z| z.eq_ignore_ascii_case(t)) {
            return Some(0.0);
        }
        t.parse::<i64>().ok().map(|v| v.max(0) as f64)
    };
    let stepper = |v: f64, k: i32| (v + (k as f64) * step as f64).max(0.0);
    let fmt = NumberFormat { format: &format, parse: &parse, step: &stepper };
    let mut v = *value as f64;
    let changed = number_body(ui, p, id_salt, &mut v, (range.0 as f64, range.1 as f64), field, &fmt, true);
    *value = v as usize;
    changed
}

/// Parses a number written with a point or a comma as its decimal sign,
/// whichever sign the app writes (`2.5`, `2,5`, `1e-5`); a text with two
/// of them (`1,000.5`) is no number.
pub fn parse_scientific(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || "eE+-.,".contains(c)) {
        return None;
    }
    t.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Rung `i` of the ladder ..., 0.5, 1, 2, 5, 10, 20, ...: 1 is rung 0, and
/// there are 3 a decade. Each is the number its text reads as (`5e-6`),
/// which a digit times a power of ten computed is not always; past the
/// largest number the ladder is infinite.
pub(crate) fn ladder(i: i32) -> f64 {
    format!("{}e{}", [1, 2, 5][i.rem_euclid(3) as usize], i.div_euclid(3)).parse().expect("a number")
}

/// `k` steps along 1, 2, 5, 10, 20, ... from `v`; from between two of them
/// the first step goes to the nearer one on that side. Up from 0 it starts
/// at `first`, and down from 0 it stays.
pub fn ladder_step(v: f64, k: i32, first: f64) -> f64 {
    if v == 0.0 && k > 0 {
        return ladder_step(first, k - 1, first);
    }
    if !(v.is_finite() && v > 0.0) || k == 0 {
        return v;
    }
    let mut i = 3 * v.log10().floor() as i32;
    while ladder(i + 1) * (1.0 - 1e-9) <= v {
        i += 1;
    }
    // `i` is the rung at or below `v`.
    let on_rung = (ladder(i) - v).abs() <= 1e-9 * v;
    ladder(if k < 0 && !on_rung { i + k + 1 } else { i + k })
}

/// A field for values spanning decades: six significant digits, stepping
/// along 1, 2, 5, 10, ... ([`ladder_step`]), up from 0 to `single_step`.
pub fn scientific_field(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    range: (f64, f64),
    single_step: f64,
    field: Field,
) -> bool {
    let format = |v: f64| number(v, ".6g");
    let step = |v: f64, k: i32| ladder_step(v, k, single_step);
    let fmt = NumberFormat { format: &format, parse: &parse_scientific, step: &step };
    number_field(ui, p, id_salt, value, range, field, &fmt)
}

/// A field for shares: three decimals, stepping by 0.01.
pub fn decimal_field(ui: &mut Ui, p: &Palette, id_salt: impl std::hash::Hash + std::fmt::Debug, value: &mut f64, range: (f64, f64), field: Field) -> bool {
    let rounded = |v: f64| (v * 1000.0).round() / 1000.0;
    let format = |v: f64| number(v, ".3f");
    let parse = |t: &str| parse_scientific(t).map(rounded);
    let step = |v: f64, k: i32| rounded(v + 0.01 * k as f64);
    let fmt = NumberFormat { format: &format, parse: &parse, step: &step };
    number_field(ui, p, id_salt, value, range, field, &fmt)
}

/// The sweep toggle: a bar, a double arrow, a bar, as a drawing marks a
/// span.
/// Not `allowed`, it dims and says `why_not` on hover.
pub fn sweep_toggle(ui: &mut Ui, p: &Palette, active: &mut bool, allowed: bool, why_not: &str) -> bool {
    let name = crate::i18n::s("window-sweep-tip");
    let tip = if allowed { name } else { why_or(why_not, name) };
    let clicked = named_icon_toggle(ui, p, Glyph::Sweep, allowed, *active, spoken(name), tip).clicked();
    *active ^= clicked;
    clicked
}

/// Where the fill of a row across `rect` stands: a little in from its ends,
/// its corners a control's.
pub(crate) fn row_ground(rect: egui::Rect) -> egui::Rect {
    rect.shrink2(Vec2::new(size::ROW_INSET, 0.0))
}

/// Paints the fills of the rows `range` of `rows`, each on its `ground`:
/// neighbours of one colour are one block with a control's corners.
pub(crate) fn row_blocks(painter: &egui::Painter, range: std::ops::Range<usize>, rows: usize, ground: impl Fn(usize) -> egui::Rect, fill: impl Fn(usize) -> Option<egui::Color32>) {
    let mut i = range.start;
    while i < range.end {
        let Some(color) = fill(i) else {
            i += 1;
            continue;
        };
        // A block that goes on out of view has its corners there.
        let first = if i == range.start && i > 0 && fill(i - 1) == Some(color) { i - 1 } else { i };
        while i < range.end && fill(i) == Some(color) {
            i += 1;
        }
        let last = if i == range.end && i < rows && fill(i) == Some(color) { i } else { i - 1 };
        painter.rect_filled(ground(first).union(ground(last)), control_radius(), color);
    }
}

/// What stands under the head of a section while it is `open`: `add`, and
/// `end` points under it. As it opens and closes, the part of its height
/// that shows ([`crate::motion::opening`]); what follows moves with it.
pub(crate) fn folded(ui: &mut Ui, id: egui::Id, open: bool, end: f32, add: impl FnOnce(&mut Ui)) {
    let shown = crate::motion::opening(ui.ctx(), id, open);
    if shown <= 0.0 {
        return;
    }
    let width = ui.available_width();
    let top = ui.cursor().min;
    let room = egui::Rect::from_min_size(top, Vec2::new(width, f32::INFINITY));
    let mut body = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(room).layout(egui::Layout::top_down(egui::Align::Min)));
    let height_id = id.with("height");
    if shown < 1.0 {
        let height = ui.data(|d| d.get_temp::<f32>(height_id)).unwrap_or(0.0);
        body.set_clip_rect(egui::Rect::from_min_size(top, Vec2::new(width, height * shown)).intersect(ui.clip_rect()));
    }
    add(&mut body);
    let height = body.min_rect().height() + end;
    ui.data_mut(|d| d.insert_temp(height_id, height));
    ui.allocate_exact_size(Vec2::new(width, height * shown), Sense::hover());
}

/// What a closed section says beside its title ([`section_head`]).
#[derive(Clone, Copy, Default)]
pub struct ClosedHead<'a> {
    /// Where they begin (the control column's left edge); `None` for right
    /// after the title.
    pub from: Option<f32>,
    /// The values where they fit the room, else the short ones, so a
    /// narrow column still shows every value.
    pub full: &'a str,
    pub short: &'a str,
    /// What needs caution inside: the hollow-triangle lamp in alert stands
    /// before the values and says it on hover.
    pub caution: Option<&'a str>,
}

/// The head of a section of the settings or of a group of the report, in
/// a row as wide as `rect` (the column's whole width): inside its insets
/// the disclosure chevron and the title in Base Bold, and while closed its
/// values in pencil to the inset, cut short with an ellipsis and, where the
/// full ones are not shown whole, whole on hover, so nothing hides. The
/// head is a control, 26 tall in the middle of the row, raised under the
/// pointer; the whole of it opens and closes the section, also while a fit
/// runs.
pub fn section_head(ui: &mut Ui, p: &Palette, rect: egui::Rect, title: &str, open: &mut bool, values: ClosedHead) -> Response {
    let rect = egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width(), size::CONTROL_HEIGHT));
    let mut response = ui.interact(rect, ui.make_persistent_id(("section_head", title)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let ground = row_ground(rect);
    paint_fill(ui, &response, ground, control_radius(), response.hovered().then_some(p.raised));
    if response.has_focus() {
        ui.painter().add(focus_border(p, ground, control_radius(), if response.hovered() { p.raised } else { p.frame }));
    }
    let middle = rect.center().y;
    let left = rect.left() + size::INSET;
    let glyph = if *open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(ui.painter(), egui::pos2(left + size::GLYPH / 2.0, middle), size::GLYPH, p.ink);
    let title_at = egui::pos2(left + size::GLYPH + size::CONTROL_GAP, middle);
    let title_rect = ui.painter().text(title_at, egui::Align2::LEFT_CENTER, title, crate::fonts::bold_id(typeface::BASE), p.ink);
    if !*open && !values.full.is_empty() {
        let mut from = values.from.unwrap_or(title_rect.right() + size::LABEL_GAP);
        if let Some(caution) = values.caution {
            Glyph::LampNotConverged.paint_lamp(ui.painter(), p, egui::pos2(from + size::LAMP / 2.0, middle));
            from += size::LAMP + size::CONTROL_GAP;
            response = response.on_hover_text(caution);
        }
        let room = rect.right() - size::INSET - from;
        let font = FontId::proportional(typeface::BASE);
        let shown = if crate::fonts::layout_width(ui, values.full, &font) <= room { values.full } else { values.short };
        if line_in(ui.painter(), egui::pos2(from, middle), room, shown, font, p.pencil).elided || shown != values.full {
            response = response.on_hover_text(values.full);
        }
    }
    if response.clicked() {
        *open = !*open;
    }
    let state = *open;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, state, title));
    response
}

/// What takes the keys of the continuity matrix `id`.
pub fn matrix_focus(id: egui::Id) -> egui::Id {
    id.with("group")
}

/// The continuity matrix: two rows of four cells across `width`, G0 to
/// G3 above and C0 to C3 below, on one track ([`choice_cells`]). A cell
/// sets the order and the kind together; `chosen` is the cell shown chosen.
/// A row that is not available (`rows[0]` the G row, `rows[1]` the C row)
/// dims its labels, its chosen cell staying readable in the edge grey.
/// Returns the cell clicked: (order, geometric).
pub fn continuity_matrix(
    ui: &mut Ui,
    p: &Palette,
    id: egui::Id,
    chosen: (usize, bool),
    rows: [bool; 2],
    width: f32,
    tip: &dyn Fn(usize, bool) -> String,
) -> Option<(usize, bool)> {
    let live = ui.is_enabled();
    let width = width.round();
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, 2.0 * size::CONTROL_HEIGHT), Sense::hover());
    // The arrows move the choice in two dimensions while the matrix
    // has the focus: Left and Right the order, Up and Down the kind,
    // onto a row that is available.
    let (order, geometric) = chosen;
    let row_of = |geometric: bool| usize::from(!geometric);
    let cells = ["G0", "G1", "G2", "G3", "C0", "C1", "C2", "C3"];
    let (focused, key) = choice_focus(ui, matrix_focus(id), whole, &cells, cells[4 * row_of(geometric) + order]);
    let moved = match key {
        Some(egui::Key::ArrowLeft) if order > 0 => Some((order - 1, geometric)),
        Some(egui::Key::ArrowRight) if order < 3 => Some((order + 1, geometric)),
        Some(egui::Key::ArrowUp) if !geometric && rows[row_of(true)] => Some((order, true)),
        Some(egui::Key::ArrowDown) if geometric && rows[row_of(false)] => Some((order, false)),
        _ => None,
    };
    let (order, geometric) = moved.unwrap_or(chosen);
    let place = |k: usize| (k % 4, k < 4);
    let cells: Vec<ChoiceCell> = cells
        .into_iter()
        .enumerate()
        .map(|(k, text)| {
            let ((order, geometric), row) = (place(k), k / 4);
            let top = whole.top() + row as f32 * size::CONTROL_HEIGHT;
            let x = whole.left() + cell_edge(width, order, 4)..=whole.left() + cell_edge(width, order + 1, 4);
            ChoiceCell {
                rect: egui::Rect::from_x_y_ranges(x, top..=top + size::CONTROL_HEIGHT),
                id: id.with((row, order)),
                text,
                enabled: live && rows[row],
                tip: tip(order, geometric).into(),
            }
        })
        .collect();
    choice_cells(ui, p, matrix_focus(id), whole, &cells, Some(4 * row_of(geometric) + order), focused).map(place).or(moved)
}

/// How a junction chip reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChipLook {
    /// It overrides Continuity: the 1.5 ink border.
    pub overridden: bool,
    /// Its value is set by a rule, not chosen (G0 on a corner): in
    /// pencil, as a derived value is.
    pub derived: bool,
}

/// A chip that names a junction's continuity: 26 tall, its text in Base
/// ink in a rule border, a 1.5 ink border where it overrides Continuity,
/// the text in pencil where a rule set it; raised under the pointer. With
/// the keys the colour of its border shows them ([`Palette::focus`]); one
/// that overrides keeps its ink border and is raised instead. Named `name` for a screen
/// reader.
#[allow(clippy::too_many_arguments)]
pub fn chip(ui: &mut Ui, p: &Palette, rect: egui::Rect, id: egui::Id, text: &str, look: ChipLook, name: &str, tooltip: &str) -> Response {
    let ChipLook { overridden, derived } = look;
    let live = ui.is_enabled();
    let response = ui.interact(rect, id, if live { Sense::click() } else { Sense::hover() });
    let focused = response.has_focus();
    let painter = ui.painter();
    let fill = if live && response.is_pointer_button_down_on() {
        p.selected
    } else if live && (response.hovered() || (focused && overridden)) {
        p.raised
    } else {
        p.frame
    };
    painter.rect_filled(rect, control_radius(), fill);
    let border = if overridden {
        egui::Stroke::new(size::OVERRIDE_BORDER, if live { p.ink } else { p.pencil })
    } else {
        egui::Stroke::new(1.0, if focused { p.focus(fill) } else { p.rule })
    };
    painter.rect_stroke(rect, control_radius(), border, egui::StrokeKind::Inside);
    let color = match state(ui) {
        State::Live if derived => p.pencil,
        State::Live => p.ink,
        State::Locked => p.pencil,
        State::Off => p.disabled,
    };
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(typeface::BASE), color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, live, name));
    response.tip(tooltip)
}

/// The box of a label on a plot, its text on its halo ([`size::HALO`]).
pub fn halo_size(galley: &egui::Galley) -> Vec2 {
    galley.size() + Vec2::new(2.0 * size::HALO, 0.0)
}

/// Paints a label of a plot, laid out in its colour, on its halo, a box of
/// [`halo_size`] whose left top corner is `at`: that box.
pub fn halo_label(painter: &egui::Painter, p: &Palette, at: egui::Pos2, galley: std::sync::Arc<egui::Galley>) -> egui::Rect {
    let rect = egui::Rect::from_min_size(at, halo_size(&galley));
    painter.rect_filled(rect, 0.0, p.sheet);
    // Lines aligned right are laid out left of their galley's origin.
    painter.galley(at + Vec2::new(size::HALO, 0.0) - galley.rect.min.to_vec2(), galley, p.ink);
    rect
}

/// The width of a chip on a plot ([`plot_chip`]) round `galley`.
pub fn plot_chip_width(galley: &egui::Galley) -> f32 {
    galley.size().x + 2.0 * size::CONTROL_GAP
}

/// Paints a chip on a plot in `rect`, a junction's or the worst point's
/// tag: its text in the middle, on the sheet, with a rule border, an alert
/// one with `caution`.
pub fn plot_chip(painter: &egui::Painter, p: &Palette, rect: egui::Rect, galley: std::sync::Arc<egui::Galley>, caution: bool) {
    let border = egui::Stroke::new(Line::Thin.width(), if caution { p.alert } else { p.rule });
    painter.rect(rect, CornerRadius::same(size::CONTROL_RADIUS), p.sheet, border, egui::StrokeKind::Inside);
    painter.galley(rect.center() - galley.size() / 2.0, galley, p.ink);
}

/// The width of a chip of `text`: the text and 8 each side, at least
/// square.
pub fn chip_width(ui: &Ui, text: &str) -> f32 {
    (crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE)) + 2.0 * size::LABEL_GAP).max(size::CONTROL_HEIGHT)
}

/// The primary button while its job runs: Cancel on a raised track, the
/// progress at its right in pencil ("12 evaluations", "searching, fit 4",
/// "5 of 23"). With a `share` of the work done (a sweep, the fits of
/// several airfoils), an ink fill grows from the left one finished fit at a time, and the
/// label is drawn twice, in the sheet colour over the ink and in ink over
/// the track. The track is `selected` under the pointer and `rule` pressed,
/// as a token's ground, the progress in ink on the latter. Cancelling, it
/// reads "Cancelling..." in the disabled grey and takes no click. With the
/// keys, the focus border.
/// Named by its label for a screen reader.
pub fn busy_button(ui: &mut Ui, p: &Palette, width: f32, progress: &str, share: Option<f32>, cancelling: bool) -> Response {
    let sense = if cancelling { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), sense);
    let label = crate::i18n::s(if cancelling { "window-cancelling" } else { "window-cancel" });
    let painter = ui.painter();
    let pressed = !cancelling && response.is_pointer_button_down_on();
    let track = if pressed {
        p.rule
    } else if !cancelling && response.hovered() {
        p.selected
    } else {
        p.raised
    };
    painter.rect_filled(rect, control_radius(), track);
    let middle = rect.center().y;
    let draw = |painter: &egui::Painter, text_color: egui::Color32, hint: egui::Color32| {
        painter.text(egui::pos2(rect.left() + size::BUTTON_PADDING, middle), egui::Align2::LEFT_CENTER, label, crate::fonts::bold_id(typeface::BASE), text_color);
        if !progress.is_empty() && !cancelling {
            painter.text(egui::pos2(rect.right() - size::BUTTON_PADDING, middle), egui::Align2::RIGHT_CENTER, progress, FontId::proportional(typeface::BASE), hint);
        }
    };
    let (ink, hint) = if cancelling { (p.disabled, p.disabled) } else { (p.ink, if pressed { p.ink } else { p.pencil }) };
    draw(painter, ink, hint);
    // The keys' border, in the colour that shows on the track, and over the
    // ink in the one that shows there.
    let focus = |painter: &egui::Painter, ground: egui::Color32| {
        if response.has_focus() {
            painter.add(focus_border(p, rect, control_radius(), ground));
        }
    };
    focus(painter, track);
    if let Some(share) = share.filter(|_| !cancelling) {
        let done = (rect.width() * share.clamp(0.0, 1.0)).round();
        if done > 0.0 {
            let filled = egui::Rect::from_min_size(rect.min, Vec2::new(done, rect.height()));
            let clipped = painter.with_clip_rect(filled.intersect(painter.clip_rect()));
            clipped.rect_filled(rect, control_radius(), p.ink);
            draw(&clipped, p.sheet, p.key_hint);
            focus(&clipped, p.ink);
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !cancelling, label));
    if cancelling {
        response
    } else {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// A derived value across `width`: the value in pencil with no fill, so
/// it reads as set by a rule, not typed; the edge grey all round under the
/// pointer. Locked or not available, the value dims as a field's does. It
/// is selected and copied as every label; for a screen reader it is named
/// by its row ([`named_by`]).
pub fn derived_value(ui: &mut Ui, p: &Palette, text: &str, width: f32, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    let state = state(ui);
    if state == State::Live && response.contains_pointer() {
        ui.painter().rect_stroke(rect, control_radius(), egui::Stroke::new(1.0, p.edge), egui::StrokeKind::Inside);
    }
    let color = if state == State::Off { p.disabled } else { p.pencil };
    let room = rect.shrink2(Vec2::new(size::CELL_PADDING, 0.0));
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let value = row.add(egui::Label::new(RichText::new(text).color(color)).truncate());
    let value = value_of_row(ui, value);
    // Not available, the caller's tooltip says why.
    value.tip(tooltip);
    response.tip(tooltip)
}

/// Scrolls the scroll area whose content `ui` lays out by the keys pressed
/// of `keys`, each with how far down it moves the content; a press is used
/// up, and moves egui's focus nowhere.
pub fn scroll_by_keys(ui: &Ui, keys: impl IntoIterator<Item = (egui::Key, f32)>) {
    for (key, by) in keys {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            ui.scroll_with_delta_animation(Vec2::new(0.0, by), egui::style::ScrollAnimation::none());
        }
    }
}

/// A size grip with its bottom right at `corner`: a triangle of dots that
/// resizes the window when dragged.
pub fn size_grip(ui: &mut Ui, p: &Palette, corner: egui::Pos2) {
    let rect = egui::Rect::from_min_max(corner - Vec2::splat(size::GRIP), corner);
    // Not a Tab stop: the keys do nothing with it.
    let response = ui.interact(rect, ui.scope_id().with("size_grip"), Sense::DRAG).on_hover_cursor(egui::CursorIcon::ResizeSouthEast);
    if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(egui::viewport::ResizeDirection::SouthEast));
    }
    // Four rows of 2-point dots, 3 apart, 1 in from the corner.
    for row in 0..4 {
        for col in 0..=row {
            let at = corner - Vec2::new(3.0 + 3.0 * col as f32, 3.0 + 3.0 * (3 - row) as f32);
            ui.painter().rect_filled(egui::Rect::from_min_size(at, Vec2::splat(2.0)), 0.0, p.edge);
        }
    }
}

/// Brings the control the keys just went to by Tab into view in the scroll
/// area whose content `ui` lays out (egui leaves the area where it is, so
/// the keys could go to a control scrolled out of sight), by as little a
/// scroll as shows it. Called at the end of the area's content.
pub fn keys_into_view(ui: &Ui) {
    control_into_view(ui, ui.style().scroll_animation);
}

/// [`keys_into_view`], the scroll as `animation` has it.
fn control_into_view(ui: &Ui, animation: egui::style::ScrollAnimation) {
    let ctx = ui.ctx();
    // Asked first: on a click elsewhere, reading a control's response takes
    // the keys from it, also where they were given to it since.
    if ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
        return;
    }
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let Some(response) = ctx.read_response(id).filter(|r| r.gained_focus()) else { return };
    // Cut by the area it is in: a control beside the area, over the content
    // scrolled away (a list's search field), is whole.
    let rect = response.rect;
    if response.layer_id == ui.layer_id() && ui.min_rect().contains(rect.center()) && !response.interact_rect.contains_rect(rect) {
        ui.scroll_to_rect_animation(rect, None, animation);
    }
}

/// A scrolled list of `rows` rows of controls, each `height` tall, in
/// `area`. Only the rows in view are made, and one on either side of them:
/// Tab and Shift+Tab go to that one, which scrolls it into view, and the
/// next is there for the next press. A row keeps its ids as the list
/// scrolls.
pub fn scrolled_controls(ui: &mut Ui, area: egui::ScrollArea, height: f32, rows: usize, mut row: impl FnMut(&mut Ui, usize)) {
    let pitch = height + ui.spacing().item_spacing.y;
    area.show_rows(ui, height, rows, |ui, range| {
        let first = ui.max_rect().min;
        for k in range.start.saturating_sub(1)..range.end {
            let top = first.y + (k as f32 - range.start as f32) * pitch;
            let rect = egui::Rect::from_min_size(egui::pos2(first.x, top), Vec2::new(ui.max_rect().width(), height));
            ui.scope_builder(egui::UiBuilder::new().scope_id(ui.scope_id().with(k)).max_rect(rect), |ui| row(ui, k));
        }
        // At once: the next Tab needs the row after this one.
        control_into_view(ui, egui::style::ScrollAnimation::none());
    });
}

/// Whether the list kept under `id` was not on screen before this pass: it
/// just opened (true in the pass that only sizes it and in the first that
/// shows it).
fn just_opened(ui: &Ui, id: egui::Id) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    let shown: Option<u64> = ui.data(|d| d.get_temp(id));
    if !ui.is_sizing_pass() {
        ui.data_mut(|d| d.insert_temp(id, pass));
    }
    shown.is_none_or(|shown| shown + 1 < pass)
}

/// Brings the item chosen, at `row`, to the middle of its list where the
/// list opens ([`just_opened`]) with it out of view: a list opens where it
/// was scrolled to when it closed. egui's scroll area takes a scroll up two
/// passes later, so it is asked for in the pass that sizes the list too,
/// and the first that shows it is drawn again.
fn chosen_into_view(ui: &Ui, row: egui::Rect) {
    if ui.clip_rect().contains_rect(row) {
        return;
    }
    ui.scroll_to_rect_animation(row, Some(egui::Align::Center), egui::style::ScrollAnimation::none());
    if !ui.is_sizing_pass() {
        ui.ctx().request_discard("a list opened with the item chosen out of view");
    }
}

/// Alt+Down opens the focused dropdown's list (design language, Components:
/// Dropdown), as Space and Enter do.
pub(crate) fn alt_down_opens(ui: &Ui, response: &egui::Response) {
    if response.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)) {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(response));
        ui.ctx().request_repaint();
    }
}

/// How a drop-down's menu is placed against its control, as its egui
/// popup is told: the side it takes where it fits the window
/// (`RectAlign`), the sides egui tries in turn where it does not (`None`:
/// egui's own list, the side's mirror images and then its menu sides),
/// and about how tall the menu is, for before it was first shown.
#[derive(Debug, Clone, Copy)]
pub struct MenuPlace {
    pub align: egui::RectAlign,
    pub alternatives: Option<&'static [egui::RectAlign]>,
    pub estimate: f32,
}

impl MenuPlace {
    /// Egui's place for a menu or a combo box's list: below the control,
    /// its left edge on the control's, else the first other side that fits.
    pub fn below(estimate: f32) -> MenuPlace {
        MenuPlace { align: egui::RectAlign::BOTTOM_START, alternatives: None, estimate }
    }

    /// About how tall a menu of `rows` items (design language, Menus; each 26)
    /// is.
    pub const fn menu_rows(rows: usize) -> f32 {
        rows as f32 * size::CONTROL_HEIGHT + 2.0 * size::MENU_MARGIN as f32 + 2.0
    }
}

/// Whether the menu `popup_id` of a drop-down whose control is `control`
/// stands above it, for the drop-down's chevron ([`Glyph::drop_down`]).
/// Open (and laid out this frame or the last), where it is; otherwise
/// where egui will place it when it opens: the first side of `place` that
/// fits the window for the size the menu had when last shown (before it
/// ever was, `place`'s estimate), then moved into the window as every
/// area is. A menu beside the control, centred on it, counts as on the
/// side `place` sets.
pub fn menu_above(popup_id: egui::Id, open: bool, control: &Response, place: MenuPlace) -> bool {
    let last = egui::AreaState::load(&control.ctx, popup_id).and_then(|s| s.size);
    menu_above_at(popup_id, open, control, place, last)
}

/// The chevron of the control `control` of a menu that egui keeps by the
/// control's id; asked once the menu is placed ([`menu_above`]).
pub fn drop_down_glyph(control: &Response, place: MenuPlace) -> Glyph {
    let popup_id = egui::Popup::default_response_id(control);
    let open = egui::Popup::is_id_open(&control.ctx, popup_id);
    Glyph::drop_down(menu_above(popup_id, open, control, place), open)
}

/// [`menu_above`] for a menu that opens at `size` (`None`: `place`'s
/// estimate), where that is not the size it had when last shown: a list
/// shown filtered opens again whole.
fn menu_above_at(popup_id: egui::Id, open: bool, control: &Response, place: MenuPlace, size: Option<Vec2>) -> bool {
    let ctx = &control.ctx;
    // Where egui anchors a popup on the control.
    let anchor = egui::PopupAnchor::from(control).rect(popup_id, ctx).unwrap_or(control.interact_rect);
    let window = ctx.content_rect();
    let shown = if open { ctx.read_response(popup_id).map(|r| r.rect).filter(|r| r.is_positive()) } else { None };
    let placed = shown.unwrap_or_else(|| {
        let size = size.unwrap_or(Vec2::new(anchor.width(), place.estimate));
        let others: Vec<egui::RectAlign> = match place.alternatives {
            Some(sides) => sides.to_vec(),
            None => place.align.symmetries().into_iter().chain(egui::RectAlign::MENU_ALIGNS).collect(),
        };
        let align = egui::RectAlign::find_best_align(std::iter::once(place.align).chain(others), window, anchor, 0.0, size).unwrap_or(place.align);
        let placed = align.align_rect(&anchor, size, 0.0);
        // An area is kept inside the window, unless it is taller.
        let spare = (placed.height() - window.height()).max(0.0);
        let top = placed.top().min(window.bottom() + spare - placed.height()).max(window.top() - spare);
        placed.translate(Vec2::new(0.0, top - placed.top()))
    });
    let (middle, centre) = (placed.center().y, anchor.center().y);
    if (middle - centre).abs() <= 0.5 {
        place.align.child.y() == egui::Align::Max
    } else {
        middle < centre
    }
}

/// About how tall a combo box's list of `rows` rows is: each 26, scrolled
/// past `cap`, in the popup frame's margins.
fn combo_estimate(rows: usize, cap: f32) -> f32 {
    (rows.max(1) as f32 * size::CONTROL_HEIGHT).min(cap) + 2.0 * size::CONTROL_GAP + 2.0
}

/// Where an item's text begins in a dropdown's list, past its check.
const ITEM_INSET: f32 = size::CELL_PADDING + size::GLYPH + size::CONTROL_GAP;

/// An item of a dropdown's list ([`list_row`]): a check before the one
/// chosen (`current`), `text` and, at the right edge in pencil, its `note`.
/// For assistive tools its name is both.
fn list_item(ui: &mut Ui, p: &Palette, current: bool, text: &str, note: Option<&str>) -> Response {
    let (row, item) = list_row(ui, p, true);
    if current {
        Glyph::Check.paint(ui.painter(), egui::pos2(row.left() + size::CELL_PADDING + size::CHECK_BOX / 2.0, row.center().y), size::CHECK_BOX, p.ink);
    }
    let font = FontId::proportional(typeface::BASE);
    ui.painter().text(egui::pos2(row.left() + ITEM_INSET, row.center().y), egui::Align2::LEFT_CENTER, text, font.clone(), p.ink);
    if let Some(note) = note {
        ui.painter().text(egui::pos2(row.right() - size::CELL_PADDING, row.center().y), egui::Align2::RIGHT_CENTER, note, font, p.pencil);
    }
    item.widget_info(|| {
        let name = note.map_or_else(|| text.to_string(), |note| format!("{text}, {note}"));
        egui::WidgetInfo::selected(egui::Role::Button, true, current, name)
    });
    item
}

/// A dropdown with a name for assistive tools: that of the label drawn
/// beside it. One without a tooltip has no other name. It looks like a
/// field: the field fill, a rule border with an edge at the bottom, its
/// value in Base ink and a chevron at the right, which points by
/// where egui places the list, below or above where there is no room
/// ([`Glyph::drop_down`]).
#[allow(clippy::too_many_arguments)]
pub fn named_combo(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    selected: &mut usize,
    items: &[&str],
    width: f32,
    tooltip: &str,
) -> bool {
    noted_combo(ui, p, id_salt, name, selected, items, &[], width, tooltip)
}

/// [`named_combo`] whose list says a note with each item (`notes`, in the
/// items' order), at its right edge in pencil: what one chooses by and the
/// closed dropdown leaves out. For assistive tools an item's name is its
/// text and its note.
#[allow(clippy::too_many_arguments)]
pub fn noted_combo(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    selected: &mut usize,
    items: &[&str],
    notes: &[&str],
    width: f32,
    tooltip: &str,
) -> bool {
    let before = *selected;
    // As wide as the longest item and the room around it.
    let width = if width > 0.0 { width } else { combo_width(ui, items) };
    let value = items.get(before).copied().unwrap_or("");
    let list = || items.iter().enumerate().map(|(i, item)| (item.to_string(), notes.get(i).map(|note| note.to_string()))).collect();
    if let Some(i) = listed_combo(ui, p, id_salt, name, value, Some(before), items.len(), width, tooltip, list) {
        *selected = i;
    }
    *selected != before
}

/// [`noted_combo`] of `count` items that `list` gives, each with its note,
/// only while the list is open: for a dropdown in every row of a list,
/// each with many items. Closed it shows `value`; `current` is the item
/// chosen, where one is. The item clicked.
#[allow(clippy::too_many_arguments)]
pub fn listed_combo(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    value: &str,
    current: Option<usize>,
    count: usize,
    width: f32,
    tooltip: &str,
    list: impl FnOnce() -> Vec<(String, Option<String>)>,
) -> Option<usize> {
    let mut clicked = None;
    let dropdown = Dropdown { name, value, width, tooltip, estimate: combo_estimate(count, ui.spacing().combo_height) };
    let combo = egui::ComboBox::from_id_salt(id_salt);
    dropdown.show(ui, p, combo, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // As wide as its widest item.
        let font = FontId::proportional(typeface::BASE);
        let text_width = |text: &str| crate::fonts::layout_width(ui, text, &font);
        let items = list();
        let note_width = |note: &Option<String>| note.as_ref().map_or(0.0, |note| size::LABEL_GAP + text_width(note));
        let widest = items.iter().map(|(item, note)| text_width(item) + note_width(note)).fold(0.0, f32::max);
        ui.set_min_width((ITEM_INSET + widest + size::CELL_PADDING).ceil());
        let opened = just_opened(ui, ui.make_persistent_id("list"));
        for (i, (item, note)) in items.iter().enumerate() {
            let row = list_item(ui, p, Some(i) == current, item, note.as_deref());
            if row.clicked() {
                clicked = Some(i);
                ui.close();
            }
            if opened && Some(i) == current {
                chosen_into_view(ui, row.rect);
            }
        }
        keys_into_view(ui);
        true
    });
    clicked
}

/// A dropdown closed, the one look of [`listed_combo`] and
/// [`searchable_combo`], which give it their lists.
struct Dropdown<'a> {
    /// For assistive tools; empty: none but its value.
    name: &'a str,
    value: &'a str,
    width: f32,
    /// Shown also while it is disabled (it then says why); empty: none.
    tooltip: &'a str,
    /// About how tall the list is, for the chevron before it was first shown.
    estimate: f32,
}

impl Dropdown<'_> {
    /// Draws it as the closed `combo`, its value cut with an ellipsis where
    /// it does not fit beside the chevron (whole on hover and for a screen
    /// reader), in one of three looks: live, not available, locked while a
    /// fit runs. Open, `list` draws the list and says whether that was all
    /// of it (not where a search leaves some out).
    fn show(self, ui: &mut Ui, p: &Palette, combo: egui::ComboBox, list: impl FnOnce(&mut Ui) -> bool) {
        let Dropdown { name, value, width, tooltip, estimate } = self;
        let state = state(ui);
        let enabled = state == State::Live;
        let font = FontId::proportional(typeface::BASE);
        let (pad, icon) = (size::CELL_PADDING, size::GLYPH);
        let shown = elided(ui, value, &font, width - 2.0 * pad - icon);
        let text_width = ui.painter().layout_no_wrap(shown.clone(), font, p.ink).size().x;
        let spacing = ui.spacing().clone();
        let visuals = ui.visuals().clone();
        ui.spacing_mut().button_padding.x = pad;
        ui.spacing_mut().icon_width = icon;
        ui.spacing_mut().icon_spacing = (width - 2.0 * pad - icon - text_width).max(0.0);
        // The button as a field: its fill and border whatever the state.
        let states = &mut ui.visuals_mut().widgets;
        // With the keys egui draws it active: the field fill and the edge
        // border all round, as a field with the keys.
        for state in [&mut states.inactive, &mut states.hovered, &mut states.active, &mut states.open] {
            state.weak_bg_fill = p.field;
        }
        states.inactive.bg_stroke.color = p.rule;
        // The chevron is drawn once the list is placed, below.
        let combo = combo.width(width).selected_text(shown.as_str()).icon(|_, _, _, _| {});
        let mut whole = false;
        let show = |ui: &mut Ui| {
            combo
                .show_ui(ui, |ui| {
                    *ui.spacing_mut() = spacing.clone();
                    *ui.visuals_mut() = visuals.clone();
                    whole = list(ui);
                })
                .response
        };
        let response = if enabled { show(ui) } else { unpainted(ui, show) };
        *ui.spacing_mut() = spacing;
        *ui.visuals_mut() = visuals;
        if !name.is_empty() {
            response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, name);
                info.current_text_value = Some(value.to_string());
                info
            });
        }
        if enabled {
            alt_down_opens(ui, &response);
        }
        // Its list is egui's popup below it, above where there is no room. A
        // list opens whole, so closed the chevron goes by the size the whole
        // list had when last shown, not by what a search left of it.
        let popup_id = egui::Popup::default_response_id(&response);
        let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let last = egui::AreaState::load(ui.ctx(), popup_id).and_then(|s| s.size);
        let whole_id = popup_id.with("whole size");
        if let Some(size) = last.filter(|_| whole) {
            ui.data_mut(|d| d.insert_temp(whole_id, size));
        }
        let opens_at = if open { last } else { ui.data(|d| d.get_temp::<Vec2>(whole_id)) };
        let glyph = Glyph::drop_down(menu_above_at(popup_id, open, &response, MenuPlace::below(estimate), opens_at), open);
        let rect = response.rect;
        if enabled {
            if !(response.hovered() || response.has_focus()) {
                ui.painter().add(bottom_edge(p, rect));
            }
            glyph.paint(ui.painter(), egui::pos2(rect.right() - pad - icon / 2.0, rect.center().y), icon, p.ink);
        } else {
            paint_dim_dropdown(ui, p, state, rect, &shown, glyph);
        }
        response.tip(if shown == value { "" } else { value }).tip(tooltip);
    }
}

/// Paints a dropdown that is disabled, over its combo box left unpainted
/// at `rect`, the `glyph` its chevron: not available, a rule border, its
/// value and chevron in the disabled grey; locked while a fit runs, no
/// border and its value readable in pencil, as a field's.
fn paint_dim_dropdown(ui: &Ui, p: &Palette, state: State, rect: egui::Rect, value: &str, glyph: Glyph) {
    if state == State::Off {
        ui.painter().rect_stroke(rect, control_radius(), egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    }
    let middle = rect.center().y;
    let at = egui::pos2(rect.left() + size::CELL_PADDING, middle);
    ui.painter().text(at, egui::Align2::LEFT_CENTER, value, FontId::proportional(typeface::BASE), value_color(p, state));
    let chevron = egui::pos2(rect.right() - size::CELL_PADDING - size::GLYPH / 2.0, middle);
    glyph.paint(ui.painter(), chevron, size::GLYPH, p.disabled);
}

/// `text` as a label cut short where it has no room. On hover `tip`, under
/// the whole text where it was cut, in one ordinary tooltip: the toolkit's
/// own for a cut label has the label's font.
pub fn cut_label(ui: &mut Ui, text: RichText, tip: &str) -> Response {
    let whole = text.text().to_string();
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), ui.available_width(), egui::TextStyle::Body);
    let said = [if galley.elided { whole.as_str() } else { "" }, tip].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    let label = ui.add(egui::Label::new(galley).show_tooltip_when_elided(false));
    if said.is_empty() { label } else { label.on_hover_text(said) }
}

/// `text` cut with an ellipsis to `room` wide in `font`; whole where it
/// fits.
pub fn elided(ui: &Ui, text: &str, font: &FontId, room: f32) -> String {
    let width = |t: &str| crate::fonts::layout_width(ui, t, font);
    if width(text) <= room {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |k: usize| format!("{}…", chars[..k].iter().collect::<String>().trim_end());
    // The most characters that fit with the ellipsis (none, at least).
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&cut(mid)) <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    cut(lo)
}

/// `text` on one line, cut with an ellipsis to `room` wide (nothing where
/// that is below 0). The galley says whether it was cut (`elided`): then
/// its caller shows it whole on hover.
pub fn cut_line(painter: &egui::Painter, room: f32, text: &str, font: FontId, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    painter.layout_job(job)
}

/// Paints the [`cut_line`] of `text` from `left`, the middle of its left
/// edge.
pub fn line_in(painter: &egui::Painter, left: egui::Pos2, room: f32, text: &str, font: FontId, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let galley = cut_line(painter, room, text, font, color);
    painter.galley(egui::pos2(left.x, left.y - galley.size().y / 2.0), galley.clone(), color);
    galley
}

/// `path` cut to `room` wide in `font` from the left at a separator, an
/// ellipsis before what stays ("…/airfoils/uiuc"): its end tells it from
/// another. Whole where it fits; where not even its last part does, that
/// is cut at its end.
pub fn cut_path(ui: &Ui, path: &str, font: &FontId, room: f32) -> String {
    if crate::fonts::layout_width(ui, path, font) <= room {
        return path.to_string();
    }
    let ends: Vec<String> = path.char_indices().skip(1).filter(|(_, c)| matches!(c, '/' | '\\')).map(|(k, _)| format!("…{}", &path[k..])).collect();
    let fits = ends.iter().find(|end| crate::fonts::layout_width(ui, end, font) <= room);
    fits.cloned().unwrap_or_else(|| elided(ui, ends.last().map_or(path, String::as_str), font, room))
}

/// A filter's token: a 26-tall chip, raised, its text in ink and a 16 ×
/// at its right (design language, Components: Token). The chip and its × are two parts:
/// the chip's response, and whether the × was clicked (the caller removes
/// the filter). Without `removable` it has no × and does nothing: it has
/// its tooltip alone, as a label.
pub fn token(ui: &mut Ui, p: &Palette, text: &str, removable: bool, tooltip: &str) -> (Response, bool) {
    let font = FontId::proportional(typeface::BASE);
    let cross = if removable { size::GLYPH + size::CONTROL_GAP } else { 0.0 };
    let width = (token_width(ui, text, removable)).ceil();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), if removable { Sense::click() } else { Sense::hover() });
    let x_rect = egui::Rect::from_min_max(egui::pos2(rect.right() - cross - size::CONTROL_GAP / 2.0, rect.top()), rect.max);
    let remove = if removable { Some(ui.interact(x_rect, response.id.with("remove"), Sense::click())) } else { None };
    let on_cross = remove.as_ref().is_some_and(|r| r.hovered());
    let fill = if response.is_pointer_button_down_on() || remove.as_ref().is_some_and(|r| r.is_pointer_button_down_on()) {
        p.rule
    } else if removable && (response.hovered() || on_cross) {
        p.selected
    } else {
        p.raised
    };
    ui.painter().rect_filled(rect, control_radius(), fill);
    if response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius(), fill));
    }
    ui.painter().text(egui::pos2(rect.left() + size::LABEL_GAP, rect.center().y), egui::Align2::LEFT_CENTER, text, font, p.ink);
    let mut removed = false;
    if let Some(remove) = remove {
        Glyph::Cross.paint(ui.painter(), egui::pos2(rect.right() - size::CONTROL_GAP - size::GLYPH / 2.0, rect.center().y), size::GLYPH, p.ink);
        // The × is a Tab stop of its own: with the keys, its border.
        if remove.has_focus() {
            ui.painter().add(focus_border(p, x_rect, control_radius(), fill));
        }
        remove.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::tf("window-remove-token", &[("token", text.into())])));
        let remove = remove.on_hover_text(crate::i18n::s("window-remove-filter"));
        removed = remove.clicked();
    }
    // With the focus, Backspace or Delete removes it (and does nothing
    // else: not a run deleted).
    if removable && response.has_focus() {
        removed |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace) | i.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
    }
    // The token is named by its text, for a screen reader.
    response.widget_info(|| egui::WidgetInfo::labeled(if removable { egui::Role::Button } else { egui::Role::Label }, true, text));
    (response.tip(tooltip), removed)
}

/// A token's width: its text, 8 before it, and the × with 4 each side.
pub fn token_width(ui: &Ui, text: &str, removable: bool) -> f32 {
    let cross = if removable { size::GLYPH + size::CONTROL_GAP } else { 0.0 };
    size::LABEL_GAP + crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE)) + size::CONTROL_GAP + cross
}

/// What a tick of the overview ruler marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulerTick {
    /// A row that needs attention: alert, 2 tall, across the ruler.
    Attention,
    /// A selected row: pencil, across the right half.
    Selected,
    /// The shown run: ink, 3 tall, across the ruler.
    Shown,
}

/// A tick of the overview ruler as drawn: the rows `rows` of one kind in
/// neighbouring points of the track, from `top` to `bottom` down it.
#[derive(Debug, Clone, PartialEq)]
pub struct RulerMark {
    pub kind: RulerTick,
    pub top: f32,
    pub bottom: f32,
    /// The first and last row it stands for.
    pub rows: std::ops::RangeInclusive<usize>,
}

/// The ruler's ticks for `rows` rows on a track of `height` points: each
/// kind's ticks in whole points of the track, those that touch merged into
/// one, so a ruler draws at most a few hundred however many rows it maps
/// (a cluster of misses reads as a band). Worked out when the rows, the
/// selection or the track change, not on every frame.
pub fn ruler_marks(rows: usize, height: f32, ticks: impl IntoIterator<Item = (usize, RulerTick)>) -> Vec<RulerMark> {
    let height = height.max(1.0);
    let y_of = |row: usize| (row as f32 + 0.5) / rows.max(1) as f32 * height;
    let mut by_kind: [Vec<usize>; 3] = Default::default();
    for (row, kind) in ticks {
        by_kind[kind as usize].push(row);
    }
    let mut marks = Vec::new();
    for (kind, mut rows) in [RulerTick::Attention, RulerTick::Selected, RulerTick::Shown].into_iter().zip(by_kind) {
        let thick = match kind {
            RulerTick::Attention => size::RULER_TICK,
            RulerTick::Selected => 1.0,
            RulerTick::Shown => size::RULER_SHOWN_TICK,
        };
        rows.sort_unstable();
        let mut open: Option<RulerMark> = None;
        for row in rows {
            let y = y_of(row).floor() + 0.5;
            let (top, bottom) = (y - thick / 2.0, y + thick / 2.0);
            match open.as_mut() {
                // Touching the last: one mark.
                Some(mark) if top <= mark.bottom => {
                    mark.bottom = mark.bottom.max(bottom);
                    mark.rows = *mark.rows.start()..=row;
                }
                _ => marks.extend(open.replace(RulerMark { kind, top, bottom, rows: row..=row })),
            }
        }
        marks.extend(open);
    }
    marks
}

/// The overview ruler (design language, The log): the scroll bar of `rows` rows
/// of `row_height` that is also a map of them, its `marks` ([`ruler_marks`],
/// for the track's inner height) a row that needs attention, is selected or is
/// shown, the thumb drawn over them. Dragging the thumb scrolls; a click on a
/// tick brings its row (of a merged one, the row at the click) to the middle of
/// the view, elsewhere on the track it pages. The new offset.
#[allow(clippy::too_many_arguments)]
pub fn overview_ruler(
    ui: &mut Ui,
    p: &Palette,
    id: egui::Id,
    track: egui::Rect,
    offset: f32,
    view: f32,
    rows: usize,
    row_height: f32,
    marks: &[RulerMark],
) -> Option<f32> {
    let content = rows as f32 * row_height;
    let inner = thumb_track(track, false);
    let painter = ui.painter().with_clip_rect(track);
    for mark in marks {
        let (top, bottom) = (inner.top() + mark.top, inner.top() + mark.bottom);
        let (x, color) = match mark.kind {
            RulerTick::Attention => (inner.x_range(), p.alert),
            RulerTick::Selected => (egui::Rangef::new(inner.center().x, inner.right()), p.pencil),
            RulerTick::Shown => (inner.x_range(), p.ink),
        };
        painter.rect_filled(egui::Rect::from_x_y_ranges(x, top..=bottom), 0.0, color);
    }
    match scroll_thumb(ui, p, id, track, offset, content, view, false)? {
        ThumbMove::Dragged(to) => Some(to),
        ThumbMove::Clicked { at, page } => {
            // On a tick: its row (the one at the click, of a merged tick),
            // in the middle of the view.
            let distance = |m: &RulerMark| (inner.top() + m.top - at).max(at - inner.top() - m.bottom).max(0.0);
            let near = marks.iter().map(|m| (m, distance(m))).filter(|(_, d)| *d <= 3.0).min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((mark, _)) = near else { return Some(page) };
            let row = (((at - inner.top()) / inner.height() * rows as f32).floor().max(0.0) as usize).clamp(*mark.rows.start(), *mark.rows.end());
            Some((row as f32 * row_height - (view - row_height) / 2.0).clamp(0.0, (content - view).max(0.0)))
        }
    }
}

/// A dropdown whose list is searchable and grouped (the runs chart's
/// axes; design language, Components: Searchable dropdown): a search field over
/// the list, which stays while the rows scroll, the groups' captions in Base
/// Bold, items 26 tall with a check at the current one, which is in view as the
/// list opens; Enter takes the first item the search leaves, and with nothing
/// typed closes the list. Named `name` for assistive tools. Closed it is a
/// dropdown as the others.
#[allow(clippy::too_many_arguments)]
pub fn searchable_combo(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    name: &str,
    selected: &mut usize,
    items: &[&str],
    groups: &[(&str, Vec<usize>)],
    tooltip: &str,
) -> bool {
    let before = *selected;
    let width = combo_width(ui, items);
    // The search field, the groups' captions and the items.
    let rows = 1 + groups.len() + groups.iter().map(|(_, m)| m.len()).sum::<usize>();
    let estimate = combo_estimate(rows, size::SEARCH_LIST) + size::CONTROL_GAP;
    let dropdown = Dropdown { name, value: items.get(before).copied().unwrap_or(""), width, tooltip, estimate };
    let id = ui.make_persistent_id((id_salt, "search"));
    let combo = egui::ComboBox::from_id_salt(id_salt).height(size::SEARCH_LIST).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    dropdown.show(ui, p, combo, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let opened = just_opened(ui, id.with("rows"));
        let (search, enter) = list_search(ui, p, id, width.max(180.0), crate::i18n::s("window-search-columns"));
        let whole = search.trim().is_empty();
        let found = |members: &[usize]| -> Vec<usize> { members.iter().copied().filter(|&i| words_match(&search, items[i])).collect() };
        let found: Vec<(&str, Vec<usize>)> = groups.iter().map(|(caption, members)| (*caption, found(members))).filter(|(_, m)| !m.is_empty()).collect();
        let first = if whole { Some(before) } else { found.first().map(|(_, members)| members[0]) };
        let mut chosen = first.filter(|_| enter);
        if found.is_empty() {
            list_none(ui, p, crate::i18n::s("window-no-column"));
        }
        let room = size::SEARCH_LIST - size::CONTROL_HEIGHT - size::CONTROL_GAP;
        egui::ScrollArea::vertical().id_salt("rows").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
            for (caption, members) in found {
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), Sense::hover());
                ui.painter().text(egui::pos2(row.left() + size::CELL_PADDING, row.center().y), egui::Align2::LEFT_CENTER, caption, crate::fonts::bold_id(typeface::BASE), p.ink);
                for i in members {
                    let item = list_item(ui, p, i == before, items[i], None);
                    if opened && i == before {
                        chosen_into_view(ui, item.rect);
                    }
                    if item.clicked() {
                        chosen = Some(i);
                    }
                }
            }
            keys_into_view(ui);
        });
        if let Some(i) = chosen {
            *selected = i;
            give_up_keys(ui.ctx());
            ui.close();
        }
        whole
    });
    *selected != before
}

/// Whether `text` holds every word of `search`, case ignored: the one rule
/// of the searched lists.
pub fn words_match(search: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// The search field at the top of a searched list ([`searchable_combo`]
/// and the Add airfoil list): empty and with the keys whenever the list
/// opens. What it holds, and whether Enter was pressed in it, which takes
/// the first item the search leaves; the field keeps the keys then, for a
/// list that stays open. The search is kept under `id`.
pub fn list_search(ui: &mut Ui, p: &Palette, id: egui::Id, width: f32, hint: &str) -> (String, bool) {
    let opened = just_opened(ui, id.with("shown"));
    let mut text: String = if opened { String::new() } else { ui.data(|d| d.get_temp(id)).unwrap_or_default() };
    let (field, cleared) = ui.push_id(id, |ui| clearable_field(ui, p, "search", &mut text, width, hint)).inner;
    if cleared {
        text.clear();
    }
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if opened || enter {
        field.request_focus();
    }
    ui.add_space(size::CONTROL_GAP);
    ui.data_mut(|d| d.insert_temp(id, text.clone()));
    (text, enter)
}

/// The frame of a row of a searched list, 26 tall: raised under the
/// pointer, the focus border with the keys. One not `enabled` has neither.
pub fn list_row(ui: &mut Ui, p: &Palette, enabled: bool) -> (egui::Rect, Response) {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (row, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), sense);
    if enabled && response.hovered() {
        ui.painter().rect_filled(row, control_radius(), p.raised);
    }
    if enabled && response.has_focus() {
        ui.painter().add(focus_border(p, row, control_radius(), if response.hovered() { p.raised } else { p.sheet }));
    }
    (row, response)
}

/// The line of a searched list in which nothing matches: `text` in pencil.
pub fn list_none(ui: &mut Ui, p: &Palette, text: &str) {
    let (row, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), Sense::hover());
    ui.painter().text(egui::pos2(row.left() + size::CELL_PADDING, row.center().y), egui::Align2::LEFT_CENTER, text, FontId::proportional(typeface::BASE), p.pencil);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// The width of a dropdown that fits `items`: the longest item and the
/// room around it.
pub fn combo_width(ui: &Ui, items: &[&str]) -> f32 {
    let font = FontId::proportional(typeface::BASE);
    items.iter().map(|t| crate::fonts::layout_width(ui, t, &font)).fold(0.0, f32::max) + size::DROPDOWN_EXTRA
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dropdown's value too long for it is cut with an ellipsis to its
    /// room, as many characters kept as fit; one that fits is whole.
    #[test]
    fn a_value_too_long_is_cut_with_an_ellipsis() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions(true));
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = FontId::proportional(typeface::BASE);
            let text = "Keine Anpassung dieser Gruppe";
            let whole = crate::fonts::layout_width(ui, text, &font);
            assert_eq!(elided(ui, text, &font, whole), text);
            let cut = elided(ui, text, &font, whole * 0.6);
            assert!(cut.ends_with('…') && cut.chars().count() > 5, "{cut}");
            assert!(crate::fonts::layout_width(ui, &cut, &font) <= whole * 0.6, "{cut}");
            let one_more: String = text.chars().take(cut.chars().count()).collect::<String>().trim_end().to_string() + "…";
            assert!(crate::fonts::layout_width(ui, &one_more, &font) > whole * 0.6 || one_more == cut, "the most that fit: {cut}");
            assert_eq!(elided(ui, text, &font, 0.0), "…");
        });
        out.textures_delta.clear();
    }

    /// A line painted in a room says whether it was cut, stays within the
    /// room and is centred on the point given; below no room at all it is
    /// cut, not laid out over what stands beside it.
    #[test]
    fn a_line_is_cut_to_its_room_and_says_so() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions(true));
        let text = "Keine Anpassung dieser Gruppe";
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = FontId::proportional(typeface::BASE);
            let line = |room: f32| line_in(ui.painter(), egui::pos2(10.0, 50.0), room, text, font.clone(), egui::Color32::BLACK);
            let whole = line(f32::INFINITY);
            assert!(!whole.elided);
            assert!(!line(whole.size().x + 1.0).elided);
            let cut = line(whole.size().x * 0.6);
            assert!(cut.elided && cut.size().x <= whole.size().x * 0.6 && cut.rows.len() == 1, "{:?}", cut.size());
            let none = line(-20.0);
            assert!(none.elided && none.size().x < whole.size().x * 0.2, "{:?}", none.size());
        });
        let lines: Vec<_> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t) } else { None }).collect();
        assert_eq!(lines.len(), 4);
        for t in lines {
            assert!((t.pos.x - 10.0).abs() < 1.0 && (t.pos.y + t.galley.size().y / 2.0 - 50.0).abs() < 1.0, "{:?}", t.pos);
        }
        out.textures_delta.clear();
    }

    /// A field's hint is cut with an ellipsis exactly where it is said to
    /// be too long for the field (so whole on hover), whatever its length
    /// and the zoom.
    #[test]
    fn a_hint_is_cut_where_it_is_whole_on_hover() {
        let name = "wing_root of the long glider_wing_tip";
        for zoom in [0.8, 1.0, 1.25, 1.5, 2.0] {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::fonts::definitions(true));
            crate::theme::install(&ctx, 0);
            ctx.set_zoom_factor(zoom);
            let p = Palette::new(true, 0);
            let mut cut = 0;
            for k in 1..=name.len() {
                let hint = &name[..k];
                for width in [120.0, 140.3, 187.0] {
                    let mut too_long = false;
                    let mut texts = Vec::new();
                    // The zoom is taken as the next frame begins.
                    for _ in 0..2 {
                        let mut out = ctx.run_ui(Default::default(), |ui| {
                            text_field(ui, &p, "hint", &mut String::new(), width, hint);
                            too_long = field_too_long(ui, hint, width - 2.0 * size::CELL_PADDING);
                        });
                        out.textures_delta.clear();
                        texts.clear();
                        for (shape, _) in crate::test_support::leaves(&out.shapes) {
                            match shape {
                                egui::Shape::Text(t) if !t.galley.text().is_empty() => texts.push((t.galley.text().to_string(), t.galley.elided)),
                                _ => {}
                            }
                        }
                    }
                    assert_eq!(texts, [(hint.to_string(), too_long)], "{width} wide at zoom {zoom}");
                    cut += usize::from(too_long);
                }
            }
            assert!(cut > 0 && cut < 3 * name.len(), "both seen: {cut}");
        }
    }

    /// The focus is shown as a field shows it: a 1-point border in the
    /// edge grey on the control's own edge, inside it, so it covers nothing
    /// in the control or beside it.
    #[test]
    fn the_focus_border_is_a_fields() {
        let p = crate::theme::Palette::new(false, 0);
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(120.0, size::CONTROL_HEIGHT));
        let border = focus_border(&p, rect, control_radius(), p.frame);
        let egui::Shape::Rect(shape) = &border else { panic!("{border:?}") };
        assert_eq!((shape.stroke.color, shape.stroke.width, shape.stroke_kind), (p.edge, 1.0, egui::StrokeKind::Inside));
        assert_eq!(shape.rect, rect, "on the control's own edge");
        // The field's border with the keys: the same grey and width.
        let field = field_frame(&p, rect, State::Live, false, true, false);
        let egui::Shape::Vec(parts) = &field else { panic!("{field:?}") };
        let egui::Shape::Rect(frame) = &parts[0] else { panic!("{field:?}") };
        assert_eq!((frame.stroke.color, frame.stroke.width), (shape.stroke.color, shape.stroke.width));
    }

    /// Dragging a scroll bar's thumb keeps it where the pointer took it: past
    /// the end and back, it moves again only once the pointer is back at the
    /// place it was taken by. Review finding 123.
    #[test]
    fn a_thumb_dragged_past_its_end_and_back_stays_under_the_pointer() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions(true));
        let p = Palette::new(true, 0);
        // A thumb of 50 in a track of 200: 150 to travel for an offset of 600.
        let (content, view) = (800.0, 200.0);
        for sideways in [false, true] {
            let mut offset = 100.0;
            let at = |along: f32| if sideways { egui::pos2(along, 4.0) } else { egui::pos2(4.0, along) };
            let frame = |offset: &mut f32, events: Vec<egui::Event>| {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(400.0))), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    let track = egui::Rect::from_min_max(egui::Pos2::ZERO, if sideways { egui::pos2(200.0, 8.0) } else { egui::pos2(8.0, 200.0) });
                    if let Some(to) = scroll_bar(ui, &p, egui::Id::unique(("bar", sideways)), track, *offset, content, view, sideways) {
                        *offset = to;
                    }
                });
                out.textures_delta.clear();
            };
            let button = |along: f32, pressed| egui::Event::PointerButton { pos: at(along), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            // The thumb from 25 to 75, taken at 35.
            frame(&mut offset, vec![egui::Event::PointerMoved(at(35.0))]);
            frame(&mut offset, vec![egui::Event::PointerMoved(at(35.0))]);
            frame(&mut offset, vec![button(35.0, true)]);
            assert!((offset - 100.0).abs() < 1e-3, "{offset}");
            for (along, wanted) in [(60.0, 200.0), (160.0, 600.0), (260.0, 600.0), (200.0, 600.0), (160.0, 600.0), (110.0, 400.0), (-50.0, 0.0), (5.0, 0.0), (35.0, 100.0)] {
                frame(&mut offset, vec![egui::Event::PointerMoved(at(along))]);
                assert!((offset - wanted).abs() < 1e-2, "the pointer at {along}: {offset}, not {wanted}");
            }
            frame(&mut offset, vec![button(35.0, false)]);
        }
    }

    /// The arrows and the wheel walk a value along 1, 2, 5, 10, ...; from
    /// between two rungs the first step goes to the nearer one on that
    /// side, and from 0 up it goes to the field's first step.
    #[test]
    fn a_scale_steps_along_1_2_5() {
        for (v, k, want) in [
            (1.0, 1, 2.0),
            (2.0, 1, 5.0),
            (5.0, 1, 10.0),
            (10.0, -1, 5.0),
            (1.0, -1, 0.5),
            (1.0, 3, 10.0),
            (3.0, 1, 5.0),
            (3.0, -1, 2.0),
            (3.0, -2, 1.0),
            (1000.0, 2, 5000.0),
            (0.002, -1, 0.001),
            (5e-12, 1, 1e-11),
            (1e-5, -1, 5e-6),
            (0.0, 1, 0.01),
            (0.0, 3, 0.05),
            (0.0, -1, 0.0),
            (f64::MAX, -1, 1e308),
        ] {
            let got = ladder_step(v, k, 0.01);
            assert_eq!(got, want, "{v} {k}");
        }
    }

    /// Every step is the number it is written as, so a tolerance stepped to
    /// 5e-06 and one typed so are one setting; and the next step at or above
    /// a value is the least such (review finding 271).
    #[test]
    fn a_step_is_the_number_it_reads_as() {
        for (v, want) in [(3.1e-6, 5e-6), (8.24e-6, 1e-5), (1.2e-6, 2e-6), (5e-6, 5e-6), (1e-5, 1e-5), (0.3, 0.5), (1.0, 1.0), (2.1, 5.0), (7.0, 10.0)] {
            assert_eq!(crate::report::next_125(v), want, "{v}");
        }
        for v in [0.0, -1.0, f64::INFINITY] {
            assert_eq!(crate::report::next_125(v), v);
        }
        let read = |v: f64| number(v, ".6g").parse::<f64>().unwrap();
        let mut v = 1e-12;
        while v < 1e6 {
            let next = ladder_step(v, 1, 1.0);
            assert_eq!(next, read(next));
            assert_eq!(ladder_step(next, -1, 1.0), v);
            assert_eq!((crate::report::next_125(next), crate::report::next_125(1.01 * v)), (next, next));
            v = next;
        }
    }

    /// A notch of a browser's wheel is a notch: one line, as on the desktop.
    #[test]
    fn a_browser_notch_is_a_line() {
        let wheel = |unit, y: f32| egui::Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        use egui::MouseWheelUnit::{Line, Page, Point};
        // Chrome's notch, Firefox's notch, a touchpad's 25 pixels, a page.
        let mut events = [wheel(Point, -100.0), wheel(Line, 3.0), wheel(Point, 25.0), wheel(Page, 1.0), egui::Event::Copy];
        wheel_as_desktop(&mut events);
        let read: Vec<(egui::MouseWheelUnit, f32)> = events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { unit, delta, .. } => Some((*unit, delta.y)),
                _ => None,
            })
            .collect();
        assert_eq!(read, [(Line, -1.0), (Line, 1.0), (Line, 0.25), (Page, 1.0)]);
        // And so the plots and number fields count it as one.
        let ctx = egui::Context::default();
        ctx.input_mut(|i| i.events = events[..1].to_vec());
        assert_eq!(wheel_notches(&ctx), -1.0);
        ctx.input_mut(|i| i.events = events[..3].to_vec());
        assert_eq!(wheel_notches(&ctx), 0.25);
    }

    #[test]
    fn parses_numbers() {
        assert_eq!(parse_scientific("1e-5"), Some(1e-5));
        assert_eq!(parse_scientific("abc"), None);
        assert_eq!(parse_scientific("inf"), None);
        // A point and a comma are both decimal signs, one of them once.
        assert_eq!(parse_scientific("2.5"), Some(2.5));
        assert_eq!(parse_scientific("2,5"), Some(2.5));
        assert_eq!(parse_scientific(" 0,001 "), Some(0.001));
        assert_eq!(parse_scientific("1,5e-3"), Some(1.5e-3));
        assert_eq!(parse_scientific("1.000,5"), None);
        assert_eq!(parse_scientific("1,000,000"), None);
    }

    #[test]
    fn reads_a_thousand_or_one() {
        let two = |thousands: &str, ones: &str| Some((thousands.to_string(), ones.to_string()));
        // The app writes a point under test.
        assert_eq!(thousands_or_ones("1,000"), two("1000", "1"));
        assert_eq!(thousands_or_ones("1.000"), two("1000", "1"));
        assert_eq!(thousands_or_ones("2.500"), two("2500", "2.5"));
        assert_eq!(thousands_or_ones(" -12,345 "), two("-12345", "-12.3450"));
        assert_eq!(thousands_or_ones("+1,000"), two("1000", "1"));
        assert_eq!(thousands_or_ones("1,000 ms"), two("1000", "1"));
        for one_way in ["1000", "0,500", ",500", "0.001", "1234,567", "1,0000", "1,00", "2,5", "1,000,000", "1.000,5", "1,000e-3", "2.345e-05", "1.000E-05", "1.000e3", "abc", ""] {
            assert_eq!(thousands_or_ones(one_way), None, "{one_way:?}");
        }
    }
}
