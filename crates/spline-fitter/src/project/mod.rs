//! Project files (`.asfproj`): airfoils and the fit runs made on them.
//!
//! The application keeps a project as [`ProjectFile`] has it: flat lists of
//! airfoils, runs and searches, each run and search with the cut it was
//! fitted on. It reads and writes files of format 3 ([`v3`]). Files of
//! formats 1 and 2, which the Python application and release 0.2 wrote,
//! are read by the reader of release 0.2 (`legacy`) and brought into the
//! project by [`import`]; [`wire`] carries a fit to the browser version's
//! worker and back, in the JSON of format 2. This module writes a file
//! safely.

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use crate::{Error, Result};

pub mod import;
mod legacy;
mod model;
pub mod v3;
pub mod wire;

pub use model::{AirfoilKey, LoadedProject, ProjectAirfoil, ProjectFile, Run, Search, SearchOutcomeStored};

/// Local time with its UTC offset, always to the microsecond:
/// `2026-12-07T10:13:02.114502+01:00`. The offset makes dates of different
/// time zones (and either side of a clock change) comparable; dates read
/// from older projects have none.
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

/// The instant a date of a project names, in microseconds since 1970, so
/// that dates sort by when they were taken, not by their text: a date with
/// its UTC offset ([`now_iso`]) names one. A date of an older project has
/// none; it was local time where it was written, and is read as local time
/// here (of an hour a clock change repeats, the first). None for a text
/// that is no date.
pub fn date_instant(date: &str) -> Option<i64> {
    use chrono::{Local, NaiveDateTime, Offset, TimeZone};
    if let Ok(instant) = chrono::DateTime::parse_from_rfc3339(date) {
        return Some(instant.timestamp_micros());
    }
    let naive = NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    match Local.from_local_datetime(&naive).earliest() {
        Some(local) => Some(local.timestamp_micros()),
        // An hour a clock change skips, which no clock showed: at the
        // offset of the time it names.
        None => {
            let offset = Local.offset_from_utc_datetime(&naive).fix().local_minus_utc();
            Some(naive.and_utc().timestamp_micros() - i64::from(offset) * 1_000_000)
        }
    }
}

fn platform() -> String {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "Darwin",
        "linux" => "Linux",
        _ if cfg!(target_arch = "wasm32") => "Web",
        other => other,
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// Files

/// Says why `path` cannot be written over, when it is read-only.
#[cfg(not(target_arch = "wasm32"))]
pub fn check_writable(path: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.permissions().readonly() {
            crate::bail!("{} is read-only.", path.display());
        }
    }
    Ok(())
}

/// Writes the bytes of a project file to `path` atomically (a temporary
/// file in the target directory replaces the target). A failure leaves an
/// existing file untouched.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_project_bytes(bytes: &[u8], path: &Path) -> Result<()> {
    let io = |e: std::io::Error| Error::new(e.to_string());
    check_writable(path)?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = tempfile::Builder::new().prefix(".").suffix(".tmp").tempfile_in(dir).map_err(io)?;
    use std::io::Write;
    temp.write_all(bytes).map_err(io)?;
    temp.as_file().sync_all().map_err(io)?;
    if let Ok(meta) = std::fs::metadata(path) {
        temp.as_file().set_permissions(meta.permissions()).map_err(io)?;
    }
    temp.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A date of now is local time with its UTC offset and six fraction
    /// digits (also on a whole second), and names the instant it was taken.
    #[test]
    fn now_iso_has_an_offset() {
        let before = chrono::Utc::now();
        let date = now_iso();
        let after = chrono::Utc::now();
        let form = regex::Regex::new(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}[+-]\d\d:\d\d$").unwrap();
        assert!(form.is_match(&date), "{date}");
        let instant = chrono::DateTime::parse_from_rfc3339(&date).unwrap();
        // To the microsecond: the clocks read after it are not before it.
        let micros = |t: chrono::DateTime<chrono::Utc>| t.timestamp_micros();
        assert!((micros(before)..=micros(after)).contains(&instant.timestamp_micros()), "{date}");
        assert_eq!(instant.offset().local_minus_utc(), chrono::Local::now().offset().local_minus_utc(), "{date}");
    }

    /// Dates with their offsets name the instants they were taken at, also
    /// either side of a clock change, where the text says otherwise; a date
    /// of an older project, without an offset, is local time.
    #[test]
    fn dates_name_their_instants() {
        use chrono::TimeZone;
        // Half past two in summer time, then ten past two in winter time,
        // forty minutes later.
        let summer = date_instant("2026-10-25T02:30:00.000000+02:00").unwrap();
        let winter = date_instant("2026-10-25T02:10:00.000000+01:00").unwrap();
        assert_eq!(winter - summer, 40 * 60 * 1_000_000);
        let noon = chrono::Local.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap().timestamp_micros();
        assert_eq!(date_instant("2026-07-01T12:00:00.204118"), Some(noon + 204_118));
        assert_eq!(date_instant("2026-07-01T12:00:00"), Some(noon));
        let now = now_iso();
        assert_eq!(date_instant(&now), Some(chrono::DateTime::parse_from_rfc3339(&now).unwrap().timestamp_micros()));
        assert_eq!(date_instant(""), None);
        assert_eq!(date_instant("yesterday"), None);
    }
}
