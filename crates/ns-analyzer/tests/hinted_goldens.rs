//! Every golden with every hint applied answers exactly what its `.toml`
//! records, under both lowerings: the hints' fixes change no program's
//! behaviour (`docs/design/editor-support.md`, "Hints"). The goldens
//! themselves stay as they are written; the rewritten program runs from a
//! scratch copy. Every golden's sources also reach a fixed point: the
//! result parses and a second pass changes nothing.
//!
//! The hints are the analyzer's, so the oracle lives here, while the
//! programs run on `ns-next`, `ns-cli`'s binary. `ns-cli` never depends on
//! `ns-analyzer` -- the runtime's binary must not carry the editor's code --
//! and cargo hands a test only its own package's binaries, so this one
//! builds `ns-next` itself, once per test process, when the first trial
//! that runs a program needs it. It runs only in its own nextest profile,
//! for every commit that touches `crates/ns-analyzer`, its trials over the
//! benchmark programs only in the profile `benchmarks-verify`:
//!
//!     cargo nextest run -p ns-analyzer --profile hints

use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use libtest_mimic::{Arguments, Failed, Trial};

// The golden helpers are `ns-cli`'s, shared rather than copied.
#[path = "../../ns-cli/tests/common/mod.rs"]
mod common;

const LOWERINGS: [&str; 2] = ["optimized", "reference"];

/// The repository root, two levels above this crate, with no `..` left in
/// it, so that a source's place in the repository is a plain prefix strip.
fn repository_root() -> PathBuf {
    normalized(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

/// `path` with every `.` and `..` resolved lexically. The goldens' paths and
/// the files a project names both carry `..`, and two spellings of one file
/// must compare equal for the copy to keep every relative path resolving.
fn normalized(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

/// The `.ns` files of a program: the file itself, or for a project every
/// file its `newspeak.json` names (`main` and `modules`) together with every
/// one inside its directory, since a project may name sources outside its
/// own directory. Refused: an empty set, which would check nothing, and a
/// source outside the repository, which the scratch copy cannot lay out.
fn sources_of(program: &Path) -> Result<Vec<PathBuf>, String> {
    let program = normalized(program);
    let mut files = Vec::new();
    if program.is_dir() {
        ns_tooling::source::collect_ns_files(&program, &mut files);
        let project = program.join(common::PROJECT_FILE);
        let text = std::fs::read_to_string(&project)
            .map_err(|error| format!("read {}: {error}", project.display()))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| format!("parse {}: {error}", project.display()))?;
        let main = value.get("main").into_iter();
        let modules = value
            .get("modules")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten();
        for named in main.chain(modules) {
            // A `modules` entry is a path or `{ "path", "as" }`.
            let name = named
                .as_str()
                .or_else(|| named.get("path").and_then(serde_json::Value::as_str))
                .ok_or_else(|| format!("{}: a source is not a string", project.display()))?;
            files.push(program.join(name));
        }
    } else {
        files.push(program.clone());
    }
    let mut files: Vec<PathBuf> = files.iter().map(|file| normalized(file)).collect();
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Err(format!("{} has no source to check", program.display()));
    }
    let root = repository_root();
    if let Some(outside) = files.iter().find(|file| !file.starts_with(&root)) {
        return Err(format!(
            "{} names {}, which is outside the repository {}",
            program.display(),
            outside.display(),
            root.display()
        ));
    }
    Ok(files)
}

/// Builds `ns-next` in the profile this test was built in and answers
/// the path cargo reports for it, so that a target, a profile or a target
/// directory of the caller's choosing never leaves a stale binary in its
/// place. A failed build fails loudly with cargo's output.
///
/// It builds into a target directory of its own: a build of `ns-cli` alone
/// resolves features otherwise than the workspace's test build does, so
/// building into the shared one relinks the `ns-next` that `ns-cli`'s own
/// tests may be running at that moment, which Windows refuses.
fn built_ns_next() -> PathBuf {
    let target_directory = common::repository_root().join("target/hinted-goldens");
    let mut build = Command::new(env!("CARGO"));
    build
        .args([
            "build",
            "-p",
            "ns-cli",
            "--bin",
            "ns-next",
            "--message-format=json-render-diagnostics",
            "--target-dir",
        ])
        .arg(&target_directory);
    if !cfg!(debug_assertions) {
        build.arg("--release");
    }
    let output = build.output().expect("run cargo to build ns-next");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "building ns-next failed:\n{stderr}"
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|message| {
            message["reason"] == "compiler-artifact"
                && message["target"]["name"] == "ns-next"
                && message["target"]["kind"][0] == "bin"
        })
        .and_then(|message| message["executable"].as_str().map(PathBuf::from))
        .unwrap_or_else(|| panic!("cargo built no ns-next executable:\n{stderr}"))
}

/// The `ns-next` every program runs on, built on first use: only the trials
/// that run a program pay for the build.
fn ns_next() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(built_ns_next)
}

fn main() {
    let arguments = Arguments::from_args();
    let mut trials = Vec::new();
    // Only a run that selects every trial can count them: under a filter the
    // trials of the programs it leaves out are never built.
    let unfiltered = arguments.filter.is_none() && arguments.skip.is_empty();
    // The benchmarks too: they are the largest programs the repository
    // holds, and they are held to their recorded outcomes as goldens are --
    // the Are We Fast Yet harness once per benchmark, as `run_benchmarks`
    // runs it, so that the benchmarks run in parallel.
    //
    // A program's `.toml` is read and its hints are applied only when a trial
    // of it can be selected, so that a run by name touches one program.
    let mut programs: Vec<(String, PathBuf, Vec<Run>)> = common::golden_programs()
        .into_iter()
        .filter(|program| {
            let name = common::golden_name(program);
            selects_a_trial_of(&arguments, &name, [name.as_str()])
        })
        .map(|program| {
            let expectation = common::expectation_of(&program);
            let run = Run {
                name: common::golden_name(&program),
                arguments: expectation.arguments.clone(),
                expectation,
            };
            (run.name.clone(), program, vec![run])
        })
        .collect();
    for run in common::benchmark_runs() {
        let name = common::benchmark_name(&run.program);
        let run_of_it = Run {
            name: run.name,
            arguments: run.arguments,
            expectation: run.expectation,
        };
        match programs
            .iter_mut()
            .find(|(_, program, _)| *program == run.program)
        {
            Some((_, _, runs)) => runs.push(run_of_it),
            None => programs.push((name, run.program, vec![run_of_it])),
        }
    }
    for (name, program, runs) in programs {
        if !selects_a_trial_of(&arguments, &name, runs.iter().map(|run| run.name.as_str())) {
            continue;
        }
        let sources = match sources_of(&program) {
            Ok(sources) => sources,
            Err(problem) => {
                trials.push(Trial::test(format!("fixed_point::{name}"), move || {
                    Err(problem.into())
                }));
                continue;
            }
        };
        let changed = sources.iter().any(|source| {
            let text = std::fs::read_to_string(source).expect("a readable source");
            ns_analyzer::hints::apply_all(&text) != text
        });
        let checked = sources.clone();
        trials.push(Trial::test(format!("fixed_point::{name}"), move || {
            reaches_a_fixed_point(&checked)
        }));
        if !changed {
            continue;
        }
        for run in runs {
            if run.expectation.skipped().is_some() {
                continue;
            }
            let run = std::sync::Arc::new(run);
            for lowering in LOWERINGS {
                let program = program.clone();
                let sources = sources.clone();
                let run = run.clone();
                trials.push(Trial::test(
                    format!("hinted::{lowering}::{}", run.name),
                    move || runs_alike(&program, &sources, &run, lowering),
                ));
            }
        }
    }
    // With no program the hints change, the oracle would shrink to the
    // fixed-point checks without anyone noticing.
    assert!(
        !unfiltered
            || trials
                .iter()
                .any(|trial| trial.name().starts_with("hinted::")),
        "the hints change no golden program, so no program is run hinted"
    );
    libtest_mimic::run(&arguments, trials).exit();
}

/// Whether `arguments` can select a trial of the program `name`: its
/// fixed-point trial or a hinted one of any of `run_names`.
fn selects_a_trial_of<'name>(
    arguments: &Arguments,
    name: &str,
    run_names: impl IntoIterator<Item = &'name str>,
) -> bool {
    let mut names = vec![format!("fixed_point::{name}")];
    for run_name in run_names {
        for lowering in LOWERINGS {
            names.push(format!("hinted::{lowering}::{run_name}"));
        }
    }
    common::any_selected(arguments, names.iter().map(String::as_str))
}

/// Every parsable source still parses with every hint applied, and applying
/// every hint again changes nothing.
fn reaches_a_fixed_point(sources: &[PathBuf]) -> Result<(), Failed> {
    for source in sources {
        let text = std::fs::read_to_string(source).expect("a readable source");
        if ns_syntax::parse(&text).is_err() {
            continue;
        }
        let applied = ns_analyzer::hints::apply_all(&text);
        if ns_syntax::parse(&applied).is_err() {
            return Err(format!(
                "{}: the hinted source does not parse:\n{applied}",
                source.display()
            )
            .into());
        }
        let again = ns_analyzer::hints::apply_all(&applied);
        if again != applied {
            return Err(format!(
                "{}: applying every hint a second time changes the source:\n\
                 --- after one pass\n{applied}--- after two\n{again}",
                source.display()
            )
            .into());
        }
    }
    Ok(())
}

/// Copies `program` and every source it names into a scratch directory at
/// their places relative to the repository root, so that each relative path
/// a project file holds still resolves; applies every hint to the copied
/// sources; runs the copy under `lowering`; and compares with the recorded
/// outcome.
fn runs_alike(
    program: &Path,
    sources: &[PathBuf],
    run: &Run,
    lowering: &str,
) -> Result<(), Failed> {
    let scratch = common::ScratchDirectory::new("hinted");
    let root = repository_root();
    let in_scratch = |path: &Path| -> PathBuf {
        let relative = path
            .strip_prefix(&root)
            .expect("sources_of refuses a path outside the repository");
        scratch.path().join(relative)
    };
    let program = normalized(program);
    let copy = in_scratch(&program);
    if program.is_dir() {
        copy_directory(&program, &copy);
    }
    for source in sources {
        let copied = in_scratch(source);
        if !copied.exists() {
            std::fs::create_dir_all(copied.parent().expect("a source has a directory"))
                .expect("create the source's directory");
            std::fs::copy(source, &copied).expect("copy a source");
        }
        let text = std::fs::read_to_string(&copied).expect("a readable source");
        std::fs::write(&copied, ns_analyzer::hints::apply_all(&text))
            .expect("write the hinted source");
    }
    let output = Command::new(ns_next())
        .arg("run")
        .arg(&copy)
        .arg("--lowering")
        .arg(lowering)
        .args(common::after_the_separator(&run.arguments))
        .output()
        .map_err(|error| format!("run ns-next: {error}"))?;
    common::compare(
        &output,
        &run.expectation,
        &format!("hinted, under the {lowering} lowering"),
    )
    .map_err(Failed::from)
}

/// One run of a program the oracle makes: its name, the arguments it is
/// run with and the outcome it must give.
struct Run {
    name: String,
    arguments: Vec<String>,
    expectation: common::Expectation,
}

fn copy_directory(original: &Path, copy: &Path) {
    std::fs::create_dir_all(copy).expect("create the copy");
    for entry in std::fs::read_dir(original)
        .expect("read the golden")
        .flatten()
    {
        let path = entry.path();
        let target = copy.join(entry.file_name());
        if path.is_dir() {
            copy_directory(&path, &target);
        } else {
            std::fs::copy(&path, &target).expect("copy a file");
        }
    }
}
