//! The specification's book (`docs/spec/`): its rules, the tests' references
//! to them, and the HTML `cargo xtask spec` renders into `target/spec/`
//! (`docs/design/specification.md`, decisions 5 and 6).

use std::path::{Path, PathBuf};

mod invariants;

#[cfg(test)]
use invariants::DetectorKind;
pub use invariants::{Detector, check_detectors, check_invariants, detectors_in};
use invariants::{VM_CHAPTER, detectors_of, undetected_in};

/// A rule of the book: its identifier and where it is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub identifier: String,
    pub chapter: PathBuf,
    pub line: usize,
}

/// A test's reference to a rule: the file, and for a Rust test the name of
/// the test function, for a declaration of the formal model its name, empty
/// for a golden, whose file is its test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub identifier: String,
    pub test: PathBuf,
    pub name: String,
    pub line: usize,
}

/// The mdBook release the book is rendered with.
pub const MDBOOK_VERSION: &str = "0.5.4";

/// The line that tells a test's reference to a rule in a Rust source.
const RUST_REFERENCE: &str = "// spec:";

/// The line that tells a declaration's reference to a rule in a Lean
/// source of the formal model (`docs/design/formal-model.md`, "The book").
const LEAN_REFERENCE: &str = "-- spec:";

/// The directory of the formal model, whose Lean sources refer to rules.
const FORMAL_MODEL: &str = "formal-model";

/// The Lean declarations a `-- spec:` line may stand above: those that
/// state a rule -- a theorem, or the definition of what the rule is about.
/// Not an `example`: it never reaches the environment, so neither the book
/// could name it nor `lake exe check-axioms` check what its proof trusts.
const LEAN_DECLARATIONS: [&str; 5] = ["theorem", "def", "inductive", "structure", "abbrev"];

/// The extension of a Lean source, by which the book tells a declaration
/// of the formal model from a test.
const LEAN_EXTENSION: &str = ".lean";

/// The modifiers Lean allows before a declaration's keyword.
const LEAN_MODIFIERS: [&str; 6] = [
    "private",
    "protected",
    "noncomputable",
    "partial",
    "nonrec",
    "unsafe",
];

/// Whether `identifier` is one: segments joined by `.`, each a lowercase
/// letter followed by lowercase letters, digits and `-`.
fn is_identifier(identifier: &str) -> bool {
    identifier.split('.').all(|segment| {
        let mut characters = segment.chars();
        characters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && characters.all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
            })
    })
}

/// The lines of `text` without their line ends, CRLF or LF.
pub(crate) fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// The fence a line opens or closes: its character and its length, for a
/// line that starts, after its indentation, with three or more backticks or
/// tildes (CommonMark's fenced code blocks). Any indentation is taken, so
/// that a fence inside a list item, indented to the item's text, counts.
fn fence_of(line: &str) -> Option<(char, usize)> {
    let rest = line.trim_start_matches(' ');
    let character = rest
        .chars()
        .next()
        .filter(|first| *first == '`' || *first == '~')?;
    let length = rest.chars().take_while(|next| *next == character).count();
    // A backtick fence's info string may hold no backtick, so a line that
    // opens with a code span opens no fence.
    let info = &rest[length..];
    let opens = length >= 3 && !(character == '`' && info.contains('`'));
    opens.then_some((character, length))
}

/// Where a line of Markdown stands with respect to the fenced code blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place<'a> {
    /// Outside every fenced block.
    Outside,
    /// The line that opens a fenced block, with its info string.
    Opens(&'a str),
    /// A line inside a fenced block.
    Inside,
    /// The line that closes a fenced block.
    Closes,
}

impl Place<'_> {
    pub(crate) fn is_outside(self) -> bool {
        self == Place::Outside
    }
}

/// Calls `visit` with each line of `markdown`, its 1-based number, and
/// where it stands with respect to the fenced code blocks; answers the
/// line of a fence still open at the end, which hides every line after it.
pub(crate) fn walk_markdown<'a>(
    markdown: &'a str,
    mut visit: impl FnMut(usize, &'a str, Place<'a>),
) -> Option<usize> {
    let mut open: Option<(char, usize)> = None;
    let mut opened_at = 0;
    for (index, line) in lines_of(markdown).enumerate() {
        match (open, fence_of(line)) {
            (None, Some(fence)) => {
                open = Some(fence);
                opened_at = index + 1;
                let info = line
                    .trim_start_matches(' ')
                    .trim_start_matches(fence.0)
                    .trim();
                visit(index + 1, line, Place::Opens(info));
            }
            (Some((character, length)), Some((closing, closing_length)))
                if closing == character
                    && closing_length >= length
                    && line.trim().chars().all(|next| next == character) =>
            {
                open = None;
                visit(index + 1, line, Place::Closes);
            }
            (Some(_), _) => visit(index + 1, line, Place::Inside),
            (None, None) => visit(index + 1, line, Place::Outside),
        }
    }
    open.map(|_| opened_at)
}

/// The identifier of a rule line, `r[<identifier>]` alone on its line and
/// at its start, so that an indented code block's `r[...]` is a sample.
fn rule_line(line: &str) -> Option<&str> {
    line.trim_end()
        .strip_prefix("r[")
        .and_then(|rest| rest.strip_suffix(']'))
}

/// A path as the book and its messages write it, with `/`.
pub(crate) fn display(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Every rule `markdown` declares, read from `chapter`.
pub fn rules_in(markdown: &str, chapter: &Path) -> Result<Vec<Rule>, String> {
    let mut rules = Vec::new();
    let mut refusals = Vec::new();
    let unclosed = walk_markdown(markdown, |line, text, place| {
        if !place.is_outside() {
            return;
        }
        if text.starts_with("r[") && rule_line(text).is_none() {
            refusals.push(format!(
                "{}:{line}: a line that begins with `r[` is a rule line, `r[<identifier>]` alone",
                display(chapter)
            ));
        }
        {
            if let Some(identifier) = rule_line(text) {
                if is_identifier(identifier) {
                    rules.push(Rule {
                        identifier: identifier.to_string(),
                        chapter: chapter.to_path_buf(),
                        line,
                    });
                } else {
                    refusals.push(format!(
                        "{}:{line}: `{identifier}` is no rule identifier: segments joined by `.`, \
                         each a lowercase letter followed by lowercase letters, digits and `-`",
                        display(chapter)
                    ));
                }
            }
        }
    });
    if let Some(line) = unclosed {
        refusals.push(format!(
            "{}:{line}: this fence is never closed, which hides every rule after it",
            display(chapter)
        ));
    }
    if refusals.is_empty() {
        Ok(rules)
    } else {
        Err(refusals.join("\n"))
    }
}

/// The chapters `SUMMARY.md` links to, in its order, relative to the book.
fn summary_chapters(summary: &str) -> Vec<PathBuf> {
    let mut chapters = Vec::new();
    for line in lines_of(summary) {
        let mut rest = line;
        while let Some(start) = rest.find("](") {
            rest = &rest[start + 2..];
            if let Some(end) = rest.find(')') {
                let target = &rest[..end];
                if target.ends_with(".md") {
                    chapters.push(PathBuf::from(target));
                }
                rest = &rest[end..];
            }
        }
    }
    chapters
}

/// Every file below `directory` whose name ends in `extension`, skipping
/// `target` and hidden directories.
fn files_below(directory: &Path, extension: &str, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("{}: cannot be read: {error}", display(directory)))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string());
        let name = name.unwrap_or_default();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                files_below(&path, extension, found)?;
            }
        } else if name.ends_with(extension) {
            found.push(path);
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("{}: cannot be read: {error}", display(path)))
}

/// The chapters of the book at `book`, in `SUMMARY.md`'s order, each
/// checked to exist, and every Markdown file of the book checked to be one.
fn book_chapters(book: &Path) -> Result<Vec<PathBuf>, String> {
    let chapters = summary_chapters(&read(&book.join("SUMMARY.md"))?);
    let mut refusals = Vec::new();
    for chapter in &chapters {
        if !book.join(chapter).is_file() {
            refusals.push(format!(
                "SUMMARY.md lists {}, which the book does not have",
                display(chapter)
            ));
        }
    }
    let mut files = Vec::new();
    files_below(book, ".md", &mut files)?;
    for file in files {
        let relative = file.strip_prefix(book).unwrap_or(&file).to_path_buf();
        if relative != Path::new("SUMMARY.md") && !chapters.contains(&relative) {
            refusals.push(format!(
                "{} is not in SUMMARY.md, so the book would leave it out",
                display(&relative)
            ));
        }
    }
    if refusals.is_empty() {
        Ok(chapters)
    } else {
        Err(refusals.join("\n"))
    }
}

/// Every rule of the book at `book`, chapter by chapter in `SUMMARY.md`'s order.
pub fn book_rules(book: &Path) -> Result<Vec<Rule>, String> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut refusals = Vec::new();
    for chapter in book_chapters(book)? {
        match rules_in(&read(&book.join(&chapter))?, &chapter) {
            Ok(found) => {
                for rule in found {
                    if let Some(first) = rules
                        .iter()
                        .find(|known| known.identifier == rule.identifier)
                    {
                        refusals.push(format!(
                            "`{}` is declared twice: {}:{} and {}:{}",
                            rule.identifier,
                            display(&first.chapter),
                            first.line,
                            display(&rule.chapter),
                            rule.line
                        ));
                    } else {
                        rules.push(rule);
                    }
                }
            }
            Err(refusal) => refusals.push(refusal),
        }
    }
    if refusals.is_empty() {
        Ok(rules)
    } else {
        Err(refusals.join("\n"))
    }
}

/// `relative` taken from the directory of `chapter`, `..` resolved, as a
/// path relative to the book.
fn resolve_link(chapter: &Path, relative: &str) -> PathBuf {
    let mut parts: Vec<String> = chapter
        .parent()
        .map(|directory| {
            directory
                .components()
                .map(|component| component.as_os_str().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other.to_string()),
        }
    }
    parts.iter().collect()
}

/// Checks that every link to a chapter names one the book has, and that
/// every link to a rule, `(#r-<identifier>)` or
/// `(<chapter>#r-<identifier>)`, names a rule the chapter it points to
/// declares, so that no link of the rendered book dangles; mdBook refuses
/// neither.
pub fn check_links(book: &Path) -> Result<(), String> {
    let rules = book_rules(book)?;
    let mut refusals = Vec::new();
    for chapter in book_chapters(book)? {
        let markdown = read(&book.join(&chapter))?;
        let _ = walk_markdown(&markdown, |line, text, place| {
            if !place.is_outside() {
                return;
            }
            let mut rest = text;
            while let Some(start) = rest.find("](") {
                rest = &rest[start + 2..];
                let Some(end) = rest.find(')') else { break };
                let target = &rest[..end];
                rest = &rest[end..];
                let path = target.split('#').next().unwrap_or_default();
                if path.ends_with(".md")
                    && !path.contains("://")
                    && !book.join(resolve_link(&chapter, path)).is_file()
                {
                    refusals.push(format!(
                        "{}:{line}: the link to {path} names no chapter of the book",
                        display(&chapter)
                    ));
                    continue;
                }
                let Some((path, identifier)) = target.split_once("#r-") else {
                    continue;
                };
                let pointed = if path.is_empty() {
                    chapter.clone()
                } else {
                    resolve_link(&chapter, path)
                };
                let declared = rules
                    .iter()
                    .any(|rule| rule.identifier == identifier && rule.chapter == pointed);
                if !declared {
                    refusals.push(format!(
                        "{}:{line}: the link to `{identifier}` names no rule of {}",
                        display(&chapter),
                        display(&pointed)
                    ));
                }
            }
        });
    }
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// The part of a golden's `.toml` the book reads: its `rules`, each with
/// where it stands. Every other key is the run's.
#[derive(serde::Deserialize)]
struct GoldenRules {
    #[serde(default)]
    rules: Vec<toml::Spanned<String>>,
}

/// The references a golden's `.toml` makes: its `rules`, a list of
/// identifiers, read as TOML, so that every spelling of the list counts,
/// each placed at the line it stands on.
fn golden_references(
    text: &str,
    test: &Path,
    references: &mut Vec<Reference>,
) -> Result<(), String> {
    let golden: GoldenRules = toml::from_str(text).map_err(|error| {
        format!(
            "{}: its `rules` are no list of the specification's rule identifiers: {error}",
            display(test)
        )
    })?;
    for rule in golden.rules {
        let line = text[..rule.span().start].matches('\n').count() + 1;
        references.push(Reference {
            identifier: rule.into_inner(),
            test: test.to_path_buf(),
            name: String::new(),
            line,
        });
    }
    Ok(())
}

/// The macro that makes a test of its one function for each lowering, the
/// `#[test]` attributes its expansion writes.
const LOWERING_MACRO: &str = "for_each_lowering! {";

/// The name of the test whose `#[test]` follows the run of `// spec:` lines
/// at `index` -- or whose function follows it inside `for_each_lowering!`,
/// which writes its `#[test]` -- or `None` when no test follows it directly.
fn test_below(lines: &[&str], index: usize) -> Option<String> {
    let mut below = index;
    while lines.get(below)?.trim().starts_with(RUST_REFERENCE) {
        below += 1;
    }
    let signature = if lines.get(below)?.trim() == "#[test]" {
        lines.get(below + 1)?.trim()
    } else if within_lowering_macro(lines, below) {
        lines.get(below)?.trim()
    } else {
        return None;
    };
    let name = signature.strip_prefix("fn ")?.split('(').next()?;
    Some(name.to_string())
}

/// Whether the line at `index` stands directly inside a `for_each_lowering!`
/// invocation: the first line above it indented less opens one.
fn within_lowering_macro(lines: &[&str], index: usize) -> bool {
    let indentation = |line: &str| line.len() - line.trim_start().len();
    let Some(line) = lines.get(index) else {
        return false;
    };
    let own = indentation(line);
    lines[..index]
        .iter()
        .rev()
        .find(|above| !above.trim().is_empty() && indentation(above) < own)
        .is_some_and(|opening| opening.trim_end().ends_with(LOWERING_MACRO))
}

/// `line` without the attributes `@[...]` it begins with, or `None` when
/// one is not closed on the line.
fn without_lean_attributes(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    while let Some(inside) = rest.strip_prefix("@[") {
        let mut depth = 1usize;
        let mut end = None;
        for (offset, character) in inside.char_indices() {
            match character {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(offset);
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = inside[end? + 1..].trim_start();
    }
    Some(rest)
}

/// The name of the declaration the run of `-- spec:` lines at `index`
/// stands directly above, or `None` when none of `LEAN_DECLARATIONS`
/// follows it. Lines that hold only attributes may stand between.
fn lean_declaration_below(lines: &[&str], index: usize) -> Option<String> {
    let mut below = index;
    while lines.get(below)?.trim().starts_with(LEAN_REFERENCE) {
        below += 1;
    }
    let mut rest = without_lean_attributes(lines.get(below)?)?;
    while rest.is_empty() && lines.get(below)?.trim().starts_with("@[") {
        below += 1;
        rest = without_lean_attributes(lines.get(below)?)?;
    }
    let mut words = rest.split_whitespace().peekable();
    while words
        .next_if(|word| LEAN_MODIFIERS.contains(word))
        .is_some()
    {}
    let keyword = words.next()?;
    if !LEAN_DECLARATIONS.contains(&keyword) {
        return None;
    }
    let name = words
        .next()?
        .split(['(', '{', '[', ':', '⦃'])
        .next()
        .filter(|name| !name.is_empty())?;
    Some(name.to_string())
}

/// For each line of a Lean source, whether it begins inside a block comment
/// `/- ... -/` -- a doc comment `/-- ... -/` and a module doc `/-! ... -/`
/// among them, nested ones counted -- so that a `-- spec:` line quoted in
/// a comment refers to nothing. A line comment's text, and a string's,
/// opens nothing.
fn inside_lean_block_comments(lines: &[&str]) -> Vec<bool> {
    let mut depth = 0usize;
    let mut inside = Vec::with_capacity(lines.len());
    for line in lines {
        inside.push(depth > 0);
        let characters: Vec<char> = line.chars().collect();
        let mut position = 0;
        let mut in_string = false;
        while position < characters.len() {
            let current = characters[position];
            let next = characters.get(position + 1).copied();
            if depth == 0 && in_string {
                match current {
                    '\\' => position += 1,
                    '"' => in_string = false,
                    _ => {}
                }
            } else if current == '/' && next == Some('-') {
                depth += 1;
                position += 1;
            } else if depth > 0 && current == '-' && next == Some('/') {
                depth -= 1;
                position += 1;
            } else if depth == 0 && current == '-' && next == Some('-') {
                break;
            } else if depth == 0 && current == '"' {
                in_string = true;
            } else if depth == 0 && current == '\'' {
                position = past_lean_character_literal(&characters, position);
                continue;
            }
            position += 1;
        }
    }
    inside
}

/// The position past the `'` at `position` in a Lean line: past the whole
/// character literal it opens -- `'x'`, or an escape such as `'\''`,
/// `'\\'` or `'\u{41}'` -- so that a `'"'` opens no string, or just past
/// the `'` itself where it opens none: after a name's character it is a
/// prime, as in `x'`, a part of the name.
fn past_lean_character_literal(characters: &[char], position: usize) -> usize {
    let after_name = position > 0 && {
        let before = characters[position - 1];
        before.is_alphanumeric() || before == '_' || before == '\''
    };
    if after_name {
        return position + 1;
    }
    match characters.get(position + 1) {
        Some('\\') => characters
            .get(position + 3..)
            .and_then(|rest| rest.iter().position(|&character| character == '\''))
            .map_or(position + 1, |offset| position + 3 + offset + 1),
        Some(_) if characters.get(position + 2) == Some(&'\'') => position + 3,
        _ => position + 1,
    }
}

/// Every reference the tests below `root` make to a rule.
pub fn references_in(root: &Path) -> Result<Vec<Reference>, String> {
    let mut references = Vec::new();
    let mut refusals = Vec::new();
    let mut goldens = Vec::new();
    if root.join("goldens").is_dir() {
        files_below(&root.join("goldens"), ".toml", &mut goldens)?;
    }
    for golden in goldens {
        let relative = golden.strip_prefix(root).unwrap_or(&golden).to_path_buf();
        golden_references(&read(&golden)?, &relative, &mut references)?;
    }
    let mut sources = Vec::new();
    for directory in ["crates", "xtask"] {
        if root.join(directory).is_dir() {
            files_below(&root.join(directory), ".rs", &mut sources)?;
        }
    }
    for source in sources {
        let relative = source.strip_prefix(root).unwrap_or(&source).to_path_buf();
        let text = read(&source)?;
        let lines: Vec<&str> = lines_of(&text).collect();
        for (index, line) in lines.iter().enumerate() {
            let Some(rest) = line.trim().strip_prefix(RUST_REFERENCE) else {
                continue;
            };
            match test_below(&lines, index) {
                Some(name) => references.push(Reference {
                    identifier: rest.trim().to_string(),
                    test: relative.clone(),
                    name,
                    line: index + 1,
                }),
                None => refusals.push(format!(
                    "{}:{}: a `// spec:` line stands directly above a `#[test]`",
                    display(&relative),
                    index + 1
                )),
            }
        }
    }
    let mut models = Vec::new();
    if root.join(FORMAL_MODEL).is_dir() {
        files_below(&root.join(FORMAL_MODEL), LEAN_EXTENSION, &mut models)?;
    }
    for model in models {
        let relative = model.strip_prefix(root).unwrap_or(&model).to_path_buf();
        let text = read(&model)?;
        let lines: Vec<&str> = lines_of(&text).collect();
        let commented = inside_lean_block_comments(&lines);
        for (index, line) in lines.iter().enumerate() {
            if commented[index] {
                continue;
            }
            let Some(rest) = line.trim().strip_prefix(LEAN_REFERENCE) else {
                continue;
            };
            match lean_declaration_below(&lines, index) {
                Some(name) => references.push(Reference {
                    identifier: rest.trim().to_string(),
                    test: relative.clone(),
                    name,
                    line: index + 1,
                }),
                None => refusals.push(format!(
                    "{}:{}: a `-- spec:` line stands directly above a `{}`",
                    display(&relative),
                    index + 1,
                    LEAN_DECLARATIONS.join("`, `")
                )),
            }
        }
    }
    for reference in &references {
        if !is_identifier(&reference.identifier) {
            refusals.push(format!(
                "{}:{}: `{}` is no rule identifier",
                display(&reference.test),
                reference.line,
                reference.identifier
            ));
        }
    }
    if refusals.is_empty() {
        Ok(references)
    } else {
        Err(refusals.join("\n"))
    }
}

/// Checks that every reference names one of `rules`.
pub fn check_references(rules: &[Rule], references: &[Reference]) -> Result<(), String> {
    let refusals: Vec<String> = references
        .iter()
        .filter(|reference| {
            !rules
                .iter()
                .any(|rule| rule.identifier == reference.identifier)
        })
        .map(|reference| {
            format!(
                "{}:{}: `{}` names no rule of the specification",
                display(&reference.test),
                reference.line,
                reference.identifier
            )
        })
        .collect();
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// A design document's pointer at a rule of the book: `r[<identifier>]` in
/// a code span, which the documents write so that a renamed rule breaks the
/// check instead of leaving a stale name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    pub identifier: String,
    pub document: PathBuf,
    pub line: usize,
}

/// The Markdown files directly in `directory`, sorted; none when it does
/// not exist.
pub(crate) fn markdown_files_in(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    if !directory.is_dir() {
        return Ok(found);
    }
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("{}: cannot be read: {error}", display(directory)))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("{}: cannot be read: {error}", display(directory)))?
            .path();
        if path.is_file() && path.extension().is_some_and(|extension| extension == "md") {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// Every pointer `CLAUDE.md`, the documents directly in `docs/` -- the
/// open work and the progress among them -- the design documents
/// directly below `docs/design/` and the issues under `docs/issues/` make
/// to a rule. Only a span that is a
/// backtick, `r[`, the identifier, `]` and a backtick is one, so that
/// `` `ns-next-analyzer[.exe]` `` is not; a fenced block holds samples and
/// is skipped. A pointer is no test's reference, so the rendered book lists
/// it nowhere.
pub fn pointers_in(root: &Path) -> Result<Vec<Pointer>, String> {
    let mut documents = vec![root.join("CLAUDE.md")];
    documents.extend(markdown_files_in(&root.join("docs"))?);
    documents.extend(markdown_files_in(&root.join("docs/design"))?);
    documents.extend(markdown_files_in(&root.join("docs/issues"))?);
    let mut pointers = Vec::new();
    let mut refusals = Vec::new();
    for path in documents {
        if !path.is_file() {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let text = read(&path)?;
        walk_markdown(&text, |line, content, place| {
            if !place.is_outside() {
                return;
            }
            let mut rest = content;
            while let Some(start) = rest.find("`r[") {
                let after = &rest[start + 3..];
                let Some(end) = after.find("]`") else {
                    break;
                };
                let identifier = &after[..end];
                if is_identifier(identifier) {
                    pointers.push(Pointer {
                        identifier: identifier.to_string(),
                        document: relative.clone(),
                        line,
                    });
                } else {
                    refusals.push(format!(
                        "{}:{line}: `r[{identifier}]` is no rule identifier",
                        display(&relative)
                    ));
                }
                rest = &after[end + 2..];
            }
        });
    }
    if refusals.is_empty() {
        Ok(pointers)
    } else {
        Err(refusals.join("\n"))
    }
}

/// Checks that every pointer names one of `rules`.
pub fn check_pointers(rules: &[Rule], pointers: &[Pointer]) -> Result<(), String> {
    let refusals: Vec<String> = pointers
        .iter()
        .filter(|pointer| {
            !rules
                .iter()
                .any(|rule| rule.identifier == pointer.identifier)
        })
        .map(|pointer| {
            format!(
                "{}:{}: `r[{}]` names no rule of the specification",
                display(&pointer.document),
                pointer.line,
                pointer.identifier
            )
        })
        .collect();
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// `text` with the characters HTML gives a meaning escaped.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The tests and the formal model's declarations that name `identifier`,
/// each once, in order, as their file and their name: a Rust test's
/// function, a declaration's name, or nothing for a golden, whose file is
/// the test.
fn tests_of(identifier: &str, references: &[Reference]) -> Vec<(String, String)> {
    let mut tests: Vec<(String, String)> = Vec::new();
    for reference in references {
        let test = (display(&reference.test), reference.name.clone());
        if reference.identifier == identifier && !tests.contains(&test) {
            tests.push(test);
        }
    }
    tests
}

/// A rule's tests, the formal model's declarations and the detectors as
/// its anchor shows them: a list folded shut by default, since a rule may
/// name dozens of tests and the prose around it is what a reader reads
/// first, or `none yet`, or, for a rule marked undetected, `none,
/// undetected`. A Rust test and a declaration show their name and, beneath
/// it, their file; a golden its file alone; a detector its name and its
/// kind. A declaration is counted apart from the tests, since a theorem
/// proves its rule where a test checks examples of it. The HTML stays on
/// one line, so that Markdown takes it as one HTML block.
fn listed_checks(tests: &[(String, String)], detectors: &[&Detector], undetected: bool) -> String {
    if tests.is_empty() && detectors.is_empty() {
        let text = if undetected {
            "none, undetected"
        } else {
            "none yet"
        };
        return format!("<span class=\"rule-tests\">tests: {text}</span>");
    }
    let count = |number: usize, noun: &str| {
        let plural = if number == 1 { "" } else { "s" };
        format!("{number} {noun}{plural}")
    };
    let declarations = tests
        .iter()
        .filter(|(file, _)| file.ends_with(LEAN_EXTENSION))
        .count();
    let mut counts = Vec::new();
    if tests.len() > declarations {
        counts.push(count(tests.len() - declarations, "test"));
    }
    if declarations > 0 {
        counts.push(count(declarations, "declaration"));
    }
    if !detectors.is_empty() {
        counts.push(count(detectors.len(), "detector"));
    }
    let mut items: String = tests
        .iter()
        .map(|(file, name)| {
            if name.is_empty() {
                format!("<li><code>{}</code></li>", escape(file))
            } else {
                format!(
                    "<li><code>{}</code><span class=\"test-file\">{}</span></li>",
                    escape(name),
                    escape(file)
                )
            }
        })
        .collect();
    for detector in detectors {
        items.push_str(&format!(
            "<li><code>{}</code><span class=\"test-file\">{}</span></li>",
            escape(&detector.name),
            detector.kind.caption()
        ));
    }
    format!(
        "<details class=\"rule-tests\"><summary>{}</summary><ul>{items}</ul></details>",
        counts.join(", ")
    )
}

/// The rules of `chapter` marked `Undetected:`: only the VM invariants
/// take that line, so in any other chapter it is text and marks nothing.
fn undetected_of(markdown: &str, chapter: &Path) -> Vec<String> {
    if chapter == Path::new(VM_CHAPTER) {
        undetected_in(markdown)
    } else {
        Vec::new()
    }
}

/// A chapter with each rule line made an anchor that lists the rule's checks.
fn processed_chapter(
    markdown: &str,
    chapter: &Path,
    references: &[Reference],
    detectors: &[Detector],
) -> String {
    let undetected = undetected_of(markdown, chapter);
    let mut processed = String::new();
    let _ = walk_markdown(markdown, |_, line, place| {
        match rule_line(line).filter(|_| place.is_outside()) {
            Some(identifier) => {
                processed.push_str(&format!(
                    "<div class=\"rule\" id=\"r-{identifier}\"><a href=\"#r-{identifier}\">[{identifier}]</a> \
                     {}</div>\n\n",
                    listed_checks(
                        &tests_of(identifier, references),
                        &detectors_of(identifier, detectors),
                        undetected.iter().any(|known| known == identifier)
                    )
                ));
            }
            None => {
                processed.push_str(line);
                processed.push('\n');
            }
        }
    });
    processed
}

/// The appendix of the rules nothing checks, chapter by chapter: no test and
/// no detector names them. A rule marked `Undetected:` stays, and says so.
fn untested_rules(
    rules: &[Rule],
    references: &[Reference],
    detectors: &[Detector],
    undetected: &[String],
    chapters: &[PathBuf],
) -> String {
    let mut text = String::from(
        "# Untested rules\n\nThe rules no golden, no Rust test and no detector names yet, chapter by chapter.\n",
    );
    let mut any = false;
    for chapter in chapters {
        let untested: Vec<&Rule> = rules
            .iter()
            .filter(|rule| {
                &rule.chapter == chapter
                    && tests_of(&rule.identifier, references).is_empty()
                    && detectors_of(&rule.identifier, detectors).is_empty()
            })
            .collect();
        if untested.is_empty() {
            continue;
        }
        any = true;
        text.push_str(&format!("\n## {}\n\n", display(chapter)));
        for rule in untested {
            let page = display(chapter).replace(".md", ".html");
            let note = if undetected.contains(&rule.identifier) {
                " (undetected)"
            } else {
                ""
            };
            text.push_str(&format!(
                "- [`{}`]({page}#r-{}){note}\n",
                rule.identifier, rule.identifier
            ));
        }
    }
    if !any {
        text.push_str("\nEvery rule has a test.\n");
    }
    text
}

/// Fails unless `mdbook --version` names the release the book is rendered with.
fn check_mdbook() -> Result<(), String> {
    let wanted = format!(
        "the specification needs mdBook {MDBOOK_VERSION}: cargo install mdbook --locked --version {MDBOOK_VERSION}"
    );
    let output = std::process::Command::new("mdbook")
        .arg("--version")
        .output()
        .map_err(|_| wanted.clone())?;
    let version = String::from_utf8_lossy(&output.stdout);
    if version.trim() == format!("mdbook v{MDBOOK_VERSION}") {
        Ok(())
    } else {
        Err(format!("{wanted} (found {})", version.trim()))
    }
}

/// The book's `book.toml` pointed at the processed copy: its sources in
/// `src`, its HTML in `html`; refused when the text is not the form those
/// two edits expect, rather than left unpointed.
fn output_configuration(configuration: &str) -> Result<String, String> {
    let configuration = configuration.replace("\r\n", "\n");
    for expected in ["src = \".\"", "[build]\n"] {
        if !configuration.contains(expected) {
            return Err(format!(
                "docs/spec/book.toml: `{}` is where the copy is pointed, and it is missing",
                expected.trim_end()
            ));
        }
    }
    Ok(configuration
        .replace("src = \".\"", "src = \"src\"")
        .replace("[build]\n", "[build]\nbuild-dir = \"html\"\n"))
}

/// Checks the book and renders it into `output`: the processed chapters in
/// `output/src`, the HTML in `output/html`.
pub fn render(root: &Path, output: &Path) -> Result<(), String> {
    let book = root.join("docs/spec");
    let rules = book_rules(&book)?;
    let references = references_in(root)?;
    check_references(&rules, &references)?;
    check_pointers(&rules, &pointers_in(root)?)?;
    let detectors = detectors_in(&read(&book.join(VM_CHAPTER))?, Path::new(VM_CHAPTER))?;
    let stress_modes = crate::stress_detectors();
    let stress_modes: Vec<&str> = stress_modes.iter().map(String::as_str).collect();
    check_detectors(&rules, &detectors, &stress_modes)?;
    check_invariants(&book, &rules, &references, &detectors)?;
    check_links(&book)?;
    check_mdbook()?;
    let chapters = book_chapters(&book)?;
    let source = output.join("src");
    let mut undetected = Vec::new();
    for chapter in &chapters {
        undetected.extend(undetected_of(&read(&book.join(chapter))?, chapter));
    }
    let _ = std::fs::remove_dir_all(output);
    let write = |path: &Path, contents: &str| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: cannot be created: {error}", display(parent)))?;
        }
        std::fs::write(path, contents)
            .map_err(|error| format!("{}: cannot be written: {error}", display(path)))
    };
    for chapter in &chapters {
        let markdown = read(&book.join(chapter))?;
        write(
            &source.join(chapter),
            &processed_chapter(&markdown, chapter, &references, &detectors),
        )?;
    }
    let mut summary = read(&book.join("SUMMARY.md"))?.replace("\r\n", "\n");
    if !summary.ends_with('\n') {
        summary.push('\n');
    }
    summary.push_str("- [Untested rules](untested-rules.md)\n");
    write(&source.join("SUMMARY.md"), &summary)?;
    write(
        &source.join("untested-rules.md"),
        &untested_rules(&rules, &references, &detectors, &undetected, &chapters),
    )?;
    let configuration = output_configuration(&read(&book.join("book.toml"))?)?;
    write(&output.join("book.toml"), &configuration)?;
    // `additional-css` is relative to the book's root, which the copy moves.
    write(&output.join("book.css"), &read(&book.join("book.css"))?)?;
    let status = std::process::Command::new("mdbook")
        .arg("build")
        .arg(output)
        .status()
        .map_err(|error| format!("mdbook build: could not start: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("mdbook build ({status})"))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A scratch directory of the test's own below the system's temporary
    /// directory, removed when it is dropped.
    pub(crate) struct Scratch(pub(crate) PathBuf);

    impl Scratch {
        pub(crate) fn new(name: &str) -> Scratch {
            let path = std::env::temp_dir()
                .join(format!("ns-next-xtask-spec-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create the scratch directory");
            Scratch(path)
        }

        pub(crate) fn write(&self, relative: &str, contents: &str) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().expect("a parent"))
                .expect("create the directory");
            std::fs::write(path, contents).expect("write the file");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn repository_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask lies inside the repository")
            .to_path_buf()
    }

    fn identifiers(rules: &[Rule]) -> Vec<&str> {
        rules.iter().map(|rule| rule.identifier.as_str()).collect()
    }

    #[test]
    fn a_rule_line_outside_a_fenced_block_is_a_rule() {
        let rules = rules_in(
            "intro\r\n\r\nr[lex.comment.line]\r\nA comment ...\r\n",
            Path::new("lexical.md"),
        )
        .expect("well formed");
        assert_eq!(
            rules,
            [Rule {
                identifier: "lex.comment.line".to_string(),
                chapter: PathBuf::from("lexical.md"),
                line: 3,
            }]
        );
    }

    #[test]
    fn a_rule_line_inside_a_fenced_block_is_text() {
        let rules = rules_in(
            "```\nr[lex.inside]\n```\n\n````text\n```\nr[lex.deeper]\n```\n````\nr[lex.after]\n",
            Path::new("lexical.md"),
        )
        .expect("well formed");
        assert_eq!(identifiers(&rules), ["lex.after"]);
    }

    /// CommonMark: a backtick fence's info string holds no backtick, so a
    /// line that opens with a code span of three backticks opens no fence.
    #[test]
    fn a_line_opening_with_a_code_span_is_no_fence() {
        let rules = rules_in(
            "r[syntax.first]\nrefused,\n``` `super` is followed (§5.10) ```.\n\nr[syntax.second]\n",
            Path::new("grammar.md"),
        )
        .expect("well formed");
        assert_eq!(identifiers(&rules), ["syntax.first", "syntax.second"]);
    }

    #[test]
    fn a_fence_inside_a_list_item_hides_its_rule_lines() {
        let rules = rules_in(
            "- an item:\n\n    ```text\n    r[lex.sample]\n    ```\n\nr[lex.after]\n",
            Path::new("lexical.md"),
        )
        .expect("well formed");
        assert_eq!(identifiers(&rules), ["lex.after"]);
    }

    /// A rule line stands at the start of its line, so an indented code
    /// block's `r[...]` is a sample.
    #[test]
    fn an_indented_rule_line_is_text() {
        let rules = rules_in("text\n\n    r[lex.indented]\n", Path::new("lexical.md"))
            .expect("well formed");
        assert!(rules.is_empty(), "{rules:?}");
    }

    #[test]
    fn a_rule_line_with_words_after_it_is_refused() {
        let refusal = rules_in("intro\nr[lex.a] and more\n", Path::new("lexical.md"))
            .expect_err("words after the rule");
        assert!(refusal.contains("lexical.md:2"), "{refusal}");
    }

    #[test]
    fn an_unclosed_fence_is_refused() {
        let refusal = rules_in("intro\n```text\nr[lex.a]\n", Path::new("lexical.md"))
            .expect_err("an unclosed fence");
        assert!(refusal.contains("lexical.md:2"), "{refusal}");
    }

    #[test]
    fn a_malformed_identifier_is_refused() {
        for (identifier, line) in [
            ("Lex.comment", 2),
            ("lex..comment", 2),
            ("lex.", 2),
            ("9lex", 2),
            ("lex.comment_line", 2),
            ("", 2),
        ] {
            let markdown = format!("intro\nr[{identifier}]\n");
            let refusal =
                rules_in(&markdown, Path::new("lexical.md")).expect_err("a malformed identifier");
            assert!(
                refusal.contains("lexical.md") && refusal.contains(&format!(":{line}")),
                "`{identifier}`: {refusal}"
            );
        }
    }

    #[test]
    fn a_duplicate_identifier_is_refused() {
        let scratch = Scratch::new("duplicate");
        scratch.write("SUMMARY.md", "# Summary\n\n- [A](a.md)\n- [B](b.md)\n");
        scratch.write("a.md", "# A\n\nr[syntax.outer.alone]\nText.\n");
        scratch.write("b.md", "# B\n\nr[syntax.outer.alone]\nText.\n");
        let refusal = book_rules(&scratch.0).expect_err("a duplicate");
        assert!(
            refusal.contains("syntax.outer.alone")
                && refusal.contains("a.md")
                && refusal.contains("b.md"),
            "{refusal}"
        );
    }

    #[test]
    fn a_chapter_missing_from_the_summary_is_refused() {
        let scratch = Scratch::new("missing");
        scratch.write("SUMMARY.md", "# Summary\n\n[Intro](intro.md)\n");
        scratch.write("intro.md", "# Intro\n");
        scratch.write("part/orphan.md", "# Orphan\n");
        let refusal = book_rules(&scratch.0).expect_err("an orphan chapter");
        assert!(refusal.contains("orphan.md"), "{refusal}");
    }

    #[test]
    fn a_summary_entry_without_a_file_is_refused() {
        let scratch = Scratch::new("absent");
        scratch.write("SUMMARY.md", "# Summary\n\n- [Gone](gone.md)\n");
        let refusal = book_rules(&scratch.0).expect_err("an absent chapter");
        assert!(refusal.contains("gone.md"), "{refusal}");
    }

    #[test]
    fn a_golden_and_a_rust_test_refer_to_rules() {
        let scratch = Scratch::new("references");
        scratch.write(
            "goldens/language/outer.toml",
            "stdout = '''\nrules = not this one\n'''\nrules = [\"syntax.outer.alone\", \"lex.identifier\"]\n",
        );
        scratch.write(
            "crates/ns-syntax/src/parser.rs",
            "fn code() {}\n\n    // spec: syntax.outer.send\n    #[test]\n    fn outer() {}\n",
        );
        let mut references = references_in(&scratch.0).expect("readable");
        references.sort_by(|left, right| left.identifier.cmp(&right.identifier));
        let found: Vec<(&str, usize)> = references
            .iter()
            .map(|reference| (reference.identifier.as_str(), reference.line))
            .collect();
        assert_eq!(
            found,
            [
                ("lex.identifier", 4),
                ("syntax.outer.alone", 4),
                ("syntax.outer.send", 3)
            ]
        );
    }

    /// The identifiers a golden's `.toml` names, read through `references_in`.
    fn golden_identifiers(name: &str, toml: &str) -> Result<Vec<String>, String> {
        let scratch = Scratch::new(name);
        scratch.write("goldens/a.toml", toml);
        Ok(references_in(&scratch.0)?
            .into_iter()
            .map(|reference| reference.identifier)
            .collect())
    }

    /// Every TOML spelling of the list counts, so that no reference a
    /// golden makes can escape the check.
    #[test]
    fn every_toml_spelling_of_a_goldens_rules_is_read() {
        for (name, toml) in [
            ("multi-line", "rules = [\n  \"lex.a\",\n  \"lex.b\",\n]\n"),
            ("commented", "rules = [\"lex.a\", \"lex.b\"] # the two\n"),
            (
                "after-a-quote",
                "stdout = \"\\\"\\\"\\\"\"\nrules = [\"lex.a\", \"lex.b\"]\n",
            ),
            (
                "literal",
                "stdout = '''\nrules = [\"lex.no\"]\n'''\nrules = ['lex.a', 'lex.b']\n",
            ),
        ] {
            assert_eq!(
                golden_identifiers(name, toml).expect(name),
                ["lex.a", "lex.b"],
                "{name}"
            );
        }
    }

    #[test]
    fn a_goldens_rules_that_are_no_list_of_identifiers_are_refused() {
        for (name, toml) in [
            ("string", "rules = \"lex.a\"\n"),
            ("number", "rules = [1]\n"),
            ("invalid", "rules = [\n"),
        ] {
            let refusal = golden_identifiers(name, toml).expect_err(name);
            assert!(refusal.contains("a.toml"), "{name}: {refusal}");
        }
    }

    #[test]
    fn a_reference_to_no_rule_is_reported() {
        let rules = [Rule {
            identifier: "syntax.outer.alone".to_string(),
            chapter: PathBuf::from("grammar.md"),
            line: 3,
        }];
        let references = [Reference {
            identifier: "syntax.nothing".to_string(),
            test: PathBuf::from("goldens/language/outer.toml"),
            name: String::new(),
            line: 4,
        }];
        let refusal = check_references(&rules, &references).expect_err("no such rule");
        assert!(
            refusal.contains("syntax.nothing") && refusal.contains("outer.toml"),
            "{refusal}"
        );
    }

    #[test]
    fn a_link_to_no_rule_is_refused() {
        let scratch = Scratch::new("links");
        scratch.write("SUMMARY.md", "# Summary\n\n- [A](a.md)\n- [B](part/b.md)\n");
        scratch.write(
            "a.md",
            "# A\n\nr[lex.here]\nSee [here](#r-lex.here) and [there](part/b.md#r-syntax.there).\n",
        );
        scratch.write(
            "part/b.md",
            "# B\n\nr[syntax.there]\nSee [a](../a.md#r-lex.here), [gone](../a.md#r-lex.gone) and [wrong](#r-lex.here).\n",
        );
        let refusal = check_links(&scratch.0).expect_err("two dangling links");
        assert!(refusal.contains("lex.gone"), "{refusal}");
        assert!(refusal.contains("part/b.md:4"), "{refusal}");
        assert_eq!(refusal.lines().count(), 2, "{refusal}");
    }

    #[test]
    fn a_link_to_no_chapter_is_refused() {
        let scratch = Scratch::new("chapter-links");
        scratch.write("SUMMARY.md", "# Summary\n\n- [A](a.md)\n- [B](part/b.md)\n");
        scratch.write(
            "a.md",
            "# A\n\nSee [B](part/b.md), [gone](part/gone.md) and [web](https://example.org/x.md).\n",
        );
        scratch.write("part/b.md", "# B\n\nSee [A](../a.md#a).\n");
        let refusal = check_links(&scratch.0).expect_err("one dangling link");
        assert!(
            refusal.contains("part/gone.md") && refusal.contains("a.md:3"),
            "{refusal}"
        );
        assert_eq!(refusal.lines().count(), 1, "{refusal}");
    }

    /// A `// spec:` line belongs to the test right below it, which the book
    /// names beside its file.
    #[test]
    fn a_rust_reference_stands_directly_above_a_test() {
        let scratch = Scratch::new("rust-references");
        scratch.write(
            "crates/a/src/lib.rs",
            "    // spec: lex.a\n    // spec: lex.b\n    #[test]\n    fn named() {}\n",
        );
        let references = references_in(&scratch.0).expect("readable");
        let found: Vec<(&str, &str)> = references
            .iter()
            .map(|reference| (reference.identifier.as_str(), reference.name.as_str()))
            .collect();
        assert_eq!(found, [("lex.a", "named"), ("lex.b", "named")]);
        scratch.write("crates/a/src/lib.rs", "// spec: lex.a\nfn helper() {}\n");
        let refusal = references_in(&scratch.0).expect_err("no test below");
        assert!(refusal.contains("lib.rs:1"), "{refusal}");
    }

    #[test]
    fn a_spec_line_above_a_test_of_both_lowerings_names_it() {
        let scratch = Scratch::new("lowering-references");
        scratch.write(
            "crates/a/tests/b.rs",
            "ns_runtime::for_each_lowering! {\n    /// Doc.\n    #[cfg(debug_assertions)]\n    // spec: lex.a\n    fn both(lowering) {\n        let _ = lowering;\n    }\n}\n",
        );
        let references = references_in(&scratch.0).expect("readable");
        let found: Vec<(&str, &str)> = references
            .iter()
            .map(|reference| (reference.identifier.as_str(), reference.name.as_str()))
            .collect();
        assert_eq!(found, [("lex.a", "both")]);
        scratch.write(
            "crates/a/tests/b.rs",
            "other_macro! {\n    // spec: lex.a\n    fn both(lowering) {}\n}\n",
        );
        let refusal = references_in(&scratch.0).expect_err("no test below");
        assert!(refusal.contains("b.rs:2"), "{refusal}");
    }

    /// The names the references in the Lean source `text` find, or the
    /// refusal, read through `references_in` from a scratch formal model.
    fn lean_references(name: &str, text: &str) -> Result<Vec<(String, String)>, String> {
        let scratch = Scratch::new(name);
        scratch.write("formal-model/FormalModel/Lexer.lean", text);
        Ok(references_in(&scratch.0)?
            .into_iter()
            .map(|reference| (reference.identifier, reference.name))
            .collect())
    }

    /// A `-- spec:` line belongs to the declaration right below it --
    /// attributes and modifiers before its keyword allowed -- which the
    /// book names beside its file.
    #[test]
    fn a_lean_reference_stands_directly_above_a_declaration() {
        let text = "namespace FormalModel\n\n-- spec: lex.a\n-- spec: lex.b\ntheorem lexes_uniquely (text : String) : True := trivial\n\n-- spec: lex.c\n@[simp] private def tokens : List Nat := []\n\n-- spec: lex.d\n@[reducible]\nprotected abbrev Spacing := Bool\n\n-- spec: lex.e\ninductive Token where\n  | joined\n\n-- spec: lex.f\nstructure Piece where\n  length : Nat\n\n-- spec: lex.h\nnoncomputable def choose: Nat := 0\n\nend FormalModel\n";
        let found = lean_references("lean-references", text).expect("readable");
        let expected = [
            ("lex.a", "lexes_uniquely"),
            ("lex.b", "lexes_uniquely"),
            ("lex.c", "tokens"),
            ("lex.d", "Spacing"),
            ("lex.e", "Token"),
            ("lex.f", "Piece"),
            ("lex.h", "choose"),
        ]
        .map(|(identifier, name)| (identifier.to_string(), name.to_string()));
        assert_eq!(found, expected);
    }

    /// A `-- spec:` line above anything else -- a comment, a blank line,
    /// a `namespace`, an instance, an unclosed attribute -- refers to nothing
    /// the book could name, and is refused at its line.
    #[test]
    fn a_lean_reference_above_no_declaration_is_refused() {
        for (name, text, line) in [
            (
                "lean-blank",
                "-- spec: lex.a\n\ntheorem named : True := trivial\n",
                1,
            ),
            (
                "lean-comment",
                "theorem first : True := trivial\n-- spec: lex.a\n-- a comment\ndef named := 0\n",
                2,
            ),
            (
                "lean-namespace",
                "-- spec: lex.a\nnamespace FormalModel\n",
                1,
            ),
            (
                "lean-instance",
                "-- spec: lex.a\ninstance : Inhabited Nat := ⟨0⟩\n",
                1,
            ),
            ("lean-end", "def named := 0\n-- spec: lex.a\n", 2),
            (
                "lean-example",
                "-- spec: lex.a\nexample : True := trivial\n",
                1,
            ),
            (
                "lean-unclosed",
                "-- spec: lex.a\n@[simp theorem named : True := trivial\n",
                1,
            ),
        ] {
            let refusal = lean_references(name, text).expect_err(name);
            assert!(
                refusal.contains(&format!("Lexer.lean:{line}")) && refusal.contains("`theorem`"),
                "{name}: {refusal}"
            );
        }
    }

    /// A `-- spec:` line inside a block comment -- a doc comment, a module
    /// doc, nested comments counted -- is quoted text and refers to
    /// nothing; one after the comment closes is read, and neither a line
    /// comment's `/-` nor a string's opens one.
    #[test]
    fn a_lean_reference_inside_a_block_comment_is_text() {
        let text = "/-! A module doc.\n-- spec: lex.module\n-/\n/-- A doc comment.\n-- spec: lex.doc -/\ndef documented := 0\n/- outer /- inner -/\n-- spec: lex.nested\n-/\n-- spec: lex.after\ntheorem after : True := trivial\n-- not opened: /-\ndef quoted := \"/-\"\n-- spec: lex.last\ndef last := 0\n";
        let found = lean_references("lean-block-comments", text).expect("readable");
        let expected = [("lex.after", "after"), ("lex.last", "last")]
            .map(|(identifier, name)| (identifier.to_string(), name.to_string()));
        assert_eq!(found, expected);
    }

    /// A character literal opens no string -- `'"'` among them, and the
    /// escapes `'\''` and `'\\'` -- so that a `/-` after it on its line
    /// still opens a block comment; a prime in a name, as in `x'`, opens
    /// no literal.
    #[test]
    fn a_lean_character_literal_opens_no_string() {
        let text = indoc::indoc! {r#"
            def quote := '"' /- a comment
            -- spec: lex.hidden
            -/
            def escapes := ['\'', '\\', '\u{41}'] /- another
            -- spec: lex.escaped
            -/
            def primed' := "a" /- a third
            -- spec: lex.primed
            -/
            -- spec: lex.read
            def read := 0
        "#};
        let found = lean_references("lean-character-literals", text).expect("readable");
        assert_eq!(found, [("lex.read".to_string(), "read".to_string())]);
    }

    /// The book counts a declaration of the formal model apart from the
    /// tests, and shows it as a Rust test, its name above its file.
    #[test]
    fn a_rules_declarations_are_listed_beside_its_tests() {
        let references = [
            Reference {
                identifier: "lex.a".to_string(),
                test: PathBuf::from("crates/a/tests/b.rs"),
                name: "checked".to_string(),
                line: 1,
            },
            Reference {
                identifier: "lex.a".to_string(),
                test: PathBuf::from("formal-model/FormalModel/Lexer.lean"),
                name: "lexes_uniquely".to_string(),
                line: 1,
            },
        ];
        let processed = processed_chapter("r[lex.a]\n", Path::new("lexical.md"), &references, &[]);
        assert!(
            processed.contains(
                "<summary>1 test, 1 declaration</summary><ul>\
                 <li><code>checked</code><span class=\"test-file\">crates/a/tests/b.rs</span></li>\
                 <li><code>lexes_uniquely</code><span class=\"test-file\">formal-model/FormalModel/Lexer.lean</span></li>"
            ),
            "{processed}"
        );
    }

    /// A Lean reference is held to the book as every other is: a malformed
    /// identifier is refused while reading, an unknown rule by the check.
    #[test]
    fn a_lean_reference_to_no_rule_is_refused() {
        let refusal = lean_references("lean-malformed", "-- spec: Lex.a\ndef named := 0\n")
            .expect_err("a malformed identifier");
        assert!(refusal.contains("Lexer.lean:1"), "{refusal}");
        let scratch = Scratch::new("lean-unknown");
        scratch.write(
            "formal-model/FormalModel.lean",
            "-- spec: lex.gone\ntheorem named : True := trivial\n",
        );
        let references = references_in(&scratch.0).expect("readable");
        let rules = [Rule {
            identifier: "lex.here".to_string(),
            chapter: PathBuf::from("lexical.md"),
            line: 3,
        }];
        let refusal = check_references(&rules, &references).expect_err("no such rule");
        assert!(
            refusal.contains("lex.gone") && refusal.contains("FormalModel.lean:1"),
            "{refusal}"
        );
    }

    /// Lake's directory holds the dependencies' sources, which refer to no
    /// rule of the book, and is not read.
    #[test]
    fn lakes_directory_is_not_read() {
        let scratch = Scratch::new("lean-lake");
        scratch.write(
            "formal-model/.lake/packages/batteries/Batteries.lean",
            "-- spec: anything\n",
        );
        assert_eq!(references_in(&scratch.0).expect("readable"), []);
    }

    #[test]
    fn a_rules_tests_are_a_list_folded_shut() {
        let reference = |identifier: &str, name: &str| Reference {
            identifier: identifier.to_string(),
            test: PathBuf::from("crates/a/tests/b.rs"),
            name: name.to_string(),
            line: 1,
        };
        let references = [
            reference("lex.a", "first"),
            reference("lex.a", "second<T>"),
            reference("lex.b", ""),
        ];
        let processed = processed_chapter(
            "r[lex.a]\nr[lex.b]\nr[lex.c]\n",
            Path::new("lexical.md"),
            &references,
            &[],
        );
        let lines: Vec<&str> = processed.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(
            lines,
            [
                "<div class=\"rule\" id=\"r-lex.a\"><a href=\"#r-lex.a\">[lex.a]</a> \
                 <details class=\"rule-tests\"><summary>2 tests</summary><ul>\
                 <li><code>first</code><span class=\"test-file\">crates/a/tests/b.rs</span></li>\
                 <li><code>second&lt;T&gt;</code><span class=\"test-file\">crates/a/tests/b.rs</span></li>\
                 </ul></details></div>",
                "<div class=\"rule\" id=\"r-lex.b\"><a href=\"#r-lex.b\">[lex.b]</a> \
                 <details class=\"rule-tests\"><summary>1 test</summary><ul>\
                 <li><code>crates/a/tests/b.rs</code></li></ul></details></div>",
                "<div class=\"rule\" id=\"r-lex.c\"><a href=\"#r-lex.c\">[lex.c]</a> \
                 <span class=\"rule-tests\">tests: none yet</span></div>",
            ]
        );
    }

    #[test]
    fn a_book_toml_that_cannot_be_pointed_at_the_copy_is_refused() {
        let pointed =
            output_configuration("[book]\nsrc = \".\"\n\n[build]\ncreate-missing = false\n")
                .expect("the book's own form");
        assert!(pointed.contains("src = \"src\"") && pointed.contains("build-dir = \"html\""));
        output_configuration("[book]\nsrc=\".\"\n").expect_err("another spelling");
    }

    #[test]
    fn every_link_of_the_book_names_a_rule_of_its_chapter() {
        check_links(&repository_root().join("docs/spec")).expect("every rule link resolves");
    }

    #[test]
    fn every_rule_of_the_book_is_well_formed_and_unique() {
        book_rules(&repository_root().join("docs/spec")).expect("the book's rules");
    }

    #[test]
    fn every_reference_names_a_rule_of_the_book() {
        let root = repository_root();
        let rules = book_rules(&root.join("docs/spec")).expect("the book's rules");
        let references = references_in(&root).expect("the tests' references");
        check_references(&rules, &references).expect("every reference names a rule");
    }

    /// A scratch repository with a one-rule book and `contents` as the
    /// design document `docs/design/a.md`.
    fn pointer_scratch(name: &str, document: &str, contents: &str) -> Scratch {
        let scratch = Scratch::new(name);
        scratch.write("docs/spec/SUMMARY.md", "# Summary\n\n- [A](a.md)\n");
        scratch.write("docs/spec/a.md", "r[vm.sample]\nA rule.\n");
        scratch.write(document, contents);
        scratch
    }

    #[test]
    fn a_pointer_to_a_rule_of_the_book_is_accepted() {
        let scratch = pointer_scratch("pointer-ok", "docs/design/a.md", "see `r[vm.sample]`\n");
        let rules = book_rules(&scratch.0.join("docs/spec")).expect("the book");
        let pointers = pointers_in(&scratch.0).expect("the pointers");
        assert_eq!(pointers.len(), 1);
        assert_eq!(pointers[0].identifier, "vm.sample");
        assert_eq!(pointers[0].line, 1);
        check_pointers(&rules, &pointers).expect("a rule of the book");
    }

    #[test]
    fn a_pointer_to_no_rule_is_refused() {
        let scratch = pointer_scratch(
            "pointer-none",
            "docs/design/a.md",
            "one\ntwo\n`r[vm.none]`\n",
        );
        let rules = book_rules(&scratch.0.join("docs/spec")).expect("the book");
        let pointers = pointers_in(&scratch.0).expect("the pointers");
        let refusal = check_pointers(&rules, &pointers).expect_err("no such rule");
        assert_eq!(
            refusal,
            "docs/design/a.md:3: `r[vm.none]` names no rule of the specification"
        );
    }

    #[test]
    fn a_pointer_in_a_fenced_block_is_a_sample() {
        let scratch = pointer_scratch(
            "pointer-fence",
            "docs/design/a.md",
            "```\n`r[vm.none]`\n```\n",
        );
        assert!(pointers_in(&scratch.0).expect("the pointers").is_empty());
    }

    #[test]
    fn a_bare_identifier_is_no_pointer() {
        let scratch = pointer_scratch(
            "pointer-bare",
            "docs/design/a.md",
            "`vm.rs` and `image.bound.sizing` and `ns-next-analyzer[.exe]`\n",
        );
        assert!(pointers_in(&scratch.0).expect("the pointers").is_empty());
    }

    #[test]
    fn a_malformed_pointer_is_refused() {
        let scratch = pointer_scratch("pointer-bad", "CLAUDE.md", "`r[Vm.X]`\n");
        let refusal = pointers_in(&scratch.0).expect_err("malformed");
        assert_eq!(refusal, "CLAUDE.md:1: `r[Vm.X]` is no rule identifier");
    }

    /// The documents of `docs/` itself -- the open work, the progress --
    /// point at rules as the design documents do.
    #[test]
    fn a_pointer_in_a_document_of_docs_is_read() {
        let scratch = pointer_scratch("pointer-docs", "docs/OPEN-WORK.md", "`r[vm.none]`\n");
        let pointers = pointers_in(&scratch.0).expect("the pointers");
        assert_eq!(pointers.len(), 1);
        assert_eq!(pointers[0].document, Path::new("docs/OPEN-WORK.md"));
    }

    #[test]
    fn every_pointer_names_a_rule_of_the_book() {
        let root = repository_root();
        let rules = book_rules(&root.join("docs/spec")).expect("the book's rules");
        let pointers = pointers_in(&root).expect("the documents' pointers");
        check_pointers(&rules, &pointers).expect("every pointer names a rule");
    }

    fn detector(name: &str, kind: DetectorKind) -> Detector {
        Detector {
            name: name.to_string(),
            kind,
            rules: vec!["vm.a".to_string()],
            line: 1,
        }
    }

    #[test]
    fn a_rules_detectors_are_listed_beside_its_tests() {
        let references = [Reference {
            identifier: "vm.a".to_string(),
            test: PathBuf::from("crates/a/tests/b.rs"),
            name: "first".to_string(),
            line: 1,
        }];
        let one = processed_chapter(
            "r[vm.a]\n",
            Path::new(VM_CHAPTER),
            &references,
            &[detector("COLLECT_NURSERY", DetectorKind::Stress)],
        );
        assert!(
            one.contains("<summary>1 test, 1 detector</summary>"),
            "{one}"
        );
        assert!(
            one.contains(
                "<li><code>COLLECT_NURSERY</code><span class=\"test-file\">stress mode</span></li>"
            ),
            "{one}"
        );
        let several = processed_chapter(
            "r[vm.a]\n",
            Path::new(VM_CHAPTER),
            &references,
            &[
                detector("COLLECT_NURSERY", DetectorKind::Stress),
                detector("poison", DetectorKind::Debug),
                detector("borrow", DetectorKind::Compiler),
            ],
        );
        assert!(
            several.contains("<summary>1 test, 3 detectors</summary>"),
            "{several}"
        );
        assert!(
            several.contains("<span class=\"test-file\">debug build</span>"),
            "{several}"
        );
        assert!(
            several.contains("<span class=\"test-file\">Rust compiler</span>"),
            "{several}"
        );
        let alone = processed_chapter(
            "r[vm.a]\n",
            Path::new(VM_CHAPTER),
            &[],
            &[detector("COLLECT_NURSERY", DetectorKind::Stress)],
        );
        assert!(alone.contains("<summary>1 detector</summary>"), "{alone}");
    }

    #[test]
    fn an_undetected_rule_shows_so() {
        let processed = processed_chapter(
            "r[vm.a]\nProtects: x.\nUndetected: none.\n",
            Path::new(VM_CHAPTER),
            &[],
            &[],
        );
        assert!(
            processed.contains("<span class=\"rule-tests\">tests: none, undetected</span>"),
            "{processed}"
        );
    }

    /// `Undetected:` is the VM invariants' convention; in another chapter
    /// it is text, and the rule is untested as any other.
    #[test]
    fn only_a_vm_invariant_shows_undetected() {
        let markdown = "r[lex.a]\nUndetected: none.\n";
        let processed = processed_chapter(markdown, Path::new("lexical.md"), &[], &[]);
        assert!(
            processed.contains("<span class=\"rule-tests\">tests: none yet</span>"),
            "{processed}"
        );
        assert!(undetected_of(markdown, Path::new("lexical.md")).is_empty());
    }

    #[test]
    fn a_rule_with_a_detector_is_not_untested() {
        let rule = |identifier: &str| Rule {
            identifier: identifier.to_string(),
            chapter: PathBuf::from("vm-invariants.md"),
            line: 1,
        };
        let rules = [rule("vm.a"), rule("vm.b"), rule("vm.c")];
        let text = untested_rules(
            &rules,
            &[],
            &[detector("COLLECT_NURSERY", DetectorKind::Stress)],
            &["vm.b".to_string()],
            &[PathBuf::from("vm-invariants.md")],
        );
        assert!(!text.contains("[`vm.a`]"), "{text}");
        assert!(text.contains("#r-vm.b) (undetected)\n"), "{text}");
        assert!(text.contains("[`vm.c`]"), "{text}");
    }
}
