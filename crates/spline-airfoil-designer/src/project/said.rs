//! What serde and serde_json say of a project file that is not what it
//! should be, in the active language. Serde says it in English; the
//! English is read back into its parts and said again from the catalog,
//! the same words in English. What is not recognized stays as it is.

use crate::i18n::{t, tf};

/// `said` (serde_json's error text, with or without its place "at line 3
/// column 7") in the active language.
pub(crate) fn serde_text(said: &str) -> String {
    if let Some((problem, line, column)) = at_line(said) {
        return tf("core-serde-at-line", &[("problem", serde_text(problem).into()), ("line", line.into()), ("column", column.into())]);
    }
    problem(said).unwrap_or_else(|| said.to_string())
}

/// The problem and the line and column of "… at line 3 column 7".
fn at_line(said: &str) -> Option<(&str, &str, &str)> {
    let (problem, place) = said.rsplit_once(" at line ")?;
    let (line, column) = place.split_once(" column ")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(line) && digits(column)).then_some((problem, line, column))
}

fn problem(said: &str) -> Option<String> {
    if let Some(rest) = said.strip_prefix("invalid type: ") {
        let (unexpected, expected) = rest.split_once(", expected ")?;
        return Some(tf(
            "core-serde-invalid-type",
            &[("unexpected", self::unexpected(unexpected).into()), ("expected", self::expected(expected).into())],
        ));
    }
    if let Some(rest) = said.strip_prefix("invalid value: ") {
        let (unexpected, expected) = rest.split_once(", expected ")?;
        return Some(tf(
            "core-serde-invalid-value",
            &[("unexpected", self::unexpected(unexpected).into()), ("expected", self::expected(expected).into())],
        ));
    }
    if let Some(rest) = said.strip_prefix("invalid length ") {
        let (length, expected) = rest.split_once(", expected ")?;
        return Some(tf("core-serde-invalid-length", &[("length", length.into()), ("expected", self::expected(expected).into())]));
    }
    if let Some(rest) = said.strip_prefix("unknown variant ") {
        let (name, expected) = rest.split_once(", expected ")?;
        return Some(tf("core-serde-unknown-variant", &[("name", name.into()), ("expected", self::expected(expected).into())]));
    }
    if let Some(rest) = said.strip_prefix("unknown field ") {
        let (name, expected) = rest.split_once(", expected ")?;
        return Some(tf("core-serde-unknown-field", &[("name", name.into()), ("expected", self::expected(expected).into())]));
    }
    if let Some(name) = said.strip_prefix("missing field ") {
        return Some(tf("core-serde-missing-field", &[("name", name.into())]));
    }
    if let Some(name) = said.strip_prefix("duplicate field ") {
        return Some(tf("core-serde-duplicate-field", &[("name", name.into())]));
    }
    let id = match said {
        "EOF while parsing a list" => "core-serde-eof-list",
        "EOF while parsing an object" => "core-serde-eof-object",
        "EOF while parsing a string" => "core-serde-eof-string",
        "EOF while parsing a value" => "core-serde-eof-value",
        "expected ident" => "core-serde-expected-ident",
        "expected value" => "core-serde-expected-value",
        "invalid escape" => "core-serde-invalid-escape",
        "invalid number" => "core-serde-invalid-number",
        "number out of range" => "core-serde-number-out-of-range",
        "invalid unicode code point" => "core-serde-invalid-code-point",
        "control character (\\u0000-\\u001F) found while parsing a string" => "core-serde-control-character",
        "key must be a string" => "core-serde-key-string",
        "lone leading surrogate in hex escape" => "core-serde-lone-surrogate",
        "trailing comma" => "core-serde-trailing-comma",
        "trailing characters" => "core-serde-trailing-characters",
        "unexpected end of hex escape" => "core-serde-hex-escape-end",
        "recursion limit exceeded" => "core-serde-recursion",
        _ => {
            // "expected `:`", "expected `,` or `]`".
            let tokens = said.strip_prefix("expected ")?;
            return Some(match tokens.split_once(" or ") {
                Some((a, b)) => tf("core-serde-expected-either", &[("a", a.into()), ("b", b.into())]),
                None if tokens.starts_with('`') => tf("core-serde-expected-token", &[("token", tokens.into())]),
                None => return None,
            });
        }
    };
    Some(t(id))
}

/// What serde found ("string \"x\"", "integer `5`", "map").
fn unexpected(said: &str) -> String {
    let kinds = [
        ("boolean ", "core-serde-found-boolean"),
        ("integer ", "core-serde-found-integer"),
        ("floating point ", "core-serde-found-float"),
        ("character ", "core-serde-found-character"),
        ("string ", "core-serde-found-string"),
    ];
    for (prefix, id) in kinds {
        if let Some(value) = said.strip_prefix(prefix) {
            return tf(id, &[("value", value.into())]);
        }
    }
    let id = match said {
        "null" => "core-serde-found-null",
        "byte array" => "core-serde-found-bytes",
        "unit value" => "core-serde-found-unit",
        "sequence" => "core-serde-found-sequence",
        "map" => "core-serde-found-map",
        _ => return said.to_string(),
    };
    t(id)
}

/// What serde expected: the texts of the reader's own types, serde's, and
/// a few names ("`a` or `b`", "one of `a`, `b`, `c`").
fn expected(said: &str) -> String {
    let id = match said {
        "a number or 'NaN', 'Infinity' or '-Infinity'" => "core-serde-expected-float",
        "the integer 3 or 4, or a version text" => "core-serde-expected-version",
        "a whole number" => "core-serde-expected-whole",
        "a whole number from 0 to 4294967295" => "core-serde-expected-unsigned",
        "a whole number from -2147483648 to 2147483647" => "core-serde-expected-signed",
        "a list" | "a sequence" => "core-serde-expected-list",
        "an even number of coordinates" => "core-serde-expected-even",
        "a continuity such as G2 or C1" => "core-serde-expected-continuity",
        "a key" => "core-serde-expected-key",
        "an object" | "a map" => "core-serde-expected-object",
        "two coordinates" => "core-serde-expected-two",
        "a point index or an inserted junction" => "core-serde-expected-junction",
        "a value" | "any valid JSON value" => "core-serde-expected-any",
        "a boolean" => "core-serde-expected-boolean",
        "a string" | "a borrowed string" => "core-serde-expected-string",
        _ => {
            if let Some(names) = said.strip_prefix("one of ") {
                return tf("core-serde-one-of", &[("names", names.into())]);
            }
            return match said.split_once(" or ") {
                Some((a, b)) if a.starts_with('`') && b.starts_with('`') => tf("core-serde-either", &[("a", a.into()), ("b", b.into())]),
                _ => said.to_string(),
            };
        }
    };
    t(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// English comes out as serde says it.
    #[test]
    fn english_is_said_as_serde_says_it() {
        for said in [
            "invalid type: string \"a, b\", expected a whole number at line 3 column 7",
            "invalid value: integer `-1`, expected a whole number from 0 to 4294967295",
            "invalid length 3, expected two coordinates",
            "unknown variant `lm`, expected `gn-varpro` or `direct-lsq`",
            "unknown variant `x`, expected one of `a`, `b`, `c`",
            "missing field `degree`",
            "duplicate field `cut`",
            "invalid type: null, expected a list",
            "invalid type: map, expected a value",
            "EOF while parsing a value at line 1 column 0",
            "expected `,` or `}` at line 2 column 5",
            "expected `:`",
            "trailing characters at line 1 column 4",
            "something else entirely",
        ] {
            assert_eq!(serde_text(said), said);
        }
    }

    #[test]
    fn german_reads_serde_into_its_parts() {
        crate::i18n::with_locale(crate::i18n::Locale::De, || {
            assert_eq!(serde_text("missing field `degree`"), "Feld `degree` fehlt");
            assert_eq!(serde_text("expected `,` or `}` at line 2 column 5"), "`,` oder `}` erwartet in Zeile 2, Spalte 5");
            assert_eq!(
                serde_text("invalid type: string \"x\", expected a whole number"),
                "ungültiger Typ: Text \"x\", erwartet: eine ganze Zahl"
            );
        });
    }
}
