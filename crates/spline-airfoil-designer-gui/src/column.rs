//! The left column: one frame for the settings of Fitting
//! ([`crate::sidebar`]) and the mix of Mixing ([`crate::mixing`]). It owns
//! the column's width, its head with the mode's tabs, the area pinned under
//! it and what scrolls between them; each mode gives what they hold.

use eframe::egui::{self, FontId, Rect, Sense, Ui, Vec2};

use crate::app::App;
use crate::i18n;
use crate::sidebar::{place, wrapped};
use crate::theme::{size, typeface, Glyph, GridRow, Palette, SettingsGrid};
use crate::widgets::{self, Tip};

/// What the parts of a column gave as they were drawn.
pub(crate) struct LeftColumn<T, A, B> {
    /// Of the head's own icons, of the area under the rows and of the rows.
    pub tools: Option<T>,
    pub area: A,
    pub body: B,
}

/// A row of a column `height` tall across `ui`, `inset` in from its edges:
/// `label` in the label column beside the control's first line, in the
/// disabled grey unless `enabled`, saying `tip` on hover.
pub(crate) fn settings_row(ui: &mut Ui, p: &Palette, grid: &SettingsGrid, inset: f32, label: &str, enabled: bool, tip: &str, height: f32) -> GridRow {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let row = grid.row(rect.shrink2(Vec2::new(inset, 0.0)));
    if !label.is_empty() {
        let band = row.label.with_max_y(row.label.top() + size::CONTROL_HEIGHT);
        let color = if enabled && ui.is_enabled() { p.ink } else { p.disabled };
        ui.painter().text(band.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(typeface::BASE), color);
        if !tip.is_empty() {
            ui.interact(band, ui.make_persistent_id(("label", label)), Sense::hover()).tip(tip);
        }
    }
    row
}

impl App {
    /// The left column of the mode shown: its head (the mode's tabs, the
    /// mode's own icons `tools`, the button that hides the column, and
    /// `line`, the state line, under them), `body`, which scrolls, and
    /// `area` pinned under it. The hide button acts once all of them are
    /// drawn, after the fields have taken what was typed into them.
    pub(crate) fn left_column<T, A, B>(
        &mut self,
        ui: &mut Ui,
        line: &str,
        tools: impl FnOnce(&mut App, &mut Ui, GridRow) -> Option<T>,
        area: impl FnOnce(&mut App, &mut Ui) -> A,
        body: impl FnOnce(&mut App, &mut Ui) -> B,
    ) -> LeftColumn<T, A, B> {
        let p = self.palette.clone();
        let grid = SettingsGrid::of(ui.ctx());
        // Each mode's rows stay scrolled where they were (a tab clicked in
        // the head changes the mode while the column is drawn).
        let mode = self.mode;
        let mut hide = false;
        // Its default is its least width, which the settings grid needs as
        // B612 lays it out in the language shown.
        let width = self.sidebar_width.map_or(grid.sidebar_min(), |w| w.clamp(grid.sidebar_min(), grid.sidebar_max()));
        let frame = egui::Frame::new().fill(p.frame);
        // Opening and closing, it slides past the window's edge as it is.
        let open = self.column_open(ui.ctx());
        let shown = egui::Panel::left("sidebar").resizable(false).show_separator_line(false).exact_size(egui::lerp(size::RAIL..=width, open)).frame(frame).show(ui, |ui| {
            let whole = ui.max_rect();
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(whole.with_min_x(whole.right() - width)));
            // The top row and the state line under it.
            let height = size::BAR_HEIGHT + size::CONTROL_GAP + size::STATE_LINES as f32 * typeface::MICRO_LINE + 2.0;
            let head = egui::Panel::top("column_head").show_separator_line(false).exact_size(height).frame(frame.inner_margin(egui::Margin::symmetric(size::INSET as i8, 0))).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
                let row = grid.row(rect);
                self.mode_tabs(ui, row.label.with_max_x(row.control.right()));
                let asked = tools(self, ui, row);
                hide = place(ui, row.slot, "hide_sidebar", |ui| widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, i18n::s("window-hide-sidebar"))).clicked();
                // As wide as the controls: at most two lines.
                ui.add_space(size::CONTROL_GAP);
                let galley = wrapped(ui, line, row.control.right() - row.label.left(), size::STATE_LINES, p.pencil);
                self.page.show(ui, ui.available_rect_before_wrap(), p.frame, |ui| ui.add(egui::Label::new(galley).selectable(false)));
                asked
            });
            let [top, bottom] = size::COLUMN_AREA_PAD.map(|v| v as i8);
            let margin = egui::Margin { left: size::INSET as i8, right: size::INSET as i8, top, bottom };
            let area = egui::Panel::bottom("column_area").show_separator_line(false).frame(frame.inner_margin(margin)).show(ui, |ui| {
                let given = self.page.show(ui, ui.max_rect(), p.frame, |ui| area(self, ui));
                (ui.min_rect().height(), given)
            });
            // The area takes the height of its content (a plan line grown
            // to two lines, a job's three, the other mode's) on the frame
            // it changes, not on the next: that frame is laid out again.
            let (height, given) = area.inner;
            let content = egui::Id::unique("column_area_content");
            let last = ui.ctx().data(|d| d.get_temp::<f32>(content));
            if last.is_some_and(|h| (h - height).abs() > 0.5) {
                ui.ctx().request_discard("the height of the left column's area changed");
            }
            ui.ctx().data_mut(|d| d.insert_temp(content, height));
            widgets::scroll_in_the_inset(ui);
            let scrolled = self.page.show(ui, ui.available_rect_before_wrap(), p.frame, |ui| egui::ScrollArea::vertical().id_salt(mode.value()).auto_shrink([false, false]).show(ui, |ui| {
                // Blocks and sections follow without gaps.
                ui.spacing_mut().item_spacing.y = 0.0;
                let given = body(self, ui);
                widgets::keys_into_view(ui);
                given
            }));
            LeftColumn { tools: head.inner, area: given, body: scrolled.inner }
        });
        self.sidebar_rect = if self.sidebar_visible { shown.response.rect } else { Rect::NOTHING };
        if hide {
            self.set_sidebar_visible(false);
            ui.ctx().request_repaint();
        }
        shown.inner
    }

    /// How far the left column is open, 0 for its rail.
    pub(crate) fn column_open(&self, ctx: &egui::Context) -> f32 {
        crate::motion::opening(ctx, egui::Id::unique("column_open"), self.sidebar_visible)
    }

    /// The right edge of the left column, one width for both modes, dragged
    /// to set it: called after the body, so its grab wins over the body's
    /// first pixels.
    pub(crate) fn column_edge(&mut self, ui: &mut Ui) {
        let column = self.sidebar_rect;
        if !column.is_positive() {
            return;
        }
        let p = self.palette.clone();
        let grid = SettingsGrid::of(ui.ctx());
        let line = Rect::from_min_max(egui::pos2(column.right() - 1.0, column.top()), column.max);
        let rule = widgets::drag_rule(ui, &p, egui::Id::unique("column_rule"), line);
        self.store.follow_rule("panels/sidebar_width", &mut self.sidebar_width, &rule, |at| (at.x - column.left()).clamp(grid.sidebar_min(), grid.sidebar_max()));
    }
}
