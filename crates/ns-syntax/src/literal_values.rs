//! The value a string or symbol token's spelling denotes, decided in one
//! place by dialect, so that a dialect's escapes are one arm here and no
//! parser production decodes a spelling of its own.

use crate::ast::Dialect;

/// A string literal's value, over the spelling of a token the lexer accepted.
///
/// Newspeak3: a single-quoted string un-doubles `''`, and a double-quoted one
/// has no escape at all (`lexer::lex_double_quoted_string`). NewspeakNext's
/// strings still lex as Newspeak3's, so its arm decodes them so.
pub fn string_value(text: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::Newspeak3 => newspeak3_string_value(text),
        Dialect::NewspeakNext => newspeak3_string_value(text),
    }
}

/// A symbol literal's value, over the spelling of a token the lexer accepted:
/// `#name`, `#binary` or `#` and a quoted string, whose value is the
/// string's. NewspeakNext's arm is Newspeak3's until NewspeakNext's strings
/// come, as `string_value`'s is.
pub fn symbol_value(text: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::Newspeak3 => newspeak3_symbol_value(text),
        Dialect::NewspeakNext => newspeak3_symbol_value(text),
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

#[cfg(test)]
mod tests {
    use super::*;

    // spec: lex.string.single-quoted
    #[test]
    fn newspeak3_values_are_unchanged() {
        for dialect in [Dialect::Newspeak3, Dialect::NewspeakNext] {
            assert_eq!(string_value("'it''s'", dialect), "it's");
            assert_eq!(string_value("\"a\"", dialect), "a");
            assert_eq!(string_value("\"\"", dialect), "");
            assert_eq!(string_value("'a\\nb'", dialect), "a\\nb");
            assert_eq!(string_value("'a\\nb'", dialect).chars().count(), 4);
            assert_eq!(symbol_value("#'a b'", dialect), "a b");
            assert_eq!(symbol_value("#'it''s'", dialect), "it's");
            assert_eq!(symbol_value("#foo:bar:", dialect), "foo:bar:");
        }
    }
}
