//! What the fitting library (`bspline_varpro`) says, in the active
//! language.
//!
//! The library is the Python module's too and speaks English. Its errors
//! reach the window where a fit fails, a file holds a curve that is none,
//! or a CAD export is refused; [`library`] says each of them from its
//! variant in the window's language, so a German window shows German. In
//! English it reads as the library writes it, but for a file the system
//! refused, whose reason is named as the system's ([`system`]).
//! [`io_error`] says why the system refused a file.

use bspline_varpro::Error as LibraryError;

use crate::formatting::whole;
use crate::i18n::FluentValue;

/// An error of the fitting library in the active language.
pub fn library(error: &LibraryError) -> String {
    use LibraryError::*;
    let number = |n: &usize| whole(*n as u64);
    let (id, args): (_, Vec<(&str, FluentValue)>) = match error {
        DegreeBelowOne { degree } => ("core-lib-degree-at-least-one", vec![("degree", number(degree))]),
        CountNotAboveDegree { count, degree } => ("core-lib-count-above-degree", vec![("count", number(count)), ("degree", number(degree))]),
        KnotsNotFinite { count } => ("core-lib-knots-finite", vec![("count", number(count))]),
        KnotsDecrease => ("core-lib-knots-nondecreasing", vec![]),
        KnotsNotClamped => ("core-lib-knots-clamped", vec![]),
        InteriorKnotOutside => ("core-lib-interior-knots-inside", vec![]),
        KnotMultiplicity => ("core-lib-interior-knot-multiplicity", vec![]),
        KnotCount => ("core-lib-knots-length", vec![]),
        SectionParameters => ("core-lib-section-parameters", vec![]),
        ChainParameters => ("core-lib-chain-parameters", vec![]),
        ContinuityOrder => ("core-lib-continuity-order", vec![]),
        InvalidContinuity { spec } => ("core-lib-invalid-continuity", vec![("spec", format!("{spec:?}").into())]),
        DerivativeOrder { order, degree } => ("core-lib-derivative-order", vec![("order", number(order)), ("degree", number(degree))]),
        JunctionPerPair => ("core-lib-junction-per-pair", vec![]),
        JunctionOrder { junction } => ("core-lib-junction-order", vec![("junction", number(junction))]),
        SectionEndConditions { section, count } => ("core-lib-section-end-conditions", vec![("section", number(section)), ("count", number(count))]),
        SectionNoLength { section } => ("core-lib-section-no-length", vec![("section", number(section))]),
        SectionTooShort { section, points, count } => ("core-search-section-too-short", vec![("section", number(section)), ("points", number(points)), ("count", number(count)), ("least", number(&(count + 1)))]),
        SectionLimit { section, count, limit } => ("core-lib-section-limit", vec![("section", number(section)), ("count", number(count)), ("limit", number(limit))]),
        Units => ("core-lib-units", vec![]),
        ExportFormat { format } => ("core-lib-export-format", vec![("format", format.as_str().into())]),
        ExportNotFinite => ("core-lib-export-non-finite", vec![]),
        DxfLayer { name } => ("core-lib-dxf-layer", vec![("name", bspline_varpro::numfmt::quoted(name).into()), ("quote", "\"".into())]),
        NoSectionsToMerge => ("core-lib-no-sections-to-merge", vec![]),
        MergeDegrees => ("core-lib-merge-same-degree", vec![]),
        MinKnotGap => ("core-lib-knot-gap", vec![("most", crate::formatting::number(0.5, "g").into())]),
        ContinuityEntries { expected, got } => ("core-chain-continuity-entries", vec![("expected", number(expected)), ("got", number(got))]),
        SectionPoints => ("core-lib-section-points", vec![]),
        CountPerSection => ("core-lib-count-per-section", vec![]),
        CountTooLow => ("core-lib-count-at-least", vec![]),
        Smoothing => ("core-lib-smoothing", vec![]),
        Regularization => ("core-lib-regularization", vec![]),
        ParameterizationExponent => ("core-lib-parameterization-exponent", vec![]),
        MaxNfev => ("core-lib-max-nfev", vec![]),
        KnotVectorPerSection => ("core-lib-knot-vector-per-section", vec![]),
        Tolerance => ("core-search-tolerance-positive", vec![]),
        MaxIterations => ("core-lib-max-iterations", vec![]),
        NacaDigits => ("core-lib-naca-digits", vec![]),
        NacaCamberLine => ("core-lib-naca-camber-line", vec![]),
        PointsPerSide => ("core-lib-two-points-per-side", vec![]),
        NoseAtEnd => ("core-lib-nose-at-end", vec![]),
        InsertOutside => ("core-lib-insert-inside", vec![]),
        RefineKnots => ("core-lib-refine-knots", vec![]),
        MixWeights => ("core-lib-mix-weights", vec![]),
        NoChains => ("core-lib-mix-no-chains", vec![]),
        WeightPerChain => ("core-lib-mix-weight-per-chain", vec![]),
        MixSections => ("core-lib-mix-sections", vec![]),
        MixDegrees => ("core-lib-mix-degree", vec![]),
        MixDomain { section } => ("core-lib-mix-domain", vec![("section", number(section))]),
        NotWritten(text) => return system(text),
    };
    crate::i18n::tf(id, &args)
}

impl From<LibraryError> for crate::Error {
    fn from(error: LibraryError) -> Self {
        crate::Error::new(library(&error))
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{outside_markers, with_locale, Locale};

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

    /// In English every error with a message of its own (all but
    /// `NotWritten`) is said as the library writes it; in German each is
    /// another text; in the pseudo-locale each comes from the catalog, with
    /// nothing but its data outside the markers. That each has a message
    /// the match in [`library`] sees to; that each is tried here, the count
    /// of the catalog's.
    #[test]
    fn the_librarys_errors_are_said_in_the_active_language() {
        use LibraryError::*;
        let errors = [
            DegreeBelowOne { degree: 5 },
            CountNotAboveDegree { count: 8, degree: 5 },
            KnotsNotFinite { count: 8 },
            KnotsDecrease,
            KnotsNotClamped,
            InteriorKnotOutside,
            KnotMultiplicity,
            KnotCount,
            SectionParameters,
            ChainParameters,
            ContinuityOrder,
            InvalidContinuity { spec: "X9".into() },
            DerivativeOrder { order: 4, degree: 5 },
            JunctionPerPair,
            JunctionOrder { junction: 2 },
            SectionEndConditions { section: 2, count: 8 },
            SectionNoLength { section: 2 },
            SectionTooShort { section: 2, points: 5, count: 8 },
            SectionLimit { section: 2, count: 8, limit: 6 },
            Units,
            ExportFormat { format: ".stl".into() },
            ExportNotFinite,
            DxfLayer { name: "a|b".into() },
            NoSectionsToMerge,
            MergeDegrees,
            MinKnotGap,
            ContinuityEntries { expected: 2, got: 3 },
            SectionPoints,
            CountPerSection,
            CountTooLow,
            Smoothing,
            Regularization,
            ParameterizationExponent,
            MaxNfev,
            KnotVectorPerSection,
            Tolerance,
            MaxIterations,
            NacaDigits,
            NacaCamberLine,
            PointsPerSide,
            NoseAtEnd,
            InsertOutside,
            RefineKnots,
            MixWeights,
            NoChains,
            WeightPerChain,
            MixSections,
            MixDegrees,
            MixDomain { section: 2 },
        ];
        let own = include_str!("../locales/en/core.ftl").lines().filter(|l| l.starts_with("core-lib-")).count();
        // Three have a message that the application says too.
        assert_eq!(errors.iter().map(std::mem::discriminant).collect::<std::collections::HashSet<_>>().len(), own + 3);
        for error in &errors {
            let text = error.to_string();
            assert_eq!(library(error), text);
            assert_ne!(with_locale(Locale::De, || library(error)), text);
            let pseudo = with_locale(Locale::Pseudo, || library(error));
            let words: String = outside_markers(&pseudo).chars().filter(|c| c.is_alphabetic()).collect();
            assert!(words.is_empty() || ["X", "stl", "ab"].contains(&words.as_str()), "{pseudo}");
        }
        assert_eq!(
            with_locale(Locale::De, || crate::Error::from(SectionNoLength { section: 2 }).0),
            "Abschnitt 2 hat keine Länge: Alle seine Punkte fallen zusammen."
        );
    }
}
