//! The book's grammar and lexical blocks, generated from the formal
//! model (`docs/design/formal-model.md`, "The book"): the formal model's
//! `generate-grammar` prints, for every rule of the grammar chapter and
//! of the lexical chapter with productions, a region between
//! `<!-- generated: <rule> -->` and `<!-- end generated -->` -- for the
//! grammar the relation's constructors and the PEG as the table states
//! it, for the lexical structure the productions as the model's data
//! states them -- and the chapters hold the same regions, committed, so
//! that `cargo xtask spec` and mdBook build the book without Lean. A
//! `lex.` rule's region belongs to the lexical chapter, every other to
//! the grammar chapter. The `lean` group checks that every region of
//! each chapter is the model's, failing naming each that differs, each
//! the chapter has that the model does not and each the model prints
//! that the chapter lacks, and that neither chapter holds a block of
//! productions nothing checks: each region stands under its own rule's
//! `r[<rule>]` line, and no code block stands outside a region but one
//! of the lexical chapter's four tables (`TABLES`), each once, which
//! `ns-syntax`'s tests read and hold to the code, the blocks read by
//! `pulldown-cmark` as mdBook reads the book; `cargo xtask
//! grammar-blocks` writes them.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use std::path::Path;
use std::process::Command;

/// The grammar chapter, relative to the repository's root.
pub const GRAMMAR_CHAPTER: &str = "docs/spec/language/grammar.md";

/// The lexical chapter, relative to the repository's root.
pub const LEXICAL_CHAPTER: &str = "docs/spec/language/lexical-structure.md";

/// The chapters whose regions the model prints.
pub const CHAPTERS: [&str; 2] = [GRAMMAR_CHAPTER, LEXICAL_CHAPTER];

/// The chapter a rule's region belongs to: a lexical rule's the lexical
/// chapter, every other the grammar chapter.
fn chapter_of(rule: &str) -> &'static str {
    if rule.starts_with("lex.") {
        LEXICAL_CHAPTER
    } else {
        GRAMMAR_CHAPTER
    }
}

/// The info string of a block the check leaves to the tests that read
/// it: a table of the book's, held to the code by them.
const TABLE_INFO: &str = "spec-table ";

/// The tables a block outside every region may hold, each read by
/// `ns-syntax`'s tests through `spec_tables::lexical_table` and held to
/// the lexer and the parser there: a table no test reads would be a
/// block nothing checks, so only these names are admitted.
const TABLES: [&str; 4] = [
    "reserved-words",
    "next-reserved-words",
    "words-with-tokens",
    "special-characters",
];

/// A region's first line is this, the rule's identifier and `CLOSE`.
const OPEN: &str = "<!-- generated: ";

/// What ends a region's first line.
const CLOSE: &str = " -->";

/// A region's last line.
const END: &str = "<!-- end generated -->";

/// One region: the rule it stands under and its lines between the two
/// markers, each ended by a line feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub rule: String,
    pub content: String,
}

/// A text with its line ends as line feeds alone.
fn with_line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The regions of `text`, whose line ends are line feeds, in order, each
/// with the byte range of its content, or what is malformed: a region
/// never ended, an end without a region, a region inside another or a
/// rule's region twice.
fn located(text: &str) -> Result<Vec<(Region, std::ops::Range<usize>)>, String> {
    let mut found: Vec<(Region, std::ops::Range<usize>)> = Vec::new();
    let mut open: Option<(String, usize)> = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        let next = offset + line.len();
        if let Some(rule) = bare
            .strip_prefix(OPEN)
            .and_then(|rest| rest.strip_suffix(CLOSE))
        {
            if let Some((outer, _)) = &open {
                return Err(format!("the region of {rule} begins inside {outer}'s"));
            }
            if found.iter().any(|(region, _)| region.rule == rule) {
                return Err(format!("{rule} has two regions"));
            }
            open = Some((rule.to_string(), next));
        } else if bare == END {
            let Some((rule, start)) = open.take() else {
                return Err("a region ends that never began".to_string());
            };
            found.push((
                Region {
                    rule,
                    content: text[start..offset].to_string(),
                },
                start..offset,
            ));
        }
        offset = next;
    }
    match open {
        Some((rule, _)) => Err(format!("the region of {rule} never ends")),
        None => Ok(found),
    }
}

/// Whether every region of a chapter, whose line ends are line feeds,
/// stands under its own rule -- the last `r[...]` line before it names
/// the region's rule -- and no code block stands outside a region but,
/// in the lexical chapter, the one block of each of `TABLES`, which
/// `ns-syntax`'s tests hold to the code: a region moved under another
/// rule, a production written by hand in a block, or a table's block in
/// the grammar chapter or a second one of a name, which `lexical_table`
/// never reads, would be a block the gate holds to nothing. The code
/// blocks are those mdBook 0.5.4 reads, its parser at its version with
/// its options (`mdbook_options`) -- fenced blocks of every fence,
/// indentation and info string, indented code blocks, and blocks inside
/// a list item, a block quote, a definition list's definition or a
/// footnote -- so that what the book renders as a block is what the
/// check finds. The problems are named, each with its line.
fn placement(text: &str, chapter: &str) -> Result<(), String> {
    let mut problems = Vec::new();
    let mut tables_seen: Vec<&str> = Vec::new();
    let mut rule: Option<&str> = None;
    // The byte ranges between each region's markers.
    let mut regions: Vec<std::ops::Range<usize>> = Vec::new();
    let mut opened: Option<usize> = None;
    let mut offset = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let number = index + 1;
        let bare = line.trim_end_matches('\n');
        if let Some(named) = bare
            .strip_prefix("r[")
            .and_then(|rest| rest.strip_suffix(']'))
        {
            rule = Some(named);
        } else if let Some(region) = bare
            .strip_prefix(OPEN)
            .and_then(|rest| rest.strip_suffix(CLOSE))
        {
            opened = Some(offset);
            if rule != Some(region) {
                problems.push(format!(
                    "the region of {region} on line {number} stands under {}",
                    rule.map_or("no rule".to_string(), |named| format!("r[{named}]"))
                ));
            }
        } else if bare == END
            && let Some(start) = opened.take()
        {
            regions.push(start..offset);
        }
        offset += line.len();
    }
    for (event, range) in Parser::new_ext(text, mdbook_options()).into_offset_iter() {
        if let Event::Start(Tag::CodeBlock(kind)) = event
            && !regions.iter().any(|region| region.contains(&range.start))
        {
            let number = text[..range.start].matches('\n').count() + 1;
            match table_name(&kind) {
                Some(name) if chapter == LEXICAL_CHAPTER && !tables_seen.contains(&name) => {
                    tables_seen.push(name);
                }
                Some(name) if chapter == LEXICAL_CHAPTER => problems.push(format!(
                    "the table {name} on line {number} is the chapter's second"
                )),
                _ => problems.push(format!(
                    "a code block on line {number} stands outside every region"
                )),
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// The name of the book's table a code block is, a fenced block whose
/// info string names one of `TABLES`.
fn table_name(kind: &CodeBlockKind) -> Option<&'static str> {
    match kind {
        CodeBlockKind::Fenced(info) => info
            .strip_prefix(TABLE_INFO)
            .and_then(|name| TABLES.iter().copied().find(|table| *table == name.trim())),
        CodeBlockKind::Indented => None,
    }
}

/// The options mdBook 0.5.4 parses the book with: those
/// `mdbook-markdown` 0.5.4's `new_cmark_parser` (`src/lib.rs`) always
/// inserts, and those its `MarkdownOptions` turns on by default -- smart
/// punctuation, definition lists and admonitions, the last
/// `ENABLE_GFM` -- which `docs/spec/book.toml` leaves on. A block a
/// definition list's or a footnote's body opens is one only under these,
/// so a parser without them would miss a block the book renders.
fn mdbook_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_SMART_PUNCTUATION
        | Options::ENABLE_DEFINITION_LIST
        | Options::ENABLE_GFM
}

/// The regions of `text`, in order.
pub fn regions(text: &str) -> Result<Vec<Region>, String> {
    Ok(located(&with_line_feeds(text))?
        .into_iter()
        .map(|(region, _)| region)
        .collect())
}

/// The book's text with every region's content the generated one, and
/// the rules whose regions differed, in the book's order; or, naming
/// them, the regions the book has and the model does not print and those
/// the model prints and the book lacks. Line ends are line feeds.
fn spliced(book: &str, generated: &[Region]) -> Result<(String, Vec<String>), String> {
    let located = located(book)?;
    let unknown: Vec<&str> = located
        .iter()
        .filter(|(region, _)| !generated.iter().any(|printed| printed.rule == region.rule))
        .map(|(region, _)| region.rule.as_str())
        .collect();
    let missing: Vec<&str> = generated
        .iter()
        .filter(|printed| {
            !located
                .iter()
                .any(|(region, _)| region.rule == printed.rule)
        })
        .map(|printed| printed.rule.as_str())
        .collect();
    if !unknown.is_empty() || !missing.is_empty() {
        let mut problems = Vec::new();
        if !unknown.is_empty() {
            problems.push(format!(
                "the book has regions the model does not print: {}",
                unknown.join(", ")
            ));
        }
        if !missing.is_empty() {
            problems.push(format!(
                "the book lacks regions the model prints: {}",
                missing.join(", ")
            ));
        }
        return Err(problems.join("; "));
    }
    let mut text = String::with_capacity(book.len());
    let mut stale = Vec::new();
    let mut copied = 0;
    for (region, range) in &located {
        let printed = generated
            .iter()
            .find(|printed| printed.rule == region.rule)
            .expect("every region is printed");
        if printed.content != region.content {
            stale.push(region.rule.clone());
        }
        text.push_str(&book[copied..range.start]);
        text.push_str(&printed.content);
        copied = range.end;
    }
    text.push_str(&book[copied..]);
    Ok((text, stale))
}

/// The regions the formal model prints: `generate-grammar` built and run
/// by `lake exe`, which puts the Lean library it links on its path.
fn generated(formal_model: &Path) -> Result<Vec<Region>, String> {
    let output = Command::new("lake")
        .args(["exe", "generate-grammar"])
        .current_dir(formal_model)
        .output()
        .map_err(|error| format!("start lake exe generate-grammar: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "lake exe generate-grammar failed ({}):\n{}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let printed = String::from_utf8(output.stdout)
        .map_err(|error| format!("generate-grammar printed no UTF-8: {error}"))?;
    let printed = regions(&printed)?;
    if printed.is_empty() {
        return Err("generate-grammar printed no region".to_string());
    }
    Ok(printed)
}

/// A chapter's text as it stands and with its line ends as line feeds,
/// and whether they were carriage returns and line feeds, which a
/// written chapter keeps.
fn read_chapter(root: &Path, chapter: &str) -> Result<(String, bool), String> {
    let path = root.join(chapter);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("read {}: {error}", path.display()))?;
    let carriage_returns = text.contains("\r\n");
    Ok((with_line_feeds(&text), carriage_returns))
}

/// The regions the model prints for `chapter`.
fn printed_for(printed: &[Region], chapter: &str) -> Vec<Region> {
    printed
        .iter()
        .filter(|region| chapter_of(&region.rule) == chapter)
        .cloned()
        .collect()
}

/// Every region of both chapters held to the model's, failing naming
/// each that differs.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let printed = generated(formal_model)?;
    let mut stale = Vec::new();
    for chapter in CHAPTERS {
        let (book, _) = read_chapter(root, chapter)?;
        placement(&book, chapter).map_err(|problems| format!("{chapter}: {problems}"))?;
        let (_, differing) = spliced(&book, &printed_for(&printed, chapter))
            .map_err(|problems| format!("{chapter}: {problems}"))?;
        stale.extend(differing);
    }
    if stale.is_empty() {
        println!("{} grammar and lexical regions current", printed.len());
        Ok(())
    } else {
        Err(format!(
            "the book's regions differ from the formal model's under {} -- \
             `cargo xtask grammar-blocks` writes them",
            stale.join(", ")
        ))
    }
}

/// Every region of both chapters written as the model prints it.
pub fn write(root: &Path, formal_model: &Path) -> Result<(), String> {
    let printed = generated(formal_model)?;
    let mut written = Vec::new();
    for chapter in CHAPTERS {
        let (book, carriage_returns) = read_chapter(root, chapter)?;
        placement(&book, chapter).map_err(|problems| format!("{chapter}: {problems}"))?;
        let (text, stale) = spliced(&book, &printed_for(&printed, chapter))
            .map_err(|problems| format!("{chapter}: {problems}"))?;
        let text = if carriage_returns {
            text.replace('\n', "\r\n")
        } else {
            text
        };
        let path = root.join(chapter);
        std::fs::write(&path, text)
            .map_err(|error| format!("write {}: {error}", path.display()))?;
        written.extend(stale);
    }
    if written.is_empty() {
        println!("{} grammar and lexical regions current", printed.len());
    } else {
        println!("wrote the regions under {}", written.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(rule: &str, content: &str) -> Region {
        Region {
            rule: rule.to_string(),
            content: content.to_string(),
        }
    }

    const BOOK_TEXT: &str = "intro\n\
        <!-- generated: syntax.a -->\n\
        old a\n\
        <!-- end generated -->\n\
        between\n\
        <!-- generated: syntax.b -->\n\
        b\n\
        <!-- end generated -->\n\
        outro\n";

    /// Both chapters' committed regions are well formed and each in its
    /// own chapter, so that `cargo xtask spec` builds what the `lean`
    /// gate compares.
    #[test]
    fn the_chapters_have_well_formed_regions() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the repository's root");
        for (chapter, first) in [
            (GRAMMAR_CHAPTER, "syntax.compilation-unit"),
            (LEXICAL_CHAPTER, "lex.comment.block"),
        ] {
            let (book, _) = read_chapter(root, chapter).expect("the chapter");
            let found = regions(&book).expect("well-formed regions");
            placement(&book, chapter)
                .expect("every region under its own rule, no block outside one");
            assert!(found.iter().any(|region| region.rule == first), "{chapter}");
            assert!(
                found
                    .iter()
                    .all(|region| chapter_of(&region.rule) == chapter
                        && region.content.starts_with("```text\n")
                        && region.content.ends_with("```\n")),
                "{chapter}"
            );
        }
    }

    /// A table's block, which its own tests hold to the code, may stand
    /// outside every region; no other block may, a table of a name no
    /// test reads among them.
    #[test]
    fn a_table_block_stands_outside_the_regions() {
        let table = "r[lex.a]\n```spec-table special-characters\n+ *\n```\n";
        assert!(placement(table, LEXICAL_CHAPTER).is_ok());
        let other = table.replace("spec-table special-characters", "spec-tables");
        assert!(placement(&other, LEXICAL_CHAPTER).is_err());
        let unknown = table.replace("special-characters", "unread-characters");
        assert!(placement(&unknown, LEXICAL_CHAPTER).is_err());
    }

    /// A table's block is admitted only in the lexical chapter, whose
    /// tables `ns-syntax`'s tests read, and only once there, since they
    /// read a name's first block alone.
    #[test]
    fn a_table_block_is_admitted_once_and_only_in_the_lexical_chapter() {
        let table = "r[lex.a]\n```spec-table reserved-words\nself\n```\n";
        assert!(placement(table, LEXICAL_CHAPTER).is_ok());
        let refused = placement(table, GRAMMAR_CHAPTER).expect_err("refused");
        assert!(refused.contains("outside every region"), "{refused}");
        let repeated = format!("{table}{table}");
        let refused = placement(&repeated, LEXICAL_CHAPTER).expect_err("refused");
        assert!(refused.contains("second"), "{refused}");
        let both = format!("{table}r[lex.b]\n```spec-table words-with-tokens\nself\n```\n");
        assert!(placement(&both, LEXICAL_CHAPTER).is_ok());
    }

    /// Every table the check admits is one `ns-syntax`'s tests read, so
    /// that the admitted blocks are the checked ones.
    #[test]
    fn every_admitted_table_is_read_by_a_test_of_ns_syntax() {
        let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/ns-syntax/src");
        let mut texts = String::new();
        let mut directories = vec![sources];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(&directory).expect("ns-syntax's sources") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    directories.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    texts.push_str(&std::fs::read_to_string(&path).expect("a source"));
                }
            }
        }
        for name in TABLES {
            assert!(
                texts.contains(&format!("lexical_table(\"{name}\")")),
                "no test of ns-syntax reads the table {name}"
            );
        }
    }

    #[test]
    fn a_region_is_its_lines_between_the_markers() {
        assert_eq!(
            regions(BOOK_TEXT).expect("regions"),
            vec![region("syntax.a", "old a\n"), region("syntax.b", "b\n")]
        );
        assert_eq!(
            regions(&BOOK_TEXT.replace('\n', "\r\n")).expect("regions"),
            vec![region("syntax.a", "old a\n"), region("syntax.b", "b\n")]
        );
    }

    #[test]
    fn a_stale_region_is_named_and_replaced_with_the_rest_kept() {
        let (text, stale) = spliced(
            BOOK_TEXT,
            &[region("syntax.a", "new a\n"), region("syntax.b", "b\n")],
        )
        .expect("spliced");
        assert_eq!(stale, vec!["syntax.a".to_string()]);
        assert_eq!(text, BOOK_TEXT.replace("old a", "new a"));
    }

    #[test]
    fn a_region_on_one_side_only_is_refused() {
        let unknown = spliced(BOOK_TEXT, &[region("syntax.a", "old a\n")]).expect_err("refused");
        assert!(unknown.contains("syntax.b"), "{unknown}");
        let missing = spliced(
            BOOK_TEXT,
            &[
                region("syntax.a", "old a\n"),
                region("syntax.b", "b\n"),
                region("syntax.c", "c\n"),
            ],
        )
        .expect_err("refused");
        assert!(missing.contains("syntax.c"), "{missing}");
    }

    #[test]
    fn a_region_stands_under_its_own_rule() {
        let placed = "r[syntax.a]\nprose\n<!-- generated: syntax.a -->\n```text\na\n```\n\
            <!-- end generated -->\n";
        assert!(placement(placed, LEXICAL_CHAPTER).is_ok());
        let moved = placed.replace("r[syntax.a]", "r[syntax.b]");
        let refused = placement(&moved, LEXICAL_CHAPTER).expect_err("refused");
        assert!(
            refused.contains("syntax.a") && refused.contains("r[syntax.b]"),
            "{refused}"
        );
        let unruled = placed.replace("r[syntax.a]\n", "");
        let refused = placement(&unruled, LEXICAL_CHAPTER).expect_err("refused");
        assert!(refused.contains("no rule"), "{refused}");
    }

    /// Every shape of code block mdBook reads opens a block the check
    /// refuses outside a region: each fence, at any indentation it allows
    /// and with any info string, an indented code block, and a fence
    /// inside a list item, a block quote, a definition or a footnote.
    #[test]
    fn every_code_block_outside_a_region_is_refused() {
        let fences = [
            "```",
            "  ```text",
            "```rust",
            "~~~",
            "````text",
            "   ~~~~ peg",
        ];
        for opening in fences {
            let character = opening.trim_start().chars().next().expect("a fence");
            let closing: String = std::iter::repeat_n(character, 4).collect();
            let written = format!("r[syntax.b]\n{opening}\nb → c\n{closing}\nafter\n");
            let refused = placement(&written, LEXICAL_CHAPTER).expect_err(opening);
            assert!(refused.contains("line 2"), "{opening}: {refused}");
            assert!(!refused.contains(';'), "{opening}: one problem, {refused}");
        }
        let containers = [
            (
                "an indented code block",
                "r[syntax.b]\nprose\n\n    b → c\n",
            ),
            (
                "a fence in a list item",
                "r[syntax.b]\n- item\n\n  ```text\n  b → c\n  ```\n",
            ),
            (
                "a fence in a list item's first line",
                "r[syntax.b]\n- ```text\n  b → c\n  ```\n",
            ),
            (
                "a fence in a block quote",
                "r[syntax.b]\n> ```text\n> b → c\n> ```\n",
            ),
            (
                "an indented code block in a definition",
                "r[syntax.b]\nterm\n:     b → c\n",
            ),
            (
                "a fence in a footnote",
                "r[syntax.b]\n[^1]: ```text\n    b → c\n    ```\n",
            ),
        ];
        for (shape, written) in containers {
            let refused = placement(written, LEXICAL_CHAPTER).expect_err(shape);
            assert!(
                refused.contains("outside every region"),
                "{shape}: {refused}"
            );
        }
    }

    /// A line beginning with an inline span of three backticks opens no
    /// block, as the book's rules write one.
    #[test]
    fn an_inline_span_of_three_backticks_is_no_block() {
        let span = "r[syntax.b]\n``` `outer` is followed by a name ```. More.\n";
        assert!(placement(span, LEXICAL_CHAPTER).is_ok());
    }

    #[test]
    fn a_text_block_outside_a_region_is_refused() {
        let written = "r[syntax.a]\n<!-- generated: syntax.a -->\n```text\na\n```\n\
            <!-- end generated -->\n\nr[syntax.b]\n```text\nb → c\n```\n";
        let refused = placement(written, LEXICAL_CHAPTER).expect_err("refused");
        assert!(refused.contains("line 9"), "{refused}");
        let other = written.replace("```text\nb → c", "```rust\nb → c");
        let refused = placement(&other, LEXICAL_CHAPTER).expect_err("refused");
        assert!(refused.contains("line 9"), "{refused}");
    }

    #[test]
    fn a_malformed_region_is_refused() {
        assert!(regions("<!-- generated: syntax.a -->\n").is_err());
        assert!(regions("<!-- end generated -->\n").is_err());
        assert!(
            regions(
                "<!-- generated: syntax.a -->\n<!-- generated: syntax.b -->\n\
                 <!-- end generated -->\n<!-- end generated -->\n"
            )
            .is_err()
        );
        assert!(
            regions(
                "<!-- generated: syntax.a -->\n<!-- end generated -->\n\
                 <!-- generated: syntax.a -->\n<!-- end generated -->\n"
            )
            .is_err()
        );
    }
}
