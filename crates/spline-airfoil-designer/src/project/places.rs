//! The places in a project file that its errors and warnings name
//! ("Airfoil 2 (e387), run 5"), and those errors, in the active language.
//! The keys of the file (`settings`, `cut`, `degree`) stay as the file
//! writes them.

use crate::i18n::{t, tf, FluentValue};
use crate::Error;

/// "Airfoil 2", the airfoil by its place in the file.
pub(crate) fn airfoil<'a>(index: impl Into<FluentValue<'a>>) -> String {
    tf("core-place-airfoil", &[("index", index.into())])
}

/// "Airfoil 2 (e387)".
pub(crate) fn airfoil_named<'a>(index: impl Into<FluentValue<'a>>, name: &str) -> String {
    tf("core-place-airfoil-named", &[("index", index.into()), ("name", name.into())])
}

/// "Airfoil", an airfoil not known yet.
pub(crate) fn some_airfoil() -> String {
    t("core-place-airfoil-unknown")
}

/// `item` of the place `within`: "Airfoil 2 (e387), run 5".
pub(crate) fn within(within: &str, item: &str) -> String {
    tf("core-place-in", &[("within", within.into()), ("item", item.into())])
}

/// "run 5", within an airfoil.
pub(crate) fn run<'a>(number: impl Into<FluentValue<'a>>) -> String {
    tf("core-item-run", &[("number", number.into())])
}

/// "search 2", within an airfoil.
pub(crate) fn search<'a>(number: impl Into<FluentValue<'a>>) -> String {
    tf("core-item-search", &[("number", number.into())])
}

/// "fit 7", within a search.
pub(crate) fn fit<'a>(number: impl Into<FluentValue<'a>>) -> String {
    tf("core-item-fit", &[("number", number.into())])
}

/// "search 2, fit 7", within an airfoil.
pub(crate) fn search_fit<'a>(search: impl Into<FluentValue<'a>>, fit: impl Into<FluentValue<'a>>) -> String {
    tf("core-item-search-fit", &[("search", search.into()), ("number", fit.into())])
}

/// The `n`th run, search or fit of a list, named by its place where its
/// number could not be read: "2nd run".
pub(crate) fn nth(kind: Nth, n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, m) if m != 11 => "st",
        (2, m) if m != 12 => "nd",
        (3, m) if m != 13 => "rd",
        _ => "th",
    };
    let nth = tf("core-ordinal", &[("n", n.into()), ("suffix", suffix.into())]);
    let id = match kind {
        Nth::Run => "core-item-nth-run",
        Nth::Search => "core-item-nth-search",
        Nth::Fit => "core-item-nth-fit",
    };
    tf(id, &[("nth", nth.into())])
}

/// What [`nth`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nth {
    Run,
    Search,
    Fit,
}

/// "Run 5", a run of a list of the older formats, which name it first.
pub(crate) fn listed_run<'a>(number: impl Into<FluentValue<'a>>) -> String {
    tf("core-place-run", &[("number", number.into())])
}

/// "Search 2", as [`listed_run`].
pub(crate) fn listed_search<'a>(number: impl Into<FluentValue<'a>>) -> String {
    tf("core-place-search", &[("number", number.into())])
}

/// The error `problem` at `place`: "Airfoil 2 (e387), run 5: it has no
/// fits."
pub(crate) fn error(place: &str, problem: &str) -> Error {
    Error::new(text(place, problem))
}

/// The text of [`error`].
pub(crate) fn text(place: &str, problem: &str) -> String {
    tf("core-error-at", &[("place", place.into()), ("problem", problem.into())])
}

/// The error `problem` in the part of the file `part` (a key of the file,
/// or a path of keys) at `place`: "Airfoil 2 (e387), run 5 settings:
/// 'degree' must be at least 1, got 0."
pub(crate) fn error_in(place: &str, part: &str, problem: &str) -> Error {
    Error::new(tf("core-error-at-part", &[("place", place.into()), ("part", part.into()), ("problem", problem.into())]))
}
