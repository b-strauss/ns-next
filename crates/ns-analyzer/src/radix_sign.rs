//! A negative radix number written with a leading `-`, `-16r1F`: the
//! specification's grammar puts a radix number's sign after its `r`
//! (§5.1.1, `r[lex.number.radix]`), so `-16r1F` is the number `-16` sent
//! the unary message `r1F`, which nothing understands, and the mistake
//! shows only when the program runs. Primordial Soup and the canonical
//! implementation both read `-16r1F` as a number, so code written for them
//! meets this. The editor warns at once and offers the spelling meant:
//! `16r-1F` where a literal stands, `- 16r1F` where the `-` is a binary
//! selector, as in `x -16r1F`, which the parser reads as `x - (16 r1F)`.
//!
//! A warning with its fix rather than a hint: a hint's fix keeps what the
//! program does (`hints/`), and this one changes a send that fails into
//! the number it was meant to be. Found on the lexer's tokens, so a file
//! with other errors gets it too.

use ns_syntax::Span;
use ns_syntax::token::{Token, TokenKind};

use crate::hints::Edit;

/// One `-<radix>r<digits>` the editor warns at, with its fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadixSign {
    /// The text from the `-` to the end of the identifier, `-16r1F`.
    pub span: Span,
    /// What the source writes there.
    pub written: String,
    /// The spelling the fix writes.
    pub meant: String,
    /// The fix: `written` replaced by `meant`.
    pub edits: Vec<Edit>,
}

impl RadixSign {
    /// The diagnostic's code.
    pub fn code(&self) -> &'static str {
        "radix-sign"
    }

    /// What the editor says at the text.
    pub fn message(&self) -> String {
        format!(
            "`{}` is not a radix number: a radix number's sign follows its `r`, so this sends `{}` to {}; write `{}`",
            self.written,
            self.selector(),
            self.receiver(),
            self.meant
        )
    }

    /// The quick fix's title.
    pub fn title(&self) -> String {
        format!("Write `{}`", self.meant)
    }

    /// The unary selector the source sends, `r1F`.
    fn selector(&self) -> &str {
        let r_position = self.written.find('r').unwrap_or(self.written.len());
        &self.written[r_position..]
    }

    /// The number the selector is sent to, as the parser reads it.
    fn receiver(&self) -> &str {
        let r_position = self.written.find('r').unwrap_or(self.written.len());
        if self.meant.starts_with('-') {
            &self.written[1..r_position]
        } else {
            &self.written[..r_position]
        }
    }
}

/// Every `-<radix>r<digits>` in `tokens`, the lexer's tokens of `text`:
/// a negative integer immediately followed by an identifier that is `r`
/// and the digits of a valid number in that radix, so that the fix yields
/// a number the lexer reads.
pub fn radix_signs(tokens: &[Token], text: &str) -> Vec<RadixSign> {
    let text_of = |token: &Token| &text[token.span.start as usize..token.span.end as usize];
    let mut found = Vec::new();
    for (index, pair) in tokens.windows(2).enumerate() {
        let (number, identifier) = (&pair[0], &pair[1]);
        if number.kind != TokenKind::Number
            || identifier.kind != TokenKind::Identifier
            || identifier.span.start != number.span.end
        {
            continue;
        }
        let Some(radix_text) = text_of(number).strip_prefix('-') else {
            continue;
        };
        let Some(digits) = text_of(identifier).strip_prefix('r') else {
            continue;
        };
        if !valid_radix_number(radix_text, digits) {
            continue;
        }
        // Where an operand ends just before, the `-` is a binary selector.
        let binary = index
            .checked_sub(1)
            .and_then(|previous| tokens.get(previous))
            .is_some_and(|previous| ends_an_operand(previous.kind));
        let written = format!("-{radix_text}r{digits}");
        let meant = if binary {
            format!("- {radix_text}r{digits}")
        } else {
            format!("{radix_text}r-{digits}")
        };
        let span = Span::new(number.span.start, identifier.span.end);
        found.push(RadixSign {
            span,
            edits: vec![Edit {
                span,
                text: meant.clone(),
            }],
            written,
            meant,
        });
    }
    found
}

/// Whether `radix` is a radix the lexer takes, 2 to 36, and `digits` one
/// or more digits and uppercase letters each less than it.
fn valid_radix_number(radix: &str, digits: &str) -> bool {
    if radix.is_empty() || !radix.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let Ok(radix) = radix.parse::<u32>() else {
        return false;
    };
    (2..=36).contains(&radix)
        && !digits.is_empty()
        && digits.chars().all(|digit| {
            (digit.is_ascii_digit() || digit.is_ascii_uppercase())
                && digit.to_digit(36).is_some_and(|value| value < radix)
        })
}

/// Whether a token of `kind` ends an operand, after which a `-` is a
/// binary selector rather than a sign.
fn ends_an_operand(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::Number
            | TokenKind::String
            | TokenKind::Symbol
            | TokenKind::RightParenthesis
            | TokenKind::RightBracket
            | TokenKind::RightBrace
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hints::apply;
    use indoc::indoc;

    fn signs_of(text: &str) -> Vec<RadixSign> {
        let parsed = ns_syntax::parse_for_editor(text);
        radix_signs(&parsed.tokens, text)
    }

    fn fixed(text: &str) -> String {
        let signs = signs_of(text);
        assert_eq!(signs.len(), 1, "one warning in:\n{text}");
        apply(text, &signs[0].edits)
    }

    #[test]
    fn a_leading_minus_on_a_radix_number_is_written_after_the_r() {
        let text = indoc! {"
            class Module = () (
              public value = (
                ^-16r1F.
              )
            )
        "};
        let signs = signs_of(text);
        assert_eq!(signs.len(), 1);
        assert_eq!(signs[0].written, "-16r1F");
        assert_eq!(signs[0].meant, "16r-1F");
        assert_eq!(
            signs[0].message(),
            "`-16r1F` is not a radix number: a radix number's sign follows its `r`, so this sends `r1F` to -16; write `16r-1F`"
        );
        let result = fixed(text);
        assert!(result.contains("^16r-1F."), "{result}");
        assert!(ns_syntax::parse(&result).is_ok());
        assert!(signs_of(&result).is_empty());
    }

    #[test]
    fn a_minus_after_an_operand_is_a_binary_selector_and_gets_a_space() {
        let text = indoc! {"
            class Module = () (
              public value: x = (
                ^x -16r1F.
              )
            )
        "};
        let signs = signs_of(text);
        assert_eq!(signs.len(), 1);
        assert_eq!(signs[0].meant, "- 16r1F");
        assert!(signs[0].message().contains("sends `r1F` to 16;"));
        let result = fixed(text);
        assert!(result.contains("^x - 16r1F."), "{result}");
        assert!(ns_syntax::parse(&result).is_ok());
    }

    #[test]
    fn a_keyword_argument_is_a_literal_position() {
        let text = indoc! {"
            class Module = () (
              public value: x = (
                ^x max: -2r101.
              )
            )
        "};
        let result = fixed(text);
        assert!(result.contains("max: 2r-101."), "{result}");
        assert!(ns_syntax::parse(&result).is_ok());
    }

    #[test]
    fn what_is_no_radix_number_after_the_fix_gets_no_warning() {
        let text = indoc! {"
            class Module = () (
              public values: x = (
                ^{-16 r1F. -16rest. -37r1. -2r12. -16r1f. 16r-1F. -16. x -16 rx}
              )
            )
        "};
        assert!(signs_of(text).is_empty());
    }
}
