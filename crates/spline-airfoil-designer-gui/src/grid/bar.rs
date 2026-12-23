//! The bar over a table: its name, the filter with its tokens, the count,
//! the view, the icons of what there is to do with its rows, and the
//! chevron that hides it. One bar for the log and the list of the mixes.

use eframe::egui::{self, Align, FontId, Layout, RichText, Sense, Ui};

use super::{tokens_kept, Grid, RowKey};
use crate::i18n;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// What a table's bar shows.
pub(crate) struct Bar<'a> {
    /// The table's name, and what it says on hover.
    pub name: String,
    pub name_tip: Option<String>,
    pub count: Count,
    /// The filters as their tokens say them ([`Grid::tokens`]).
    pub tokens: &'a std::collections::BTreeMap<usize, String>,
    /// The views, numbered from 0, each with its name and its tooltip, and
    /// the one that is on.
    pub views: &'a [(usize, &'static str, &'static str)],
    pub view: usize,
    /// The views as a dropdown: its id, its name and its tooltip.
    pub dropdown: (&'static str, &'static str, &'static str),
    /// How many icons there are beside the chevron, and the chevron's
    /// tooltip.
    pub icons: usize,
    pub hide: &'static str,
}

/// How many rows a table has: in its bar, and in sentences on hover.
#[derive(Default)]
pub(crate) struct Count {
    /// None is shown where it is empty.
    pub text: String,
    pub tip: String,
    /// The rows that need attention, where some do: how many in words, a
    /// button that goes to the next, and the sentence on hover.
    pub attention: Option<(String, String)>,
    pub selected: usize,
}

/// What was asked for in a table's bar.
#[derive(Default)]
pub(crate) struct BarAsked {
    pub view: Option<usize>,
    /// The filters changed.
    pub filtered: bool,
    /// The next row that needs attention.
    pub next_attention: bool,
    /// The table is to be hidden.
    pub hide: bool,
}

/// Draws the bar of the table `grid` gives of `app`, its icons drawn by
/// `icons` from the right. As it narrows, the name gives way first, then
/// the view's segments become a dropdown, then the count shortens and goes
/// (the segments back where they fit without it), and the tokens fold into
/// one, so the filter keeps [`size::FILTER_MIN`].
pub(crate) fn bar<A, R: RowKey>(app: &mut A, grid: fn(&mut A) -> &mut Grid<R>, ui: &mut Ui, p: &Palette, bar: Bar, icons: impl FnOnce(&mut A, &mut Ui)) -> BarAsked {
    let base = FontId::proportional(typeface::BASE);
    let name_font = crate::fonts::bold_id(typeface::BASE);
    let measure = |ui: &Ui, s: &str, f: &FontId| crate::fonts::layout_width(ui, s, f);
    let Count { text, mut tip, attention, selected } = bar.count;
    // Each after a comma, as the count goes on, and a sentence on hover.
    let mut and = |(words, sentence): (String, String)| {
        tip += &format!(" {sentence}");
        format!(", {words}")
    };
    let attention = attention.map(&mut and);
    let selected = (selected >= 2).then(|| and(["runlog-count-selected", "runlog-count-tip-selected"].map(|id| i18n::tf(id, &[("count", i18n::count(selected))])).into()));
    let tokens = grid(app).tokens(bar.tokens);
    // What each part takes.
    let gap = size::LABEL_GAP;
    let icons_width = (bar.icons + 1) as f32 * size::CONTROL_HEIGHT + bar.icons.saturating_sub(1) as f32 * size::CONTROL_GAP + gap;
    let labels: Vec<&str> = bar.views.iter().map(|v| v.1).collect();
    let segments = widgets::segmented_by_labels_width(ui, &labels);
    let dropdown = widgets::combo_width(ui, &labels);
    let count_short = measure(ui, &text, &base);
    let count_full = count_short + [&attention, &selected].into_iter().flatten().map(|t| measure(ui, t, &base)).sum::<f32>();
    // The name stands at the sheet's inset, as every text; a field, without
    // it, where the last icon stands from the other side.
    let name_inset = size::INSET - size::LABEL_GAP;
    let name_width = name_inset + measure(ui, &bar.name, &name_font) + gap;
    let row = ui.available_width();
    let field_room = |name: bool, view: f32, count: f32| {
        row - if name { name_width } else { 0.0 } - (size::CONTROL_HEIGHT + size::CONTROL_GAP) - gap - count - if count > 0.0 { gap } else { 0.0 } - view - gap - icons_width
    };
    let all_tokens: f32 = tokens.iter().map(|t| widgets::token_width(ui, t.text(), true) + size::CONTROL_GAP).sum();
    // The name, the view as segments, and how much of the count.
    let ways = [(true, true, 2), (false, true, 2), (false, false, 2), (false, false, 1), (false, true, 0), (false, false, 0)];
    let room = |(name, whole, count): (bool, bool, usize)| field_room(name, if whole { segments } else { dropdown }, [0.0, count_short, count_full][count]) - size::FILTER_MIN;
    let way = ways.into_iter().find(|&w| room(w) >= all_tokens).unwrap_or((false, false, 0));
    let (show_name, whole, count) = way;
    // Tokens that do not fit fold, the earliest first, into one.
    let folded = tokens.len() - tokens_kept(ui, &tokens, room(way));
    let mut asked = BarAsked::default();
    ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
    if show_name {
        ui.add_space(name_inset);
        widgets::cut_label(ui, RichText::new(bar.name).font(name_font).color(p.ink), &bar.name_tip.unwrap_or_default());
        ui.add_space(gap - size::CONTROL_GAP);
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        // The table's own chevron, apart from the actions on its rows.
        asked.hide = widgets::flat_icon_button(ui, p, Glyph::ChevronDown, bar.hide).clicked();
        ui.add_space(gap - size::CONTROL_GAP);
        icons(app, ui);
        ui.add_space(gap - size::CONTROL_GAP);
        let mut view = bar.view;
        let chose = if whole {
            widgets::segmented_by_labels(ui, p, &mut view, bar.views)
        } else {
            let (id, name, tip) = bar.dropdown;
            widgets::named_combo(ui, p, id, name, &mut view, &labels, 0.0, tip)
        };
        asked.view = chose.then_some(view);
        if count > 0 && !text.is_empty() {
            ui.add_space(gap - size::CONTROL_GAP);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if count == 2 {
                    if let Some(text) = &selected {
                        ui.label(RichText::new(text).color(p.pencil)).on_hover_text(&tip);
                    }
                    // What needs attention: a text button that goes to the
                    // next such run, as F8 does. With the keys it
                    // shows the focus border round its words, the comma
                    // before it left out.
                    if let Some(text) = &attention {
                        let words = text.trim_start_matches(", ");
                        let space = measure(ui, ", x", &base) - measure(ui, ",x", &base);
                        let galley = ui.painter().layout_no_wrap(words.to_string(), base, p.alert);
                        // The room after the words reaches into the gap
                        // before the view's choice (a point where the
                        // selected count follows); the space before them
                        // is the room on their left.
                        let room = if selected.is_some() { crate::theme::Line::Thin.width() } else { size::CONTROL_GAP };
                        ui.add_space(-room);
                        let (rect, clause) = ui.allocate_exact_size(egui::vec2(space + galley.size().x + room, size::CONTROL_HEIGHT), Sense::click());
                        ui.painter().galley(egui::pos2(rect.right() - room - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, p.alert);
                        if clause.has_focus() {
                            ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius(), p.sheet));
                        }
                        clause.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
                        asked.next_attention = clause.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&tip).clicked();
                        ui.label(RichText::new(",").color(p.alert)).on_hover_text(&tip);
                    }
                }
                ui.label(RichText::new(&text).color(p.pencil)).on_hover_text(&tip);
            });
        }
        ui.add_space(gap - size::CONTROL_GAP);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            asked.filtered = grid(app).filter_tokens(ui, p, &tokens, folded);
            asked.filtered |= grid(app).filter_field(ui, p);
        });
    });
    asked
}
