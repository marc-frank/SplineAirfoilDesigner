//! The junction chain of the settings column: the sections in a row, each
//! a line in its side's colour with its number, and between them a chip
//! per junction with the continuity the next fit gives it. A chip opens a
//! popover that sets the junction apart or back to Continuity. The chain
//! always holds one valid entry per junction (Logbook, section 7.1).
//!
//! Its lines are a diagram of the curve's sections, so like the plots it
//! draws in sky and earth: the colour says which section is which side.

use eframe::egui::{self, FontId, Ui, Vec2};

use crate::theme::{size, typeface, Line, Palette};
use crate::widgets;

/// A junction as the chain shows it.
pub struct Junction {
    /// The continuity the next fit gives it: "G3".
    pub spec: String,
    /// It has a continuity of its own, not Continuity's.
    pub overridden: bool,
    /// Where it is: "the nose", "x 0.400, upper side"; empty without an
    /// airfoil.
    pub place: String,
}

impl Junction {
    /// "Junction at the nose", or "Junction 2" where its place is not known.
    fn title(&self, number: usize) -> String {
        if self.place.is_empty() {
            format!("Junction {number}")
        } else {
            format!("Junction at {}", self.place)
        }
    }
}

/// A change the chain asks for: junction `.0` to `.1`, or None back to
/// Continuity.
pub type Edit = (usize, Option<String>);

/// The chain across `width` (the control column), the chips 26 tall with
/// a gap each side, and the junctions' places under them in Micro. `editable`: the junctions
/// can be set apart (VarPro LM; not while a fit runs, when `ui` is
/// disabled). `continuity` is Continuity's entry ("G3").
pub fn chain(ui: &mut Ui, p: &Palette, width: f32, junctions: &[Junction], editable: bool, continuity: &str) -> Option<Edit> {
    let height = chain_height();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let live = ui.is_enabled() && editable;
    let middle = rect.top() + size::CONTROL_HEIGHT / 2.0;
    let chips: Vec<f32> = junctions.iter().map(|j| widgets::chip_width(ui, &j.spec)).collect();
    // As many chips as leave each section its least length; past that a
    // last chip, "+4 more", lists the rest.
    let more_text = |rest: usize| format!("+{rest} more");
    let gap = size::CONTROL_GAP;
    let fits = |shown: usize| {
        let rest = junctions.len() - shown;
        let chips_width: f32 = chips[..shown].iter().map(|c| c + 2.0 * gap).sum::<f32>() + if rest > 0 { widgets::chip_width(ui, &more_text(rest)) + gap } else { 0.0 };
        let sections = shown + 1;
        (rect.width() - chips_width) / sections as f32 >= size::CHAIN_SECTION_MIN
    };
    let shown = (0..=junctions.len()).rev().find(|&k| fits(k)).unwrap_or(0);
    let rest = junctions.len() - shown;
    let more_width = if rest > 0 { widgets::chip_width(ui, &more_text(rest)) } else { 0.0 };
    let taken = chips[..shown].iter().map(|c| c + 2.0 * gap).sum::<f32>() + if rest > 0 { more_width + gap } else { 0.0 };
    let stretch = ((rect.width() - taken) / (shown + 1) as f32).max(0.0);
    let micro = FontId::proportional(typeface::MICRO);
    let mut edit = None;
    let mut x = rect.left();
    for section in 0..=shown {
        // The section's line, its number in a gap at its middle.
        let line = egui::Rect::from_min_max(egui::pos2(x, middle), egui::pos2(x + stretch, middle));
        let color = if live { p.section(section) } else { p.rule };
        let number = (section + 1).to_string();
        let galley = ui.painter().layout_no_wrap(number, micro.clone(), p.pencil);
        let hole = galley.size().x + 2.0 * gap;
        let centre = line.center().x;
        let stroke = egui::Stroke::new(Line::Medium.width(), color);
        for (from, to) in [(line.left(), centre - hole / 2.0), (centre + hole / 2.0, line.right())] {
            if to > from {
                ui.painter().hline(from..=to, middle, stroke);
            }
        }
        let at = egui::pos2(centre - galley.size().x / 2.0, middle - galley.size().y / 2.0);
        ui.painter().galley(at, galley, if ui.is_enabled() { p.pencil } else { p.disabled });
        x += stretch + gap;
        if section == shown {
            break;
        }
        let j = &junctions[section];
        let chip = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(chips[section], size::CONTROL_HEIGHT));
        let title = j.title(section + 1);
        let tip = if j.overridden { format!("{title}: {}, set apart from Continuity", j.spec) } else { format!("{title}: {}, as Continuity", j.spec) };
        let response = ui.add_enabled_ui(live, |ui| widgets::chip(ui, p, chip, ui.make_persistent_id(("junction", section)), &j.spec, j.overridden, &title, &tip)).inner;
        if !j.place.is_empty() {
            // "nose", "x 0.400": the place without its article and side.
            let short = j.place.trim_start_matches("the ").split(',').next().unwrap_or_default().to_string();
            let galley = ui.painter().layout_no_wrap(short, micro.clone(), p.pencil);
            // Only where it has the room of its chip and the lines beside it.
            if galley.size().x <= chips[section] + stretch {
                let at = egui::pos2(chip.center().x - galley.size().x / 2.0, chip.bottom() + PLACE_GAP);
                ui.painter().galley(at, galley, if ui.is_enabled() { p.pencil } else { p.disabled });
            }
        }
        popover(ui, p, &response, |ui| edit = editor(ui, p, section, j, continuity));
        x += chips[section] + gap;
    }
    if rest > 0 {
        let chip = egui::Rect::from_min_size(egui::pos2(rect.right() - more_width, rect.top()), Vec2::new(more_width, size::CONTROL_HEIGHT));
        let text = more_text(rest);
        let overridden = junctions[shown..].iter().any(|j| j.overridden);
        let response = ui
            .add_enabled_ui(live, |ui| widgets::chip(ui, p, chip, ui.make_persistent_id("junctions_more"), &text, overridden, "More junctions", "The other junctions"))
            .inner;
        popover(ui, p, &response, |ui| {
            for (k, j) in junctions.iter().enumerate().skip(shown) {
                if k > shown {
                    ui.add_space(size::INSET);
                }
                if let Some(e) = editor(ui, p, k, j, continuity) {
                    edit = Some(e);
                }
            }
        });
    }
    edit
}

/// The chain's height: its chips and the places under them.
pub fn chain_height() -> f32 {
    size::CONTROL_HEIGHT + PLACE_GAP + typeface::MICRO_LINE
}

/// Between a chip and the place under it.
const PLACE_GAP: f32 = 2.0;

/// The popover a chip opens below itself, level 1; a click outside or
/// Esc closes it.
fn popover(ui: &mut Ui, _p: &Palette, chip: &egui::Response, content: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(size::INSET as i8));
    egui::Popup::from_toggle_button_response(chip).frame(frame).show(|ui| {
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        content(ui);
    });
}

/// The popover's content for junction `k`: its title, the continuity
/// matrix and "Same as Continuity".
fn editor(ui: &mut Ui, p: &Palette, k: usize, j: &Junction, continuity: &str) -> Option<Edit> {
    let mut edit = None;
    widgets::caption(ui, p, &j.title(k + 1));
    let chosen = parse(&j.spec);
    let tip = |order: usize, geometric: bool| crate::sidebar::continuity_tip(order, geometric);
    let width = 4.0 * (size::CONTROL_HEIGHT + 2.0 * size::LABEL_GAP);
    if let Some((order, geometric)) = widgets::continuity_matrix(ui, p, ui.make_persistent_id(("junction_matrix", k)), chosen, [true, true], width, &tip) {
        edit = Some((k, Some(format!("{}{order}", if geometric { 'G' } else { 'C' }))));
    }
    let same = format!("Same as Continuity ({continuity})");
    if widgets::push_button(ui, p, j.overridden, &same).on_hover_text("Join it as Continuity joins every junction").clicked() {
        edit = Some((k, None));
    }
    if edit.is_some() {
        egui::Popup::close_all(ui.ctx());
    }
    edit
}

/// The order and kind of an entry: "G3" is (3, geometric).
fn parse(spec: &str) -> (usize, bool) {
    let b = spec.as_bytes();
    let order = b.get(1).map_or(0, |d| d.saturating_sub(b'0') as usize).min(3);
    (order, b.first() == Some(&b'G'))
}
