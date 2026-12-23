//! Localization backed by Project Fluent: the runtime the core and the GUI
//! share, the active language, and the core's own texts
//! (`locales/en/core.ftl`, `locales/de/core.ftl`).
//!
//! Texts live in `.ftl` resources embedded at compile time, so desktop,
//! browser, worker and Python builds share them without file I/O. A
//! [`Catalog`] is one bundle per language built from a list of `.ftl` files;
//! an id defined twice across its files fails loudly when it is built. The
//! core looks its own messages up in its catalog of [`CORE_FILES`] with
//! [`t`], [`tf`] and [`s`]; the GUI builds a catalog of its files plus
//! [`CORE_FILES`], so it finds the core's messages too.
//!
//! The active [`Locale`] is process-wide ([`set_locale`]), with a per-thread
//! override consulted first ([`set_thread_locale`], [`ThreadLocale`]): tests
//! that run many windows in one process switch only their own thread.
//! Threads a test starts see the process-wide locale, English unless set,
//! unless their closure is wrapped in [`carry`]. The browser's fitting
//! worker takes the window's locale from each fit request
//! (`project::wire`).
//! The default is English, so the Python module and the core's tests read
//! English.
//!
//! [`Locale::Pseudo`] (tests only, never offered to the user) formats every
//! message as its English text between [`PSEUDO_OPEN`] and [`PSEUDO_CLOSE`],
//! so a test can find visible text that bypasses Fluent
//! ([`outside_markers`]).
//!
//! Bidi isolation marks are off (`set_use_isolating(false)`) so the
//! typeface never renders stray isolate glyphs.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

use fluent_bundle::types::{FluentNumber, FluentNumberOptions};
pub use fluent_bundle::FluentArgs;
pub use fluent_bundle::FluentValue;
use fluent_bundle::{FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

/// A resolved language that texts are formatted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Locale {
    En = 0,
    De = 1,
    /// Tests only: every message is its English text between
    /// [`PSEUDO_OPEN`] and [`PSEUDO_CLOSE`]. Never offered to the user.
    #[doc(hidden)]
    Pseudo = 2,
}

impl Locale {
    /// The languages the application ships, in the order it lists them.
    pub const SHIPPED: [Locale; 2] = [Locale::En, Locale::De];

    /// The BCP 47 tag (`en`, `de`; `en-x-pseudo` for the pseudo-locale).
    pub fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::Pseudo => "en-x-pseudo",
        }
    }

    /// The locale of a tag written by [`Locale::tag`], or of a language tag
    /// such as `de-AT` by its language; `None` for any other language.
    pub fn from_tag(tag: &str) -> Option<Locale> {
        let tag = tag.trim().to_ascii_lowercase();
        if tag == Self::Pseudo.tag() {
            return Some(Self::Pseudo);
        }
        match tag.split(['-', '_']).next().unwrap_or("") {
            "en" => Some(Self::En),
            "de" => Some(Self::De),
            _ => None,
        }
    }

    fn from_u8(v: u8) -> Locale {
        match v {
            1 => Self::De,
            2 => Self::Pseudo,
            _ => Self::En,
        }
    }
}

// ---------------------------------------------------------------------
// The active locale

static GLOBAL: AtomicU8 = AtomicU8::new(Locale::En as u8);

thread_local! {
    static OVERRIDE: Cell<Option<Locale>> = const { Cell::new(None) };
}

/// Sets the process-wide locale (the user's choice, in the application).
pub fn set_locale(locale: Locale) {
    GLOBAL.store(locale as u8, Ordering::Relaxed);
}

/// The process-wide locale, whatever this thread's override.
pub fn global_locale() -> Locale {
    Locale::from_u8(GLOBAL.load(Ordering::Relaxed))
}

/// Sets (`Some`) or clears (`None`) this thread's override of the
/// process-wide locale. Tests use it so that switching the language does
/// not reach the tests running beside them.
pub fn set_thread_locale(locale: Option<Locale>) {
    OVERRIDE.with(|o| o.set(locale));
}

/// This thread's override, if any.
pub fn thread_locale() -> Option<Locale> {
    OVERRIDE.with(Cell::get)
}

/// The locale texts are formatted in on this thread: its override, else
/// the process-wide locale.
pub fn active() -> Locale {
    thread_locale().unwrap_or_else(global_locale)
}

/// This thread's override for as long as the value lives; dropping it
/// restores the override before it.
#[must_use = "the locale goes back when this is dropped"]
pub struct ThreadLocale {
    before: Option<Locale>,
}

impl ThreadLocale {
    /// Switches this thread to `locale` until the value is dropped.
    pub fn new(locale: Locale) -> Self {
        let before = thread_locale();
        set_thread_locale(Some(locale));
        Self { before }
    }

    /// Switches this thread to the pseudo-locale until the value is dropped
    /// (completeness tests).
    pub fn pseudo() -> Self {
        Self::new(Locale::Pseudo)
    }
}

impl Drop for ThreadLocale {
    fn drop(&mut self) {
        set_thread_locale(self.before);
    }
}

/// `f`, run with this thread in `locale`.
pub fn with_locale<R>(locale: Locale, f: impl FnOnce() -> R) -> R {
    let _guard = ThreadLocale::new(locale);
    f()
}

/// `f`, made to run in the calling thread's override wherever it runs:
/// wrap the closure of a thread a window starts in it, so that the thread
/// of a test formats in the test's language. Without an override (the
/// application) it changes nothing.
pub fn carry<T>(f: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let locale = thread_locale();
    move || {
        set_thread_locale(locale);
        f()
    }
}

/// `f`, run in English: for text that is stored (project files, logs
/// written to disk) and must not follow the user's language.
pub fn english<R>(f: impl FnOnce() -> R) -> R {
    with_locale(Locale::En, f)
}

// ---------------------------------------------------------------------
// Catalogs

/// One `.ftl` file in both languages: its name (for messages) and the
/// English and German sources.
#[derive(Debug, Clone, Copy)]
pub struct FtlFile {
    pub name: &'static str,
    pub en: &'static str,
    pub de: &'static str,
}

/// The core's own messages (ids start with `core-`).
pub const CORE_FILES: &[FtlFile] =
    &[FtlFile { name: "core.ftl", en: include_str!("../locales/en/core.ftl"), de: include_str!("../locales/de/core.ftl") }];

/// The pseudo-locale's markers around every message.
pub const PSEUDO_OPEN: char = '⟪';
pub const PSEUDO_CLOSE: char = '⟫';

type Bundle = FluentBundle<FluentResource>;

/// The messages of a set of `.ftl` files: one bundle per shipped language.
pub struct Catalog {
    en: Bundle,
    de: Bundle,
}

impl Catalog {
    /// The bundles of all `files`, given as groups (the GUI's and
    /// [`CORE_FILES`]). Panics, naming the file, on a parse error or an id
    /// defined twice.
    pub fn new(files: &[&[FtlFile]]) -> Self {
        let files: Vec<FtlFile> = files.iter().flat_map(|group| group.iter().copied()).collect();
        Self { en: bundle(Locale::En, &files), de: bundle(Locale::De, &files) }
    }

    fn bundle(&self, locale: Locale) -> &Bundle {
        match locale {
            Locale::De => &self.de,
            Locale::En | Locale::Pseudo => &self.en,
        }
    }

    /// Whether `locale` has a message `id` (the pseudo-locale: English).
    pub fn has_message(&self, locale: Locale, id: &str) -> bool {
        self.bundle(locale).has_message(id)
    }

    /// The message `id` in `locale`; German falls back to English. A
    /// missing id is a debug assertion, and in release the id itself.
    pub fn format(&self, locale: Locale, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        let primary = self.bundle(locale);
        let (bundle, message) = match primary.get_message(id) {
            Some(m) => (primary, m),
            None => match self.en.get_message(id) {
                Some(m) => (&self.en, m),
                None => {
                    debug_assert!(false, "missing Fluent message id: {id}");
                    return id.to_string();
                }
            },
        };
        let Some(pattern) = message.value() else {
            debug_assert!(false, "Fluent message {id} has no value");
            return id.to_string();
        };
        let mut errors = Vec::new();
        let out = bundle.format_pattern(pattern, args, &mut errors);
        debug_assert!(errors.is_empty(), "Fluent errors formatting {id}: {errors:?}");
        if locale == Locale::Pseudo {
            format!("{PSEUDO_OPEN}{out}{PSEUDO_CLOSE}")
        } else {
            out.into_owned()
        }
    }

    /// The message `id` in the active locale.
    pub fn t(&self, id: &str) -> String {
        self.format(active(), id, None)
    }

    /// The message `id` with named arguments in the active locale.
    pub fn tf<'a>(&self, id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
        self.format(active(), id, Some(&fluent_args(args)))
    }
}

fn fluent_args<'a>(args: &[(&'a str, FluentValue<'a>)]) -> FluentArgs<'a> {
    let mut fluent_args = FluentArgs::with_capacity(args.len());
    for (k, v) in args {
        fluent_args.set(*k, v.clone());
    }
    fluent_args
}

fn bundle(locale: Locale, files: &[FtlFile]) -> Bundle {
    let tag = locale.tag();
    let lang: LanguageIdentifier = tag.parse().expect("valid language identifier");
    let mut bundle = FluentBundle::new(vec![lang]);
    bundle.set_use_isolating(false);
    bundle.set_formatter(Some(format_value));
    for file in files {
        let source = if locale == Locale::De { file.de } else { file.en };
        let resource =
            FluentResource::try_new(source.to_string()).unwrap_or_else(|(_, e)| panic!("locales/{tag}/{} parse error: {e:?}", file.name));
        bundle.add_resource(resource).unwrap_or_else(|e| panic!("locales/{tag}/{}: ids defined twice: {e:?}", file.name));
    }
    bundle
}

/// Marks a number made by [`count`]: shown with the thousands separator.
const GROUPED: usize = 0x6772_6f75;

fn format_value<M>(value: &FluentValue<'_>, _: &M) -> Option<String> {
    match value {
        FluentValue::Number(n) if n.options.minimum_integer_digits == Some(GROUPED) && n.value >= 0.0 => Some(crate::formatting::grouped(n.value as usize)),
        _ => None,
    }
}

/// A count as a message argument: it selects the plural form
/// (`[one]`/`*[other]`) and is shown with thousands separators
/// ([`crate::formatting::grouped`]). The number of points, runs, airfoils,
/// searches, files and the like in a sentence goes in so; a name (run 1600)
/// and the value of a setting keep the plain digits their column and field
/// show. Below a thousand, where there is nothing to separate, it is the
/// plain number, which a variant of one number (`[0]`, `[2]`) matches: a
/// marked one matches only a word.
pub fn count(n: usize) -> FluentValue<'static> {
    if n < 1000 {
        return n.into();
    }
    FluentValue::Number(FluentNumber::new(n as f64, FluentNumberOptions { minimum_integer_digits: Some(GROUPED), ..Default::default() }))
}

// ---------------------------------------------------------------------
// Lookup of the core's own messages

thread_local! {
    static CORE: RefCell<Option<Catalog>> = const { RefCell::new(None) };
}

fn with_core<R>(f: impl FnOnce(&Catalog) -> R) -> R {
    CORE.with(|c| {
        let mut c = c.borrow_mut();
        f(c.get_or_insert_with(|| Catalog::new(&[CORE_FILES])))
    })
}

/// The core's message `id` in the active locale.
pub fn t(id: &str) -> String {
    with_core(|c| c.t(id))
}

/// The core's message `id` with named arguments in the active locale.
pub fn tf<'a>(id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
    with_core(|c| c.tf(id, args))
}

/// The core's message `id` without arguments, kept per locale as a
/// `&'static str`.
pub fn s(id: &'static str) -> &'static str {
    intern(id, || t(id))
}

static INTERNED: LazyLock<Mutex<HashMap<(Locale, &'static str), &'static str>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The text `make` gives for `id` in the active locale, made once per
/// locale and kept for the life of the process (ids are unique across all
/// catalogs, so one store serves them all).
pub fn intern(id: &'static str, make: impl FnOnce() -> String) -> &'static str {
    let locale = active();
    if let Some(&kept) = INTERNED.lock().unwrap().get(&(locale, id)) {
        return kept;
    }
    let text = make();
    let mut interned = INTERNED.lock().unwrap();
    let kept: &'static str = interned.entry((locale, id)).or_insert_with(|| Box::leak(text.into_boxed_str()));
    kept
}

// ---------------------------------------------------------------------
// Helpers for texts built from parts

/// A text that follows a colon or a name inside a sentence ("Cannot open
/// x: no coordinates..."), such as an error's text. One sentence goes
/// without its stop; several keep theirs. English (and the pseudo-locale)
/// lower-cases its first letter where its first word is a plain word
/// ([`lower_first`]); German keeps it as it is.
pub fn clause(text: &str) -> String {
    match active() {
        Locale::De => without_stop(text).to_string(),
        Locale::En => lower_first(without_stop(text)),
        Locale::Pseudo => match text.strip_prefix(PSEUDO_OPEN).and_then(|t| t.strip_suffix(PSEUDO_CLOSE)) {
            Some(within) => format!("{PSEUDO_OPEN}{}{PSEUDO_CLOSE}", lower_first(without_stop(within))),
            None => lower_first(without_stop(text)),
        },
    }
}

/// One sentence without its stop; more than one, or an ellipsis, as it is.
/// A stop inside ends a sentence where a capital follows it and it does
/// not end an abbreviation of single letters ("e.g. G2").
fn without_stop(text: &str) -> &str {
    let Some(rest) = text.strip_suffix('.').filter(|rest| !rest.ends_with('.')) else { return text };
    let ends_one = |at: usize| {
        let mut before = rest[..at].chars().rev();
        let single = before.next().is_some_and(char::is_alphabetic) && !before.next().is_some_and(char::is_alphanumeric);
        rest[at + 2..].starts_with(char::is_uppercase) && !single
    };
    if rest.match_indices(". ").any(|(at, _)| ends_one(at)) { text } else { rest }
}

/// The English rule of [`clause`]: the first letter lower case where the
/// first word is a plain word ("No coordinates" becomes "no coordinates";
/// "RMS", "C:\data" and "e387" stay).
pub fn lower_first(text: &str) -> String {
    let word = text.split(' ').next().unwrap_or("").trim_end_matches([',', ';', ':']);
    let mut letters = word.chars();
    let plain = letters.next().is_some_and(char::is_uppercase) && word.len() > 1 && letters.all(char::is_lowercase);
    if plain {
        let mut chars = text.chars();
        chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
    } else {
        text.to_string()
    }
}

/// Items as a list with a final "and": "a", "a and b", "a, b and c"
/// (German "a, b und c"); empty gives "".
pub fn and_list<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [most @ .., last] => {
            let head = most.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
            tf("core-list-and", &[("head", head.into()), ("last", last.as_ref().to_string().into())])
        }
    }
}

/// Items joined each by "and": "a and b and c" (German "a und b und c");
/// what `items.join(" and ")` gave.
pub fn and_all<S: AsRef<str>>(items: &[S]) -> String {
    let mut items = items.iter().map(AsRef::as_ref);
    let Some(first) = items.next() else { return String::new() };
    items.fold(first.to_string(), |head, last| tf("core-list-and", &[("head", head.into()), ("last", last.to_string().into())]))
}

/// The text of `text` outside the pseudo-locale's markers (nested pairs
/// counted): what a test finds there was not formatted by Fluent.
pub fn outside_markers(text: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            PSEUDO_OPEN => depth += 1,
            PSEUDO_CLOSE => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The ids of the messages (and `-terms`) an `.ftl` source defines, in
/// order, repeats included; for the catalogs' tests.
pub fn message_ids(source: &str) -> Vec<String> {
    use fluent_syntax::ast::Entry;
    let resource = match fluent_syntax::parser::parse(source) {
        Ok(r) => r,
        Err((r, _)) => r,
    };
    resource
        .body
        .iter()
        .filter_map(|e| match e {
            Entry::Message(m) => Some(m.id.name.to_string()),
            Entry::Term(t) => Some(format!("-{}", t.id.name)),
            _ => None,
        })
        .collect()
}

/// The variables (`$name`) each message of an `.ftl` source uses, by id;
/// for the catalogs' tests (a German message must not use a variable its
/// English one is not given).
pub fn message_variables(source: &str) -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
    static ENTRY: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"^(-?[a-zA-Z][a-zA-Z0-9_-]*)\s*=").unwrap());
    static VARIABLE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"\$([a-zA-Z][a-zA-Z0-9_-]*)").unwrap());
    let mut out = std::collections::BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    let mut current: Option<String> = None;
    for line in source.lines() {
        if line.starts_with('#') {
            current = None;
            continue;
        }
        if let Some(c) = ENTRY.captures(line) {
            current = Some(c[1].to_string());
            out.entry(c[1].to_string()).or_default();
        }
        if let Some(id) = &current {
            let vars = out.entry(id.clone()).or_default();
            vars.extend(VARIABLE.captures_iter(line).map(|c| c[1].to_string()));
        }
    }
    out
}

/// The parse errors of an `.ftl` source, as text; for the catalogs' tests.
pub fn parse_errors(source: &str) -> Vec<String> {
    match fluent_syntax::parser::parse(source) {
        Ok(_) => Vec::new(),
        Err((_, errors)) => errors.iter().map(|e| format!("{e:?}")).collect(),
    }
}

/// The copy rules every whole text of the window obeys, whatever its
/// language and wherever it is written (Logbook): spelled out, no colon at
/// its end, several words not all in capitals, no bullets or middle dots, no
/// emoji. What `text` breaks; for the tests of the catalogs and the sources.
pub fn text_problems(text: &str) -> Vec<&'static str> {
    let abbreviation = |word: &str| ["pts", "num", "cfg", "opt", "pkt"].iter().any(|a| word.eq_ignore_ascii_case(a));
    let capitals = || text.chars().filter(|c| c.is_alphabetic()).count() >= 4 && !text.chars().any(char::is_lowercase);
    [
        (text.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(abbreviation), "abbreviation"),
        (text.trim_end().ends_with(':'), "trailing colon"),
        (text.trim().contains(char::is_whitespace) && capitals(), "capitals"),
        (text.contains(['·', '•']), "bullet or middle dot"),
        (text.chars().any(|c| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF)), "emoji"),
    ]
    .into_iter()
    .filter_map(|(broken, problem)| broken.then_some(problem))
    .collect()
}

/// The texts of a message's `pattern`, each choice of a select one of its
/// own; `…` stands for a value, and for what follows a choice (`followed`).
fn texts_of(pattern: &fluent_syntax::ast::Pattern<&str>, followed: bool) -> Vec<String> {
    use fluent_syntax::ast::{Expression, PatternElement};
    let (mut whole, mut choices) = (String::new(), Vec::new());
    for (k, element) in pattern.elements.iter().enumerate() {
        match element {
            PatternElement::TextElement { value } => whole.push_str(value),
            PatternElement::Placeable { expression } => {
                whole.push('…');
                if let Expression::Select { variants, .. } = expression {
                    let followed = followed || k + 1 < pattern.elements.len();
                    choices.extend(variants.iter().flat_map(|v| texts_of(&v.value, followed)));
                }
            }
        }
    }
    if followed {
        whole.push('…');
    }
    choices.push(whole);
    choices
}

/// The copy rules every message of both languages obeys (Logbook): those of
/// [`text_problems`], and no line break in mid-sentence, as it stays on
/// screen beside the lines the tooltip wraps;
/// English is spelled as in America; German addresses nobody and quotes
/// with „…“. The problems of one `.ftl` source, each as `id: problem: text`
/// or `line: problem: text`.
pub fn copy_rule_problems(locale: Locale, source: &str) -> Vec<String> {
    use fluent_syntax::ast::Entry;
    let mut problems = Vec::new();
    let resource = fluent_syntax::parser::parse(source).unwrap_or_else(|(resource, _)| resource);
    for entry in &resource.body {
        let (id, value) = match entry {
            Entry::Message(m) => (m.id.name, m.value.as_ref()),
            Entry::Term(t) => (t.id.name, Some(&t.value)),
            _ => continue,
        };
        for text in value.iter().flat_map(|value| texts_of(value, false)) {
            problems.extend(text_problems(&text).into_iter().map(|what| format!("{id}: {what}: {text}")));
        }
    }
    // The braces open before a line, and the text of the message's line
    // before it, empty within braces.
    let (mut depth, mut above) = (0, "");
    for (idx, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut problem = |what: &str| problems.push(format!("{}: {what}: {trimmed}", idx + 1));
        // The value: after the id on a message's first line.
        let value = if line.starts_with([' ', '\t']) { trimmed } else { trimmed.split_once('=').map_or(trimmed, |(_, v)| v.trim()) };
        if !line.starts_with([' ', '\t', '}']) {
            (depth, above) = (0, "");
        }
        if !above.is_empty() && !above.ends_with(['.', ':', ';']) {
            problem("line break in mid-sentence");
        }
        depth += value.matches('{').count() as i32 - value.matches('}').count() as i32;
        above = if depth == 0 { value } else { "" };
        // A coordinate pair ("(0, 0)") and a German number and its percent
        // sign stay on one line; the library's errors read in English as the
        // library writes them.
        let library = locale == Locale::En && line.starts_with("core-lib-");
        if !library && value.split('(').skip(1).any(|p| matches!(p.as_bytes(), [a, b',', b' ', b, b')', ..] if a.is_ascii_digit() && b.is_ascii_digit())) {
            problem("ordinary space in a coordinate pair");
        }
        let words: Vec<String> = value.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        // How British words begin that America spells otherwise.
        const BRITISH: [&str; 18] = [
            "behaviour", "centre", "colour", "favour", "grey", "initialis", "labell", "licence", "maximis", "metre", "millimetre", "minimis",
            "neighbour", "normalis", "optimis", "organis", "parameteris", "recognis",
        ];
        if locale == Locale::En && words.iter().any(|w| BRITISH.iter().any(|b| w.starts_with(b))) {
            problem("British spelling");
        }
        if locale == Locale::De {
            if value.contains(" %") {
                problem("ordinary space before a percent sign");
            }
            if words.iter().any(|w| ["du", "dich", "dir", "dein", "deine", "deinen", "deinem", "deiner", "deines"].contains(&w.as_str())) {
                problem("German addresses nobody, not as du");
            }
            // "Sie" in mid-sentence; at a sentence's start it is a pronoun.
            if value.split("Sie").collect::<Vec<_>>().windows(2).any(|w| w[0].trim_end().ends_with(|c: char| c.is_alphabetic() || c == ',') && !w[1].starts_with(char::is_alphabetic)) {
                problem("German addresses nobody, not as Sie");
            }
            if value.contains('"') {
                problem("German quotes are „…“");
            }
        }
    }
    problems
}

/// The `.rs` files under `dir`, recursively, as (path, text); for the
/// catalogs' tests (the GUI's too).
#[doc(hidden)]
pub fn rust_sources(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(rust_sources(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            if let Ok(text) = std::fs::read_to_string(&path) {
                out.push((path.display().to_string(), text));
            }
        }
    }
    out
}

/// The string literals of `code` that look like message ids with one of
/// `prefixes` (`"core-list-and"`: lower-case words and digits joined by
/// `-`, the first a prefix); for the catalogs' tests (the GUI's too).
#[doc(hidden)]
pub fn quoted_ids(code: &str, prefixes: &[&str]) -> Vec<String> {
    static ID: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r#""([a-z0-9]+(?:-[a-z0-9]+)+)""#).unwrap());
    ID.captures_iter(code)
        .map(|c| c[1].to_string())
        .filter(|id| id.split('-').next().is_some_and(|first| prefixes.contains(&first)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_core_catalog_parses_and_both_languages_have_the_same_ids() {
        let catalog = Catalog::new(&[CORE_FILES]);
        for file in CORE_FILES {
            for (lang, source) in [("en", file.en), ("de", file.de)] {
                assert!(parse_errors(source).is_empty(), "locales/{lang}/{}: {:?}", file.name, parse_errors(source));
            }
            let (en, de) = (message_ids(file.en), message_ids(file.de));
            let mut en_sorted = en.clone();
            en_sorted.sort();
            let mut de_sorted = de.clone();
            de_sorted.sort();
            assert_eq!(en_sorted, de_sorted, "{}: the ids of en and de differ", file.name);
            for id in en.iter().filter(|id| !id.starts_with('-')) {
                assert!(id.starts_with("core-"), "{}: {id} does not start with core-", file.name);
                assert!(catalog.has_message(Locale::En, id) && catalog.has_message(Locale::De, id), "{id}");
            }
            let en_vars = message_variables(file.en);
            for (id, vars) in message_variables(file.de) {
                let given = en_vars.get(&id).cloned().unwrap_or_default();
                assert!(vars.is_subset(&given), "locales/de/{}: {id} uses variables English does not: {vars:?}", file.name);
            }
            for (locale, source) in [(Locale::En, file.en), (Locale::De, file.de)] {
                let problems = copy_rule_problems(locale, source);
                assert!(problems.is_empty(), "locales/{}/{}: {problems:#?}", locale.tag(), file.name);
            }
        }
    }

    /// The rule on spaces that would let a line break inside a value.
    /// Review finding 649.
    #[test]
    fn a_pair_and_a_percentage_stay_on_one_line() {
        let of = |locale, value: &str| copy_rule_problems(locale, &format!("a-b = {value}")).len();
        assert_eq!((of(Locale::En, "from (0, 0) to"), of(Locale::En, "from (0,\u{a0}0) to")), (1, 0));
        assert_eq!((of(Locale::De, "um 5 % kleiner"), of(Locale::De, "um 5\u{a0}% kleiner")), (1, 0));
    }

    /// Every `core-` id the core's code names exists.
    #[test]
    fn every_core_id_the_code_names_exists() {
        let catalog = Catalog::new(&[CORE_FILES]);
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        let sources = rust_sources(&src);
        assert!(sources.iter().any(|(name, _)| name.ends_with("wire.rs")), "the folders in src are read");
        for (name, text) in sources {
            for id in quoted_ids(&text, &["core"]) {
                if !catalog.has_message(Locale::En, &id) || !catalog.has_message(Locale::De, &id) {
                    missing.push(format!("{name}: {id}"));
                }
            }
        }
        assert!(missing.is_empty(), "ids the code names that no core .ftl defines: {missing:#?}");
    }

    #[test]
    fn the_thread_override_comes_first_and_goes_back() {
        assert_eq!(active(), Locale::En, "English by default");
        {
            let _de = ThreadLocale::new(Locale::De);
            assert_eq!(active(), Locale::De);
            {
                let _pseudo = ThreadLocale::pseudo();
                assert_eq!(active(), Locale::Pseudo);
            }
            assert_eq!(active(), Locale::De);
            // Another thread keeps the process-wide locale.
            assert_eq!(std::thread::spawn(active).join().unwrap(), Locale::En);
        }
        assert_eq!(active(), Locale::En);
        assert_eq!(english(active), Locale::En);
    }

    #[test]
    fn helpers_keep_english_and_let_german_order_its_words() {
        assert_eq!(lower_first("No coordinates found in the file"), "no coordinates found in the file");
        assert_eq!(lower_first("RMS deviation"), "RMS deviation");
        assert_eq!(lower_first(r"C:\data\e387.dat is read-only"), r"C:\data\e387.dat is read-only");
        assert_eq!(lower_first("Airfoil 1 (naca2412), run 2"), "airfoil 1 (naca2412), run 2");
        assert_eq!(lower_first(""), "");
        assert_eq!(clause("No coordinates"), "no coordinates");
        // One sentence goes without its stop, several keep theirs.
        assert_eq!(clause("Section 2 has no length: its points all coincide."), "section 2 has no length: its points all coincide");
        assert_eq!(clause("Invalid continuity G9; use e.g. G2 or C1."), "invalid continuity G9; use e.g. G2 or C1");
        assert_eq!(clause("Need 3.5 GB. Close something."), "need 3.5 GB. Close something.");
        assert_eq!(clause("Waiting for it..."), "waiting for it...");
        assert_eq!(and_list::<&str>(&[]), "");
        assert_eq!(and_list(&["a"]), "a");
        assert_eq!(and_list(&["a", "b"]), "a and b");
        assert_eq!(and_list(&["a", "b", "c"]), "a, b and c");
        assert_eq!(and_all(&["a", "b", "c"]), "a and b and c");
        with_locale(Locale::De, || {
            assert_eq!(clause("Keine Koordinaten."), "Keine Koordinaten");
            assert_eq!(clause("Zu alt. Bitte aktualisieren."), "Zu alt. Bitte aktualisieren.");
            assert_eq!(and_list(&["a", "b", "c"]), "a, b und c");
            assert_eq!(and_all(&["a", "b"]), "a und b");
        });
        with_locale(Locale::Pseudo, || {
            assert_eq!(and_list(&["a", "b"]), "⟪a and b⟫");
            assert_eq!(clause("⟪No coordinates in ⟪x⟫.⟫"), "⟪no coordinates in ⟪x⟫⟫");
            assert_eq!(outside_markers(&format!("x {} y", and_list(&["a", "b"]))), "x  y");
        });
        assert_eq!(outside_markers("⟪a ⟪b⟫ c⟫d"), "d");
    }

    /// A count selects the plural and has thousands separators.
    #[test]
    fn counts_select_the_plural_and_are_grouped() {
        let source = "test-files = { $count ->\n    [0] no file\n    [one] { $count } file\n   *[other] { $count } files\n}\n";
        let file = [FtlFile { name: "test.ftl", en: source, de: source }];
        let catalog = Catalog::new(&[&file]);
        let none = catalog.format(Locale::En, "test-files", Some(&fluent_args(&[("count", count(0))])));
        let one = catalog.format(Locale::En, "test-files", Some(&fluent_args(&[("count", count(1))])));
        let many = catalog.format(Locale::En, "test-files", Some(&fluent_args(&[("count", count(1600))])));
        assert_eq!(none, "no file");
        assert_eq!(one, "1 file");
        assert_eq!(many, "1,600 files");
    }

    /// A message breaks the rules on whole texts in each of its choices, not
    /// at a line break or before a value. Review finding 761.
    #[test]
    fn a_message_obeys_the_rules_on_whole_texts() {
        let of = |value: &str| copy_rule_problems(Locale::De, &format!("a-b = {value}\n"));
        for (value, problem) in [
            ("Ziel:", "a-b: trailing colon: Ziel:"),
            ("{ $n ->\n    [one] Ziel:\n   *[other] Ziele\n}", "a-b: trailing colon: Ziel:"),
            ("Lauf { $n }:", "a-b: trailing colon: Lauf …:"),
            ("ALLE LÄUFE { $n }", "a-b: capitals: ALLE LÄUFE …"),
            ("12 Pkt. je Seite", "a-b: abbreviation: 12 Pkt. je Seite"),
            ("eins • zwei", "a-b: bullet or middle dot: eins • zwei"),
            ("\u{1F600}", "a-b: emoji: \u{1F600}"),
        ] {
            assert_eq!(of(value), [problem]);
        }
        for value in ["\n    Die Übergänge:\n    G0 bis G3", "Fehler: { $why }", "{ $n ->\n    [one] Lauf:\n   *[other] Läufe:\n} { $why }", "NACA"] {
            assert_eq!(of(value), [""; 0], "{value}");
        }
    }

    /// English texts are in American spelling. Review finding 645.
    #[test]
    fn british_spellings_break_the_copy_rules() {
        let of = |locale, text: &str| copy_rule_problems(locale, &format!("test-centre = {text}\n")).len();
        for text in ["Centre of the mix", "two neighbouring points", "Show the licence", "Colours", "normalised points"] {
            assert_eq!(of(Locale::En, text), 1, "{text}");
        }
        for text in ["Center of the mix", "Fit cancelled", "within a tolerance", "otherwise", "a grid of precise lines"] {
            assert_eq!(of(Locale::En, text), 0, "{text}");
        }
        assert_eq!(of(Locale::De, "Lizenz im Centre Pompidou"), 0);
    }

    /// German texts address nobody: neither as du nor as Sie; "Sie" that
    /// begins a sentence is a thing named before. Review finding 571.
    #[test]
    fn german_that_addresses_the_reader_breaks_the_copy_rules() {
        let of = |text: &str| copy_rule_problems(Locale::De, &format!("a-b = {text}\n")).len();
        for text in ["gemischt, bis Sie einen eingeben", "Richten Sie die Profile aus", "sofern du keine wählst"] {
            assert_eq!(of(text), 1, "{text}");
        }
        for text in ["Keine Profile in den Ordnern: Sie enthalten keine Dateien", "Sie wurde beendet. Sie bleibt.", "höchstens zurück (0: Sie läuft vorwärts)"] {
            assert_eq!(of(text), 0, "{text}");
        }
    }

    #[test]
    #[should_panic(expected = "ids defined twice")]
    fn an_id_in_two_files_fails_loudly() {
        let a = [FtlFile { name: "a.ftl", en: "dup-x = A\n", de: "dup-x = A\n" }];
        let b = [FtlFile { name: "b.ftl", en: "dup-x = B\n", de: "dup-x = B\n" }];
        let _ = Catalog::new(&[&a, &b]);
    }
}
