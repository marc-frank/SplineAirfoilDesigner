//! Localization of the window, backed by Project Fluent.
//!
//! The runtime, the active locale and the helpers live in the core crate
//! (`spline_airfoil_designer::i18n`); this module adds the window's
//! catalog and keeps the window's API: [`t`], [`tf`], [`s`], [`label`],
//! [`Language`], [`Locale`], [`set_language`], [`active`].
//!
//! The window's texts are in `locales/{en,de}/*.ftl`, one file per area
//! ([`GUI_FILES`]), loaded with the core's `core.ftl` into one bundle per
//! language: the window finds its own messages and the core's, and an id
//! defined twice across all the files fails loudly. Each area's ids start
//! with its file's name (`actions-`, `dialogs-`, `plots-`, `runlog-`,
//! `fitting-`, `window-`, `i18n-`, `mixing-`; `core-` in the core; `main.ftl`
//! predates the rule).
//!
//! Language changes take effect on the next frame. Under `cfg(test)`
//! [`set_language`] switches only the calling thread (the core's
//! per-thread override), so window tests running side by side keep their
//! own language; threads a test starts read English unless their closure
//! is wrapped in [`carry`].

use spline_airfoil_designer::i18n::{self as core, Catalog, FtlFile, CORE_FILES};
// The whole API, for every module of the window, used or not yet.
#[allow(unused_imports)]
pub use spline_airfoil_designer::i18n::{
    active, and_all, and_list, carry, clause, count, english, lower_first, outside_markers, with_locale, FluentValue, Locale,
    ThreadLocale, PSEUDO_CLOSE, PSEUDO_OPEN,
};

macro_rules! ftl {
    ($name:literal) => {
        FtlFile { name: $name, en: include_str!(concat!("../locales/en/", $name)), de: include_str!(concat!("../locales/de/", $name)) }
    };
}

/// The window's `.ftl` files, by area.
pub const GUI_FILES: &[FtlFile] = &[
    ftl!("main.ftl"),
    ftl!("i18n.ftl"),
    ftl!("actions.ftl"),
    ftl!("dialogs.ftl"),
    ftl!("plots.ftl"),
    ftl!("runlog.ftl"),
    ftl!("fitting.ftl"),
    ftl!("window.ftl"),
    ftl!("mixing.ftl"),
];

/// The window's `.ftl` files as this copy of the app reads them. The
/// shortcuts are the Command key's in the Mac app (`Modifiers::COMMAND`)
/// and Ctrl's elsewhere; the files name Ctrl, which the Mac app replaces
/// here by that key's name, so every text and every shortcut shown
/// ([`shortcut`]) names the key the app takes. A page in a Mac's browser
/// takes both keys and names Ctrl.
fn files(mac: bool) -> Vec<FtlFile> {
    let named = |text: &'static str, ctrl, command| if mac { &*text.replace(ctrl, command).leak() } else { text };
    GUI_FILES.iter().map(|f| FtlFile { name: f.name, en: named(f.en, "Ctrl", "Cmd"), de: named(f.de, "Strg", "Befehl") }).collect()
}

static FILES: std::sync::LazyLock<Vec<FtlFile>> = std::sync::LazyLock::new(|| files(cfg!(target_os = "macos")));

thread_local! {
    static CATALOG: Catalog = Catalog::new(&[&FILES, CORE_FILES]);
}

/// `status` with `more`, whole sentences, after it: a status of one
/// sentence has no full stop alone and takes it here.
pub fn followed_by(status: &str, more: &str) -> String {
    match status.trim_end() {
        "" => more.to_string(),
        s if s.ends_with('.') => format!("{s} {more}"),
        s => format!("{s}. {more}"),
    }
}

/// The user's saved language preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    System,
    English,
    German,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::System, Self::English, Self::German];

    pub fn from_value(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Self::English,
            "de" | "german" | "deutsch" => Self::German,
            _ => Self::System,
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::English => "en",
            Self::German => "de",
        }
    }

    /// Display label in Preferences: language names stay in their autonym
    /// so a user can always recognize them regardless of active language.
    pub fn label(self) -> &'static str {
        match self {
            Self::System => s("prefs-language-system"),
            Self::English => "English",
            Self::German => "Deutsch",
        }
    }

    pub fn resolve(self) -> Locale {
        match self {
            Self::English => Locale::En,
            Self::German => Locale::De,
            Self::System => system_locale(),
        }
    }
}

fn system_locale() -> Locale {
    if cfg!(test) {
        return Locale::En;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let tag = sys_locale::get_locale().unwrap_or_default();
    #[cfg(target_arch = "wasm32")]
    let tag = crate::web::language();
    let lang = tag.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    if lang == "de" {
        Locale::De
    } else {
        Locale::En
    }
}

/// Switches the language at once: the whole process, or under
/// `cfg(test)` the calling thread only. A thread in the pseudo-locale
/// stays in it (completeness tests open windows, which set the saved
/// language).
pub fn set_language(language: Language) {
    let locale = language.resolve();
    #[cfg(not(test))]
    core::set_locale(locale);
    #[cfg(test)]
    if core::thread_locale() != Some(Locale::Pseudo) {
        core::set_thread_locale(Some(locale));
    }
}

/// A message by id in the active language (the window's or the core's).
pub fn t(id: &str) -> String {
    CATALOG.with(|c| c.t(id))
}

/// A message with named arguments in the active language: a number that
/// chooses a plural goes in as [`count`], other numbers as text already
/// formatted (`spline_airfoil_designer::formatting`), names as text.
pub fn tf<'a>(id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
    CATALOG.with(|c| c.tf(id, args))
}

/// A message without arguments, kept per language as `&'static str` (no
/// allocation per frame for fixed labels and tooltips).
pub fn s(id: &'static str) -> &'static str {
    core::intern(id, || t(id))
}

/// A message whose arguments are the same for the life of the process (a
/// limit, a step), kept as [`s`] keeps one without.
pub fn sf(id: &'static str, args: &[(&str, FluentValue)]) -> &'static str {
    core::intern(id, || tf(id, args))
}

/// The message of a menu's item without its access key's mark, for the
/// button, icon or context menu that does what the item does: one message
/// names both.
pub fn unmarked(id: &'static str) -> String {
    crate::menu::access_key(s(id)).0
}

/// A shortcut in the active language's key names: "Ctrl+Shift+S" is
/// "Strg+Umschalt+S" in German. Keys are joined by "+", shortcuts by ", ";
/// other names (letters, F8, Alt) stay; the Mac app shows Ctrl as Cmd
/// ([`files`]). Prose around keys ("Ctrl+Y or Ctrl+Shift+Z", "Shift with a
/// move") belongs in a message instead.
pub fn shortcut(text: &str) -> String {
    text.split(", ").map(|chord| chord.split('+').map(key_name).collect::<Vec<_>>().join("+")).collect::<Vec<_>>().join(", ")
}

fn key_name(key: &str) -> String {
    let id = match key {
        "Ctrl" => "i18n-key-ctrl",
        "Shift" => "i18n-key-shift",
        "Alt" => "i18n-key-alt",
        "Cmd" => "i18n-key-cmd",
        "Enter" => "i18n-key-enter",
        "Esc" => "i18n-key-esc",
        "Delete" => "i18n-key-delete",
        "Backspace" => "i18n-key-backspace",
        "Space" => "i18n-key-space",
        "Tab" => "i18n-key-tab",
        "Home" => "i18n-key-home",
        "End" => "i18n-key-end",
        "Up" => "i18n-key-up",
        "Down" => "i18n-key-down",
        "Left" => "i18n-key-left",
        "Right" => "i18n-key-right",
        "Page Up" => "i18n-key-page-up",
        "Page Down" => "i18n-key-page-down",
        "Arrows" => "i18n-key-arrows",
        _ => return key.to_string(),
    };
    t(id)
}

/// Translate a canonical sidebar/choice label into the active language.
/// Keeps `theme::SETTINGS_LABELS` and `theme::SETTINGS_CHOICES` canonical
/// while rendering localized text and measuring localized grid widths.
pub fn label(canonical: &'static str) -> &'static str {
    let key = match canonical {
        "Goal" => "label-goal",
        "Target" => "label-target",
        "Max deviation" => "label-max-deviation",
        "RMS deviation" => "label-rms-deviation",
        "Degree" => "label-degree",
        "Control points" => "label-control-points",
        "Start count" => "label-start-count",
        "Step" => "label-step",
        "Bézier" => "label-bezier",
        "Sections" => "label-sections",
        "Continuity" => "label-continuity",
        "Per junction" => "label-per-junction",
        "Corners" => "label-corners",
        "Optimizer" => "label-optimizer",
        "Knots" => "label-knots",
        "Parameterization" => "label-parameterization",
        "Knot spacing" => "label-knot-spacing",
        "Smoothing" => "label-smoothing",
        "Junctions" => "label-junctions",
        "Live preview" => "label-live-preview",
        "Curve" => "label-curve",
        "Solver" => "label-solver",
        "Fixed count" => "choice-fixed-count",
        "Tolerance" => "choice-tolerance",
        "Uniform" => "choice-uniform",
        "Free" => "choice-free",
        "Centripetal" => "choice-centripetal",
        "Arc length" => "choice-arc-length",
        "Minimal" => "choice-minimal",
        "Moderate" => "choice-moderate",
        "Detailed" => "choice-detailed",
        _ => return canonical,
    };
    s(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// Every `.ftl` file of the window and the core.
    fn all_files() -> Vec<FtlFile> {
        GUI_FILES.iter().chain(CORE_FILES).copied().collect()
    }

    fn catalog() -> Catalog {
        Catalog::new(&[GUI_FILES, CORE_FILES])
    }

    fn sorted(ids: &[String]) -> Vec<String> {
        let mut ids = ids.to_vec();
        ids.sort();
        ids
    }

    #[test]
    fn every_ftl_file_parses_and_en_and_de_have_the_same_ids() {
        let catalog = catalog();
        for file in all_files() {
            for (lang, source) in [("en", file.en), ("de", file.de)] {
                let errors = core::parse_errors(source);
                assert!(errors.is_empty(), "locales/{lang}/{} does not parse: {errors:#?}", file.name);
            }
            let (en, de) = (core::message_ids(file.en), core::message_ids(file.de));
            let (en_set, de_set): (BTreeSet<_>, BTreeSet<_>) = (en.iter().collect(), de.iter().collect());
            assert_eq!(en_set.len(), en.len(), "locales/en/{} repeats an id", file.name);
            assert_eq!(de_set.len(), de.len(), "locales/de/{} repeats an id", file.name);
            let missing_in_de: Vec<_> = en_set.difference(&de_set).collect();
            let extra_in_de: Vec<_> = de_set.difference(&en_set).collect();
            assert!(missing_in_de.is_empty(), "missing in locales/de/{}: {missing_in_de:?}", file.name);
            assert!(extra_in_de.is_empty(), "extra in locales/de/{}: {extra_in_de:?}", file.name);
            assert_eq!(sorted(&en), sorted(&de));
            for id in en.iter().filter(|id| !id.starts_with('-')) {
                assert!(catalog.has_message(Locale::En, id), "en bundle missing {id}");
                assert!(catalog.has_message(Locale::De, id), "de bundle missing {id}");
            }
        }
        let main = core::message_ids(GUI_FILES[0].en);
        assert!(main.len() >= 250, "expected the full catalog in main.ftl, found {}", main.len());
    }

    /// An id is defined in one file only, and a file's ids start with its
    /// area (`actions.ftl`: `actions-`); main.ftl predates the rule.
    #[test]
    fn ids_are_unique_across_files_and_carry_their_area() {
        let mut files_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for file in all_files() {
            for (lang, source) in [("en", file.en), ("de", file.de)] {
                for id in core::message_ids(source) {
                    files_of.entry(format!("{lang} {id}")).or_default().push(file.name.to_string());
                }
            }
            if file.name == "main.ftl" {
                continue;
            }
            let area = format!("{}-", file.name.trim_end_matches(".ftl"));
            for id in core::message_ids(file.en).iter().filter(|id| !id.starts_with('-')) {
                assert!(id.starts_with(&area), "{}: {id} does not start with {area}", file.name);
            }
        }
        let repeated: Vec<_> = files_of.iter().filter(|(_, files)| files.len() > 1).collect();
        assert!(repeated.is_empty(), "ids defined more than once: {repeated:#?}");
    }

    /// Every id the code of the window, the core and the worker names
    /// exists in both languages: quoted ids with a known area, and the
    /// argument of every `i18n::t("`, `i18n::s("` and `i18n::tf("`.
    #[test]
    fn every_i18n_key_referenced_in_src_exists_in_both_locales() {
        let catalog = catalog();
        let mut prefixes: BTreeSet<String> =
            ["actions", "dialogs", "plots", "runlog", "fitting", "window", "core", "i18n"].iter().map(|p| p.to_string()).collect();
        for file in all_files() {
            for id in core::message_ids(file.en) {
                if let Some((first, _)) = id.split_once('-').filter(|(f, _)| !f.is_empty()) {
                    prefixes.insert(first.to_string());
                }
            }
        }
        let prefixes: Vec<&str> = prefixes.iter().map(String::as_str).collect();
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let mut missing = Vec::new();
        let mut checked = 0usize;
        for dir in ["spline-airfoil-designer-gui/src", "spline-airfoil-designer/src", "spline-airfoil-designer-worker/src"] {
            let sources = core::rust_sources(&crates.join(dir));
            assert!(!sources.is_empty(), "no sources in {dir}");
            for (name, text) in sources {
                let mut ids = core::quoted_ids(&text, &prefixes);
                for call in ["i18n::t(\"", "i18n::s(\"", "i18n::tf(\""] {
                    for (k, _) in text.match_indices(call) {
                        let after = &text[k + call.len()..];
                        let end = after.find('"').unwrap_or(0);
                        let id = &after[..end];
                        if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                            ids.push(id.to_string());
                        }
                    }
                }
                for id in ids {
                    checked += 1;
                    if !catalog.has_message(Locale::En, &id) || !catalog.has_message(Locale::De, &id) {
                        missing.push(format!("{name}: {id}"));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "ids the code names that no .ftl defines: {missing:#?}");
        assert!(checked >= 50, "expected wired i18n call sites, found {checked}");
    }

    /// A German message uses only variables its English one is given.
    #[test]
    fn german_messages_use_only_the_english_variables() {
        for file in all_files() {
            let en = core::message_variables(file.en);
            for (id, vars) in core::message_variables(file.de) {
                let given = en.get(&id).cloned().unwrap_or_default();
                let unknown: Vec<_> = vars.difference(&given).collect();
                assert!(unknown.is_empty(), "locales/de/{}: {id} uses {unknown:?}, which English does not", file.name);
            }
        }
    }

    #[test]
    fn all_ftl_messages_obey_logbook_copy_rules() {
        for file in all_files() {
            for (locale, source) in [(Locale::En, file.en), (Locale::De, file.de)] {
                let problems = core::copy_rule_problems(locale, source);
                assert!(problems.is_empty(), "locales/{}/{}: {problems:#?}", locale.tag(), file.name);
            }
        }
    }

    /// No message writes a decimal sign or a thousands separator itself: they
    /// are the system's, not the language's, so such a number is an argument
    /// ([`number`], [`count`]). Versions are names. Review finding 901.
    ///
    /// [`number`]: spline_airfoil_designer::formatting::number
    #[test]
    fn no_message_writes_a_number_with_a_separator_of_its_own() {
        const VERSIONS: [&str; 2] = ["actions-convert-question", "dialogs-fonts-b612"];
        let separated = |line: &str| {
            let c: Vec<char> = line.chars().collect();
            c.windows(3).any(|w| w[0].is_ascii_digit() && matches!(w[1], '.' | ',') && w[2].is_ascii_digit())
        };
        let written: Vec<&str> = all_files()
            .iter()
            .flat_map(|f| f.en.lines().chain(f.de.lines()))
            .filter(|l| !l.starts_with('#') && separated(l) && !VERSIONS.iter().any(|id| l.starts_with(id)))
            .collect();
        assert_eq!(written, Vec::<&str>::new());
    }

    /// The German reasons that are whole sentences begin with a capital,
    /// as they follow a colon. Review finding 634.
    #[test]
    fn a_german_reason_after_a_colon_begins_with_a_capital() {
        const REASONS: [&str; 14] = [
            "actions-fit-stopped", "actions-worker-", "actions-web-cannot", "actions-web-file-", "actions-web-download-", "actions-web-no-", "fitting-update-",
            "core-check-", "core-curve-", "core-cut-", "core-json-", "core-wire-run-back", "core-wire-shape", "core-wire-inserted-junction",
        ];
        let lower: Vec<&str> = all_files()
            .iter()
            .flat_map(|f| f.de.lines())
            .filter(|l| REASONS.iter().any(|r| l.starts_with(r)))
            .filter(|l| l.split_once(" = ").is_some_and(|(_, text)| text.starts_with(char::is_lowercase)))
            .collect();
        assert_eq!(lower, Vec::<&str>::new());
    }

    /// The messages with a count that German words for one alone, English
    /// too, but for those whose English words have one form. Review finding
    /// 596.
    #[test]
    fn english_words_a_count_of_one_where_german_does() {
        const ONE_FORM: [&str; 6] =
            ["actions-loaded-some-unread", "fitting-sweep-failed", "runlog-count-kind-not-converged", "runlog-count-kind-failed", "runlog-token-more", "window-chain-more"];
        // The ids of the messages with a variant for one.
        let with_one = |source: &'static str| {
            let (mut id, mut ids) = ("", BTreeSet::new());
            for line in source.lines() {
                if line.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    id = line.split([' ', '=']).next().unwrap();
                }
                if line.contains("[one]") {
                    ids.insert(id);
                }
            }
            ids
        };
        let missing: Vec<_> = all_files()
            .iter()
            .flat_map(|f| with_one(f.de).difference(&with_one(f.en)).copied().collect::<Vec<_>>())
            .filter(|id| !ONE_FORM.contains(id))
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
        let args = [("extrema", 1.into()), ("inflections", 1.into())];
        assert_eq!(tf("plots-fairness-summary", &args), "1 extremum, 1 inflection");
        assert_eq!(tf("plots-fairness-summary-uncounted", &[("extrema", 1.into())]), "1 extremum, inflections not counted");
        assert_eq!(tf("runlog-points-about", &[("name", "a".into()), ("count", 1.into())]), "a: 1 point");
        let args = [("what", "Run 4".into()), ("number", 1.into()), ("total", 1.into())];
        assert_eq!(tf("runlog-attention-place", &args), "Run 4: 1 of 1 that needs attention");
    }

    #[test]
    fn fluent_plurals_and_live_language_switching_work() {
        let catalog = catalog();
        let format = |locale: Locale, id: &str, n: Option<usize>| {
            let mut args = core::FluentArgs::new();
            if let Some(n) = n {
                args.set("count", n);
            }
            catalog.format(locale, id, Some(&args))
        };
        assert_eq!(format(Locale::En, "msg-log-unseen-tip", Some(1)), "Session message log (1 unread error)");
        assert_eq!(format(Locale::En, "msg-log-unseen-tip", Some(3)), "Session message log (3 unread errors)");
        assert_eq!(format(Locale::De, "msg-log-unseen-tip", Some(1)), "Meldungsprotokoll dieser Sitzung (1 ungelesener Fehler)");
        assert_eq!(format(Locale::De, "msg-log-unseen-tip", Some(3)), "Meldungsprotokoll dieser Sitzung (3 ungelesene Fehler)");
        assert_eq!(format(Locale::De, "label-control-points", None), "Kontrollpunkte");
        assert_eq!(format(Locale::En, "label-control-points", None), "Control points");
        assert_eq!(format(Locale::Pseudo, "label-control-points", None), "⟪Control points⟫");
    }

    /// The window finds the core's messages, and its helpers follow the
    /// language.
    #[test]
    fn the_window_reads_the_cores_messages() {
        assert_eq!(and_list(&["a", "b", "c"]), "a, b and c");
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(and_list(&["a", "b", "c"]), "a, b und c");
    }

    /// Switching the language in a test switches its thread only: the
    /// tests beside it keep theirs; [`carry`] takes it to a thread.
    #[test]
    fn set_language_switches_only_this_thread() {
        set_language(Language::German);
        assert_eq!(active(), Locale::De);
        assert_eq!(s("label-control-points"), "Kontrollpunkte");
        assert_eq!(label("Control points"), "Kontrollpunkte");
        assert_eq!(std::thread::spawn(|| s("label-control-points")).join().unwrap(), "Control points");
        assert_eq!(std::thread::spawn(carry(|| s("label-control-points"))).join().unwrap(), "Kontrollpunkte");
        set_language(Language::English);
        assert_eq!(s("label-control-points"), "Control points");
    }

    /// Under the pseudo-locale every message, the window's and the core's,
    /// is marked, and opening a window (which sets the saved language)
    /// keeps it.
    #[test]
    fn the_pseudo_locale_marks_every_message() {
        let _pseudo = ThreadLocale::pseudo();
        assert_eq!(t("label-control-points"), "⟪Control points⟫");
        assert_eq!(s("menu-file"), "⟪&File⟫");
        assert_eq!(label("Control points"), "⟪Control points⟫");
        assert_eq!(and_list(&["a", "b"]), "⟪a and b⟫");
        set_language(Language::German);
        assert_eq!(active(), Locale::Pseudo);
        assert_eq!(outside_markers(&format!("{}: 3", t("label-degree"))), ": 3");
    }

    /// The Mac app names the Command key wherever the others name Ctrl, as
    /// every shortcut is that key's there: in the texts and as the name of
    /// the key alone. Review finding 82.
    #[test]
    fn the_mac_app_names_the_command_key() {
        let mac = files(true);
        for file in &mac {
            assert!(!file.en.contains("Ctrl") && !file.de.contains("Strg"), "{}", file.name);
        }
        let catalog = Catalog::new(&[&mac, CORE_FILES]);
        let says = |locale, id| catalog.format(locale, id, None);
        assert_eq!(says(Locale::En, "i18n-key-ctrl"), "Cmd");
        assert_eq!(says(Locale::En, "window-no-fit"), "Fit a spline first (Cmd+Enter)");
        assert_eq!(says(Locale::De, "i18n-key-ctrl"), "Befehl");
        assert_eq!(says(Locale::De, "window-no-fit"), "Zuerst einen Spline anpassen (Befehl+Eingabe)");
        for (file, as_it_is) in files(false).iter().zip(GUI_FILES) {
            assert_eq!((file.en, file.de), (as_it_is.en, as_it_is.de), "Ctrl on the others");
        }
    }

    #[test]
    fn shortcuts_use_the_active_languages_key_names() {
        let keys = [
            "Ctrl",
            "Shift",
            "Alt",
            "Cmd",
            "Enter",
            "Esc",
            "Delete",
            "Backspace",
            "Space",
            "Tab",
            "Home",
            "End",
            "Up",
            "Down",
            "Left",
            "Right",
            "Page Up",
            "Page Down",
            "Arrows",
        ];
        for key in keys {
            assert_eq!(shortcut(key), key, "English keeps the key's name");
        }
        assert_eq!(shortcut("Ctrl+Shift+S"), "Ctrl+Shift+S");
        assert_eq!(shortcut("F8"), "F8");
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(shortcut("Ctrl+Shift+S"), "Strg+Umschalt+S");
        assert_eq!(shortcut("Ctrl+Home, Ctrl+End"), "Strg+Pos1, Strg+Ende");
        assert_eq!(shortcut("Delete"), "Entf");
        assert_eq!(shortcut("Alt+F4"), "Alt+F4");
        assert_eq!(shortcut("Cmd+Q"), "Befehl+Q");
        // The glossary's names of the arrow keys.
        let arrows = ["Up", "Down", "Left", "Right", "Arrows"].map(shortcut);
        assert_eq!(arrows, ["Pfeil auf", "Pfeil ab", "Pfeil links", "Pfeil rechts", "Pfeiltasten"]);
    }
}
