//! The list of the mixes the project holds (specification 19.25, "The
//! mixes"), under the Mixing view's sheet as the log is in Fitting and with
//! the log's table ([`crate::grid`]): its columns sort, filter, move and
//! hide, its rows are selected, copied and walked with the keys, and it is
//! pivoted to a column a mix. A row a mix: its number, its name after its profile, its max thickness and
//! camber with where they are, its nose radius and what it is mixed of;
//! over them the draft while the sheet shows one.
//!
//! A click on a row, or a move to it, opens its mix on the sheet. The bar
//! over the list starts another mix, deletes the selected and copies them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::Duration;

use eframe::egui::{self, Align, Key, Layout, Rect, Ui, Vec2};
use spline_airfoil_designer::formatting::decimal_point;
use spline_airfoil_designer::project::{AirfoilKey, MixSource, Run};

use crate::app::{App, Command};
use crate::grid::{self, row_popup, Cells, Draw, LaidTable, List, MadeOf, Look, Move, RunInset, Spec, Texts, Values};
use crate::i18n;
use crate::menu::Menu;
use crate::mix_sheet::HEADS;
use crate::mixing::Shape;
use crate::profiles::Outline;
use crate::runs::{Cell, Filters, AIRFOIL_COLUMN, RUN_COLUMN};
use crate::theme::{size, Glyph};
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
    numbers: |c| (MEASURES..MADE_COLUMN).contains(&c),
    order: || (0..KEYS.len()).collect(),
    sort: (RUN_COLUMN, false),
    name_max: 240.0,
    items: Some(MADE_COLUMN),
    compared: THICKNESS_COLUMN,
    plotted: false,
    texts: Texts {
        name: "keys-group-mixes",
        filter_hint: "mixing-filter-hint",
        filter_tip: "mixing-filter-tip",
        invert_tip: "mixing-invert-tip",
        not_tip: "mixing-token-not-tip",
        comparison_tip: "mixing-token-comparison-tip",
        unused: "mixing-none",
        unused_tip: "mixing-none-tip",
        reset_tip: "mixing-reset-columns-tip",
        only_differences_tip: "mixing-only-differences-tip",
        no_differences: "mixing-no-differences",
    },
};

/// What the list is made from beside its filters.
#[derive(PartialEq)]
struct ListKey {
    stamp: u64,
    /// The draft's name, and what it is mixed of so far.
    draft: Option<(String, Vec<String>)>,
    sort: (usize, bool),
    written: Written,
}

/// How the cells are written: the decimal point and the language.
type Written = (char, i18n::Locale);

/// The list as made, kept until what it is made from changes.
pub(crate) struct MixList {
    key: ListKey,
    filters: Filters,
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

/// What a stored mix's cells were made of: its run, held weakly (the same
/// allocation is the same content), its name, and whether it was measured.
/// With them its airfoil, whose profile a column filter's values show.
pub(crate) struct Source {
    run: Weak<Run>,
    name: String,
    measured: bool,
    airfoil: AirfoilKey,
}

/// What a stored mix's cells are made of now.
struct Made<'a> {
    run: &'a Arc<Run>,
    name: &'a str,
    measured: bool,
}

impl grid::MadeOf<Source> for Made<'_> {
    fn is(&self, source: &Source) -> bool {
        source.run.as_ptr() == Arc::as_ptr(self.run) && source.name == self.name && source.measured == self.measured
    }

    fn source(&self) -> Source {
        Source { run: Arc::downgrade(self.run), name: self.name.to_string(), measured: self.measured, airfoil: self.run.airfoil }
    }
}

/// The stored mixes' cells, by run ([`grid::RowCells`]).
pub(crate) type MixCells = grid::RowCells<u32, Source>;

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

/// What a stored mix is made of ([`crate::mixing::made_of`]).
fn composition(sources: &[MixSource]) -> Vec<String> {
    crate::mixing::made_of(sources.iter().map(|s| (s.name.as_str(), s.weight)))
}

/// What the list is asked to do with its mixes.
enum Asked {
    Open(MixRow),
    Duplicate(u32),
    Show(u32),
    Copy(BTreeSet<MixRow>),
    Delete(Vec<MixRow>),
    /// A key of an Edit menu item, done as the item does.
    Key(Command),
}

/// What the rows look like beside their cells: a stored mix has its
/// airfoil's profile, and every mix the airfoils it is made of.
struct MixLook<'a> {
    order: &'a [MixRow],
    /// What the draft is made of.
    draft: &'a [String],
    projects: &'a crate::explorer::Projects,
    outlines: &'a mut crate::profiles::Profiles,
}

impl Look<MixRow> for MixLook<'_> {
    fn profile(&mut self, i: usize) -> Option<Outline> {
        let run = self.projects.run_arc(self.order[i].number()?)?;
        self.projects.airfoil_arc(run.airfoil).map(|a| self.outlines.of(a))
    }

    fn items(&self, i: usize) -> Vec<String> {
        match self.order[i].number() {
            Some(number) => self.projects.run_arc(number).and_then(|r| r.mix.as_deref()).map(composition).unwrap_or_default(),
            None => self.draft.to_vec(),
        }
    }
}

impl App {
    /// The row of the mix on the sheet.
    fn mix_row_shown(&self) -> MixRow {
        self.mix.entry.map_or(MixRow::Draft, |e| MixRow::Stored(e.run))
    }

    /// The list: the draft while there is one, then the mixes the filters
    /// leave, as sorted. Mixes not measured yet are, while the frame has
    /// time `left` for it, and mix `first` whatever time is left.
    pub(crate) fn mix_list(&mut self, mut left: Duration, first: Option<u32>) -> Rc<MixList> {
        let draft = self.mix.entry.is_none().then(|| {
            let made = if self.mix.chosen.is_empty() { vec![i18n::t("mixing-state-empty")] } else { self.mix_composition() };
            (self.mix_name(), made)
        });
        let written = (decimal_point(), i18n::active());
        let grid = &self.mix.grid;
        let key = ListKey { stamp: self.projects.stamp, draft, sort: grid.sort, written };
        let holds = |l: &MixList| l.key == key && l.filters == *grid.filters_listed(&l.filters);
        if let Some(list) = self.mix.list.as_ref().filter(|l| holds(l) && (!l.waiting || (left.is_zero() && first.is_none()))) {
            return list.clone();
        }
        let filters = grid.filters.clone();
        self.mix.cells.keep_as_written();
        let stored = self.stored_mixes();
        let mut waiting = false;
        for (number, name) in &stored {
            let Some(run) = self.projects.run_arc(*number).cloned() else { continue };
            let made = |measured| Made { run: &run, name, measured };
            if self.mix.cells.get(*number).is_some_and(|kept| made(true).is(&kept.source)) {
                continue;
            }
            let mut unlimited = Duration::MAX;
            let shape = self.run_shape(&run, if first == Some(*number) { &mut unlimited } else { &mut left });
            waiting |= shape.is_none();
            let of = || (Cell::Int(i64::from(*number)), number.to_string());
            self.mix.cells.of(*number, made(shape.is_some()), || {
                cells_of(of(), name, shape.as_ref(), &composition(run.mix.as_deref().unwrap_or_default()).join(", "))
            });
        }
        let numbers: BTreeSet<u32> = stored.iter().map(|m| m.0).collect();
        let mix = &mut self.mix;
        mix.cells.retain(|n, _| numbers.contains(&n));
        // Each mix's cells, and what the filter matches of them.
        let made = || stored.iter().filter_map(|(n, _)| Some((*n, mix.cells.get(*n)?.both()?)));
        // Every text of each filtered column, for its token.
        let mut values: BTreeMap<usize, BTreeSet<String>> = mix.grid.filters.excluded.keys().map(|c| (*c, BTreeSet::new())).collect();
        for (c, all) in &mut values {
            all.extend(made().map(|(_, (cells, _))| cells[*c].1.clone()));
        }
        let matcher = mix.grid.matcher(None);
        let mut rows: Vec<(MixRow, Cells)> = made().filter(|(_, (_, filtered))| matcher.shows(filtered)).map(|(n, (cells, _))| (MixRow::Stored(n), cells.clone())).collect();
        mix.grid.sort_rows(&mut rows, |row| &row.1);
        let shown = rows.len();
        // The draft stays over them: it is what the sheet shows.
        if let Some((name, made)) = &key.draft {
            let run = i18n::t("mixing-draft");
            rows.insert(0, (MixRow::Draft, Rc::new(cells_of((Cell::Text(run.clone()), run), name, None, &made.join(", ")))));
        }
        let drafted = key.draft.is_some();
        let list = List::new(&MIXES, rows, mix.grid.column_tokens(&values), |row| *row != MixRow::Draft);
        let list = Rc::new(MixList { key, filters, list, shown, total: stored.len(), waiting });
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
    /// that hide it are cleared. That is decided on its measures, which a
    /// filter may ask for: not measured yet, it is first.
    fn listed_mixes(&mut self, left: Duration) -> Rc<MixList> {
        let shown = self.mix_row_shown();
        let another = self.mix.row_shown.replace(shown) != Some(shown);
        let judged = another && self.mix.grid.filters.is_set();
        let mut list = self.mix_list(left, shown.number().filter(|_| judged));
        if another {
            if judged && !list.places.contains_key(&shown) {
                self.mix.grid.filters.clear();
                list = self.mix_list(Duration::ZERO, None);
            }
            self.mix.selected = BTreeSet::from([shown]);
            (self.mix.grid.current, self.mix.grid.anchor) = (Some(shown), Some(shown));
            self.mix.grid.reveal = true;
        }
        list
    }

    /// The rows of the view on screen made anew where they changed, before
    /// a command reads [`Self::selected_on_screen`]: the log's in Fitting,
    /// the selection kept to its rows (`drop_unlisted`), so that a row
    /// selected since they were made last is in them; the list of the
    /// mixes' in Mixing.
    pub(crate) fn refresh_on_screen(&mut self) {
        match self.mode {
            crate::mixing::Mode::Fitting => self.drop_unlisted(),
            crate::mixing::Mode::Mixing => drop(self.picked_mixes()),
        }
    }

    /// The rows selected in the view on screen, in its order, as rows of
    /// the log: in Fitting the log's selection, which holds only rows the
    /// log lists (`App::keep_listed`), in its order as it was made last; in Mixing the stored mixes
    /// selected in the list of the mixes as it was drawn last, each its run
    /// (the draft has none). What File > Save splines of the selected runs
    /// and Edit > Align's group for the selection act on.
    pub(crate) fn selected_on_screen(&self) -> Vec<crate::explorer::Row> {
        use crate::explorer::Row;
        match self.mode {
            crate::mixing::Mode::Fitting => {
                let selected = &self.projects.selected;
                self.explorer.table.as_ref().map_or_else(Vec::new, |t| t.order.iter().copied().filter(|r| selected.contains(r)).collect())
            }
            crate::mixing::Mode::Mixing => {
                let Some(list) = self.mix.list.as_ref() else { return Vec::new() };
                list.order.iter().filter(|row| self.mix.selected.contains(row)).filter_map(|row| row.number()).map(Row::Run).collect()
            }
        }
    }

    /// The selected mixes the list shows, in its order: what the bar's
    /// actions, the Edit menu's and Delete are for.
    pub(crate) fn picked_mixes(&mut self) -> Vec<MixRow> {
        let list = self.listed_mixes(Duration::ZERO);
        list.order.iter().copied().filter(|row| self.mix.selected.contains(row)).collect()
    }

    /// The one stored mix selected in the list, which Runs > Duplicate mix
    /// copies.
    pub(crate) fn one_picked_mix(&mut self) -> Option<u32> {
        match self.picked_mixes()[..] {
            [row] => row.number(),
            _ => None,
        }
    }

    /// The stored mix that takes the place of the one on the sheet where
    /// the mixes `gone` go and it with them: the next under it in the list,
    /// or the next over it; where the filters hide them all, the newest.
    pub(crate) fn mix_after(&mut self, gone: &[u32]) -> Option<u32> {
        let shown = self.mix_row_shown();
        let list = self.mix_list(Duration::ZERO, None);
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
        if !self.copy(ctx, text) {
            return false;
        }
        self.set_status(i18n::tf("mixing-status-copied", &[("count", copied.len().into())]));
        true
    }

    /// Who has the list's keys, as the log's ([`App::log_takes_keys`]),
    /// the list in `rect` (hidden: `Rect::NOTHING`): a click in it gives
    /// them to it, one elsewhere leaves them there, Esc returns them.
    pub(crate) fn mixes_take_keys(&mut self, ctx: &egui::Context, rect: Rect) {
        let esc = !self.modal_open() && !self.mix.grid.popup_open();
        self.mix.grid.take_keys(ctx, rect, esc);
    }

    /// The list in `rect`: its bar row, then the table.
    pub(crate) fn mixes_table(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        self.mixes_take_keys(ui.ctx(), rect);
        let free = !self.modal_open();
        let keys = free && self.table_keys_free(ui.ctx());
        if keys {
            self.mixes_view_keys(ui.ctx());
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
        let draft = list.key.draft.as_ref().map_or(&[][..], |d| &d.1);
        // A row a mix, or pivoted a column a mix.
        let laid = if self.mix.grid.columns_view {
            let look = MixLook { order, draft, projects: &self.projects, outlines: &mut self.explorer.outlines };
            LaidTable::Columns(self.mix.grid.lay_columns(ui, &p, below, &list, &look, RunInset::default(), true, 0.0))
        } else {
            LaidTable::Rows(self.mix.grid.lay(ui, &p, below, &list, RunInset::default(), true))
        };
        let (reveal, mut asked) = self.mixes_keys(ui, &list, matches!(laid, LaidTable::Columns(_)), laid.page());
        let reveal = reveal.or_else(|| self.mix.grid.take_reveal(order));
        let shown = self.mix_place_shown(&list);
        let draw = Draw { list: &list, selected: &self.mix.selected, shown, linked: None, reveal, scroll: None };
        let mut look = MixLook { order, draft, projects: &self.projects, outlines: &mut self.explorer.outlines };
        let drawn = match &laid {
            LaidTable::Rows(laid) => self.mix.grid.show(ui, &p, &mut self.store, laid, draw, &mut look),
            LaidTable::Columns(laid) => self.mix.grid.show_columns(ui, &p, &mut self.store, laid, draw, &mut look),
        };
        for response in &drawn.responses {
            let row = self.mix.grid.menu_row_of(response, |q| drawn.row_at(q).map(|i| order[i]));
            asked = row_popup(response, &p, row, |row| self.mix_row_menu(row)).or(asked);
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
            asked = Some(Asked::Key(Command::Delete));
        }
        if free {
            self.mix.grid.take_free_keys(ui);
        }
        match asked {
            // The one on the sheet is open already.
            Some(Asked::Open(MixRow::Stored(number))) if self.mix_row_shown() != MixRow::Stored(number) => self.adjust_mix(number),
            Some(Asked::Open(_)) | None => {}
            Some(Asked::Duplicate(number)) => self.duplicate_mix(number),
            // (Not while a weight field keeps a text it cannot read, as the
            // column's button.)
            Some(Asked::Show(_)) if self.holds_unreadable_weight(ui.ctx()) => {}
            Some(Asked::Show(number)) => self.show_in_project(number),
            Some(Asked::Copy(rows)) => {
                self.copy_mixes(ui.ctx(), &rows);
            }
            Some(Asked::Delete(rows)) => match self.delete_mixes_why_not(&rows) {
                Some(why) => self.fail(why),
                None => self.delete_mix_rows(&rows),
            },
            Some(Asked::Key(command)) => command.run(self, ui.ctx()),
        }
    }

    /// The place in `list` of the mix on the sheet.
    fn mix_place_shown(&self, list: &MixList) -> Option<usize> {
        self.mix.row_shown.and_then(|row| list.places.get(&row).copied())
    }

    /// The keys that choose the list's view and reach its filter, the log's:
    /// R the rows, P from them to the columns and back (not with Alt, nor
    /// with a menu open: `window_key`), Ctrl+F or / the filter. Whether one
    /// was pressed.
    pub(crate) fn mixes_view_keys(&mut self, ctx: &egui::Context) -> bool {
        let mut pressed = false;
        for (key, columns) in [(Key::R, false), (Key::P, !self.mix.grid.columns_view)] {
            if self.window_key(ctx, egui::Modifiers::NONE, key) {
                self.mix.grid.set_columns_view(&mut self.store, columns);
                pressed = true;
            }
        }
        self.mix.grid.find_keys(ctx) || pressed
    }

    /// The table's keys while it has them: those of the log's rows, or
    /// where it has its Columns view (`across`) of its columns
    /// ([`Grid::moved`]), where a move without Shift or Ctrl opens the mix
    /// moved to and Enter the current one; Ctrl+A selects the mixes
    /// listed, Ctrl+C copies the selected. The row to bring into view, and
    /// what is asked.
    ///
    /// [`Grid::moved`]: crate::grid::Grid::moved
    fn mixes_keys(&mut self, ui: &Ui, list: &MixList, across: bool, page: usize) -> (Option<usize>, Option<Asked>) {
        if !self.mix.grid.has_keys(ui) {
            return (None, None);
        }
        let order = &list.order;
        let shown = self.mix_place_shown(list);
        if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::A))) && list.shown > 0 {
            let mixes = || order.iter().copied().filter(|row| *row != MixRow::Draft);
            self.mix.selected = mixes().collect();
            self.mix.grid.anchor = mixes().next();
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            return (None, Some(Asked::Key(Command::Copy)));
        }
        if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none()) {
            return (None, self.mix.grid.focus_place(list, shown).map(|i| Asked::Open(order[i])));
        }
        let click = |app: &mut Self, i: usize, modifiers| app.mix.grid.click(&mut app.mix.selected, order[i], order, modifiers, |_| false);
        match self.mix.grid.moved(ui, list, shown, across, page) {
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

    /// The list's bar row, the log's ([`grid::bar`]): "Mixes", the filter,
    /// the count, the view (Rows or Columns), then New mix, Delete and Copy
    /// for the selected mixes.
    fn mixes_bar(&mut self, ui: &mut Ui, rect: Rect, list: &MixList) {
        let p = self.palette.clone();
        let mut row = ui.new_child(egui::UiBuilder::new().id_salt("mixes_bar").max_rect(rect.shrink2(Vec2::new(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(rect.intersect(ui.clip_rect()));
        let (shown, total) = (("shown", i18n::count(list.shown)), ("count", i18n::count(list.total)));
        let [text, tip] = match (list.total, self.mix.grid.filters.is_set()) {
            (0, _) => Default::default(),
            (_, true) => ["mixing-mixes-count-shown", "mixing-mixes-count-tip-shown"].map(|id| i18n::tf(id, &[shown.clone(), total.clone()])),
            (_, false) => ["mixing-mixes-count", "mixing-mixes-count-tip"].map(|id| i18n::tf(id, &[total.clone()])),
        };
        let selected = list.order.iter().filter(|row| self.mix.selected.contains(row)).count();
        let bar = grid::Bar {
            name: i18n::t("mixing-mixes"),
            name_tip: None,
            count: grid::Count { text, tip, selected, attention: None },
            tokens: &list.tokens,
            views: &[(0, i18n::s("tab-rows"), i18n::s("mixing-view-rows-tip")), (1, i18n::s("tab-columns"), i18n::s("mixing-view-columns-tip"))],
            view: usize::from(self.mix.grid.columns_view),
            dropdown: ("mixes_view", i18n::s("mixing-view"), i18n::s("mixing-view-tip")),
            icons: 3,
            hide: i18n::s("mixing-hide-table"),
        };
        // (The list is made anew of the filters as it is asked for next.)
        let asked = grid::bar(self, |app| &mut app.mix.grid, &mut row, &p, bar, |app, ui| {
            let picked = app.picked_mixes();
            let copy = widgets::copy_button(ui, &p, !picked.is_empty(), i18n::s("mixing-copy-tip"));
            if copy.clicked() && app.copy_mixes(ui.ctx(), &picked.iter().copied().collect()) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
            let why = app.delete_mixes_why_not(&picked);
            let tip = match picked.as_slice() {
                [MixRow::Draft] => "mixing-discard-tip",
                [_] => "mixing-delete-tip",
                _ => "mixing-delete-several-tip",
            };
            let tip = why.clone().unwrap_or_else(|| i18n::t(tip));
            if widgets::named_icon_button(ui, &p, Glyph::Delete, why.is_none(), i18n::s("mixing-menu-delete"), &tip).clicked() {
                app.delete_mix_rows(&picked);
            }
            let why = app.new_mix_why_not();
            if widgets::named_icon_button(ui, &p, Glyph::Plus, why.is_none(), &i18n::unmarked("mixing-menu-new"), why.unwrap_or(i18n::s("mixing-new-tip"))).clicked() {
                app.new_mix();
            }
        });
        if asked.hide {
            self.set_explorer_visible(false);
        }
        if let Some(view) = asked.view {
            self.mix.grid.set_columns_view(&mut self.store, view == 1);
        }
    }

    /// The menu of `row`: what there is to do with its mix, then Copy and
    /// Delete, of the selection where it is of it.
    fn mix_row_menu(&mut self, row: MixRow) -> Menu<Asked> {
        let rows = if self.mix.selected.contains(&row) { self.picked_mixes() } else { vec![row] };
        let delete = if rows.len() > 1 { i18n::tf("mixing-menu-delete-several", &[("count", rows.len().into())]) } else { i18n::t("mixing-menu-delete") };
        let mut menu = Menu::new();
        if let Some(number) = row.number() {
            menu = menu
                .item(i18n::unmarked("mixing-menu-adjust"), "", Asked::Open(row))
                .why_not((row == self.mix_row_shown()).then(|| i18n::s("mixing-adjust-why-open")))
                .item(i18n::unmarked("mixing-menu-duplicate-selected"), "", Asked::Duplicate(number))
                .item(i18n::s("mixing-show-in-project"), "", Asked::Show(number))
                .why_not(self.show_in_project_why_not());
        }
        let why_not = self.delete_mixes_why_not(&rows);
        menu.item(i18n::s("runlog-menu-copy"), "Ctrl+C", Asked::Copy(rows.iter().copied().collect()))
            .rule()
            .item(delete, "Delete", Asked::Delete(rows))
            .why_not(why_not)
    }

    /// The drop-down of a column's filter, while it is open.
    pub(crate) fn mix_column_popup(&mut self, ctx: &egui::Context) {
        // Counted again once all of them are measured.
        let waiting = self.mix.list.as_ref().is_some_and(|l| l.waiting);
        let stamp = self.projects.stamp.wrapping_mul(2) + u64::from(waiting);
        if let Some(column) = self.mix.grid.popup_asks(stamp) {
            let others = self.mix.grid.matcher(Some(column));
            let mut values = Values::of(column, &self.mix.grid.filters);
            for kept in self.mix.cells.values() {
                if let Some((cells, filtered)) = kept.both() {
                    values.offer(cells, kept.source.airfoil, others.matches(filtered));
                }
            }
            let values = values.sorted();
            self.mix.grid.popup_counted(stamp, values);
        }
        let (projects, outlines) = (&self.projects, &mut self.explorer.outlines);
        self.mix.grid.show_popup(ctx, &self.palette, |airfoil| projects.airfoil_arc(airfoil).map(|a| outlines.of(a)));
    }
}
