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
        Dialect::NewspeakNext => unescaped(crate::parser::lexeme_body(text)),
    }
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
    let mut rest = body;
    while let Some(backslash) = rest.find('\\') {
        value.push_str(&rest[..backslash]);
        let after = &rest[backslash + 1..];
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
    value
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
}
