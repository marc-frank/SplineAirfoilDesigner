//! The menus (design language, Menus): the bar's, their submenus, the context
//! menus and the drop-downs that hold a menu. A menu is a value, a [`Menu`]:
//! its items in order, each with its text, its key, whether it is checked, why
//! it is not available and what it does. [`Menu::show`] measures and draws them
//! and gives back what the item chosen does.

use std::borrow::Cow;

use eframe::egui::containers::menu::{MenuConfig, MenuState};
use eframe::egui::{self, Key, Modifiers, Ui};

use crate::theme::{size, typeface, Glyph, Palette};

type Text = Cow<'static, str>;

/// A menu whose items each do an `A`.
pub(crate) struct Menu<A> {
    entries: Vec<Entry<A>>,
    /// The first so many are a list ([`Menu::list`]).
    listed: usize,
}

struct Entry<A> {
    /// Its text, the access key marked by `&`.
    text: Text,
    /// Its key, in English; "" for none, and where the browser keeps the
    /// key ([`crate::keys::shown`]).
    key: &'static str,
    /// Checked or not, of an item that is a choice.
    check: Option<bool>,
    /// Why it is not available, its tooltip then.
    why_not: Option<Text>,
    tip: Option<Text>,
    does: Does<A>,
}

enum Does<A> {
    Action(A),
    Submenu(Menu<A>),
    /// Names the items under it.
    Heading,
    /// A line between items.
    Rule,
}

impl<A> Menu<A> {
    pub(crate) fn new() -> Self {
        Menu { entries: Vec::new(), listed: 0 }
    }

    fn with(mut self, text: Text, key: &'static str, does: Does<A>) -> Self {
        self.entries.push(Entry { text, key: crate::keys::shown(key), check: None, why_not: None, tip: None, does });
        self
    }

    /// An item that does `action`, `key` its shortcut ("" for none).
    pub(crate) fn item(self, text: impl Into<Text>, key: &'static str, action: A) -> Self {
        self.with(text.into(), key, Does::Action(action))
    }

    /// An entry that opens `menu` beside it.
    pub(crate) fn submenu(self, text: impl Into<Text>, menu: Menu<A>) -> Self {
        self.with(text.into(), "", Does::Submenu(menu))
    }

    /// A row that names the items under it, in pencil; dimmed where they are
    /// not available ([`Self::why_not`]).
    pub(crate) fn heading(self, text: impl Into<Text>) -> Self {
        self.with(text.into(), "", Does::Heading)
    }

    /// A rule under the items so far.
    pub(crate) fn rule(self) -> Self {
        self.with(Text::default(), "", Does::Rule)
    }

    fn last(mut self, set: impl FnOnce(&mut Entry<A>)) -> Self {
        set(self.entries.last_mut().expect("an entry to set"));
        self
    }

    /// The entry before it is a choice, checked or not.
    pub(crate) fn check(self, on: bool) -> Self {
        self.last(|e| e.check = Some(on))
    }

    /// Why the entry before it is not available (None: it is).
    pub(crate) fn why_not(self, why: Option<impl Into<Text>>) -> Self {
        self.last(|e| e.why_not = why.map(Into::into))
    }

    /// What the item before it says on hover while it is available.
    pub(crate) fn tip(self, tip: impl Into<Text>) -> Self {
        self.last(|e| e.tip = Some(tip.into()))
    }

    /// The entries so far are a list to choose several of: one chosen
    /// leaves the menu open, and they scroll where the window is too low
    /// for the menu; those after them are always in view.
    pub(crate) fn list(mut self) -> Self {
        self.listed = self.entries.len();
        self
    }

    /// The texts of its items and submenus, the access keys marked.
    #[cfg(test)]
    pub(crate) fn texts(&self) -> Vec<&str> {
        self.entries.iter().filter(|e| matches!(e.does, Does::Action(_) | Does::Submenu(_))).map(|e| &*e.text).collect()
    }

    /// The same menu, its items doing `to` of what they did.
    pub(crate) fn map<B>(self, to: &impl Fn(A) -> B) -> Menu<B> {
        let entries = self.entries.into_iter().map(|e| Entry {
            text: e.text,
            key: e.key,
            check: e.check,
            why_not: e.why_not,
            tip: e.tip,
            does: match e.does {
                Does::Action(a) => Does::Action(to(a)),
                Does::Submenu(menu) => Does::Submenu(menu.map(to)),
                Does::Heading => Does::Heading,
                Does::Rule => Does::Rule,
            },
        });
        Menu { entries: entries.collect(), listed: self.listed }
    }

    /// Draws the menu's items in `ui`, the inside of a menu's popup; what
    /// the one chosen does, which closes the menu, but for one of a list
    /// ([`Menu::list`]). Letters choose items only while no submenu of the
    /// menu is open: then they are the submenu's.
    pub(crate) fn show(self, ui: &mut Ui, p: &Palette) -> Option<A> {
        let columns = Columns::of(ui, &self.entries);
        let letters = MenuState::from_ui(ui, |state, _| state.open_item.is_none());
        let mut list = self.entries;
        let under = list.split_off(self.listed);
        let draw = |ui: &mut Ui, entries: Vec<Entry<A>>, closes: bool| entries.into_iter().fold(None, |chosen, entry| columns.show(ui, p, entry, letters, closes).or(chosen));
        if list.is_empty() {
            return draw(ui, under, true);
        }
        // The window's height within the menu's margins and border, however
        // little of it is below the entry that opens the menu, which moves
        // up; the list has what the entries under it leave.
        let room = ui.ctx().content_rect().height() - 2.0 * (f32::from(size::MENU_MARGIN) + 1.0);
        ui.set_max_height(room);
        let below: f32 = under.iter().map(|e| if matches!(e.does, Does::Rule) { size::MENU_SEPARATOR } else { Columns::ROW }).sum();
        let chosen = egui::ScrollArea::vertical().max_height(room - below).show(ui, |ui| {
            let chosen = draw(ui, list, false);
            crate::widgets::keys_into_view(ui);
            chosen
        });
        draw(ui, under, true).or(chosen.inner)
    }
}

impl Menu<usize> {
    /// The choice of one of `items`, the `current` one checked: the place
    /// of the one chosen.
    pub(crate) fn choice(items: impl IntoIterator<Item = impl Into<Text>>, current: Option<usize>) -> Self {
        items.into_iter().enumerate().fold(Menu::new(), |menu, (k, text)| menu.item(text, "", k).check(current == Some(k)))
    }
}

/// Shows `menu` in `popup` (a drop-down's under its button, a context
/// menu's at the pointer) while that is open; what the item chosen does.
pub(crate) fn popup<A>(popup: egui::Popup<'_>, p: &Palette, menu: impl FnOnce() -> Menu<A>) -> Option<A> {
    popup.style(style()).show(|ui| menu().show(ui, p))?.inner
}

/// The style of a menu's inside: 4 above and below its items, which stand
/// one under the other. Its surface and fills are the palette's visuals.
pub(crate) fn style() -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(|style| {
        egui::containers::menu::menu_style(style);
        style.spacing.item_spacing.y = 0.0;
        style.spacing.menu_margin = egui::Margin::symmetric(0, size::MENU_MARGIN);
    })
}

/// The columns of a menu (design language, Menus): a check column of 16 at the
/// left, the text after it, the shortcuts right-aligned at one shared edge at
/// least 32 from the longest text, in pencil; a submenu's chevron at the right,
/// in the shortcut column. Items are 26 tall.
struct Columns {
    width: f32,
}

impl Columns {
    const PAD_LEFT: f32 = size::MENU_PAD_LEFT;
    const CHECK_COLUMN: f32 = size::MENU_CHECK_COLUMN;
    const TEXT_X: f32 = size::MENU_TEXT_X;
    const PAD_RIGHT: f32 = size::MENU_PAD_RIGHT;
    /// The shortcut column stands this far from the longest text at least.
    const SHORTCUT_GAP: f32 = size::MENU_SHORTCUT_GAP;
    const ROW: f32 = size::CONTROL_HEIGHT;

    fn of<A>(ui: &Ui, entries: &[Entry<A>]) -> Self {
        let font = egui::FontId::proportional(typeface::BASE);
        let widest = |width: &dyn Fn(&Entry<A>) -> f32| entries.iter().map(width).fold(0.0, f32::max);
        let text = widest(&|e| crate::fonts::layout_width(ui, &access_key(&e.text).0, &font));
        let shortcut = widest(&|e| crate::fonts::layout_width(ui, &crate::i18n::shortcut(e.key), &font));
        let shortcuts = if shortcut > 0.0 { Self::SHORTCUT_GAP + shortcut } else { 0.0 };
        // An entry that opens a submenu has no shortcut: its chevron takes
        // the column.
        let chevron = if entries.iter().any(|e| matches!(e.does, Does::Submenu(_))) { size::LABEL_GAP + size::GLYPH } else { 0.0 };
        Columns { width: (Self::TEXT_X + text + shortcuts.max(chevron) + Self::PAD_RIGHT).ceil() }
    }

    /// Draws `entry`; what it does where it is chosen, also by its letter
    /// while `letters` holds, which closes the menu where `closes` does.
    fn show<A>(&self, ui: &mut Ui, p: &Palette, entry: Entry<A>, letters: bool, closes: bool) -> Option<A> {
        let Entry { text, key, check, why_not, tip, does } = entry;
        let (width, enabled) = (self.width, why_not.is_none());
        let letter_pressed = |ui: &Ui| letters && access_key_pressed(ui, &text);
        // What an entry looks like, and is for assistive tools. The pointer
        // moved over an available one gives it the keys, so one item at a
        // time is the one Enter chooses.
        let draw = |ui: &Ui, response: &egui::Response, open: bool| {
            if enabled && response.hovered() && !response.has_focus() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                response.request_focus();
                // The item that had them may be drawn already.
                ui.ctx().request_repaint();
            }
            self.paint(ui, p, response, (&text, key), enabled, check, open);
            response.widget_info(|| match check {
                Some(on) => egui::WidgetInfo::selected(egui::Role::Button, enabled, on, access_key(&text).0),
                None => egui::WidgetInfo::labeled(egui::Role::Button, enabled, access_key(&text).0),
            });
        };
        let chevron = |ui: &Ui, rect: egui::Rect| {
            let at = egui::pos2(rect.left() + width - Self::PAD_RIGHT - size::GLYPH / 2.0, rect.center().y);
            Glyph::ChevronRight.paint(ui.painter(), at, size::GLYPH, if enabled { p.pencil } else { p.disabled });
        };
        match does {
            Does::Rule => {
                ui.add(egui::Separator::default().spacing(size::MENU_SEPARATOR).grow(0.0));
                None
            }
            Does::Heading => {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width, Self::ROW), egui::Sense::hover());
                let at = egui::pos2(rect.left() + Self::TEXT_X, rect.center().y);
                ui.painter().text(at, egui::Align2::LEFT_CENTER, &text, egui::FontId::proportional(typeface::BASE), if enabled { p.pencil } else { p.disabled });
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, enabled, &text));
                None
            }
            Does::Submenu(menu) if enabled => {
                // The entry its access key chose, until it opens.
                let chosen = egui::Id::unique("menu_submenu");
                let id = ui.next_auto_id();
                if ui.data(|d| d.get_temp(chosen)) == Some(id) {
                    // As if Enter were pressed on it.
                    ui.data_mut(|d| d.remove::<egui::Id>(chosen));
                    ui.memory_mut(|m| m.request_focus(id));
                    ui.input_mut(|i| i.events.push(egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }));
                }
                // The entry draws itself as an item does; the button is the
                // submenu's way in.
                let button = egui::Button::new("").frame(false).min_size(egui::vec2(width, Self::ROW));
                let mut entry = egui::containers::menu::SubMenuButton::from_button(button);
                if menu.listed > 0 {
                    entry = entry.config(MenuConfig::find(ui).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside));
                }
                let (button, inner) = entry.ui(ui, |ui| menu.show(ui, p));
                draw(ui, &button, inner.is_some());
                chevron(ui, button.rect);
                if letter_pressed(ui) {
                    ui.data_mut(|d| d.insert_temp(chosen, button.id));
                    ui.ctx().request_repaint();
                }
                inner?.inner
            }
            Does::Action(_) | Does::Submenu(_) => {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width, Self::ROW), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
                draw(ui, &response, false);
                let clicked = enabled && (response.clicked() || letter_pressed(ui));
                if let Some(tip) = why_not.or(tip) {
                    tip_beside(&response, &tip);
                }
                match does {
                    Does::Action(action) if clicked => {
                        if closes {
                            ui.close();
                        }
                        return Some(action);
                    }
                    Does::Submenu(_) => chevron(ui, rect),
                    _ => {}
                }
                None
            }
        }
    }

    /// Paints an item: raised with the keys, which the pointer gives it (and
    /// open, a submenu's), the selected fill pressed; the check, the text with
    /// its access key, the shortcut in pencil; all in disabled grey when
    /// not available.
    #[allow(clippy::too_many_arguments)]
    fn paint(&self, ui: &Ui, p: &Palette, response: &egui::Response, (text, shortcut): (&str, &str), enabled: bool, check: Option<bool>, open: bool) {
        let rect = response.rect;
        if enabled {
            let fill = if response.is_pointer_button_down_on() {
                Some(p.selected)
            } else if response.has_focus() || open {
                Some(p.raised)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(crate::widgets::row_ground(rect), crate::widgets::control_radius(), fill);
            }
        }
        let (ink, pencil) = if enabled { (p.ink, p.pencil) } else { (p.disabled, p.disabled) };
        if check == Some(true) {
            let at = egui::pos2(rect.left() + Self::PAD_LEFT + Self::CHECK_COLUMN / 2.0, rect.center().y + 0.5);
            Glyph::Check.paint(ui.painter(), at, size::CHECK_BOX, ink);
        }
        paint_access_text(ui, egui::pos2(rect.left() + Self::TEXT_X, rect.center().y), text, ink);
        if !shortcut.is_empty() {
            let font = egui::FontId::proportional(typeface::BASE);
            let at = egui::pos2(rect.left() + self.width - Self::PAD_RIGHT, rect.center().y);
            // In the active language's key names ("Strg+O").
            ui.painter().text(at, egui::Align2::RIGHT_CENTER, crate::i18n::shortcut(shortcut), font, pencil);
        }
    }
}

/// Says `text` where the pointer rests on the item of a menu: beside the
/// menu, level with the item, so that it covers no other item.
fn tip_beside(item: &egui::Response, text: &str) {
    let mut tip = egui::Tooltip::for_enabled(item);
    tip.popup = tip.popup.align(egui::RectAlign::RIGHT_START).align_alternatives(&[egui::RectAlign::LEFT_START]);
    tip.show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(text);
    });
}

/// A menu text with its access key marked by `&` ("E&xit"; "&&" is an
/// ampersand): the text without the marks, and the access key with its
/// index among the text's characters.
pub(crate) fn access_key(text: &str) -> (String, Option<(usize, char)>) {
    let mut plain = String::new();
    let mut key = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            plain.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => plain.push('&'),
            Some(k) => {
                key = key.or(Some((plain.chars().count(), k)));
                plain.push(k);
            }
            None => {}
        }
    }
    (plain, key)
}

/// The key that presses an entry's access key.
pub(crate) fn access_key_code(text: &str) -> Option<Key> {
    access_key(text).1.and_then(|(_, c)| Key::from_name(&c.to_uppercase().to_string()))
}

/// Underlines the access key of a menu text laid out from `left_center`,
/// 1 px below the baseline as Qt draws it (always, in this window's style).
fn underline_access_key(ui: &Ui, left_center: egui::Pos2, text: &str, color: egui::Color32) {
    let (plain, Some((index, _))) = access_key(text) else { return };
    let galley = ui.painter().layout_no_wrap(plain, egui::FontId::proportional(typeface::BASE), color);
    let Some(row) = galley.rows.first() else { return };
    let Some(glyph) = row.glyphs.get(index) else { return };
    let top = left_center.y - galley.size().y / 2.0;
    let baseline = (top + row.pos.y + glyph.pos.y).round();
    let left = (left_center.x + row.pos.x + glyph.pos.x).round();
    let line = egui::Rect::from_min_size(egui::pos2(left, baseline + 1.0), egui::vec2(glyph.advance_width.round(), 1.0));
    ui.painter().rect_filled(line, 0.0, color);
}

/// Paints a menu text from `left_center`, its access key underlined.
fn paint_access_text(ui: &Ui, left_center: egui::Pos2, text: &str, color: egui::Color32) {
    let font = egui::FontId::proportional(typeface::BASE);
    ui.painter().text(left_center, egui::Align2::LEFT_CENTER, access_key(text).0, font, color);
    underline_access_key(ui, left_center, text, color);
}

/// Whether the access key of an entry of the open menu was pressed alone;
/// the key press is used up. With Alt it is a menu's of the bar, which
/// opens in place of this one (`App::menu_bar`).
fn access_key_pressed(ui: &Ui, text: &str) -> bool {
    let Some(key) = access_key_code(text) else { return false };
    ui.input_mut(|i| pressed_without_alt(i, Modifiers::NONE, key))
}

/// Whether `key` was pressed with `modifiers` and without Alt; the presses
/// are used up, one with Alt is left (Alt and a letter is the menu bar's).
/// Alt is the press's own: a key event carries the modifiers held as it
/// went down, on the desktop and in the browser, where the frame's
/// (`InputState::modifiers`) are those after its last change, without Alt
/// where Alt was let go in the frame of the press. `consume_key` alone
/// would take a press with Alt too, as it lets an extra Alt pass.
pub(crate) fn pressed_without_alt(i: &mut egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    let before = i.events.len();
    i.events.retain(|event| !matches!(event, egui::Event::Key { key: k, pressed: true, modifiers: held, .. } if *k == key && !held.alt && held.matches_logically(modifiers)));
    i.events.len() != before
}

/// A menu of the menu bar, its `title` (the access key marked) as wide as
/// Qt makes it: the title's response, and what the item chosen does.
pub(crate) fn bar_menu<A>(ui: &mut Ui, p: &Palette, title: &str, menu: impl FnOnce() -> Menu<A>) -> (egui::Response, Option<A>) {
    let font = egui::FontId::proportional(typeface::BASE);
    let plain = access_key(title).0;
    let text = crate::fonts::layout_width(ui, &plain, &font);
    let button = egui::Button::new(plain).min_size(egui::vec2(text + 2.0 * ui.spacing().button_padding.x, 0.0));
    let (response, inner) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| menu().show(ui, p));
    let left = response.rect.center().x - text / 2.0;
    underline_access_key(ui, egui::pos2(left, response.rect.center().y), title, ui.visuals().text_color());
    (response, inner.and_then(|menu| menu.inner))
}
