//! The junction chain of the settings column: the sections in a row, each
//! a line in its side's colour with its number, and between them a chip
//! per junction with the continuity the next fit gives it. A chip opens a
//! popover that sets the junction apart or back to Continuity. The chain
//! always holds one valid entry per junction (design language, The junction
//! chain).
//!
//! Its lines are a diagram of the curve's sections, so like the plots it
//! draws in sky and earth: the colour says which section is which side.

use eframe::egui::{self, FontId, Ui, Vec2};
use spline_airfoil_designer::models::Junction;

use crate::i18n;
use crate::theme::{size, typeface, Line, Palette};
use crate::widgets::{self, Tip};

/// Where a junction sits on the airfoil.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// Not known: no airfoil.
    Unknown,
    /// At the nose.
    Nose,
    /// On the upper or the lower side, at x/c along the chord, as written
    /// ("0.400").
    Upper(String),
    Lower(String),
}

impl Place {
    /// Where it is in words: "the nose", "x 0.400, upper side"; empty
    /// where not known.
    fn words(&self) -> String {
        match self {
            Place::Unknown => String::new(),
            Place::Nose => i18n::t("window-place-nose"),
            Place::Upper(x) => i18n::tf("window-place-upper", &[("x", x.as_str().into())]),
            Place::Lower(x) => i18n::tf("window-place-lower", &[("x", x.as_str().into())]),
        }
    }

    /// Where it is in short, under its chip: "nose", "x 0.400" (the place
    /// without its article and side).
    fn short(&self) -> String {
        match self {
            Place::Unknown => String::new(),
            Place::Nose => i18n::t("window-place-nose-short"),
            Place::Upper(x) | Place::Lower(x) => format!("x {x}"),
        }
    }
}

/// A junction as the chain shows it.
pub struct Joint {
    /// Its continuity as set: its own entry, or Continuity's.
    pub spec: Junction,
    /// It has a continuity of its own, not Continuity's.
    pub overridden: bool,
    /// It sits on a corner of the data and Corners is checked: the next
    /// fit joins it with this (G0, C0) whatever is set for it.
    pub corner: Option<Junction>,
    /// Where it is: at the nose, at x 0.400 on the upper side; not known
    /// without an airfoil.
    pub place: Place,
}

impl Joint {
    /// "Junction at the nose", or "Junction 2" where its place is not known.
    fn title(&self, number: usize) -> String {
        match &self.place {
            Place::Unknown => i18n::tf("window-junction-number", &[("number", number.to_string().into())]),
            place => i18n::tf("window-junction-at", &[("place", place.words().into())]),
        }
    }

    /// The continuity the next fit gives it: the corner's, else as set.
    fn fitted(&self) -> Junction {
        self.corner.unwrap_or(self.spec)
    }

    /// What its chip says on hover.
    fn tip(&self, number: usize) -> String {
        let title = self.title(number);
        let set = i18n::tf(if self.overridden { "window-junction-set-own" } else { "window-junction-set-continuity" }, &[("spec", self.spec.to_string().into())]);
        match &self.corner {
            Some(corner) => i18n::tf("window-junction-tip-corner", &[("title", title.into()), ("corner", corner.to_string().into()), ("set", set.into())]),
            None => i18n::tf("window-junction-tip", &[("title", title.into()), ("set", set.into())]),
        }
    }
}

/// A change the chain asks for: junction `.0` to `.1`, or None back to
/// Continuity.
pub type Edit = (usize, Option<Junction>);

/// The chain across `width` (the control column), the chips 26 tall with
/// a gap each side, and the junctions' places under them in Micro.
/// `editable`: the junctions can be set apart (VarPro LM; not while a fit
/// runs, when `ui` is disabled and an open popover closes). `continuity`
/// is Continuity's own.
pub fn chain(ui: &mut Ui, p: &Palette, width: f32, junctions: &[Joint], editable: bool, continuity: Junction) -> Option<Edit> {
    let height = chain_height();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let live = ui.is_enabled() && editable;
    let middle = rect.top() + size::CONTROL_HEIGHT / 2.0;
    let gap = size::CONTROL_GAP;
    // As many chips as leave each section its least length; past that a
    // last chip, "+4 more", lists the rest. Were every chip its least
    // width, no more than `most` would fit: only those are measured, so a
    // chain of thousands of junctions costs no more than one of a few.
    let least_chip = size::CONTROL_HEIGHT + 2.0 * gap;
    let most = ((rect.width() - size::CHAIN_SECTION_MIN) / (size::CHAIN_SECTION_MIN + least_chip)).floor().max(0.0) as usize;
    let measured = junctions.len().min(most);
    let chips: Vec<f32> = junctions[..measured].iter().map(|j| widgets::chip_width(ui, &j.fitted().to_string())).collect();
    // Of the first k chips with their gaps.
    let taken_by: Vec<f32> = std::iter::once(0.0).chain(chips.iter().scan(0.0, |sum, c| {
        *sum += c + 2.0 * gap;
        Some(*sum)
    })).collect();
    let more_text = |rest: usize| i18n::tf("window-chain-more", &[("count", i18n::count(rest))]);
    let taken = |shown: usize| {
        let rest = junctions.len() - shown;
        taken_by[shown] + if rest > 0 { widgets::chip_width(ui, &more_text(rest)) + gap } else { 0.0 }
    };
    let shown = (0..=measured).rev().find(|&k| (rect.width() - taken(k)) / (k + 1) as f32 >= size::CHAIN_SECTION_MIN).unwrap_or(0);
    let rest = junctions.len() - shown;
    let more_width = if rest > 0 { widgets::chip_width(ui, &more_text(rest)) } else { 0.0 };
    let stretch = ((rect.width() - taken(shown)) / (shown + 1) as f32).max(0.0);
    let micro = FontId::proportional(typeface::MICRO);
    // The section numbers and the junctions' places, laid out in their
    // colour: a galley keeps the colour it was laid out in.
    let quiet = if ui.is_enabled() { p.pencil } else { p.disabled };
    // The numbers of all sections or of none: where one would leave a side
    // of its line shorter than a line, the lines have the room.
    let widest = crate::fonts::layout_width(ui, &(shown + 1).to_string(), &micro);
    let numbered = (stretch - widest) / 2.0 - gap >= size::CHAIN_LINE_MIN;
    let mut edit = None;
    let mut x = rect.left();
    for section in 0..=shown {
        // The section's line, its number in a gap at its middle where
        // there is the room.
        let line = egui::Rect::from_min_max(egui::pos2(x, middle), egui::pos2(x + stretch, middle));
        let color = if live { p.section(section) } else { p.rule };
        let stroke = egui::Stroke::new(Line::Medium.width(), color);
        if numbered {
            let galley = ui.painter().layout_no_wrap((section + 1).to_string(), micro.clone(), quiet);
            let hole = galley.size().x + 2.0 * gap;
            let centre = line.center().x;
            ui.painter().hline(line.left()..=centre - hole / 2.0, middle, stroke);
            ui.painter().hline(centre + hole / 2.0..=line.right(), middle, stroke);
            let at = egui::pos2(centre - galley.size().x / 2.0, middle - galley.size().y / 2.0);
            ui.painter().galley(at, galley, quiet);
        } else {
            ui.painter().hline(line.x_range(), middle, stroke);
        }
        x += stretch + gap;
        if section == shown {
            break;
        }
        let j = &junctions[section];
        let chip = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(chips[section], size::CONTROL_HEIGHT));
        let title = j.title(section + 1);
        let look = widgets::ChipLook { overridden: j.overridden, derived: j.corner.is_some() };
        let id = ui.make_persistent_id(("junction", section));
        let response = ui.add_enabled_ui(live, |ui| widgets::chip(ui, p, chip, id, &j.fitted().to_string(), look, &title, &j.tip(section + 1))).inner;
        if j.place != Place::Unknown {
            // "nose", "x 0.400": the place without its article and side.
            let short = j.place.short();
            let galley = ui.painter().layout_no_wrap(short, micro.clone(), quiet);
            // Only where it has the room of its chip and the lines beside it.
            if galley.size().x <= chips[section] + stretch {
                let at = egui::pos2(chip.center().x - galley.size().x / 2.0, chip.bottom() + size::CHAIN_PLACE_GAP);
                ui.painter().galley(at, galley, quiet);
            }
        }
        popover(ui, live, &response, |ui| edit = editor(ui, p, section, j, continuity));
        x += chips[section] + gap;
    }
    if rest > 0 {
        let chip = egui::Rect::from_min_size(egui::pos2(rect.right() - more_width, rect.top()), Vec2::new(more_width, size::CONTROL_HEIGHT));
        let text = more_text(rest);
        let look = widgets::ChipLook { overridden: junctions[shown..].iter().any(|j| j.overridden), derived: false };
        let id = ui.make_persistent_id("junctions_more");
        let (name, tip) = (i18n::s("window-chain-more-name"), i18n::s("window-chain-more-tip"));
        let response = ui.add_enabled_ui(live, |ui| widgets::chip(ui, p, chip, id, &text, look, name, tip)).inner;
        popover(ui, live, &response, |ui| {
            // However many there are, the popover stays within the window.
            let room = ui.ctx().content_rect().height() * 0.6;
            egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                for (k, j) in junctions.iter().enumerate().skip(shown) {
                    if k > shown {
                        ui.add_space(size::INSET);
                    }
                    if let Some(e) = editor(ui, p, k, j, continuity) {
                        edit = Some(e);
                    }
                }
                crate::widgets::keys_into_view(ui);
            });
        });
    }
    edit
}

/// The chain's height: its chips and the places under them.
pub fn chain_height() -> f32 {
    size::CONTROL_HEIGHT + size::CHAIN_PLACE_GAP + typeface::MICRO_LINE
}

/// The popover a chip opens below itself, level 1; it stays open while a
/// continuity is chosen in it, and a click outside or Esc closes it. Not
/// `live` (a fit runs), it closes: nothing in the settings column is
/// edited while a fit runs.
fn popover(ui: &mut Ui, live: bool, chip: &egui::Response, content: impl FnOnce(&mut Ui)) {
    if !live {
        egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(chip));
        return;
    }
    let frame = widgets::popover_frame(ui.style(), size::INSET);
    egui::Popup::from_toggle_button_response(chip).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        content(ui);
    });
}

/// The popover's content for junction `k`: its title, the continuity
/// matrix and "Same as Continuity"; on a corner, a note that Corners joins
/// it with G0 meanwhile.
fn editor(ui: &mut Ui, p: &Palette, k: usize, j: &Joint, continuity: Junction) -> Option<Edit> {
    let mut edit = None;
    let title = j.title(k + 1);
    widgets::caption(ui, p, &title);
    let chosen = (j.spec.order, j.spec.geometric);
    let tip = |order: usize, geometric: bool| crate::sidebar::continuity_tip(order, geometric);
    let width = 4.0 * (size::CONTROL_HEIGHT + 2.0 * size::LABEL_GAP);
    let matrix = ui.make_persistent_id(("junction_matrix", k));
    let picked = widgets::named_by(ui, &title, |ui| widgets::continuity_matrix(ui, p, matrix, chosen, [true, true], width, &tip));
    if let Some((order, geometric)) = picked {
        edit = Some((k, Some(Junction { order, geometric })));
    }
    let same = i18n::tf("window-same-as-continuity", &[("continuity", continuity.to_string().into())]);
    let same = widgets::push_button(ui, p, j.overridden, &same).tip(crate::i18n::s("chain-same-as-continuity-tip"));
    if same.clicked() {
        edit = Some((k, None));
        // Pressed, it is no longer available and could not keep the keys.
        if same.has_focus() {
            ui.memory_mut(|m| m.request_focus(widgets::matrix_focus(matrix)));
        }
    }
    if let Some(corner) = &j.corner {
        let note = crate::i18n::tf("chain-corner-override-tip", &[("corner", corner.to_string().into())]);
        let galley = ui.painter().layout(note, FontId::proportional(typeface::MICRO), p.pencil, width);
        ui.add(egui::Label::new(galley).selectable(false));
    }
    edit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn junction(place: Place, corner: Option<Junction>) -> Joint {
        Joint { spec: Junction::G2, overridden: false, corner, place }
    }

    /// A junction's title and tip say where it is, in English and in
    /// German, and its short place is the same in both but for the nose.
    #[test]
    fn a_junction_says_where_it_is() {
        let upper = junction(Place::Upper("0.400".into()), None);
        assert_eq!(upper.title(2), "Junction at x 0.400, upper side");
        assert_eq!(junction(Place::Unknown, None).title(2), "Junction 2");
        assert_eq!(junction(Place::Nose, Some(Junction::G0)).tip(1), "Junction at the nose: G0, on a corner of the data (Corners).\nWithout Corners: G2, as Continuity");
        assert_eq!(Place::Nose.short(), "nose");
        let _de = i18n::ThreadLocale::new(i18n::Locale::De);
        assert_eq!(upper.title(2), "Übergang bei x 0.400, Oberseite");
        assert_eq!(junction(Place::Unknown, None).title(2), "Übergang 2");
        assert_eq!(junction(Place::Nose, Some(Junction::G0)).tip(1), "Übergang an der Nase: G0, auf einer Ecke der Daten („Ecken“).\nOhne „Ecken“: G2, wie „Stetigkeit“");
        assert_eq!(Place::Nose.short(), "Nase");
        assert_eq!(Place::Lower("0.250".into()).short(), "x 0.250");
        assert_eq!([1, 2].map(|rest| i18n::tf("window-chain-more", &[("count", i18n::count(rest))])), ["+1 weiterer", "+2 weitere"]);
    }
}
