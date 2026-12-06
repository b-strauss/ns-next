//! The open work as files: one Markdown file an issue under
//! `docs/issues/`, its header the facts a tracker would hold -- kind,
//! areas, priority, status -- and the index `docs/issues/README.md` lists
//! the open ones. This module reads the headers, checks them and every link
//! to an issue, and writes the index (`docs/issues/README.md`; the skill
//! `filing-an-issue`).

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

/// Where a message about a line of an issue's file points.
/// The width a body's prose is wrapped at, in characters.
const WIDTH: usize = 80;

/// The index of the first line of a body that passes [`WIDTH`] though it
/// could be wrapped: a line of prose or a list item. A heading and a table
/// row are one line by Markdown's rules, a code block is shown as written,
/// and a line that is one word after its indentation and list marker -- a
/// long link or path -- has nowhere to break.
fn first_unwrapped_line(body: &[&str]) -> Option<usize> {
    let mut in_code_block = false;
    body.iter().position(|line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_code_block = !in_code_block;
            return false;
        }
        if in_code_block
            || trimmed.starts_with('#')
            || trimmed.starts_with('|')
            || line.chars().count() <= WIDTH
        {
            return false;
        }
        let content = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| {
                let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
                (digits > 0)
                    .then(|| trimmed[digits..].strip_prefix(". "))
                    .flatten()
            })
            .unwrap_or(trimmed);
        content.trim().contains(' ')
    })
}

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

/// Whether a value is a date, `YYYY-MM-DD`.
fn is_date(value: &str) -> bool {
    value.len() == 10
        && value.char_indices().all(|(index, character)| {
            if index == 4 || index == 7 {
                character == '-'
            } else {
                character.is_ascii_digit()
            }
        })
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
    if let Some(index) = first_unwrapped_line(&lines[header_end + 1..]) {
        return Err(format!(
            "{}: a line of prose passes {WIDTH} columns; wrap it",
            place(file_name, header_end + index + 2)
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

/// Every issue of `directory` -- each Markdown file but its `README.md` --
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
        if file_name == "README.md" {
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
/// that every related number names another issue.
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
            } else if !issues.iter().any(|other| other.number == *related) {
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

/// A Markdown line with its code spans left out, since a link in one is a
/// sample, not a link.
fn without_code_spans(line: &str) -> String {
    line.split('`')
        .enumerate()
        .filter(|(index, _)| index % 2 == 0)
        .map(|(_, text)| text)
        .collect()
}

/// The issue file a Markdown line's links name from `document`.
fn issue_targets(document: &Path, line: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let line = without_code_spans(line);
    let mut rest = line.as_str();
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
            && file_name != "README.md"
            && file_name.ends_with(".md")
        {
            targets.push(file_name.clone());
        }
    }
    targets
}

/// Every link to an issue's file from `CLAUDE.md`, the documents directly
/// in `docs/`, the design documents and the issues themselves, fenced
/// blocks left out as samples.
pub fn links_in(root: &Path) -> Result<Vec<IssueLink>, String> {
    let mut documents = vec![root.join("CLAUDE.md")];
    for directory in ["docs", "docs/design", DIRECTORY] {
        documents.extend(markdown_files_in(&root.join(directory))?);
    }
    let mut links = Vec::new();
    for path in documents {
        if !path.is_file() {
            continue;
        }
        let document = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: cannot be read: {error}", display(&path)))?;
        let mut paragraph_starts = true;
        let mut in_open_paragraph = false;
        walk_markdown(&text, |line, content, place| {
            if !place.is_outside() {
                paragraph_starts = true;
                in_open_paragraph = false;
                return;
            }
            if content.trim().is_empty() {
                paragraph_starts = true;
                in_open_paragraph = false;
                return;
            }
            if paragraph_starts {
                in_open_paragraph = content.trim_start().starts_with("Open:");
                paragraph_starts = false;
            }
            for target in issue_targets(&document, content) {
                links.push(IssueLink {
                    document: document.clone(),
                    line,
                    target,
                    in_open_paragraph,
                });
            }
        });
    }
    Ok(links)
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
        );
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
             ### A heading as long as it needs to be, never wrapped, since a heading is one line\n\n\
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
        check_issues(&[
            first.clone(),
            issue(2, "second", Priority::Second, Status::Open),
        ])
        .expect("issue 2 exists");
        let error = check_issues(&[first.clone()]).expect_err("issue 2 is missing");
        assert!(
            error.contains("0001-first.md") && error.contains('2'),
            "{error}"
        );
        first.related = vec![1];
        check_issues(&[first]).expect_err("an issue related to itself");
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
}
