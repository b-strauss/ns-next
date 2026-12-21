//! `ns-next-analyzer bench-parse`: the front end's benchmarks
//! (`docs/design/frontend.md`, "Benchmarks").
//!
//! Each set is a fixed list of checked-in files `parse` accepts, read
//! before anything is timed, and one operation of `ns-syntax`'s over each
//! text: a pass is the operation over every text of the set. A set is warmed up by one
//! pass, then timed in runs of as many passes as make a run last at
//! least `MINIMUM_RUN`, so that the clock's resolution and a run's fixed
//! costs vanish in the run's length; a run's figure is its time divided
//! by its passes, and a set reports the median, the minimum and the
//! maximum of its runs and the bytes per second at the median. Nothing
//! inside a timed run reads a file or writes a line. With `--per-file`
//! the same files are timed one by one instead (`per_file`).

use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ns_syntax::ast::Dialect;
use ns_tooling::source::collect_ns_files;

mod per_file;

pub(crate) use per_file::{PerFileOptions, SortKey};

/// The directories whose `.ns` files the file sets take when no
/// directory is named, relative to the current directory: the
/// repository's sources, run from its root.
const DEFAULT_DIRECTORIES: [&str; 4] = [
    "corpus",
    "goldens",
    "crates/ns-runtime/core-library",
    "benchmarks",
];

/// The environment switch under which a build with debug assertions
/// runs the command anyway: the command's own tests, which build no
/// release binary. Its figures time a debug build and mean nothing, which
/// the report says.
pub(crate) const DEBUG_SWITCH: &str = "NS_NEXT_BENCH_PARSE_DEBUG";

/// How long a timed run lasts at least: about a second, the
/// `measuring-performance` protocol's, long enough that the timer's
/// resolution and the run's own costs are noise.
const MINIMUM_RUN: Duration = Duration::from_secs(1);

/// How long a timed run lasts at least under `DEBUG_SWITCH`: the same
/// warm-up, calibration and runs as a release run's, shortened so that
/// the command's own test takes about a second. Only a build with debug
/// assertions reads the switch, so a release run always takes
/// `MINIMUM_RUN`.
const DEBUG_MINIMUM_RUN: Duration = Duration::from_millis(50);

/// The most a calibration step multiplies a run's passes by, so that a
/// first run measured near zero does not ask for a run of hours.
const MOST_GROWTH: u128 = 100;

/// A set of the benchmark: the operation it times and the texts it
/// times it over.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
pub(crate) enum Set {
    /// The lexer alone over every accepted file.
    Lex,
    /// `parse` over every accepted Newspeak3 file.
    Parse,
    /// `parse` over every accepted NewspeakNext file.
    ParseNext,
    /// `parse_for_editor` over every accepted file.
    EditorClean,
}

impl Set {
    /// Every set, in the order the report lists them.
    const ALL: [Set; 4] = [Set::Lex, Set::Parse, Set::ParseNext, Set::EditorClean];

    fn name(self) -> &'static str {
        match self {
            Set::Lex => "lex",
            Set::Parse => "parse",
            Set::ParseNext => "parse-next",
            Set::EditorClean => "editor-clean",
        }
    }

    /// The set's operation over one text, its answer handed to
    /// `black_box` so that the work cannot be optimized away; dropping
    /// the answer is timed too, as every reader of it pays for it.
    fn run_once(self, text: &str) {
        match self {
            Set::Lex => {
                black_box(ns_syntax::lex(black_box(text)).is_ok());
            }
            Set::Parse | Set::ParseNext => {
                black_box(ns_syntax::parse(black_box(text)).is_ok());
            }
            Set::EditorClean => {
                black_box(
                    ns_syntax::parse_for_editor(black_box(text))
                        .diagnostics
                        .len(),
                );
            }
        }
    }
}

/// A set's figures, every duration a pass's.
struct Figures {
    passes_per_run: u64,
    median: Duration,
    minimum: Duration,
    maximum: Duration,
}

/// What the report says of one set.
struct Record {
    set: Set,
    files: usize,
    bytes: usize,
    /// `None` for a set with no texts, which nothing can time.
    figures: Option<Figures>,
}

/// Times the chosen sets -- every set where none is chosen -- over the
/// `.ns` files `parse` accepts below `directories`, or below
/// `DEFAULT_DIRECTORIES` where none is named, `runs` runs each, prints a
/// line a set and writes the figures as JSON to `json` where given; with
/// `per_file`, times each of those files on its own instead. Refuses with exit status 2 in
/// a build with debug assertions, whose figures would be read as a
/// release build's, unless `DEBUG_SWITCH` is `1`, and a named directory
/// that is not one; fails if a file cannot be read.
pub(crate) fn execute(
    sets: &[Set],
    runs: usize,
    json: Option<&Path>,
    directories: &[PathBuf],
    per_file: Option<&PerFileOptions>,
) -> ExitCode {
    let debug_build = cfg!(debug_assertions);
    if debug_build {
        if std::env::var(DEBUG_SWITCH).as_deref() != Ok("1") {
            eprintln!(
                "error: bench-parse times a build without debug assertions; \
                 build ns-next-analyzer with --release"
            );
            return ExitCode::from(2);
        }
        eprintln!("warning: a build with debug assertions; these figures mean nothing");
    }
    let minimum_run = if debug_build {
        DEBUG_MINIMUM_RUN
    } else {
        MINIMUM_RUN
    };
    let mut chosen: Vec<Set> = if sets.is_empty() {
        Set::ALL.to_vec()
    } else {
        sets.to_vec()
    };
    chosen.sort();
    chosen.dedup();
    let directories: Vec<PathBuf> = if directories.is_empty() {
        DEFAULT_DIRECTORIES.iter().map(PathBuf::from).collect()
    } else {
        directories.to_vec()
    };
    for directory in &directories {
        if !directory.is_dir() {
            eprintln!("error: {} is not a directory", directory.display());
            return ExitCode::from(2);
        }
    }
    let read = match read_files(&directories) {
        Ok(files) => files,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    // Correct files only: a refused file stops at its first refusal and
    // would time the way to it, not a module, so it is left out and said.
    let read_count = read.len();
    let accepted: Vec<(PathBuf, String)> = read
        .into_iter()
        .filter(|(_, text)| ns_syntax::parse(text).is_ok())
        .collect();
    if accepted.len() < read_count {
        eprintln!(
            "note: {} files parse refuses are left out",
            read_count - accepted.len()
        );
    }
    if let Some(options) = per_file {
        // One directory names its files below it, as the old corpus bench
        // did; several name each by its path as given, so that two
        // directories' files of one name stay apart.
        let base = match directories.as_slice() {
            [directory] => Some(directory.as_path()),
            _ => None,
        };
        return per_file::execute(accepted, base, options);
    }
    let files: Vec<String> = accepted.into_iter().map(|(_, text)| text).collect();
    let mut records = Vec::new();
    for set in chosen {
        let texts = texts_of(set, &files);
        let bytes = texts.iter().map(String::len).sum();
        let figures = (!texts.is_empty()).then(|| measure(set, &texts, runs, minimum_run));
        let record = Record {
            set,
            files: texts.len(),
            bytes,
            figures,
        };
        println!("{}", line_of(&record));
        records.push(record);
    }
    if let Some(path) = json {
        let document = json_of(&records, runs, debug_build);
        let text = serde_json::to_string_pretty(&document).unwrap_or_default();
        if let Err(error) = std::fs::write(path, text + "\n") {
            eprintln!("error: writing {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// Every `.ns` file below `directories` with its text, in the order of
/// their paths.
fn read_files(directories: &[PathBuf]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut paths = Vec::new();
    for directory in directories {
        collect_ns_files(directory, &mut paths);
    }
    paths.sort();
    paths.dedup();
    paths
        .iter()
        .map(|path| {
            std::fs::read_to_string(path)
                .map(|text| (path.clone(), text))
                .map_err(|error| format!("reading {}: {error}", path.display()))
        })
        .collect()
}

/// The texts `set` times, chosen from the accepted `files` before
/// anything is timed.
fn texts_of(set: Set, files: &[String]) -> Vec<String> {
    let of_dialect = |dialect: Dialect| {
        files
            .iter()
            .filter(|text| ns_syntax::lexer::dialect_of(text) == dialect)
            .cloned()
            .collect()
    };
    match set {
        Set::Lex | Set::EditorClean => files.to_vec(),
        Set::Parse => of_dialect(Dialect::Newspeak3),
        Set::ParseNext => of_dialect(Dialect::NewspeakNext),
    }
}

/// How long `passes` passes of `set` over `texts` take.
fn timed(set: Set, texts: &[String], passes: u64) -> Duration {
    let started = Instant::now();
    for _ in 0..passes {
        for text in texts {
            set.run_once(text);
        }
    }
    started.elapsed()
}

/// The set warmed up by a pass, its passes a run calibrated until a run
/// lasts `minimum_run`, then `runs` runs timed.
fn measure(set: Set, texts: &[String], runs: usize, minimum_run: Duration) -> Figures {
    timed(set, texts, 1);
    let mut passes: u64 = 1;
    loop {
        let elapsed = timed(set, texts, passes);
        if elapsed >= minimum_run {
            break;
        }
        // Aim a little past the minimum, so that the next run is long
        // enough rather than just short of it again.
        let growth =
            (minimum_run.as_nanos() * 6 / 5 / elapsed.as_nanos().max(1)).clamp(2, MOST_GROWTH);
        passes = passes.saturating_mul(u64::try_from(growth).unwrap_or(2));
    }
    let mut figures: Vec<Duration> = (0..runs)
        .map(|_| Duration::from_secs_f64(timed(set, texts, passes).as_secs_f64() / passes as f64))
        .collect();
    figures.sort();
    let middle = figures.len() / 2;
    let median = if figures.len().is_multiple_of(2) {
        (figures[middle - 1] + figures[middle]) / 2
    } else {
        figures[middle]
    };
    Figures {
        passes_per_run: passes,
        median,
        minimum: figures[0],
        maximum: figures[figures.len() - 1],
    }
}

/// Bytes per second at a pass of `duration`.
fn bytes_per_second(bytes: usize, duration: Duration) -> f64 {
    bytes as f64 / duration.as_secs_f64().max(1e-12)
}

/// A record's line: the set, its files and bytes, then the median, the
/// minimum and maximum of a pass and the throughput at the median.
fn line_of(record: &Record) -> String {
    let head = format!(
        "{:<15}{:>6} files {:>11} bytes",
        record.set.name(),
        record.files,
        record.bytes
    );
    match &record.figures {
        None => format!("{head}  no input"),
        Some(figures) => format!(
            "{head}  median {:>10.3} ms  min {:>10.3} ms  max {:>10.3} ms  {:>8.1} MiB/s  \
             ({} passes a run)",
            figures.median.as_secs_f64() * 1e3,
            figures.minimum.as_secs_f64() * 1e3,
            figures.maximum.as_secs_f64() * 1e3,
            bytes_per_second(record.bytes, figures.median) / f64::from(1 << 20),
            figures.passes_per_run
        ),
    }
}

/// The report as JSON: the build, the runs a set and a record a set,
/// its figures `null` where the set had no input.
fn json_of(records: &[Record], runs: usize, debug_build: bool) -> serde_json::Value {
    let sets: Vec<serde_json::Value> = records
        .iter()
        .map(|record| {
            let mut value = serde_json::json!({
                "name": record.set.name(),
                "files": record.files,
                "bytes": record.bytes,
            });
            let figures = match &record.figures {
                None => serde_json::json!({
                    "passes_per_run": null,
                    "median_seconds": null,
                    "minimum_seconds": null,
                    "maximum_seconds": null,
                    "bytes_per_second": null,
                }),
                Some(figures) => serde_json::json!({
                    "passes_per_run": figures.passes_per_run,
                    "median_seconds": figures.median.as_secs_f64(),
                    "minimum_seconds": figures.minimum.as_secs_f64(),
                    "maximum_seconds": figures.maximum.as_secs_f64(),
                    "bytes_per_second": bytes_per_second(record.bytes, figures.median),
                }),
            };
            if let (Some(object), serde_json::Value::Object(more)) =
                (value.as_object_mut(), figures)
            {
                object.extend(more);
            }
            value
        })
        .collect();
    serde_json::json!({
        "build": if debug_build { "debug" } else { "release" },
        "runs": runs,
        "sets": sets,
    })
}
