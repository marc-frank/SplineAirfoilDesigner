//! Localization backed by Project Fluent (`locales/en/main.ftl`).
//!
//! All UI copy and tooltips live in `.ftl` resources embedded at compile time
//! so desktop and browser builds share one source of truth with zero runtime
//! file I/O. Bidi isolation marks are disabled (`set_use_isolating(false)`)
//! so B612 never renders stray isolate glyphs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

const EN_FTL: &str = include_str!("../locales/en/main.ftl");

fn make_bundle() -> FluentBundle<FluentResource> {
    let resource = FluentResource::try_new(EN_FTL.to_string()).expect("locales/en/main.ftl must be valid Fluent");
    let lang: LanguageIdentifier = "en".parse().expect("valid language identifier");
    let mut bundle = FluentBundle::new(vec![lang]);
    bundle.set_use_isolating(false);
    bundle.add_resource(resource).expect("locales/en/main.ftl must have no duplicate message ids");
    bundle
}

thread_local! {
    static BUNDLE: RefCell<FluentBundle<FluentResource>> = RefCell::new(make_bundle());
}

static INTERNED: LazyLock<Mutex<HashMap<&'static str, &'static str>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Look up a static Fluent message by id.
pub fn t(id: &str) -> String {
    BUNDLE.with(|bundle| {
        let bundle = bundle.borrow();
        let Some(msg) = bundle.get_message(id) else {
            debug_assert!(false, "missing Fluent message id: {id}");
            return id.to_string();
        };
        let Some(pattern) = msg.value() else {
            debug_assert!(false, "Fluent message {id} has no value");
            return id.to_string();
        };
        let mut errors = Vec::new();
        let out = bundle.format_pattern(pattern, None, &mut errors);
        debug_assert!(errors.is_empty(), "Fluent errors formatting {id}: {errors:?}");
        out.into_owned()
    })
}

/// Look up a Fluent message with named arguments.
pub fn tf<'a>(id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
    BUNDLE.with(|bundle| {
        let bundle = bundle.borrow();
        let Some(msg) = bundle.get_message(id) else {
            debug_assert!(false, "missing Fluent message id: {id}");
            return id.to_string();
        };
        let Some(pattern) = msg.value() else {
            debug_assert!(false, "Fluent message {id} has no value");
            return id.to_string();
        };
        let mut fluent_args = FluentArgs::with_capacity(args.len());
        for (k, v) in args {
            fluent_args.set(*k, v.clone());
        }
        let mut errors = Vec::new();
        let out = bundle.format_pattern(pattern, Some(&fluent_args), &mut errors);
        debug_assert!(errors.is_empty(), "Fluent errors formatting {id}: {errors:?}");
        out.into_owned()
    })
}

/// Look up a static Fluent message and intern it as `&'static str` for zero
/// per-frame allocation on fixed labels and tooltips.
pub fn s(id: &'static str) -> &'static str {
    let mut cache = INTERNED.lock().unwrap();
    if let Some(&cached) = cache.get(id) {
        return cached;
    }
    let leaked: &'static str = Box::leak(t(id).into_boxed_str());
    cache.insert(id, leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_ftl_parses_without_errors_or_duplicates() {
        let bundle = make_bundle();
        let mut count = 0usize;
        for line in EN_FTL.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || line.starts_with(' ') || line.starts_with('\t') {
                continue;
            }
            if let Some((id, _)) = trimmed.split_once('=') {
                let id = id.trim();
                assert!(bundle.has_message(id), "bundle missing parsed id {id}");
                count += 1;
            }
        }
        assert!(count >= 150, "expected full copy catalog, found {count}");
    }

    #[test]
    fn every_i18n_key_referenced_in_src_exists_in_en_ftl() {
        let bundle = make_bundle();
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
                    assert!(bundle.has_message(key), "{name} references missing Fluent key {key:?}");
                    checked += 1;
                    rest = &after[end + 1..];
                }
            }
        }
        assert!(checked >= 50, "expected wired i18n call sites, found {checked}");
    }

    #[test]
    fn all_en_ftl_messages_obey_logbook_copy_rules() {
        for (idx, line) in EN_FTL.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            assert!(!trimmed.contains(" pts"), "line {}: abbreviation 'pts': {trimmed}", idx + 1);
            assert!(!trimmed.contains("Ctrl pts"), "line {}: abbreviation 'Ctrl pts': {trimmed}", idx + 1);
            assert!(!trimmed.contains('·') && !trimmed.contains('•'), "line {}: bullet/middle dot: {trimmed}", idx + 1);
            assert!(
                !trimmed.chars().any(|c| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF)),
                "line {}: emoji in copy: {trimmed}",
                idx + 1
            );
        }
    }

    #[test]
    fn fluent_plurals_and_variables_format_without_bidi_isolates() {
        let one = tf("msg-log-unseen-tip", &[("count", FluentValue::from(1))]);
        let many = tf("msg-log-unseen-tip", &[("count", FluentValue::from(3))]);
        assert_eq!(one, "Session message log (1 unread error)");
        assert_eq!(many, "Session message log (3 unread errors)");
        assert!(!one.contains('\u{2068}') && !many.contains('\u{2068}'));
    }
}
