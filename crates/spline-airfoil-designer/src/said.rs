//! What the fitting library (`bspline_varpro`) says, in the active
//! language.
//!
//! The library is the Python module's too and speaks English. Its errors
//! reach the window where a fit fails, a file holds a curve that is none,
//! or a CAD export is refused; [`library`] says each of them from its
//! structure in the window's language, so a German window shows German. In
//! English a text is given back as it came, byte for byte. [`io_error`]
//! says why the system refused a file.

use std::sync::LazyLock;

use regex::Regex;

use crate::i18n::FluentValue;

/// A library error: a pattern of its English text, the message that says
/// it and the names of the pattern's groups, in order.
struct Said {
    pattern: Regex,
    id: &'static str,
    args: &'static [&'static str],
}

/// The library's errors, as `bail!` writes them. A group of digits is
/// passed on as a number (it selects a plural), any other as text.
static ERRORS: LazyLock<Vec<Said>> = LazyLock::new(|| {
    let said = |pattern: &str, id, args| Said { pattern: Regex::new(&format!("^{pattern}$")).expect("a pattern"), id, args };
    vec![
        said(r"Degree must be at least 1, got (\d+)\.", "core-lib-degree-at-least-one", &["degree"]),
        said(
            r"Number of control points \((\d+)\) must be greater than degree \((\d+)\)\.",
            "core-lib-count-above-degree",
            &["count", "degree"],
        ),
        said(r"Knot vector needs at least (\d+) finite values\.", "core-lib-knots-finite", &["count"]),
        said(r"Knot vector must be nondecreasing\.", "core-lib-knots-nondecreasing", &[]),
        said(r"Knot vector must be clamped on \[0, 1\] \(degree \+ 1 zeros and ones\)\.", "core-lib-knots-clamped", &[]),
        said(r"Interior knots must lie strictly inside \(0, 1\)\.", "core-lib-interior-knots-inside", &[]),
        said(r"Interior knot multiplicity must not exceed the degree\.", "core-lib-interior-knot-multiplicity", &[]),
        said(r"Knot vector length must be control points \+ degree \+ 1\.", "core-lib-knots-length", &[]),
        said(r"Parameters must match each section and increase from 0 to 1\.", "core-lib-section-parameters", &[]),
        said(
            r"Chain parameters need one value per point, increasing from 0 to the section count, the points of the k-th section from k - 1 to k\.",
            "core-lib-chain-parameters",
            &[],
        ),
        said(r"Continuity order must be between 0 and 3\.", "core-lib-continuity-order", &[]),
        said(r"Invalid continuity (.*); use e\.g\. 'G2' or 'C1'\.", "core-lib-invalid-continuity", &["spec"]),
        said(r"Derivative order (\d+) exceeds the spline degree (\d+)\.", "core-lib-derivative-order", &["order", "degree"]),
        said(r"Need one junction per pair of consecutive sections\.", "core-lib-junction-per-pair", &[]),
        said(r"Junction (\d+): continuity order exceeds the degree\.", "core-lib-junction-order", &["junction"]),
        said(
            r"Section (\d+) needs at least (\d+) control points for its end conditions\.",
            "core-lib-section-end-conditions",
            &["section", "count"],
        ),
        said(r"Section (\d+) has no length: its points all coincide\.", "core-lib-section-no-length", &["section"]),
        said(
            r"Section (\d+) has (\d+) points, too few for its end conditions: they need (\d+) control points, so at least (\d+) points\.",
            "core-search-section-too-short",
            &["section", "points", "count", "least"],
        ),
        said(
            r"Section (\d+) needs (\d+) control points for its end conditions, more than the limit of (\d+)\.",
            "core-lib-section-limit",
            &["section", "count", "limit"],
        ),
        said(r"units must be 'mm', 'm', or 'inch'\.", "core-lib-units", &[]),
        said(r"Unsupported export format '(.*)'; use \.step, \.iges, or \.dxf\.", "core-lib-export-format", &["format"]),
        said(r"Cannot export non-finite coordinates or knots\.", "core-lib-export-non-finite", &[]),
        said(
            r#"Invalid DXF layer name (.*): it must not be empty or contain control characters or any of < > / \\ (") : ; \? \* \| = `\."#,
            "core-lib-dxf-layer",
            &["name", "quote"],
        ),
        said(r"There are no sections to merge\.", "core-lib-no-sections-to-merge", &[]),
        said(r"All sections must have the same degree to be merged\.", "core-lib-merge-same-degree", &[]),
        said(r"min_knot_gap must be between 0 and 0\.5\.", "core-lib-knot-gap", &[]),
        said(r"Expected (\d+) continuity entries, got (\d+)\.", "core-chain-continuity-entries", &["expected", "got"]),
        said(r"Each section needs at least two finite points shaped \(n, dim\)\.", "core-lib-section-points", &[]),
        said(r"Need one control-point count per section\.", "core-lib-count-per-section", &[]),
        said(r"Control-point count must be at least degree \+ 1\.", "core-lib-count-at-least", &[]),
        said(r"Smoothing weight must be finite and nonnegative\.", "core-lib-smoothing", &[]),
        said(r"Regularization must be finite and nonnegative\.", "core-lib-regularization", &[]),
        said(r"Parameterization exponent must be finite and nonnegative\.", "core-lib-parameterization-exponent", &[]),
        said(r"max_nfev must be at least 1 or None\.", "core-lib-max-nfev", &[]),
        said(r"Need one knot vector per section\.", "core-lib-knot-vector-per-section", &[]),
        said(r"Tolerance must be positive\.", "core-search-tolerance-positive", &[]),
        said(r"max_iterations must be at least 1\.", "core-lib-max-iterations", &[]),
        said(r"NACA 4-digit code must have four digits\.", "core-lib-naca-digits", &[]),
        said(r"Need at least two points per side\.", "core-lib-two-points-per-side", &[]),
        said(r"Leading edge found at an end; expected an airfoil \(TE -> LE -> TE\)\.", "core-lib-nose-at-end", &[]),
        said(r"The leading edge is at the trailing edge; expected an airfoil \(TE -> LE -> TE\)\.", "core-lib-nose-at-trailing-edge", &[]),
        said(r"A knot to insert must lie strictly inside the curve's domain\.", "core-lib-insert-inside", &[]),
        said(r"The knots to refine to must hold every knot of the curve\.", "core-lib-refine-knots", &[]),
        said(r"Weights must be finite and nonnegative, and add up to 1\.", "core-lib-mix-weights", &[]),
        said(r"Need at least one chain to mix\.", "core-lib-mix-no-chains", &[]),
        said(r"Need one weight per chain\.", "core-lib-mix-weight-per-chain", &[]),
        said(r"Every chain needs the same number of sections, at least one\.", "core-lib-mix-sections", &[]),
        said(r"Every section needs the same degree\.", "core-lib-mix-degree", &[]),
        said(r"Section (\d+) does not have the same parameter domain in every chain\.", "core-lib-mix-domain", &["section"]),
    ]
});

/// A text of the fitting library in the active language: one of its errors
/// said from its structure; any other text (an OS error, a text of this
/// crate) as it is.
pub fn library(text: &str) -> String {
    for said in ERRORS.iter() {
        let Some(found) = said.pattern.captures(text) else { continue };
        let args: Vec<(&str, FluentValue)> = said
            .args
            .iter()
            .zip(found.iter().skip(1))
            .map(|(name, group)| {
                let group = group.map_or("", |g| g.as_str());
                let value = match group.parse::<u64>() {
                    Ok(n) if !group.starts_with('0') || group == "0" => crate::formatting::whole(n),
                    _ => FluentValue::from(group.to_string()),
                };
                (*name, value)
            })
            .collect();
        return crate::i18n::tf(said.id, &args);
    }
    text.to_string()
}

/// Why the system refused to read or write a file, in the active language.
/// The system says it in its own language, with an error number: the
/// reasons a user meets are said here, any other as the system says it.
pub fn io_error(error: std::io::Error) -> crate::Error {
    use std::io::ErrorKind::*;
    let id = match (error.kind(), error.raw_os_error().filter(|_| cfg!(windows))) {
        // A sharing violation, a lock violation.
        (_, Some(32 | 33)) => "core-io-in-use",
        // The computer, its answer, the connection or the share is not there.
        (_, Some(51 | 53 | 64 | 67)) | (NetworkUnreachable | HostUnreachable, _) => "core-io-network",
        (NotFound, _) => "core-io-not-found",
        (PermissionDenied, _) => "core-io-denied",
        (StorageFull, _) => "core-io-disk-full",
        (ReadOnlyFilesystem, _) => "core-io-write-protected",
        _ => return crate::Error::new(system(&error.to_string())),
    };
    crate::Error::new(crate::i18n::t(id))
}

/// A text the system says, named as its: "The system reports: ...".
pub fn system(text: &str) -> String {
    crate::i18n::tf("core-io-other", &[("text", text.into())])
}

/// [`library`] of an error.
pub fn library_error(error: crate::Error) -> crate::Error {
    crate::Error::new(library(&error.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{outside_markers, with_locale, Locale};

    /// One text of every error the list knows, as the library writes it.
    const SAID: [&str; 49] = [
        "Degree must be at least 1, got 0.",
        "Number of control points (3) must be greater than degree (5).",
        "Knot vector needs at least 8 finite values.",
        "Knot vector must be nondecreasing.",
        "Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones).",
        "Interior knots must lie strictly inside (0, 1).",
        "Interior knot multiplicity must not exceed the degree.",
        "Knot vector length must be control points + degree + 1.",
        "Parameters must match each section and increase from 0 to 1.",
        "Chain parameters need one value per point, increasing from 0 to the section count, the points of the k-th section from k - 1 to k.",
        "Continuity order must be between 0 and 3.",
        "Invalid continuity \"X9\"; use e.g. 'G2' or 'C1'.",
        "Derivative order 4 exceeds the spline degree 3.",
        "Need one junction per pair of consecutive sections.",
        "Junction 2: continuity order exceeds the degree.",
        "Section 1 needs at least 6 control points for its end conditions.",
        "Section 2 has no length: its points all coincide.",
        "Section 1 has 5 points, too few for its end conditions: they need 8 control points, so at least 9 points.",
        "Section 1 needs 8 control points for its end conditions, more than the limit of 6.",
        "units must be 'mm', 'm', or 'inch'.",
        "Unsupported export format 'stl'; use .step, .iges, or .dxf.",
        "Cannot export non-finite coordinates or knots.",
        "Invalid DXF layer name \"a|b\": it must not be empty or contain control characters or any of < > / \\ \" : ; ? * | = `.",
        "There are no sections to merge.",
        "All sections must have the same degree to be merged.",
        "min_knot_gap must be between 0 and 0.5.",
        "Expected 2 continuity entries, got 3.",
        "Each section needs at least two finite points shaped (n, dim).",
        "Need one control-point count per section.",
        "Control-point count must be at least degree + 1.",
        "Smoothing weight must be finite and nonnegative.",
        "Regularization must be finite and nonnegative.",
        "Parameterization exponent must be finite and nonnegative.",
        "max_nfev must be at least 1 or None.",
        "Need one knot vector per section.",
        "Tolerance must be positive.",
        "max_iterations must be at least 1.",
        "NACA 4-digit code must have four digits.",
        "Need at least two points per side.",
        "Leading edge found at an end; expected an airfoil (TE -> LE -> TE).",
        "The leading edge is at the trailing edge; expected an airfoil (TE -> LE -> TE).",
        "A knot to insert must lie strictly inside the curve's domain.",
        "The knots to refine to must hold every knot of the curve.",
        "Weights must be finite and nonnegative, and add up to 1.",
        "Need at least one chain to mix.",
        "Need one weight per chain.",
        "Every chain needs the same number of sections, at least one.",
        "Every section needs the same degree.",
        "Section 2 does not have the same parameter domain in every chain.",
    ];

    /// The system's reasons a user meets are said in the active language,
    /// without its error number; any other is the system's own text, named
    /// as that. On Windows the kinds are told from its error codes.
    #[test]
    fn the_systems_reasons_are_said_in_the_active_language() {
        use std::io::{Error, ErrorKind};
        let said = |locale, error| with_locale(locale, || io_error(error).0);
        for (kind, english, german) in [
            (ErrorKind::NotFound, "The file or folder was not found", "Die Datei oder der Ordner wurde nicht gefunden"),
            (
                ErrorKind::PermissionDenied,
                "Access is denied, for want of permission or because another program uses it",
                "Der Zugriff ist verweigert, weil die Berechtigung fehlt oder ein anderes Programm darauf zugreift",
            ),
            (ErrorKind::StorageFull, "The disk is full", "Der Datenträger ist voll"),
            (ErrorKind::ReadOnlyFilesystem, "The disk is write-protected", "Der Datenträger ist schreibgeschützt"),
            (ErrorKind::HostUnreachable, "The network path cannot be reached", "Der Netzwerkpfad ist nicht erreichbar"),
        ] {
            assert_eq!(said(Locale::En, Error::new(kind, "x")), english);
            assert_eq!(said(Locale::De, Error::new(kind, "x")), german);
        }
        assert_eq!(said(Locale::En, Error::other("Das Medium fehlt.")), "The system reports: Das Medium fehlt.");
        assert_eq!(said(Locale::De, Error::other("Das Medium fehlt.")), "Das System meldet: Das Medium fehlt.");
        #[cfg(windows)]
        for (code, english) in [
            (2, "The file or folder was not found"),
            (3, "The file or folder was not found"),
            (5, "Access is denied, for want of permission or because another program uses it"),
            (19, "The disk is write-protected"),
            (32, "Another program is using the file"),
            (33, "Another program is using the file"),
            (53, "The network path cannot be reached"),
            (112, "The disk is full"),
        ] {
            assert_eq!(said(Locale::En, Error::from_raw_os_error(code)), english, "{code}");
        }
    }

    /// In English every error is said as the library said it; in German
    /// each is another text; in the pseudo-locale each comes from the
    /// catalog, with nothing but its data outside the markers.
    #[test]
    fn the_librarys_errors_are_said_in_the_active_language() {
        assert_eq!(SAID.len(), ERRORS.len());
        for text in SAID {
            assert!(ERRORS.iter().any(|s| s.pattern.is_match(text)), "{text}");
            assert_eq!(library(text), text);
            let german = with_locale(Locale::De, || library(text));
            assert_ne!(german, text);
            let pseudo = with_locale(Locale::Pseudo, || library(text));
            let words: String = outside_markers(&pseudo).chars().filter(|c| c.is_alphabetic()).collect();
            assert!(words.is_empty() || ["X", "stl", "ab"].contains(&words.as_str()), "{pseudo}");
        }
        assert_eq!(
            with_locale(Locale::De, || library("Section 2 has no length: its points all coincide.")),
            "Abschnitt 2 hat keine Länge: Alle seine Punkte fallen zusammen."
        );
        assert_eq!(library("The file is locked."), "The file is locked.");
        assert_eq!(with_locale(Locale::De, || library("The file is locked.")), "The file is locked.");
    }

    /// The library writes these texts: a few of them as it makes them,
    /// so a change of its words shows here.
    #[test]
    fn the_list_is_the_librarys() {
        let error = |r: crate::Result<crate::BSpline>| r.unwrap_err().0;
        let p = crate::Vec2::new(0.0, 0.0);
        assert!(SAID.contains(&error(crate::BSpline::new(3, vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.5, 1.0, 1.0], vec![p; 4])).as_str()));
        assert!(SAID.contains(&error(crate::BSpline::new(3, vec![0.0, 1.0], vec![p; 4])).as_str()));
        let naca = bspline_varpro::airfoil::Naca4::new("24", true).map(|_| ()).unwrap_err().0;
        assert!(SAID.contains(&naca.as_str()), "{naca}");
    }
}
