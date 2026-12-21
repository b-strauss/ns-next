//! The `lean` group's differential run of the lexer
//! (`docs/design/formal-model.md`, "The differential run"): every `.ns`
//! source of the repository's corpus, goldens, core library and
//! benchmarks, and every lexical and syntax fixture, is lexed by
//! `ns-syntax` through `ns-next-analyzer dump-tokens`, the documents
//! written into
//! `target/formal-model/dump-tokens.jsonl`, and the formal model's
//! compiled `lexer-differential` compares each with what the proved lexer
//! reads of the same file. Any disagreement fails the gate; the runner's
//! last line, the counts compared, is printed.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The directories whose sources are compared, relative to the
/// repository's root: every module the repository runs, parses or
/// ships, and the formal model's lexical and syntax fixtures.
pub const SOURCE_DIRECTORIES: [&str; 6] = [
    "corpus",
    "goldens",
    "crates/ns-runtime/core-library",
    "benchmarks",
    // Near ties and refused texts, which no source above has: the
    // refusal comparison runs at every gate.
    "formal-model/fixtures/lexical",
    // The grammar's fixtures, so that every text a differential run
    // reads is compared token by token too: each module in the dialect
    // its language id decides, and each code body, which carries no
    // id, as Newspeak3 -- a NewspeakNext code body's own tokens are held
    // to the model only by the grammar's run, which reads it in its
    // dialect.
    "formal-model/fixtures/syntax",
];

/// The dump, relative to the repository's root.
pub const DUMP: &str = "target/formal-model/dump-tokens.jsonl";

/// How many characters the file names one `dump-tokens` takes may
/// span: well inside Windows' 32,767 characters of a command line, the
/// analyzer's own path beside them.
const NAME_CHARACTERS_PER_DUMP: usize = 28_000;

/// The `.ns` files under `directory`, recursively.
pub fn collect(directory: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("read {}: {error}", directory.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("read {}: {error}", directory.display()))?
            .path();
        if path.is_dir() {
            collect(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "ns") {
            found.push(path);
        }
    }
    Ok(())
}

/// Every compared file, relative to `root`, with `/` between its
/// components and sorted, so that the dump and the runner's lines read
/// alike on every platform and run.
pub fn sources(root: &Path) -> Result<Vec<String>, String> {
    names_under(root, &SOURCE_DIRECTORIES)
}

/// The `.ns` files under each of `directories`, relative to `root`, with
/// `/` between their components and sorted.
pub fn names_under(root: &Path, directories: &[&str]) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for directory in directories {
        collect(&root.join(directory), &mut found)?;
    }
    let mut names: Vec<String> = found.iter().map(|path| relative_name(root, path)).collect();
    names.sort();
    Ok(names)
}

/// `path` relative to `root`, with `/` between its components.
pub fn relative_name(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// A command's failure, with its status and its standard error.
fn failure(what: &str, output: &std::process::Output) -> String {
    format!(
        "{what} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

/// The analyzer built, every source dumped, the runner built and run,
/// in the repository's root so that the dump's relative names resolve.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let names = sources(root)?;
    compare(root, formal_model, &names, DUMP, None)
}

/// `command`'s output, the command killed and refused once it has run for
/// `limit`: a run that takes longer is answered as an error naming
/// `what`, rather than holding the gate for as long as it takes.
pub fn output_within(command: &mut Command, limit: Duration, what: &str) -> Result<Output, String> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("start {what}: {error}"))?;
    // Both streams are read while the child runs, so that a full pipe
    // never stops it before its end.
    let mut stdout = child.stdout.take().expect("a piped standard output");
    let mut stderr = child.stderr.take().expect("a piped standard error");
    let read_stdout = std::thread::spawn(move || {
        let mut read = Vec::new();
        std::io::Read::read_to_end(&mut stdout, &mut read).map(|_| read)
    });
    let read_stderr = std::thread::spawn(move || {
        let mut read = Vec::new();
        std::io::Read::read_to_end(&mut stderr, &mut read).map(|_| read)
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("wait for {what}: {error}"))?
        {
            break status;
        }
        if started.elapsed() >= limit {
            // The child is killed and reaped before the error is answered,
            // so that no process outlives the gate; the readers end with it.
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{what} did not finish within {} s",
                limit.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let collect = |reader: std::thread::JoinHandle<std::io::Result<Vec<u8>>>| {
        reader
            .join()
            .expect("a reader does not panic")
            .map_err(|error| format!("read the output of {what}: {error}"))
    };
    Ok(Output {
        status,
        stdout: collect(read_stdout)?,
        stderr: collect(read_stderr)?,
    })
}

/// The analyzer built, each of `names` dumped into `dump`, both relative
/// to `root`, and the runner built and run over the dump, in the
/// repository's root so that the dump's relative names resolve, each
/// dump's process and the runner refused once it has run for `limit`
/// where one is given; the runner's lines are printed.
pub fn compare(
    root: &Path,
    formal_model: &Path,
    names: &[String],
    dump: &str,
    limit: Option<Duration>,
) -> Result<(), String> {
    let analyzer = build_analyzer(root)?;
    let mut buffered = create_dump(root, dump)?;
    dump_in_parallel(
        &analyzer,
        root,
        &["dump-tokens"],
        names,
        limit,
        &mut buffered,
    )?;
    finish_dump(root, dump, buffered)?;
    run_model(root, formal_model, "lexer-differential", dump, limit)
}

/// `ns-next-analyzer` built, and its path.
pub fn build_analyzer(root: &Path) -> Result<PathBuf, String> {
    let built = Command::new("cargo")
        .args([
            "build",
            "-q",
            "-p",
            "ns-analyzer",
            "--bin",
            "ns-next-analyzer",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("start cargo build: {error}"))?;
    if !built.status.success() {
        return Err(failure("cargo build -p ns-analyzer", &built));
    }
    Ok(root
        .join("target")
        .join("debug")
        .join(format!("ns-next-analyzer{}", std::env::consts::EXE_SUFFIX)))
}

/// The dump `dump`, relative to `root`, created afresh with its
/// directory, buffered.
pub fn create_dump(root: &Path, dump: &str) -> Result<std::io::BufWriter<std::fs::File>, String> {
    let path = root.join(dump);
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("create {}: {error}", directory.display()))?;
    }
    let file = std::fs::File::create(&path)
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    Ok(std::io::BufWriter::new(file))
}

/// The dump `dump` written out.
pub fn finish_dump(
    root: &Path,
    dump: &str,
    mut buffered: std::io::BufWriter<std::fs::File>,
) -> Result<(), String> {
    std::io::Write::flush(&mut buffered)
        .map_err(|error| format!("write {}: {error}", root.join(dump).display()))
}

/// The formal model's executable `runner` built and run over `dump` in
/// the repository's root, so that the dump's relative names resolve,
/// refused once it has run for `limit` where one is given; its lines are
/// printed.
pub fn run_model(
    root: &Path,
    formal_model: &Path,
    runner: &str,
    dump: &str,
    limit: Option<Duration>,
) -> Result<(), String> {
    let lake = Command::new("lake")
        .args(["build", runner])
        .current_dir(formal_model)
        .output()
        .map_err(|error| format!("start lake build: {error}"))?;
    if !lake.status.success() {
        return Err(failure(&format!("lake build {runner}"), &lake));
    }
    // Run directly rather than through `lake exe`, which needs the formal
    // model's directory for its toolchain, so that the dump's names
    // resolve against the root.
    let executable = formal_model
        .join(".lake")
        .join("build")
        .join("bin")
        .join(format!("{runner}{}", std::env::consts::EXE_SUFFIX));
    let mut command = Command::new(&executable);
    command.arg(dump).current_dir(root);
    let output = match limit {
        Some(limit) => output_within(&mut command, limit, runner)?,
        None => command
            .output()
            .map_err(|error| format!("start {}: {error}", executable.display()))?,
    };
    let printed = String::from_utf8_lossy(&output.stdout);
    print!("{printed}");
    if !output.status.success() {
        return Err(failure(runner, &output));
    }
    Ok(())
}

/// `names` dumped by `ns-next-analyzer` with `arguments` before them
/// into `file`, in their order, cut into chunks short enough for a
/// command line and shared among processes (`dump_chunks_in_parallel`),
/// each process refused once it has run for `limit` where one is given,
/// so that a parser or a lexer of `ns-syntax`'s that takes time quadratic
/// in a long input fails the gate as the model's would.
pub fn dump_in_parallel(
    analyzer: &Path,
    root: &Path,
    arguments: &[&str],
    names: &[String],
    limit: Option<Duration>,
    file: &mut impl std::io::Write,
) -> Result<(), String> {
    let chunks = chunks_by_length(names, NAME_CHARACTERS_PER_DUMP);
    dump_chunks_in_parallel(analyzer, root, arguments, &chunks, limit, file)
}

/// Every chunk's output of `ns-next-analyzer` with `arguments` before
/// its names -- `dump-tokens`, or `dump-syntax` and its options --
/// written into `file` in the chunks' order, the chunks shared among as
/// many processes at a time as the machine has threads: the generated
/// texts run to more than a thousand chunks. A chunk is written as soon
/// as every chunk before it is, and a thread starts no chunk further than
/// `DUMP_WINDOW` chunks per thread ahead of the writing, so that what
/// waits in memory stays a few chunks' output rather than the whole dump.
/// The first failure is answered, and no chunk is started after it.
fn dump_chunks_in_parallel(
    analyzer: &Path,
    root: &Path,
    arguments: &[&str],
    chunks: &[&[String]],
    limit: Option<Duration>,
    file: &mut impl std::io::Write,
) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex, mpsc};

    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let window = threads * DUMP_WINDOW;
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let written = Mutex::new(0_usize);
    let advanced = Condvar::new();
    let (sender, receiver) = mpsc::channel::<(usize, Result<Vec<u8>, String>)>();
    std::thread::scope(|scope| {
        for _ in 0..threads.min(chunks.len()) {
            let sender = sender.clone();
            let (next, failed, written, advanced) = (&next, &failed, &written, &advanced);
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(chunk) = chunks.get(index) else {
                        break;
                    };
                    let mut done = written.lock().expect("no dump panics");
                    while index >= *done + window && !failed.load(Ordering::Relaxed) {
                        done = advanced.wait(done).expect("no dump panics");
                    }
                    drop(done);
                    if failed.load(Ordering::Relaxed) {
                        break;
                    }
                    let what = format!("ns-next-analyzer {}", arguments.join(" "));
                    let mut command = Command::new(analyzer);
                    command.args(arguments).args(*chunk).current_dir(root);
                    let output = match limit {
                        Some(limit) => output_within(&mut command, limit, &what),
                        None => command
                            .output()
                            .map_err(|error| format!("start {}: {error}", analyzer.display())),
                    };
                    let outcome = output.and_then(|output| {
                        if output.status.success() {
                            Ok(output.stdout)
                        } else {
                            Err(failure(&what, &output))
                        }
                    });
                    if sender.send((index, outcome)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut pending = std::collections::BTreeMap::new();
        let mut first_failure = None;
        let mut position = 0;
        for (index, outcome) in receiver {
            pending.insert(index, outcome);
            while let Some(outcome) = pending.remove(&position) {
                if first_failure.is_none() {
                    let result = outcome.and_then(|output| {
                        file.write_all(&output)
                            .map_err(|error| format!("write the dump: {error}"))
                    });
                    if let Err(error) = result {
                        first_failure = Some(error);
                        failed.store(true, Ordering::Relaxed);
                    }
                }
                position += 1;
                *written.lock().expect("no dump panics") = position;
                advanced.notify_all();
            }
            if first_failure.is_some() {
                // Wake every thread waiting on the window, which then stops.
                advanced.notify_all();
            }
        }
        match first_failure {
            Some(error) => Err(error),
            None if position == chunks.len() => Ok(()),
            None => Err(format!("{} of {} chunks dumped", position, chunks.len())),
        }
    })
}

/// How many chunks per thread may be dumped ahead of the one the dump's
/// file waits for.
const DUMP_WINDOW: usize = 4;

/// `names` cut into runs whose names, a separator each, span at most
/// `characters` characters -- a name longer than that a run of its own.
fn chunks_by_length(names: &[String], characters: usize) -> Vec<&[String]> {
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut length = 0;
    for (index, name) in names.iter().enumerate() {
        if index > start && length + name.len() + 1 > characters {
            chunks.push(&names[start..index]);
            start = index;
            length = 0;
        }
        length += name.len() + 1;
    }
    if start < names.len() {
        chunks.push(&names[start..]);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every directory compared holds sources, and the names are relative,
    /// `/`-separated and sorted, so that a moved directory cannot leave
    /// the run comparing nothing.
    #[test]
    fn the_sources_are_found_under_every_directory() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the repository's root");
        let names = sources(root).expect("the sources");
        for directory in SOURCE_DIRECTORIES {
            assert!(
                names
                    .iter()
                    .any(|name| name.starts_with(&format!("{directory}/"))),
                "{directory}"
            );
        }
        assert!(names.iter().all(|name| !name.contains('\\')));
        assert!(names.is_sorted());
    }

    /// Every name lands in exactly one run, in order, and no run spans
    /// more than its characters but one whose single name does.
    #[test]
    fn the_names_are_cut_into_runs_short_enough_for_a_command_line() {
        let names: Vec<String> = ["ab", "cde", "f", "ghijklmnop", "q"]
            .iter()
            .map(|name| name.to_string())
            .collect();
        let chunks = chunks_by_length(&names, 7);
        assert_eq!(
            chunks,
            [&names[0..2], &names[2..3], &names[3..4], &names[4..5]]
        );
        assert!(chunks_by_length(&[], 7).is_empty());
    }

    /// The fixtures' index names every fixture, once and in order, and
    /// nothing else, so that a fixture added without saying what it pins,
    /// or a line left for one removed, fails here.
    #[test]
    fn the_fixtures_index_names_every_fixture() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the repository's root");
        let directory = root.join("formal-model/fixtures/lexical");
        let mut files: Vec<String> = std::fs::read_dir(&directory)
            .expect("the fixtures")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| name.ends_with(".ns"))
            .collect();
        files.sort();
        let index = std::fs::read_to_string(directory.join("README.md")).expect("the index");
        let listed: Vec<String> = index
            .lines()
            .filter_map(|line| line.strip_prefix("- `"))
            .map(|rest| rest.split('`').next().expect("a name").to_string())
            .collect();
        assert!(!files.is_empty());
        assert_eq!(listed, files);
    }
}
