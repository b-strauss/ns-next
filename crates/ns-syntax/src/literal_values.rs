//! The value a string or symbol token's spelling denotes, decided in one
//! place by dialect, so that a dialect's escapes are one arm here and no
//! parser production decodes a spelling of its own.

use crate::ast::Dialect;

/// A string literal's value, over the spelling of a token the lexer read.
///
/// Newspeak3: a single-quoted string un-doubles `''`, and a double-quoted one
/// has no escape at all (`lexer::lex_double_quoted_string`). NewspeakNext:
/// either quote, each escape read as the character it names
/// (`r[lex.next.string.escape]`).
pub fn string_value(text: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::Newspeak3 => newspeak3_string_value(text),
        Dialect::NewspeakNext if text.starts_with(MULTI_LINE_QUOTES) => {
            multi_line_value(&text[MULTI_LINE_QUOTES.len()..], MULTI_LINE_QUOTES, false)
        }
        Dialect::NewspeakNext if text.starts_with('r') => raw_value(&text[1..]),
        Dialect::NewspeakNext => unescaped(crate::parser::lexeme_body(text)),
    }
}

/// The values of an interpolated string's text parts, over the spellings
/// of its head, middle and tail tokens in source order, `tail` whether the
/// last is its tail (`r[syntax.next.interpolation]`,
/// `r[lex.next.string.interpolation]`): each its text between the quote,
/// a `)` and a `\(` that delimit it, its escapes read. A multi-line
/// string's parts are read as its lines are (`multi_line_value`): its
/// head past its opening line break, its tail before its closing line,
/// whose indentation is taken from every line that begins in the
/// string's text -- the head's first and each line after a line break in
/// a part, never a part's first line after a `)`, which begins inside
/// the line an interpolation ended. The editor's recovered module holds
/// interpolations the parser refused, so a spelling without its
/// delimiters is read as far as it goes.
pub fn interpolation_values(pieces: &[&str], tail: bool) -> Vec<String> {
    let Some(head) = pieces.first() else {
        return Vec::new();
    };
    let multi_line = head.starts_with(MULTI_LINE_QUOTES);
    let quote = if multi_line {
        MULTI_LINE_QUOTES
    } else {
        &head[..head.chars().next().map_or(0, char::len_utf8)]
    };
    let last = pieces.len() - 1;
    let mut segments: Vec<&str> = pieces
        .iter()
        .enumerate()
        .map(|(index, piece)| {
            let after_opening = if index == 0 {
                piece.strip_prefix(quote).unwrap_or(piece)
            } else {
                piece.strip_prefix(')').unwrap_or(piece)
            };
            if index == last && tail {
                after_opening.strip_suffix(quote).unwrap_or(after_opening)
            } else {
                after_opening
                    .strip_suffix(INTERPOLATION_OPENING)
                    .unwrap_or(after_opening)
            }
        })
        .collect();
    if !multi_line {
        return segments.into_iter().map(unescaped).collect();
    }
    if let Some(length) = crate::lexer::line_break_length(segments[0].as_bytes(), 0) {
        segments[0] = &segments[0][length..];
    }
    let mut indentation = "";
    if tail {
        // The closing line's indentation is the tail's text after its
        // last line break, which ended at the closing quotes.
        let closing = segments[last];
        let closing_line = closing
            .rfind(['\n', '\r'])
            .map_or(0, |line_break| line_break + 1);
        if closing[closing_line..].bytes().all(is_indentation) {
            indentation = &closing[closing_line..];
            segments[last] = closing[..closing_line].trim_suffix('\n').trim_suffix('\r');
        }
    }
    segments
        .iter()
        .enumerate()
        .map(|(index, segment)| segment_value(segment, indentation, index == 0))
        .collect()
}

/// What opens an interpolation inside a string's text.
const INTERPOLATION_OPENING: &str = "\\(";

/// A multi-line interpolated string's part read (`interpolation_values`):
/// its lines, each but a first line `begins_a_line` does not say begins
/// one without `indentation`, its escapes read, joined by a line feed or,
/// after a continuation, by nothing.
fn segment_value(segment: &str, indentation: &str, begins_a_line: bool) -> String {
    let mut value = String::with_capacity(segment.len());
    let mut rest = segment;
    let mut first = true;
    loop {
        let (line, after) = match rest.find(['\n', '\r']) {
            Some(line_break) => {
                let length =
                    crate::lexer::line_break_length(rest.as_bytes(), line_break).unwrap_or(1);
                (&rest[..line_break], Some(&rest[line_break + length..]))
            }
            None => (rest, None),
        };
        let unindented = if first && !begins_a_line {
            line
        } else {
            match line.strip_prefix(indentation) {
                Some(unindented) => unindented,
                None if line.bytes().all(is_indentation) => "",
                None => line,
            }
        };
        first = false;
        let continued = unescape_into(&mut value, unindented);
        match after {
            Some(after) => {
                if !continued {
                    value.push('\n');
                }
                rest = after;
            }
            None => return value,
        }
    }
}

/// The quotes that open and close a NewspeakNext multi-line string.
pub(crate) const MULTI_LINE_QUOTES: &str = "\"\"\"";

/// A NewspeakNext multi-line string's value (`r[lex.next.string.multi-line]`):
/// its lines, each without the closing line's indentation
/// (`r[lex.next.string.indentation]`) -- a blank line it does not begin
/// read as empty -- and its escapes read, joined by a line feed whatever
/// line break stands between them (`r[lex.next.string.line-ending]`), or
/// by nothing after a `\` that ends its line
/// (`r[lex.next.string.continuation]`); a raw one's, `raw`, its lines as
/// they stand, `\` meaning nothing (`r[lex.next.string.raw.multi-line]`).
/// `after_opening` is its spelling past its opening `"""`, `closing` its
/// closing delimiter. The editor's recovered module holds the strings the
/// lexer refused, so a spelling without its line break or its closing
/// line is read as far as it goes, its lines unindented.
fn multi_line_value(after_opening: &str, closing: &str, raw: bool) -> String {
    let content = match crate::lexer::line_break_length(after_opening.as_bytes(), 0) {
        Some(length) => &after_opening[length..],
        None => after_opening,
    };
    let (lines, indentation) = match content.strip_suffix(closing) {
        Some(before_closing) => {
            let closing_line = before_closing
                .rfind(['\n', '\r'])
                .map_or(0, |line_break| line_break + 1);
            let indentation = &before_closing[closing_line..];
            if indentation.bytes().all(is_indentation) {
                // Without the last line break, `\n`, `\r\n` or `\r`; no line
                // at all, where the closing line is the first, reads as one
                // empty line does.
                let lines = before_closing[..closing_line].trim_suffix('\n');
                (lines.trim_suffix('\r'), indentation)
            } else {
                (content, "")
            }
        }
        None => (content, ""),
    };
    let mut value = String::with_capacity(lines.len());
    let mut rest = lines;
    loop {
        let (line, after) = match rest.find(['\n', '\r']) {
            Some(line_break) => {
                let length =
                    crate::lexer::line_break_length(rest.as_bytes(), line_break).unwrap_or(1);
                (&rest[..line_break], Some(&rest[line_break + length..]))
            }
            None => (rest, None),
        };
        let unindented = match line.strip_prefix(indentation) {
            Some(unindented) => unindented,
            None if line.bytes().all(is_indentation) => "",
            None => line,
        };
        let continued = if raw {
            value.push_str(unindented);
            false
        } else {
            unescape_into(&mut value, unindented)
        };
        match after {
            Some(after) => {
                if !continued {
                    value.push('\n');
                }
                rest = after;
            }
            None => return value,
        }
    }
}

/// A NewspeakNext raw string's value, over its spelling past its `r`
/// (`r[lex.next.string.raw]`): what stands between its opening quote and
/// its closing one with as many `#` as its opening has, every `\` its own;
/// a multi-line raw string's lines as an ordinary multi-line string's are
/// read, without escapes (`r[lex.next.string.raw.multi-line]`). A spelling
/// the lexer refused, which the editor's recovered module holds, is read
/// as far as it goes.
fn raw_value(after_prefix: &str) -> String {
    let hashes = after_prefix
        .bytes()
        .take_while(|&byte| byte == b'#')
        .count();
    let (opening_hashes, after_hashes) = after_prefix.split_at(hashes);
    if let Some(after_opening) = after_hashes.strip_prefix(MULTI_LINE_QUOTES) {
        let closing = format!("{MULTI_LINE_QUOTES}{opening_hashes}");
        return multi_line_value(after_opening, &closing, true);
    }
    let mut characters = after_hashes.chars();
    let Some(quote) = characters.next() else {
        return String::new();
    };
    let body = characters.as_str();
    let closing = format!("{quote}{opening_hashes}");
    body.strip_suffix(closing.as_str())
        .unwrap_or(body)
        .to_string()
}

/// Whether `byte` may stand in a multi-line string's indentation: a space
/// or a tab.
fn is_indentation(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// A symbol literal's value, over the spelling of a token the lexer read:
/// `#name`, `#binary` or `#` and a quoted string, whose value is the
/// string's -- in NewspeakNext a string of either quote, its escapes
/// applying (`r[lex.next.symbol.quoted]`).
pub fn symbol_value(text: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::Newspeak3 => newspeak3_symbol_value(text),
        Dialect::NewspeakNext => {
            let body = text.trim_prefix('#');
            if body.starts_with(['\'', '"']) {
                unescaped(crate::parser::lexeme_body(body))
            } else {
                body.to_string()
            }
        }
    }
}

/// Safe on a truncated lexeme: [`crate::parser::lexeme_body`] answers the
/// input unchanged rather than panicking.
fn newspeak3_string_value(text: &str) -> String {
    if text.starts_with('"') {
        crate::parser::lexeme_body(text).to_string()
    } else {
        crate::parser::lexeme_body(text).replace("''", "'")
    }
}

fn newspeak3_symbol_value(text: &str) -> String {
    let body = text.trim_prefix('#');
    if body.starts_with('\'') {
        crate::parser::lexeme_body(body).replace("''", "'")
    } else {
        body.to_string()
    }
}

/// A NewspeakNext string's text between its quotes with each escape read
/// as the character it names. The editor's recovered module holds strings
/// the lexer refused, so an escape no rule takes is kept as written rather
/// than read or panicked on.
fn unescaped(body: &str) -> String {
    let mut value = String::with_capacity(body.len());
    if unescape_into(&mut value, body) {
        value.push('\\');
    }
    value
}

/// `text` with each escape read appended to `value`, and whether `text`
/// ends in a `\\` that begins no escape, but for spaces and tabs, which in
/// a multi-line string's line is the continuation that joins it to the
/// next (`r[lex.next.string.continuation]`), left out of `value` with
/// those spaces and tabs.
fn unescape_into(value: &mut String, text: &str) -> bool {
    let mut rest = text;
    while let Some(backslash) = rest.find('\\') {
        value.push_str(&rest[..backslash]);
        let after = &rest[backslash + 1..];
        if after.bytes().all(is_indentation) {
            return true;
        }
        match escape_at(after) {
            Some((character, length)) => {
                value.push(character);
                rest = &after[length..];
            }
            None => {
                value.push('\\');
                rest = after;
            }
        }
    }
    value.push_str(rest);
    false
}

/// The character the escape at the start of `after`, the text after its
/// `\`, names and the bytes it takes, none where no escape stands there
/// (`r[lex.next.string.escape]`): `n`, `t`, `r`, `0`, `\`, `'` or `"`, or
/// `u{…}` of one to six hexadecimal digits of either case naming a Unicode
/// scalar value. The lexer reads escapes by this function, so that what it
/// takes and what the value reads are one decision.
pub(crate) fn escape_at(after: &str) -> Option<(char, usize)> {
    let simple = match after.as_bytes().first()? {
        b'n' => '\n',
        b't' => '\t',
        b'r' => '\r',
        b'0' => '\0',
        b'\\' => '\\',
        b'\'' => '\'',
        b'"' => '"',
        b'u' => return unicode_escape_at(after),
        _ => return None,
    };
    Some((simple, 1))
}

/// The most hexadecimal digits a `\u{…}` escape holds.
const MAXIMUM_ESCAPE_DIGITS: usize = 6;

/// `u{…}` at the start of `after` (`escape_at`). Its digits are read
/// greedily, so that seven digits are refused rather than read as six.
fn unicode_escape_at(after: &str) -> Option<(char, usize)> {
    let digits = after.strip_prefix("u{")?;
    let count = digits.bytes().take_while(u8::is_ascii_hexdigit).count();
    if count == 0 || count > MAXIMUM_ESCAPE_DIGITS || digits.as_bytes().get(count) != Some(&b'}') {
        return None;
    }
    let value = u32::from_str_radix(&digits[..count], 16).ok()?;
    // `char::from_u32` refuses a surrogate and a value past `10FFFF`, the
    // code points that are no Unicode scalar value.
    let character = char::from_u32(value)?;
    Some((character, "u{".len() + count + "}".len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: lex.string.single-quoted
    #[test]
    fn newspeak3_values_are_unchanged() {
        let three = Dialect::Newspeak3;
        assert_eq!(string_value("'it''s'", three), "it's");
        assert_eq!(string_value("\"a\"", three), "a");
        assert_eq!(string_value("\"\"", three), "");
        assert_eq!(string_value("'a\\nb'", three), "a\\nb");
        assert_eq!(string_value("'a\\nb'", three).chars().count(), 4);
        assert_eq!(symbol_value("#'a b'", three), "a b");
        assert_eq!(symbol_value("#'it''s'", three), "it's");
        assert_eq!(symbol_value("#foo:bar:", three), "foo:bar:");
    }

    // spec: lex.next.string
    // spec: lex.next.string.escape
    #[test]
    fn escapes_have_their_values() {
        let next = Dialect::NewspeakNext;
        assert_eq!(string_value(r"'\n'", next), "\n");
        assert_eq!(string_value(r#""\t""#, next), "\t");
        assert_eq!(string_value(r"'\r'", next), "\r");
        assert_eq!(string_value(r"'\0'", next), "\0");
        assert_eq!(string_value(r"'\\'", next), "\\");
        assert_eq!(string_value(r"'it\'s'", next), "it's");
        assert_eq!(string_value(r#""say \"hi\"""#, next), "say \"hi\"");
        assert_eq!(string_value(r#""'""#, next), "'");
        assert_eq!(string_value(r#"'"'"#, next), "\"");
        assert_eq!(string_value(r"'\u{41}'", next), "A");
        assert_eq!(string_value(r"'\u{1F600}'", next), "\u{1F600}");
        assert_eq!(string_value(r"'\u{1f600}'", next), "\u{1F600}");
        assert_eq!(string_value(r"'a\u{D7FF}b'", next), "a\u{D7FF}b");
        assert_eq!(string_value(r"'\u{E000}'", next), "\u{E000}");
        assert_eq!(string_value(r"'\u{10FFFF}'", next), "\u{10FFFF}");
        assert_eq!(string_value(r"'\u{000041}'", next), "A");
        assert_eq!(string_value(r#""""#, next), "");
        assert_eq!(string_value("'é𝔸'", next), "é𝔸");
    }

    /// The editor's recovered module holds tokens the lexer refused, whose
    /// values are read from their spellings too: an escape no rule takes
    /// stays as written, and nothing panics.
    // spec: lex.next.string.escape.invalid
    #[test]
    fn a_refused_spelling_has_a_value_and_no_panic() {
        let next = Dialect::NewspeakNext;
        assert_eq!(string_value(r"'\q'", next), r"\q");
        assert_eq!(string_value(r"'\u{D800}'", next), r"\u{D800}");
        assert_eq!(string_value(r"'\u{110000}'", next), r"\u{110000}");
        assert_eq!(string_value(r"'\u{1234567}'", next), r"\u{1234567}");
        assert_eq!(string_value(r"'\u{'", next), r"\u{");
        assert_eq!(string_value(r"'\'", next), r"\");
        assert_eq!(string_value("'", next), "'");
        assert_eq!(string_value("", next), "");
        assert_eq!(symbol_value("#", next), "");
        assert_eq!(symbol_value("#'", next), "'");
    }

    // spec: lex.next.symbol.quoted
    // spec: lex.next.string.escape
    #[test]
    fn a_quoted_symbol_takes_the_escapes() {
        let next = Dialect::NewspeakNext;
        assert_eq!(symbol_value("#'a b'", next), "a b");
        assert_eq!(symbol_value("#\"a b\"", next), "a b");
        assert_eq!(symbol_value(r"#'it\'s'", next), "it's");
        assert_eq!(symbol_value(r#"#"\u{41}\n""#, next), "A\n");
        assert_eq!(symbol_value("#foo:bar:", next), "foo:bar:");
        assert_eq!(symbol_value("#+", next), "+");
    }

    /// The lines of a multi-line string, `"""`, a line break, the lines
    /// and the closing `"""` on a line of its own.
    fn multi_line(lines: &[&str], closing_indentation: &str, line_break: &str) -> String {
        let mut text = String::from("\"\"\"");
        for line in lines {
            text.push_str(line_break);
            text.push_str(line);
        }
        text.push_str(line_break);
        text.push_str(closing_indentation);
        text.push_str("\"\"\"");
        text
    }

    // spec: lex.next.string.multi-line
    // spec: lex.next.string.indentation
    #[test]
    fn a_multi_line_string_takes_the_closing_indentation() {
        let next = Dialect::NewspeakNext;
        let text = multi_line(&["    a", "      b"], "    ", "\n");
        assert_eq!(string_value(&text, next), "a\n  b");
        let text = multi_line(&["\t\ta", "\t\t\tb"], "\t\t", "\n");
        assert_eq!(string_value(&text, next), "a\n\tb");
        assert_eq!(string_value(&multi_line(&["a"], "", "\n"), next), "a");
        assert_eq!(string_value(&multi_line(&[], "  ", "\n"), next), "");
        assert_eq!(
            string_value(&multi_line(&["  a  "], "  ", "\n"), next),
            "a  "
        );
    }

    // spec: lex.next.string.indentation
    #[test]
    fn a_blank_line_needs_no_indentation() {
        let next = Dialect::NewspeakNext;
        let text = multi_line(&["    a", "", "  ", "      ", "    b"], "    ", "\n");
        assert_eq!(string_value(&text, next), "a\n\n\n  \nb");
        assert_eq!(string_value(&multi_line(&[""], "  ", "\n"), next), "");
    }

    // spec: lex.next.string.line-ending
    #[test]
    fn every_line_break_is_a_line_feed() {
        let next = Dialect::NewspeakNext;
        let lines = ["  a", "    b", "", "  c"];
        let expected = "a\n  b\n\nc";
        for line_break in ["\n", "\r\n", "\r"] {
            assert_eq!(
                string_value(&multi_line(&lines, "  ", line_break), next),
                expected,
                "{line_break:?}"
            );
        }
        // An escape writes a carriage return all the same.
        assert_eq!(
            string_value(&multi_line(&["a\\rb"], "", "\r\n"), next),
            "a\rb"
        );
    }

    // spec: lex.next.string.continuation
    #[test]
    fn a_backslash_before_a_line_break_joins_the_lines() {
        let next = Dialect::NewspeakNext;
        for line_break in ["\n", "\r\n", "\r"] {
            let text = multi_line(&["  a \\", "    b\\", "  c"], "  ", line_break);
            assert_eq!(string_value(&text, next), "a   bc", "{line_break:?}");
        }
        // Spaces and tabs between the `\\` and the line break are the
        // continuation's, and go with it.
        for line_break in ["\n", "\r\n", "\r"] {
            let text = multi_line(&["  a\\ ", "  b"], "  ", line_break);
            assert_eq!(string_value(&text, next), "ab", "{line_break:?}");
            let text = multi_line(&["  a \\ \t", "    b"], "  ", line_break);
            assert_eq!(string_value(&text, next), "a   b", "{line_break:?}");
        }
        // A continuation before a blank line joins that line.
        let text = multi_line(&["  a\\", "", "  b"], "  ", "\n");
        assert_eq!(string_value(&text, next), "a\nb");
        let text = multi_line(&["  a\\", ""], "  ", "\n");
        assert_eq!(string_value(&text, next), "a");
        // An escaped `\\` before a space is no continuation.
        let text = multi_line(&["  a\\\\ "], "  ", "\n");
        assert_eq!(string_value(&text, next), "a\\ ");
    }

    // spec: lex.next.string.multi-line
    // spec: lex.next.string.escape
    #[test]
    fn quotes_stand_freely_inside() {
        let next = Dialect::NewspeakNext;
        let text = multi_line(&[r#"  " "" \""" \u{41}"#], "  ", "\n");
        assert_eq!(string_value(&text, next), r#"" "" """ A"#);
    }

    /// The editor's recovered module holds the multi-line strings the
    /// lexer refused, whose values are read without a panic.
    // spec: lex.next.string.multi-line
    #[test]
    fn a_refused_multi_line_spelling_has_a_value() {
        let next = Dialect::NewspeakNext;
        assert_eq!(string_value("\"\"\"", next), "");
        assert_eq!(string_value("\"\"\"\n  a", next), "  a");
        assert_eq!(string_value("\"\"\"\n  a\n b\n  \"\"\"", next), "a\n b");
        assert_eq!(string_value("\"\"\"\n  a \"\"\"", next), "  a \"\"\"");
        // A continuation before the closing line joins nothing.
        assert_eq!(string_value("\"\"\"\n  a\\\n  \"\"\"", next), "a");
    }

    // spec: lex.next.string.raw
    #[test]
    fn a_raw_string_is_what_stands_between_its_delimiters() {
        let next = Dialect::NewspeakNext;
        assert_eq!(string_value(r"r'C:\temp'", next), r"C:\temp");
        assert_eq!(string_value(r#"r"\(x)\n""#, next), r"\(x)\n");
        assert_eq!(string_value(r##"r#"say "hi""#"##, next), r#"say "hi""#);
        assert_eq!(string_value(r###"r##"a"#b"##"###, next), r##"a"#b"##);
        assert_eq!(string_value("r''", next), "");
    }

    // spec: lex.next.string.raw.multi-line
    // spec: lex.next.string.indentation
    #[test]
    fn a_raw_multi_line_string_reads_its_lines_as_they_stand() {
        let next = Dialect::NewspeakNext;
        let mut text = String::from("r");
        text.push_str(&multi_line(&["  a\\", "    \\n", "", "  b"], "  ", "\r\n"));
        assert_eq!(string_value(&text, next), "a\\\n  \\n\n\nb");
        let text = "r#\"\"\"\n  a \"\"\" b\n  \"\"\"#";
        assert_eq!(string_value(text, next), "a \"\"\" b");
    }

    /// The editor's recovered module holds the raw strings the lexer
    /// refused, whose values are read without a panic.
    // spec: lex.next.string.raw
    #[test]
    fn a_refused_raw_spelling_has_a_value() {
        let next = Dialect::NewspeakNext;
        assert_eq!(string_value("r'", next), "");
        assert_eq!(string_value("r'ab", next), "ab");
        assert_eq!(string_value("r#\"a\n", next), "a\n");
        assert_eq!(string_value("r#\"\"\"", next), "");
        assert_eq!(string_value("r\"\"\"\n  a", next), "  a");
    }
}
