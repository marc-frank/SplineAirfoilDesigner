//! The table of runs the log (Fitting) and the list of the mixes (Mixing)
//! share, with the table of the design language (Components: Table): heads that
//! sort, filter, move and hide their columns, the filter field with its tokens,
//! rows pinned at the left and scrolled both ways, the same pivoted (the
//! Columns view, [`columns`]), the selection with the pointer and the keys, and
//! the rows copied as text.
//!
//! A view says which columns there are ([`Spec`]), makes the rows
//! ([`List`]) and says what one looks like beside its cells ([`Look`]); a
//! [`Grid`] holds what the user did to the table. What is a view's own (the
//! log's folders and its chart, what a click on a row opens) stays with the
//! view.

mod bar;
mod cells;
mod columns;

pub(crate) use bar::{bar, Bar, Count};
pub(crate) use cells::{MadeOf, RowCells};

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::rc::Rc;

use eframe::egui::{self, Align, FontId, Key, Layout, Rect, RichText, Sense, Ui};
use spline_airfoil_designer::formatting::{grouped, number, tab_row};
use spline_airfoil_designer::project::AirfoilKey;

use crate::i18n;
use crate::menu::{self, Menu};
use crate::profiles::Outline;
use crate::runs::{comparison_text, comparison_words, parse_filter, split_comparisons, term_matches, Attention, Cell, CellRow, Filters, Matcher, Term, AIRFOIL_COLUMN, RUN_COLUMN};
use crate::store::Store;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, row_blocks, RulerMark, RulerTick, Tip};

/// The en dash a cell of a setting the run did not use shows.
pub(crate) const NOT_USED: &str = "\u{2013}";

pub(crate) const ROW: f32 = size::ROW_HEIGHT;
pub(crate) const HEAD: f32 = size::HEAD_HEIGHT;
/// What a head adds to its text: the padding before it, and after it the
/// sort triangle and the funnel's box.
pub(crate) const HEAD_EXTRA: f32 = 2.0 * size::CELL_PADDING + size::CONTROL_GAP + size::SORT_TRIANGLE + size::FUNNEL_BOX;
const CELL_EXTRA: f32 = 2.0 * size::CELL_PADDING;
/// How far in from a column's right edge its numbers and its head end
/// (one right edge for both; design language, The log: Heads): left of the
/// funnel's box, which never covers the head.
const NUMBER_RIGHT: f32 = size::FUNNEL_BOX + size::CONTROL_GAP;

/// What a row is known by.
pub(crate) trait RowKey: Copy + Ord + Hash + std::fmt::Debug + 'static {}
impl<T: Copy + Ord + Hash + std::fmt::Debug + 'static> RowKey for T {}

/// What a table's columns are, and what it says of its rows. Column
/// [`RUN_COLUMN`] is the run's number, which always shows, and column
/// [`AIRFOIL_COLUMN`] its airfoil's name, after its profile: both stay at
/// the left.
pub(crate) struct Spec {
    /// What its ids begin with, one in the window.
    pub id: &'static str,
    /// Where what the user did to it is kept between sessions: its
    /// columns' order ("{store}/columns"), the hidden ones
    /// ("{store}/hidden"), the Columns view ("{store}/columns_view") and
    /// Only differences ("{store}/only_differences").
    pub store: &'static str,
    pub columns: usize,
    /// The column whose cells say what the lamps in the gutter show: never
    /// among those shown, its head is the gutter's.
    pub lamps: Option<usize>,
    /// A column's key in the kept settings, in English.
    pub key: fn(usize) -> &'static str,
    /// A column's name and its tooltip ("" where it has none) as the window
    /// shows them.
    pub label: fn(usize) -> &'static str,
    pub help: fn(usize) -> &'static str,
    /// Whether a column holds numbers: its cells and its head stand right.
    pub numbers: fn(usize) -> bool,
    /// The columns in their first order.
    pub order: fn() -> Vec<usize>,
    /// What its rows are sorted by at first, and whether ascending.
    pub sort: (usize, bool),
    /// The most room the airfoils' names take, in points, where the table
    /// has it ([`Grid::lay`]): a longer one is cut there, whole on hover.
    pub name_max: f32,
    /// A column whose cells list items: the Columns view has a line an item
    /// ([`Look::items`]).
    pub items: Option<usize>,
    /// The column a comparison typed without one compares.
    pub compared: usize,
    /// Its columns are axes of the runs plot (a head's menu).
    pub plotted: bool,
    /// The messages that say what its rows are.
    pub texts: Texts,
}

/// The messages of a [`Spec`].
pub(crate) struct Texts {
    /// What the table is, for a screen reader.
    pub name: &'static str,
    pub filter_hint: &'static str,
    pub filter_tip: &'static str,
    pub invert_tip: &'static str,
    pub not_tip: &'static str,
    pub comparison_tip: &'static str,
    /// What an empty cell ([`Cell::Empty`]) is called, and its tooltip.
    pub unused: &'static str,
    pub unused_tip: &'static str,
    pub reset_tip: &'static str,
    pub only_differences_tip: &'static str,
    /// What stands in place of the rows where Only differences hides all.
    pub no_differences: &'static str,
}

impl Spec {
    /// The table's keyboard focus: its rows hold it, and by default
    /// (design language, The log: Keys).
    pub fn focus(&self) -> egui::Id {
        egui::Id::unique((self.id, "table_focus"))
    }

    /// What an empty cell of `column` is called: not used, of the lamps no
    /// warning.
    fn empty_text(&self, column: usize) -> &'static str {
        i18n::s(if self.lamps == Some(column) { "runlog-no-warning" } else { self.texts.unused })
    }

    /// A column's head (in the Columns view, a row's name).
    pub fn head_id(&self, column: usize) -> egui::Id {
        egui::Id::unique((self.id, "head", column))
    }

    /// Registers the table as the focus's holder for this frame (egui drops
    /// the focus of a widget it does not see). `take`: a row was clicked.
    pub fn hold_focus(&self, ui: &Ui, take: bool) {
        let response = ui.interact(ui.max_rect(), self.focus(), Sense::focusable_noninteractive());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Table, true, i18n::s(self.texts.name)));
        if take {
            response.request_focus();
        }
    }
}

/// What the user did to a table, and where it was drawn last.
pub(crate) struct Grid<R> {
    pub spec: &'static Spec,
    pub filters: Filters,
    /// Sort column and whether ascending.
    pub sort: (usize, bool),
    /// The columns in the order shown (header sections can be dragged).
    pub order: Vec<usize>,
    /// The columns hidden (a head's context menu), kept between sessions.
    pub hidden: BTreeSet<usize>,
    /// The table shows its Columns view: a column per row of the list, a
    /// row per column; and of those only the ones that differ between the
    /// list's rows. Kept between sessions.
    pub columns_view: bool,
    pub only_differences: bool,
    /// Where a Shift-click or Shift-arrow selects from.
    pub anchor: Option<R>,
    /// The table's current row: the arrow keys move from it.
    pub current: Option<R>,
    /// Bring the current row into view on the next frame.
    pub reveal: bool,
    pub popup: Option<ColumnPopup>,
    /// Where the table was on the last frame.
    pub table_rect: Rect,
    /// How far the rows were scrolled on the last frame, in points: rows
    /// down, or (in the Columns view) columns sideways.
    pub scrolled: f32,
    /// The same of the columns: sideways, or (in the Columns view) down.
    pub scrolled_across: f32,
    /// How far each view was scrolled when it was drawn last, sideways and
    /// down: the rows, the Columns view.
    offsets: [egui::Vec2; 2],
    /// What the table's box holds beside its cells: the width of the row
    /// names (in the Columns view) and the height of the heads.
    pub names: egui::Vec2,
    /// The filter field takes the keys on its next frame (Ctrl+F, /).
    pub focus_filter: bool,
    /// The filter field, as last drawn.
    pub filter_id: Option<egui::Id>,
    /// The last click was outside the table: it does not take the keys back
    /// by itself.
    pub keys_elsewhere: bool,
    /// Where each head was on the last frame, in shown order.
    pub sections: Vec<(usize, Rect)>,
    /// The column whose filter glyph stands in a shaded box on this frame
    /// (under the pointer, or its drop-down open), and the box.
    pub shaded: Option<(usize, Rect)>,
    /// The column whose drop-down the press of the mouse button that is
    /// still down closed: its release on that column's glyph or token is
    /// the end of that click, not a click that opens the drop-down again,
    /// and until then the table keeps its rows ([`Self::filters_listed`]).
    pub closed_by_press: Option<usize>,
    /// Room kept free right of the cells, between them and the bar down the
    /// right, for a control that floats beside them.
    pub strip: f32,
    /// Offsets a scroll bar of the table asked for: sideways, down.
    pub scroll_to: [Option<f32>; 2],
    /// The row under the pointer on the last frame.
    pub hovered_row: Option<R>,
    /// The row a right-click opened the row menu on, and that menu's id.
    menu_row: Option<(egui::Id, R)>,
    /// The width of each row's cells as drawn, measured once.
    pub measured: CellMeasures<R>,
}

impl<R: RowKey> Grid<R> {
    /// A table of `spec`'s columns in the order `names` (the kept
    /// [`column_names`](Self::column_names)); unknown names are skipped
    /// and a column not named follows the one it usually follows.
    pub fn new(spec: &'static Spec, names: &str) -> Self {
        let mut order: Vec<usize> = Vec::new();
        for name in names.split(',') {
            if let Some(c) = (0..spec.columns).find(|&c| (spec.key)(c) == name).filter(|c| !order.contains(c)) {
                order.push(c);
            }
        }
        // A column not named (a new one) stands after the column it follows
        // in the first order.
        let first = (spec.order)();
        for (k, &c) in first.iter().enumerate() {
            if !order.contains(&c) {
                let at = k.checked_sub(1).and_then(|before| order.iter().position(|&o| o == first[before])).map_or(0, |i| i + 1);
                order.insert(at, c);
            }
        }
        Grid {
            spec,
            filters: Filters::default(),
            sort: spec.sort,
            order,
            hidden: BTreeSet::new(),
            columns_view: false,
            only_differences: false,
            anchor: None,
            current: None,
            reveal: false,
            popup: None,
            table_rect: Rect::NOTHING,
            scrolled: 0.0,
            scrolled_across: 0.0,
            offsets: [egui::Vec2::ZERO; 2],
            names: egui::Vec2::ZERO,
            focus_filter: false,
            filter_id: None,
            keys_elsewhere: false,
            sections: Vec::new(),
            shaded: None,
            closed_by_press: None,
            strip: 0.0,
            scroll_to: [None, None],
            hovered_row: None,
            menu_row: None,
            measured: Default::default(),
        }
    }

    /// The table as the last session left its columns.
    pub fn kept(spec: &'static Spec, store: &Store) -> Self {
        let mut grid = Self::new(spec, &store.string(&format!("{}/columns", spec.store), ""));
        grid.hide_columns_named(&store.string(&format!("{}/hidden", spec.store), ""));
        grid.columns_view = store.bool(&format!("{}/columns_view", spec.store), false);
        grid.only_differences = store.bool(&format!("{}/only_differences", spec.store), false);
        grid
    }

    /// Chooses the Columns view, or the rows; kept between sessions.
    pub fn set_columns_view(&mut self, store: &mut Store, on: bool) {
        self.columns_view = on;
        store.set_bool(&format!("{}/columns_view", self.spec.store), on);
    }

    /// The columns' names in the order shown, to keep between sessions.
    pub fn column_names(&self) -> String {
        self.order.iter().map(|&c| (self.spec.key)(c)).collect::<Vec<_>>().join(",")
    }

    /// Hides the columns named in `names` (as kept); the Run column always
    /// shows.
    pub fn hide_columns_named(&mut self, names: &str) {
        self.hidden = names.split(',').filter_map(|n| (0..self.spec.columns).find(|&c| (self.spec.key)(c) == n)).filter(|&c| c != RUN_COLUMN).collect();
    }

    fn keep_order(&self, store: &mut Store) {
        store.set_string(&format!("{}/columns", self.spec.store), &self.column_names());
    }

    /// Shows or hides a column; kept between sessions. The Run column
    /// always shows.
    pub fn set_hidden(&mut self, store: &mut Store, column: usize, hidden: bool) {
        if column == RUN_COLUMN {
            return;
        }
        if hidden {
            self.hidden.insert(column);
        } else {
            self.hidden.remove(&column);
        }
        let names: Vec<&str> = self.hidden.iter().map(|&c| (self.spec.key)(c)).collect();
        store.set_string(&format!("{}/hidden", self.spec.store), &names.join(","));
    }

    /// Puts the columns back in their first order.
    pub fn reset_order(&mut self, store: &mut Store) {
        self.order = (self.spec.order)();
        self.keep_order(store);
    }

    /// The columns shown, in their order: the pinned ones (Run, then
    /// Airfoil unless hidden), and the others.
    pub fn shown_columns(&self) -> (Vec<usize>, Vec<usize>) {
        let pinned = [RUN_COLUMN, AIRFOIL_COLUMN];
        let shown = |c: &usize| !self.hidden.contains(c);
        let first: Vec<usize> = pinned.into_iter().filter(shown).collect();
        let rest = self.order.iter().copied().filter(|c| !pinned.contains(c)).filter(shown).collect();
        (first, rest)
    }

    /// Whether a column's drop-down is open (Esc closes it).
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Closes a column's drop-down.
    pub fn close_popup(&mut self) {
        self.popup = None;
    }

    /// The place in `list` of the row with the focus, which has the focus
    /// border and which the keys move from: the current row, or where that
    /// is not listed, the one `shown`.
    pub fn focus_place(&self, list: &List<R>, shown: Option<usize>) -> Option<usize> {
        self.current.and_then(|c| list.places.get(&c).copied()).or(shown)
    }

    /// The row a Shift-click or Shift-arrow selects from, of those listed
    /// as `order`: the anchor, or where that is not listed, `row`, which
    /// becomes it.
    fn anchored(&mut self, order: &[R], row: R) -> R {
        let anchor = self.anchor.filter(|a| order.contains(a)).unwrap_or(row);
        self.anchor = Some(anchor);
        anchor
    }

    /// Scrolls the table sideways to `offset`, as its scroll bar does.
    #[cfg(test)]
    pub fn scroll_across_to(&mut self, offset: f32) {
        self.scroll_to[0] = Some(offset);
    }

    /// The filters the rows are listed by, where those listed now are by
    /// `listed`: while the mouse button is down whose press closed a
    /// drop-down still those, so that the click ends on what it began on.
    pub fn filters_listed<'a>(&'a self, listed: &'a crate::runs::Filters) -> &'a crate::runs::Filters {
        if self.closed_by_press.is_some() { listed } else { &self.filters }
    }

    /// The filters ready to match rows, leaving out the filter of column
    /// `skip`.
    pub fn matcher(&self, skip: Option<usize>) -> Matcher<'_> {
        self.filters.matcher_of(skip, self.spec.compared)
    }

    /// The token of each column filter, by column, of rows whose filtered
    /// columns hold `values`.
    pub fn column_tokens(&self, values: &BTreeMap<usize, Held>) -> BTreeMap<usize, String> {
        self.filters.excluded.iter().map(|(c, excluded)| (*c, token_text(self.spec, *c, self.filters.said.get(c), excluded, &values[c]))).collect()
    }

    /// The tokens of the filters, whose columns' say `said`: Not first, then
    /// the lamps' and the column filters in the order of the columns, then the bare
    /// comparisons.
    pub fn tokens(&self, said: &BTreeMap<usize, String>) -> Vec<Token> {
        let mut tokens: Vec<Token> = Vec::new();
        if self.filters.invert {
            tokens.push(Token::Not);
        }
        for c in self.spec.lamps.iter().chain(&self.order) {
            if let Some(text) = said.get(c) {
                tokens.push(Token::Column(*c, text.clone()));
            }
        }
        for (i, term) in self.filters.comparisons.iter().enumerate() {
            tokens.push(Token::Comparison(i, format!("{} {}", (self.spec.label)(self.spec.compared), comparison_words(term))));
        }
        tokens
    }

    /// Who has the keys: a click in the table's `rect` gives them back to
    /// it, one elsewhere leaves them there, and one in a menu, a drop-down
    /// or a modal dialog changes nothing, wherever that lies; Esc
    /// returns them (`esc`: nothing else takes it). A hidden table has no
    /// `rect` (`Rect::NOTHING`): every click on the window is elsewhere.
    /// Whether the click was in the table, where there was one on the window.
    pub fn take_keys(&mut self, ctx: &egui::Context, rect: Rect, esc: bool) -> Option<bool> {
        let (pressed, held) = ctx.input(|i| {
            let p = &i.pointer;
            (p.any_pressed().then(|| p.interact_pos()), p.any_down() || p.any_released())
        });
        if pressed.is_some() || !held {
            self.closed_by_press = None;
        }
        let over = |q: egui::Pos2| ctx.layer_id_at(q).is_some_and(|layer| layer.order == egui::Order::Foreground);
        let inside = pressed.filter(|at| !at.is_some_and(over)).map(|at| at.is_some_and(|q| rect.contains(q)));
        if let Some(inside) = inside {
            self.keys_elsewhere = !inside;
        }
        if esc && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.keys_elsewhere = false;
        }
        inside
    }

    /// The table holds the keys by default (design language, The log: Keys):
    /// takes them where nothing has them, and no menu is open (it has them).
    pub fn take_free_keys(&self, ui: &Ui) {
        let free = ui.memory(|m| m.focused().is_none()) && self.popup.is_none() && !self.keys_elsewhere && !egui::Popup::is_any_open(ui.ctx());
        if free && !ui.input(|i| i.pointer.any_down()) {
            ui.memory_mut(|m| m.request_focus(self.spec.focus()));
        }
    }

    /// Ctrl+F and /, while no field has the keys: the filter field takes
    /// them. Whether one was pressed.
    pub fn find_keys(&mut self, ctx: &egui::Context) -> bool {
        let find = ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::F)));
        let slash = ctx.input_mut(|i| {
            let pressed = i.consume_key(egui::Modifiers::NONE, Key::Slash);
            if pressed {
                // The key's text is not typed into the field it opens.
                i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == "/"));
            }
            pressed
        });
        self.focus_filter |= find || slash;
        find || slash
    }

    /// A click on `row`, or a move to it, of the rows listed as `order`: it
    /// is selected alone; with Ctrl added to the selection or taken out; with
    /// Shift all from the anchor to it. `opens_onto` says which rows lie in
    /// a range through the rows they open to.
    pub fn click(&mut self, selected: &mut BTreeSet<R>, row: R, order: &[R], modifiers: egui::Modifiers, opens_onto: impl Fn(usize) -> bool) {
        self.current = Some(row);
        if modifiers.shift {
            let anchor = self.anchored(order, row);
            let (a, b) = (order.iter().position(|x| *x == anchor), order.iter().position(|x| *x == row));
            if let (Some(a), Some(b)) = (a, b) {
                // A range covers what lies between its ends: an open
                // folder lists its rows there one by one, so its own
                // row, which stands for all of them (an airfoil's for
                // the airfoil too), is taken only as an end. A closed
                // folder's row holds its rows, and is taken.
                let (from, to) = (a.min(b), a.max(b));
                if !modifiers.command {
                    selected.clear();
                }
                selected.extend((from..=to).filter(|&i| i == from || i == to || !opens_onto(i)).map(|i| order[i]));
            }
            return;
        }
        if !modifiers.command {
            selected.clear();
            selected.insert(row);
        } else if !selected.remove(&row) {
            selected.insert(row);
        }
        self.anchor = Some(row);
    }

    /// Whether the rows have the keys, the arrows with them (kept from
    /// moving the focus). Not while a menu is open: its keys are its own,
    /// a row's menu's too.
    pub fn has_keys(&self, ui: &Ui) -> bool {
        let has = ui.memory(|m| m.has_focus(self.spec.focus())) && !egui::Popup::is_any_open(ui.ctx());
        if has {
            let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(self.spec.focus(), filter));
        }
        has
    }

    /// Where the keys move from the row with the focus
    /// ([`Self::focus_place`]) among the rows of `list` ([`Move`]):
    /// Up and Down (`sideways`: Left and Right) to the next row, Page Up and
    /// Page Down a `page` of rows, Ctrl+Home and Ctrl+End (there Home and
    /// End) to the first and last. Shift selects from the anchor to there;
    /// Ctrl moves without selecting, and Ctrl+Space then selects or
    /// deselects the row.
    pub fn moved(&mut self, ui: &Ui, list: &List<R>, shown: Option<usize>, sideways: bool, page: usize) -> Option<Move> {
        let order = &list.order;
        let (back, forward) = if sideways { (Key::ArrowLeft, Key::ArrowRight) } else { (Key::ArrowUp, Key::ArrowDown) };
        let last = order.len().checked_sub(1)?;
        let current = self.focus_place(list, shown);
        let to = ui.input(|i| {
            let m = i.modifiers;
            let jump = |key| i.key_pressed(key) && (sideways || m.command);
            // Without a current row, a move goes to the first.
            let at = |step: isize| current.map_or(0, |c| (c as isize + step).clamp(0, last as isize) as usize);
            let target = if i.key_pressed(back) {
                Some(at(-1))
            } else if i.key_pressed(forward) {
                Some(at(1))
            } else if !sideways && i.key_pressed(Key::PageUp) {
                Some(at(-(page as isize)))
            } else if !sideways && i.key_pressed(Key::PageDown) {
                Some(at(page as isize))
            } else if jump(Key::Home) {
                Some(0)
            } else if jump(Key::End) {
                Some(last)
            } else {
                None
            };
            if m.command && i.key_pressed(Key::Space) {
                return current.map(Move::Pick);
            }
            let target = target?;
            Some(if m.command && !m.shift { Move::Current(target) } else { Move::To(target, egui::Modifiers { shift: m.shift, ..Default::default() }) })
        });
        if let (Some(Move::To(_, egui::Modifiers { shift: true, .. })), Some(from)) = (to, current) {
            self.anchored(order, order[from]);
        }
        to
    }

    /// `rows` of `list` as text to paste into a sheet: the columns shown
    /// under their names, tab-separated; which rows it has. None of them
    /// listed, none.
    pub fn text_of(&self, list: &List<R>, rows: &BTreeSet<R>) -> Option<(String, BTreeSet<R>)> {
        let (pinned, rest) = self.shown_columns();
        let columns: Vec<usize> = pinned.into_iter().chain(rest).collect();
        let mut text = tab_row(columns.iter().map(|&c| (self.spec.label)(c))) + "\n";
        let mut copied = BTreeSet::new();
        for (id, cells) in list.rows.iter().filter(|(id, _)| rows.contains(id)) {
            text += &tab_row(columns.iter().map(|&c| &cells[c].1));
            text.push('\n');
            copied.insert(*id);
        }
        (!copied.is_empty()).then_some((text, copied))
    }

    /// The row a right-click on `response` is on (`at` finds the row under a
    /// point), kept while its menu is open. The table lets go of the keys
    /// for the menu, whose arrows then move among its items.
    pub fn menu_row_of(&mut self, response: &egui::Response, at: impl Fn(egui::Pos2) -> Option<R>) -> Option<R> {
        if response.secondary_clicked() {
            self.menu_row = response.interact_pointer_pos().and_then(at).map(|row| (egui::Popup::default_response_id(response), row));
            response.ctx.memory_mut(|m| m.surrender_focus(self.spec.focus()));
        }
        self.menu_row.map(|(_, row)| row)
    }

    /// The place in `list` of the row whose menu is open: it has the hover
    /// fill, in place of the row under the pointer.
    fn menu_place(&self, ctx: &egui::Context, list: &List<R>) -> Option<usize> {
        let (id, row) = self.menu_row?;
        list.places.get(&row).copied().filter(|_| egui::Popup::is_id_open(ctx, id))
    }

    /// Sorts entries by their cells, as the table is sorted.
    pub fn sort_rows<T>(&self, rows: &mut [T], cells: impl Fn(&T) -> &Cells) {
        let (column, ascending) = self.sort;
        rows.sort_by(|a, b| {
            let (x, y) = (&cells(a)[column], &cells(b)[column]);
            match (x.0.is_none(), y.0.is_none()) {
                (true, true) => std::cmp::Ordering::Equal,
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => {
                    let o = crate::runs::compare(x, y);
                    if ascending { o } else { o.reverse() }
                }
            }
        });
    }

    /// The columns' widths as rows and their heads' lines: a column as
    /// wide as its head on up to two lines (`whole`: on one) with room for
    /// the sort triangle and the funnel, or its widest cell (the Run column
    /// with a search's chevron and the indent of its runs, the Airfoil
    /// column with the profile). Measured when the rows change.
    pub fn widths(&mut self, ui: &Ui, list: &List<R>, inset: RunInset, profiles: bool, whole: bool) -> Rc<Widths> {
        let key = (ui.ctx().pixels_per_point().to_bits(), profiles);
        if let Some((_, w)) = list.widths.borrow()[usize::from(whole)].as_ref().filter(|(k, _)| *k == key) {
            return w.clone();
        }
        let _s = crate::perf::span("table.widths");
        let font = FontId::proportional(typeface::BASE);
        let measure = |s: &str| crate::fonts::layout_width(ui, s, &font);
        // Each column's widest cell, of the cells measured once a run (the
        // Run column's in bold, as the shown run's number is).
        let n = self.spec.columns;
        let mut widest = vec![measure(NOT_USED); n];
        for row in self.cell_widths(ui, list).chunks_exact(n) {
            for (w, cell) in widest.iter_mut().zip(row) {
                *w = w.max(*cell);
            }
        }
        let mut width = Vec::with_capacity(n);
        let mut heads = Vec::with_capacity(n);
        let mut names = Vec::with_capacity(n);
        let mut least = Vec::with_capacity(n);
        for c in 0..n {
            let name = (self.spec.label)(c);
            let (lines, mut head) = if whole { (vec![name.to_string()], measure(name)) } else { head_lines(name, &measure) };
            let mut cells = if c == AIRFOIL_COLUMN { widest[c].min(self.spec.name_max) } else { widest[c] };
            if c == RUN_COLUMN {
                cells += inset.cells;
                head += inset.head;
            }
            if c == AIRFOIL_COLUMN && profiles {
                cells += size::PROFILE[0] + size::CELL_PADDING;
            }
            // Numbers end where their head does, left of the funnel's box.
            let cell_extra = if (self.spec.numbers)(c) { size::CELL_PADDING + NUMBER_RIGHT } else { CELL_EXTRA };
            width.push((head + HEAD_EXTRA).max(cells + cell_extra).ceil());
            least.push((head + HEAD_EXTRA).ceil());
            heads.push(lines);
            names.push(measure(name));
        }
        let w = Rc::new(Widths { width, least, heads, names, run_head: inset.head });
        list.widths.borrow_mut()[usize::from(whole)] = Some((key, w.clone()));
        w
    }

    /// The width of each of the table's rows' cells as drawn (an en dash
    /// where unused, the Run column's in bold), a row after the other: from
    /// [`CellMeasures`], measuring only the rows it lacks, and each shape
    /// of text once (its digits as 0, [`crate::fonts::digit_shape`]).
    pub fn cell_widths(&mut self, ui: &Ui, list: &List<R>) -> Rc<Vec<f32>> {
        let ppp = ui.ctx().pixels_per_point().to_bits();
        if let Some((_, w)) = list.cell_widths.borrow().as_ref().filter(|(k, _)| *k == ppp) {
            return w.clone();
        }
        let _s = crate::perf::span("table.measure_cells");
        let measured = &mut self.measured;
        if measured.scale != Some(ppp) {
            *measured = CellMeasures { scale: Some(ppp), rows: HashMap::new() };
        }
        measured.prune();
        let font = FontId::proportional(typeface::BASE);
        let bold_font = crate::fonts::bold_id(typeface::BASE);
        // By the shape of the text (its digits written as 0, as wide) and
        // its weight.
        let mut texts: HashMap<(std::borrow::Cow<str>, bool), f32> = HashMap::new();
        let mut widths = Vec::with_capacity(list.rows.len() * self.spec.columns);
        for (id, cells) in &list.rows {
            if let Some(row) = measured.of(*id, cells) {
                widths.extend_from_slice(row);
                continue;
            }
            let row: Box<[f32]> = cells
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let text = crate::fonts::digit_shape(if cell.0 == Cell::Empty && c != RUN_COLUMN { NOT_USED } else { cell.1.as_str() });
                    let bold = c == RUN_COLUMN;
                    *texts.entry((text, bold)).or_insert_with_key(|(text, bold)| crate::fonts::layout_width(ui, text, if *bold { &bold_font } else { &font }))
                })
                .collect();
            widths.extend_from_slice(&row);
            measured.rows.insert(*id, (Rc::downgrade(cells), row));
        }
        let widths = Rc::new(widths);
        *list.cell_widths.borrow_mut() = Some((ppp, widths.clone()));
        widths
    }

    /// Where the parts of the rows' view are in `area`: the gutter, the
    /// pinned Run and Airfoil columns and the other columns under their
    /// heads, the overview ruler at the right, before it [`Self::strip`].
    /// The names leave the widest head of the columns that scroll its room.
    /// Paints their grounds.
    pub fn lay(&mut self, ui: &Ui, p: &Palette, area: Rect, list: &List<R>, inset: RunInset, profiles: bool) -> Laid {
        let (pinned, rest) = self.shown_columns();
        self.begin_heads();
        // The heads on one line each where all the columns have the room so.
        let all = |w: &Widths| size::GUTTER + pinned.iter().chain(&rest).map(|&c| w.width[c]).sum::<f32>() + size::SCROLL_BAR;
        let widths = Some(self.widths(ui, list, inset, profiles, true)).filter(|w| all(w) <= area.width() - self.strip);
        let widths = widths.unwrap_or_else(|| self.widths(ui, list, inset, profiles, false));
        let others = rest.iter().map(|&c| widths.least[c]).fold(0.0, f32::max);
        let room = area.width() - self.strip - size::SCROLL_BAR - size::GUTTER - widths.width[RUN_COLUMN] - others;
        let name = widths.width[AIRFOIL_COLUMN].min(room.floor()).max(widths.least[AIRFOIL_COLUMN]);
        let pinned_width = size::GUTTER + pinned.iter().map(|&c| if c == AIRFOIL_COLUMN { name } else { widths.width[c] }).sum::<f32>();
        let mut lefts = vec![0.0];
        for &c in &rest {
            lefts.push(lefts.last().unwrap() + widths.width[c]);
        }
        let content = egui::vec2(*lefts.last().unwrap(), list.rows.len() as f32 * ROW);
        ui.painter().rect_filled(area, 0.0, p.sheet);
        let head = Rect::from_min_size(area.min, egui::vec2(area.width(), HEAD.min(area.height())));
        let body = Rect::from_min_max(egui::pos2(area.left(), head.bottom()), area.max.max(head.left_bottom()));
        self.names = egui::vec2(0.0, HEAD);
        let mut bars = [false; 2];
        for _ in 0..2 {
            bars[0] = content.x > body.width() - pinned_width - self.strip - if bars[1] { size::SCROLL_BAR } else { 0.0 };
            bars[1] = content.y > body.height() - if bars[0] { size::SCROLL_BAR } else { 0.0 };
        }
        let right = (body.right() - self.strip - if bars[1] { size::SCROLL_BAR } else { 0.0 }).max(body.left());
        let bottom = (body.bottom() - if bars[0] { size::SCROLL_BAR } else { 0.0 }).max(body.top());
        let pinned_rect = Rect::from_min_max(body.min, egui::pos2((body.left() + pinned_width).min(right), bottom));
        let viewport = Rect::from_min_max(egui::pos2(pinned_rect.right(), body.top()), egui::pos2(right, bottom));
        let rows_rect = Rect::from_min_max(body.min, viewport.max);
        let strip = Rect::from_min_max(viewport.right_top(), egui::pos2(right + self.strip, body.bottom()));
        Laid { widths, name, strip, pinned, rest, lefts, area, head, body, content, bars, pinned_rect, viewport, rows_rect }
    }

    /// Before a frame's heads are drawn: where they were is forgotten.
    pub fn begin_heads(&mut self) {
        self.sections.clear();
        self.shaded = None;
    }

    /// After a frame's heads are drawn: a head dropped on another takes its
    /// place, on a pinned one (Run, Airfoil) the first after the pinned;
    /// these stay where they are, and a drag that Esc ended moves nothing.
    /// `vertical`: the heads stand under each other (the Columns view).
    fn drop_head(&mut self, ctx: &egui::Context, store: &mut Store, vertical: bool) {
        let pinned = |c: usize| [RUN_COLUMN, AIRFOIL_COLUMN].contains(&c);
        let dropped = self.sections.iter().filter(|(c, _)| !pinned(*c)).find_map(|&(c, _)| {
            let head = ctx.read_response(self.spec.head_id(c)).filter(|r| r.drag_stopped_by(egui::PointerButton::Primary))?;
            Some((c, head.interact_pointer_pos()?))
        });
        let Some((column, pos)) = dropped else { return };
        let across = |r: &Rect| if vertical { r.y_range().contains(pos.y) } else { r.x_range().contains(pos.x) };
        let Some(&(target, _)) = self.sections.iter().find(|(c, r)| *c != column && across(r)) else { return };
        let to = self.order.iter().position(|&c| if pinned(target) { !pinned(c) } else { c == target }).unwrap_or(0);
        self.order.retain(|&c| c != column);
        self.order.insert(to.min(self.order.len()), column);
        self.keep_order(store);
    }

    /// The rows under their heads, as `laid`. Only the rows in view are
    /// drawn.
    pub fn show(&mut self, ui: &mut Ui, p: &Palette, store: &mut Store, laid: &Laid, draw: Draw<R>, look: &mut impl Look<R>) -> RowsDrawn<R> {
        let Laid { widths, name, strip, pinned, rest, lefts, area, head, body, content, bars, pinned_rect, viewport, rows_rect } = laid;
        let (area, head, body, content, bars, pinned_rect, viewport, rows_rect) = (*area, *head, *body, *content, *bars, *pinned_rect, *viewport, *rows_rect);
        let Draw { list, selected, shown, linked, reveal, scroll, arrived } = draw;
        let w = |c: usize| if c == AIRFOIL_COLUMN { *name } else { widths.width[c] };
        let rows = list.rows.len();
        let grid = ui.scope_id().with((self.spec.id, "rows"));
        let mut area_ = egui::ScrollArea::both()
            .id_salt((self.spec.id, "rows"))
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        // Never past the end: an offset asked for beyond it, or left there
        // by fewer rows or narrower columns, would spring back over several
        // frames with nothing drawn.
        let most = (content - viewport.size()).max(egui::Vec2::ZERO);
        let last = self.offsets[0];
        if let Some(x) = self.scroll_to[0].take().or(Some(last.x).filter(|&x| x > most.x)) {
            area_ = area_.horizontal_scroll_offset(x.clamp(0.0, most.x));
        }
        if let Some(y) = self.scroll_to[1].take().or(scroll).or(Some(last.y).filter(|&y| y > most.y)) {
            area_ = area_.vertical_scroll_offset(y.clamp(0.0, most.y));
        }
        let focused = ui.memory(|m| m.has_focus(self.spec.focus()));
        let current = self.focus_place(list, shown);
        let menu = self.menu_place(ui.ctx(), list);
        let mut clicked: Option<(usize, egui::Modifiers)> = None;
        let mut double: Option<usize> = None;
        let mut hovered: Option<usize> = None;
        let mut drawn = egui::Vec2::ZERO;
        let numeric = self.spec.numbers;
        let row_of = |y: f32, offset: f32| row_at(y - body.top() + offset, rows);
        let state = |i: usize, hovered: Option<usize>| (selected.contains(&list.rows[i].0), menu.or(hovered) == Some(i));
        let fill_of = |i: usize, hovered: Option<usize>| row_fill(p, i, state(i, hovered));
        // A row that arrives unfolds: more and more of it shows, and those
        // under it make room.
        let unfolded = crate::motion::arrival(ui.ctx(), grid.with("arrived"), arrived);
        let arriving = arrived.filter(|_| unfolded < 1.0).and_then(|row| list.places.get(&row).copied());
        let top_of = |i: usize| i as f32 * ROW - if arriving.is_some_and(|k| i > k) { ROW * (1.0 - unfolded) } else { 0.0 };
        let shows = |painter: &egui::Painter, i: usize, y: f32| match arriving {
            Some(k) if k == i => painter.with_clip_rect(painter.clip_rect().intersect(Rect::everything_above(y + ROW * unfolded))),
            _ => painter.clone(),
        };
        // A row's ground across the table, scrolled `down`: what shows of it
        // in the pinned part and beside it is one shape.
        let ground = |i: usize, down: f32| {
            let y = body.top() + top_of(i) - down;
            widgets::row_ground(Rect::from_min_max(egui::pos2(rows_rect.left(), y), egui::pos2(rows_rect.right(), y + ROW)))
        };
        let mark = Mark::of(ui, grid, list, selected, shown, |i| ground(i, 0.0));
        let in_view = |down: f32| {
            let first = (down / ROW).floor().max(0.0) as usize;
            first..(((down + viewport.height()) / ROW).ceil().max(0.0) as usize).min(rows)
        };
        let grounds = |painter: &egui::Painter, down: f32, hovered: Option<usize>| {
            row_blocks(painter, in_view(down), rows, |i| ground(i, down), |i| band(p, i));
            mark.paint(painter, p, in_view(down), rows, egui::vec2(0.0, -down), |i| ground(i, down), |i| state(i, hovered));
        };
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
        cells_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let spec = self.spec;
        let scrolled = area_.show_viewport(&mut cells_ui, |ui, visible| {
            scroll_pinned(ui, area, viewport, strip.right());
            drawn = visible.min.to_vec2();
            let (all, _) = ui.allocate_exact_size(content, Sense::hover());
            let response = ui.interact(viewport, grid.with("cells"), Sense::CLICK);
            let over = |r: Rect| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
            hovered = ui.ctx().pointer_hover_pos().filter(|_| over(rows_rect)).and_then(|q| row_of(q.y, drawn.y));
            grounds(ui.painter(), drawn.y, hovered);
            let columns = (lefts.partition_point(|&x| x <= visible.left()).saturating_sub(1))..lefts.partition_point(|&x| x < visible.right()).min(rest.len());
            for i in in_view(drawn.y) {
                let (id, cells) = &list.rows[i];
                let y = all.top() + top_of(i);
                let painter = shows(ui.painter(), i, y);
                for k in columns.clone() {
                    let c = rest[k];
                    let rect = Rect::from_min_size(egui::pos2(all.left() + lefts[k], y), egui::vec2(w(c), ROW));
                    let look = CellLook { p, numeric: numeric(c), inset: 0.0, bold: false, color: p.ink, profile: None };
                    paint_cell(&painter, rect, &cells[c], &look);
                    name_cell(ui, spec, grid.with((id, c)), rect, viewport, &cells[c]);
                }
            }
            // The run to bring into view, along the runs only: within a
            // page of the view just into it with a row's margin; farther a
            // third of the way down the rows.
            if let Some(i) = reveal.filter(|&i| i < rows) {
                let top = i as f32 * ROW;
                let page = visible.height();
                let near = top + ROW >= visible.top() - page && top <= visible.bottom() + page;
                let x = all.left() + visible.center().x;
                let line = if near {
                    Rect::from_min_size(egui::pos2(x, all.top() + top - ROW), egui::vec2(0.0, 3.0 * ROW))
                } else {
                    Rect::from_min_size(egui::pos2(x, all.top() + top - (page / 3.0).floor()), egui::vec2(0.0, 0.0))
                };
                ui.scroll_to_rect(line, if near { None } else { Some(Align::Min) });
            }
            if response.clicked() {
                clicked = response.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y)).map(|i| (i, ui.input(|i| i.modifiers)));
            }
            if response.double_clicked() {
                double = response.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y));
            }
            response
        });
        let offset = scrolled.state.clamped_offset();
        (self.scrolled, self.scrolled_across) = (offset.y, offset.x);
        self.offsets[0] = offset;
        self.hovered_row = hovered.and_then(|i| list.order.get(i).copied());
        // The pinned part: the gutter, Run and Airfoil, scrolled down only.
        let pin = ui.interact(pinned_rect, grid.with("pinned"), Sense::CLICK);
        if pin.clicked() {
            clicked = pin.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y)).map(|i| (i, ui.input(|i| i.modifiers)));
        }
        if pin.double_clicked() {
            double = pin.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y));
        }
        let painter = ui.painter().with_clip_rect(pinned_rect.intersect(ui.clip_rect()));
        grounds(&painter, drawn.y, hovered);
        // The gutter: the shown run's bar at its left edge, the lamp.
        mark.paint_bar(&painter, p, egui::vec2(0.0, -drawn.y), false);
        let mut toggle: Option<(R, bool)> = None;
        // The chevron the folders' menu is asked for on.
        let mut fold_menu = None;
        for i in in_view(drawn.y) {
            let (id, cells) = &list.rows[i];
            let y = body.top() + top_of(i) - drawn.y;
            let painter = shows(&painter, i, y);
            if let Some(lamp) = look.lamp(i) {
                lamp.glyph().paint_lamp(&painter, p, egui::pos2(pinned_rect.left() + size::GUTTER - size::LAMP / 2.0, y + ROW / 2.0));
            }
            // The shown run's own row in bold; a row it stands inside wears
            // the bar only (an airfoil's run count is in pencil).
            let sums_up = look.sums_up(i);
            let own = shown == Some(i) && !sums_up;
            let mut x = pinned_rect.left() + size::GUTTER;
            for &c in pinned {
                let rect = Rect::from_min_size(egui::pos2(x, y), egui::vec2(w(c), ROW));
                x += w(c);
                let mut cell = CellLook { p, numeric: false, inset: 0.0, bold: false, color: p.ink, profile: None };
                let outline;
                let mut cut = None;
                if c == RUN_COLUMN {
                    cell.bold = own;
                    if sums_up {
                        cell.color = p.pencil;
                    }
                    cell.inset = look.inset(i);
                    if let Some((open, tip)) = look.fold(i, false) {
                        // Its chevron stands before its text.
                        let centre = egui::pos2(rect.left() + cell.inset - size::ROW_CHEVRON / 2.0 + size::CELL_PADDING - 2.0, rect.center().y);
                        let hit = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON + size::CONTROL_GAP, ROW)).intersect(pinned_rect);
                        let chevron = row_chevron(ui, &painter, p, fill_of(i, hovered).unwrap_or(p.sheet), grid.with(("open_row", id)), hit, centre, ROW - size::CONTROL_GAP, open, &tip);
                        if chevron.secondary_clicked() {
                            fold_menu = Some(*id);
                        }
                        if chevron.clicked() {
                            toggle = Some((*id, !open));
                        }
                    }
                } else if c == AIRFOIL_COLUMN {
                    outline = look.profile(i);
                    if let Some(outline) = outline.as_deref() {
                        cell.profile = Some((outline, if own { p.ink } else { p.pencil }));
                        let [pw, ph] = size::PROFILE;
                        let box_ = Rect::from_min_size(egui::pos2(rect.left() + size::CELL_PADDING, rect.center().y - ph / 2.0), egui::vec2(pw, ph)).intersect(pinned_rect);
                        if box_.width() > 0.0 && box_.height() > 0.0 {
                            ui.interact(box_, grid.with(("profile", id)), Sense::hover()).on_hover_text(crate::profiles::tip());
                        }
                    }
                    let room = rect.width() - CELL_EXTRA - if outline.is_some() { size::PROFILE[0] + size::CELL_PADDING } else { 0.0 };
                    let (whole, text) = &cells[c];
                    cut = Some((whole.clone(), widgets::elided(ui, text, &FontId::proportional(typeface::BASE), room))).filter(|cell| cell.1 != *text);
                }
                paint_cell(&painter, rect, cut.as_ref().unwrap_or(&cells[c]), &cell);
                if let Some(name) = name_cell(ui, spec, grid.with((id, c)), rect, pinned_rect, &cells[c]).filter(|_| cut.is_some()) {
                    name.on_hover_text(&cells[c].1);
                }
            }
        }
        // The focus row: its focus border, while the table has the keys. The
        // linked row: its outline over that.
        let over = ui.painter().with_clip_rect(rows_rect.intersect(ui.clip_rect()));
        if let Some(i) = current.filter(|_| focused) {
            over.add(widgets::focus_border(p, ground(i, drawn.y), widgets::control_radius(), fill_of(i, hovered).unwrap_or(p.sheet)));
        }
        if let Some(i) = linked {
            over.add(linked_border(p, ground(i, drawn.y)));
        }
        // The heads: the gutter's and the pinned ones, then the others as
        // far as they are scrolled sideways.
        let mut asked = None;
        let mut run_head = (Rect::NOTHING, Rect::NOTHING);
        let mut x = area.left() + size::GUTTER;
        self.lamps_head(ui, p, Rect::from_min_max(head.min, egui::pos2(x, head.bottom())));
        for &c in pinned {
            let rect = Rect::from_min_size(egui::pos2(x, head.top()), egui::vec2(w(c), HEAD));
            x += w(c);
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            let clip = rect.intersect(Rect::from_min_max(head.min, egui::pos2(pinned_rect.right(), head.bottom())));
            cell.set_clip_rect(clip.intersect(ui.clip_rect()));
            // The Run head's name over the rows' names, after the room of
            // their chevrons.
            let inset = if c == RUN_COLUMN { widths.run_head } else { 0.0 };
            if c == RUN_COLUMN {
                run_head = (rect, clip);
            }
            asked = self.head_cell(&mut cell, p, store, c, false, numeric(c), inset, &widths.heads[c]).or(asked);
        }
        let scrolled_heads = Rect::from_min_max(egui::pos2(viewport.left(), head.top()), egui::pos2(viewport.right(), head.bottom()));
        for (k, &c) in rest.iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(viewport.left() + lefts[k] - drawn.x, head.top()), egui::vec2(w(c), HEAD));
            if !rect.intersects(scrolled_heads) {
                continue;
            }
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(scrolled_heads.intersect(ui.clip_rect()));
            asked = self.head_cell(&mut cell, p, store, c, false, numeric(c), 0.0, &widths.heads[c]).or(asked);
        }
        self.drop_head(ui.ctx(), store, false);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        // The scroll bars: the ruler down the right, a bar along the bottom.
        if bars[1] {
            let track = Rect::from_min_max(egui::pos2(body.right() - size::SCROLL_BAR, viewport.top()), egui::pos2(body.right(), viewport.bottom()));
            let marks = list.ruler_marks(selected, shown, widgets::thumb_track(track, false).height());
            if let Some(to) = widgets::overview_ruler(ui, p, grid.with("ruler"), track, offset.y, viewport.height(), rows, ROW, &marks) {
                self.scroll_to[1] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        if bars[0] {
            // Along the whole box, under the pinned columns too, so that
            // scrolled to the start its thumb starts at the box's edge.
            let track = Rect::from_min_max(egui::pos2(body.left(), viewport.bottom()), egui::pos2(viewport.right(), body.bottom()));
            if let Some(to) = widgets::scroll_bar(ui, p, grid.with("across"), track, offset.x, content.x, viewport.width(), true) {
                self.scroll_to[0] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        let below = (body.top() + rows as f32 * ROW - drawn.y).clamp(body.top(), area.bottom());
        RowsDrawn {
            responses: vec![scrolled.inner, pin],
            clicked,
            double,
            toggle,
            fold_menu,
            head: asked,
            offset: egui::vec2(offset.x, offset.y),
            run_head,
            rest: Rect::from_min_max(egui::pos2(area.left(), below), area.max),
            place: Place::Down { top: body.top() - drawn.y, rows },
        }
    }

    /// What a screen reader calls the head of `column`: "Degree column,
    /// sorted ascending, filtered".
    fn head_name(&self, column: usize) -> String {
        let sort = match self.sort {
            (c, _) if c != column => "none",
            (_, true) => "up",
            (_, false) => "down",
        };
        let filtered = if self.filters.excluded.contains_key(&column) { "yes" } else { "no" };
        i18n::tf("runlog-head-name", &[("column", (self.spec.label)(column).into()), ("sort", sort.into()), ("filtered", filtered.into())])
    }

    /// The head of the gutter: no name, so its funnel always shows, in
    /// pencil until it filters or is pointed at. A click, Enter or Space
    /// opens the filter of the lamps; sorted by them, the triangle stands
    /// under the funnel.
    fn lamps_head(&mut self, ui: &Ui, p: &Palette, rect: Rect) {
        let Some(column) = self.spec.lamps else { return };
        let filtered = self.filters.excluded.contains_key(&column);
        let response = ui.interact(rect, self.spec.head_id(column), Sense::click());
        let open = self.popup.as_ref().is_some_and(|popup| popup.column == column);
        let block = rect.shrink2(egui::vec2(0.0, size::TRACK_INSET));
        let lit = open || response.hovered();
        if lit {
            ui.painter().rect_filled(block, widgets::control_radius(), p.selected);
            self.shaded = Some((column, block));
        }
        let sorted = (self.sort.0 == column).then_some(self.sort.1);
        let lift = if sorted.is_some() { size::SORT_TRIANGLE / 2.0 + 1.0 } else { 0.0 };
        let glyph = if filtered { Glyph::FilterFilled } else { Glyph::Filter };
        glyph.paint(ui.painter(), block.center() - egui::vec2(0.0, lift), size::GLYPH, if filtered || lit { p.ink } else { p.pencil });
        if let Some(ascending) = sorted {
            let glyph = if ascending { Glyph::SortUp } else { Glyph::SortDown };
            glyph.paint(ui.painter(), egui::pos2(block.center().x, block.bottom() - size::SORT_TRIANGLE), size::GLYPH, p.ink);
        }
        if response.has_focus() {
            ui.painter().add(widgets::focus_border(p, block, widgets::control_radius(), if lit { p.selected } else { p.sheet }));
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, self.head_name(column)));
        if response.on_hover_text((self.spec.help)(column)).clicked() {
            self.toggle_popup(column, rect);
        }
    }

    /// A column's head (in the Columns view, a row's name): its name on up to two
    /// lines (Base ink; over numbers at the right, where the numbers end),
    /// the sort triangle after it (over numbers, before it), a 1-point rule
    /// at its right, and the funnel in its box at its right end, under the
    /// pointer and always while the column is filtered. Hover fills it. A
    /// click, Enter or Space sorts by the column; on the funnel, or Alt+Down,
    /// opens its filter; a drag moves the column; the context menu has the
    /// rest. With the keys, a ring inside it. Its name stands `inset` in.
    #[allow(clippy::too_many_arguments)]
    pub fn head_cell(&mut self, ui: &mut Ui, p: &Palette, store: &mut Store, column: usize, vertical: bool, numeric: bool, inset: f32, lines: &[String]) -> Option<HeadAsked> {
        let mut asked = None;
        let filtered = self.filters.excluded.contains_key(&column);
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let response = ui.interact(rect, self.spec.head_id(column), Sense::click_and_drag());
        self.sections.push((column, rect));
        let pinned = [RUN_COLUMN, AIRFOIL_COLUMN].contains(&column);
        // Where its drop-down opens: under it, in the Columns view right of
        // the row's name.
        let anchor = if vertical { Rect::from_min_size(rect.right_top(), egui::Vec2::ZERO) } else { rect };
        if response.dragged_by(egui::PointerButton::Primary) && !pinned {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        // Its fill, a little inside it; a row's name as the rows' fills.
        let margin = if vertical { egui::vec2(size::ROW_INSET, 0.0) } else { egui::Vec2::splat(size::TRACK_INSET) };
        let block = Rect::from_min_max(rect.min + margin, rect.max - egui::vec2(size::TRACK_INSET, margin.y));
        let button = Rect::from_min_max(egui::pos2(block.right() - size::FUNNEL_BOX, block.top()), block.max);
        let hovered = response.hovered() && !response.dragged();
        let over = hovered && response.hover_pos().is_some_and(|q| q.x >= button.left());
        let open = self.popup.as_ref().is_some_and(|popup| popup.column == column);
        let mut ground = p.sheet;
        if response.is_pointer_button_down_on() && !over {
            ground = p.selected;
        } else if hovered {
            ground = p.hover;
        }
        if ground != p.sheet {
            ui.painter().rect_filled(block, widgets::control_radius(), ground);
        }
        if over || open {
            ground = p.selected;
            ui.painter().rect_filled(button, egui::CornerRadius::same(size::CONTROL_RADIUS), p.selected);
            self.shaded = Some((column, button));
        }
        let font = FontId::proportional(typeface::BASE);
        let line = typeface::BASE_LINE;
        let sorted = (self.sort.0 == column).then_some(self.sort.1);
        // Over numbers the text ends where they do.
        let text_right = rect.right() - NUMBER_RIGHT;
        // Two lines stand in the middle of the head; one stands where the
        // second would, so the heads of a row share their last line.
        let n = lines.len() as f32;
        let top = if vertical { rect.center().y - line * n / 2.0 } else { rect.center().y + line * (1.0 - n) };
        let last = top + line * (n - 0.5);
        let mut widest: f32 = 0.0;
        let mut last_left = rect.left();
        for (k, text) in lines.iter().enumerate() {
            let y = top + line * (k as f32 + 0.5);
            let galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), p.ink);
            widest = widest.max(galley.size().x);
            let x = if numeric { text_right - galley.size().x } else { rect.left() + size::CELL_PADDING + inset };
            last_left = x;
            ui.painter().galley(egui::pos2(x, y - galley.size().y / 2.0), galley, p.ink);
        }
        if let Some(ascending) = sorted {
            // On the last line: after the name, or over numbers before it.
            let x = if numeric { last_left - size::CONTROL_GAP - size::SORT_TRIANGLE } else { rect.left() + size::CELL_PADDING + inset + widest + size::CONTROL_GAP };
            let glyph = if ascending { Glyph::SortUp } else { Glyph::SortDown };
            glyph.paint(ui.painter(), egui::pos2(x + size::SORT_TRIANGLE / 2.0, last), size::GLYPH, p.ink);
        }
        if filtered || hovered || open {
            let glyph = if filtered { Glyph::FilterFilled } else { Glyph::Filter };
            glyph.paint(ui.painter(), button.center(), size::GLYPH, p.ink);
        }
        if !vertical {
            let divider = egui::Rangef::new(rect.center().y - size::HEAD_DIVIDER / 2.0, rect.center().y + size::HEAD_DIVIDER / 2.0);
            ui.painter().vline(rect.right() - 0.5, divider, egui::Stroke::new(1.0, p.rule));
        }
        if response.has_focus() {
            ui.painter().add(widgets::focus_border(p, block, widgets::control_radius(), ground));
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, Key::ArrowDown)) {
                self.open_popup(column, anchor);
            }
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, self.head_name(column))
        });
        let tooltip = (self.spec.help)(column);
        let response = if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) };
        if response.clicked() {
            let x = response.interact_pointer_pos().map_or(0.0, |q| q.x);
            if x >= button.left() {
                self.toggle_popup(column, anchor);
            } else {
                asked = Some(self.sort_by(column));
            }
        }
        match menu::popup(egui::Popup::context_menu(&response), p, || self.head_menu(Menu::new(), column, anchor)) {
            Some(does) => does(self, store).or(asked),
            None => asked,
        }
    }

    /// Sorts by `column`, or where the table is sorted by it already, the
    /// other way round.
    fn sort_by(&mut self, column: usize) -> HeadAsked {
        let (by, ascending) = self.sort;
        self.sort = (column, by != column || !ascending);
        HeadAsked::Changed
    }

    /// The menu of the Columns view's corner, which stands for the head of
    /// the run numbers, whose own row holds the numbers: to sort by them,
    /// as a click on another column's name does, the filter of the lamps,
    /// which have no row, and what a head's menu has.
    fn corner_menu(&self, corner: Rect) -> Menu<GridAct<R>> {
        let column = i18n::clause((self.spec.label)(RUN_COLUMN));
        let mut menu: Menu<GridAct<R>> = Menu::new().item(i18n::tf("runlog-sort-by", &[("column", column.into())]), "", Box::new(|grid, _| Some(grid.sort_by(RUN_COLUMN))));
        if let Some(lamps) = self.spec.lamps {
            menu = menu.item((self.spec.help)(lamps), "", Box::new(move |grid, _| {
                grid.open_popup(lamps, corner);
                None
            }));
        }
        self.head_menu(menu.rule(), RUN_COLUMN, corner)
    }

    /// `menu` with the items of the menu of `column`'s head, whose
    /// drop-down opens at `anchor`.
    fn head_menu(&self, mut menu: Menu<GridAct<R>>, column: usize, anchor: Rect) -> Menu<GridAct<R>> {
        if self.spec.plotted {
            menu = menu
                .item(i18n::s("runlog-plot-as-x"), "", Box::new(move |_, _| Some(HeadAsked::PlotAsX(column))))
                .item(i18n::s("runlog-plot-as-y"), "", Box::new(move |_, _| Some(HeadAsked::PlotAsY(column))))
                .rule();
        }
        let menu = menu.item(i18n::s("runlog-filter-column"), "", Box::new(move |grid, _| {
            grid.open_popup(column, anchor);
            None
        }))
        .item(i18n::s("menu-clear-filters"), "", Box::new(|grid, _| {
            grid.filters.clear();
            Some(HeadAsked::Changed)
        }))
        .why_not(self.filters.clear_why_not())
        .rule()
        .item(i18n::s("runlog-hide-column"), "", Box::new(move |grid, store| {
            grid.set_hidden(store, column, true);
            None
        }))
        .why_not(always_shows(column))
        .tip(i18n::s("runlog-shown-columns-again"))
        .submenu(i18n::s("menu-shown-columns"), self.shown_columns_menu());
        self.with_reset(menu)
    }

    /// The menu Shown columns (Runs', a head's): the columns in their first
    /// order, each shown or hidden, the menu staying open, scrolled where the
    /// window is too low for them all, and under them Reset column order,
    /// always in view.
    pub fn shown_columns_menu(&self) -> Menu<GridAct<R>> {
        let columns = (self.spec.order)().into_iter().fold(Menu::new(), |menu: Menu<GridAct<R>>, column| {
            let shows = !self.hidden.contains(&column);
            let hide = Box::new(move |grid: &mut Grid<R>, store: &mut Store| {
                grid.set_hidden(store, column, shows);
                None
            });
            menu.item((self.spec.label)(column).replace('&', "&&"), "", hide).check(shows).why_not(always_shows(column))
        });
        self.with_reset(columns.list().rule())
    }

    /// `menu` with Reset column order.
    fn with_reset(&self, menu: Menu<GridAct<R>>) -> Menu<GridAct<R>> {
        menu.item(i18n::s("menu-reset-column-order"), "", Box::new(|grid, store| {
            grid.reset_order(store);
            None
        }))
        .tip(i18n::s(self.spec.texts.reset_tip))
    }

    /// The tokens before the filter field, `folded` of the first in one
    /// "3 more"; true when a filter changed.
    pub fn filter_tokens(&mut self, ui: &mut Ui, p: &Palette, tokens: &[Token], folded: usize) -> bool {
        let mut changed = false;
        if folded > 0 {
            let list: Vec<&str> = tokens[..folded].iter().map(Token::text).collect();
            widgets::token(ui, p, &more_text(folded), false, &list.join("\n"));
        }
        for token in &tokens[folded..] {
            let tip = match token {
                Token::Not => i18n::s(self.spec.texts.not_tip),
                Token::Column(..) => i18n::s("runlog-token-column-tip"),
                Token::Comparison(..) => i18n::s(self.spec.texts.comparison_tip),
            };
            let (chip, removed) = widgets::token(ui, p, token.text(), true, tip);
            match token {
                Token::Not if removed || chip.clicked() => {
                    self.filters.invert = false;
                    changed = true;
                }
                Token::Column(c, _) if removed => {
                    self.filters.excluded.remove(c);
                    self.filters.said.remove(c);
                    changed = true;
                }
                Token::Column(c, _) if chip.clicked() => {
                    let anchor = Rect::from_min_size(chip.rect.left_bottom(), egui::Vec2::ZERO);
                    self.toggle_popup(*c, anchor);
                }
                Token::Comparison(i, _) if removed || chip.clicked() => {
                    let term = self.filters.comparisons.remove(*i);
                    if chip.clicked() {
                        // Back into the field, to be edited.
                        let text = &mut self.filters.text;
                        *text = format!("{} {text}", comparison_text(&term)).trim_end().to_string();
                        self.focus_filter = true;
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }

    /// The filter field and its "not" icon; true when the filter changed.
    /// Enter returns to the log, the field's bare comparisons becoming
    /// tokens; Esc empties the field, and from an empty field returns to
    /// the log; Backspace pressed at its start, not held on from the text,
    /// removes the last token.
    pub fn filter_field(&mut self, ui: &mut Ui, p: &Palette) -> bool {
        let mut changed = false;
        let tip = i18n::tf(self.spec.texts.filter_tip, &[("number", number(9.5, ".1f").into())]);
        let width = (ui.available_width() - size::CONTROL_HEIGHT - size::CONTROL_GAP).max(size::FIELD_MIN_WIDTH);
        let before = self.filters.text.clone();
        let (edit, cleared) = widgets::clearable_field(ui, p, &format!("{}_filter", self.spec.id), &mut self.filters.text, width, i18n::s(self.spec.texts.filter_hint));
        self.filter_id = Some(edit.id);
        if std::mem::take(&mut self.focus_filter) {
            edit.request_focus();
        }
        changed |= edit.changed();
        if cleared {
            self.filters.text.clear();
            changed = true;
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        let backspace = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Backspace, pressed: true, repeat: false, .. })));
        if edit.lost_focus() && enter {
            let (comparisons, rest) = split_comparisons(&self.filters.text);
            if !comparisons.is_empty() {
                self.filters.comparisons.extend(comparisons);
                self.filters.text = rest;
                changed = true;
            }
            // The Enter is the field's: the log it returns to does not take
            // it as its own (loading a run's settings).
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            ui.memory_mut(|m| m.request_focus(self.spec.focus()));
        } else if edit.lost_focus() && escape {
            if self.filters.text.is_empty() {
                ui.memory_mut(|m| m.request_focus(self.spec.focus()));
            } else {
                self.filters.text.clear();
                changed = true;
                edit.request_focus();
            }
        } else if backspace && edit.has_focus() && self.filters.text == before {
            // (A Backspace that deleted nothing was at the start.)
            let at_start = self.filters.text.is_empty()
                || egui::TextEdit::load_state(ui.ctx(), edit.id)
                .and_then(|s| s.cursor.char_range())
                .is_none_or(|r| r.primary.index.0 == 0 && r.secondary.index.0 == 0);
            if at_start {
                changed |= self.remove_last_token();
            }
        }
        edit.on_hover_text(tip);
        let invert = self.filters.invert;
        let tip = i18n::s(self.spec.texts.invert_tip);
        if widgets::named_icon_toggle(ui, p, Glyph::InvertFilter, true, invert, i18n::s("runlog-invert"), tip).clicked() {
            self.filters.invert = !invert;
            changed = true;
        }
        changed
    }

    /// Removes the last token of the top row: a comparison, else the last
    /// column filter, else Not. True when one went.
    fn remove_last_token(&mut self) -> bool {
        let filters = &mut self.filters;
        if filters.comparisons.pop().is_some() {
            return true;
        }
        let last = self.order.iter().rev().chain(&self.spec.lamps).copied().find(|c| filters.excluded.contains_key(c));
        if let Some(c) = last {
            filters.excluded.remove(&c);
            filters.said.remove(&c);
            return true;
        }
        std::mem::replace(&mut filters.invert, false)
    }

    /// The current row's place in `order` when it is to be brought into view.
    pub fn take_reveal(&mut self, order: &[R]) -> Option<usize> {
        let current = self.current;
        std::mem::take(&mut self.reveal).then(|| order.iter().position(|row| Some(*row) == current)).flatten()
    }

    /// Opens the drop-down of column `column`'s filter under `anchor`.
    pub fn open_popup(&mut self, column: usize, anchor: Rect) {
        let excluded = self.filters.excluded.get(&column).cloned().unwrap_or_default();
        self.popup = Some(ColumnPopup { column, excluded, condition: String::new(), anchor, drawn: false, left_for: None, focused: false, values: None });
    }

    /// A click on the funnel or the token of `column`: opens its drop-down,
    /// or closes it where it is open. The click's press, being outside the
    /// open drop-down, has closed that already, unless the release is of the
    /// same frame: then [`Self::show_popup`] closes it, and opens this one.
    fn toggle_popup(&mut self, column: usize, anchor: Rect) {
        if let Some(popup) = self.popup.as_mut() {
            popup.left_for = Some((popup.column != column).then_some((column, anchor)));
        } else if self.closed_by_press != Some(column) {
            self.open_popup(column, anchor);
        }
    }

    /// The column whose drop-down is open and whose values are to be
    /// counted anew: the project (`stamp`) or the filters changed.
    pub fn popup_asks(&self, stamp: u64) -> Option<usize> {
        let popup = self.popup.as_ref()?;
        let counted = popup.values.as_ref().is_some_and(|(s, f, _)| *s == stamp && *f == self.filters);
        (!counted).then_some(popup.column)
    }

    /// The values of the open drop-down's column, counted at `stamp`
    /// ([`values`]).
    pub fn popup_counted(&mut self, stamp: u64, values: Vec<Value>) {
        let Some(popup) = self.popup.as_mut() else { return };
        // A filter a condition set shows the values it rules out now
        // unchecked, those of runs added since it was set too.
        if let Some(condition) = self.filters.said.get(&popup.column) {
            let terms = parse_filter(condition);
            let out = values.iter().filter(|v| !terms.iter().all(|t| v.holds(t)));
            popup.excluded.extend(out.map(|v| v.key().to_string()));
        }
        popup.values = Some((stamp, self.filters.clone(), Rc::new(values)));
    }

    /// Applies the popup's exclusions to the column filter. A filter a
    /// condition set stays while the condition rules nothing out yet: it
    /// applies to the runs to come. Whether the filter changed.
    fn apply_popup(&mut self) -> bool {
        let Some(popup) = &self.popup else { return false };
        let filters = &mut self.filters;
        let wanted = (!popup.excluded.is_empty() || filters.said.contains_key(&popup.column)).then(|| popup.excluded.clone());
        if filters.excluded.get(&popup.column) == wanted.as_ref() {
            return false;
        }
        match wanted {
            Some(excluded) => filters.excluded.insert(popup.column, excluded),
            None => filters.excluded.remove(&popup.column),
        };
        true
    }

    /// The column popup (design language, The log): 300 wide under its head. A
    /// header with the column's name, Sort up, Sort down and Clear filter; the
    /// condition, focused, with its syntax under it; Keep matching and Add
    /// matching; "All values" with its count; the values with theirs. `airfoil`
    /// gives the profile beside an airfoil's name. Whether the filters or the
    /// sort changed. Its values are counted first ([`Self::popup_asks`]).
    pub fn show_popup(&mut self, ctx: &egui::Context, p: &Palette, mut airfoil: impl FnMut(AirfoilKey) -> Option<Outline>) -> bool {
        let Some(popup) = &self.popup else { return false };
        let Some((_, _, values)) = popup.values.clone() else { return false };
        let column = popup.column;
        let width = size::COLUMN_POPUP_WIDTH;
        let inner = width - 2.0 * size::INSET;
        let screen = ctx.content_rect();
        let anchor = popup.anchor;
        let x = if anchor.left() + width > screen.right() { anchor.right().min(screen.right()) - width } else { anchor.left() };
        let position = egui::pos2(x.max(screen.left()), anchor.bottom());
        let left_for = popup.left_for;
        let mut close = left_for.is_some();
        let mut sort = None;
        let filtered = self.filters.excluded.contains_key(&column);
        let mut said = self.filters.said.get(&column).cloned();
        let area = egui::Area::new(egui::Id::unique("column_popup")).order(egui::Order::Foreground).fixed_pos(position).show(ctx, |ui| {
            let frame = widgets::popover_frame(ui.style(), size::INSET);
            frame.show(ui, |ui| {
                ui.set_width(inner);
                ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
                // The header: the name, Sort up, Sort down; Clear filter at
                // the right.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let name = RichText::new((self.spec.label)(column)).font(crate::fonts::bold_id(typeface::BASE)).color(p.ink);
                    ui.add(egui::Label::new(name).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let tip = i18n::s("runlog-clear-column-filter-tip");
                        let on = filtered || !self.popup.as_ref().unwrap().excluded.is_empty();
                        if widgets::named_icon_button(ui, p, Glyph::ClearFilter, on, i18n::s("runlog-clear-filter"), tip).clicked() {
                            let popup = self.popup.as_mut().unwrap();
                            popup.excluded.clear();
                            popup.condition.clear();
                            said = None;
                            close = true;
                        }
                        ui.add_space(size::LABEL_GAP);
                        if widgets::named_icon_button(ui, p, Glyph::SortDown, true, i18n::s("runlog-sort-descending"), i18n::s("log-sort-desc-tip")).clicked() {
                            sort = Some(false);
                        }
                        if widgets::named_icon_button(ui, p, Glyph::SortUp, true, i18n::s("runlog-sort-ascending"), i18n::s("log-sort-asc-tip")).clicked() {
                            sort = Some(true);
                        }
                    });
                });
                let popup = self.popup.as_mut().unwrap();
                let tip = i18n::s("log-condition-tip");
                let (edit, cleared) = widgets::clearable_field(ui, p, "popup_condition", &mut popup.condition, inner, i18n::s("runlog-condition"));
                let edit = edit.on_hover_text(tip);
                // Focused on opening: asked again until it has the keys (the
                // popup's first frame only sizes it, and drops a request).
                if !popup.focused {
                    if edit.has_focus() {
                        popup.focused = true;
                    } else {
                        edit.request_focus();
                    }
                }
                ui.add_space(-size::CONTROL_GAP + 1.0);
                ui.label(RichText::new(i18n::s("runlog-condition-examples")).size(typeface::MICRO).color(p.pencil));
                let terms: Vec<Term> = parse_filter(&popup.condition);
                let matches = |v: &Value| terms.iter().all(|t| v.holds(t));
                let ruled_out: BTreeSet<String> =
                    if terms.is_empty() { BTreeSet::new() } else { values.iter().filter(|v| !matches(v)).map(|v| v.key().to_string()).collect() };
                // The clear button keeps what the condition showed, then empties it.
                if cleared {
                    popup.keep(false, &mut said);
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                // Enter elsewhere in the popup closes it.
                if ui.input(|i| i.key_pressed(Key::Enter)) && !edit.has_focus() && !edit.lost_focus() {
                    close = true;
                }
                if enter {
                    let shift = ui.input(|i| i.modifiers.shift);
                    popup.keep(shift, &mut said);
                }
                let half = (inner - size::CONTROL_GAP) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                    ui.add_enabled_ui(!terms.is_empty(), |ui| {
                        let keep_tip = i18n::s("runlog-keep-matching-tip");
                        if widgets::push_button_sized(ui, p, true, i18n::s("runlog-keep-matching"), half).tip(keep_tip).clicked() {
                            popup.keep(false, &mut said);
                        }
                        let add_tip = i18n::s("runlog-add-matching-tip");
                        if widgets::push_button_sized(ui, p, true, i18n::s("runlog-add-matching"), half).tip(add_tip).clicked() {
                            popup.keep(true, &mut said);
                        }
                    });
                });
                let shown_excluded: BTreeSet<String> = popup.excluded.union(&ruled_out).cloned().collect();
                let all = shown_excluded.is_empty();
                let none = values.iter().all(|v| shown_excluded.contains(v.key()));
                let total: usize = values.iter().map(|v| v.count).sum();
                let count_at = |ui: &Ui, row: Rect, n: usize| {
                    ui.painter().text(egui::pos2(row.right() - size::CELL_PADDING, row.center().y), egui::Align2::RIGHT_CENTER, grouped(n), FontId::proportional(typeface::BASE), p.pencil);
                };
                let (row, _) = ui.allocate_exact_size(egui::vec2(inner, ROW), Sense::hover());
                let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(egui::vec2(size::CONTROL_GAP + 2.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
                let mut every = all;
                if widgets::tristate_checkbox(&mut cell, p, &mut every, !all && !none, i18n::s("runlog-all-values")).changed() {
                    popup.keep(false, &mut said);
                    if popup.excluded.is_empty() {
                        popup.excluded = values.iter().map(|v| v.key().to_string()).collect();
                    } else {
                        popup.excluded.clear();
                    }
                    said = None;
                }
                count_at(ui, row, total);
                // The values in a framed list, ten rows before it scrolls.
                let rows = values.len().clamp(1, size::POPUP_VALUES) as f32;
                let (list, _) = ui.allocate_exact_size(egui::vec2(inner, rows * ROW + 4.0), Sense::hover());
                let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
                ui.painter().rect(list, radius, p.field, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink(2.0)));
                inside.spacing_mut().item_spacing.y = 0.0;
                let area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                widgets::scrolled_controls(&mut inside, area, ROW, values.len(), |ui, k| {
                    let v = &values[k];
                    let mut checked = !shown_excluded.contains(v.key());
                    let text = if v.text.is_empty() { self.spec.empty_text(column) } else { v.text.as_str() };
                    let color = if ruled_out.contains(v.key()) { p.pencil } else { p.ink };
                    let (row, hover) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), Sense::hover());
                    if hover.hovered() {
                        ui.painter().rect_filled(row, egui::CornerRadius::same(size::INNER_RADIUS), p.raised);
                    }
                    let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(egui::vec2(size::CONTROL_GAP, 0.0))).layout(Layout::left_to_right(Align::Center)));
                    // The count at the right, before it the profile;
                    // the name has the room these leave.
                    let count = crate::fonts::layout_width(ui, &grouped(v.count), &FontId::proportional(typeface::BASE));
                    let mut end = row.right() - size::CELL_PADDING - count - size::LABEL_GAP;
                    let profile = v.airfoil.filter(|_| column == AIRFOIL_COLUMN).and_then(&mut airfoil).map(|outline| {
                        let [pw, ph] = size::PROFILE;
                        let at = Rect::from_min_size(egui::pos2(end - pw, row.center().y - ph / 2.0), egui::vec2(pw, ph));
                        end = at.left() - size::LABEL_GAP;
                        (outline, at)
                    });
                    // A warning's lamp, where the profile would be.
                    let lamp = Attention::ALL.into_iter().find(|lamp| self.spec.lamps == Some(column) && lamp.label() == v.text);
                    if let Some(lamp) = lamp {
                        lamp.glyph().paint_lamp(ui.painter(), p, egui::pos2(end - size::LAMP / 2.0, row.center().y));
                        end -= size::LAMP + size::LABEL_GAP;
                    }
                    let most = end - cell.cursor().left();
                    if widgets::cut_checkbox(&mut cell, p, &mut checked, RichText::new(text).color(color), most).changed() {
                        popup.keep(false, &mut said);
                        if checked {
                            popup.excluded.remove(v.key());
                        } else {
                            popup.excluded.insert(v.key().to_string());
                        }
                        said = None;
                    }
                    count_at(ui, row, v.count);
                    if let Some((outline, at)) = profile {
                        crate::profiles::paint(ui.painter(), at, &outline, p.pencil);
                    }
                });
            });
        });
        let rect = area.response.rect;
        // A press before the drop-down was first drawn, as that of a click
        // in one frame that opened it, is not one outside it.
        let drawn = self.popup.as_mut().is_some_and(|popup| std::mem::replace(&mut popup.drawn, true));
        let clicked_outside = drawn && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !rect.contains(q)));
        let escape = ctx.input(|i| i.key_pressed(Key::Escape));
        let close = close || clicked_outside || sort.is_some();
        let popup = self.popup.as_mut().unwrap();
        // Closing keeps the condition typed; Esc drops it.
        if close && !escape {
            popup.keep(false, &mut said);
        }
        if clicked_outside {
            self.closed_by_press = Some(column);
        }
        let mut changed = self.filters.said.get(&column) != said.as_ref();
        match said {
            Some(condition) => self.filters.said.insert(column, condition),
            None => self.filters.said.remove(&column),
        };
        if let Some(ascending) = sort {
            self.sort = (column, ascending);
            changed = true;
        }
        changed |= self.apply_popup();
        if close || escape {
            self.popup = None;
        }
        if let Some((column, anchor)) = left_for.flatten() {
            self.open_popup(column, anchor);
        }
        changed
    }

    /// The sentence of a table without rows (`text`) in `rect`, and where
    /// filters hide them (`clear`) the button that clears them; each only
    /// where it stands whole in `rect`, the sentence first. Whether the
    /// button was clicked.
    pub fn empty_state(&mut self, ui: &mut Ui, p: &Palette, rect: Rect, text: &str, clear: bool) -> bool {
        if rect.height() < 1.0 || rect.width() < 1.0 {
            return false;
        }
        let lift = (size::CONTROL_HEIGHT + size::LABEL_GAP) / 2.0;
        let button = Rect::from_center_size(rect.center() + egui::vec2(0.0, lift + size::LABEL_GAP), egui::vec2(0.0, size::CONTROL_HEIGHT));
        let clear = clear && button.bottom() <= rect.bottom();
        let lift = if clear { lift } else { 0.0 };
        crate::plots::centred_hint(ui, rect.translate(egui::vec2(0.0, -lift)), rect, text, p.pencil, size::INSET);
        if clear {
            let label = &i18n::unmarked("menu-clear-filters");
            let width = widgets::push_button_width(ui, label);
            let at = Rect::from_center_size(button.center(), egui::vec2(width, size::CONTROL_HEIGHT));
            let mut button = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Center)));
            button.set_clip_rect(rect.intersect(ui.clip_rect()));
            if widgets::push_button(&mut button, p, true, label).on_hover_text(crate::i18n::s("log-clear-filters-tip")).clicked() {
                self.filters.clear();
                return true;
            }
        }
        false
    }
}

/// Where the keys moved to in a table ([`Grid::moved`]), by place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Move {
    /// There, as a click with these modifiers.
    To(usize, egui::Modifiers),
    /// There, the selection left as it is.
    Current(usize),
    /// Selects or deselects the current row.
    Pick(usize),
}

/// The rows of a table with what is worked out from them, kept until what
/// they are made from changes.
pub(crate) struct List<R> {
    pub rows: Vec<(R, Cells)>,
    /// The rows, in table order.
    pub order: Vec<R>,
    /// Where each row is in `order`.
    pub places: HashMap<R, usize>,
    /// Per column: the rows do not all say the same.
    pub differs: Vec<bool>,
    /// How many rows count for it.
    pub compared: usize,
    /// The column filters' tokens, by column.
    pub tokens: BTreeMap<usize, String>,
    /// Rows that need attention, for the ruler's ticks.
    pub attention: Vec<usize>,
    /// The ruler's ticks as drawn, for the selection, the shown row and
    /// the track's height they were worked out for.
    #[allow(clippy::type_complexity)]
    ruler: RefCell<Option<((BTreeSet<R>, Option<usize>, u32), Rc<Vec<RulerMark>>)>>,
    /// The ticks of the rows that need attention, for the track's height:
    /// worked out once, as many as the library has, not again when the
    /// selection moves.
    attention_marks: RefCell<Option<(u32, Rc<Vec<RulerMark>>)>>,
    /// The width of each row's cells (the Run column's in bold), a row
    /// after the other, for a font scale: the columns' widths and the
    /// Columns view's are worked out from them.
    cell_widths: RefCell<Option<(u32, Rc<Vec<f32>>)>>,
    /// Per column: its width as rows and the lines of its head, for a
    /// font scale and whether profiles are drawn; with the heads on up to
    /// two lines, and on one.
    #[allow(clippy::type_complexity)]
    widths: RefCell<[Option<((u32, bool), Rc<Widths>)>; 2]>,
    /// In the Columns view: where each run's column is.
    across: RefCell<Option<(columns::AcrossKey, columns::Across)>>,
}

impl<R: RowKey> List<R> {
    /// The list of `rows`; `compared` says which of them (by place) count
    /// for whether a column's cells differ: a filled one from the filled one
    /// before it, blank ones left out.
    pub fn new(spec: &Spec, rows: Vec<(R, Cells)>, tokens: BTreeMap<usize, String>, compared: impl Fn(usize, &R) -> bool) -> Self {
        let order: Vec<R> = rows.iter().map(|(id, _)| *id).collect();
        let places = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        // In one pass along the rows (each row's cells are together).
        let mut differs = vec![false; spec.columns];
        let mut before: Vec<Option<&str>> = vec![None; spec.columns];
        let mut counted = 0;
        for (_, (_, cells)) in rows.iter().enumerate().filter(|(i, (row, _))| compared(*i, row)) {
            for (c, (_, text)) in cells.iter().enumerate().filter(|(_, cell)| cell.0 != Cell::Blank) {
                differs[c] |= before[c].replace(text).is_some_and(|b| b != text);
            }
            counted += 1;
        }
        List {
            rows,
            order,
            places,
            differs,
            compared: counted,
            tokens,
            attention: Vec::new(),
            ruler: Default::default(),
            attention_marks: Default::default(),
            cell_widths: Default::default(),
            widths: Default::default(),
            across: Default::default(),
        }
    }

    /// The overview ruler's ticks for the rows, the selection, the shown
    /// row and a track `height` tall: worked out when one of them changes
    /// (kept on the list), not on every frame.
    fn ruler_marks(&self, selected: &BTreeSet<R>, shown: Option<usize>, height: f32) -> Rc<Vec<RulerMark>> {
        if let Some((_, marks)) = self.ruler.borrow().as_ref().filter(|((s, w, h), _)| s == selected && *w == shown && *h == height.to_bits()) {
            return marks.clone();
        }
        let attention = self.attention_marks.borrow().as_ref().filter(|(h, _)| *h == height.to_bits()).map(|(_, m)| m.clone());
        let attention = attention.unwrap_or_else(|| {
            let ticks = self.attention.iter().map(|&i| (i, RulerTick::Attention));
            let marks = Rc::new(widgets::ruler_marks(self.rows.len(), height, ticks));
            *self.attention_marks.borrow_mut() = Some((height.to_bits(), marks.clone()));
            marks
        });
        // Each kind's ticks are merged on their own: the selection's and
        // the shown run's follow the attention's.
        let ticks = selected
            .iter()
            .filter_map(|id| self.places.get(id))
            .map(|&i| (i, RulerTick::Selected))
            .chain(shown.map(|i| (i, RulerTick::Shown)));
        let mut marks = attention.as_ref().clone();
        marks.extend(widgets::ruler_marks(self.rows.len(), height, ticks));
        let marks = Rc::new(marks);
        *self.ruler.borrow_mut() = Some(((selected.clone(), shown, height.to_bits()), marks.clone()));
        marks
    }

    /// The widths of the rows' cells, if measured.
    #[cfg(test)]
    pub(crate) fn cells_measured(&self) -> Option<Rc<Vec<f32>>> {
        self.cell_widths.borrow().as_ref().map(|(_, w)| w.clone())
    }
}

/// Room a table's rows take before their Run cell's text, and its head
/// before its name: for the chevrons of rows that open.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RunInset {
    pub cells: f32,
    pub head: f32,
}

/// What a row looks like beside its cells. A plain list's rows have no
/// more than a profile.
pub(crate) trait Look<R> {
    /// The lamp in the gutter.
    fn lamp(&self, _i: usize) -> Option<Attention> {
        None
    }

    /// How far its Run cell stands in, in points.
    fn inset(&self, _i: usize) -> f32 {
        0.0
    }

    /// It opens to others, closed or open.
    fn opens(&self, _i: usize) -> bool {
        false
    }

    /// Where it does: whether it is open, and its chevron's tooltip
    /// (`across`: in the Columns view).
    fn fold(&self, _i: usize, _across: bool) -> Option<(bool, String)> {
        None
    }

    /// It sums others up: its Run cell in pencil, and never the shown run's
    /// own row.
    fn sums_up(&self, _i: usize) -> bool {
        false
    }

    /// The airfoil's profile, drawn before its name.
    fn profile(&mut self, _i: usize) -> Option<Outline> {
        None
    }

    /// The items its cell of the listed column ([`Spec::items`]) has, a
    /// line each in the Columns view.
    fn items(&self, _i: usize) -> Vec<String> {
        Vec::new()
    }
}

/// Where a table's parts are in its box.
pub(crate) struct Laid {
    pub widths: Rc<Widths>,
    /// The width of the airfoils' names' column.
    name: f32,
    /// [`Grid::strip`], beside the rows and the bar under them: as tall
    /// whether they have one or not.
    pub strip: Rect,
    pinned: Vec<usize>,
    rest: Vec<usize>,
    /// Where each of `rest` begins, and the last ends.
    lefts: Vec<f32>,
    area: Rect,
    head: Rect,
    pub body: Rect,
    pub content: egui::Vec2,
    /// Whether it scrolls sideways, and down.
    bars: [bool; 2],
    pinned_rect: Rect,
    /// The columns that scroll sideways.
    pub viewport: Rect,
    /// The rows, the pinned columns too.
    pub rows_rect: Rect,
}

impl Laid {
    /// How many whole rows are in view.
    pub fn page(&self) -> usize {
        (self.viewport.height() / ROW).floor().max(1.0) as usize
    }

    /// How far the rows scroll down at most.
    pub fn end(&self) -> f32 {
        (self.content.y - self.viewport.height()).max(0.0)
    }
}

/// A table laid out for this frame: a row, or in the Columns view a column
/// a row of the list.
pub(crate) enum LaidTable {
    Rows(Laid),
    Columns(columns::LaidColumns),
}

impl LaidTable {
    /// How far Page Up and Page Down move ([`Laid::page`]); in the Columns
    /// view a column.
    pub fn page(&self) -> usize {
        match self {
            LaidTable::Rows(laid) => laid.page(),
            LaidTable::Columns(_) => 1,
        }
    }
}

/// How the rows are to be drawn.
pub(crate) struct Draw<'a, R> {
    pub list: &'a List<R>,
    pub selected: &'a BTreeSet<R>,
    /// The row shown on the sheet: its bar, its number in bold.
    pub shown: Option<usize>,
    /// The row outlined from elsewhere: its line on the profile is under the
    /// pointer.
    pub linked: Option<usize>,
    /// The row to bring into view.
    pub reveal: Option<usize>,
    /// How far along the rows to scroll (down; in the Columns view
    /// sideways), where no scroll bar asked.
    pub scroll: Option<f32>,
    /// The row that came last: it unfolds as it comes.
    pub arrived: Option<R>,
}

/// What the rows drawn were asked, and where they are.
pub(crate) struct RowsDrawn<R> {
    /// The cells and the pinned columns, or the Columns view's cells and
    /// heads, for the row menu.
    pub responses: Vec<egui::Response>,
    pub clicked: Option<(usize, egui::Modifiers)>,
    pub double: Option<usize>,
    /// A chevron clicked: open it (or close it).
    pub toggle: Option<(R, bool)>,
    /// A chevron right-clicked.
    pub fold_menu: Option<R>,
    pub head: Option<HeadAsked>,
    pub offset: egui::Vec2,
    /// The Run column's head (in the Columns view the corner), and what of
    /// it shows.
    pub run_head: (Rect, Rect),
    /// Past the rows: below them, in the Columns view right of them.
    pub rest: Rect,
    place: Place,
}

/// Where the rows drawn are in the window.
enum Place {
    /// Rows: where the first begins, and how many there are.
    Down { top: f32, rows: usize },
    /// The Columns view: where the first column begins, and each along them.
    Across { left: f32, lefts: Rc<Vec<f32>> },
}

impl<R> RowsDrawn<R> {
    /// The row under a point.
    pub fn row_at(&self, at: egui::Pos2) -> Option<usize> {
        match &self.place {
            Place::Down { top, rows } => row_at(at.y - top, *rows),
            Place::Across { left, lefts } => columns::column_at(lefts, at.x - left),
        }
    }
}

/// The row `y` down the rows.
fn row_at(y: f32, rows: usize) -> Option<usize> {
    let i = (y / ROW).floor();
    (i >= 0.0 && (i as usize) < rows).then_some(i as usize)
}

/// What an item of a head's menu does; what it asks of the head's view.
pub(crate) type GridAct<R> = Box<dyn FnOnce(&mut Grid<R>, &mut Store) -> Option<HeadAsked>>;

/// Why `column` cannot be hidden: the runs' (or mixes') number always shows.
fn always_shows(column: usize) -> Option<&'static str> {
    (column == RUN_COLUMN).then(|| i18n::s("window-run-column-always"))
}

/// What a head was asked that is its view's to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadAsked {
    /// The sort or a filter changed.
    Changed,
    /// The column as an axis of the runs plot.
    PlotAsX(usize),
    PlotAsY(usize),
}

/// A row's cells with their texts, shared by the tables made of them.
pub(crate) type Cells = Rc<CellRow>;

/// The values rows hold in a column: what the filters know each by
/// ([`CellRow::key`]), and its text.
pub(crate) type Held = BTreeMap<String, String>;

/// The columns' widths and their heads' lines.
pub(crate) struct Widths {
    pub width: Vec<f32>,
    /// What its head takes of it.
    pub least: Vec<f32>,
    pub heads: Vec<Vec<String>>,
    /// A head's width on one line (a row name in the Columns view).
    pub names: Vec<f32>,
    /// How far the Run head's name stands in.
    pub run_head: f32,
}

/// The width of each row's cells as drawn, by row: measured once for the
/// cells it has, so a filter typed, a sort, a row hidden in
/// the Columns view or a run added measures no other row again. A row's
/// widths go with the cells they were measured of (held weakly: cells
/// made anew are another allocation); all go when the font scale changes.
pub(crate) struct CellMeasures<R> {
    scale: Option<u32>,
    rows: HashMap<R, (std::rc::Weak<CellRow>, Box<[f32]>)>,
}

impl<R> Default for CellMeasures<R> {
    fn default() -> Self {
        CellMeasures { scale: None, rows: HashMap::new() }
    }
}

impl<R: RowKey> CellMeasures<R> {
    /// The widths measured of `cells`, the row's cells as they are.
    fn of(&self, row: R, cells: &Cells) -> Option<&[f32]> {
        self.rows.get(&row).filter(|(made, _)| std::ptr::eq(made.as_ptr(), Rc::as_ptr(cells))).map(|(_, w)| &**w)
    }

    /// Forgets the rows whose cells are no more (their runs deleted, or
    /// made anew).
    fn prune(&mut self) {
        self.rows.retain(|_, (made, _)| made.strong_count() > 0);
    }
}

#[cfg(test)]
impl<R> CellMeasures<R> {
    /// How many rows are measured.
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }
}

/// What a column filter's token says: the condition that set it ("Max
/// deviation > 2e-06"), else the values it keeps or leaves out, two at
/// most ("Optimizer: VarPro LM", "Knots: not Free"), else how many it
/// keeps ("Degree: 3 of 5 values").
pub(crate) fn token_text(spec: &Spec, column: usize, said: Option<&String>, excluded: &BTreeSet<String>, all: &Held) -> String {
    let name = (spec.label)(column);
    if let Some(condition) = said {
        // Symbols and numbers ("> 2e-06"), in every language.
        let words: Vec<String> = parse_filter(condition).iter().map(comparison_words).collect();
        return format!("{name} {}", words.join(" "));
    }
    let shown = |text: &String| if text.is_empty() { spec.empty_text(column).to_string() } else { text.clone() };
    let kept: Vec<String> = all.iter().filter(|(v, _)| !excluded.contains(*v)).map(|(_, text)| shown(text)).collect();
    // (One no row holds any more, as it was left out.)
    let out: Vec<String> = excluded.iter().map(|v| shown(all.get(v).unwrap_or(v))).collect();
    let column = ("column", i18n::FluentValue::from(name));
    if kept.is_empty() {
        i18n::tf("runlog-token-none", &[column])
    } else if kept.len() <= 2 {
        i18n::tf("runlog-token-values", &[column, ("values", kept.join(", ").into())])
    } else if out.len() <= 2 {
        i18n::tf("runlog-token-not-values", &[column, ("values", out.join(", ").into())])
    } else {
        i18n::tf("runlog-token-some-values", &[column, ("kept", i18n::count(kept.len())), ("all", i18n::count(all.len()))])
    }
}

/// A token before the filter field.
#[derive(Clone)]
pub(crate) enum Token {
    Not,
    Column(usize, String),
    Comparison(usize, String),
}

impl Token {
    pub fn text(&self) -> &str {
        match self {
            Token::Not => i18n::s("runlog-token-not"),
            Token::Column(_, t) | Token::Comparison(_, t) => t,
        }
    }
}

/// The token that stands for `n` folded tokens: "3 more".
pub(crate) fn more_text(n: usize) -> String {
    i18n::tf("runlog-token-more", &[("count", i18n::count(n))])
}

/// How many of `tokens` stand before a filter field with `room` for them,
/// the others, the earliest first, folded into one.
fn tokens_kept(ui: &Ui, tokens: &[Token], room: f32) -> usize {
    let width = |t: &Token| widgets::token_width(ui, t.text(), true) + size::CONTROL_GAP;
    let more = |n: usize| if n > 0 { widgets::token_width(ui, &more_text(n), false) + size::CONTROL_GAP } else { 0.0 };
    let mut kept = tokens.len();
    while kept > 0 && tokens[tokens.len() - kept..].iter().map(width).sum::<f32>() + more(tokens.len() - kept) > room {
        kept -= 1;
    }
    kept
}

/// The open column popup.
pub(crate) struct ColumnPopup {
    pub column: usize,
    /// The values left out, as [`crate::runs::Filters::excluded`] names them.
    pub excluded: BTreeSet<String>,
    condition: String,
    /// The head it drops down from (a point: right of a row name in the Columns view).
    anchor: Rect,
    /// It has been drawn once.
    drawn: bool,
    /// A click closes it, and opens the drop-down of another column where
    /// it was on that one's.
    left_for: Option<Option<(usize, Rect)>>,
    /// The condition field has had the focus it gets on opening.
    focused: bool,
    /// The column's values with their counts, for the filters they were
    /// counted under.
    values: Option<(u64, crate::runs::Filters, Rc<Vec<Value>>)>,
}

impl ColumnPopup {
    /// Takes the condition typed, if any, into the filter and empties its
    /// field: Keep matching leaves out the values it does not match, Add
    /// matching (`add`) lets those it matches in again. `said` is the
    /// condition the column's filter is, if it is one: Keep matching joins
    /// it with the one typed, and makes a filter of a column that had none
    /// the condition; any other filter is the values left out.
    fn keep(&mut self, add: bool, said: &mut Option<String>) {
        let condition = std::mem::take(&mut self.condition);
        let terms = parse_filter(&condition);
        if terms.is_empty() {
            return;
        }
        let matches = |v: &&Value| terms.iter().all(|t| v.holds(t));
        let values = self.values.iter().flat_map(|(_, _, values)| values.iter());
        *said = match said.take() {
            _ if add => None,
            Some(before) => Some(format!("{before} {}", condition.trim())),
            None => self.excluded.is_empty().then(|| condition.trim().to_string()),
        };
        if add {
            values.filter(matches).for_each(|v| {
                self.excluded.remove(v.key());
            });
        } else {
            self.excluded.extend(values.filter(|v| !matches(v)).map(|v| v.key().to_string()));
        }
    }
}

/// A value of a column, with how many rows hold it.
pub(crate) struct Value {
    pub cell: Cell,
    pub text: String,
    /// Its text in English, where that is another.
    pub english: Option<String>,
    pub count: usize,
    pub airfoil: Option<AirfoilKey>,
}

impl Value {
    /// What the filters know it by, as [`CellRow::key`].
    pub fn key(&self) -> &str {
        self.english.as_ref().unwrap_or(&self.text)
    }

    fn holds(&self, term: &Term) -> bool {
        term_matches(term, &self.cell, &self.text, self.english.as_deref())
    }
}

/// The values of a column of rows offered one after the other: those that
/// pass the other filters, and those `excluded`, each with how many of the
/// rows that pass hold it; blanks last, numbers first.
pub(crate) struct Values<'a> {
    column: usize,
    excluded: Option<&'a BTreeSet<String>>,
    seen: BTreeMap<String, Value>,
}

impl<'a> Values<'a> {
    pub fn of(column: usize, filters: &'a Filters) -> Self {
        Values { column, excluded: filters.excluded.get(&column), seen: BTreeMap::new() }
    }

    /// A row of `airfoil`, which `passes` the other filters or not.
    pub fn offer(&mut self, cells: &CellRow, airfoil: AirfoilKey, passes: bool) {
        let ((cell, text), key) = (&cells[self.column], cells.key(self.column));
        if passes || self.excluded.is_some_and(|e| e.contains(key)) {
            let english = cells.english(self.column).map(String::from);
            let value = self.seen.entry(key.to_string()).or_insert_with(|| Value { cell: cell.clone(), text: text.clone(), english, count: 0, airfoil: Some(airfoil) });
            value.count += usize::from(passes);
        }
    }

    pub fn sorted(self) -> Vec<Value> {
        let mut values: Vec<Value> = self.seen.into_values().collect();
        let rank = |v: &Value| if v.text.is_empty() { 2 } else if v.cell.is_number() { 0 } else { 1 };
        values.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| crate::runs::compare(&(a.cell.clone(), a.text.clone()), &(b.cell.clone(), b.text.clone()))));
        values
    }
}

/// The chevron that opens or closes rows, its glyph at `centre` and its
/// button `hit`, named by its tooltip `tip`. With the keys, the focus border
/// `tall` round it, as wide as the glyph, so it stays clear of the row's
/// name after it, on the row's `ground`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn row_chevron(ui: &Ui, painter: &egui::Painter, p: &Palette, ground: egui::Color32, id: egui::Id, hit: Rect, centre: egui::Pos2, tall: f32, open: bool, tip: &str) -> egui::Response {
    let chevron = ui.interact(hit, id, Sense::click());
    let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(painter, centre, size::ROW_CHEVRON, if chevron.hovered() { p.ink } else { p.pencil });
    if chevron.has_focus() {
        let around = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON, tall)).intersect(hit);
        painter.add(widgets::focus_border(p, around, widgets::control_radius(), ground));
    }
    chevron.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    chevron.on_hover_text(tip)
}

/// A head's text on up to two lines, broken where it is narrowest, and
/// its width: so a long head ("Optimize junctions") never sets the width
/// of a column of "yes". A name the tests' pseudo language marks
/// (⟪Max deviation⟫) keeps the marks on each line.
pub(crate) fn head_lines(name: &str, measure: &impl Fn(&str) -> f32) -> (Vec<String>, f32) {
    let marked = name.strip_prefix(i18n::PSEUDO_OPEN).and_then(|n| n.strip_suffix(i18n::PSEUDO_CLOSE));
    let line = |words: &[&str]| match marked {
        Some(_) => format!("{}{}{}", i18n::PSEUDO_OPEN, words.join(" "), i18n::PSEUDO_CLOSE),
        None => words.join(" "),
    };
    let words: Vec<&str> = marked.unwrap_or(name).split(' ').collect();
    let mut best = (vec![name.to_string()], measure(name));
    for k in 1..words.len() {
        let (a, b) = (line(&words[..k]), line(&words[k..]));
        let width = measure(&a).max(measure(&b));
        if width < best.1 {
            best = (vec![a, b], width);
        }
    }
    best
}

/// The fill of a row (or a run's column in the Columns view): selected wins over hover,
/// which wins over the band of its three (design language, The log: Rows).
pub(crate) fn row_fill(p: &Palette, index: usize, state: (bool, bool)) -> Option<egui::Color32> {
    state_fill(p, state).or(band(p, index))
}

/// The fill of a row over its band, by whether it is selected and whether
/// under the pointer.
pub(crate) fn state_fill(p: &Palette, (selected, hovered): (bool, bool)) -> Option<egui::Color32> {
    selected.then_some(p.selected).or(hovered.then_some(p.hover))
}

/// The band of every second three rows.
pub(crate) fn band(p: &Palette, index: usize) -> Option<egui::Color32> {
    ((index / 3) % 2 == 1).then_some(p.band)
}

/// The shown run's ground, in the table's own coordinates: where it stands,
/// or on its way there from the run shown before. Its bar goes with it, and
/// its fill where it alone is selected.
struct Mark {
    at: Option<Rect>,
    /// The shown run's place, where the mark is its fill.
    alone: Option<usize>,
}

impl Mark {
    fn of<R: RowKey>(ui: &Ui, grid: egui::Id, list: &List<R>, selected: &BTreeSet<R>, shown: Option<usize>, ground: impl Fn(usize) -> Rect) -> Mark {
        let at = shown.map(|i| crate::motion::slide(ui.ctx(), grid.with("shown"), list.rows[i].0, egui::Pos2::ZERO, ground(i)));
        Mark { at, alone: shown.filter(|&i| selected.len() == 1 && selected.contains(&list.rows[i].0)) }
    }

    /// The fills of the rows (or runs' columns) `range` over their bands,
    /// the table scrolled by `by`.
    fn paint(&self, painter: &egui::Painter, p: &Palette, range: std::ops::Range<usize>, rows: usize, by: egui::Vec2, ground: impl Fn(usize) -> Rect, state: impl Fn(usize) -> (bool, bool)) {
        row_blocks(painter, range, rows, ground, |i| {
            let (selected, hovered) = state(i);
            state_fill(p, (selected && self.alone != Some(i), hovered))
        });
        if let Some(at) = self.at.filter(|_| self.alone.is_some()) {
            painter.rect_filled(at.translate(by), widgets::control_radius(), p.selected);
        }
    }

    /// The bar at its left edge, or in the Columns view (`across`) at its top,
    /// as long as the edge between its corners.
    fn paint_bar(&self, painter: &egui::Painter, p: &Palette, by: egui::Vec2, across: bool) {
        let Some(at) = self.at.map(|at| at.translate(by)) else { return };
        let corner = f32::from(size::CONTROL_RADIUS) - 1.0;
        let bar = if across {
            Rect::from_min_size(at.min, egui::vec2(at.width(), size::SHOWN_BAR)).shrink2(egui::vec2(corner, 0.0))
        } else {
            Rect::from_min_size(at.min, egui::vec2(size::SHOWN_BAR, at.height())).shrink2(egui::vec2(0.0, corner))
        };
        painter.rect_filled(bar, size::SHOWN_BAR / 2.0, p.ink);
    }
}

/// The outline of the row (or the Columns view's column) whose line on the
/// profile is under the pointer. It is a compared run's, so selected: its
/// fill stays.
fn linked_border(p: &Palette, rect: Rect) -> egui::Shape {
    egui::Shape::Rect(egui::epaint::RectShape::stroke(rect, widgets::control_radius(), egui::Stroke::new(size::LINKED_BORDER, p.ink), egui::StrokeKind::Inside))
}

/// Where a run's cell draws, and how.
struct CellLook<'a> {
    p: &'a Palette,
    /// Its text right-aligned (a column of numbers).
    numeric: bool,
    /// How far its text stands in from the padding.
    inset: f32,
    bold: bool,
    /// The colour of its text (pencil for a row of the Columns view that agrees).
    color: egui::Color32,
    /// The airfoil's profile before its name, and its colour.
    profile: Option<(&'a [egui::Pos2], egui::Color32)>,
}

/// Paints a cell of the rows: an en dash in pencil where the run did not
/// use the setting, a number at the right (where its head ends), text at
/// the left after the profile where there is one.
fn paint_cell(painter: &egui::Painter, rect: Rect, cell: &(Cell, String), look: &CellLook) {
    let font = if look.bold { crate::fonts::bold_id(typeface::BASE) } else { FontId::proportional(typeface::BASE) };
    let pad = size::CELL_PADDING;
    let (text, color) = if cell.0 == Cell::Empty { (NOT_USED, look.p.pencil) } else { (cell.1.as_str(), look.color) };
    if look.numeric {
        painter.text(egui::pos2(rect.right() - NUMBER_RIGHT, rect.center().y), egui::Align2::RIGHT_CENTER, text, font, color);
        return;
    }
    let mut x = rect.left() + pad + look.inset;
    if let Some((outline, color)) = look.profile {
        let [w, h] = size::PROFILE;
        crate::profiles::paint(painter, Rect::from_min_size(egui::pos2(x, rect.center().y - h / 2.0), egui::vec2(w, h)), outline, color);
        x += w + pad;
    }
    painter.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, font, color);
}

/// Names a painted cell for a screen reader (and the tests), and gives a
/// cell of a setting the run did not use its tooltip; where it shows.
pub(crate) fn name_cell(ui: &Ui, spec: &Spec, id: egui::Id, rect: Rect, clip: Rect, cell: &(Cell, String)) -> Option<egui::Response> {
    let rect = rect.intersect(clip);
    if rect.width() <= 0.0 || rect.height() <= 0.0 || cell.0 == Cell::Blank {
        return None;
    }
    let response = ui.interact(rect, id, Sense::hover());
    let unused = cell.0 == Cell::Empty;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, if unused { i18n::s(spec.texts.unused) } else { &cell.1 }));
    Some(if unused { response.on_hover_text(i18n::s(spec.texts.unused_tip)) } else { response })
}

/// Headers, pinned names and the strip that ends at `right` ([`Grid::strip`])
/// sit outside the cells' ScrollArea. Forward both axes there, leaving input
/// over the cells to the ScrollArea itself.
pub(crate) fn scroll_pinned(ui: &mut Ui, area: Rect, viewport: Rect, right: f32) {
    let over = |r| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
    if over(Rect::from_min_max(area.min, egui::pos2(right, viewport.bottom()))) && !over(viewport) {
        let delta = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
        if delta != egui::Vec2::ZERO {
            ui.scroll_with_delta_animation(delta, egui::style::ScrollAnimation::none());
        }
    }
}
