//! The bar at the top of the window: the menus, the commands used most as
//! icons, the open projects as tabs, and the version. On Windows it is the window's title
//! bar too, with the app's icon and name and the window's buttons
//! (`windows_frame.rs`); macOS, Linux and the browser keep their own above
//! it.

use eframe::egui::{self, Align, Layout, Modifiers, RichText, Ui};

use super::tabs::TabAct;
use super::{Act, App, Command};
use crate::i18n::s;
use crate::menu::{self, Menu};
use crate::theme::{size, typeface, Glyph, Line, Palette};
use crate::widgets;

/// The commands of the bar, each an icon beside the menus that have it.
const ICONS: [(Command, Glyph); 3] = [(Command::SaveProject, Glyph::Save), (Command::Undo, Glyph::Undo), (Command::Redo, Glyph::Redo)];

/// A rule between two groups of the bar.
fn divider(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size::CONTROL_GAP, size::GLYPH), egui::Sense::hover());
    ui.painter().vline(rect.center().x.floor() + 0.5, rect.y_range(), egui::Stroke::new(Line::Thin.width(), p.rule));
}

/// What a tab holds beside its name: room at its left, and its cross with
/// a gap on either side.
const TAB_SIDES: f32 = size::LABEL_GAP + size::GLYPH + 2.0 * size::CONTROL_GAP;

/// The widest a tab may be for tabs of the widths `whole` to share `room`:
/// the wide ones are cut to one width, the others stay whole.
fn widest(whole: &[f32], mut room: f32) -> f32 {
    let mut widths = whole.to_vec();
    widths.sort_by(f32::total_cmp);
    for (k, width) in widths.iter().enumerate() {
        let share = room / (widths.len() - k) as f32;
        if *width > share {
            return share;
        }
        room -= width;
    }
    f32::INFINITY
}

impl App {
    /// The bar, from the left: the app's icon and name (where the bar is
    /// the window's title bar), the menus, Save, Undo and Redo, the open
    /// projects; from the right the window's buttons, the version of this
    /// copy, left of it a newer release that is known, the app's page on
    /// GitHub (left out where the bar has no room for it: About links it
    /// too), the Help menu and Preferences.
    pub(super) fn title_bar(&mut self, ui: &mut Ui) {
        // Titles with 10 px beside and 4 px above their text, 4 px apart.
        let style = egui::style::StyleModifier::new(|style| {
            egui::containers::menu::menu_style(style);
            style.spacing.button_padding = egui::Vec2::from(size::MENU_TITLE_PAD);
            style.spacing.item_spacing.x = size::CONTROL_GAP;
        });
        let p = self.palette.clone();
        let whole = ui.max_rect();
        let mut titles = Vec::new();
        let mut chosen = None;
        // What of the bar takes the pointer: the rest of it holds the window.
        let mut controls: Vec<egui::Rect> = Vec::new();
        egui::MenuBar::new().style(style).config(egui::containers::menu::MenuConfig::new().style(menu::style())).ui(ui, |ui| {
            ui.add_space(size::CONTROL_GAP);
            #[cfg(windows)]
            let named = {
                self.app_icon(ui);
                self.app_name(ui, &p)
            };
            #[cfg(not(windows))]
            let named = 0.0;
            let [bar_menus @ .., (help, help_menu)] = Self::MENUS;
            for (title, menu) in bar_menus {
                let (button, act) = menu::bar_menu(ui, &p, s(title), || menu(self));
                controls.push(button.rect);
                titles.push((s(title), button));
                chosen = act.or(chosen.take());
            }
            divider(ui, &p);
            for (command, glyph) in ICONS {
                self.command_icon(ui, &p, command, glyph, &mut controls);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                #[cfg(windows)]
                self.window_buttons(ui, &p, whole);
                ui.add_space(size::CONTROL_GAP);
                self.version(ui, &p, &mut controls);
                ui.add_space(size::CONTROL_GAP);
                // It, Help and Preferences.
                if ui.available_width() >= 3.0 * (size::CONTROL_HEIGHT + size::CONTROL_GAP) {
                    let page = crate::i18n::tf("window-github", &[("app", spline_airfoil_designer::APP_NAME.into())]);
                    let icon = widgets::named_icon_button(ui, &p, Glyph::GitHub, true, &page, &page);
                    controls.push(icon.rect);
                    if icon.clicked() {
                        crate::dialogs::open_source(self, ui.ctx());
                    }
                }
                let (name, key) = menu::access_key(s(help));
                let tip = key.map_or(name.clone(), |(_, letter)| format!("{name} ({})", crate::i18n::shortcut(&format!("Alt+{letter}"))));
                let icon = widgets::named_icon_button(ui, &p, Glyph::Help, true, &name, &tip);
                chosen = menu::popup(egui::Popup::menu(&icon), &p, || help_menu(self)).or(chosen.take());
                controls.push(icon.rect);
                titles.push((s(help), icon));
                self.command_icon(ui, &p, Command::Preferences, Glyph::Gear, &mut controls);
                ui.add_space(size::CONTROL_GAP);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.project_tabs(ui, &p, &mut controls));
            });
            self.bar_spare += named;
        });
        // Under test each window would say its own.
        #[cfg(all(windows, not(test)))]
        crate::windows_frame::set_places(self.bar_places(ui.ctx(), whole, &controls));
        #[cfg(not(all(windows, not(test))))]
        let _ = (whole, controls);
        if let Some(act) = chosen {
            act(self, ui.ctx());
        }
        // Alt and a menu's access key opens the menu, in place of one that
        // is open (an open menu's items take their letters only without
        // Alt). Its title takes the keys: a field being typed in lets go of
        // them and takes what was typed before an item acts, and the arrows
        // move in the menu, not in the log behind it. None opens behind a
        // dialog.
        let live = !self.modal_open();
        #[cfg(target_arch = "wasm32")]
        crate::web::set_menu_letters(&titles.iter().filter_map(|(title, _)| menu::access_key_code(title)).map(|key| key.name().to_lowercase()).collect::<Vec<_>>());
        for (title, button) in &titles {
            let pressed = live && menu::access_key_code(title).is_some_and(|key| ui.input_mut(|i| i.consume_key(Modifiers::ALT, key)));
            if pressed {
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(button));
                button.request_focus();
                self.menu_by_key = Some(button.id);
                ui.ctx().request_repaint();
            }
        }
        // Closed (an item chosen, Esc, a click elsewhere), it gives the keys
        // up to what holds them by default (the log; in Mixing the list of
        // the mixes).
        if let Some(id) = self.menu_by_key {
            let open = titles.iter().any(|(_, b)| b.id == id && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(b)));
            if !open {
                self.menu_by_key = None;
                ui.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }

    /// The version of this copy, always there and quiet (the third text
    /// grey): a click on it checks for a newer release. A newer release
    /// that is known is offered left of it.
    fn version(&mut self, ui: &mut Ui, p: &Palette, controls: &mut Vec<egui::Rect>) {
        let this = format!("v{}", spline_airfoil_designer::VERSION);
        let name = format!("{} {}", spline_airfoil_designer::APP_NAME, spline_airfoil_designer::VERSION);
        // In the browser the page is the release: nothing to check.
        #[cfg(target_arch = "wasm32")]
        controls.push(ui.label(RichText::new(this).color(p.pencil)).on_hover_text(name).rect);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let latest = self.updates.latest.as_ref().map(|release| release.version.clone());
            let tip = match &latest {
                Some(version) => crate::i18n::tf("window-version-tip-newer", &[("name", name.as_str().into()), ("version", version.as_str().into())]),
                None => crate::i18n::tf("window-version-tip", &[("name", name.as_str().into())]),
            };
            let button = ui.add(egui::Button::new(RichText::new(this).color(p.pencil))).on_hover_text(tip);
            controls.push(button.rect);
            if button.clicked() {
                self.check_for_updates(ui.ctx());
            }
            if let Some(version) = latest {
                let tip = crate::i18n::tf("window-update-tip", &[("app", spline_airfoil_designer::APP_NAME.into()), ("version", version.as_str().into())]);
                // As tall as every button, not as the bar's titles.
                ui.spacing_mut().interact_size.y = size::CONTROL_HEIGHT;
                let button = widgets::push_button(ui, p, true, &crate::i18n::tf("window-update-button", &[("version", version.as_str().into())])).on_hover_text(tip);
                controls.push(button.rect);
                if button.clicked() {
                    self.open_update();
                }
            }
        }
    }

    /// `command` as an icon, named as its item and not available with the
    /// item's reason.
    fn command_icon(&mut self, ui: &mut Ui, p: &Palette, command: Command, glyph: Glyph, controls: &mut Vec<egui::Rect>) {
        let why = command.why_not(self);
        let name = menu::access_key(&command.text(self)).0;
        let key = crate::keys::shown(command.key(self.mode));
        let tip = match &why {
            Some(why) => why.clone(),
            None if key.is_empty() => name.clone(),
            None => format!("{name} ({})", crate::i18n::shortcut(key)),
        };
        let icon = widgets::named_icon_button(ui, p, glyph, why.is_none(), &name, &tip);
        controls.push(icon.rect);
        if icon.clicked() {
            // Once a field being typed in has taken its text, as its key.
            self.command_requested = Some(command);
        }
    }

    /// The open projects in what the bar has left, a tab each, and New
    /// project after them. The tabs share the room, their names cut; where
    /// each would be narrower than [`size::PROJECT_TAB_MIN`], as many as have
    /// room stand there, the one shown among them, and a chevron lists them
    /// all. Without a project there is none.
    fn project_tabs(&mut self, ui: &mut Ui, p: &Palette, controls: &mut Vec<egui::Rect>) {
        self.bar_spare = ui.available_width() - size::BAR_HOLD;
        if self.projects.file.is_none() && !self.several_projects() {
            return;
        }
        let font = egui::FontId::proportional(typeface::BASE);
        let gap = size::CONTROL_GAP;
        let names: Vec<(u64, String, String)> = self.open_projects().map(|q| (q.id, q.title(), q.label())).collect();
        let whole: Vec<f32> = names.iter().map(|(_, name, _)| crate::fonts::layout_width(ui, name, &font) + TAB_SIDES + gap).collect();
        // Beside them: the rule, New project, and a place to hold the
        // window by.
        let room = ui.available_width() - 2.0 * gap - (size::CONTROL_HEIGHT + gap) - size::BAR_HOLD;
        self.bar_spare = room - whole.iter().sum::<f32>();
        let shown = names.iter().position(|(id, ..)| *id == self.projects.id).unwrap_or(0);
        let mut tabs = 0..names.len();
        let mut width = widest(&whole, room);
        if width < size::PROJECT_TAB_MIN {
            let room = room - (size::CONTROL_HEIGHT + gap);
            if room < 0.0 || names.len() == 1 {
                return;
            }
            let fit = (room / size::PROJECT_TAB_MIN) as usize;
            let start = (shown + 1).saturating_sub(fit).min(names.len() - fit);
            tabs = start..start + fit;
            width = widest(&whole[tabs.clone()], room);
        }
        divider(ui, p);
        let all = tabs.len() == names.len();
        let mut words = Vec::with_capacity(tabs.len());
        for k in tabs {
            let (id, name, label) = &names[k];
            words.push((*id, self.project_tab(ui, p, *id, name, label, whole[k].min(width) - gap, controls)));
        }
        if let Some((id, word)) = words.iter().find(|(id, _)| *id == self.projects.id) {
            widgets::tab_underline(ui, p, egui::Id::unique("project_tabs"), id, words[0].1.min, *word);
        }
        if !all {
            let tip = s("window-open-projects");
            let act = widgets::menu_icon_button(ui, p, tip, tip, names.len(), |button| {
                controls.push(button.rect);
                menu::popup(egui::Popup::menu(button), p, || {
                    names.iter().fold(Menu::<Act>::new(), |menu, (id, name, _)| {
                        let act = TabAct::Show(*id);
                        menu.act(name.replace('&', "&&"), "", move |app, _| app.tab_requested = Some(act)).check(*id == self.projects.id)
                    })
                })
            });
            if let Some(act) = act {
                act(self, ui.ctx());
            }
        }
        self.command_icon(ui, p, Command::NewProject, Glyph::Plus, controls);
    }

    /// A project's tab, `width` wide: its name, and a cross that closes it,
    /// there on the tab shown and under the pointer. A click shows the
    /// project, one of the middle button closes it. Where its name is.
    #[allow(clippy::too_many_arguments)]
    fn project_tab(&mut self, ui: &mut Ui, p: &Palette, id: u64, name: &str, label: &str, width: f32, controls: &mut Vec<egui::Rect>) -> egui::Rect {
        let font = egui::FontId::proportional(typeface::BASE);
        let chosen = id == self.projects.id;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, size::CONTROL_HEIGHT), egui::Sense::hover());
        controls.push(rect);
        let tab = ui.interact(rect, egui::Id::unique(("project_tab", id)), egui::Sense::click()).on_hover_text(label);
        let cross = egui::Rect::from_center_size(egui::pos2(rect.right() - size::CONTROL_GAP - size::GLYPH / 2.0, rect.center().y), egui::Vec2::splat(size::GLYPH));
        // No Tab stop: Ctrl+W closes the project shown.
        let close = ui.interact(cross, egui::Id::unique(("project_tab_close", id)), egui::Sense::CLICK);
        let hovered = tab.hovered() || close.hovered();
        let galley = ui.painter().layout_no_wrap(widgets::elided(ui, name, &font, width - TAB_SIDES), font, egui::Color32::PLACEHOLDER);
        let centre = egui::pos2(rect.left() + size::LABEL_GAP + galley.size().x / 2.0, rect.center().y);
        let word = widgets::tab_word(ui, p, centre, galley, chosen, hovered);
        if chosen || hovered {
            Glyph::Cross.paint(ui.painter(), cross.center(), size::GLYPH * 0.75, if close.hovered() { p.ink } else { p.pencil });
        }
        if tab.has_focus() {
            ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius(), p.frame));
        }
        tab.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, name));
        let closes = crate::i18n::tf("window-close-project", &[("name", name.into())]);
        close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, closes.as_str()));
        if close.clicked() || tab.middle_clicked() {
            self.tab_requested = Some(TabAct::Close(id));
        } else if tab.clicked() {
            self.tab_requested = Some(TabAct::Show(id));
        }
        close.on_hover_text(closes);
        word
    }
}

#[cfg(windows)]
impl App {
    /// The app's icon, as sharp as the screen draws it.
    fn app_icon(&mut self, ui: &mut Ui) {
        let side = (size::GLYPH * ui.ctx().pixels_per_point()).round() as u32;
        if self.icon.as_ref().is_none_or(|icon| icon.size()[0] != side as usize) {
            let Some(icon) = crate::icon(Some(side)) else { return };
            let image = egui::ColorImage::from_rgba_unmultiplied([side as usize; 2], &icon.rgba);
            self.icon = Some(ui.ctx().load_texture("app_icon", image, egui::TextureOptions::LINEAR));
        }
        let Some(icon) = &self.icon else { return };
        ui.add_space(size::CONTROL_GAP);
        ui.add(egui::Image::new((icon.id(), egui::Vec2::splat(size::GLYPH))));
    }

    /// The app's name after its icon, and the width it takes: none where the
    /// projects' tabs need the room (as the last frame left it).
    fn app_name(&mut self, ui: &mut Ui, p: &Palette) -> f32 {
        let galley = ui.painter().layout_no_wrap(spline_airfoil_designer::APP_NAME.into(), egui::FontId::proportional(typeface::BASE), p.pencil);
        let width = galley.size().x + size::CONTROL_GAP;
        if width + ui.spacing().item_spacing.x > self.bar_spare {
            return 0.0;
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, galley.size().y), egui::Sense::hover());
        ui.painter().galley(rect.min, galley, p.pencil);
        width + ui.spacing().item_spacing.x
    }

    /// The window's buttons, from the right: Close, Maximize (Restore while
    /// it is maximized) and Minimize, as high as the bar and no Tab stops,
    /// as Windows' own. What the pointer does to them Windows says
    /// ([`crate::windows_frame`]); a screen reader's click comes here.
    fn window_buttons(&mut self, ui: &mut Ui, p: &Palette, bar: egui::Rect) {
        use crate::windows_frame::{state, Button};
        ui.spacing_mut().item_spacing.x = 0.0;
        let maximized = Self::maximized(ui.ctx());
        let buttons = [
            (Button::Close, Glyph::Cross, s("window-close"), egui::ViewportCommand::Close),
            (
                Button::Maximize,
                if maximized { Glyph::Restore } else { Glyph::Maximize },
                s(if maximized { "window-restore" } else { "window-maximize" }),
                egui::ViewportCommand::Maximized(!maximized),
            ),
            (Button::Minimize, Glyph::Dash, s("window-minimize"), egui::ViewportCommand::Minimized(true)),
        ];
        for ((button, glyph, name, command), place) in buttons.into_iter().zip(Self::button_places(bar)) {
            ui.advance_cursor_after_rect(place.1);
            let response = ui.interact(place.1, ui.scope_id().with(name), egui::Sense::CLICK);
            let (under, pressed) = state(button);
            let fill = if pressed || response.is_pointer_button_down_on() {
                Some(p.selected)
            } else if under || response.hovered() {
                Some(p.raised)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(place.1, 0.0, fill);
            }
            glyph.paint(ui.painter(), place.1.center(), size::GLYPH, p.ink);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            if response.clicked() {
                ui.ctx().send_viewport_cmd(command);
            }
        }
        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
    }

    fn maximized(ctx: &egui::Context) -> bool {
        ctx.input(|i| i.viewport().maximized) == Some(true)
    }

    /// Where the window's buttons stand in `bar`: Close, Maximize, Minimize.
    fn button_places(bar: egui::Rect) -> [(crate::windows_frame::Button, egui::Rect); 3] {
        use crate::windows_frame::Button;
        let mut right = bar.right();
        [Button::Close, Button::Maximize, Button::Minimize].map(|button| {
            let rect = egui::Rect::from_x_y_ranges(right - size::WINDOW_BUTTON..=right, bar.y_range());
            right = rect.left();
            (button, rect)
        })
    }

    /// The parts of the bar in pixels, for Windows.
    #[cfg(not(test))]
    fn bar_places(&self, ctx: &egui::Context, bar: egui::Rect, controls: &[egui::Rect]) -> crate::windows_frame::Places {
        let scale = ctx.pixels_per_point();
        let pixels = |r: egui::Rect| [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * scale).round() as i32);
        crate::windows_frame::Places {
            bar: pixels(bar),
            buttons: Self::button_places(bar).map(|(button, rect)| (Some(button), pixels(rect))),
            controls: controls.iter().copied().map(pixels).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tabs share the room: those that need less than their share stay
    /// whole, the others are cut to one width.
    #[test]
    fn the_tabs_share_the_room() {
        assert_eq!(widest(&[100.0, 80.0], 200.0), f32::INFINITY);
        assert_eq!(widest(&[300.0, 80.0, 400.0], 480.0), 200.0);
        assert_eq!(widest(&[300.0, 300.0], 100.0), 50.0);
    }
}
