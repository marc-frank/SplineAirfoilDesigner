//! Every key of the window, grouped by where it works: the Keyboard
//! shortcuts window (Help > Keyboard shortcuts, F1; Logbook section 7.7).
//! Action descriptions come from `locales/en/main.ftl` via `i18n`.

use crate::i18n;

/// A group: Fluent id of the group name, and `(action_id, shortcut)` pairs.
pub struct Group {
    pub name: &'static str,
    pub keys: &'static [(&'static str, &'static str)],
}

/// Keys the browser keeps for itself (it opens a window or a tab with
/// them, or closes the page): not the page's.
const BROWSERS_OWN: [&str; 3] = ["Ctrl+N", "Ctrl+Shift+N", "Alt+F4"];

/// The groups, in the order the window lists them.
pub const GROUPS: [Group; 12] = [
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
            ("keys-toggle-explorer", "Ctrl+Shift+E"),
            ("keys-focus-plots", "F6"),
            ("keys-next-attention", "F8"),
            ("keys-prev-attention", "Shift+F8"),
            ("keys-zoom-worst", "Z"),
            ("keys-escape-anywhere", "Esc"),
            ("keys-shortcuts", "F1"),
            ("keys-open-menu", "Alt and its underlined letter"),
            ("keys-exit", "Alt+F4"),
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
        keys: &[("keys-points-all", "Ctrl+A"), ("keys-points-copy", "Ctrl+C")],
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
            ("keys-trace-unpin", "Esc"),
        ],
    },
    Group {
        name: "keys-group-fields",
        keys: &[("keys-field-step", "Up, Down"), ("keys-field-commit", "Ctrl+Enter")],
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

/// Whether this copy of the app has the key: the browser leaves out the
/// keys it keeps for itself.
pub fn available(key: &str) -> bool {
    !(cfg!(target_arch = "wasm32") && BROWSERS_OWN.contains(&key))
}

/// The groups' keys that this copy has and that match `filter` (in the
/// action or the key, case ignored), group by group; groups with none
/// left out.
pub fn matching(filter: &str) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    let filter = filter.trim().to_lowercase();
    GROUPS
        .iter()
        .map(|g| {
            let keys = g
                .keys
                .iter()
                .map(|&(id, key)| (i18n::s(id), key))
                .filter(|&(action, key)| available(key) && (filter.is_empty() || action.to_lowercase().contains(&filter) || key.to_lowercase().contains(&filter)))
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
    /// same: the menus' entries are pairs of a text and its key in app.rs.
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
        for wrapped in menus.match_indices("browsers_own(\"") {
            let rest = &menus[wrapped.0 + "browsers_own(\"".len()..];
            let key = &rest[..rest.find('"').unwrap()];
            seen += 1;
            assert!(is_listed(key), "{key}");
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
        assert_eq!(found[0].1, vec![(i18n::s("keys-toggle-explorer"), "Ctrl+Shift+E")]);
        assert!(matching("cancel").iter().any(|(g, _)| *g == "Fitting"));
        assert!(matching("no such key").is_empty());
        assert_eq!(matching("").len(), GROUPS.len());
    }
}
