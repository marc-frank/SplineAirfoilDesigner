//! The language sweep: is every text the window shows a message of the
//! catalog? Two checks find texts that bypass Fluent and so would stay
//! English in German.
//!
//! - The tests of [`says_everything`] walk the window as a user would, in
//!   the pseudo-locale (every message, the window's and the core's, reads
//!   as its English between ⟪ and ⟫). Each reads one part of the [`WALK`]
//!   in a window of its own, so that they run side by side. On every
//!   screen it reads every text of the accessibility tree (names, values,
//!   descriptions), every text painted, the window title and what is
//!   copied, and it rests the pointer on every control to read its
//!   tooltip. What is left outside the markers and is not data (numbers,
//!   airfoil and file names, the few proper names of [`PROPER_NAMES`]) is
//!   a leak.
//! - [`ui_calls_take_no_english_literals`] reads the window's source for
//!   string literals handed to the calls that show text, for the texts the
//!   walk cannot reach.
//!
//! All print their leaks as "leak text | where", sorted, and fail while
//! there are any. Run them with
//! `cargo test -p spline-airfoil-designer-gui --bin SplineAirfoilDesigner language_sweep -- --nocapture`;
//! with `SPLINE_AIRFOIL_DESIGNER_SWEEP_TEXTS` naming a folder, each part of
//! the walk writes every text it read into a file there, with where.
//!
//! Threads the window starts read English unless their closure is wrapped
//! in [`i18n::carry`]: a text one of them makes without it shows here as a
//! leak though the application says it in the user's language.
//!
//! The same walk, in a real language at a normal and at the smallest window,
//! is a look at how its texts fit: [`the_window_looked_at_in_german`] (and
//! [`the_window_looked_at_in_english`], to compare) save a screenshot of
//! every screen, open list and submenu into `SPLINE_AIRFOIL_DESIGNER_SHOTS`
//! (a folder per size) and list the texts cut short (elided, or painted
//! past the side of their clip) in `cut.txt` there. Run them with
//! `SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> cargo test -p spline-airfoil-designer-gui --bin SplineAirfoilDesigner looked_at -- --ignored --nocapture`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::i18n;
use crate::test_support::popup_layers;

/// Words that stay as they are in every language: proper names, format
/// and unit names, symbols. A word left outside the markers that is one of
/// these is not a leak.
const PROPER_NAMES: &[&str] = &[
    // Products, formats and standards.
    "SplineAirfoilDesigner",
    "NACA",
    "XFOIL",
    "Selig",
    "Lednicer",
    "Parquet",
    "B612",
    "STEP",
    "IGES",
    "DXF",
    "AP214",
    "R2000",
    // Optimizers.
    "VarPro",
    "LM",
    "Direct",
    "LSQ",
    // Language names, in their own language.
    "English",
    "Deutsch",
    // Operating systems.
    "Windows",
    "macOS",
    "Linux",
    // Axis names and symbols.
    "x/c",
    "y/c",
    "κ",
    "dκ/ds",
    "d²κ/ds²",
    "d³κ/ds³",
    "Δκ",
    // Units after numbers.
    "s",
    "ms",
    "µs",
    "mm",
    "m",
];

/// Names egui gives on its own to assistive technology (a panel's resize
/// handle): the window cannot say them otherwise.
const EGUI_OWN: &[&str] = &["Resize panel"];

/// The size the pseudo-locale walk reads the window at.
const PSEUDO_SIZE: egui::Vec2 = egui::vec2(1600.0, 1300.0);

/// The window at `size`, its numbers with the decimal point.
fn sweep_harness(size: egui::Vec2) -> Harness<'static, App> {
    crate::ui_tests::window(Harness::builder().with_size(size).allow_missing_glyphs())
}

/// What the walk has read: each text with where it was first seen.
#[derive(Default)]
struct Sweep {
    /// Every text read, and where it was first seen.
    seen: BTreeMap<String, String>,
    /// The widgets the pointer has rested on, in this part of the walk or
    /// one before it (with whether they were enabled: a disabled control
    /// says why).
    hovered: HashSet<(egui::Id, bool)>,
    /// Names that are data: airfoils, files, folders.
    names: BTreeSet<String>,
    /// The screen being read.
    screen: String,
    /// Whether the window is only brought through its states, its screens
    /// not read.
    unread: bool,
    /// Where screenshots go, when they are taken.
    shots: Option<Shots>,
    /// The texts cut short: elided, or painted past the side of their
    /// clip, each with where it was first seen.
    cut: BTreeMap<String, String>,
}

/// Screenshots of the walk: a folder and the number of the next.
struct Shots {
    dir: std::path::PathBuf,
    count: usize,
}

impl Sweep {
    fn at(&mut self, screen: &str) {
        self.screen = screen.to_string();
    }

    /// Saves a screenshot of the last frame named after the screen and
    /// `what`, when screenshots are taken.
    fn shoot(&mut self, h: &mut Harness<'static, App>, what: &str) {
        let Some(shots) = &mut self.shots else { return };
        let name = format!("{} {what}", self.screen);
        let slug: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
            .collect::<String>()
            .split('_')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("_");
        let slug: String = slug.chars().take(80).collect();
        let image = h.render().expect("the window renders");
        image.save(shots.dir.join(format!("{:03}_{slug}.png", shots.count))).unwrap();
        shots.count += 1;
    }

    fn note(&mut self, text: &str, how: &str) {
        let text = text.trim();
        if text.is_empty() || self.seen.contains_key(text) {
            return;
        }
        self.seen.insert(text.to_string(), format!("{}: {how}", self.screen));
    }

    /// Runs `n` frames, reading after each what was copied and the window
    /// title.
    fn steps(&mut self, h: &mut Harness<'static, App>, n: usize) {
        for _ in 0..n {
            h.step();
            self.outputs(h);
        }
    }

    /// What the last frame copied and the window title it set.
    fn outputs(&mut self, h: &Harness<'static, App>) {
        let output = h.output();
        let mut found = Vec::new();
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                found.push((text.clone(), "copied to the clipboard"));
            }
        }
        for viewport in output.viewport_output.values() {
            for command in &viewport.commands {
                if let egui::ViewportCommand::Title(title) = command {
                    found.push((title.clone(), "window title"));
                }
            }
        }
        for (text, how) in found {
            self.note(&text, how);
        }
    }

    /// Reads every text of the last frame: the accessibility tree's names,
    /// values and descriptions (tooltips), and every text painted. `how`,
    /// when given, says what showed what is new (a tooltip).
    fn collect(&mut self, h: &Harness<'static, App>, how: Option<&str>) {
        if self.unread {
            return;
        }
        let mut found: Vec<(String, String)> = Vec::new();
        for node in h.root().children_recursive() {
            let n = node.accesskit_node();
            // A label's lines as runs of text: the label has them whole.
            if n.role() == egui::accesskit::Role::TextRun {
                continue;
            }
            let name = n.label();
            let at = match n.bounding_box() {
                Some(b) => place(h, egui::pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0) / h.ctx.pixels_per_point()),
                None => "window",
            };
            let of = name.as_deref().map(|l| format!("{:?} {} in the {at}", n.role(), short(l))).unwrap_or_else(|| format!("{:?} in the {at}", n.role()));
            if let Some(label) = &name {
                found.push((label.clone(), format!("name of a {:?} in the {at}", n.role())));
            }
            if let Some(value) = n.value() {
                found.push((value, format!("value of {of}")));
            }
            if let Some(description) = n.description() {
                found.push((description, format!("tooltip of {of}")));
            }
        }
        // Each text painted, with where, and how much it is cut short
        // (elided, or past the left or right side of its clip).
        let mut texts: Vec<(String, egui::Pos2, Option<String>)> = Vec::new();
        for (shape, clip) in crate::test_support::leaves(&h.output().shapes) {
            if let egui::Shape::Text(text) = shape {
                let galley = &text.galley;
                let bounds = galley.mesh_bounds.translate(text.pos.to_vec2());
                // Seen at all, upright, and past a side of its clip.
                let seen = bounds.intersects(clip) && text.angle == 0.0;
                let past = (bounds.right() - clip.right()).max(clip.left() - bounds.left());
                // A word broken over two rows: a letter ends a row
                // that no newline ends, and a letter starts the next.
                let broken = galley.rows.windows(2).any(|w| {
                    let end = w[0].glyphs.last().map(|g| g.chr);
                    let start = w[1].glyphs.first().map(|g| g.chr);
                    !w[0].ends_with_newline && end.is_some_and(char::is_alphanumeric) && start.is_some_and(char::is_alphanumeric)
                });
                let cut = if galley.elided {
                    Some("elided".to_string())
                } else if broken {
                    Some("a word broken over two rows".to_string())
                } else if seen && past > 1.0 && bounds.top() >= clip.top() - 1.0 && bounds.bottom() <= clip.bottom() + 1.0 {
                    Some(format!("{past:.0} past its clip"))
                } else {
                    None
                };
                texts.push((galley.text().to_string(), text.pos, cut));
            }
        }
        for (text, at, cut) in &texts {
            if let Some(cut) = cut {
                let key = text.trim().to_string();
                if !key.is_empty() && !self.cut.contains_key(&key) {
                    let place = place(h, *at);
                    self.cut.insert(key, format!("{cut}, {}: in the {place}", self.screen));
                }
            }
        }
        let texts: Vec<(String, egui::Pos2)> = texts.into_iter().map(|(text, at, _)| (text, at)).collect();
        found.extend(texts.into_iter().map(|(text, at)| (text, format!("painted in the {}", place(h, at)))));
        for (text, kind) in found {
            match how {
                Some(how) => self.note(&text, how),
                None => self.note(&text, &kind),
            }
        }
        self.outputs(h);
    }

    /// Reads the screen, then rests the pointer on each of its controls
    /// (`popups_only`: only on those of menus, popups and windows over the
    /// window) and reads what that shows.
    fn screen(&mut self, h: &mut Harness<'static, App>, screen: &str, popups_only: bool) {
        self.at(screen);
        self.steps(h, 2);
        assert!(!popups_only || !popup_layers(h).is_empty(), "{screen} did not open");
        self.learn_names(h);
        let targets = targets_in(h, |layer| !popups_only || layer.order != egui::Order::Background);
        if self.unread {
            // The part that reads the screen hovers its controls.
            if !popups_only {
                self.hovered.extend(targets.iter().map(|t| (t.id, t.enabled)));
            }
            return;
        }
        self.collect(h, None);
        self.shoot(h, "");
        // Menus and dialogs are hovered whole each time: what they say
        // differs with the state, and their submenus open under the pointer.
        let kept = popups_only.then(|| std::mem::take(&mut self.hovered));
        self.hover(h, targets, 0);
        if let Some(kept) = kept {
            self.hovered.extend(kept);
        }
        h.input_mut().events.push(egui::Event::PointerGone);
        self.steps(h, 1);
    }

    /// Rests the pointer on each target; a popup that opens (a submenu) has
    /// its controls hovered too.
    fn hover(&mut self, h: &mut Harness<'static, App>, targets: Vec<Target>, depth: usize) {
        for target in targets {
            if !self.hovered.insert((target.id, target.enabled)) {
                continue;
            }
            let before = popup_layers(h);
            h.input_mut().events.push(egui::Event::PointerMoved(target.at));
            self.steps(h, 2);
            self.collect(h, Some(&format!("shown on hovering {}", target.name)));
            if depth < 2 {
                let opened: Vec<egui::LayerId> = popup_layers(h).into_iter().filter(|l| !before.contains(l)).collect();
                if !opened.is_empty() {
                    self.shoot(h, &format!("submenu of {}", target.name));
                    let inner = targets_in(h, |layer| opened.contains(&layer));
                    self.hover(h, inner, depth + 1);
                }
            }
        }
    }

    /// The names of the project's airfoils and their files, and the mix's
    /// (blended from its airfoils' names): data.
    fn learn_names(&mut self, h: &Harness<'static, App>) {
        if let Some(name) = h.state().projects.path.as_ref().and_then(|p| p.file_name()) {
            self.names.insert(name.to_string_lossy().into_owned());
        }
        let blended = h.state().blended_mix_name();
        if !blended.is_empty() {
            self.names.insert(blended);
        }
        for airfoil in h.state().projects.airfoils() {
            for name in [&airfoil.outline.name, &airfoil.outline.filename] {
                let path = std::path::Path::new(name);
                self.names.insert(name.clone());
                for part in [path.file_stem(), path.file_name()].into_iter().flatten() {
                    self.names.insert(part.to_string_lossy().into_owned());
                }
            }
        }
    }

    /// Opens each combo box of the screen in turn and reads its list.
    fn combos(&mut self, h: &mut Harness<'static, App>) {
        let names: Vec<String> = h
            .root()
            .children_recursive()
            .filter(|n| n.accesskit_node().role() == egui::accesskit::Role::ComboBox)
            .filter_map(|n| n.accesskit_node().label())
            .collect();
        for name in names {
            let Some(node) = h.query_all_by_label(&name).find(|n| n.accesskit_node().role() == egui::accesskit::Role::ComboBox) else {
                continue;
            };
            node.click();
            self.steps(h, 2);
            self.collect(h, Some(&format!("list of {}", short(&name))));
            self.shoot(h, &format!("list of {name}"));
            if let Some(node) = h.query_all_by_label(&name).find(|n| n.accesskit_node().role() == egui::accesskit::Role::ComboBox) {
                node.click();
            }
            self.steps(h, 2);
        }
    }

    /// Reads the last frame as the screen `screen`.
    fn read(&mut self, h: &mut Harness<'static, App>, screen: &str) {
        self.at(screen);
        self.collect(h, None);
        self.shoot(h, "");
    }

    /// Runs frames until the running fit ends, reading the window now and
    /// then while it runs.
    fn finish(&mut self, h: &mut Harness<'static, App>) {
        for k in 0..3000 {
            self.steps(h, 1);
            if !h.state().fitting() {
                self.steps(h, 3);
                return;
            }
            if k % 10 == 3 {
                let screen = self.screen.clone();
                self.at(&format!("{screen}, while fitting"));
                self.collect(h, None);
                // One shot of the fit's progress.
                if k == 3 {
                    self.shoot(h, "");
                }
                self.at(&screen);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the fit did not end");
    }

    /// The texts left outside the markers that are not data, each with
    /// where it was first seen and the whole text it was part of.
    fn leaks(&self) -> BTreeMap<String, String> {
        let mut leaks = BTreeMap::new();
        for (text, place) in &self.seen {
            if let Some(leak) = leak(text, &self.names) {
                // Where, in plain words; the text it was part of with its
                // markers, which show what came from the catalog.
                let place = place.replace([i18n::PSEUDO_OPEN, i18n::PSEUDO_CLOSE], "");
                leaks.entry(leak).or_insert_with(|| if text.contains(i18n::PSEUDO_OPEN) { format!("{place}, in \"{}\"", short(text)) } else { place });
            }
        }
        leaks
    }
}

/// The part of the window a point is in, for a report line: a popup,
/// menu, dialog or tooltip over the window, or a region of it.
fn place(h: &Harness<'static, App>, at: egui::Pos2) -> &'static str {
    let over = h.ctx.memory(|m| {
        let layers = m.areas().visible_layer_ids();
        let mut found = None;
        for layer in layers.into_iter().filter(|l| l.order != egui::Order::Background) {
            if m.area_rect(layer.id).is_some_and(|rect| rect.contains(at)) {
                found = Some(if layer.order == egui::Order::Tooltip { "tooltip" } else { "popup, menu or dialog" });
            }
        }
        found
    });
    if let Some(over) = over {
        return over;
    }
    let app = h.state();
    let r = &app.regions;
    let inside = |rect: Option<egui::Rect>| rect.is_some_and(|rect| rect.contains(at));
    if inside(r.report) {
        "report column"
    } else if inside(Some(r.title)) {
        "sheet title row"
    } else if inside(Some(r.legend)) {
        "legend strip"
    } else if inside(r.trace) {
        "trace"
    } else if inside(Some(r.profile)) {
        "profile"
    } else if inside(r.log) {
        "run log"
    } else if app.sidebar_rect.contains(at) {
        "settings column"
    } else if at.y < r.body.top() {
        "menu bar"
    } else if at.y > r.body.bottom() {
        "status line"
    } else {
        "window"
    }
}

/// A text shortened for a report line, on one line.
fn short(text: &str) -> String {
    let one: String = text.replace('\n', " / ").replace('\t', " ");
    if one.chars().count() > 90 {
        format!("{}...", one.chars().take(90).collect::<String>())
    } else {
        one
    }
}

/// A control to rest the pointer on.
struct Target {
    id: egui::Id,
    enabled: bool,
    at: egui::Pos2,
    name: String,
}

/// The controls of the last frame in the layers `keep` takes: those that
/// take clicks or drags, have a name, or are small enough to be a label's
/// hover area (a container is not hovered for its own sake).
fn targets_in(h: &Harness<'static, App>, keep: impl Fn(egui::LayerId) -> bool) -> Vec<Target> {
    let screen = h.ctx.content_rect();
    let mut targets = h.ctx.viewport(|v| {
        let widgets = &v.this_pass.widgets;
        let mut out = Vec::new();
        for (layer, rects) in widgets.layers() {
            if !keep(*layer) || layer.order == egui::Order::Tooltip {
                continue;
            }
            for w in rects {
                let r = w.interact_rect.intersect(screen);
                // (`visible` is false for what a popup holds, so it is not
                // asked.)
                if !r.is_positive() || r.area() < 4.0 {
                    continue;
                }
                let info = widgets.info(w.id);
                let small = r.height() <= 40.0 && r.width() <= 400.0;
                if !(w.sense.interactive() || info.is_some() || small) {
                    continue;
                }
                let name = info
                    .and_then(|i| i.label.clone())
                    .filter(|l| !l.is_empty())
                    .map(|l| short(&l))
                    .unwrap_or_else(|| format!("the control at ({:.0}, {:.0})", r.center().x, r.center().y));
                out.push(Target { id: w.id, enabled: w.enabled, at: r.center(), name });
            }
        }
        out
    });
    for t in &mut targets {
        t.name = format!("{} in the {}", t.name, place(h, t.at));
    }
    targets
}

/// What of `text` is left outside the markers and is not data, or none.
fn leak(text: &str, names: &BTreeSet<String>) -> Option<String> {
    // The font's licence is a legal text, shown as it is.
    if text.trim() == crate::dialogs::font_licence().trim() || EGUI_OWN.contains(&text.trim()) {
        return None;
    }
    let mut rest = i18n::outside_markers(text);
    // Names of airfoils and files may hold spaces and dots: taken out
    // whole, the longest first.
    let mut names: Vec<&String> = names.iter().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        rest = without_word(&rest, name);
    }
    let separators = |c: char| ",;:()[]{}„“\"'|=<>!…×·–—".contains(c);
    // A path or an address is data whole; a number keeps its exponent's
    // sign; elsewhere a plus joins keys.
    let words = rest
        .split_whitespace()
        .filter(|w| !(w.contains("://") || w.contains(":\\") || w.contains(":/")))
        .flat_map(|w| w.split(separators))
        .flat_map(|w| if is_data(w) { vec![w] } else { w.split('+').collect() });
    let left = words.filter(|w| !is_data(w)).count();
    (left > 0).then(|| short(i18n::outside_markers(text).trim()))
}

/// `text` with each whole-word `name` (not inside a longer word) blanked.
fn without_word(text: &str, name: &str) -> String {
    if name.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + name.len()..].chars().next();
        let inside = before.is_some_and(char::is_alphanumeric) || after.is_some_and(char::is_alphanumeric);
        out.push_str(&rest[..at]);
        out.push_str(if inside { name } else { " " });
        rest = &rest[at + name.len()..];
    }
    out.push_str(rest);
    out
}

/// Whether a word left outside the markers is data, a symbol or a proper
/// name, not text.
fn is_data(word: &str) -> bool {
    const FILES: [&str; 12] = [".dat", ".txt", ".splineairfoil", ".asfproj", ".parquet", ".csv", ".step", ".stp", ".igs", ".iges", ".dxf", ".json"];
    // A file, with the mark of unsaved changes after it.
    if FILES.iter().any(|e| word.trim_end_matches(['*', '.', ',']).to_ascii_lowercase().ends_with(e)) {
        return true;
    }
    let word = word.trim_matches(|c: char| c == '.' || c == '?' || c == '%' || c == '°' || c == '/' || c == '-' || c == '*' || c == '&');
    if !word.chars().any(char::is_alphabetic) || PROPER_NAMES.contains(&word) {
        return true;
    }
    // One letter: a key, an axis, an access key.
    if word.chars().count() == 1 {
        return true;
    }
    // F-keys, continuity, versions.
    let rest_digits = |prefix: char| word.strip_prefix(prefix).is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit() || c == '.'));
    if rest_digits('F') || rest_digits('G') || rest_digits('C') || rest_digits('v') {
        return true;
    }
    // A number, in scientific notation too, with a unit after it.
    let number = ["µs", "ms", "mm", "s", "m", "px"].iter().fold(word, |w, unit| w.strip_suffix(unit).filter(|n| n.ends_with(|c: char| c.is_ascii_digit())).unwrap_or(w));
    number.replace(',', "").replace('−', "-").parse::<f64>().is_ok()
        // A path, an address.
        || word.contains('\\')
        || word.starts_with("github.com/")
}

/// Clicks the control named `label` (in the pseudo-locale: the message's
/// English between the markers), the last one of that name; in a small
/// window it may have to be scrolled into view first.
fn click(h: &mut Harness<'static, App>, label: &str) {
    let node = |h: &Harness<'static, App>, act: fn(&egui_kittest::Node)| match h.query_all_by_label(label).last() {
        Some(node) => act(&node),
        None => panic!("no control {label:?}"),
    };
    node(h, |n| n.scroll_to_me());
    h.run_steps(3);
    node(h, |n| n.click());
}

fn press(h: &mut Harness<'static, App>, key: egui::Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    }
    h.step();
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.step();
}

/// An airfoil file with two mistakes: the leading edge written twice
/// (line 8) and a stray `0 0` after the closing trailing edge (line 14).
const WITH_MISTAKES: &str = "t\n1 0\n0.75 0.03\n0.5 0.05\n0.25 0.055\n0.1 0.04\n0 0\n0 0\n0.1 -0.04\n0.25 -0.055\n0.5 -0.05\n0.75 -0.03\n1 0\n0 0\n";

/// NACA 2412 as an airfoil file of `per_side` points a side.
fn naca_file(per_side: usize) -> String {
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap();
    let mut text = String::from("fixture\n");
    for p in naca.points(per_side) {
        text.push_str(&format!("{:.6} {:.6}\n", p.x, p.y));
    }
    text
}

/// A part of the walk: its screens and states, one after the other, in the
/// window as the part before left it, a folder for its files and the
/// window's size.
type Part = fn(&mut Harness<'static, App>, &mut Sweep, &std::path::Path, egui::Vec2);

/// The walk, each part under the name of its file of texts.
const WALK: [(&str, Part); 4] = [("empty", the_empty_window), ("fits", the_fits), ("mixing", the_mixing_view), ("project", the_project_and_its_files)];

/// The part `name` of the walk in the pseudo-locale: every text it shows
/// must come from the catalog. The parts before it are gone through without
/// reading their screens, for the project it starts from.
fn says_everything(name: &str) {
    let started = std::time::Instant::now();
    let _pseudo = i18n::ThreadLocale::pseudo();
    let mut h = sweep_harness(PSEUDO_SIZE);
    let mut s = Sweep::default();
    h.run_steps(3);
    tooltips_at_once(&mut h);
    let dir = tempfile::tempdir().unwrap();
    let last = WALK.iter().position(|(n, _)| *n == name).expect("a part of the walk");
    for (k, (_, part)) in WALK[..=last].iter().enumerate() {
        s.unread = k < last;
        part(&mut h, &mut s, dir.path(), PSEUDO_SIZE);
    }
    // Data: the airfoils and files of the walk.
    s.learn_names(&h);
    for name in [env!("CARGO_PKG_LICENSE"), "qqqq", "9x", "99999"] {
        s.names.insert(name.to_string());
    }
    s.names.insert(dir.path().to_string_lossy().into_owned());
    s.names.insert(dir.path().to_string_lossy().replace('\\', "/"));
    let leaks = s.leaks();
    if let Some(folder) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SWEEP_TEXTS") {
        let all: String = s.seen.iter().map(|(text, place)| format!("{} | {place}\n", short(text))).collect();
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.txt")), all).unwrap();
    }
    println!("{name}: {} texts read in {:.0?}; {} leaks:", s.seen.len(), started.elapsed(), leaks.len());
    for (text, place) in &leaks {
        println!("{text} | {place}");
    }
    assert!(leaks.is_empty(), "{} texts bypass the catalog (listed above)", leaks.len());
}

#[test]
fn the_empty_window_says_everything_through_the_catalog() {
    says_everything("empty");
}

#[test]
fn the_window_with_fits_says_everything_through_the_catalog() {
    says_everything("fits");
}

#[test]
fn the_mixing_view_says_everything_through_the_catalog() {
    says_everything("mixing");
}

#[test]
fn the_project_and_its_files_say_everything_through_the_catalog() {
    says_everything("project");
}

/// Tooltips at once, wherever the pointer stops.
fn tooltips_at_once(h: &mut Harness<'static, App>) {
    h.ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
}

/// The window walked in `language` at each of `sizes`, shot into
/// `SPLINE_AIRFOIL_DESIGNER_SHOTS` (a folder `{name}_{width}x{height}` a
/// size, with `cut.txt`, the texts cut short); without it only the cut
/// texts are printed. `then` runs after the walk, on the same window.
fn look(language: i18n::Language, name: &str, sizes: &[[f32; 2]], then: impl Fn(&mut Harness<'static, App>, &mut Sweep)) {
    let shots = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS").map(std::path::PathBuf::from);
    for &[width, height] in sizes {
        let size = egui::vec2(width, height);
        let _locale = i18n::ThreadLocale::new(language.resolve());
        let mut h = sweep_harness(size);
        h.state_mut().set_language(language);
        h.run_steps(3);
        tooltips_at_once(&mut h);
        let folder = shots.as_ref().map(|dir| dir.join(format!("{name}_{width:.0}x{height:.0}")));
        if let Some(folder) = &folder {
            let _ = std::fs::remove_dir_all(folder);
            std::fs::create_dir_all(folder).unwrap();
        }
        let mut s = Sweep { shots: folder.clone().map(|dir| Shots { dir, count: 0 }), ..Sweep::default() };
        let dir = tempfile::tempdir().unwrap();
        for (_, part) in WALK {
            part(&mut h, &mut s, dir.path(), size);
        }
        // The whole report, every group open, in a window tall enough.
        h.state_mut().on_report();
        h.state_mut().set_report_tab(0);
        for (group, _) in crate::report::GROUPS {
            h.state_mut().store.set_bool(&format!("report/open/{group}"), true);
        }
        h.set_size(egui::vec2(1600.0, 2400.0));
        s.steps(&mut h, 3);
        s.read(&mut h, "the whole report in a tall window");
        h.set_size(size);
        s.steps(&mut h, 3);
        then(&mut h, &mut s);
        let cut: String = s.cut.iter().map(|(text, place)| format!("{} | {place}\n", short(text))).collect();
        println!("{name} at {width:.0} x {height:.0}: {} shots, {} texts cut short:\n{cut}", s.shots.as_ref().map_or(0, |s| s.count), s.cut.len());
        if let Some(folder) = &folder {
            std::fs::write(folder.join("cut.txt"), cut).unwrap();
        }
    }
}

/// The sizes the window is looked at: a normal one and the smallest.
const LOOK_SIZES: [[f32; 2]; 2] = [[1600.0, 1000.0], [880.0, 420.0]];

/// The window walked in German and shot: what the screenshots show is
/// checked by eye, for German that is cut, overflows or pushes things out
/// of line. Preferences' language choice is switched to English and back.
#[test]
#[ignore = "screenshots: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn the_window_looked_at_in_german() {
    look(i18n::Language::German, "de", &LOOK_SIZES, |h, s| {
        h.state_mut().open_preferences();
        s.screen(h, "Preferences in German", true);
        click(h, "English");
        s.steps(h, 4);
        s.screen(h, "Preferences switched to English", true);
        click(h, "Deutsch");
        s.steps(h, 4);
        s.screen(h, "Preferences switched back to German", true);
        assert_eq!(h.state().language, i18n::Language::German);
    });
}

/// The same walk in English, to compare with German.
#[test]
#[ignore = "screenshots: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn the_window_looked_at_in_english() {
    look(i18n::Language::English, "en", &LOOK_SIZES, |_, _| {});
}

/// Each menu of the menu bar opened, its items hovered (a submenu opens
/// under the pointer and is hovered too).
fn menus(h: &mut Harness<'static, App>, s: &mut Sweep, state: &str) {
    for id in ["menu-file", "menu-edit", "menu-fit", "menu-runs", "menu-view", "menu-help"] {
        let title = i18n::unmarked(id);
        click(h, &title);
        s.screen(h, &format!("{state}, the {} menu", short(&title)), true);
        // A menu stays open while the pointer is off it: its title closes it.
        click(h, &title);
        s.steps(h, 2);
    }
}

/// Closes the open dialog as Escape does, and reads the status line it
/// leaves.
fn escape(h: &mut Harness<'static, App>, s: &mut Sweep) {
    let screen = format!("{}, then Escape", s.screen);
    s.at(&screen);
    press(h, egui::Key::Escape, egui::Modifiers::NONE);
    s.steps(h, 2);
    s.collect(h, None);
    s.shoot(h, "");
}

/// Runs an action and reads the status line it leaves.
fn act(h: &mut Harness<'static, App>, s: &mut Sweep, what: &str, action: impl FnOnce(&mut App)) {
    s.at(&format!("after {what}"));
    action(h.state_mut());
    s.steps(h, 2);
    s.collect(h, None);
    s.shoot(h, "");
}

/// Runs frames until `ready` holds (files read on their threads).
fn until(h: &mut Harness<'static, App>, s: &mut Sweep, ready: impl Fn(&App) -> bool) {
    for _ in 0..500 {
        s.steps(h, 1);
        if ready(h.state()) {
            s.steps(h, 2);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("waited in vain");
}

fn dialog_is(h: &Harness<'static, App>, what: fn(&crate::dialogs::Dialog) -> bool) -> bool {
    h.state().dialog.as_ref().is_some_and(what)
}

/// Opens each junction chip's popover of the settings column in turn.
fn chips(h: &mut Harness<'static, App>, s: &mut Sweep, state: &str) {
    // The chip's name up to its number, in the language shown.
    let stem = i18n::tf("window-junction-number", &[("number", "1".into())]);
    let stem = stem.split_whitespace().next().unwrap_or_default().to_string();
    let side = h.state().sidebar_rect;
    let chips: Vec<String> = h
        .query_all_by_role(egui::accesskit::Role::Button)
        .filter(|n| n.accesskit_node().bounding_box().is_some_and(|b| side.contains(egui::pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0))))
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| l.starts_with(&stem))
        .collect();
    for chip in chips {
        click(h, &chip);
        s.screen(h, &format!("{state}, the popover of {}", short(&chip)), true);
        click(h, &chip);
        s.steps(h, 2);
    }
}

/// Runs frames while a progress dialog stands, reading each.
fn through_progress(h: &mut Harness<'static, App>, s: &mut Sweep, screen: &str) {
    for k in 0..400 {
        // The first frame shot, the others read.
        if k == 0 {
            s.read(h, screen);
        } else {
            s.at(screen);
            s.collect(h, None);
        }
        let busy = h.state().dialog.as_ref().is_some_and(|d| {
            use crate::dialogs::Dialog;
            matches!(d, Dialog::Opening(_) | Dialog::Saving(_) | Dialog::ReadingAirfoils(_) | Dialog::SavingSplines(_))
        });
        if !busy && h.state().exporting.is_none() {
            break;
        }
        s.steps(h, 1);
        std::thread::sleep(Duration::from_millis(2));
    }
    s.steps(h, 2);
    s.read(h, &format!("{screen}, at its end"));
}

/// The window with nothing open, its windows and dialogs, and the load
/// window.
fn the_empty_window(h: &mut Harness<'static, App>, s: &mut Sweep, dir: &std::path::Path, _: egui::Vec2) {
    use crate::dialogs::Dialog;

    s.screen(h, "the empty window", false);
    s.combos(h);
    menus(h, s, "the empty window");
    act(h, s, "Fit spline with no airfoil", App::on_fit);
    act(h, s, "Save fitted airfoil with no fit", App::on_save_airfoil);
    act(h, s, "Save spline with no fit", App::on_save_spline);
    act(h, s, "Save splines with no runs", App::on_save_selected_splines);
    act(h, s, "Export CAD with no fit", App::on_export_cad);
    act(h, s, "Export runs with no runs", App::on_export_runs);
    act(h, s, "Save project as with nothing", App::on_save_project_as);
    let missing = dir.join("missing.dat");
    act(h, s, "opening a file that is not there", |app| app.open_path(&missing));
    act(h, s, "a NACA code that is no NACA code", |app| app.new_naca_airfoil("99999", 41, true));
    act(h, s, "pasting text that is no airfoil", |app| app.paste_text("no coordinates here"));
    h.state_mut().store.set_recent_files(&[dir.join("fixture.dat").to_string_lossy().into_owned()]);
    s.steps(h, 2);
    let file = i18n::unmarked("menu-file");
    click(h, &file);
    s.screen(h, "the File menu with a recent file", true);
    click(h, &file);
    s.steps(h, 2);

    // The Mixing view of the empty window.
    h.state_mut().set_mode(crate::mixing::Mode::Mixing);
    s.screen(h, "the Mixing view of the empty window", false);
    h.state_mut().set_mode(crate::mixing::Mode::Fitting);
    s.steps(h, 2);

    // The windows of the empty window.
    h.state_mut().open_preferences();
    s.screen(h, "Preferences", true);
    s.combos(h);
    h.state_mut().preferences = None;
    s.steps(h, 2);
    h.state_mut().shortcuts_to_front();
    s.screen(h, "Keyboard shortcuts", true);
    h.state_mut().shortcuts.as_mut().unwrap().filter = "qqqq".into();
    s.screen(h, "Keyboard shortcuts with a filter that matches nothing", true);
    h.state_mut().shortcuts = None;
    for (name, dialog) in [("About", Dialog::about()), ("About with the font licence", Dialog::About { licence: true }), ("New NACA airfoil", Dialog::naca(&h.state().store))] {
        h.state_mut().dialog = Some(dialog);
        s.screen(h, name, true);
        h.state_mut().dialog = None;
        s.steps(h, 2);
    }
    if let Dialog::Naca(mut naca) = Dialog::naca(&h.state().store) {
        naca.code = "9x".into();
        h.state_mut().dialog = Some(Dialog::Naca(naca));
        s.screen(h, "New NACA airfoil with a code that is no NACA code", true);
        h.state_mut().dialog = None;
        s.steps(h, 2);
    }

    // The load window: a file with mistakes.
    h.state_mut().paste_text(WITH_MISTAKES);
    s.steps(h, 3);
    s.screen(h, "the load window of a file with mistakes", true);
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.toggle_selected(1);
    }
    s.screen(h, "the load window zoomed to a mistake", true);
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.accept[1] = false;
    }
    s.screen(h, "the load window with a correction unchecked", true);
    escape(h, s);
    // Several files, one of them unreadable.
    let fixture = dir.join("fixture.dat");
    std::fs::write(&fixture, naca_file(41)).unwrap();
    std::fs::write(dir.join("second.dat"), naca_file(30)).unwrap();
    std::fs::write(dir.join("broken.dat"), "broken\n1 x\nno numbers\n").unwrap();
    let paths = [fixture.clone(), dir.join("second.dat"), dir.join("broken.dat")];
    h.state_mut().open_airfoil_paths(&paths);
    until(h, s, |app| matches!(app.dialog, Some(Dialog::LoadMany(_))));
    s.screen(h, "the load window of several files", true);
    escape(h, s);
}

/// An airfoil loaded and fitted: the report, the plot's settings, the run
/// log, a tolerance search, a sweep, and fits that miss or fail.
fn the_fits(h: &mut Harness<'static, App>, s: &mut Sweep, dir: &std::path::Path, _: egui::Vec2) {
    use crate::dialogs::Dialog;
    use crate::explorer::Row;

    // A fixture airfoil loaded and fitted with the defaults.
    h.state_mut().open_path(&dir.join("fixture.dat"));
    until(h, s, |app| matches!(app.dialog, Some(Dialog::ReadReport(_))));
    s.screen(h, "the load window of a clean file", true);
    press(h, egui::Key::Enter, egui::Modifiers::NONE);
    s.steps(h, 3);
    s.read(h, "an airfoil loaded");
    s.screen(h, "an airfoil loaded, not fitted", false);
    h.state_mut().on_fit();
    s.at("the first fit");
    s.finish(h);
    s.screen(h, "the window after a fit", false);
    s.combos(h);
    chips(h, s, "after a fit");
    menus(h, s, "after a fit");

    // The report column: each group open, then the Points tab.
    h.state_mut().on_report();
    for (group, _) in crate::report::GROUPS {
        h.state_mut().store.set_bool(&format!("report/open/{group}"), true);
    }
    s.screen(h, "the report with every group open", false);
    s.combos(h);
    for kind in 0..2 {
        h.state_mut().set_sheet_tab(crate::sheet::TAB_POINTS);
        h.state_mut().set_point_kind(kind);
        s.screen(h, &format!("the Points tab, table {kind}"), false);
    }
    h.state_mut().set_sheet_tab(crate::sheet::TAB_REPORT);
    s.steps(h, 2);

    // The profile again where the report is a tab of the sheet; the
    // legend's popovers, the Export menu.
    h.state_mut().set_sheet_tab(crate::sheet::TAB_PROFILE);
    for id in ["curve_settings", "comb_settings", "deviation_settings", "extrema_settings"] {
        h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(id), true));
        s.screen(h, &format!("the legend popover {id}"), true);
        s.combos(h);
        h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(id), false));
        s.steps(h, 2);
    }
    {
        let p = &mut h.state_mut().main_plot;
        p.comb_on = true;
        p.deviation_on = true;
        p.show_knots = true;
        p.refresh_comb();
        p.refresh_deviation();
        p.refresh_knots();
    }
    s.screen(h, "the profile with comb, deviation and knots", false);
    let export = i18n::unmarked("window-export");
    if h.query_all_by_label(&export).next().is_some() {
        click(h, &export);
        s.screen(h, "the Export menu", true);
        click(h, &export);
        s.steps(h, 2);
    }

    // Readouts: the pointer over the profile and the trace.
    s.at("readouts");
    let regions = h.state().regions;
    for (name, area) in [("profile", regions.profile), ("trace", regions.trace.unwrap_or(egui::Rect::NOTHING))] {
        if !area.is_positive() {
            continue;
        }
        for fx in [0.2, 0.5, 0.8] {
            for fy in [0.3, 0.5, 0.7] {
                let at = egui::pos2(area.left() + fx * area.width(), area.top() + fy * area.height());
                h.input_mut().events.push(egui::Event::PointerMoved(at));
                s.steps(h, 2);
                s.collect(h, Some(&format!("readout over the {name}")));
            }
        }
    }
    h.input_mut().events.push(egui::Event::PointerGone);
    s.steps(h, 1);

    // The run log's views, a column's filter, only the differences.
    for (view, name) in [(0, "Rows"), (1, "Columns"), (2, "Chart")] {
        h.state_mut().set_log_view(view);
        s.screen(h, &format!("the run log's {name} view"), false);
        s.combos(h);
    }
    h.state_mut().set_log_view(1);
    h.state_mut().set_only_differences(true);
    s.screen(h, "the Columns view, only differences", false);
    h.state_mut().set_only_differences(false);
    h.state_mut().set_log_view(0);
    s.steps(h, 2);
    let table = h.state().explorer.grid.table_rect;
    let anchor = egui::Rect::from_min_size(egui::pos2(table.center().x, table.top()), egui::vec2(100.0, 25.0));
    h.state_mut().explorer.grid.open_popup(crate::runs::RMS_DEVIATION_COLUMN, anchor);
    s.screen(h, "a column's filter popup", true);
    h.state_mut().explorer.grid.close_popup();
    s.steps(h, 2);

    // Copies for people: the report, a run, the points.
    let run = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(run));
    s.steps(h, 2);
    let ctx = h.ctx.clone();
    s.at("copies");
    act(h, s, "copying the report", |app| {
        app.copy_report(&ctx);
    });
    act(h, s, "copying the selected run", |app| {
        let table = app.table();
        app.copy_selected_runs(&ctx, &table);
    });
    for kind in 0..2 {
        act(h, s, "copying the points", |app| {
            let table = app.point_table(kind);
            app.copy_points(&ctx, &table);
        });
    }

    // The message log.
    h.state_mut().messages.set_open(true);
    s.screen(h, "the message log", true);
    let copy = i18n::s("msg-copy-tip");
    if h.query_all_by_label(copy).next().is_some() {
        click(h, copy);
        s.steps(h, 2);
        s.read(h, "after copying the message log");
    }
    h.state_mut().messages.set_open(false);
    s.steps(h, 2);

    // A tolerance search.
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 2e-5;
    }
    s.screen(h, "the settings of a tolerance search", false);
    h.state_mut().on_fit();
    s.at("a tolerance search");
    s.finish(h);
    s.screen(h, "after a tolerance search", false);
    if let Some(search) = h.state().projects.searches().first().map(|s| s.number) {
        h.state_mut().toggle_search(search, true);
        h.state_mut().select_run(Row::Search(search));
        s.screen(h, "a search selected and open", false);
    }

    // A missed tolerance: few points, a tolerance they cannot reach.
    h.state_mut().new_naca_airfoil("2412", 12, true);
    s.steps(h, 2);
    h.state_mut().settings.tolerance = 1e-9;
    h.state_mut().on_fit();
    s.at("a missed tolerance");
    s.finish(h);
    s.screen(h, "after a missed tolerance", false);

    // A sweep of the control points.
    h.state_mut().new_naca_airfoil("0012", 41, true);
    s.steps(h, 2);
    let n = h.state().settings.control_points.value.value;
    crate::ui_tests::sweep_counts(h, n, n + 2);
    s.screen(h, "the settings of a sweep", false);
    let before = h.state().projects.runs().len();
    h.state_mut().on_fit();
    s.at("a sweep");
    s.finish(h);
    assert_eq!(h.state().projects.runs().len(), before + 3, "a run for each count of the sweep");
    s.screen(h, "after a sweep", false);
    chips(h, s, "after a sweep");
    let runs: Vec<u32> = h.state().projects.runs().iter().rev().take(3).map(|r| r.number).collect();
    h.state_mut().projects.selected = runs.iter().map(|&r| Row::Run(r)).collect();
    h.state_mut().on_selection_changed();
    s.screen(h, "three runs selected: compared", false);
    h.state_mut().select_run(Row::Run(runs[0]));
    h.state_mut().set_log_view(2);
    s.screen(h, "the chart after a sweep", false);
    h.state_mut().set_log_view(0);
    h.state_mut().settings.control_points.toggle(false);
    s.steps(h, 2);

    // A fit that fails: a search for Bézier sections of five points.
    h.state_mut().paste_text("five\n1 0\n0.5 0.05\n0 0\n0.5 -0.05\n1 0\n");
    s.steps(h, 3);
    if dialog_is(h, |d| matches!(d, Dialog::ReadReport(_))) {
        press(h, egui::Key::Enter, egui::Modifiers::NONE);
        s.steps(h, 3);
    }
    {
        let app = h.state_mut();
        app.settings.sections.value.set(4);
        app.settings.bezier = true;
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-12;
    }
    s.steps(h, 2);
    h.state_mut().on_fit();
    s.at("a fit of five points");
    if h.state().fitting() {
        s.finish(h);
    }
    assert!(h.state().fit_failed().is_some(), "the fit failed: {}", h.state().status);
    s.screen(h, "after a fit that failed", false);
    menus(h, s, "after a fit that failed");
    {
        let app = h.state_mut();
        app.settings.sections.value.set(2);
        app.settings.bezier = false;
        app.settings.tolerance_goal = false;
    }
    s.steps(h, 2);
}

/// The Mixing view, from nothing chosen to a mix deleted and restored.
fn the_mixing_view(h: &mut Harness<'static, App>, s: &mut Sweep, _: &std::path::Path, _: egui::Vec2) {
    use crate::explorer::Row;

    // The Mixing view: nothing chosen, the Add airfoil list, airfoils
    // chosen, one without a fit of the group and its notice, Add to
    // project.
    h.state_mut().set_mode(crate::mixing::Mode::Mixing);
    s.screen(h, "the Mixing view, nothing chosen", false);
    s.combos(h);
    menus(h, s, "the Mixing view");
    click(h, &i18n::unmarked("mixing-add-airfoil"));
    s.steps(h, 3);
    s.screen(h, "the Add airfoil list", true);
    escape(h, s);
    let keys: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    for key in keys {
        h.state_mut().choose_airfoil(key);
    }
    s.screen(h, "the Mixing view with airfoils", false);
    s.combos(h);
    click(h, &i18n::unmarked("mixing-add-airfoil"));
    s.steps(h, 3);
    s.screen(h, "the Add airfoil list with airfoils chosen", true);
    escape(h, s);
    h.state_mut().new_naca_airfoil("6409", 21, true);
    s.steps(h, 2);
    let unfitted = h.state().projects.airfoils().last().unwrap().key;
    h.state_mut().choose_airfoil(unfitted);
    s.screen(h, "the Mixing view with an airfoil without a fit", false);
    menus(h, s, "the Mixing view with a mix in the project");
    act(h, s, "Remove them", |app: &mut App| app.change_mix(crate::mix::Mix::remove_unfitted));
    // The mix in the project: a name typed, undo and redo, duplicated and
    // deleted; a fit and an airfoil gone, and Update mix.
    let entry = h.state().mix.entry.expect("a mix in the project");
    h.state_mut().set_mix_weight(0, 0.3);
    act(h, s, "Undo in Mixing", App::mix_undo);
    act(h, s, "Redo in Mixing", App::mix_redo);
    act(h, s, "Redo with nothing to redo", App::mix_redo);
    act(h, s, "Duplicate mix", move |app| app.duplicate_mix(entry.run));
    menus(h, s, "the Mixing view after Duplicate mix");
    let copy = h.state().mix.entry.expect("the copy").run;
    act(h, s, "Delete mix", move |app| app.delete_mix(copy));
    menus(h, s, "the Mixing view after Delete mix");
    act(h, s, "Undo Delete mix", App::mix_undo);
    act(h, s, "Redo Delete mix", App::mix_redo);
    act(h, s, "Adjust mix", move |app| app.adjust_mix(entry.run));
    {
        let app = h.state_mut();
        app.mix.chosen[0].run = None;
        app.mix.missing.extend(app.mix.chosen.pop());
    }
    s.screen(h, "the Mixing view with a fit and an airfoil gone", false);
    act(h, s, "Update mix", App::update_mix);
    menus(h, s, "the Mixing view after Update mix");
    let rows: std::collections::BTreeSet<Row> = h.state().projects.airfoils().iter().map(|a| Row::Airfoil(a.key)).collect();
    h.state_mut().projects.selected = rows;
    act(h, s, "Mix selected airfoils", App::mix_selected_airfoils);
    menus(h, s, "the Mixing view after Mix selected airfoils");
    act(h, s, "New mix", App::new_mix);
    s.screen(h, "the Mixing view with a draft in the list", false);
    menus(h, s, "the Mixing view after New mix");
    act(h, s, "Undo in Mixing", App::mix_undo);
    h.state_mut().projects.selected.clear();
    h.state_mut().set_mode(crate::mixing::Mode::Fitting);
    s.steps(h, 2);
}

/// What is asked before something is lost, the exports, the question before
/// a search is cancelled, files written and read, an update offered, files
/// dragged, a narrow window and an older project.
fn the_project_and_its_files(h: &mut Harness<'static, App>, s: &mut Sweep, dir: &std::path::Path, size: egui::Vec2) {
    use crate::dialogs::Dialog;
    use crate::explorer::Row;

    // The questions: delete, remove, unsaved changes, cancel a job.
    let run = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(run));
    act(h, s, "Delete on a run", App::confirm_delete_runs);
    s.screen(h, "the question before deleting a run", true);
    escape(h, s);
    let key = h.state().projects.airfoils()[0].key;
    h.state_mut().projects.selected = [Row::Airfoil(key)].into_iter().collect();
    act(h, s, "Delete on an airfoil", App::confirm_delete_runs);
    s.screen(h, "the question before deleting an airfoil's row", true);
    escape(h, s);
    h.state_mut().switch_airfoil(key);
    s.steps(h, 2);
    act(h, s, "Remove airfoil from project", App::confirm_remove_airfoil);
    s.screen(h, "the question before removing an airfoil", true);
    escape(h, s);
    h.state_mut().select_run(Row::Run(run));
    h.state_mut().delete_selected_runs();
    s.steps(h, 2);
    s.read(h, "the status line after deleting a run");
    menus(h, s, "after deleting a run");
    act(h, s, "Restore deleted runs", App::restore_deleted_runs);
    h.state_mut().forget_mix();
    act(h, s, "New project with unsaved runs", App::on_new_project);
    s.screen(h, "the question before losing unsaved changes", true);
    escape(h, s);

    // The export dialogs.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    s.steps(h, 2);
    h.state_mut().on_fit();
    s.finish(h);
    act(h, s, "Export CAD", App::on_export_cad);
    s.screen(h, "the CAD export dialog", true);
    s.combos(h);
    h.state_mut().dialog = None;
    act(h, s, "Save fitted airfoil", App::on_save_airfoil);
    s.screen(h, "the points per side dialog", true);
    h.state_mut().dialog = None;
    s.steps(h, 2);

    // Cancel asked of a running search.
    {
        let app = h.state_mut();
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-9;
    }
    h.state_mut().new_naca_airfoil("2412", 81, true);
    s.steps(h, 2);
    crate::test_support::start_held_fit(h);
    s.read(h, "while a search runs");
    s.screen(h, "while a search runs", false);
    press(h, egui::Key::Escape, egui::Modifiers::NONE);
    s.steps(h, 1);
    assert!(matches!(h.state().dialog, Some(Dialog::CancelJob)), "asked: {}", h.state().status);
    s.read(h, "the question before cancelling a search");
    h.state_mut().dialog = None;
    h.state_mut().cancel_now();
    s.finish(h);
    s.read(h, "after cancelling a search");
    h.state_mut().set_live_mode(crate::job::LiveMode::Moderate);
    h.state_mut().settings.tolerance_goal = false;
    s.steps(h, 2);

    // Files written: the project, the splines, the runs as Parquet, each
    // a frame a step.
    h.state_mut().file_slice = Duration::ZERO;
    h.state_mut().work_threads = 0;
    h.state_mut().projects.path = Some(dir.join("saved.asfproj"));
    h.state_mut().on_save_project();
    through_progress(h, s, "saving the project");
    let first = h.state().projects.runs()[0].number;
    h.state_mut().select_run(Row::Run(first));
    let splines = dir.join("splines");
    std::fs::create_dir_all(&splines).unwrap();
    for time in ["saving splines", "saving splines over the files"] {
        let plan = h.state_mut().spline_plan();
        h.state_mut().save_splines_to(plan, splines.clone());
        s.steps(h, 2);
        if h.state().dialog.as_ref().is_some_and(|d| matches!(d, Dialog::Confirm(_))) {
            s.screen(h, "the question before replacing spline files", true);
            escape(h, s);
        }
        through_progress(h, s, time);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let parquet = dir.join("runs.parquet");
        h.state_mut().export_runs(&parquet);
        through_progress(h, s, "exporting the runs");
    }
    // Airfoil files read a frame a file: the folder.
    h.state_mut().open_airfoil_paths(&[dir.to_path_buf()]);
    through_progress(h, s, "reading a folder of airfoils");
    if h.state().dialog.is_some() {
        s.screen(h, "the load window of a folder", true);
        escape(h, s);
    }
    h.state_mut().file_slice = crate::ui_tests::FILE_WORK;
    h.state_mut().work_threads = 2;

    // A newer release offered, and its dialog.
    #[cfg(not(target_arch = "wasm32"))]
    {
        use crate::update::{Kind, Release, ReleaseFile};
        let file = ReleaseFile { name: "9.9.9.msi".into(), url: "https://example.org/9.9.9.msi".into(), size: 4_700_000, kind: Kind::Msi };
        let release = Release { version: "9.9.9".into(), notes: "## 9.9.9\n\n- 9.9.9".into(), file: Some(file) };
        h.state_mut().updates.latest = Some(release.clone());
        s.screen(h, "a newer release offered", false);
        h.state_mut().open_update();
        s.screen(h, "the update dialog", true);
        h.state_mut().dialog = None;
        h.state_mut().updates.latest = Some(Release { file: None, ..release });
        h.state_mut().open_update();
        s.screen(h, "the update dialog of a release without a file for this computer", true);
        h.state_mut().dialog = None;
        h.state_mut().updates.latest = None;
        s.steps(h, 2);
    }

    // Files dragged over the window.
    let fixture = dir.join("fixture.dat");
    h.input_mut().hovered_files = vec![egui::HoveredFile { path: Some(fixture.clone()), mime: String::new() }];
    s.steps(h, 2);
    s.read(h, "dragging a file over the window");
    h.input_mut().hovered_files = vec![
        egui::HoveredFile { path: Some(fixture), mime: String::new() },
        egui::HoveredFile { path: Some(dir.join("second.dat")), mime: String::new() },
    ];
    s.steps(h, 2);
    s.read(h, "dragging two files over the window");
    h.input_mut().hovered_files.clear();
    s.steps(h, 2);

    // A narrow window: the report folds into the sheet's tabs.
    h.set_size(size.min(egui::vec2(1000.0, 800.0)));
    s.steps(h, 3);
    for tab in 0..4 {
        h.state_mut().set_sheet_tab(tab);
        s.screen(h, &format!("a narrow window, sheet tab {tab}"), false);
    }
    h.state_mut().set_sheet_tab(crate::sheet::TAB_PROFILE);
    h.set_size(size);
    s.steps(h, 3);

    // A project of an older version, with several airfoils.
    let project = dir.join("older.asfproj");
    std::fs::write(&project, include_bytes!("../../spline-airfoil-designer/tests/fixtures/python.asfproj")).unwrap();
    h.state_mut().discard_confirmed = true;
    h.state_mut().file_slice = Duration::ZERO;
    act(h, s, "opening an older project", |app| {
        app.open_project(&project);
    });
    through_progress(h, s, "opening an older project");
    h.state_mut().file_slice = crate::ui_tests::FILE_WORK;
    for _ in 0..400 {
        s.steps(h, 1);
        if h.state().measuring.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    s.screen(h, "an older project opened", false);
    menus(h, s, "an older project opened");
    // Saving it over its older file asks first.
    h.state_mut().on_save_project();
    s.steps(h, 2);
    if h.state().dialog.is_some() {
        s.screen(h, "the question before saving over an older file", true);
        escape(h, s);
    }
}

/// The calls that put their text on screen (or on the status line, the
/// message log, the clipboard): a string literal among their arguments,
/// not a message of the catalog, is a text the catalog lacks. The settings
/// column's `row`, `choice` and `settings_section` are not here: they take
/// canonical labels, which they say in the language shown.
const UI_CALLS: &[&str] = &[
    "label",
    "button",
    "heading",
    "on_hover_text",
    "on_hover_text_at_pointer",
    "on_disabled_hover_text",
    "checkbox",
    "tristate_checkbox",
    "labeled",
    "set_status",
    "show_progress",
    "fail",
    "fail_after_logged",
    "log_error",
    "say_kind",
    "caption",
    "muted",
    "form_row",
    "labelled_row",
    "settings_row",
    "push_button",
    "push_button_sized",
    "key_button",
    "named_icon_button",
    "named_icon_toggle",
    "with_name",
    "named_by",
    "flat_icon_button",
    "popover_icon_button",
    "round_icon_button",
    "copy_button",
    "legend_toggle",
    "legend_arrow",
    "derived_value",
    "chip",
    "token",
    "text_field",
    "clearable_field",
    "named_combo",
    "noted_combo",
    "searchable_combo",
    "segmented",
    "segmented_by_labels",
    "segmented_why",
    "sweep_toggle",
    "section_head",
    "busy_button",
    "split_primary_button",
    "note",
    "copy_text",
    "set_title",
    "add_filter",
    "sentence",
    "sentence_in",
    "group_head",
    "mix_group_head",
    "mix_row",
    "disclosure",
    "link",
    "align_row",
    "fact",
    "reason",
    "progress_dialog",
    "modal",
    "picker",
    "ask_to_delete",
    "confirm_discard",
    "copied",
    "say",
    "add_seen",
    "callout",
    "centred_hint",
    "message",
    "empty_state",
    "invitation_block",
    "title_name",
    "export_menu",
    "caption_tabs",
    "progress_bar",
    "row_chevron",
    "row_name",
    "remove_button",
    "int_sweep",
    "float_sweep",
    "knot_gap_field",
    "wrapped",
    "cut_checkbox",
    "cut_label",
    "cut_line",
    "line_in",
    "elided",
    "cut_path",
    "cut_name",
    "icon_button",
    "list_item",
    "list_search",
    "list_none",
    "hint_text",
    "layout",
    "layout_no_wrap",
    "refused_while_fitting",
    // Menus, their items and why they are not available (menu.rs, app.rs).
    "bar_menu",
    "tip_beside",
    "item",
    "act",
    "on_table",
    "submenu",
    "why_not",
    "tip",
    "unless",
];

/// Types whose `new` takes a text that is shown.
const UI_TYPES: &[&str] = &["RichText", "Label", "Button", "Error", "Notice", "Confirm"];

/// Struct literals whose fields are shown texts.
const UI_STRUCTS: &[&str] = &["Notice", "Confirm", "SplitToggle", "Verdict", "RadarTexts"];

/// The catalog's functions (`i18n::label`, not `ui.label`): what they
/// take is an id, a canonical label or a shortcut, said in the active
/// language.
const I18N_CALLS: &[&str] = &["s", "t", "tf", "label", "shortcut"];

/// Key names a shortcut is written with; [`i18n::shortcut`] says them.
const KEY_NAMES: &[&str] =
    &["Ctrl", "Shift", "Alt", "Enter", "Esc", "Delete", "Backspace", "Space", "Tab", "Home", "End", "Up", "Down", "Left", "Right", "Page Up", "Page Down", "Arrows"];

/// Literals that are no words to translate.
const STATIC_ALLOW: &[&str] = &[];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Str(String),
    Ident(String),
    Punct(char),
}

/// The tokens of Rust source, each with its line: string literals (their
/// text), identifiers and numbers, punctuation; comments dropped.
fn tokens(src: &str) -> Vec<(Tok, usize)> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let (mut i, mut line) = (0, 1);
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' {
            line += 1;
            i += 1;
        } else if ch.is_whitespace() {
            i += 1;
        } else if ch == '/' && at(i + 1) == '/' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && at(i + 1) == '*' {
            let mut depth = 0;
            loop {
                if i >= c.len() {
                    break;
                }
                if c[i] == '/' && at(i + 1) == '*' {
                    depth += 1;
                    i += 2;
                } else if c[i] == '*' && at(i + 1) == '/' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if c[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
        } else if (ch == 'r' && (at(i + 1) == '"' || (at(i + 1) == '#' && matches!(at(i + 2), '"' | '#'))))
            || (ch == 'b' && at(i + 1) == 'r' && matches!(at(i + 2), '"' | '#'))
        {
            // A raw string: r"..", r#".."#.
            let start = line;
            i += if ch == 'b' { 2 } else { 1 };
            let mut hashes = 0;
            while at(i) == '#' {
                hashes += 1;
                i += 1;
            }
            i += 1;
            let mut text = String::new();
            while i < c.len() {
                if c[i] == '"' && (0..hashes).all(|k| at(i + 1 + k) == '#') {
                    i += 1 + hashes;
                    break;
                }
                if c[i] == '\n' {
                    line += 1;
                }
                text.push(c[i]);
                i += 1;
            }
            out.push((Tok::Str(text), start));
        } else if ch == '"' || (ch == 'b' && at(i + 1) == '"') {
            let start = line;
            i += if ch == 'b' { 2 } else { 1 };
            let mut text = String::new();
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    i += 1;
                    match at(i) {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        '\n' => {
                            line += 1;
                            i += 1;
                            while i < c.len() && c[i].is_whitespace() {
                                if c[i] == '\n' {
                                    line += 1;
                                }
                                i += 1;
                            }
                            continue;
                        }
                        'u' => {
                            let close = (i..c.len()).find(|&k| c[k] == '}').unwrap_or(i);
                            let hex: String = c[i + 2..close].iter().collect();
                            text.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                            i = close;
                        }
                        other => text.push(other),
                    }
                    i += 1;
                    continue;
                }
                if c[i] == '\n' {
                    line += 1;
                }
                text.push(c[i]);
                i += 1;
            }
            i += 1;
            out.push((Tok::Str(text), start));
        } else if ch == '\'' {
            // A char literal, or a lifetime.
            if at(i + 1) == '\\' {
                i += 2;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if at(i + 2) == '\'' {
                i += 3;
            } else {
                i += 1;
            }
        } else if ch.is_alphanumeric() || ch == '_' {
            let mut word = String::new();
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                word.push(c[i]);
                i += 1;
            }
            out.push((Tok::Ident(word), line));
        } else {
            out.push((Tok::Punct(ch), line));
            i += 1;
        }
    }
    out
}

/// The tokens without the items under `#[cfg(test)]` or
/// `#[cfg(all(test, ...))]`.
fn without_tests(toks: Vec<(Tok, usize)>) -> Vec<(Tok, usize)> {
    let is = |t: &Tok, p: char| *t == Tok::Punct(p);
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let begins = |attr: &[&str]| {
            attr.iter().enumerate().all(|(k, a)| {
                toks.get(i + k).is_some_and(|(t, _)| match t {
                    Tok::Punct(p) => a.len() == 1 && a.starts_with(*p),
                    Tok::Ident(w) => w == a,
                    Tok::Str(_) => false,
                })
            })
        };
        if !begins(&["#", "[", "cfg", "(", "test", ")"]) && !begins(&["#", "[", "cfg", "(", "all", "(", "test", ","]) {
            out.push(toks[i].clone());
            i += 1;
            continue;
        }
        // Skip the item: to its `;` or `,`, or past its block.
        i += toks[i..].iter().position(|(t, _)| is(t, ']')).unwrap_or(0) + 1;
        let mut depth = 0i32;
        while i < toks.len() {
            let t = &toks[i].0;
            if is(t, '{') || is(t, '(') || is(t, '[') {
                depth += 1;
            } else if is(t, '}') || is(t, ')') || is(t, ']') {
                depth -= 1;
                if depth < 0 {
                    break;
                }
                if depth == 0 && is(t, '}') {
                    i += 1;
                    // `else` or a method chain may follow a block expression;
                    // an item ends here.
                    if toks.get(i).is_some_and(|(t, _)| is(t, ';') || is(t, ',')) {
                        i += 1;
                    }
                    break;
                }
            } else if depth == 0 && (is(t, ';') || is(t, ',')) {
                i += 1;
                break;
            }
            i += 1;
        }
    }
    out
}

/// Whether a literal is a key, an id or a format with no words of its own.
fn is_no_text(literal: &str) -> bool {
    let mut words = String::new();
    let mut depth = 0;
    for ch in literal.chars() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ if depth == 0 => words.push(ch),
            _ => {}
        }
    }
    let id = |w: &str| !w.is_empty() && w.split('-').count() > 1 && w.split('-').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    // Store keys, ids, file extensions, Fluent variables: lower case, no
    // spaces.
    let key = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_/.".contains(c));
    let chord = |w: &str| {
        w.split(", ").all(|chord| chord.split('+').all(|k| KEY_NAMES.contains(&k) || k.chars().count() == 1 || (k.starts_with('F') && k[1..].parse::<u8>().is_ok())))
    };
    let address = literal.starts_with("https://") && !literal.contains(' ');
    let two_letters = words.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() >= 2 && !PROPER_NAMES.contains(&w));
    id(literal) || key(literal) || key(&words) || chord(literal) || address || !two_letters || STATIC_ALLOW.contains(&literal)
}

/// The constants of `src` (tests left out) that hold words: each name
/// with its texts and line.
fn text_constants(src: &str) -> Vec<(String, String, usize)> {
    let toks = without_tests(tokens(src));
    let mut out = Vec::new();
    for i in 0..toks.len() {
        let is_item = matches!(&toks[i].0, Tok::Ident(w) if w == "const" || w == "static");
        let Some((Tok::Ident(name), _)) = toks.get(i + 1) else { continue };
        if !is_item || !name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
            continue;
        }
        // Its value: from `=` to `;`.
        let Some(eq) = (i..toks.len()).find(|&k| toks[k].0 == Tok::Punct('=') || toks[k].0 == Tok::Punct(';')) else { continue };
        let mut k = eq + 1;
        while k < toks.len() && toks[k].0 != Tok::Punct(';') {
            if let Tok::Str(literal) = &toks[k].0 {
                // `include_str!("../assets/..")` is a file's name.
                let file = toks[k - 1].0 == Tok::Punct('(') && toks[k - 2].0 == Tok::Punct('!');
                if !file && !is_no_text(literal) {
                    out.push((name.clone(), literal.clone(), toks[k].1));
                }
            }
            k += 1;
        }
    }
    out
}

/// The literals handed to [`UI_CALLS`], [`UI_TYPES`]' `new` and
/// [`UI_STRUCTS`] in `src` (tests left out) that are not messages of the
/// catalog: each with its line and the call.
fn literal_leaks(src: &str) -> Vec<(String, usize, String)> {
    ui_arguments(src).0
}

/// [`literal_leaks`], the names of constants the calls take, and the names
/// of the three lists that `src` uses, not only declares.
fn ui_arguments(src: &str) -> (Vec<(String, usize, String)>, BTreeSet<String>, BTreeSet<String>) {
    let toks = without_tests(tokens(src));
    let punct = |k: usize, p: char| toks.get(k).is_some_and(|(t, _)| *t == Tok::Punct(p));
    let ident = |k: usize| match toks.get(k) {
        Some((Tok::Ident(w), _)) => Some(w.as_str()),
        _ => None,
    };
    let mut out = Vec::new();
    let (mut used, mut met) = (BTreeSet::new(), BTreeSet::new());
    for i in 0..toks.len() {
        let Some(name) = ident(i) else { continue };
        let call = if UI_CALLS.contains(&name) && punct(i + 1, '(') {
            // `.text(` only on a painter.
            Some(name.to_string())
        } else if name == "new" && punct(i + 1, '(') && i >= 3 && punct(i - 1, ':') && punct(i - 2, ':') && ident(i - 3).is_some_and(|t| UI_TYPES.contains(&t)) {
            Some(format!("{}::new", ident(i - 3).unwrap()))
        } else if name == "text" && punct(i + 1, '(') && punct(i.wrapping_sub(1), '.') && (ident(i.wrapping_sub(2)) == Some("painter") || (punct(i.wrapping_sub(2), ')') && ident(i.wrapping_sub(4)) == Some("painter"))) {
            Some("painter.text".to_string())
        } else if UI_STRUCTS.contains(&name) && punct(i + 1, '{') {
            Some(format!("{name} {{..}}"))
        } else {
            None
        };
        let Some(call) = call else { continue };
        if !matches!(ident(i.wrapping_sub(1)), Some("fn" | "struct" | "impl")) {
            met.insert(if name == "new" { ident(i - 3).unwrap() } else { name }.to_string());
        }
        // The arguments: to the matching close. Inside a call of the
        // catalog's (`i18n::label(if a { "Tolerance" } else { .. })`) all
        // is taken as said; of `tf`, its id and its variables' names.
        let catalog = |k: usize| ident(k).is_some_and(|f| I18N_CALLS.contains(&f)) && !punct(k.wrapping_sub(1), '.') && punct(k + 1, '(');
        let mut depth = 0;
        let mut quiet: Option<i32> = None;
        let mut k = i + 1;
        while k < toks.len() {
            match &toks[k].0 {
                Tok::Punct('(' | '{' | '[') => {
                    if quiet.is_none() && catalog(k - 1) && ident(k - 1) != Some("tf") {
                        quiet = Some(depth);
                    }
                    depth += 1;
                }
                Tok::Punct(')' | '}' | ']') => {
                    depth -= 1;
                    if quiet == Some(depth) {
                        quiet = None;
                    }
                    if depth == 0 {
                        break;
                    }
                }
                Tok::Ident(w) if quiet.is_none() && w.len() > 1 && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') => {
                    used.insert(w.clone());
                }
                Tok::Str(literal) if quiet.is_none() => {
                    let id = punct(k - 1, '(') && catalog(k - 2);
                    let variable = punct(k - 1, '(') && punct(k + 1, ',') && (punct(k - 2, '[') || punct(k - 2, ','));
                    // `env!("CARGO_PKG_LICENSE")`, `include_str!(..)`.
                    let compile_time = punct(k - 1, '(') && punct(k - 2, '!') && ident(k - 3).is_some_and(|m| ["env", "option_env", "include_str", "include_bytes", "concat"].contains(&m));
                    if !id && !variable && !compile_time && !is_no_text(literal) {
                        out.push((literal.clone(), toks[k].1, call.clone()));
                    }
                }
                _ => {}
            }
            k += 1;
        }
    }
    out.sort();
    out.dedup();
    (out, used, met)
}

/// The window's source read for literals handed to the calls that show
/// text, outside the catalog: texts the walk may not reach.
#[test]
fn ui_calls_take_no_english_literals() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut leaks = BTreeSet::new();
    let (mut constants, mut used) = (Vec::new(), BTreeSet::new());
    let mut unmet: BTreeSet<&str> = [UI_CALLS, UI_TYPES, UI_STRUCTS].concat().into_iter().collect();
    for (path, src) in spline_airfoil_designer::i18n::rust_sources(&dir) {
        let name = std::path::Path::new(&path).strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/");
        if name.ends_with("_tests.rs") || name == "language_sweep.rs" {
            continue;
        }
        let (literals, names, met) = ui_arguments(&src);
        unmet.retain(|name| !met.contains(*name));
        for (literal, line, call) in literals {
            leaks.insert(format!("{} | src/{name}:{line} in {call}", short(&literal)));
        }
        used.extend(names);
        constants.extend(text_constants(&src).into_iter().map(|(constant, literal, line)| (constant, literal, format!("src/{name}:{line}"))));
    }
    assert!(unmet.is_empty(), "names the window's source no longer uses, so what took their place may go unchecked: {unmet:?}");
    // A constant of words that a call shows by its name.
    for (constant, literal, place) in constants {
        if used.contains(&constant) {
            leaks.insert(format!("{} | {place} in const {constant}, shown by name", short(&literal)));
        }
    }
    println!("{} literals handed to calls that show text:", leaks.len());
    for leak in &leaks {
        println!("{leak}");
    }
    assert!(leaks.is_empty(), "{} literals bypass the catalog (listed above)", leaks.len());
}

/// Every message is named in code that is not a test, or in another
/// message: one that only a test asks for is translated for nobody. Review
/// finding 536.
#[test]
fn every_message_is_named_outside_the_tests() {
    use spline_airfoil_designer::i18n::{message_ids, rust_sources, CORE_FILES};
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut named = HashSet::new();
    for dir in ["spline-airfoil-designer-gui/src", "spline-airfoil-designer/src", "spline-airfoil-designer-worker/src"] {
        for (path, src) in rust_sources(&crates.join(dir)) {
            if !["tests.rs", "test_support.rs", "language_sweep.rs"].iter().any(|test| path.ends_with(test)) {
                named.extend(without_tests(tokens(&src)).into_iter().filter_map(|(t, _)| if let Tok::Str(text) = t { Some(text) } else { None }));
            }
        }
    }
    let files: Vec<_> = i18n::GUI_FILES.iter().chain(CORE_FILES).collect();
    let in_message = |id: &str| files.iter().any(|f| f.en.contains(&format!("{{ {id} }}")));
    let unnamed: Vec<String> = files.iter().flat_map(|f| message_ids(f.en)).filter(|id| !named.contains(id) && !in_message(id)).collect();
    assert!(unnamed.is_empty(), "messages that only tests name, if any: {unnamed:?}");
}

#[test]
fn the_source_reader_finds_literals_in_calls() {
    let src = r##"
        fn shown(ui: &mut Ui) {
            ui.label("Plain English");
            ui.label(i18n::s("menu-file"));
            app.set_status(format!("Saved {} files", n));
            painter.text(at, align, "Painted words", font, color);
            let c = 'x';
            let r = RichText::new(r#"Raw "words""#);
            ui.label("{}");
            ui.label("x/c");
            ui.button(i18n::tf("window-version-tip", &[("name", "Glued words".into())]));
            ui.label(i18n::label(if a { "Tolerance" } else { "Fixed count" }));
            key_button(ui, "Ctrl+Shift+O");
            sentence(ui, p, "A sentence of a dialog");
        }
        #[cfg(test)]
        mod tests {
            fn t() { ui.label("Test words"); }
        }
        #[cfg(all(test, windows))]
        fn on_windows() { ui.label("Windows test words"); }
    "##;
    let found: Vec<String> = literal_leaks(src).into_iter().map(|(l, _, _)| l).collect();
    assert_eq!(found, ["A sentence of a dialog", "Glued words", "Painted words", "Plain English", "Raw \"words\"", "Saved {} files"]);
    assert_eq!(leak("⟪Fit spline⟫ 2 × 25, 4.51e-06, 1.2e+05 s", &BTreeSet::new()), None);
    assert_eq!(leak("⟪Opened⟫ C:\\a\\b.dat ⟪and⟫ naca2412", &["naca2412".to_string()].into()), None);
    assert_eq!(leak("Fitted ⟪naca2412⟫", &BTreeSet::new()).as_deref(), Some("Fitted"));
    // The licence is let through whole, not each word that stands in it.
    let licence = crate::dialogs::font_licence();
    assert!(licence.contains("Copy"));
    assert_eq!((leak(licence, &BTreeSet::new()), leak("Copy", &BTreeSet::new()).as_deref()), (None, Some("Copy")));
}
