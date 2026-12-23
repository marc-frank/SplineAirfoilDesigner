//! The cells of a table's rows, kept from one list to the next: a filter
//! typed, a sort chosen or a row added takes them from here rather than
//! writing every number of every row again.

use std::collections::HashMap;
use std::rc::Rc;

use super::{Cells, RowKey};
use crate::i18n;
use crate::runs::{Cell, CellRow};

/// What a row's cells are made of as the project holds it now, to be told
/// from the `S` that was kept of what they were made of.
pub(crate) trait MadeOf<S> {
    /// Whether `source` is of this, so that the cells made of it stay.
    fn is(&self, source: &S) -> bool;
    /// What is kept of it.
    fn source(&self) -> S;
}

/// A row's cells, and what they were made of.
pub(crate) struct Kept<S> {
    pub source: S,
    /// None of a row that has none (a search without a fit).
    pub cells: Option<Cells>,
}

/// Each row's cells, made once for what the row is made of: a row added or
/// changed makes its own cells alone. Forgotten when the decimal point or
/// the language changes.
pub(crate) struct RowCells<R, S> {
    written: Option<(char, i18n::Locale)>,
    rows: HashMap<R, Kept<S>>,
}

impl<R, S> Default for RowCells<R, S> {
    fn default() -> Self {
        RowCells { written: None, rows: HashMap::new() }
    }
}

impl<R: RowKey, S> RowCells<R, S> {
    /// Forgets the cells written with another decimal point, or in
    /// another language.
    pub fn keep_as_written(&mut self) {
        let written = (spline_airfoil_designer::formatting::decimal_point(), i18n::active());
        if self.written.replace(written) != Some(written) {
            self.rows.clear();
        }
    }

    /// The cells of `row`, made of `made` by `make` where they were not yet.
    pub fn of(&mut self, row: R, made: impl MadeOf<S>, make: impl Fn() -> Vec<(Cell, String)>) -> Cells {
        self.of_some(row, made, || Some(make())).expect("made")
    }

    /// The cells of `row` where it has some, made of `made` by `make` where
    /// they were not yet.
    pub fn of_some(&mut self, row: R, made: impl MadeOf<S>, make: impl Fn() -> Option<Vec<(Cell, String)>>) -> Option<Cells> {
        if let Some(kept) = self.get(row).filter(|kept| made.is(&kept.source)) {
            return kept.cells.clone();
        }
        let cells = CellRow::made(make).map(Rc::new);
        self.rows.insert(row, Kept { source: made.source(), cells: cells.clone() });
        cells
    }

    /// What is kept of `row`.
    pub fn get(&self, row: R) -> Option<&Kept<S>> {
        self.rows.get(&row)
    }

    /// Keeps the rows `keep` says to.
    pub fn retain(&mut self, keep: impl Fn(R, &S) -> bool) {
        self.rows.retain(|row, kept| keep(*row, &kept.source));
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Everything kept, in no order.
    pub fn values(&self) -> impl Iterator<Item = &Kept<S>> {
        self.rows.values()
    }

    /// What the cells were made of, to be told where it is now.
    pub fn sources_mut(&mut self) -> impl Iterator<Item = &mut S> {
        self.rows.values_mut().map(|kept| &mut kept.source)
    }
}
