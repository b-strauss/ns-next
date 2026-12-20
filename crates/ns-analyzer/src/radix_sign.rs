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
//! A NewspeakNext module has the same mistake -- a radix number never
//! follows a sign there either -- and its own spelling of the number
//! meant: a prefixed number after a sign, `-0x1F`, one token
//! (`r[lex.next.number.prefix]`), which the editor has nothing to say
//! about. So the fix writes that spelling where the radix has a prefix,
//! 16, 8 or 2, `-0x1F`, `- 0x1F` after an operand, and the radix number's
//! own elsewhere, `36r-Z`. The digits may hold the separators
//! `r[lex.next.number.separator]` allows, and the fix keeps them, `-16rF_F`
//! written `-0xF_F` and `-3_6rZ` written `3_6r-Z`.
//!
//! A warning with its fix rather than a hint: a hint's fix keeps what the
//! program does (`hints/`), and this one changes a send that fails into
//! the number it was meant to be. Found on the lexer's tokens, so a file
//! with other errors gets it too.

use ns_syntax::Span;
use ns_syntax::ast::Dialect;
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
    /// Whether the `-` is a binary selector, an operand ending before it.
    pub binary: bool,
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
        if self.binary {
            &self.written[1..r_position]
        } else {
            &self.written[..r_position]
        }
    }
}

/// Every `-<radix>r<digits>` in `tokens`, the lexer's tokens of `text`:
/// a negative integer immediately followed by an identifier that is `r`
/// and the digits of a valid number in that radix, so that the fix yields
/// a number the lexer reads. The tokens are read in the dialect `text`
/// selects, in which the digits are judged: NewspeakNext's may hold
/// separators.
pub fn radix_signs(tokens: &[Token], text: &str) -> Vec<RadixSign> {
    let separated = ns_syntax::lexer::dialect_of(text) == Dialect::NewspeakNext;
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
        if !valid_radix_number(radix_text, digits, separated) {
            continue;
        }
        // Where an operand ends just before, the `-` is a binary selector.
        let binary = index
            .checked_sub(1)
            .and_then(|previous| tokens.get(previous))
            .is_some_and(|previous| ends_an_operand(*previous, text_of(previous), separated));
        let written = format!("-{radix_text}r{digits}");
        // NewspeakNext writes a negative number of radix 16, 8 or 2 with
        // its base prefix after the sign, the one spelling of it a sign may
        // precede; the radix's own separators go with the radix.
        let prefix = if separated {
            base_prefix(&radix_text.replace('_', ""))
        } else {
            None
        };
        let unsigned = match prefix {
            Some(prefix) => format!("{prefix}{digits}"),
            None => format!("{radix_text}r{digits}"),
        };
        let meant = match (binary, prefix) {
            (true, _) => format!("- {unsigned}"),
            (false, Some(_)) => format!("-{unsigned}"),
            (false, None) => format!("{radix_text}r-{digits}"),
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
            binary,
        });
    }
    found
}

/// NewspeakNext's base prefix for `radix`, without separators: `0x`, `0o`
/// or `0b` for 16, 8 and 2 (`r[lex.next.number.prefix]`), none for
/// another radix.
fn base_prefix(radix: &str) -> Option<&'static str> {
    match radix {
        "16" => Some("0x"),
        "8" => Some("0o"),
        "2" => Some("0b"),
        _ => None,
    }
}

/// Whether `radix` is a radix the lexer takes, 2 to 36, and `digits` one
/// or more digits and uppercase letters each less than it; where
/// `separated`, as in NewspeakNext, each may hold a `_` between two of its
/// digits, one at a time (`r[lex.next.number.separator]`).
fn valid_radix_number(radix: &str, digits: &str, separated: bool) -> bool {
    if !separated_run(radix, separated, |digit| digit.is_ascii_digit()) {
        return false;
    }
    let Ok(radix) = radix.replace('_', "").parse::<u32>() else {
        return false;
    };
    (2..=36).contains(&radix)
        && separated_run(digits, separated, |digit| {
            (digit.is_ascii_digit() || digit.is_ascii_uppercase())
                && digit.to_digit(36).is_some_and(|value| value < radix)
        })
}

/// Whether `run` is one or more characters `is_digit` holds of, a single
/// `_` between two of them where `separated`.
fn separated_run(run: &str, separated: bool, is_digit: impl Fn(char) -> bool) -> bool {
    if !separated && run.contains('_') {
        return false;
    }
    run.split('_')
        .all(|part| !part.is_empty() && part.chars().all(&is_digit))
}

/// Whether `token`, which spells `written`, ends an operand, after which
/// a `-` is a binary selector rather than a sign, as the parser splits a
/// negative number there (`r[lex.number.sign]`). In NewspeakNext
/// (`next`) an identifier may be the reserved word `return`, which begins
/// a return statement (`r[syntax.next.return]`) and ends nothing: its
/// expression follows. Its other reserved words that lex as identifiers,
/// `self`, `super`, `true`, `false` and `nil`, are operands, and `outer`
/// and the contextual words never stand right before a number where the
/// grammar reads them as such, so a name's answer holds for them.
fn ends_an_operand(token: Token, written: &str, next: bool) -> bool {
    if next && token.kind == TokenKind::Identifier && written == "return" {
        return false;
    }
    matches!(
        token.kind,
        TokenKind::Identifier
            | TokenKind::Number
            | TokenKind::String
            | TokenKind::StringTail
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

    /// An interpolated string's tail ends an operand as a string does, so
    /// that a `-` after it is a binary selector; its head and middle end
    /// none, an interpolation's expression following them.
    // spec: lex.next.string.interpolation
    #[test]
    fn a_minus_after_an_interpolated_string_is_a_binary_selector() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              public method value: x {
                return 'a\\(x)' -16r1F.
              }
            }
        "};
        let signs = signs_of(text);
        assert_eq!(signs.len(), 1);
        assert_eq!(signs[0].meant, "- 0x1F");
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

    /// NewspeakNext has the mistake too, and the fix writes its own
    /// spelling of the number meant: the base prefix after the sign for a
    /// radix that has one, the radix number's sign after its `r` for
    /// another, the digits' separators kept either way.
    // spec: lex.next.number.separator
    // spec: lex.next.number.prefix
    #[test]
    fn a_newspeaknext_radix_number_is_written_in_its_dialect_with_its_separators() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              public method values {
                return [-1_6rFF. -16rF_F. -8r17. -2r1_01. -3_6rZ]
              }
            }
        "};
        let signs = signs_of(text);
        let meant: Vec<&str> = signs.iter().map(|sign| sign.meant.as_str()).collect();
        assert_eq!(meant, ["-0xFF", "-0xF_F", "-0o17", "-0b1_01", "3_6r-Z"]);
        assert_eq!(
            signs[0].message(),
            "`-1_6rFF` is not a radix number: a radix number's sign follows its `r`, so this sends `rFF` to -1_6; write `-0xFF`"
        );
        let mut result = text.to_string();
        for sign in signs.iter().rev() {
            result = apply(&result, &sign.edits);
        }
        assert!(
            result.contains("return [-0xFF. -0xF_F. -0o17. -0b1_01. 3_6r-Z]"),
            "{result}"
        );
        assert!(ns_syntax::parse(&result).is_ok());
        assert!(signs_of(&result).is_empty());
    }

    /// After an operand the `-` is a binary selector in NewspeakNext too,
    /// and the fix writes the prefixed number after it, apart.
    // spec: lex.next.number.prefix
    // spec: lex.number.sign
    #[test]
    fn a_newspeaknext_minus_after_an_operand_gets_the_prefixed_number() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              public method value: x {
                return x -16r1F
              }
            }
        "};
        let signs = signs_of(text);
        assert_eq!(signs.len(), 1);
        assert_eq!(signs[0].meant, "- 0x1F");
        assert!(signs[0].message().contains("sends `r1F` to 16;"));
        let result = fixed(text);
        assert!(result.contains("return x - 0x1F"), "{result}");
        assert!(ns_syntax::parse(&result).is_ok());
        let octal = indoc! {"
            NewspeakNext
            class Module {} {
              public method value: x {
                return x -8r17
              }
            }
        "};
        let result = fixed(octal);
        assert!(result.contains("return x - 0o17"), "{result}");
        assert!(ns_syntax::parse(&result).is_ok());
    }

    /// NewspeakNext's `return` begins a statement and ends no operand, so
    /// a `-` after it is a sign, and the fix writes the negative number --
    /// as after Newspeak3's `^` -- which reads back.
    // spec: syntax.next.return
    // spec: lex.next.number.prefix
    #[test]
    fn a_newspeaknext_minus_after_return_is_a_sign() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              public method value {
                return -16rFF.
              }

              public method other {
                return -36rZ
              }
            }
        "};
        let signs = signs_of(text);
        let meant: Vec<&str> = signs.iter().map(|sign| sign.meant.as_str()).collect();
        assert_eq!(meant, ["-0xFF", "36r-Z"]);
        assert!(signs[0].message().contains("sends `rFF` to -16;"));
        let mut result = text.to_string();
        for sign in signs.iter().rev() {
            result = apply(&result, &sign.edits);
        }
        assert!(result.contains("return -0xFF."), "{result}");
        assert!(result.contains("return 36r-Z"), "{result}");
        assert!(ns_syntax::parse(&result).is_ok());
        assert!(signs_of(&result).is_empty());
    }

    // spec: lex.next.number.separator
    // spec: lex.next.number.prefix
    #[test]
    fn a_newspeaknext_negative_prefixed_number_or_misplaced_separator_gets_no_warning() {
        let text = indoc! {"
            NewspeakNext
            class Module {} {
              public method values {
                return [-0x1F. -0b1_0. -16rF__F. -16rF_. -1__6rF]
              }
            }
        "};
        assert!(signs_of(text).is_empty());
    }

    // spec: lex.next.number.separator
    #[test]
    fn a_newspeak3_radix_number_holds_no_separator() {
        let text = indoc! {"
            class Module = () (
              public values = (
                ^{-16rF_F}
              )
            )
        "};
        assert!(signs_of(text).is_empty());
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
