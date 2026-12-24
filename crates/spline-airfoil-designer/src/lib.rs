//! B-spline fitting of airfoil coordinates.
//!
//! Reading airfoil files of many flavours, splitting an airfoil into
//! sections, fitting the chain by variable projection or a direct
//! constrained least-squares solve, measuring the fit, mixing the fits of
//! several airfoils by weights, and the spline, CAD, project and log files
//! the application writes.

pub mod analysis;
pub mod batch;
pub mod formatting;
pub mod geometry;
pub mod i18n;
pub mod io;
pub mod mixing;
pub mod models;
pub mod naming;
pub mod optimize;
pub mod project;
pub mod run_log;
pub mod runs_table;
pub mod said;

pub use bspline_varpro;
pub use bspline_varpro::{BSpline, Vec2};

/// The application version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The application's window title and product name.
pub const APP_NAME: &str = "SplineAirfoilDesigner";

/// The same in short, which the names of mixes begin with
/// ([`mixing::shape_name`]).
pub const APP_SHORT_NAME: &str = "SAD";

/// Why something could not be done, in the active language. An error of
/// the fitting library becomes one as `?` passes it on ([`said`]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Error(pub String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error(message.into())
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Return early with an [`Error`] built from a format string.
macro_rules! bail {
    ($($arg:tt)*) => { return Err($crate::Error(format!($($arg)*))) };
}
pub(crate) use bail;

#[cfg(test)]
mod locale_tests;
