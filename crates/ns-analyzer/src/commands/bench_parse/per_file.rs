//! `bench-parse --per-file`: each file's own time for the lexer, `parse`
//! and `parse_for_editor`, by which a change's cost is found in the file
//! it slowed, where the sets say how the front end stands as a whole.
//!
//! Each operation is timed once per file per round, a call of its own. A
//! round goes over every file for one operation before it turns to the
//! next, and takes the files in turn rather than timing one many times
//! in a row, so that a file is never timed with the caches its own
//! previous run, or another operation's run on it, left warm; and every
//! round's sum over the files is one sample of the whole's time. One
//! round that is not counted warms up first. The report gives each
//! file's median per operation and the total's minimum, median and
//! maximum; `--csv` writes every file's medians in nanoseconds, by which
//! two trees are compared.

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// The order of the per-file table.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SortKey {
    /// The slowest `parse` first.
    Parse,
    /// The slowest lexer first.
    Lex,
    /// The slowest `parse_for_editor` first.
    Editor,
    /// The highest `parse` time per token first.
    PerToken,
    /// The largest file first.
    Size,
    /// By name.
    Name,
}

/// What `--per-file` takes beside the directories.
pub(crate) struct PerFileOptions {
    /// The rounds timed after the warm-up round.
    pub(crate) rounds: usize,
    pub(crate) sort: SortKey,
    /// Only the first this many files of the table.
    pub(crate) top: Option<usize>,
    /// Only the files whose name contains this text.
    pub(crate) filter: Option<String>,
    /// Where every file's medians are written as CSV.
    pub(crate) csv: Option<PathBuf>,
}

/// An operation timed on each file, in the order the report lists them.
#[derive(Clone, Copy)]
enum Operation {
    Lex,
    Parse,
    Editor,
}

impl Operation {
    const ALL: [Operation; 3] = [Operation::Lex, Operation::Parse, Operation::Editor];

    fn name(self) -> &'static str {
        match self {
            Operation::Lex => "lex",
            Operation::Parse => "parse",
            Operation::Editor => "editor",
        }
    }

    fn index(self) -> usize {
        match self {
            Operation::Lex => 0,
            Operation::Parse => 1,
            Operation::Editor => 2,
        }
    }

    /// The operation once over `text`, and how long it took. Its answer
    /// is dropped inside the timing, as in the sets: a tree cheaper to
    /// free is a gain the measurement should see.
    fn time(self, text: &str) -> Duration {
        let started = Instant::now();
        match self {
            Operation::Lex => drop(black_box(ns_syntax::lex(black_box(text)))),
            Operation::Parse => drop(black_box(ns_syntax::parse(black_box(text)))),
            Operation::Editor => drop(black_box(ns_syntax::parse_for_editor(black_box(text)))),
        }
        started.elapsed()
    }
}

/// One file and its samples.
struct File {
    /// Its path below the one directory named, or as given where several
    /// are, with `/` between the parts on every platform, so that two
    /// machines' CSVs name a file alike.
    name: String,
    text: String,
    /// The lexer's tokens: how much a file holds, since one of short
    /// names and many sends holds more of them a byte than one of long
    /// names and comments.
    tokens: usize,
    /// Per operation, one duration a timed round.
    samples: [Vec<Duration>; 3],
}

impl File {
    fn median(&self, operation: Operation) -> Duration {
        median(&self.samples[operation.index()])
    }
}

/// Times each of the accepted `files` that `options.filter` keeps, prints
/// the table and the totals and writes the CSV where asked; fails where
/// no file is left or the CSV cannot be written.
pub(super) fn execute(
    files: Vec<(PathBuf, String)>,
    base: Option<&Path>,
    options: &PerFileOptions,
) -> ExitCode {
    let mut files: Vec<File> = files
        .into_iter()
        .map(|(path, text)| File {
            name: name_of(&path, base),
            tokens: ns_syntax::lex(&text).map_or(0, |tokens| tokens.len()),
            text,
            samples: [const { Vec::new() }; 3],
        })
        .filter(|file| {
            options
                .filter
                .as_ref()
                .is_none_or(|filter| file.name.contains(filter.as_str()))
        })
        .collect();
    if files.is_empty() {
        eprintln!("error: no accepted `.ns` file to time");
        return ExitCode::FAILURE;
    }
    for operation in Operation::ALL {
        for file in &files {
            black_box(operation.time(&file.text));
        }
    }
    for _ in 0..options.rounds {
        for operation in Operation::ALL {
            for file in &mut files {
                let elapsed = operation.time(&file.text);
                file.samples[operation.index()].push(elapsed);
            }
        }
    }
    print!("{}", table(&files, options));
    print!("{}", totals(&files, options.rounds));
    if let Some(path) = &options.csv
        && let Err(error) = std::fs::write(path, csv(&files))
    {
        eprintln!("error: writing {}: {error}", path.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// `path` below `base` where given, else as given, with `/` between
/// its parts.
fn name_of(path: &Path, base: Option<&Path>) -> String {
    base.and_then(|base| path.strip_prefix(base).ok())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The per-file table in the order `options.sort` says, cut to
/// `options.top`.
fn table(files: &[File], options: &PerFileOptions) -> String {
    let mut order: Vec<&File> = files.iter().collect();
    let slowest =
        |operation: Operation| move |file: &&File| std::cmp::Reverse(file.median(operation));
    match options.sort {
        SortKey::Parse => order.sort_by_key(slowest(Operation::Parse)),
        SortKey::Lex => order.sort_by_key(slowest(Operation::Lex)),
        SortKey::Editor => order.sort_by_key(slowest(Operation::Editor)),
        SortKey::PerToken => order.sort_by(|first, second| {
            let per_token =
                |file: &File| nanoseconds_per_token(file.tokens, file.median(Operation::Parse));
            per_token(second).total_cmp(&per_token(first))
        }),
        SortKey::Size => order.sort_by_key(|file| std::cmp::Reverse(file.text.len())),
        SortKey::Name => order.sort_by(|first, second| first.name.cmp(&second.name)),
    }
    let shown = options.top.unwrap_or(order.len()).min(order.len());
    let name_width = order[..shown]
        .iter()
        .map(|file| file.name.len())
        .max()
        .unwrap_or(0)
        .max("file".len());
    let mut text = String::new();
    let _ = writeln!(
        text,
        "{:<name_width$} {:>9} {:>8} {:>11} {:>11} {:>11} {:>11} {:>13}",
        "file", "bytes", "tokens", "lex µs", "parse µs", "editor µs", "parse MB/s", "parse ns/tok"
    );
    for file in &order[..shown] {
        let parse = file.median(Operation::Parse);
        let _ = writeln!(
            text,
            "{:<name_width$} {:>9} {:>8} {:>11.1} {:>11.1} {:>11.1} {:>11.1} {:>13.1}",
            file.name,
            file.text.len(),
            file.tokens,
            microseconds(file.median(Operation::Lex)),
            microseconds(parse),
            microseconds(file.median(Operation::Editor)),
            megabytes_per_second(file.text.len(), parse),
            nanoseconds_per_token(file.tokens, parse),
        );
    }
    if shown < order.len() {
        let _ = writeln!(text, "... {} more", order.len() - shown);
    }
    let _ = writeln!(text, "(medians of each file's {} rounds)", options.rounds);
    text
}

/// The total over every file per operation: each round's sum one sample.
fn totals(files: &[File], rounds: usize) -> String {
    let bytes: usize = files.iter().map(|file| file.text.len()).sum();
    let tokens: usize = files.iter().map(|file| file.tokens).sum();
    let mut text = String::new();
    let _ = writeln!(
        text,
        "\ntotal over {} files, {bytes} bytes, {tokens} tokens, {rounds} rounds:",
        files.len()
    );
    let _ = writeln!(
        text,
        "{:<9} {:>10} {:>10} {:>10} {:>12} {:>14}",
        "operation", "min ms", "median ms", "max ms", "median MB/s", "median ns/tok"
    );
    for operation in Operation::ALL {
        let mut sums: Vec<Duration> = (0..rounds)
            .map(|round| {
                files
                    .iter()
                    .map(|file| file.samples[operation.index()][round])
                    .sum()
            })
            .collect();
        sums.sort();
        let median = median(&sums);
        let _ = writeln!(
            text,
            "{:<9} {:>10.2} {:>10.2} {:>10.2} {:>12.1} {:>14.1}",
            operation.name(),
            milliseconds(sums[0]),
            milliseconds(median),
            milliseconds(sums[sums.len() - 1]),
            megabytes_per_second(bytes, median),
            nanoseconds_per_token(tokens, median),
        );
    }
    text
}

/// Every file's medians in nanoseconds, a row a file in the order of
/// their names; a name holding a comma or a quote is quoted.
fn csv(files: &[File]) -> String {
    let mut text = String::from("file,bytes,tokens,lex_ns,parse_ns,editor_ns\n");
    for file in files {
        let name = if file.name.contains([',', '"']) {
            format!("\"{}\"", file.name.replace('"', "\"\""))
        } else {
            file.name.clone()
        };
        let _ = writeln!(
            text,
            "{name},{},{},{},{},{}",
            file.text.len(),
            file.tokens,
            file.median(Operation::Lex).as_nanos(),
            file.median(Operation::Parse).as_nanos(),
            file.median(Operation::Editor).as_nanos(),
        );
    }
    text
}

/// The median of `samples`, the lower of the middle two for an even
/// count.
fn median(samples: &[Duration]) -> Duration {
    let mut sorted = samples.to_vec();
    sorted.sort();
    sorted[(sorted.len() - 1) / 2]
}

fn microseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

fn megabytes_per_second(bytes: usize, duration: Duration) -> f64 {
    bytes as f64 / 1e6 / duration.as_secs_f64().max(1e-12)
}

fn nanoseconds_per_token(tokens: usize, duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e9 / tokens.max(1) as f64
}
