//! Every key of the window, grouped by where it works: the Keyboard
//! shortcuts window (Help > Keyboard shortcuts, F1; Logbook section 7.7).
//! Action descriptions come from `locales/en/main.ftl` via `i18n`; the
//! keys are written here in English and shown in the active language's
//! key names ([`key_text`]).

use crate::i18n;

/// A group: Fluent id of the group name, and `(action_id, shortcut)` pairs.
pub struct Group {
    pub name: &'static str,
    pub keys: &'static [(&'static str, &'static str)],
}

/// Keys the browser keeps for itself (it opens a window or a tab with
/// them, goes to a tab, or closes the page): not the page's.
const BROWSERS_OWN: [&str; 5] = ["Ctrl+N", "Ctrl+Shift+N", "Ctrl+1", "Ctrl+2", "Alt+F4"];

/// The key that ends the app: Alt+F4 closes the window on Windows and
/// Linux; on macOS Cmd+Q is the application menu's Quit, which asks as the
/// window's close does (`macos.rs`).
pub const EXIT: &str = if cfg!(target_os = "macos") { "Cmd+Q" } else { "Alt+F4" };

/// The groups, in the order the window lists them.
pub const GROUPS: [Group; 13] = [
    Group {
        name: "keys-group-anywhere",
        keys: &[
            ("keys-open-any", "Ctrl+O"),
            ("keys-open-project", "Ctrl+Shift+O"),
            ("keys-new-naca", "Ctrl+N"),
            ("keys-paste-airfoil", "Ctrl+V"),
            ("keys-save-project", "Ctrl+S"),
            ("keys-save-project-as", "Ctrl+Shift+S"),
            ("keys-new-project", "Ctrl+Shift+N"),
            ("keys-export-cad", "Ctrl+E"),
            ("keys-undo", "Ctrl+Z"),
            ("keys-redo", "Ctrl+Y or Ctrl+Shift+Z"),
            ("keys-fit-report", "Ctrl+R"),
            ("keys-toggle-sidebar", "Ctrl+B"),
            ("keys-toggle-log", "Ctrl+Shift+E"),
            ("keys-mode-fitting", "Ctrl+1"),
            ("keys-mode-mixing", "Ctrl+2"),
            ("keys-focus-plots", "F6"),
            ("keys-next-attention", "F8"),
            ("keys-prev-attention", "Shift+F8"),
            ("keys-zoom-worst", "Z"),
            ("keys-escape-anywhere", "Esc"),
            ("keys-preferences", "Ctrl+,"),
            ("keys-shortcuts", "F1"),
            ("keys-open-menu", "Alt and its underlined letter"),
            ("keys-exit", EXIT),
        ],
    },
    Group {
        name: "keys-group-fitting",
        keys: &[("keys-fit-spline", "Ctrl+Enter"), ("keys-cancel-fit", "Esc")],
    },
    Group {
        name: "keys-group-log",
        keys: &[
            ("keys-log-move", "Down, Up"),
            ("keys-log-page", "Page Down, Page Up"),
            ("keys-log-ends", "Ctrl+Home, Ctrl+End"),
            ("keys-log-range", "Shift with a move"),
            ("keys-log-focus-only", "Ctrl with a move"),
            ("keys-log-toggle", "Ctrl+Space"),
            ("keys-log-expand", "Right, Left"),
            ("keys-log-expand-all", "Ctrl+Right, Ctrl+Left"),
            ("keys-log-load", "Enter"),
            ("keys-log-select-all", "Ctrl+A"),
            ("keys-log-copy", "Ctrl+C"),
            ("keys-log-delete", "Delete"),
            ("keys-log-views", "R, C"),
            ("keys-log-pivot", "P"),
            ("keys-log-box-select", "Shift+drag, Ctrl+Shift+drag"),
            ("keys-log-filter", "Ctrl+F or /"),
            ("keys-log-filter-pop", "Backspace in the empty filter"),
            ("keys-log-filter-remove", "Backspace or Delete"),
            ("keys-log-filter-keep", "Enter in the filter"),
            ("keys-log-filter-clear", "Esc in the filter"),
        ],
    },
    Group {
        name: "keys-group-mixes",
        keys: &[
            ("keys-mixes-move", "Down, Up"),
            ("keys-mixes-range", "Shift with a move"),
            ("keys-mixes-focus-only", "Ctrl with a move"),
            ("keys-mixes-toggle", "Ctrl+Space"),
            ("keys-mixes-open", "Enter"),
            ("keys-mixes-select-all", "Ctrl+A"),
            ("keys-mixes-copy", "Ctrl+C"),
            ("keys-mixes-delete", "Delete"),
            ("keys-mixes-rows", "R"),
            ("keys-mixes-pivot", "P"),
            ("keys-mixes-filter", "Ctrl+F or /"),
        ],
    },
    Group {
        name: "keys-group-column-menus",
        keys: &[
            ("keys-col-sort", "Enter or Space"),
            ("keys-col-open", "Alt+Down"),
            ("keys-col-keep", "Enter in the condition"),
            ("keys-col-add", "Shift+Enter in the condition"),
        ],
    },
    Group {
        name: "keys-group-points",
        keys: &[
            ("keys-points-move", "Down, Up"),
            ("keys-points-cell", "Right, Left"),
            ("keys-points-page", "Page Down, Page Up"),
            ("keys-points-ends", "Home, End"),
            ("keys-points-range", "Shift with a move"),
            ("keys-points-all", "Ctrl+A"),
            ("keys-points-copy", "Ctrl+C"),
        ],
    },
    Group {
        name: "keys-group-profile",
        keys: &[("keys-profile-pan", "Arrows"), ("keys-profile-zoom", "+, -"), ("keys-profile-reset", "0")],
    },
    Group {
        name: "keys-group-trace",
        keys: &[
            ("keys-trace-step", "Right, Left"),
            ("keys-trace-ends", "Home, End"),
            ("keys-trace-presets", "0 to 3"),
            ("keys-trace-show", "Enter"),
            ("keys-trace-unpin", "Esc"),
        ],
    },
    Group {
        name: "keys-group-fields",
        keys: &[("keys-field-step", "Up, Down"), ("keys-field-commit", "Ctrl+Enter"), ("keys-field-drop", "Esc")],
    },
    Group {
        name: "keys-group-choices",
        keys: &[("keys-choice-move", "Left, Right"), ("keys-choice-open", "Alt+Down"), ("keys-matrix-move", "Arrows")],
    },
    Group {
        name: "keys-group-dialogs",
        keys: &[
            ("keys-dialog-accept", "Enter"),
            ("keys-dialog-cancel", "Esc"),
            ("keys-dialog-tab", "Tab, Shift+Tab"),
            ("keys-dialog-space", "Space"),
            ("keys-dialog-page", "Page Down, Page Up"),
            ("keys-dialog-ends", "Home, End"),
            ("keys-dialog-copy-mistake", "Ctrl+C"),
        ],
    },
    Group {
        name: "keys-group-prefs-temp",
        keys: &[
            ("keys-temp-step", "Left, Right"),
            ("keys-temp-page", "Page Down, Page Up"),
            ("keys-temp-ends", "Home, End"),
            ("keys-temp-neutral", "0"),
        ],
    },
    Group {
        name: "keys-group-empty",
        keys: &[("keys-empty-recent", "1 to 5")],
    },
];

/// The keys said in words, by the message that says them in the active
/// language; every other key is a shortcut whose key names
/// `i18n::shortcut` puts in the active language.
const KEYS_IN_WORDS: [(&str, &str); 15] = [
    ("Ctrl+Y or Ctrl+Shift+Z", "window-key-redo"),
    ("Alt and its underlined letter", "window-key-open-menu"),
    ("Shift with a move", "window-key-shift-move"),
    ("Ctrl with a move", "window-key-ctrl-move"),
    ("Shift+drag, Ctrl+Shift+drag", "window-key-box-select"),
    ("Ctrl+F or /", "window-key-filter"),
    ("Backspace in the empty filter", "window-key-filter-pop"),
    ("Backspace or Delete", "window-key-filter-remove"),
    ("Enter in the filter", "window-key-filter-keep"),
    ("Esc in the filter", "window-key-filter-clear"),
    ("Enter or Space", "window-key-col-sort"),
    ("Enter in the condition", "window-key-col-keep"),
    ("Shift+Enter in the condition", "window-key-col-add"),
    ("0 to 3", "window-key-presets"),
    ("1 to 5", "window-key-recent"),
];

/// A key of [`GROUPS`] as the window shows it, in the active language:
/// "Ctrl+Shift+E" is "Strg+Umschalt+E" in German.
pub fn key_text(key: &'static str) -> &'static str {
    match KEYS_IN_WORDS.iter().find(|(k, _)| *k == key) {
        Some((_, id)) => i18n::s(id),
        // Kept per language as the messages are (a key is no message's id).
        None => spline_airfoil_designer::i18n::intern(key, || i18n::shortcut(key)),
    }
}

/// Whether this copy of the app has the key: the browser leaves out the
/// keys it keeps for itself.
pub fn available(key: &str) -> bool {
    !(cfg!(target_arch = "wasm32") && BROWSERS_OWN.contains(&key))
}

/// `key` where this copy of the app has it ([`available`]), else "": what
/// a menu's item or a button writes beside its text.
pub fn shown(key: &str) -> &str {
    if available(key) {
        key
    } else {
        ""
    }
}

/// The groups' keys that this copy has and that match `filter` (every word
/// of it in the action, the key as shown or the key in English),
/// group by group, in the active language; groups with none left out.
pub fn matching(filter: &str) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    GROUPS
        .iter()
        .map(|g| {
            let keys = g
                .keys
                .iter()
                .filter(|&&(id, key)| {
                    available(key) && crate::widgets::words_match(filter, &format!("{} {} {key}", i18n::s(id), key_text(key)))
                })
                .map(|&(id, key)| (i18n::s(id), key_text(key)))
                .collect::<Vec<_>>();
            (i18n::s(g.name), keys)
        })
        .filter(|(_, keys)| !keys.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key a menu shows is listed in the window, so the two say the
    /// same: the menus' items are a text and its key in app.rs, those of
    /// File and Edit and Fit spline their commands' keys.
    #[test]
    fn every_menu_key_is_listed() {
        let menus = include_str!("app.rs");
        let listed: Vec<&str> = GROUPS.iter().flat_map(|g| g.keys.iter().map(|(_, k)| *k)).collect();
        let is_listed = |key: &str| listed.iter().any(|k| k.split(" or ").chain(k.split(", ")).any(|part| part == key));
        let mut seen = 0;
        for sep in ["\", \"", "), \""] {
            for (k, _) in menus.match_indices(sep) {
                let rest = &menus[k + sep.len()..];
                let Some(end) = rest.find('"') else { continue };
                let key = &rest[..end];
                let function = key.len() > 1 && key.starts_with('F') && key[1..].chars().all(|c| c.is_ascii_digit());
                let modified = ["Ctrl+", "Shift+", "Alt+"].iter().any(|m| key.starts_with(m));
                if !(function || modified || ["Delete", "Esc", "Enter", "Backspace"].contains(&key)) {
                    continue;
                }
                seen += 1;
                assert!(is_listed(key), "the menus' key {key:?} is not in the Keyboard shortcuts window");
            }
        }
        for wrapped in menus.match_indices("keys::shown(\"") {
            let rest = &menus[wrapped.0 + "keys::shown(\"".len()..];
            let key = &rest[..rest.find('"').unwrap()];
            seen += 1;
            assert!(is_listed(key), "{key}");
        }
        // The File and Edit menus', and Fit spline's, from their commands.
        for &command in crate::app::Command::ALL {
            for mode in [crate::mixing::Mode::Fitting, crate::mixing::Mode::Mixing] {
                let key = command.key(mode);
                if !key.is_empty() {
                    seen += 1;
                    assert!(is_listed(key), "{command:?}'s key {key:?} is not in the Keyboard shortcuts window");
                }
            }
        }
        assert!(seen >= 15, "the menus' keys were found ({seen})");
    }

    /// Every key a tooltip names in brackets ("Add matching (Shift+Enter)")
    /// in sources or `locales/en/main.ftl` is listed in the window too.
    #[test]
    fn every_key_a_tooltip_names_is_listed() {
        let listed: Vec<&str> = GROUPS.iter().flat_map(|g| g.keys.iter().map(|(_, k)| *k)).collect();
        let is_listed = |key: &str| {
            listed.iter().any(|k| k.split(" or ").chain(k.split(", ")).any(|part| part == key || part.strip_prefix(key).is_some_and(|rest| rest.starts_with(" in "))))
        };
        let mut texts: Vec<(String, String)> = vec![("locales/en/main.ftl".into(), include_str!("../locales/en/main.ftl").to_string())];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                texts.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
            }
        }
        let mut seen = 0;
        for (where_from, text) in texts {
            for (k, _) in text.match_indices('(') {
                let Some(end) = text[k + 1..].find(')') else { continue };
                let key = &text[k + 1..k + 1 + end];
                let function = key.len() > 1 && key.starts_with('F') && key[1..].chars().all(|c| c.is_ascii_digit());
                let modified = ["Ctrl+", "Shift+", "Alt+"].iter().any(|m| key.starts_with(m)) && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '+');
                if !(function || modified || ["Delete", "Esc", "Enter"].contains(&key)) {
                    continue;
                }
                seen += 1;
                assert!(is_listed(key), "{where_from} names {key:?}, which the Keyboard shortcuts window does not list");
            }
        }
        assert!(seen >= 30, "the tooltips' keys were found ({seen})");
    }

    /// The function keys the window lists that a browser acts on by itself
    /// (F1 its help, F6 the address bar, F3 and F5 find and reload, F7
    /// caret browsing) are claimed by the page, so they reach the app.
    #[test]
    fn the_page_claims_the_function_keys_browsers_take() {
        let page = include_str!("../web/fs.js");
        let browsers = ["F1", "F3", "F5", "F6", "F7"];
        let listed: Vec<&str> = GROUPS.iter().flat_map(|g| g.keys.iter().map(|(_, k)| *k)).flat_map(|k| k.split(", ").chain(k.split(" or "))).collect();
        let mut seen = 0;
        for key in browsers.iter().filter(|k| listed.contains(k)) {
            seen += 1;
            assert!(page.contains(&format!("event.key === \"{key}\"")), "web/fs.js leaves {key} to the browser");
        }
        assert!(seen >= 2, "F1 and F6 are listed ({seen})");
    }

    /// The filter matches actions and keys, case ignored.
    #[test]
    fn the_filter_matches_actions_and_keys() {
        let found = matching("ctrl+shift+e");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, vec![(i18n::s("keys-toggle-log"), "Ctrl+Shift+E")]);
        assert!(matching("cancel").iter().any(|(g, _)| *g == "Fitting"));
        // Every word, wherever it stands, as in the searched lists.
        assert_eq!(matching("log ctrl+shift+e"), matching("ctrl+shift+e"));
        assert!(matching("no such key").is_empty());
        assert_eq!(matching("").len(), GROUPS.len());
    }
}
