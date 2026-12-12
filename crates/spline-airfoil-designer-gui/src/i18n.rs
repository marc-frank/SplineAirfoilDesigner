//! Localization backed by Project Fluent (`locales/en/main.ftl`, `locales/de/main.ftl`).
//!
//! All UI copy and tooltips live in `.ftl` resources embedded at compile time
//! so desktop and browser builds share one source of truth with zero runtime
//! file I/O. Language changes take effect immediately on the next frame.
//! Bidi isolation marks are disabled (`set_use_isolating(false)`) so B612
//! never renders stray isolate glyphs.

#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::HashMap;
#[cfg(not(test))]
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

const EN_FTL: &str = include_str!("../locales/en/main.ftl");
const DE_FTL: &str = include_str!("../locales/de/main.ftl");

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

/// Active resolved locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Locale {
    En = 0,
    De = 1,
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
    if lang == "de" { Locale::De } else { Locale::En }
}

#[cfg(not(test))]
static ACTIVE: AtomicU8 = AtomicU8::new(Locale::En as u8);

#[cfg(test)]
thread_local! {
    static ACTIVE: Cell<u8> = const { Cell::new(Locale::En as u8) };
}

/// Switch the active language immediately.
pub fn set_language(language: Language) {
    let val = language.resolve() as u8;
    #[cfg(not(test))]
    ACTIVE.store(val, Ordering::Relaxed);
    #[cfg(test)]
    ACTIVE.with(|c| c.set(val));
}

/// Currently active resolved locale.
pub fn active() -> Locale {
    #[cfg(not(test))]
    let val = ACTIVE.load(Ordering::Relaxed);
    #[cfg(test)]
    let val = ACTIVE.with(Cell::get);
    match val {
        1 => Locale::De,
        _ => Locale::En,
    }
}

fn make_bundle(lang_tag: &str, ftl: &str) -> FluentBundle<FluentResource> {
    let resource = FluentResource::try_new(ftl.to_string()).unwrap_or_else(|(_, e)| panic!("locales/{lang_tag}/main.ftl parse error: {e:?}"));
    let lang: LanguageIdentifier = lang_tag.parse().expect("valid language identifier");
    let mut bundle = FluentBundle::new(vec![lang]);
    bundle.set_use_isolating(false);
    bundle.add_resource(resource).unwrap_or_else(|e| panic!("locales/{lang_tag}/main.ftl duplicate ids: {e:?}"));
    bundle
}

struct Bundles {
    en: FluentBundle<FluentResource>,
    de: FluentBundle<FluentResource>,
}

impl Bundles {
    fn new() -> Self {
        Self { en: make_bundle("en", EN_FTL), de: make_bundle("de", DE_FTL) }
    }

    fn get(&self, locale: Locale) -> &FluentBundle<FluentResource> {
        match locale {
            Locale::En => &self.en,
            Locale::De => &self.de,
        }
    }
}

thread_local! {
    static BUNDLES: RefCell<Bundles> = RefCell::new(Bundles::new());
}

static INTERNED: LazyLock<Mutex<HashMap<(Locale, &'static str), &'static str>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn format_in(bundles: &Bundles, locale: Locale, id: &str, args: Option<&FluentArgs<'_>>) -> String {
    let primary = bundles.get(locale);
    let (bundle, msg) = match primary.get_message(id) {
        Some(m) => (primary, m),
        None => match bundles.en.get_message(id) {
            Some(m) => (&bundles.en, m),
            None => {
                debug_assert!(false, "missing Fluent message id: {id}");
                return id.to_string();
            }
        },
    };
    let Some(pattern) = msg.value() else {
        debug_assert!(false, "Fluent message {id} has no value");
        return id.to_string();
    };
    let mut errors = Vec::new();
    let out = bundle.format_pattern(pattern, args, &mut errors);
    debug_assert!(errors.is_empty(), "Fluent errors formatting {id}: {errors:?}");
    out.into_owned()
}

/// Look up a static Fluent message by id in the active language.
pub fn t(id: &str) -> String {
    let locale = active();
    BUNDLES.with(|b| format_in(&b.borrow(), locale, id, None))
}

/// Look up a Fluent message with named arguments in the active language.
pub fn tf<'a>(id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
    let locale = active();
    let mut fluent_args = FluentArgs::with_capacity(args.len());
    for (k, v) in args {
        fluent_args.set(*k, v.clone());
    }
    BUNDLES.with(|b| format_in(&b.borrow(), locale, id, Some(&fluent_args)))
}

/// Look up a static Fluent message and intern it as `&'static str` per locale
/// for zero per-frame allocation on fixed labels and tooltips.
pub fn s(id: &'static str) -> &'static str {
    let locale = active();
    let mut cache = INTERNED.lock().unwrap();
    if let Some(&cached) = cache.get(&(locale, id)) {
        return cached;
    }
    let text = BUNDLES.with(|b| format_in(&b.borrow(), locale, id, None));
    let leaked: &'static str = Box::leak(text.into_boxed_str());
    cache.insert((locale, id), leaked);
    leaked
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
        "Single span" => "label-single-span",
        "Sections" => "label-sections",
        "Continuity" => "label-continuity",
        "Per junction" => "label-per-junction",
        "Corners" => "label-corners",
        "Join with G0" => "label-join-g0",
        "Optimizer" => "label-optimizer",
        "Knots" => "label-knots",
        "Parameterization" => "label-parameterization",
        "Knot spacing" => "label-knot-spacing",
        "Smoothing" => "label-smoothing",
        "Junctions" => "label-junctions",
        "Optimize positions" => "label-optimize-positions",
        "Live preview" => "label-live-preview",
        "Curve" => "label-curve",
        "Solver" => "label-solver",
        "Auto" => "label-auto",
        "Fit spline" => "label-fit-spline",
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
    use std::collections::BTreeSet;

    fn parse_ids(ftl: &str) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        for line in ftl.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || line.starts_with(' ') || line.starts_with('\t') {
                continue;
            }
            if let Some((id, _)) = trimmed.split_once('=') {
                assert!(ids.insert(id.trim().to_string()), "duplicate id {}", id.trim());
            }
        }
        ids
    }

    #[test]
    fn en_and_de_ftl_parse_and_have_exact_key_parity() {
        let bundles = Bundles::new();
        let en_ids = parse_ids(EN_FTL);
        let de_ids = parse_ids(DE_FTL);
        assert!(en_ids.len() >= 250, "expected full catalog, found {}", en_ids.len());
        let missing_in_de: Vec<_> = en_ids.difference(&de_ids).collect();
        let extra_in_de: Vec<_> = de_ids.difference(&en_ids).collect();
        assert!(missing_in_de.is_empty(), "missing in locales/de/main.ftl: {missing_in_de:?}");
        assert!(extra_in_de.is_empty(), "extra in locales/de/main.ftl: {extra_in_de:?}");
        for id in &en_ids {
            assert!(bundles.en.has_message(id), "en bundle missing {id}");
            assert!(bundles.de.has_message(id), "de bundle missing {id}");
        }
    }

    #[test]
    fn every_i18n_key_referenced_in_src_exists_in_both_locales() {
        let bundles = Bundles::new();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked = 0usize;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy();
            if name == "i18n.rs" || name == "ui_tests.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for prefix in ["i18n::t(\"", "i18n::s(\"", "i18n::tf(\""] {
                let mut rest = text.as_str();
                while let Some(pos) = rest.find(prefix) {
                    let after = &rest[pos + prefix.len()..];
                    let Some(end) = after.find('"') else { break };
                    let key = &after[..end];
                    assert!(bundles.en.has_message(key), "{name} references missing en key {key:?}");
                    assert!(bundles.de.has_message(key), "{name} references missing de key {key:?}");
                    checked += 1;
                    rest = &after[end + 1..];
                }
            }
        }
        assert!(checked >= 50, "expected wired i18n call sites, found {checked}");
    }

    #[test]
    fn all_ftl_messages_obey_logbook_copy_rules() {
        for (lang, ftl) in [("en", EN_FTL), ("de", DE_FTL)] {
            for (idx, line) in ftl.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                assert!(!trimmed.contains(" pts"), "{lang}:{}: abbreviation 'pts': {trimmed}", idx + 1);
                assert!(!trimmed.contains("Ctrl pts"), "{lang}:{}: abbreviation 'Ctrl pts': {trimmed}", idx + 1);
                assert!(!trimmed.contains('·') && !trimmed.contains('•'), "{lang}:{}: bullet/middle dot: {trimmed}", idx + 1);
                assert!(
                    !trimmed.chars().any(|c| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF)),
                    "{lang}:{}: emoji in copy: {trimmed}",
                    idx + 1
                );
            }
        }
    }

    #[test]
    fn fluent_plurals_and_live_language_switching_work() {
        let bundles = Bundles::new();
        let mut a1 = FluentArgs::new();
        a1.set("count", 1);
        let mut a3 = FluentArgs::new();
        a3.set("count", 3);
        assert_eq!(format_in(&bundles, Locale::En, "msg-log-unseen-tip", Some(&a1)), "Session message log (1 unread error)");
        assert_eq!(format_in(&bundles, Locale::En, "msg-log-unseen-tip", Some(&a3)), "Session message log (3 unread errors)");
        assert_eq!(format_in(&bundles, Locale::De, "msg-log-unseen-tip", Some(&a1)), "Meldungsprotokoll dieser Sitzung (1 ungelesener Fehler)");
        assert_eq!(format_in(&bundles, Locale::De, "msg-log-unseen-tip", Some(&a3)), "Meldungsprotokoll dieser Sitzung (3 ungelesene Fehler)");
        assert_eq!(format_in(&bundles, Locale::De, "label-control-points", None), "Kontrollpunkte");
        assert_eq!(format_in(&bundles, Locale::En, "label-control-points", None), "Control points");
    }
}
