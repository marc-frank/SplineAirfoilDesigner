//! The list of the mixes the project holds (specification 19.25, "The
//! mixes"), under the Mixing view's sheet as the log is in Fitting and with
//! the log's table ([`crate::grid`]): its columns sort, filter, move and
//! hide, its rows are selected, copied and walked with the keys. A row a
//! mix: its number, its name after its profile, its max thickness and
//! camber with where they are, its nose radius and what it is mixed of;
//! over them the draft while the sheet shows one.
//!
//! A click on a row, or a move to it, opens its mix on the sheet. The bar
//! over the list starts another mix, deletes the selected and copies them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::Duration;

use eframe::egui::{self, Align, FontId, Key, Layout, Rect, RichText, Ui, Vec2};
use spline_airfoil_designer::formatting::{decimal_point, number as format_number};
use spline_airfoil_designer::project::{AirfoilKey, MixSource, Run};

use crate::app::{App, MenuLayout};
use crate::grid::{english_cells, row_popup, tokens_kept, Cells, Draw, List, Look, Move, RunInset, Spec, Texts, Values, FILTER_MIN};
use crate::i18n;
use crate::mix_sheet::HEADS;
use crate::mixing::Shape;
use crate::profiles::Outline;
use crate::runs::{Cell, Filters, AIRFOIL_COLUMN, RUN_COLUMN};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// How long a frame measures mixes at most (one at least): the others'
/// values come in over the next frames.
const MEASURING: Duration = Duration::from_millis(8);

/// A row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MixRow {
    /// The mix on the sheet, which the project does not hold yet.
    Draft,
    /// The mix the project holds as this run.
    Stored(u32),
}

impl MixRow {
    /// Its run.
    fn number(self) -> Option<u32> {
        match self {
            MixRow::Draft => None,
            MixRow::Stored(number) => Some(number),
        }
    }
}

/// The columns after the run and the mix: its measures ([`HEADS`]), then
/// the airfoils it is mixed of.
const MEASURES: usize = 2;
pub(crate) const THICKNESS_COLUMN: usize = MEASURES;
pub(crate) const MADE_COLUMN: usize = MEASURES + HEADS.len();
/// Their names in the kept settings.
const KEYS: [&str; MADE_COLUMN + 1] =
    ["Run", "Mix", "Max thickness", "Thickness position", "Max camber", "Camber position", "Leading-edge radius", "Airfoils"];

fn label(column: usize) -> &'static str {
    i18n::s(match column {
        RUN_COLUMN => "mixing-head-number",
        AIRFOIL_COLUMN => "mixing-head-mix",
        MADE_COLUMN => "mixing-airfoils",
        measure => HEADS[measure - MEASURES],
    })
}

/// The table of the mixes; the newest first until it is sorted otherwise.
pub(crate) static MIXES: Spec = Spec {
    id: "mixes",
    store: "mixes",
    columns: KEYS.len(),
    key: |c| KEYS[c],
    label,
    help: |c| if c == RUN_COLUMN { i18n::s("mixing-head-number-tip") } else { "" },
    order: || (0..KEYS.len()).collect(),
    sort: (RUN_COLUMN, false),
    name_max: 240.0,
    compared: THICKNESS_COLUMN,
    plotted: false,
    texts: Texts {
        filter_hint: "mixing-filter-hint",
        filter_tip: "mixing-filter-tip",
        invert_tip: "mixing-invert-tip",
        not_tip: "mixing-token-not-tip",
        comparison_tip: "mixing-token-comparison-tip",
        unused: "mixing-none",
        unused_tip: "mixing-none-tip",
        reset_tip: "mixing-reset-columns-tip",
    },
};

/// What the list is made from.
#[derive(PartialEq)]
struct ListKey {
    stamp: u64,
    /// The draft's name, and what it is mixed of so far.
    draft: Option<(String, String)>,
    filters: Filters,
    sort: (usize, bool),
    written: Written,
}

/// How the cells are written: the decimal point and the language.
type Written = (char, i18n::Locale);

/// The list as made, kept until what it is made from changes.
pub(crate) struct MixList {
    key: ListKey,
    list: List<MixRow>,
    /// The mixes the filters leave, and those of the project.
    shown: usize,
    total: usize,
    /// Mixes are not measured yet.
    waiting: bool,
}

impl std::ops::Deref for MixList {
    type Target = List<MixRow>;

    fn deref(&self) -> &List<MixRow> {
        &self.list
    }
}

/// A stored mix's cells, and what they were made of.
struct Made {
    run: Weak<Run>,
    name: String,
    airfoil: AirfoilKey,
    measured: bool,
    cells: Cells,
    /// What the filter matches of it where that is more
    /// ([`crate::grid::filtered_cells`]).
    english: Option<Cells>,
}

impl Made {
    fn filtered(&self) -> &Cells {
        self.english.as_ref().unwrap_or(&self.cells)
    }
}

/// The stored mixes' cells, by run: made once, so a filter typed or a sort
/// only matches and orders them.
#[derive(Default)]
pub(crate) struct MixCells {
    written: Option<Written>,
    rows: HashMap<u32, Made>,
}

/// The cells of a mix: blank where it is not measured yet (`shape`), not
/// there where it has no such measure (an airfoil without camber has no
/// place of it).
fn cells_of(run: (Cell, String), name: &str, shape: Option<&Shape>, made: &str) -> Vec<(Cell, String)> {
    let text = |t: &str| (Cell::Text(t.to_string()), t.to_string());
    let mut cells = vec![run, text(name)];
    match shape {
        None => cells.extend(HEADS.map(|_| (Cell::Blank, String::new()))),
        Some(s) => cells.extend(s.values().map(|v| v.map_or((Cell::Empty, String::new()), |(v, t)| (Cell::Float(v), t)))),
    }
    cells.push(text(made));
    cells
}

/// What a mix is made of: "naca2412 0.60, naca0012 0.40".
fn composition(sources: &[MixSource]) -> String {
    let part = |s: &MixSource| i18n::tf("mixing-composition-part", &[("name", s.name.as_str().into()), ("weight", format_number(s.weight, ".2f").into())]);
    sources.iter().map(part).collect::<Vec<_>>().join(", ")
}

/// What the list is asked to do with its mixes.
enum Asked {
    Open(MixRow),
    Duplicate(u32),
    Show(u32),
    Copy(BTreeSet<MixRow>),
    Delete(Vec<MixRow>),
}

/// What the rows look like beside their cells: a stored mix has its
/// airfoil's profile.
struct MixLook<'a> {
    order: &'a [MixRow],
    projects: &'a crate::explorer::Projects,
    outlines: &'a mut crate::profiles::Profiles,
}

impl Look<MixRow> for MixLook<'_> {
    fn profile(&mut self, i: usize) -> Option<Outline> {
        let run = self.projects.run_arc(self.order[i].number()?)?;
        self.projects.airfoil_arc(run.airfoil).map(|a| self.outlines.of(a))
    }
}

impl App {
    /// The row of the mix on the sheet.
    fn mix_row_shown(&self) -> MixRow {
        self.mix.entry.map_or(MixRow::Draft, |e| MixRow::Stored(e.run))
    }

    /// The list: the draft while there is one, then the mixes the filters
    /// leave, as sorted. Mixes not measured yet are, while the frame has
    /// time `left` for it.
    fn mix_list(&mut self, mut left: Duration) -> Rc<MixList> {
        let draft = self.mix.entry.is_none().then(|| {
            let made = if self.mix.chosen.is_empty() { i18n::t("mixing-state-empty") } else { self.mix_composition() };
            (self.mix_name(), made)
        });
        let written = (decimal_point(), i18n::active());
        let grid = &self.mix.grid;
        let key = ListKey { stamp: self.projects.stamp, draft, filters: grid.filters.clone(), sort: grid.sort, written };
        if let Some(list) = self.mix.list.as_ref().filter(|l| l.key == key && (!l.waiting || left.is_zero())) {
            return list.clone();
        }
        if self.mix.cells.written.replace(written) != Some(written) {
            self.mix.cells.rows.clear();
        }
        let stored = self.stored_mixes();
        let mut waiting = false;
        for (number, name) in &stored {
            let Some(run) = self.projects.run_arc(*number).cloned() else { continue };
            let kept = self.mix.cells.rows.get(number).filter(|m| m.run.as_ptr() == Arc::as_ptr(&run) && m.name == *name);
            if kept.is_some_and(|m| m.measured) {
                continue;
            }
            let (kept, shape) = (kept.is_some(), self.run_shape(&run, &mut left));
            waiting |= shape.is_none();
            if kept && shape.is_none() {
                continue;
            }
            let of = || (Cell::Int(i64::from(*number)), number.to_string());
            let make = || cells_of(of(), name, shape.as_ref(), &composition(run.mix.as_deref().unwrap_or_default()));
            let cells = Rc::new(make());
            let english = english_cells(&cells, || Some(make()));
            let made = Made { run: Arc::downgrade(&run), name: name.clone(), airfoil: run.airfoil, measured: shape.is_some(), cells, english };
            self.mix.cells.rows.insert(*number, made);
        }
        let numbers: BTreeSet<u32> = stored.iter().map(|m| m.0).collect();
        let mix = &mut self.mix;
        mix.cells.rows.retain(|n, _| numbers.contains(n));
        let made = || stored.iter().filter_map(|(n, _)| Some((*n, mix.cells.rows.get(n)?)));
        // Every text of each filtered column, for its token.
        let mut values: BTreeMap<usize, BTreeSet<String>> = mix.grid.filters.excluded.keys().map(|c| (*c, BTreeSet::new())).collect();
        for (c, all) in &mut values {
            all.extend(made().map(|(_, m)| m.cells[*c].1.clone()));
        }
        let matcher = mix.grid.matcher(None);
        let mut rows: Vec<(MixRow, Cells)> = made().filter(|(_, m)| matcher.shows(m.filtered())).map(|(n, m)| (MixRow::Stored(n), m.cells.clone())).collect();
        mix.grid.sort_rows(&mut rows, |row| &row.1);
        let shown = rows.len();
        // The draft stays over them: it is what the sheet shows.
        if let Some((name, made)) = &key.draft {
            let run = i18n::t("mixing-draft");
            rows.insert(0, (MixRow::Draft, Rc::new(cells_of((Cell::Text(run.clone()), run), name, None, made))));
        }
        let drafted = key.draft.is_some();
        let list = List::new(&MIXES, rows, mix.grid.column_tokens(&values), |row| *row != MixRow::Draft);
        let list = Rc::new(MixList { key, list, shown, total: stored.len(), waiting });
        mix.list = Some(list.clone());
        // Mixes that are gone are selected no more.
        let some = !mix.selected.is_empty();
        mix.selected.retain(|row| row.number().map_or(drafted, |n| numbers.contains(&n)));
        if some && mix.selected.is_empty() {
            mix.selected.extend(mix.row_shown);
        }
        list
    }

    /// The list ([`Self::mix_list`]), its selection following the sheet:
    /// another mix there is selected alone and brought into view; filters
    /// that hide it are cleared.
    fn listed_mixes(&mut self, left: Duration) -> Rc<MixList> {
        let shown = self.mix_row_shown();
        let another = self.mix.row_shown.replace(shown) != Some(shown);
        let mut list = self.mix_list(left);
        if another {
            if !list.places.contains_key(&shown) && self.mix.grid.filters.is_set() {
                self.mix.grid.filters.clear();
                list = self.mix_list(Duration::ZERO);
            }
            self.mix.selected = BTreeSet::from([shown]);
            (self.mix.grid.current, self.mix.grid.anchor) = (Some(shown), Some(shown));
            self.mix.grid.reveal = true;
        }
        list
    }

    /// The selected mixes the list shows, in its order: what the bar's
    /// actions, the Edit menu's and Delete are for.
    pub(crate) fn picked_mixes(&mut self) -> Vec<MixRow> {
        let list = self.listed_mixes(Duration::ZERO);
        list.order.iter().copied().filter(|row| self.mix.selected.contains(row)).collect()
    }

    /// The stored mix that takes the place of the one on the sheet where
    /// the mixes `gone` go and it with them: the next under it in the list,
    /// or the next over it; where the filters hide them all, the newest.
    pub(crate) fn mix_after(&mut self, gone: &[u32]) -> Option<u32> {
        let shown = self.mix_row_shown();
        let list = self.mix_list(Duration::ZERO);
        let stays = |row: &MixRow| row.number().filter(|n| !gone.contains(n));
        let listed = list.places.get(&shown).and_then(|&at| {
            let (over, under) = list.order.split_at(at);
            under.iter().skip(1).find_map(stays).or_else(|| over.iter().rev().find_map(stays))
        });
        listed.or_else(|| self.stored_mixes().into_iter().map(|m| m.0).find(|n| !gone.contains(n)))
    }

    /// Why the mixes `rows` cannot be deleted now: none, an empty draft
    /// with no mix to open in its place, or an airfoil being fitted.
    pub(crate) fn delete_mixes_why_not(&self, rows: &[MixRow]) -> Option<String> {
        if rows.is_empty() {
            return Some(i18n::t("mixing-select-mixes-first"));
        }
        if rows == [MixRow::Draft] && self.mix_is_empty() && self.stored_mixes().is_empty() {
            return Some(i18n::t("mixing-delete-none"));
        }
        rows.iter().filter_map(|row| row.number()).find_map(|n| self.delete_mix_why_not(n))
    }

    /// Deletes the mixes `rows`, the draft let go with them.
    pub(crate) fn delete_mix_rows(&mut self, rows: &[MixRow]) {
        let numbers: Vec<u32> = rows.iter().filter_map(|row| row.number()).collect();
        self.delete_mixes(&numbers, rows.contains(&MixRow::Draft));
    }

    /// Copies the mixes `rows` as the log copies runs: the heads of the
    /// columns shown, then a line a mix, tab separated. True when something
    /// was copied.
    pub(crate) fn copy_mixes(&mut self, ctx: &egui::Context, rows: &BTreeSet<MixRow>) -> bool {
        let list = self.listed_mixes(Duration::ZERO);
        let Some((text, copied)) = self.mix.grid.text_of(&list, rows) else { return false };
        ctx.copy_text(text);
        self.set_status(i18n::tf("mixing-status-copied", &[("count", copied.len().into())]));
        true
    }

    /// The list in `rect`: its bar row, then the table.
    pub(crate) fn mixes_table(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        // The table's keys, as the log's: a click in it gives them to it,
        // Esc returns them.
        let free = self.dialog.is_none() && !self.modal_open();
        let esc = free && !self.mix.grid.popup_open();
        self.mix.grid.take_keys(ui, rect, esc);
        let keys = free && !self.typing(ui.ctx()) && !self.popover_open(ui.ctx());
        if keys {
            self.mix.grid.find_keys(ui.ctx());
        }
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(bar, 0.0, p.frame);
        let list = self.listed_mixes(Duration::ZERO);
        self.mixes_bar(ui, bar, &list);
        // As the bar's buttons left them.
        let list = self.listed_mixes(MEASURING);
        if list.waiting {
            ui.ctx().request_repaint();
        }
        let below = Rect::from_min_max(egui::pos2(rect.left(), bar.bottom()), rect.max);
        if below.height() < 1.0 {
            return;
        }
        self.mix.grid.table_rect = below;
        let mut inside = ui.new_child(egui::UiBuilder::new().id_salt("mixes_table").max_rect(below));
        inside.set_clip_rect(below.intersect(ui.clip_rect()));
        let ui = &mut inside;
        let order = &list.order;
        let laid = self.mix.grid.lay(ui, &p, below, &list, RunInset::default(), true);
        let (reveal, mut asked) = self.mixes_keys(ui, &list, laid.page());
        let reveal = reveal.or_else(|| self.mix.grid.take_reveal(order));
        let shown = self.mix.row_shown.and_then(|row| list.places.get(&row).copied());
        let draw = Draw { list: &list, selected: &self.mix.selected, shown, linked: None, reveal, scroll: None };
        let mut look = MixLook { order, projects: &self.projects, outlines: &mut self.explorer.outlines };
        let drawn = self.mix.grid.show(ui, &p, &mut self.store, &laid, draw, &mut look);
        for response in &drawn.responses {
            let row = self.mix.grid.menu_row_of(response, |q| drawn.row_at(q).map(|i| order[i]));
            asked = row_popup(response, &p, row, |ui, row| self.mix_row_menu(ui, &p, row)).or(asked);
        }
        MIXES.hold_focus(ui, drawn.clicked.is_some());
        if let Some((i, modifiers)) = drawn.clicked {
            self.mix.grid.click(&mut self.mix.selected, order[i], order, modifiers, |_| false);
            if !modifiers.command && !modifiers.shift {
                asked = Some(Asked::Open(order[i]));
            }
        }
        if list.shown == 0 && list.total > 0 {
            self.mix.grid.empty_state(ui, &p, drawn.rest, i18n::s("mixing-no-match"), true);
        }
        if keys && ui.input(|i| i.key_pressed(Key::Delete)) {
            asked = Some(Asked::Delete(self.picked_mixes())).filter(|a| !matches!(a, Asked::Delete(rows) if rows.is_empty()));
        }
        if free {
            self.mix.grid.take_free_keys(ui);
        }
        match asked {
            // The one on the sheet is open already.
            Some(Asked::Open(MixRow::Stored(number))) if self.mix_row_shown() != MixRow::Stored(number) => self.adjust_mix(number),
            Some(Asked::Open(_)) | None => {}
            Some(Asked::Duplicate(number)) => self.duplicate_mix(number),
            Some(Asked::Show(number)) => self.show_in_project(number),
            Some(Asked::Copy(rows)) => {
                self.copy_mixes(ui.ctx(), &rows);
            }
            Some(Asked::Delete(rows)) => match self.delete_mixes_why_not(&rows) {
                Some(why) => self.fail(why),
                None => self.delete_mix_rows(&rows),
            },
        }
    }

    /// The table's keys while it has them: those of the log's rows
    /// ([`Grid::moved`]), where a move without Shift or Ctrl opens the mix
    /// moved to and Enter the current one; Ctrl+A selects the mixes
    /// listed, Ctrl+C copies the selected. The row to bring into view, and
    /// what is asked.
    ///
    /// [`Grid::moved`]: crate::grid::Grid::moved
    fn mixes_keys(&mut self, ui: &Ui, list: &MixList, page: usize) -> (Option<usize>, Option<Asked>) {
        if !self.mix.grid.has_keys(ui) {
            return (None, None);
        }
        let order = &list.order;
        if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::A))) && list.shown > 0 {
            self.mix.selected = order.iter().copied().filter(|row| *row != MixRow::Draft).collect();
            self.mix.grid.anchor = order.first().copied();
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            let rows = self.mix.selected.clone();
            return (None, Some(Asked::Copy(rows)));
        }
        if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none()) {
            return (None, self.mix.grid.current.map(Asked::Open));
        }
        let click = |app: &mut Self, i: usize, modifiers| app.mix.grid.click(&mut app.mix.selected, order[i], order, modifiers, |_| false);
        match self.mix.grid.moved(ui, order, false, page) {
            Some(Move::Pick(i)) => {
                click(self, i, egui::Modifiers::COMMAND);
                (None, None)
            }
            Some(Move::Current(i)) => {
                self.mix.grid.current = Some(order[i]);
                (Some(i), None)
            }
            Some(Move::To(i, modifiers)) => {
                click(self, i, modifiers);
                (Some(i), (!modifiers.shift).then(|| Asked::Open(order[i])))
            }
            None => (None, None),
        }
    }

    /// The list's bar row, as the log's: "Mixes" in Base Bold and the count
    /// in pencil, the filter with its tokens, then New mix, Delete and Copy
    /// for the selected mixes, and apart from them the chevron that hides
    /// the list. As it narrows, the name gives way first, then the count,
    /// then the tokens fold into one, so the filter keeps [`FILTER_MIN`].
    fn mixes_bar(&mut self, ui: &mut Ui, bar: Rect, list: &MixList) {
        let p = self.palette.clone();
        let mut row = ui.new_child(egui::UiBuilder::new().id_salt("mixes_bar").max_rect(bar.shrink2(Vec2::new(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(bar.intersect(ui.clip_rect()));
        let ui = &mut row;
        let gap = size::LABEL_GAP;
        let title = RichText::new(i18n::s("mixing-mixes")).font(crate::fonts::bold_id(typeface::BASE)).color(p.ink);
        let title_width = crate::fonts::layout_width(ui, title.text(), &crate::fonts::bold_id(typeface::BASE)) + gap;
        let selected = list.order.iter().filter(|row| self.mix.selected.contains(row)).count();
        let mut count = match (list.total, self.mix.grid.filters.is_set()) {
            (0, _) => String::new(),
            (total, true) => i18n::tf("mixing-mixes-count-shown", &[("shown", list.shown.into()), ("count", total.into())]),
            (total, false) => i18n::tf("mixing-mixes-count", &[("count", total.into())]),
        };
        if selected >= 2 {
            count += &format!(", {}", i18n::tf("runlog-count-selected", &[("count", i18n::count(selected))]));
        }
        let count_width = if count.is_empty() { 0.0 } else { crate::fonts::layout_width(ui, &count, &FontId::proportional(typeface::BASE)) + gap };
        let tokens = self.mix.grid.tokens(&list.tokens);
        let tokens_width: f32 = tokens.iter().map(|t| widgets::token_width(ui, t.text(), true) + size::CONTROL_GAP).sum();
        // What the filter and its tokens have, its "not" icon after it.
        let icons = 4.0 * size::CONTROL_HEIGHT + 2.0 * size::CONTROL_GAP + gap;
        let all = ui.available_width() - size::CONTROL_HEIGHT - size::CONTROL_GAP - gap - icons;
        let ways = [(true, true), (false, true), (false, false)];
        let room = |(title, count): (bool, bool)| all - if title { title_width } else { 0.0 } - if count { count_width } else { 0.0 };
        let shows = ways.into_iter().find(|&w| room(w) - tokens_width >= FILTER_MIN).unwrap_or((false, false));
        let folded = tokens.len() - tokens_kept(ui, &tokens, room(shows) - FILTER_MIN);
        ui.spacing_mut().item_spacing.x = gap;
        if shows.0 {
            ui.add(egui::Label::new(title).selectable(false));
        }
        if shows.1 && !count.is_empty() {
            ui.add(egui::Label::new(RichText::new(count).color(p.pencil)).selectable(false));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronDown, i18n::s("mixing-hide-table")).clicked() {
                self.set_explorer_visible(false);
            }
            ui.add_space(gap - size::CONTROL_GAP);
            let picked = self.picked_mixes();
            let copy = widgets::copy_button(ui, &p, !picked.is_empty(), i18n::s("mixing-copy-tip"));
            if copy.clicked() && self.copy_mixes(ui.ctx(), &picked.iter().copied().collect()) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
            let why = self.delete_mixes_why_not(&picked);
            let tip = match picked.as_slice() {
                [MixRow::Draft] => "mixing-discard-tip",
                [_] => "mixing-delete-tip",
                _ => "mixing-delete-several-tip",
            };
            let tip = why.clone().unwrap_or_else(|| i18n::t(tip));
            if widgets::named_icon_button(ui, &p, Glyph::Delete, why.is_none(), i18n::s("mixing-menu-delete"), &tip).clicked() {
                self.delete_mix_rows(&picked);
            }
            // A draft is a new mix already.
            let new = self.mix.entry.is_some();
            let tip = i18n::s(if new { "mixing-new-tip" } else { "mixing-new-why" });
            if widgets::named_icon_button(ui, &p, Glyph::Plus, new, i18n::s("mixing-new"), tip).clicked() {
                self.new_mix();
            }
            ui.add_space(gap - size::CONTROL_GAP);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                // (The list is made anew of the filters as it is asked for next.)
                self.mix.grid.filter_tokens(ui, &p, &tokens, folded);
                self.mix.grid.filter_field(ui, &p);
            });
        });
    }

    /// The menu of `row`: what there is to do with its mix, then Copy and
    /// Delete, of the selection where it is of it.
    fn mix_row_menu(&mut self, ui: &mut Ui, p: &Palette, row: MixRow) -> Option<Asked> {
        let rows = if self.mix.selected.contains(&row) { self.picked_mixes() } else { vec![row] };
        let keys = [i18n::shortcut("Ctrl+C"), i18n::shortcut("Delete")];
        let delete = if rows.len() > 1 { i18n::tf("mixing-menu-delete-several", &[("count", rows.len().into())]) } else { i18n::t("mixing-menu-delete") };
        let mut entries: Vec<(&str, &str)> = Vec::new();
        if row.number().is_some() {
            entries.extend([(i18n::s("mixing-menu-adjust-row"), ""), (i18n::s("mixing-menu-duplicate"), ""), (i18n::s("mixing-show-in-project"), "")]);
        }
        let of_mix = entries.len();
        entries.extend([(i18n::s("runlog-menu-copy"), keys[0].as_str()), (delete.as_str(), keys[1].as_str())]);
        let m = MenuLayout::of(ui, &entries);
        let mut asked = None;
        if let Some(number) = row.number() {
            for (entry, does) in entries.iter().zip([Asked::Open(row), Asked::Duplicate(number), Asked::Show(number)]) {
                if m.item_why(ui, p, *entry, None) {
                    asked = Some(does);
                }
            }
        }
        if m.item_why(ui, p, entries[of_mix], None) {
            asked = Some(Asked::Copy(rows.iter().copied().collect()));
        }
        crate::app::menu_separator(ui);
        if m.item_why(ui, p, entries[of_mix + 1], self.delete_mixes_why_not(&rows).as_deref()) {
            asked = Some(Asked::Delete(rows));
        }
        asked
    }

    /// The drop-down of a column's filter, while it is open.
    pub(crate) fn mix_column_popup(&mut self, ctx: &egui::Context) {
        // Counted again once all of them are measured.
        let waiting = self.mix.list.as_ref().is_some_and(|l| l.waiting);
        let stamp = self.projects.stamp.wrapping_mul(2) + u64::from(waiting);
        if let Some(column) = self.mix.grid.popup_asks(stamp) {
            let others = self.mix.grid.matcher(Some(column));
            let mut values = Values::of(column, &self.mix.grid.filters);
            for made in self.mix.cells.rows.values() {
                values.offer(&made.cells, made.airfoil, others.matches(made.filtered()));
            }
            let values = values.sorted();
            self.mix.grid.popup_counted(stamp, values);
        }
        let (projects, outlines) = (&self.projects, &mut self.explorer.outlines);
        self.mix.grid.show_popup(ctx, &self.palette, |airfoil| projects.airfoil_arc(airfoil).map(|a| outlines.of(a)));
    }
}
