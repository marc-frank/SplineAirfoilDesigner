//! The Mixing view's body (specification 19.25), framed as the Fitting
//! view's: the sheet (its title row with the mix's name, the profile of the
//! mix over its sources, the legend strip, the curvature trace) over the
//! list of the mixes the project holds ([`crate::mix_list`]), past the
//! draggable rule the two views share. Nothing chosen, an invitation to add airfoils takes the
//! sheet's place. The radar chart of the weights and the airfoils mixed
//! stand in the mix column ([`crate::mixing`], [`crate::mix_rows`]).

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui, Vec2};
use spline_airfoil_designer::formatting::number as format_number;

use crate::app::App;
use crate::i18n;
use crate::mixing::Shape;
use crate::radar::{RadarChart, RadarTexts};
use crate::sheet::Regions;
use crate::theme::{size, typeface, Palette};
use crate::widgets;

/// The Add airfoil list: as wide as this, and this many rows in view.
const LIST_WIDTH: f32 = 380.0;
const LIST_ROWS: usize = 12;

/// The measures of a mix and of a fit: the max thickness, where it is, the
/// max camber, where it is, the leading-edge radius.
pub(crate) const HEADS: [&str; 5] = ["mixing-head-thickness", "mixing-head-thickness-at", "mixing-head-camber", "mixing-head-camber-at", "mixing-head-radius"];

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
    /// What it measures ([`HEADS`]), the shares of the chord in percent,
    /// each with its text. A symmetric airfoil has no place of its max
    /// camber.
    pub(crate) fn values(&self) -> [Option<(f64, String)>; HEADS.len()] {
        let share = |v: f64| (100.0 * v, percent(v));
        let (t, c) = (self.thickness, self.camber);
        let [a, b, c, d] = [t.map(|v| v.0), t.map(|v| v.1), c.map(|v| v.0), c.filter(|v| v.0 != 0.0).map(|v| v.1)].map(|v| v.map(share));
        [a, b, c, d, self.radius.map(|r| (r, radius(r)))]
    }

    /// The same in words, a line a measure: "Max thickness 12.0%".
    pub(crate) fn lines(&self) -> Vec<String> {
        HEADS.into_iter().zip(self.values()).filter_map(|(id, value)| Some(format!("{} {}", i18n::s(id), value?.1))).collect()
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
        self.store_draft();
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
            self.explorer.grid.hovered_row = None;
            self.explorer.follow.frame_done(false);
            self.explorer.points_rect = Rect::NOTHING;
            self.explorer.points_have_keys = false;
            self.probe.settle();
            let probed = (self.mix.probe.pinned(), self.mix.probe.hover);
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
            self.mix.probe.settle();
            // A pin keeps its place along the outline also with no trace open.
            if self.mix.probe.pinned().is_some() && regions.trace.is_none() && self.mix.plot.has_data() {
                self.mix.trace.measure(ui, &mut self.mix.plot, &mut self.mix.probe, false, false);
            }
            if !self.mix.plot.has_data() {
                self.mix.probe.pin = None;
            }
            // (No table of points to select a chosen one in.)
            let chosen = self.mix.probe.take_selection().is_some();
            if chosen || probed != (self.mix.probe.pinned(), self.mix.probe.hover) {
                ui.ctx().request_repaint();
            }
            if self.mix.hover_now != self.mix.hovered {
                self.mix.hovered = self.mix.hover_now;
                ui.ctx().request_repaint();
            }
        });
    }

    /// The sheet: the title row, then the profile of the mix over the
    /// legend strip and the trace (a tab where it does not fit), as
    /// Fitting's, or the invitation while nothing is chosen (its Add
    /// airfoil button, which opens the list).
    fn mix_sheet(&mut self, ui: &mut Ui, rect: Rect, regions: &mut Regions) -> Option<egui::Response> {
        let p = self.palette.clone();
        regions.sheet = rect;
        let title = Rect::from_min_size(rect.min, Vec2::new(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        regions.title = title;
        let empty = self.mix.chosen.is_empty() && self.mix.missing.is_empty();
        let (channels, trace_tab) = if empty { (vec![], false) } else { self.trace_channels(rect.height()) };
        let sized = channels.len();
        let channels = self.drawn_channels(channels);
        regions.trace_tab = trace_tab;
        self.mix_title_row(ui, title, trace_tab);
        ui.painter().hline(title.x_range(), title.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let below = Rect::from_min_max(egui::pos2(rect.left(), title.bottom()), rect.max);
        if below.height() < 1.0 {
            self.mix.trace.hide();
            return None;
        }
        if empty {
            self.mix.trace.hide();
            regions.profile = below;
            ui.painter().rect_filled(below, 0.0, p.sheet);
            return Some(self.mix_invitation(ui, below));
        }
        self.plot_mix();
        let active = self.mix_active();
        self.mix.plot.compared_ink = self.mix.hovered.and_then(|i| active.iter().position(|&(k, _)| k == i));
        let facts = crate::trace::TraceFacts { state: crate::trace::State::Fitted, of_mix: true, junctions: self.mix_junctions(), live: self.mix.dragging, ..Default::default() };
        if trace_tab && self.sheet_tab == crate::sheet::TAB_TRACE {
            self.trace_tab(ui, below, facts, regions);
            // The quantity chosen there is the comb's, Fitting's too.
            self.main_plot.take_display(&self.mix.plot);
            return None;
        }
        let strip = size::BAR_HEIGHT.min(below.height());
        let trace_height = crate::trace::height(&channels);
        let profile = Rect::from_min_max(below.min, egui::pos2(below.right(), below.bottom() - strip - trace_height));
        let legend = Rect::from_min_max(egui::pos2(below.left(), profile.bottom()), egui::pos2(below.right(), profile.bottom() + strip));
        regions.profile = profile;
        regions.legend = legend;
        self.mix_profile(ui, profile);
        ui.painter().hline(legend.x_range(), legend.top() + 0.5, egui::Stroke::new(1.0, p.rule));
        self.legend_strip(ui, legend, true);
        if trace_height > 0.0 {
            let trace = Rect::from_min_max(egui::pos2(below.left(), legend.bottom()), below.max);
            self.trace_under(ui, trace, (&channels, sized), facts, rect.height(), regions);
        } else {
            self.mix.trace.hide();
        }
        // The toggles' choices are Fitting's too, and the trace's quantity.
        self.main_plot.take_display(&self.mix.plot);
        None
    }

    /// The title row: the mix's name in Title Bold (what it is made of on
    /// hover), its run and how many airfoils it mixes in pencil, the tabs
    /// Profile and Trace where the trace does not fit (`trace_tab`); at
    /// the right Export (the mix, as File's exports in Mixing).
    fn mix_title_row(&mut self, ui: &mut Ui, rect: Rect, trace_tab: bool) {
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
            ui.min_rect().width()
        });
        let room = (rect.width() - 2.0 * size::INSET - right.inner - size::LABEL_GAP).max(0.0);
        let mut left = row.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(row.max_rect().min, Vec2::new(room, row.max_rect().height()))).layout(Layout::left_to_right(Align::Center)),
        );
        left.spacing_mut().item_spacing.x = size::LABEL_GAP;
        let tabs = [i18n::s("tab-profile"), i18n::s("tab-trace")];
        let room = if trace_tab { (room - widgets::caption_tabs_width(&left, &tabs) - size::LABEL_GAP).max(0.0) } else { room };
        let count = i18n::tf("mixing-title-count", &[("airfoils", self.mix_active().len().into())]);
        let words = match self.mix.entry {
            Some(e) => i18n::tf("mixing-title-run", &[("run", e.run.into()), ("airfoils", count.into())]),
            None if self.mix.chosen.is_empty() => String::new(),
            None => count,
        };
        let title_font = crate::fonts::bold_id(typeface::TITLE);
        let base = egui::FontId::proportional(typeface::BASE);
        let name = self.mix_name();
        // Where the two do not fit, the name alone: the run stands in the
        // list and in the column too.
        let words_width = crate::fonts::layout_width(&left, &words, &base) + size::LABEL_GAP;
        let words = if crate::fonts::layout_width(&left, &name, &title_font).ceil() + words_width <= room { words } else { String::new() };
        let composition = self.mix_composition().join(", ");
        left.scope(|ui| {
            ui.set_max_width(if words.is_empty() { room } else { room - words_width });
            let label = ui.add(egui::Label::new(RichText::new(name).font(title_font).color(p.ink)).truncate());
            if !composition.is_empty() {
                label.on_hover_text(&composition);
            }
        });
        if !words.is_empty() {
            left.add(egui::Label::new(RichText::new(words).color(p.pencil)).truncate());
        }
        if trace_tab {
            let mut tab = usize::from(self.sheet_tab == crate::sheet::TAB_TRACE);
            if widgets::caption_tabs(&mut left, &p, &mut tab, &tabs) {
                self.set_sheet_tab(if tab == 1 { crate::sheet::TAB_TRACE } else { crate::sheet::TAB_PROFILE });
            }
        }
    }

    /// The profile of the mix: the Fitting view's profile, the mix as its
    /// curve and the fits mixed under it, the one lit (its row or spoke
    /// under the pointer, or its own line) in ink. A source line under the
    /// pointer lights its row and its spoke. The curve under the pointer
    /// moves the probe, a click there pins it, as in Fitting.
    fn mix_profile(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let active = self.mix_active();
        if rect.height() < 1.0 {
            return;
        }
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut inside = ui.new_child(egui::UiBuilder::new().id_salt("mix_profile").max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        let crate::mixing::MixState { plot, probe, trace, .. } = &mut self.mix;
        let at = probe.shown().filter(|i| *i < plot.data_len());
        plot.probe = at.map(|i| plot.point_of(i));
        plot.probe_pinned = at.is_some() && at == probe.pinned();
        plot.show(&mut inside, &p, self.zoom_ms, &crate::plots::ProfileFacts::default());
        if let Some(i) = plot.drawn.probe_hover {
            probe.hovered(i);
        }
        if plot.drawn.probe_clicked {
            probe.choose(plot.drawn.probe_hover.map(|i| (i, trace.station_of(i, plot))));
        }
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
        self.mix.dragging = false;
        let id = egui::Id::unique("mix_radar");
        if std::mem::take(&mut self.mix.let_go) {
            RadarChart::let_go(ui.ctx(), id);
        }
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
        let chart = RadarChart { id, names: &names, weights: &mut weights, locked: &locked, highlight, scale: self.mix.scale, texts };
        let r = chart.show(&mut child, &p, rect.size());
        self.mix.chart_rects = Some((r.rect, r.drawn));
        // A drag is one step of the mix's history, from where it started
        // to where it ended, where it is stored; a key on a handle is a
        // step of its own.
        let keyed = r.changed && !r.dragging && !r.drag_stopped;
        if r.drag_started || keyed {
            self.take_name();
            self.mix_quietly();
        }
        if r.changed {
            for (k, m) in active.iter().enumerate() {
                (self.mix.chosen[m.0].weight, self.mix.chosen[m.0].locked) = (weights[k], locked[k]);
            }
        }
        if r.drag_stopped || keyed {
            self.store_changed();
            self.mix_step_taken();
        }
        self.mix.dragging = r.dragging;
        self.mix.gesture.started |= r.drag_started;
        self.mix.gesture.ongoing |= r.dragging;
        self.mix.gesture.ended |= r.drag_stopped;
        if let Some(k) = r.hovered {
            self.mix.hover_now = Some(active[k].0);
        }
        self.mix.lit_spoke = r.hovered.or(highlight);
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
