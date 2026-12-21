//! The lexer's tokens as JSON, for the JetBrains plugin's comparison of its
//! own lexer against this one (`docs/design/editor-support.md`, "Testing").

use ns_syntax::{CommentKind, Metadata, Span, TokenKind};

/// `text`'s dialect, as the lexer decides it before the first token
/// (`ns_syntax::lexer::dialect_of`), its tokens, lexed in that dialect, with
/// UTF-16 offsets and UTF-8 byte offsets, `EndOfInput`
/// left out, its comments the same way, each with its kind and whether
/// `ns-syntax` reads it as a metadata comment (`Metadata::read`), the
/// number of lexer diagnostics, and the refusals: each lexer diagnostic's
/// rule and the byte offset it stands at. The plugin's comparison reads
/// the UTF-16 offsets, its editor's; the formal model's runner reads the
/// bytes and the refusals, since the model's lexer counts bytes and
/// refuses under the book's rules. The caller adds the file name.
/// A source longer than a span can address is refused with the message of
/// the diagnostic `ns_syntax::lex` would answer, before it is lexed: its
/// offsets would wrap. The lexer is run directly rather than through
/// `lex`, which keeps no tokens of a file with lexer errors, and the
/// plugin's comparison needs them.
pub fn dump(text: &str) -> Result<serde_json::Value, String> {
    check_length(text.len())?;
    let dialect = ns_syntax::lexer::dialect_of(text);
    let lexed = ns_syntax::lexer::Lexer::new(text, dialect).run_keeping_comments();
    let (tokens, diagnostics) = (lexed.tokens, lexed.diagnostics);
    // UTF-16 offsets of every byte offset a token starts or ends at, by one
    // pass over the text rather than one per token.
    let mut utf16_at = vec![0u32; text.len() + 1];
    let mut units = 0u32;
    for (byte_offset, character) in text.char_indices() {
        for element in utf16_at
            .iter_mut()
            .skip(byte_offset)
            .take(character.len_utf8())
        {
            *element = units;
        }
        units += u32::try_from(character.len_utf16())
            .expect("internal: a character is at most two UTF-16 units");
    }
    utf16_at[text.len()] = units;
    let entries: Vec<serde_json::Value> = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .map(|token| {
            serde_json::json!({
                "kind": format!("{:?}", token.kind),
                "start": utf16_at[token.span.start as usize],
                "end": utf16_at[token.span.end as usize],
                "bytes": [token.span.start, token.span.end],
            })
        })
        .collect();
    let comments: Vec<serde_json::Value> = lexed
        .comments
        .iter()
        .flat_map(|comment| comment_entries(text, comment.kind, comment.span))
        .map(|(kind, start, end, metadata)| {
            serde_json::json!({
                "kind": kind,
                "start": utf16_at[start],
                "end": utf16_at[end],
                "bytes": [start, end],
                "metadata": metadata,
            })
        })
        .collect();
    let refusals: Vec<serde_json::Value> = diagnostics
        .iter()
        .map(|diagnostic| {
            serde_json::json!({"rule": diagnostic.rule, "bytes": diagnostic.span.start})
        })
        .collect();
    Ok(serde_json::json!({
        "dialect": crate::syntax_dump::dialect_json(dialect),
        "tokens": entries,
        "comments": comments,
        "diagnostics": diagnostics.len(),
        "refusals": refusals,
    }))
}

/// The entries of one of `ns-syntax`'s comments: its kind's name, its
/// byte offsets and whether it is a metadata comment. A block comment is
/// one entry, its metadata bit `Metadata::read`'s. A line comment the
/// lexer merged with the `///` lines after it into one block
/// (`continues_line_block`) is one entry a line, each from its `///` to
/// its line break, as the lexer read the lines before merging them: the
/// formal model and the plugin's lexer read a `///` line as a comment of
/// its own, so that each line's bytes are compared rather than only the
/// block's ends. A line that does not begin with `///` past its
/// indentation is dumped as it stands, so that a merge across anything
/// but whitespace shows as a difference instead of being hidden.
fn comment_entries(
    text: &str,
    kind: CommentKind,
    span: Span,
) -> Vec<(&'static str, usize, usize, bool)> {
    let (start, end) = (span.start as usize, span.end as usize);
    match kind {
        CommentKind::Block => vec![("Block", start, end, Metadata::read(span, text).is_some())],
        CommentKind::Line => {
            let bytes = text.as_bytes();
            let mut entries = Vec::new();
            let mut line_start = start;
            while line_start <= end {
                let line_end = bytes[line_start..end]
                    .iter()
                    .position(|&byte| byte == b'\n' || byte == b'\r')
                    .map_or(end, |length| line_start + length);
                let indentation = bytes[line_start..line_end]
                    .iter()
                    .take_while(|byte| byte.is_ascii_whitespace())
                    .count();
                entries.push(("Line", line_start + indentation, line_end, false));
                if line_end == end {
                    break;
                }
                // Past the line break, a carriage return and a line feed
                // together one.
                line_start = if bytes[line_end] == b'\r' && bytes.get(line_end + 1) == Some(&b'\n')
                {
                    line_end + 2
                } else {
                    line_end + 1
                };
            }
            entries
        }
    }
}

/// `dump`'s refusal of a source of `length` bytes, apart so that it can be
/// tested without a source of 4 GiB.
fn check_length(length: usize) -> Result<(), String> {
    match ns_syntax::source_too_long(length) {
        Some(diagnostic) => Err(diagnostic.message),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens' `[start, end]` byte offsets.
    fn bytes(dumped: &serde_json::Value) -> Vec<(u64, u64)> {
        dumped["tokens"]
            .as_array()
            .expect("the tokens")
            .iter()
            .map(|token| {
                let offset = |index: usize| token["bytes"][index].as_u64().expect("a byte offset");
                (offset(0), offset(1))
            })
            .collect()
    }

    // spec: lex.source
    #[test]
    fn tokens_are_dumped_with_utf16_and_byte_offsets() {
        let dumped = dump("'ä' foo:").expect("a short source is dumped");
        assert_eq!(
            dumped,
            serde_json::json!({
                "dialect": "Newspeak3",
                "tokens": [
                    {"kind": "String", "start": 0, "end": 3, "bytes": [0, 4]},
                    {"kind": "Keyword", "start": 4, "end": 8, "bytes": [5, 9]},
                ],
                "comments": [],
                "diagnostics": 0,
                "refusals": [],
            })
        );
    }

    /// The dialect is dumped as the lexer decides it before the first
    /// token, a comment before the language id passed over.
    // spec: lex.next.dialect
    #[test]
    fn the_dialect_is_dumped() {
        for (source, dialect) in [
            ("/// a\nNewspeakNext class A = () ()", "NewspeakNext"),
            ("Newspeak3 class A = () ()", "Newspeak3"),
            ("class A = () ()", "Newspeak3"),
        ] {
            let dumped = dump(source).expect("dumped");
            assert_eq!(dumped["dialect"], dialect, "{source:?}");
        }
    }

    /// Every comment is dumped with its kind, its offsets and whether
    /// `Metadata::read` reads it as metadata: a block of `///` lines one
    /// entry a line, each from its `///` past the indentation to its line
    /// break; and a block comment a metadata comment only where its tag
    /// follows `lex.whitespace`'s characters, a no-break space being
    /// none of them but a tag's character.
    // spec: lex.comment.block
    // spec: lex.comment.line
    // spec: lex.comment.metadata
    // spec: lex.whitespace
    #[test]
    fn comments_are_dumped_with_their_metadata_bit() {
        let dumped = dump("/// a \n  /// é\r\n(* :t: x *) (*\u{a0}:t: x*) (*:t\u{a0}u: x*)")
            .expect("dumped");
        let comments: Vec<(String, u64, u64, u64, bool)> = dumped["comments"]
            .as_array()
            .expect("the comments")
            .iter()
            .map(|comment| {
                let offset =
                    |index: usize| comment["bytes"][index].as_u64().expect("a byte offset");
                (
                    comment["kind"].as_str().expect("a kind").to_string(),
                    offset(0),
                    offset(1),
                    comment["start"].as_u64().expect("a UTF-16 offset"),
                    comment["metadata"].as_bool().expect("a metadata bit"),
                )
            })
            .collect();
        let entry = |kind: &str, start, end, utf16_start, metadata| {
            (kind.to_string(), start, end, utf16_start, metadata)
        };
        assert_eq!(
            comments,
            [
                entry("Line", 0, 6, 0, false),
                entry("Line", 9, 15, 9, false),
                entry("Block", 17, 28, 16, true),
                entry("Block", 29, 40, 28, false),
                entry("Block", 41, 53, 39, true),
            ]
        );
    }

    /// A character outside ASCII in a comment or a string counts its
    /// UTF-8 bytes, so the identifier after it stands where the model's
    /// lexer, which counts bytes, puts it; `𝔸` takes two UTF-16 units and
    /// four bytes.
    // spec: lex.source
    // spec: lex.comment.block
    // spec: lex.comment.line
    // spec: lex.string.double-quoted
    #[test]
    fn a_character_outside_ascii_counts_its_bytes() {
        assert_eq!(bytes(&dump("(* é *) name").expect("dumped")), [(9, 13)]);
        assert_eq!(bytes(&dump("/// 𝔸\nname").expect("dumped")), [(9, 13)]);
        assert_eq!(
            bytes(&dump("\"é𝔸\" name").expect("dumped")),
            [(0, 8), (9, 13)]
        );
        let dumped = dump("'𝔸' name").expect("dumped");
        assert_eq!(dumped["tokens"][1]["start"], 5, "UTF-16 units");
        assert_eq!(bytes(&dumped), [(0, 6), (7, 11)]);
    }

    /// A carriage return, alone or before a line feed, is whitespace of one
    /// byte; a line comment ends before either.
    // spec: lex.whitespace
    // spec: lex.comment.line
    #[test]
    fn a_carriage_return_is_one_byte_of_whitespace() {
        assert_eq!(
            bytes(&dump("a\r\nb\rc").expect("dumped")),
            [(0, 1), (3, 4), (5, 6)]
        );
        assert_eq!(
            bytes(&dump("/// x\r\nb /// y\rc").expect("dumped")),
            [(7, 8), (15, 16)]
        );
    }

    /// The lexer is given the text as it was read, a byte-order mark
    /// included, and refuses the mark as a character outside ASCII that
    /// begins no token, at byte 0; the token after it stands at byte 3.
    // spec: lex.source
    #[test]
    fn a_byte_order_mark_is_refused_where_it_stands() {
        let dumped = dump("\u{FEFF}name").expect("dumped");
        assert_eq!(bytes(&dumped), [(3, 7)]);
        assert_eq!(dumped["tokens"][0]["start"], 1, "UTF-16 units");
        assert_eq!(
            dumped["refusals"],
            serde_json::json!([{"rule": "lex.source", "bytes": 0}])
        );
    }

    /// Each lexer diagnostic is counted and dumped as a refusal, under the
    /// book's rule, at its byte offset -- after a character outside ASCII,
    /// a byte offset beyond its UTF-16 one.
    // spec: lex.source
    // spec: lex.string.single-quoted
    // spec: lex.string.double-quoted
    // spec: lex.comment.block
    // spec: lex.assignment-refused
    // spec: lex.literal-array-refused
    // spec: lex.symbol
    #[test]
    fn lexer_diagnostics_are_counted_and_dumped_as_refusals() {
        let refused = |source: &str| {
            let dumped = dump(source).expect("a short source is dumped");
            assert_eq!(dumped["diagnostics"], 1, "{source}");
            let refusals = dumped["refusals"].as_array().expect("the refusals");
            assert_eq!(refusals.len(), 1, "{source}");
            (
                refusals[0]["rule"].as_str().expect("a rule").to_string(),
                refusals[0]["bytes"].as_u64().expect("a byte offset"),
            )
        };
        let expect = |source: &str, rule: &str, bytes: u64| {
            assert_eq!(refused(source), (rule.to_string(), bytes), "{source}");
        };
        expect("'é' 'open", "lex.string.single-quoted", 5);
        expect("'é' #'open", "lex.string.single-quoted", 6);
        expect("'é' \"open", "lex.string.double-quoted", 5);
        expect("'é' (* open", "lex.comment.block", 5);
        expect("'é' a:= 1", "lex.assignment-refused", 6);
        expect("'é' #(1)", "lex.literal-array-refused", 5);
        expect("'é' # x", "lex.symbol", 5);
        expect("'é' é", "lex.source", 5);
    }

    /// The longest source a span addresses is dumped; one byte more is
    /// refused with `ns_syntax::lex`'s message, before any lexing.
    #[test]
    fn a_source_past_four_gibibytes_is_refused() {
        let longest = u32::MAX as usize;
        assert_eq!(check_length(longest), Ok(()));
        assert_eq!(
            check_length(longest + 1),
            Err(
                "source too long: 4294967296 bytes, more than the 4294967295 a source may have"
                    .to_string()
            )
        );
    }
}
