//! The open work as files: one Markdown file an issue under
//! `docs/issues/`, its header the facts a tracker would hold -- kind,
//! areas, priority, status -- and the index `docs/issues/README.md` lists
//! the open ones. This module reads the headers, checks them and every link
//! to an issue, and writes the index (`docs/issues/README.md`; the file's
//! form is `docs/issues/TEMPLATE.md`'s, the skill `filing-an-issue` says
//! how one is filed and closed).

use std::path::{Path, PathBuf};

use crate::spec::{display, lines_of, markdown_files_in, walk_markdown};

/// What an issue is: exactly one per issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bug,
    SpecDeviation,
    MissingTest,
    CodeQuality,
    Performance,
    Investigation,
    Enhancement,
    Documentation,
    Specification,
    DesignQuestion,
    Research,
}

/// Where an issue lies: one or more per issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Syntax,
    Compiler,
    Interpreter,
    Jit,
    Memory,
    Image,
    Debugger,
    Devtool,
    Library,
    Analyzer,
    Plugin,
    Tooling,
}

/// How much an issue weighs, by what it does, never by how rarely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// `P1`: a valid program or input gets a wrong result, a crash, an
    /// abort or undefined behaviour.
    First,
    /// `P2`: wrong or missing without a wrong result.
    Second,
    /// `P3`: an improvement without a defect.
    Third,
}

/// Whether an issue is still to be done. A closed issue's file stays, so
/// that its decisions stay in the tree and no number is used twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Closed,
}

/// The names of an enum's values as the header writes them, and back.
macro_rules! named {
    ($type:ident { $($value:ident => $name:literal),* $(,)? }) => {
        impl $type {
            pub const ALL: &'static [$type] = &[$($type::$value),*];

            pub fn name(self) -> &'static str {
                match self {
                    $($type::$value => $name),*
                }
            }

            pub fn parse(text: &str) -> Option<$type> {
                $type::ALL.iter().copied().find(|value| value.name() == text)
            }
        }
    };
}

named!(Kind {
    Bug => "bug",
    SpecDeviation => "spec-deviation",
    MissingTest => "missing-test",
    CodeQuality => "code-quality",
    Performance => "performance",
    Investigation => "investigation",
    Enhancement => "enhancement",
    Documentation => "documentation",
    Specification => "specification",
    DesignQuestion => "design-question",
    Research => "research",
});

impl Kind {
    /// The `###` headings an issue of this kind's body may have, in their
    /// order, before a closed issue's `CLOSING` sections: the table of
    /// `docs/issues/TEMPLATE.md`.
    pub fn headings(self) -> &'static [&'static str] {
        match self {
            Kind::Bug => &[
                "What happens",
                "What should happen",
                "Program that shows it",
                "Where",
            ],
            Kind::SpecDeviation => &[
                "What the specification says",
                "What ns-next does",
                "Program that shows it",
                "Where",
            ],
            Kind::Performance | Kind::Investigation => &[
                "What is slow or unexplained",
                "Measurement",
                "Proposal or hypotheses",
                "Where",
            ],
            Kind::Enhancement => &["Motivation", "Proposal", "Prior art", "Where"],
            Kind::DesignQuestion => &["The question", "Options", "What decides it", "Where"],
            Kind::Research => &["The direction", "Options and prior art", "Where"],
            Kind::MissingTest | Kind::CodeQuality | Kind::Documentation | Kind::Specification => {
                &["What to do", "Where", "Why"]
            }
        }
    }
}

named!(Area {
    Syntax => "syntax",
    Compiler => "compiler",
    Interpreter => "interpreter",
    Jit => "jit",
    Memory => "memory",
    Image => "image",
    Debugger => "debugger",
    Devtool => "devtool",
    Library => "library",
    Analyzer => "analyzer",
    Plugin => "plugin",
    Tooling => "tooling",
});

named!(Priority {
    First => "P1",
    Second => "P2",
    Third => "P3",
});

named!(Status {
    Open => "open",
    Closed => "closed",
});

/// An issue as its file declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub number: u32,
    pub slug: String,
    pub title: String,
    pub kind: Kind,
    pub wrong_output: bool,
    pub areas: Vec<Area>,
    pub priority: Priority,
    pub status: Status,
    pub opened: String,
    pub closed: Option<String>,
    pub resolution: Option<String>,
    pub origin: String,
    pub related: Vec<u32>,
}

impl Issue {
    /// The file's name, `0042-<slug>.md`.
    pub fn file_name(&self) -> String {
        format!("{:04}-{}.md", self.number, self.slug)
    }
}

/// A link to an issue's file from a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueLink {
    pub document: PathBuf,
    pub line: usize,
    /// The file name the link names, `0042-<slug>.md`.
    pub target: String,
    /// Whether the link stands in a paragraph that begins with `Open:`, a
    /// design document's list of its mechanism's open issues.
    pub in_open_paragraph: bool,
}

/// The directory the issues live in, relative to the repository.
pub const DIRECTORY: &str = "docs/issues";

/// The files of the directory that are no issue: the index and the
/// description of an issue's file.
const NOT_ISSUES: [&str; 2] = ["README.md", "TEMPLATE.md"];

/// The line before and the line after the index in the directory's
/// `README.md`.
const INDEX_START: &str = "<!-- index -->";
const INDEX_END: &str = "<!-- end index -->";

/// The header's fields in the one order a file writes them, and whether
/// each must be there.
const FIELDS: [(&str, bool); 11] = [
    ("title", true),
    ("kind", true),
    ("wrong-output", false),
    ("areas", true),
    ("priority", true),
    ("status", true),
    ("opened", true),
    ("closed", false),
    ("resolution", false),
    ("origin", true),
    ("related", false),
];

/// The width a body's prose is wrapped at, in characters.
const WIDTH: usize = 80;

/// A line's content after its block quote and list markers -- `> `, `- `,
/// `* `, `+ `, `1. `, `1) ` -- however many and however indented.
fn without_markers(line: &str) -> &str {
    let mut content = line.trim_start();
    loop {
        let digits = content.chars().take_while(char::is_ascii_digit).count();
        let stripped = content
            .strip_prefix('>')
            .or_else(|| content.strip_prefix("- "))
            .or_else(|| content.strip_prefix("* "))
            .or_else(|| content.strip_prefix("+ "))
            .or_else(|| {
                (digits > 0)
                    .then(|| {
                        content[digits..]
                            .strip_prefix(". ")
                            .or_else(|| content[digits..].strip_prefix(") "))
                    })
                    .flatten()
            });
        match stripped {
            Some(rest) => content = rest.trim_start(),
            None => return content,
        }
    }
}

/// Whether a line is an ATX heading: one to six `#`, then a space, a tab
/// or the line's end. `#123` begins a line of prose, which continues its
/// paragraph and is wrapped as prose is.
fn is_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|next| *next == '#').count();
    (1..=6).contains(&hashes)
        && trimmed[hashes..]
            .chars()
            .next()
            .is_none_or(|next| next == ' ' || next == '\t')
}

/// The refusal of a fence still open at a text's end: every line after it
/// would be taken for code and escape the checks.
const UNCLOSED_FENCE: &str = "this fence is never closed, which hides every line after it";

/// Whether a line of a body outside its fenced blocks passes [`WIDTH`]
/// though it could be wrapped: a line of prose, a list item or a quote. A
/// heading and a table row are one line by Markdown's rules, and a line
/// that is one word after its indentation and markers -- a long link or
/// path -- has nowhere to break.
fn could_be_wrapped(line: &str) -> bool {
    !is_heading(line)
        && !line.trim_start().starts_with('|')
        && line.chars().count() > WIDTH
        && without_markers(line).trim().contains(' ')
}

/// The documents beside the issues that are read beside them and wrapped
/// as they are: what comes next and the order of the large steps.
const WRAPPED_DOCUMENTS: [&str; 2] = ["docs/OPEN-WORK.md", "docs/ROADMAP.md"];

/// Checks that the prose of [`WRAPPED_DOCUMENTS`] is wrapped at [`WIDTH`],
/// as an issue's body is.
pub fn check_wrapped(root: &Path) -> Result<(), String> {
    let mut refusals = Vec::new();
    for document in WRAPPED_DOCUMENTS {
        let path = root.join(document);
        if !path.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: cannot be read: {error}", display(&path)))?;
        let unclosed = walk_markdown(&text, |line, content, place| {
            if place.is_outside() && could_be_wrapped(content) {
                refusals.push(format!(
                    "{document}:{line}: a line of prose passes {WIDTH} columns; wrap it"
                ));
            }
        });
        if let Some(line) = unclosed {
            refusals.push(format!("{document}:{line}: {UNCLOSED_FENCE}"));
        }
    }
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// Whether a value is a date, `YYYY-MM-DD`, that the calendar has.
fn is_date(value: &str) -> bool {
    let well_formed = value.len() == 10
        && value.char_indices().all(|(index, character)| {
            if index == 4 || index == 7 {
                character == '-'
            } else {
                character.is_ascii_digit()
            }
        });
    if !well_formed {
        return false;
    }
    let number = |range: std::ops::Range<usize>| value[range].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (number(0..4), number(5..7), number(8..10));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

/// The sections a closed issue ends with, in this order, each saying
/// something: what solved it, as it stood when it closed, beside the
/// header's one-line `resolution`; then why it was solved or decided so.
pub const CLOSING: [&str; 2] = ["Resolution", "Rationale"];

/// Checks an issue's body: its prose wrapped at [`WIDTH`], its `###`
/// headings its kind's, in their order, none twice -- one that would say
/// nothing left out -- and, for a closed issue only, the `CLOSING`
/// sections after them. Fenced blocks are samples, whatever their fence.
/// Answers the body's 1-based line and the refusal.
fn check_body(kind: Kind, status: Status, body: &str) -> Result<(), (usize, String)> {
    let headings = kind.headings();
    let mut next_heading = 0;
    let mut refusal = None;
    // Each closing section's heading's line, and whether text followed it.
    let mut closing: Vec<(usize, bool)> = Vec::new();
    let unclosed = walk_markdown(body, |line, content, place| {
        if refusal.is_some() {
            return;
        }
        // The next section's heading is no text of this one.
        if let Some((_, written)) = closing.last_mut()
            && !content.trim().is_empty()
            && !(place.is_outside() && content.starts_with("### "))
        {
            *written = true;
        }
        if !place.is_outside() {
            return;
        }
        if could_be_wrapped(content) {
            refusal = Some((
                line,
                format!("a line of prose passes {WIDTH} columns; wrap it"),
            ));
            return;
        }
        let Some(heading) = content.strip_prefix("### ") else {
            return;
        };
        let heading = heading.trim();
        if CLOSING.contains(&heading) {
            refusal = if status == Status::Open {
                Some((
                    line,
                    format!("only a closed issue has a `### {heading}` section"),
                ))
            } else if CLOSING.get(closing.len()) != Some(&heading) {
                Some((
                    line,
                    format!(
                        "a closed issue ends with {}, each once and in this order",
                        closing_sections()
                    ),
                ))
            } else {
                closing.push((line, false));
                next_heading = headings.len();
                None
            };
            return;
        }
        if !closing.is_empty() {
            refusal = Some((
                line,
                format!(
                    "the heading `{heading}` stands after the closing sections, {}, which end \
                     the body",
                    closing_sections()
                ),
            ));
            return;
        }
        match headings[next_heading..]
            .iter()
            .position(|expected| *expected == heading)
        {
            Some(offset) => next_heading += offset + 1,
            None => {
                refusal = Some((
                    line,
                    format!(
                        "the heading `{heading}` is not the next of a {} issue's, which are, \
                         in this order and none twice: {}, then for a closed issue {}",
                        kind.name(),
                        headings.join(" · "),
                        closing_sections()
                    ),
                ));
            }
        }
    });
    if refusal.is_none()
        && let Some(line) = unclosed
    {
        refusal = Some((line, UNCLOSED_FENCE.to_string()));
    }
    if refusal.is_none() && status == Status::Closed {
        if closing.len() < CLOSING.len() {
            refusal = Some((
                body.lines().count().max(1),
                format!(
                    "a closed issue ends with {}: what solved it, as it stood when it \
                     closed, then why it was solved or decided so",
                    closing_sections()
                ),
            ));
        } else if let Some(((line, _), heading)) = closing
            .iter()
            .zip(CLOSING)
            .find(|((_, written), _)| !written)
        {
            refusal = Some((*line, format!("the `### {heading}` section is empty")));
        }
    }
    refusal.map_or(Ok(()), Err)
}

/// The closing sections as a refusal names them.
fn closing_sections() -> String {
    CLOSING
        .map(|heading| format!("`### {heading}`"))
        .join(" then ")
}

/// Where a message about a line of an issue's file points.
fn place(file_name: &str, line: usize) -> String {
    format!("{DIRECTORY}/{file_name}:{line}")
}

/// The number and the slug a file's name declares: four digits, not all
/// zero, a hyphen, and a slug of lowercase letters and digits in words
/// joined by single hyphens.
fn number_and_slug(file_name: &str) -> Result<(u32, String), String> {
    let refuse = || {
        Err(format!(
            "{DIRECTORY}/{file_name}: an issue's file is named `<four digits>-<slug>.md`, \
             the slug lowercase words joined by single hyphens"
        ))
    };
    let Some(stem) = file_name.strip_suffix(".md") else {
        return refuse();
    };
    let Some((digits, slug)) = stem.split_once('-') else {
        return refuse();
    };
    let words_well_formed = slug.split('-').all(|word| {
        !word.is_empty()
            && word
                .chars()
                .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
    });
    if digits.len() != 4
        || !digits.chars().all(|digit| digit.is_ascii_digit())
        || !words_well_formed
    {
        return refuse();
    }
    match digits.parse::<u32>() {
        Ok(number) if number > 0 => Ok((number, slug.to_string())),
        _ => refuse(),
    }
}

/// A double-quoted value, `\"` and `\\` its only escapes.
fn quoted(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut text = String::new();
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next()? {
                escaped @ ('"' | '\\') => text.push(escaped),
                _ => return None,
            },
            '"' => return None,
            other => text.push(other),
        }
    }
    Some(text)
}

/// The items of a list value, `[a, b]`; none for `[]`.
fn list(value: &str) -> Option<Vec<&str>> {
    let inner = value.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    Some(inner.split(',').map(str::trim).collect())
}

/// An issue's file read: the header's fields, each in its place and form,
/// and a body after it.
pub fn parse_issue(file_name: &str, text: &str) -> Result<Issue, String> {
    let (number, slug) = number_and_slug(file_name)?;
    let lines: Vec<&str> = lines_of(text).collect();
    if lines.first() != Some(&"---") {
        return Err(format!(
            "{}: an issue begins with its header, `---`",
            place(file_name, 1)
        ));
    }
    let Some(header_end) = lines
        .iter()
        .skip(1)
        .position(|line| *line == "---")
        .map(|index| index + 1)
    else {
        return Err(format!(
            "{}: the header has no closing `---`",
            place(file_name, 1)
        ));
    };
    if lines[header_end + 1..]
        .iter()
        .all(|line| line.trim().is_empty())
    {
        return Err(format!(
            "{}: the issue has no body after its header",
            place(file_name, header_end + 1)
        ));
    }
    let mut values: [Option<(&str, usize)>; FIELDS.len()] = [None; FIELDS.len()];
    let mut last = None;
    for (index, line) in lines[1..header_end].iter().enumerate() {
        let line_number = index + 2;
        let Some((name, value)) = line.split_once(": ") else {
            return Err(format!(
                "{}: a header line is `<field>: <value>`",
                place(file_name, line_number)
            ));
        };
        let Some(position) = FIELDS.iter().position(|(field, _)| *field == name) else {
            return Err(format!(
                "{}: `{name}` is no field of an issue's header",
                place(file_name, line_number)
            ));
        };
        if values[position].is_some() {
            return Err(format!(
                "{}: `{name}` is given twice",
                place(file_name, line_number)
            ));
        }
        if last.is_some_and(|previous| position < previous) {
            return Err(format!(
                "{}: `{name}` stands out of order; the fields are {}",
                place(file_name, line_number),
                FIELDS
                    .iter()
                    .map(|(field, _)| *field)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        last = Some(position);
        values[position] = Some((value.trim(), line_number));
    }
    let field = |name: &str| {
        let position = FIELDS
            .iter()
            .position(|(field, _)| *field == name)
            .expect("a field of the header");
        values[position]
    };
    let malformed = |name: &str, line: usize, form: &str| {
        format!("{}: `{name}` is {form}", place(file_name, line))
    };
    for (name, required) in FIELDS {
        if required && field(name).is_none() {
            return Err(format!(
                "{}: the header lacks `{name}`",
                place(file_name, header_end + 1)
            ));
        }
    }
    let required = |name: &str| field(name).expect("checked above");

    let (title, line) = required("title");
    let title = quoted(title).ok_or_else(|| malformed("title", line, "a double-quoted text"))?;
    let (kind, line) = required("kind");
    let kind = Kind::parse(kind).ok_or_else(|| {
        malformed(
            "kind",
            line,
            &format!(
                "one of {}",
                Kind::ALL
                    .iter()
                    .map(|kind| kind.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
    })?;
    let wrong_output = match field("wrong-output") {
        None => false,
        Some(("true", _)) if kind == Kind::Bug => true,
        Some((_, line)) => {
            return Err(malformed(
                "wrong-output",
                line,
                "`true`, and only beside `kind: bug`",
            ));
        }
    };
    let (areas_value, line) = required("areas");
    let area_form = format!(
        "a list of one or more of {}, none twice",
        Area::ALL
            .iter()
            .map(|area| area.name())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let areas = list(areas_value)
        .and_then(|names| {
            names
                .into_iter()
                .map(Area::parse)
                .collect::<Option<Vec<_>>>()
        })
        .filter(|areas| {
            !areas.is_empty()
                && areas
                    .iter()
                    .enumerate()
                    .all(|(index, area)| !areas[..index].contains(area))
        })
        .ok_or_else(|| malformed("areas", line, &area_form))?;
    let (priority, line) = required("priority");
    let priority =
        Priority::parse(priority).ok_or_else(|| malformed("priority", line, "P1, P2 or P3"))?;
    let (status, line) = required("status");
    let status =
        Status::parse(status).ok_or_else(|| malformed("status", line, "open or closed"))?;
    let (opened, line) = required("opened");
    if !is_date(opened) {
        return Err(malformed("opened", line, "a date, YYYY-MM-DD"));
    }
    let closed = match (status, field("closed")) {
        (Status::Closed, Some((date, line))) => {
            if !is_date(date) {
                return Err(malformed("closed", line, "a date, YYYY-MM-DD"));
            }
            // Two dates of one form compare as their texts do.
            if date < opened {
                return Err(malformed("closed", line, "no earlier than `opened`"));
            }
            Some(date.to_string())
        }
        (Status::Closed, None) => {
            return Err(format!(
                "{}: a closed issue gives `closed`",
                place(file_name, header_end + 1)
            ));
        }
        (Status::Open, Some((_, line))) => {
            return Err(malformed("closed", line, "given only for a closed issue"));
        }
        (Status::Open, None) => None,
    };
    let resolution = match (status, field("resolution")) {
        (Status::Closed, Some((value, line))) => Some(
            quoted(value).ok_or_else(|| malformed("resolution", line, "a double-quoted text"))?,
        ),
        (Status::Closed, None) => {
            return Err(format!(
                "{}: a closed issue gives its `resolution`",
                place(file_name, header_end + 1)
            ));
        }
        (Status::Open, Some((_, line))) => {
            return Err(malformed(
                "resolution",
                line,
                "given only for a closed issue",
            ));
        }
        (Status::Open, None) => None,
    };
    let (origin, line) = required("origin");
    let origin = quoted(origin).ok_or_else(|| malformed("origin", line, "a double-quoted text"))?;
    let related = match field("related") {
        None => Vec::new(),
        Some((value, line)) => list(value)
            .and_then(|numbers| {
                numbers
                    .into_iter()
                    .map(|number| number.parse::<u32>().ok())
                    .collect::<Option<Vec<_>>>()
            })
            .filter(|numbers| !numbers.is_empty())
            .ok_or_else(|| malformed("related", line, "a list of one or more issue numbers"))?,
    };
    check_body(kind, status, &lines[header_end + 1..].join("\n")).map_err(|(line, refusal)| {
        format!("{}: {refusal}", place(file_name, header_end + line + 1))
    })?;

    Ok(Issue {
        number,
        slug,
        title,
        kind,
        wrong_output,
        areas,
        priority,
        status,
        opened: opened.to_string(),
        closed,
        resolution,
        origin,
        related,
    })
}

/// Every issue of `directory` -- each Markdown file but `NOT_ISSUES` --
/// sorted by number, or every refusal.
pub fn issues_in(directory: &Path) -> Result<Vec<Issue>, String> {
    let mut issues = Vec::new();
    let mut refusals = Vec::new();
    for path in markdown_files_in(directory)? {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string();
        if NOT_ISSUES.contains(&file_name.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: cannot be read: {error}", display(&path)))?;
        match parse_issue(&file_name, &text) {
            Ok(issue) => issues.push(issue),
            Err(refusal) => refusals.push(refusal),
        }
    }
    if !refusals.is_empty() {
        return Err(refusals.join("\n"));
    }
    issues.sort_by_key(|issue| issue.number);
    Ok(issues)
}

/// Checks what no one file shows: that no number names two files, and
/// that every related number names another issue which names it back,
/// so that a reader of either finds the other.
pub fn check_issues(issues: &[Issue]) -> Result<(), String> {
    let mut refusals = Vec::new();
    for (index, issue) in issues.iter().enumerate() {
        if let Some(earlier) = issues[..index]
            .iter()
            .find(|other| other.number == issue.number)
        {
            refusals.push(format!(
                "{DIRECTORY}/{} and {DIRECTORY}/{} have one number; give the later one the next free number",
                earlier.file_name(),
                issue.file_name()
            ));
        }
        for related in &issue.related {
            if *related == issue.number {
                refusals.push(format!(
                    "{DIRECTORY}/{}: an issue is not related to itself",
                    issue.file_name()
                ));
            } else if let Some(other) = issues.iter().find(|other| other.number == *related) {
                if !other.related.contains(&issue.number) {
                    refusals.push(format!(
                        "{DIRECTORY}/{}: related issue {related} does not name it back; add {} to {DIRECTORY}/{}'s related",
                        issue.file_name(),
                        issue.number,
                        other.file_name()
                    ));
                }
            } else {
                refusals.push(format!(
                    "{DIRECTORY}/{}: related issue {related} has no file",
                    issue.file_name()
                ));
            }
        }
    }
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// The index of the open issues, by priority, then by number: a Markdown
/// table, a row an issue.
pub fn index(issues: &[Issue]) -> String {
    let mut open: Vec<&Issue> = issues
        .iter()
        .filter(|issue| issue.status == Status::Open)
        .collect();
    open.sort_by_key(|issue| (issue.priority, issue.number));
    let mut table =
        String::from("| # | Title | Kind | Areas | Priority |\n|---|---|---|---|---|\n");
    for issue in open {
        let kind = if issue.wrong_output {
            format!("{}, wrong-output", issue.kind.name())
        } else {
            issue.kind.name().to_string()
        };
        let areas = issue
            .areas
            .iter()
            .map(|area| area.name())
            .collect::<Vec<_>>()
            .join(", ");
        table.push_str(&format!(
            "| [{}]({}) | {} | {kind} | {areas} | {} |\n",
            issue.number,
            issue.file_name(),
            issue.title.replace('|', "\\|"),
            issue.priority.name()
        ));
    }
    table
}

/// The text between the index's markers, and where it begins and ends in
/// `readme`.
fn index_span(readme: &str) -> Result<(usize, usize), String> {
    let missing = || {
        format!(
            "{DIRECTORY}/README.md: the index stands between a line `{INDEX_START}` and a line `{INDEX_END}`"
        )
    };
    let start = readme
        .find(&format!("{INDEX_START}\n"))
        .ok_or_else(missing)?
        + INDEX_START.len()
        + 1;
    let end = start + readme[start..].find(INDEX_END).ok_or_else(missing)?;
    Ok((start, end))
}

/// Checks that `readme`'s index is the one `issues` make.
pub fn check_index(readme: &str, issues: &[Issue]) -> Result<(), String> {
    let readme = readme.replace("\r\n", "\n");
    let (start, end) = index_span(&readme)?;
    if readme[start..end] == index(issues) {
        Ok(())
    } else {
        Err(format!(
            "{DIRECTORY}/README.md: the index is stale; `cargo xtask issues` writes it"
        ))
    }
}

/// Writes the index of the issues under `root` into their `README.md`,
/// leaving the rest of it as it is.
pub fn write_index(root: &Path) -> Result<(), String> {
    let directory = root.join(DIRECTORY);
    let issues = issues_in(&directory)?;
    check_issues(&issues)?;
    let path = directory.join("README.md");
    let readme = std::fs::read_to_string(&path)
        .map_err(|error| format!("{}: cannot be read: {error}", display(&path)))?
        .replace("\r\n", "\n");
    let (start, end) = index_span(&readme)?;
    let written = format!("{}{}{}", &readme[..start], index(&issues), &readme[end..]);
    std::fs::write(&path, written)
        .map_err(|error| format!("{}: cannot be written: {error}", display(&path)))
}

/// The repository-relative path a link's target names from `document`,
/// as its components, or `None` for a link that leaves the repository.
fn resolved(document: &Path, target: &str) -> Option<Vec<String>> {
    let mut components: Vec<String> = document
        .parent()
        .map(|parent| {
            parent
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                components.pop()?;
            }
            name => components.push(name.to_string()),
        }
    }
    Some(components)
}

/// Whether a line is a table's row, which is a unit of its own: a code
/// span opened in it closes in it or nowhere.
fn is_table_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

/// A paragraph's lines with its code spans left out, since a link in one
/// is a sample, not a link. A span is CommonMark's: a run of backticks up
/// to the next run of the same length, across the paragraph's lines but
/// within a table's row; a run no such run closes is literal backticks,
/// and so is a backtick a backslash escapes outside a span.
fn without_code_spans(lines: &[&str]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut start = 0;
    while start < lines.len() {
        let end = if is_table_row(lines[start]) {
            start + 1
        } else {
            lines[start..]
                .iter()
                .position(|line| is_table_row(line))
                .map_or(lines.len(), |offset| start + offset)
        };
        kept.extend(
            spans_left_out(&lines[start..end].join("\n"))
                .split('\n')
                .map(str::to_string),
        );
        start = end;
    }
    kept
}

/// `text` with its code spans left out, its line ends kept. Backticks and
/// backslashes are ASCII, which no byte of a longer UTF-8 sequence is, so
/// the text is scanned byte by byte.
fn spans_left_out(text: &str) -> String {
    let bytes = text.as_bytes();
    let run_length = |position: usize| {
        bytes[position..]
            .iter()
            .take_while(|byte| **byte == b'`')
            .count()
    };
    let mut in_span = vec![false; bytes.len()];
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            // An escape makes the next character literal, a backtick too.
            b'\\' => index += 2,
            b'`' => {
                let length = run_length(index);
                // Inside a span a backslash is literal, so the closing run
                // is the next run of the same length, whatever precedes it.
                let mut search = index + length;
                let mut closing = None;
                while search < bytes.len() {
                    if bytes[search] == b'`' {
                        let other = run_length(search);
                        if other == length {
                            closing = Some(search + other);
                            break;
                        }
                        search += other;
                    } else {
                        search += 1;
                    }
                }
                match closing {
                    Some(end) => {
                        in_span[index..end].fill(true);
                        index = end;
                    }
                    None => index += length,
                }
            }
            _ => index += 1,
        }
    }
    text.char_indices()
        .filter(|(position, character)| *character == '\n' || !in_span[*position])
        .map(|(_, character)| character)
        .collect()
}

/// The issue file a Markdown line's links, its code spans left out, name
/// from `document`.
fn issue_targets(document: &Path, line: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("](") {
        let after = &rest[start + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        let target = after[..end].split('#').next().unwrap_or_default();
        rest = &after[end + 1..];
        if target.is_empty() || target.contains("://") || target.starts_with("mailto:") {
            continue;
        }
        if let Some(components) = resolved(document, target)
            && let [docs, issues, file_name] = components.as_slice()
            && docs == "docs"
            && issues == "issues"
            && !NOT_ISSUES.contains(&file_name.as_str())
            && file_name.ends_with(".md")
        {
            targets.push(file_name.clone());
        }
    }
    targets
}

/// The Markdown files of `directory` and of every directory below it.
fn markdown_files_below(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = markdown_files_in(directory)?;
    if directory.is_dir() {
        let mut subdirectories = Vec::new();
        for entry in std::fs::read_dir(directory)
            .map_err(|error| format!("{}: cannot be read: {error}", display(directory)))?
        {
            let path = entry
                .map_err(|error| format!("{}: cannot be read: {error}", display(directory)))?
                .path();
            if path.is_dir() {
                subdirectories.push(path);
            }
        }
        subdirectories.sort();
        for subdirectory in subdirectories {
            found.extend(markdown_files_below(&subdirectory)?);
        }
    }
    Ok(found)
}

/// The links of one paragraph, its lines with their numbers, and the
/// refusal of an `Open:` line within it: such a line opens no paragraph, so
/// its links would not be held to open issues.
fn paragraph_links(
    document: &Path,
    paragraph: &[(usize, &str)],
    links: &mut Vec<IssueLink>,
    refusals: &mut Vec<String>,
) {
    let Some((_, first)) = paragraph.first() else {
        return;
    };
    let in_open_paragraph = first.trim_start().starts_with("Open:");
    for (line, content) in &paragraph[1..] {
        if content.trim_start().starts_with("Open:") {
            refusals.push(format!(
                "{}:{line}: an `Open:` paragraph begins after a blank line",
                display(document)
            ));
        }
    }
    let contents: Vec<&str> = paragraph.iter().map(|(_, content)| *content).collect();
    for ((line, _), text) in paragraph.iter().zip(without_code_spans(&contents)) {
        for target in issue_targets(document, &text) {
            links.push(IssueLink {
                document: document.to_path_buf(),
                line: *line,
                target,
                in_open_paragraph,
            });
        }
    }
}

/// Every link to an issue's file from `CLAUDE.md`, the documents directly
/// in `docs/`, the design documents, the runtime comparison, the
/// specification's chapters and the issues themselves, fenced blocks left
/// out as samples; or the refusal of every `Open:` line that begins no
/// paragraph and of every fence never closed.
pub fn links_in(root: &Path) -> Result<Vec<IssueLink>, String> {
    let mut documents = vec![root.join("CLAUDE.md")];
    for directory in ["docs", "docs/design", "docs/runtime-comparison"] {
        documents.extend(markdown_files_in(&root.join(directory))?);
    }
    documents.extend(markdown_files_below(&root.join("docs/spec"))?);
    documents.extend(markdown_files_in(&root.join(DIRECTORY))?);
    let mut links = Vec::new();
    let mut refusals = Vec::new();
    for path in documents {
        if !path.is_file() {
            continue;
        }
        let document = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: cannot be read: {error}", display(&path)))?;
        let mut paragraph = Vec::new();
        let unclosed = walk_markdown(&text, |line, content, place| {
            if !place.is_outside() || content.trim().is_empty() {
                paragraph_links(&document, &paragraph, &mut links, &mut refusals);
                paragraph.clear();
            } else if is_heading(content) {
                // A heading is a block of its own: it ends the paragraph
                // before it, and the line after it begins one.
                paragraph_links(&document, &paragraph, &mut links, &mut refusals);
                paragraph_links(&document, &[(line, content)], &mut links, &mut refusals);
                paragraph.clear();
            } else {
                paragraph.push((line, content));
            }
        });
        paragraph_links(&document, &paragraph, &mut links, &mut refusals);
        if let Some(line) = unclosed {
            refusals.push(format!("{}:{line}: {UNCLOSED_FENCE}", display(&document)));
        }
    }
    if refusals.is_empty() {
        Ok(links)
    } else {
        Err(refusals.join("\n"))
    }
}

/// The files under `root` in which a path to an issue is looked for, each
/// relative to it: the tracked files of a repository and those not yet
/// added that it does not ignore, every file of a directory that is none.
/// The prior art is others' text, and a plan is left as written.
fn searched_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    if root.join(".git").exists() {
        let output = std::process::Command::new("git")
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ])
            .current_dir(root)
            .output()
            .map_err(|error| format!("git ls-files cannot be run: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "git ls-files failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        files.extend(
            String::from_utf8_lossy(&output.stdout)
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
        );
    } else {
        let mut pending = vec![root.to_path_buf()];
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory)
                .map_err(|error| format!("{}: cannot be read: {error}", display(&directory)))?
            {
                let path = entry
                    .map_err(|error| format!("{}: cannot be read: {error}", display(&directory)))?
                    .path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    files.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
                }
            }
        }
        files.sort();
    }
    // This module's tests name issues of the scratch trees they write.
    let skipped = |path: &Path| {
        let path = display(path);
        ["prior-art/", "docs/superpowers/plans/", ".temp/", "target/"]
            .iter()
            .any(|prefix| path.starts_with(prefix))
            || path == "xtask/src/issues.rs"
    };
    files.retain(|path| !skipped(path));
    Ok(files)
}

/// The issue file names the paths in `line` name -- `docs/issues/<file>`,
/// `issues/<file>` or `../issues/<file>`, the file `NNNN-<slug>.md`.
fn issue_paths(line: &str) -> Vec<&str> {
    let mut names = Vec::new();
    for (start, _) in line.match_indices("issues/") {
        let rest = &line[start + "issues/".len()..];
        let length = rest
            .find(|character: char| {
                !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-')
            })
            .unwrap_or(rest.len());
        let (stem, after) = rest.split_at(length);
        let numbered = stem.len() > 5
            && stem[..4].chars().all(|digit| digit.is_ascii_digit())
            && stem.as_bytes()[4] == b'-';
        if numbered && after.starts_with(".md") {
            names.push(&rest[..length + ".md".len()]);
        }
    }
    names
}

/// Checks that every path to an issue's file in a file of the repository
/// names one as it is named now: a Rust comment, a golden, a setting or a
/// chapter outside the Markdown the links are read from.
pub fn check_paths(root: &Path, issues: &[Issue]) -> Result<(), String> {
    let mut refusals = Vec::new();
    for file in searched_files(root)? {
        let Ok(bytes) = std::fs::read(root.join(&file)) else {
            // A tracked file deleted in the working tree names nothing.
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        for (index, line) in lines_of(&text).enumerate() {
            for name in issue_paths(line) {
                if !issues.iter().any(|issue| issue.file_name() == name) {
                    refusals.push(format!(
                        "{}:{}: names `{name}`, which is no issue's file \
                         (a slug renamed, or a number mistaken)",
                        display(&file),
                        index + 1
                    ));
                }
            }
        }
    }
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// Checks that every link names an issue's file as it is named now, that
/// an `Open:` paragraph names only open issues, and that every open issue
/// is named by a document beside the issues, where its mechanism is read.
pub fn check_links(issues: &[Issue], links: &[IssueLink]) -> Result<(), String> {
    let mut refusals = Vec::new();
    for link in links {
        let place = format!("{}:{}", display(&link.document), link.line);
        match issues.iter().find(|issue| issue.file_name() == link.target) {
            None => refusals.push(format!(
                "{place}: links `{}`, which is no issue's file (a slug renamed, or a number mistaken)",
                link.target
            )),
            Some(issue) if issue.status == Status::Closed && link.in_open_paragraph => {
                refusals.push(format!(
                    "{place}: an `Open:` paragraph names issue {}, which is closed",
                    issue.number
                ));
            }
            Some(_) => {}
        }
    }
    let issues_directory = Path::new(DIRECTORY);
    for issue in issues.iter().filter(|issue| issue.status == Status::Open) {
        let named = links.iter().any(|link| {
            link.target == issue.file_name() && !link.document.starts_with(issues_directory)
        });
        if !named {
            refusals.push(format!(
                "{DIRECTORY}/{}: no document beside the issues names this open issue; \
                 the design section of its mechanism names it in its `Open:` paragraph",
                issue.file_name()
            ));
        }
    }
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

/// The issues under `root` checked -- their headers, their numbers, every
/// link to them -- and their index checked (`check_only`, as the gate
/// runs it) or written (`cargo xtask issues`).
pub fn run(root: &Path, check_only: bool) -> Result<(), String> {
    let directory = root.join(DIRECTORY);
    let issues = issues_in(&directory)?;
    let mut refusals = Vec::new();
    if let Err(refusal) = check_issues(&issues) {
        refusals.push(refusal);
    }
    let indexed = if check_only {
        let path = directory.join("README.md");
        std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: cannot be read: {error}", display(&path)))
            .and_then(|readme| check_index(&readme, &issues))
    } else {
        write_index(root)
    };
    if let Err(refusal) = indexed {
        refusals.push(refusal);
    }
    if let Err(refusal) = links_in(root).and_then(|links| check_links(&issues, &links)) {
        refusals.push(refusal);
    }
    if let Err(refusal) = check_paths(root, &issues) {
        refusals.push(refusal);
    }
    if let Err(refusal) = check_wrapped(root) {
        refusals.push(refusal);
    }
    if refusals.is_empty() {
        Ok(())
    } else {
        Err(refusals.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::tests::Scratch;
    use indoc::indoc;

    const FLOAT_REMAINDER: &str = indoc! {r#"
        ---
        title: "A `Float`'s floored `\\\\` can answer the divisor itself"
        kind: bug
        wrong-output: true
        areas: [library, jit]
        priority: P1
        status: open
        opened: 2026-10-11
        origin: "Review of the numbers sub-project, 2026-10-11"
        related: [137]
        ---

        ### What happens

        `-1.0e-20 \\ 1.0` answers `1.0`.
    "#};

    const FILE_NAME: &str = "0136-a-float-floored-remainder-can-answer-the-divisor.md";

    fn issue(number: u32, slug: &str, priority: Priority, status: Status) -> Issue {
        Issue {
            number,
            slug: slug.to_string(),
            title: format!("Issue {number}"),
            kind: Kind::Bug,
            wrong_output: false,
            areas: vec![Area::Jit],
            priority,
            status,
            opened: "2026-12-06".to_string(),
            closed: (status == Status::Closed).then(|| "2026-12-07".to_string()),
            resolution: (status == Status::Closed).then(|| "Fixed".to_string()),
            origin: "A review".to_string(),
            related: Vec::new(),
        }
    }

    fn refusal(file_name: &str, text: &str) -> String {
        match parse_issue(file_name, text) {
            Ok(_) => panic!("{file_name} parsed"),
            Err(error) => error,
        }
    }

    #[test]
    fn a_header_with_every_field_parses() {
        let issue = parse_issue(FILE_NAME, FLOAT_REMAINDER).expect("it parses");
        assert_eq!(issue.number, 136);
        assert_eq!(
            issue.slug,
            "a-float-floored-remainder-can-answer-the-divisor"
        );
        assert_eq!(issue.kind, Kind::Bug);
        assert!(issue.wrong_output);
        assert_eq!(issue.areas, vec![Area::Library, Area::Jit]);
        assert_eq!(issue.priority, Priority::First);
        assert_eq!(issue.status, Status::Open);
        assert_eq!(issue.opened, "2026-10-11");
        assert_eq!(issue.closed, None);
        assert_eq!(issue.resolution, None);
        assert_eq!(
            issue.origin,
            "Review of the numbers sub-project, 2026-10-11"
        );
        assert_eq!(issue.related, vec![137]);

        let closed = FLOAT_REMAINDER.replace(
            "status: open\nopened: 2026-10-11\n",
            "status: closed\nopened: 2026-10-11\nclosed: 2027-01-15\nresolution: \"Fixed on feature/float-remainder\"\n",
        ) + "\n### Resolution\n\nFixed.\n\n### Rationale\n\nBecause.\n";
        let issue = parse_issue(FILE_NAME, &closed).expect("the closed one parses");
        assert_eq!(issue.status, Status::Closed);
        assert_eq!(issue.closed.as_deref(), Some("2027-01-15"));
        assert_eq!(
            issue.resolution.as_deref(),
            Some("Fixed on feature/float-remainder")
        );
    }

    #[test]
    fn a_title_with_quotes_backslashes_and_backticks_reads_back_exactly() {
        let text = FLOAT_REMAINDER.replace(
            r#"title: "A `Float`'s floored `\\\\` can answer the divisor itself""#,
            r#"title: "A `Float`'s floored `\\\\` and \"quoted\"""#,
        );
        let issue = parse_issue(FILE_NAME, &text).expect("it parses");
        assert_eq!(issue.title, r#"A `Float`'s floored `\\` and "quoted""#);
    }

    #[test]
    fn a_field_out_of_order_is_refused() {
        let text = FLOAT_REMAINDER.replace(
            "kind: bug\nwrong-output: true\n",
            "wrong-output: true\nkind: bug\n",
        );
        let error = refusal(FILE_NAME, &text);
        assert!(
            error.contains(FILE_NAME) && error.contains(":4:"),
            "{error}"
        );
        assert!(error.contains("`kind`"), "{error}");
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let text = FLOAT_REMAINDER.replace("status: open\n", "status: open\nowner: someone\n");
        let error = refusal(FILE_NAME, &text);
        assert!(
            error.contains(":8:") && error.contains("`owner`"),
            "{error}"
        );
    }

    #[test]
    fn a_repeated_field_is_refused() {
        let text = FLOAT_REMAINDER.replace("priority: P1\n", "priority: P1\npriority: P2\n");
        let error = refusal(FILE_NAME, &text);
        assert!(
            error.contains(":7:") && error.contains("`priority`"),
            "{error}"
        );
    }

    #[test]
    fn a_missing_field_is_refused() {
        let text = FLOAT_REMAINDER.replace(
            "origin: \"Review of the numbers sub-project, 2026-10-11\"\n",
            "",
        );
        let error = refusal(FILE_NAME, &text);
        assert!(error.contains("`origin`"), "{error}");
    }

    #[test]
    fn wrong_output_beside_another_kind_is_refused() {
        let text = FLOAT_REMAINDER.replace("kind: bug\n", "kind: performance\n");
        let error = refusal(FILE_NAME, &text);
        assert!(error.contains("`wrong-output`"), "{error}");
    }

    #[test]
    fn an_unknown_kind_area_or_priority_is_refused() {
        for (original, replacement) in [
            ("kind: bug\n", "kind: defect\n"),
            ("areas: [library, jit]\n", "areas: [library, gc]\n"),
            ("areas: [library, jit]\n", "areas: []\n"),
            ("areas: [library, jit]\n", "areas: [jit, jit]\n"),
            ("priority: P1\n", "priority: P4\n"),
            ("opened: 2026-10-11\n", "opened: 11.10.2026\n"),
        ] {
            refusal(FILE_NAME, &FLOAT_REMAINDER.replace(original, replacement));
        }
    }

    #[test]
    fn a_closed_issue_without_resolution_is_refused() {
        let text = FLOAT_REMAINDER.replace(
            "status: open\nopened: 2026-10-11\n",
            "status: closed\nopened: 2026-10-11\nclosed: 2027-01-15\n",
        );
        let error = refusal(FILE_NAME, &text);
        assert!(error.contains("`resolution`"), "{error}");
    }

    #[test]
    fn an_open_issue_with_a_closed_date_is_refused() {
        let text = FLOAT_REMAINDER.replace(
            "opened: 2026-10-11\n",
            "opened: 2026-10-11\nclosed: 2027-01-15\n",
        );
        let error = refusal(FILE_NAME, &text);
        assert!(error.contains("`closed`"), "{error}");
    }

    // A body's prose is wrapped at 80 columns, as a reader of the file in a
    // terminal or a diff sees it; what cannot be wrapped is let through.
    #[test]
    fn a_prose_line_past_80_columns_is_refused() {
        let long = format!("{FLOAT_REMAINDER}\n{} end\n", "word ".repeat(16));
        let error = refusal(FILE_NAME, &long);
        assert!(error.contains("80 columns"), "{error}");
        let line_number = long
            .lines()
            .position(|line| line.ends_with(" end"))
            .expect("it is there")
            + 1;
        assert!(error.contains(&format!(":{line_number}:")), "{error}");

        let list_item = format!("{FLOAT_REMAINDER}\n- {}\n", "word ".repeat(16));
        assert!(refusal(FILE_NAME, &list_item).contains("80 columns"));
    }

    #[test]
    fn what_cannot_be_wrapped_may_pass_80_columns() {
        let one_word = "x".repeat(90);
        let wide = format!(
            "{FLOAT_REMAINDER}\n{one_word}\n\n- {one_word}\n\n  {one_word}\n\n\
             #### A heading as long as it needs to be, never wrapped, since a heading is one line\n\n\
             | a table row | is one line however long it is, as Markdown wants it to be |\n\n\
             ```\n{}\n```\n",
            "code ".repeat(20)
        );
        parse_issue(FILE_NAME, &wide).expect("nothing here can be wrapped");
        let exactly = format!(
            "{FLOAT_REMAINDER}\n{}\n",
            "y".repeat(39) + " " + &"z".repeat(40)
        );
        parse_issue(FILE_NAME, &exactly).expect("80 columns fit");
        let accented = format!(
            "{FLOAT_REMAINDER}\n{}\n",
            "ä".repeat(40) + " " + &"ö".repeat(39)
        );
        parse_issue(FILE_NAME, &accented).expect("columns are characters, not bytes");
    }

    // A fence is CommonMark's, whatever its character and length, so a
    // long line in a `~~~` block or in a four-backtick block that shows a
    // three-backtick one is code and stays as written.
    #[test]
    fn a_fenced_block_of_any_form_may_pass_80_columns() {
        let long = "code ".repeat(20);
        let tildes = format!("{FLOAT_REMAINDER}\n~~~\n{long}\n~~~\n");
        parse_issue(FILE_NAME, &tildes).expect("a tilde fence holds code");
        let nested = format!("{FLOAT_REMAINDER}\n````markdown\n```\n{long}\n```\n````\n");
        parse_issue(FILE_NAME, &nested).expect("a longer fence holds a shorter one");
        let after = format!("{nested}\n{long}\n");
        assert!(refusal(FILE_NAME, &after).contains("80 columns"));
    }

    // A long link or path after any list or quote marker, at any
    // indentation, has nowhere to break.
    #[test]
    fn a_lone_word_after_any_list_or_quote_marker_may_pass_80_columns() {
        let link = format!("<https://example.org/{}>", "a".repeat(90));
        for marker in ["1. ", "1) ", "+ ", "> ", "  - ", "> - "] {
            let text = format!("{FLOAT_REMAINDER}\n{marker}{link}\n");
            parse_issue(FILE_NAME, &text)
                .unwrap_or_else(|error| panic!("`{marker}` and one word: {error}"));
            let prose = format!("{FLOAT_REMAINDER}\n{marker}{}\n", "word ".repeat(20));
            assert!(
                refusal(FILE_NAME, &prose).contains("80 columns"),
                "`{marker}` and prose"
            );
        }
    }

    // A file with CRLF line ends is measured without its `\r`, and a
    // refusal names the line a reader counts.
    #[test]
    fn a_crlf_issue_is_measured_by_its_lines() {
        let short = FLOAT_REMAINDER.replace('\n', "\r\n");
        parse_issue(FILE_NAME, &short).expect("short lines with CRLF");
        let exactly = format!("{short}\r\n{}\r\n", "y".repeat(39) + " " + &"z".repeat(40));
        parse_issue(FILE_NAME, &exactly).expect("80 columns fit before the CR");
        let long = format!("{short}\r\n{} end\r\n", "word ".repeat(16));
        let line_number = long
            .split("\r\n")
            .position(|line| line.ends_with(" end"))
            .expect("it is there")
            + 1;
        let error = refusal(FILE_NAME, &long);
        assert!(error.contains(&format!(":{line_number}:")), "{error}");
    }

    #[test]
    fn an_impossible_date_is_refused() {
        for date in [
            "2026-13-01",
            "2026-00-10",
            "2026-02-29",
            "2026-04-31",
            "2026-01-32",
            "2026-01-00",
            "2100-02-29",
        ] {
            let text =
                FLOAT_REMAINDER.replace("opened: 2026-10-11\n", &format!("opened: {date}\n"));
            assert!(refusal(FILE_NAME, &text).contains("`opened`"), "{date}");
        }
        for date in ["2028-02-29", "2000-02-29", "2026-12-31"] {
            let text =
                FLOAT_REMAINDER.replace("opened: 2026-10-11\n", &format!("opened: {date}\n"));
            parse_issue(FILE_NAME, &text).unwrap_or_else(|error| panic!("{date}: {error}"));
        }
    }

    #[test]
    fn a_closed_date_before_the_opened_one_is_refused() {
        let closed = |date: &str| {
            FLOAT_REMAINDER.replace(
                "status: open\nopened: 2026-10-11\n",
                &format!(
                    "status: closed\nopened: 2026-10-11\nclosed: {date}\nresolution: \"Fixed\"\n"
                ),
            ) + "\n### Resolution\n\nFixed.\n\n### Rationale\n\nBecause.\n"
        };
        parse_issue(FILE_NAME, &closed("2026-10-11")).expect("closed the day it was opened");
        let error = refusal(FILE_NAME, &closed("2026-10-10"));
        assert!(error.contains("`closed`"), "{error}");
    }

    // The body's `###` headings are its kind's, in the template's order,
    // none twice; one that would say nothing is left out.
    #[test]
    fn the_body_headings_follow_the_kind() {
        let with_headings = |headings: &[&str]| {
            let mut text = FLOAT_REMAINDER.replace("\n### What happens\n", "\n");
            for heading in headings {
                text.push_str(&format!("\n### {heading}\n\nText.\n"));
            }
            text
        };
        parse_issue(
            FILE_NAME,
            &with_headings(&[
                "What happens",
                "What should happen",
                "Program that shows it",
                "Where",
            ]),
        )
        .expect("every heading in order");
        parse_issue(FILE_NAME, &with_headings(&["What happens", "Where"]))
            .expect("headings left out");
        for headings in [
            &["What happens", "Motivation"][..],
            &["Where", "What happens"][..],
            &["What happens", "What happens"][..],
        ] {
            let error = refusal(FILE_NAME, &with_headings(headings));
            assert!(error.contains("heading"), "{headings:?}: {error}");
        }
        let fenced = format!(
            "{}\n```markdown\n### Motivation\n```\n",
            with_headings(&["Where"])
        );
        parse_issue(FILE_NAME, &fenced).expect("a heading in a fence is a sample");
        let deeper = format!("{}\n#### Anything\n", with_headings(&["Where"]));
        parse_issue(FILE_NAME, &deeper).expect("a deeper heading is the section's own");
    }

    // A closed issue ends with what solved it as it stood then, in more
    // than the header's line, and why; an open one has nothing solved to
    // say.
    #[test]
    fn a_closed_issue_ends_with_its_resolution_and_rationale() {
        let closed = FLOAT_REMAINDER.replace(
            "status: open\nopened: 2026-10-11\n",
            "status: closed\nopened: 2026-10-11\nclosed: 2027-01-15\nresolution: \"Fixed\"\n",
        );
        let resolved = format!(
            "{closed}\n### Where\n\nText.\n\n### Resolution\n\nFixed.\n\n### Rationale\n\nBecause.\n"
        );
        parse_issue(FILE_NAME, &resolved).expect("a closed issue with both sections");
        for (text, expected) in [
            (closed.clone(), "ends with"),
            (format!("{closed}\n### Resolution\n\nFixed.\n"), "ends with"),
            (
                format!("{closed}\n### Resolution\n\n### Rationale\n\nBecause.\n"),
                "`### Resolution` section is empty",
            ),
            (
                format!("{closed}\n### Resolution\n\nFixed.\n\n### Rationale\n\n"),
                "`### Rationale` section is empty",
            ),
            (
                format!("{closed}\n### Rationale\n\nBecause.\n\n### Resolution\n\nFixed.\n"),
                "in this order",
            ),
            (
                format!("{closed}\n### Resolution\n\nFixed.\n\n### Resolution\n\nAgain.\n"),
                "in this order",
            ),
            (
                format!(
                    "{closed}\n### Resolution\n\nFixed.\n\n### Rationale\n\nBecause.\n\n\
                     ### Where\n\nText.\n"
                ),
                "after the closing sections",
            ),
        ] {
            let error = refusal(FILE_NAME, &text);
            assert!(error.contains(expected), "{expected}: {error}");
        }
        for heading in CLOSING {
            let open = format!("{FLOAT_REMAINDER}\n### {heading}\n\nText.\n");
            let error = refusal(FILE_NAME, &open);
            assert!(error.contains("only a closed issue"), "{heading}: {error}");
        }
    }

    // The sample header the template shows is one the parser takes, so
    // that it never drifts from the rules again.
    #[test]
    fn the_template_sample_header_parses() {
        let readme = std::fs::read_to_string(
            crate::spec::tests::repository_root().join("docs/issues/TEMPLATE.md"),
        )
        .expect("the template is there");
        let mut sample = Vec::new();
        let mut in_sample = false;
        walk_markdown(&readme, |_, line, place| match place {
            crate::spec::Place::Opens("markdown") if sample.is_empty() => in_sample = true,
            crate::spec::Place::Inside if in_sample => sample.push(line),
            crate::spec::Place::Closes => in_sample = false,
            _ => {}
        });
        assert!(
            sample.first() == Some(&"---"),
            "the sample is the template's first block"
        );
        let text = sample.join("\n") + "\n";
        let issue = parse_issue("0042-sample.md", &text).expect("the sample parses");
        assert_eq!(
            issue.title,
            r"A `Float`'s floored `\\` can answer the divisor itself"
        );
    }

    // The headings the checker holds a body to are the table the template
    // shows a writer.
    #[test]
    fn the_headings_are_the_template_table() {
        let readme = std::fs::read_to_string(
            crate::spec::tests::repository_root().join("docs/issues/TEMPLATE.md"),
        )
        .expect("the template is there");
        let mut covered = Vec::new();
        for row in lines_of(&readme).filter(|line| line.starts_with("| `")) {
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            let headings: Vec<&str> = cells[2].split(" · ").collect();
            for name in cells[1].split(", ") {
                let kind = Kind::parse(name.trim_matches('`')).expect("a kind");
                assert_eq!(kind.headings(), headings.as_slice(), "{name}");
                covered.push(kind);
            }
        }
        assert!(
            Kind::ALL.iter().all(|kind| covered.contains(kind)),
            "every kind has its row"
        );
    }

    #[test]
    fn an_issue_without_a_body_is_refused() {
        let header_end = FLOAT_REMAINDER.rfind("---\n").expect("the header ends") + 4;
        refusal(FILE_NAME, &FLOAT_REMAINDER[..header_end]);
    }

    #[test]
    fn a_file_name_disagreeing_with_its_number_is_refused() {
        assert_eq!(
            parse_issue("0042-x.md", FLOAT_REMAINDER)
                .expect("a four-digit number and a slug")
                .number,
            42
        );
        for file_name in [
            "42-x.md",
            "0042_x.md",
            "0042-.md",
            "0042-Upper.md",
            "0042-double--hyphen.md",
            "0042-trailing-.md",
            "0000-zero.md",
            "0042-x.txt",
        ] {
            refusal(file_name, FLOAT_REMAINDER);
        }
    }

    #[test]
    fn two_files_with_one_number_are_refused() {
        let error = check_issues(&[
            issue(300, "first", Priority::Second, Status::Open),
            issue(300, "second", Priority::Second, Status::Open),
        ])
        .expect_err("one number twice");
        assert!(
            error.contains("0300-first.md") && error.contains("0300-second.md"),
            "{error}"
        );
    }

    #[test]
    fn a_related_number_without_its_file_is_refused() {
        let mut first = issue(1, "first", Priority::Second, Status::Open);
        first.related = vec![2];
        let mut second = issue(2, "second", Priority::Second, Status::Open);
        second.related = vec![1];
        check_issues(&[first.clone(), second]).expect("issue 2 exists");
        let error = check_issues(&[first.clone()]).expect_err("issue 2 is missing");
        assert!(
            error.contains("0001-first.md") && error.contains('2'),
            "{error}"
        );
        first.related = vec![1];
        check_issues(&[first]).expect_err("an issue related to itself");
    }

    #[test]
    fn a_related_issue_that_does_not_name_it_back_is_refused() {
        let mut first = issue(1, "first", Priority::Second, Status::Open);
        first.related = vec![2];
        let error = check_issues(&[first, issue(2, "second", Priority::Second, Status::Open)])
            .expect_err("issue 2 does not name issue 1");
        assert!(
            error.contains("0001-first.md") && error.contains("0002-second.md"),
            "{error}"
        );
    }

    #[test]
    fn the_index_lists_open_issues_by_priority_then_number() {
        let mut pipe = issue(3, "pipe", Priority::First, Status::Open);
        pipe.title = "A `|` in a title".to_string();
        pipe.wrong_output = true;
        pipe.areas = vec![Area::Library, Area::Jit];
        let issues = [
            issue(1, "late", Priority::Third, Status::Open),
            issue(2, "done", Priority::First, Status::Closed),
            pipe,
            issue(4, "middle", Priority::Second, Status::Open),
            issue(5, "early", Priority::First, Status::Open),
        ];
        assert_eq!(
            index(&issues),
            indoc! {r"
                | # | Title | Kind | Areas | Priority |
                |---|---|---|---|---|
                | [3](0003-pipe.md) | A `\|` in a title | bug, wrong-output | library, jit | P1 |
                | [5](0005-early.md) | Issue 5 | bug | jit | P1 |
                | [4](0004-middle.md) | Issue 4 | bug | jit | P2 |
                | [1](0001-late.md) | Issue 1 | bug | jit | P3 |
            "}
        );
    }

    #[test]
    fn a_stale_index_is_refused() {
        let issues = [issue(1, "first", Priority::Second, Status::Open)];
        let readme = format!("# Issues\n\n{INDEX_START}\n{}{INDEX_END}\n", index(&issues));
        check_index(&readme, &issues).expect("the index is current");
        let error = check_index(&readme, &[]).expect_err("the index is stale");
        assert!(error.contains("cargo xtask issues"), "{error}");
        check_index("# Issues\n", &issues).expect_err("the markers are missing");
    }

    #[test]
    fn write_index_replaces_only_the_index() {
        let scratch = Scratch::new("issues-write-index");
        scratch.write(
            "docs/issues/README.md",
            &format!("# Issues\n\nText.\n\n{INDEX_START}\nold\n{INDEX_END}\n\nAfter.\n"),
        );
        scratch.write(
            "docs/issues/0001-first.md",
            &FLOAT_REMAINDER.replace("related: [137]\n", ""),
        );
        write_index(&scratch.0).expect("the index is written");
        let readme = std::fs::read_to_string(scratch.0.join("docs/issues/README.md"))
            .expect("the README is there");
        assert!(readme.starts_with("# Issues\n\nText.\n\n"), "{readme}");
        assert!(
            readme.ends_with(&format!("{INDEX_END}\n\nAfter.\n")),
            "{readme}"
        );
        assert!(readme.contains("| [1](0001-first.md) |"), "{readme}");
        let issues = issues_in(&scratch.0.join(DIRECTORY)).expect("the issues parse");
        check_index(&readme, &issues).expect("the written index is current");
    }

    #[test]
    fn links_are_found_from_documents_relative_to_each() {
        let scratch = Scratch::new("issues-links");
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                # Execution

                Open: [issue 1](../issues/0001-first.md), a first;
                [issue 2](../issues/0002-second.md#what-happens), a second.

                See [issue 3](../issues/0003-third.md); a sample, `[issue 8](../issues/0008-x.md)`.

                ```markdown
                [issue 4](../issues/0004-fourth.md)
                ```
            "},
        );
        scratch.write(
            "CLAUDE.md",
            "The road: [issue 5](docs/issues/0005-fifth.md).\n",
        );
        scratch.write(
            "docs/issues/0006-sixth.md",
            "Related: [issue 7](0007-seventh.md).\n",
        );
        let links = links_in(&scratch.0).expect("the links are read");
        let found: Vec<(&str, bool)> = links
            .iter()
            .map(|link| (link.target.as_str(), link.in_open_paragraph))
            .collect();
        assert_eq!(
            found,
            [
                ("0005-fifth.md", false),
                ("0001-first.md", true),
                ("0002-second.md", true),
                ("0003-third.md", false),
                ("0007-seventh.md", false),
            ]
        );
        assert_eq!(links[2].line, 4);
    }

    // An `Open:` line that continues a paragraph opens none, so the gate
    // would not hold its links to open issues.
    #[test]
    fn an_open_line_inside_a_paragraph_is_refused() {
        let scratch = Scratch::new("issues-open-inside");
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                # Execution

                The mechanism, which is still open.
                Open: [issue 1](../issues/0001-first.md).
            "},
        );
        let error = links_in(&scratch.0).expect_err("the `Open:` line continues a paragraph");
        assert!(
            error.contains("docs/design/execution.md:4") && error.contains("blank line"),
            "{error}"
        );
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                # Execution
                Open: [issue 1](../issues/0001-first.md).

                The mechanism.

                Open: [issue 2](../issues/0002-second.md).
            "},
        );
        let links = links_in(&scratch.0).expect("each `Open:` begins a paragraph");
        assert!(links.iter().all(|link| link.in_open_paragraph), "{links:?}");
    }

    // A code span may be wrapped across the lines of its paragraph; its
    // text is a sample on both, and what follows it is not.
    #[test]
    fn a_code_span_wrapped_across_lines_hides_only_its_text() {
        let scratch = Scratch::new("issues-wrapped-span");
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                A sample, `[issue 8](../issues/0008-x.md) and
                [issue 9](../issues/0009-y.md)`, then [issue 1](../issues/0001-first.md).

                An unmatched ` is a backtick, [issue 2](../issues/0002-second.md).

                A span `opened

                after a blank line closes nothing: [issue 3](../issues/0003-third.md) `x`.
            "},
        );
        let links = links_in(&scratch.0).expect("the links are read");
        let found: Vec<(&str, usize)> = links
            .iter()
            .map(|link| (link.target.as_str(), link.line))
            .collect();
        assert_eq!(
            found,
            [
                ("0001-first.md", 2),
                ("0002-second.md", 4),
                ("0003-third.md", 8)
            ]
        );
    }

    // The specification's chapters and the runtime comparison link issues
    // too, and such a link names the issue.
    #[test]
    fn the_specification_and_the_runtime_comparison_are_scanned() {
        let scratch = Scratch::new("issues-spec-links");
        scratch.write(
            "docs/spec/language/semantics.md",
            "A gap: [issue 1](../../issues/0001-first.md).\n",
        );
        scratch.write(
            "docs/runtime-comparison/actors.md",
            "See [issue 2](../issues/0002-second.md).\n",
        );
        let links = links_in(&scratch.0).expect("the links are read");
        let found: Vec<&str> = links.iter().map(|link| link.target.as_str()).collect();
        assert_eq!(found, ["0002-second.md", "0001-first.md"]);
    }

    // A path to an issue in any file -- a Rust comment, a golden, a TOML
    // setting -- names an issue's file as it is named now.
    #[test]
    fn a_path_to_a_missing_issue_in_any_file_is_refused() {
        let scratch = Scratch::new("issues-paths");
        scratch.write(
            "docs/issues/README.md",
            &format!("# Issues\n\n{INDEX_START}\n{INDEX_END}\n"),
        );
        scratch.write(
            "docs/issues/0001-first.md",
            &FLOAT_REMAINDER.replace("related: [137]\n", ""),
        );
        scratch.write(
            "docs/OPEN-WORK.md",
            "Next: [issue 1](issues/0001-first.md).\n",
        );
        scratch.write(
            "crates/ns-runtime/src/vm.rs",
            "// The cost (docs/issues/0001-first.md) is known.\n",
        );
        scratch.write(
            ".config/nextest.toml",
            "# Slow, see issues/0001-first.md.\n",
        );
        scratch.write(
            "docs/superpowers/plans/2026-01-01-0000-old.md",
            "Left as written: docs/issues/0001-old-name.md.\n",
        );
        scratch.write(
            "prior-art/somewhere/notes.md",
            "Not ours: docs/issues/0001-old-name.md.\n",
        );
        run(&scratch.0, false).expect("every path names the file");
        scratch.write(
            "goldens/language/gap.toml",
            "# issue: docs/issues/0001-old-name.md\n",
        );
        let error = run(&scratch.0, true).expect_err("a stale path");
        assert!(
            error.contains("goldens/language/gap.toml:1") && error.contains("0001-old-name.md"),
            "{error}"
        );
    }

    fn link(document: &str, target: &str, in_open_paragraph: bool) -> IssueLink {
        IssueLink {
            document: PathBuf::from(document),
            line: 1,
            target: target.to_string(),
            in_open_paragraph,
        }
    }

    #[test]
    fn a_link_to_a_renamed_slug_is_refused() {
        let issues = [issue(1, "first", Priority::Second, Status::Open)];
        check_links(
            &issues,
            &[link("docs/design/execution.md", "0001-first.md", true)],
        )
        .expect("the link names the file");
        let error = check_links(
            &issues,
            &[
                link("docs/design/execution.md", "0001-first.md", true),
                link("docs/design/memory.md", "0001-old-name.md", false),
            ],
        )
        .expect_err("a stale slug");
        assert!(
            error.contains("docs/design/memory.md") && error.contains("0001-old-name.md"),
            "{error}"
        );
    }

    #[test]
    fn an_open_paragraph_naming_a_closed_issue_is_refused() {
        let issues = [issue(1, "first", Priority::Second, Status::Closed)];
        check_links(
            &issues,
            &[link("docs/design/execution.md", "0001-first.md", false)],
        )
        .expect("a closed issue may be named outside an `Open:` paragraph");
        let error = check_links(
            &issues,
            &[link("docs/design/execution.md", "0001-first.md", true)],
        )
        .expect_err("an `Open:` paragraph names a closed issue");
        assert!(error.contains("closed"), "{error}");
    }

    #[test]
    fn an_open_issue_no_document_links_is_refused() {
        let issues = [issue(1, "first", Priority::Second, Status::Open)];
        let error = check_links(
            &issues,
            &[link("docs/issues/0002-second.md", "0001-first.md", false)],
        )
        .expect_err("only another issue names it");
        assert!(error.contains("0001-first.md"), "{error}");
    }

    #[test]
    fn run_checks_the_repository_as_the_gate_does() {
        let scratch = Scratch::new("issues-run");
        scratch.write(
            "docs/issues/README.md",
            &format!("# Issues\n\n{INDEX_START}\n{INDEX_END}\n"),
        );
        scratch.write(
            "docs/issues/0001-first.md",
            &FLOAT_REMAINDER.replace("related: [137]\n", ""),
        );
        scratch.write(
            "docs/OPEN-WORK.md",
            "Next: [issue 1](issues/0001-first.md).\n",
        );
        run(&scratch.0, true).expect_err("the index is stale");
        run(&scratch.0, false).expect("the index is written");
        run(&scratch.0, true).expect("everything is current");
    }

    #[test]
    fn the_open_work_and_the_roadmap_are_wrapped_as_the_issues_are() {
        let scratch = Scratch::new("issues-wrapped-documents");
        let long = format!(
            "{} end
",
            "word ".repeat(16)
        );
        scratch.write(
            "docs/OPEN-WORK.md",
            &format!(
                "# Next

{long}"
            ),
        );
        scratch.write(
            "docs/ROADMAP.md",
            &format!(
                "```
{long}```

{}
",
                "x".repeat(90)
            ),
        );
        let error = check_wrapped(&scratch.0).expect_err("a long line of OPEN-WORK");
        assert!(error.contains("docs/OPEN-WORK.md:3"), "{error}");
        assert!(!error.contains("ROADMAP"), "{error}");
        scratch.write("docs/OPEN-WORK.md", "# Next\n\nshort\n");
        check_wrapped(&scratch.0).expect("both are wrapped");
    }

    // A repository's files are its tracked ones and those not yet added,
    // since a path written in a new file is as stale as one in a tracked
    // file; what `.gitignore` names is no one's text.
    #[test]
    fn a_repository_is_searched_in_its_untracked_files_too() {
        let scratch = Scratch::new("issues-git");
        let status = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&scratch.0)
            .status()
            .expect("git runs");
        assert!(status.success(), "git init failed");
        scratch.write(".gitignore", "ignored.txt\n");
        scratch.write("ignored.txt", "docs/issues/0002-missing.md\n");
        let issues = [issue(1, "first", Priority::Second, Status::Open)];
        check_paths(&scratch.0, &issues).expect("an ignored file names nothing");
        scratch.write("notes.txt", "See docs/issues/0002-missing.md.\n");
        let error = check_paths(&scratch.0, &issues).expect_err("an untracked file's path");
        assert!(
            error.contains("notes.txt:1") && error.contains("0002-missing.md"),
            "{error}"
        );
    }

    // A git that fails says why on its standard error, and the refusal
    // carries it.
    #[test]
    fn a_failing_git_is_refused_with_what_it_said() {
        let scratch = Scratch::new("issues-git-fails");
        scratch.write(".git", "not a repository\n");
        let error = check_paths(&scratch.0, &[]).expect_err("git cannot list the files");
        assert!(error.contains("gitfile"), "{error}");
    }

    // A fence never closed hides every line after it from the checks, so
    // it is refused wherever a body or a document is read.
    #[test]
    fn a_fence_never_closed_is_refused() {
        let body = format!("{FLOAT_REMAINDER}\n```\n{}\n", "word ".repeat(20));
        assert!(
            refusal(FILE_NAME, &body).contains("never closed"),
            "an issue's body"
        );

        let scratch = Scratch::new("issues-unclosed-fence");
        scratch.write("docs/OPEN-WORK.md", "# Next\n\n~~~\nshort\n");
        let error = check_wrapped(&scratch.0).expect_err("OPEN-WORK's fence is open");
        assert!(
            error.contains("docs/OPEN-WORK.md:3") && error.contains("never closed"),
            "{error}"
        );

        scratch.write(
            "docs/design/execution.md",
            "# Execution\n\n````\n[issue 1](../issues/0001-first.md)\n",
        );
        let error = links_in(&scratch.0).expect_err("the design document's fence is open");
        assert!(
            error.contains("docs/design/execution.md:3") && error.contains("never closed"),
            "{error}"
        );
    }

    // A backslash-escaped backtick is a backtick, no span's delimiter.
    #[test]
    fn an_escaped_backtick_opens_no_code_span() {
        let scratch = Scratch::new("issues-escaped-backtick");
        scratch.write(
            "docs/design/execution.md",
            indoc! {r"
                An escaped \` is literal, [issue 1](../issues/0001-first.md), then `a span`.
            "},
        );
        let links = links_in(&scratch.0).expect("the links are read");
        let found: Vec<&str> = links.iter().map(|link| link.target.as_str()).collect();
        assert_eq!(found, ["0001-first.md"]);
    }

    // A table row is a unit of its own, so a code span closes within its
    // row and a lone backtick in one hides nothing of the next.
    #[test]
    fn a_code_span_does_not_cross_table_rows() {
        let scratch = Scratch::new("issues-table-span");
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                | `x | [issue 1](../issues/0001-first.md) |
                | [issue 2](../issues/0002-second.md) ` |
            "},
        );
        let links = links_in(&scratch.0).expect("the links are read");
        let found: Vec<&str> = links.iter().map(|link| link.target.as_str()).collect();
        assert_eq!(found, ["0001-first.md", "0002-second.md"]);
    }

    // A heading is one to six `#` and a space or the line's end; `#123`
    // begins a line of prose, which continues its paragraph and is wrapped.
    #[test]
    fn a_number_after_a_hash_begins_no_heading() {
        let scratch = Scratch::new("issues-hash-number");
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                Open: [issue 1](../issues/0001-first.md), and
                #123 is a number, [issue 2](../issues/0002-second.md).
            "},
        );
        let links = links_in(&scratch.0).expect("the links are read");
        assert!(
            links.len() == 2 && links.iter().all(|link| link.in_open_paragraph),
            "{links:?}"
        );

        let long = format!("{FLOAT_REMAINDER}\n#123 {}\n", "word ".repeat(20));
        assert!(refusal(FILE_NAME, &long).contains("80 columns"));
        let heading = format!("{FLOAT_REMAINDER}\n####### {}\n", "word ".repeat(20));
        assert!(
            refusal(FILE_NAME, &heading).contains("80 columns"),
            "seven `#` are prose"
        );
    }

    // A heading interrupts a paragraph without a blank line before it, so
    // an `Open:` paragraph's links end there.
    #[test]
    fn a_heading_ends_an_open_paragraph() {
        let scratch = Scratch::new("issues-heading-interrupts");
        scratch.write(
            "docs/design/execution.md",
            indoc! {"
                Open: [issue 1](../issues/0001-first.md).
                ## Next
                [issue 2](../issues/0002-second.md) is not the open paragraph's.
            "},
        );
        let links = links_in(&scratch.0).expect("the links are read");
        let found: Vec<(&str, bool)> = links
            .iter()
            .map(|link| (link.target.as_str(), link.in_open_paragraph))
            .collect();
        assert_eq!(found, [("0001-first.md", true), ("0002-second.md", false)]);
    }
}
