//! The suites run from a nextest archive, so that a CI run builds the
//! workspace's tests once a platform and every job that runs them -- the
//! commit gate's halves, a stress run each, the image round trips, the cache
//! contention, the benchmark programs -- only extracts them: `cargo xtask
//! archive <file>` writes the shipped code, then the archive, then the commit
//! it was built from beside it; `cargo xtask gates <group>... --archive
//! <file>` extracts it over the checkout's `target/` and runs each nextest
//! step from it, each `run-corpus` and `parse-corpus` step through its
//! binaries, and the plugin's tests against them. A CI job extracts it once
//! however many of its calls run steps; anywhere else every call extracts it.
//!
//! A step that runs what the archive holds builds nothing, and one that would
//! build it again -- a suite in another cargo profile, a Docker group -- is
//! refused. The commit gate's steps in `COMPILED_FOR_THEMSELVES` are the one
//! exception: they judge a compilation of their own, a lint's, a type check's
//! or a doctest's, and run nothing that is in the archive. That no step
//! replaced a binary of the archive is held at every call
//! (`unchanged_binaries`).
//!
//! The extraction lands where cargo built the archive's
//! files, since a test names what it starts and writes by the paths cargo
//! gave it then (`CARGO_BIN_EXE_ns-next`, `CARGO_TARGET_TMPDIR`): the
//! archive is meant for a CI job's fresh checkout, the path the same as the
//! one it was built in, and in a developer's checkout it overwrites the
//! build's own files with what they already are.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Program, Step};

/// The archive's target directory once extracted: the checkout's own.
fn target_directory(root: &Path) -> PathBuf {
    root.join("target")
}

/// Where the identity of the archive last extracted is kept, beside the
/// metadata the extraction wrote.
fn marker(root: &Path) -> PathBuf {
    target_directory(root)
        .join("nextest")
        .join("extracted-archive")
}

/// The CI job a call runs in, from GitHub Actions' variables, or `None`
/// outside one.
pub(crate) fn ci_job() -> Option<String> {
    let variable = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    Some(format!(
        "{}/{}/{}",
        variable("GITHUB_RUN_ID")?,
        variable("GITHUB_RUN_ATTEMPT")?,
        variable("GITHUB_JOB")?
    ))
}

/// What tells one extraction from another, or `None` where none may be
/// skipped: inside a CI job (`job`), the archive's path, length and time of
/// modification, since nothing but the job's own steps touches `target/`
/// between its calls. Outside one, anything may have rebuilt `target/`
/// since the last extraction -- the developer's cargo, a test run, the
/// plugin's Gradle build -- and no record of the archive could tell, so
/// every call extracts.
pub(crate) fn identity(file: &Path, job: Option<&str>) -> Result<Option<String>, String> {
    let Some(job) = job else {
        return Ok(None);
    };
    let metadata =
        std::fs::metadata(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    let path = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    Ok(Some(format!(
        "{job}\n{}\n{}\n{modified}",
        path.display(),
        metadata.len()
    )))
}

/// The identity of the archive last extracted over `root`'s `target/`.
pub(crate) fn extracted(root: &Path) -> Option<String> {
    std::fs::read_to_string(marker(root)).ok()
}

/// Records that the archive of `identity` is what `target/` now holds.
pub(crate) fn mark_extracted(root: &Path, identity: &str) -> Result<(), String> {
    let path = marker(root);
    std::fs::write(&path, identity).map_err(|error| format!("{}: {error}", path.display()))
}

/// The workspace's binaries an archive holds beside the tests, which the
/// tests, the corpus steps and the plugin's tests start.
const BINARIES: [&str; 2] = ["ns-next", "ns-next-analyzer"];

/// The archived binary `name`.
pub(crate) fn binary(root: &Path, name: &str) -> PathBuf {
    target_directory(root)
        .join("debug")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// Where the state of the binaries as the archive held them is kept.
fn binaries_record(root: &Path) -> PathBuf {
    target_directory(root)
        .join("nextest")
        .join("extracted-binaries")
}

/// The length and the time of modification of each binary, which every
/// build that writes one changes.
fn state_of_binaries(root: &Path) -> Result<String, String> {
    BINARIES
        .into_iter()
        .map(|name| {
            let path = binary(root, name);
            let describe = |error| format!("{}: {error}", path.display());
            let metadata = std::fs::metadata(&path).map_err(describe)?;
            let modified = metadata.modified().map_err(describe)?;
            Ok(format!("{name} {} {modified:?}\n", metadata.len()))
        })
        .collect()
}

/// Records the binaries as the extraction left them.
pub(crate) fn record_binaries(root: &Path) -> Result<(), String> {
    let path = binaries_record(root);
    std::fs::write(&path, state_of_binaries(root)?)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Refuses where a binary is no longer the archive's, so that no test passes
/// on one that something built meanwhile.
pub(crate) fn unchanged_binaries(root: &Path) -> Result<(), String> {
    let path = binaries_record(root);
    let recorded =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if state_of_binaries(root)? == recorded {
        return Ok(());
    }
    Err(format!(
        "{} are not the archive's any more: something built them again after it was extracted",
        BINARIES.join(" or ")
    ))
}

/// Where the commit an archive was built from is written, beside it.
fn commit_file(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_os_string();
    name.push(".commit");
    PathBuf::from(name)
}

/// The commit checked out at `root`.
fn commit_of(root: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|error| format!("git rev-parse: could not start: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git rev-parse ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Writes the commit of `root` beside `archive`, built from it.
pub(crate) fn record_commit(archive: &Path, root: &Path) -> Result<(), String> {
    let path = commit_file(archive);
    std::fs::write(&path, commit_of(root)?).map_err(|error| format!("{}: {error}", path.display()))
}

/// Refuses an `archive` of another commit than the one checked out at `root`,
/// whose tests would run what this checkout did not build.
pub(crate) fn is_of_this_commit(archive: &Path, root: &Path) -> Result<(), String> {
    let path = commit_file(archive);
    let built_from =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let checked_out = commit_of(root)?;
    if built_from == checked_out {
        return Ok(());
    }
    Err(format!(
        "{} was built from {built_from}, and {checked_out} is checked out",
        archive.display()
    ))
}

/// `cargo xtask archive <file>`'s build: the workspace's tests and the
/// binaries they start, in the default profile.
pub(crate) fn archive_step(file: &Path) -> Step {
    let file = file.display().to_string();
    Step::cargo(
        "archive",
        &["nextest", "archive", "--workspace", "--archive-file", &file],
    )
}

/// The archive at `file` extracted into the checkout, its `target/` over
/// the checkout's, listing no test.
pub(crate) fn extract_step(file: &Path, root: &Path) -> Step {
    let file = file.display().to_string();
    let workspace = root.display().to_string();
    Step::cargo(
        "extract the archive",
        &[
            "nextest",
            "list",
            "--archive-file",
            &file,
            "--workspace-remap",
            &workspace,
            "--extract-to",
            &workspace,
            "--extract-overwrite",
            "-E",
            "none()",
        ],
    )
}

/// A nextest run's `arguments` with its package selection, which an
/// archive's run refuses, turned into a filter: `--workspace` dropped,
/// each `-p <package>` a `package(<package>)`, and those packages and
/// the run's own `-E`s -- nextest runs the union of several -- one
/// expression.
fn narrowed_by_filters(arguments: &[&str]) -> Result<Vec<String>, String> {
    let mut packages = Vec::new();
    let mut filters = Vec::new();
    let mut kept = Vec::new();
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        match *argument {
            "--workspace" => {}
            "-p" | "--package" | "-E" | "--filterset" => {
                let value = remaining
                    .next()
                    .ok_or_else(|| format!("`{argument}` without a value"))?;
                if matches!(*argument, "-p" | "--package") {
                    packages.push(format!("package({value})"));
                } else {
                    filters.push(format!("({value})"));
                }
            }
            other => kept.push(other.to_string()),
        }
    }
    let mut parts = Vec::new();
    if !packages.is_empty() {
        parts.push(format!("({})", packages.join(" | ")));
    }
    if !filters.is_empty() {
        parts.push(format!("({})", filters.join(" | ")));
    }
    if !parts.is_empty() {
        kept.extend(["-E".to_string(), parts.join(" and ")]);
    }
    Ok(kept)
}

/// The steps of the commit gate that a call from an archive runs as they are,
/// by their labels: what each judges is the source or a compilation the
/// archive does not hold, and none runs or writes a binary it does.
const COMPILED_FOR_THEMSELVES: [&str; 4] = ["format", "lint", "release type check", "doctests"];

/// The steps of the test guard, which a call from an archive runs as they are
/// too: they build it alone, in its own directory, against no shipped code.
pub(crate) const GUARD_STEPS: [&str; 2] = ["guard lint", "guard tests"];

/// Whether `step` compiles for itself beside the archive, and so against the
/// shipped code of its checkout.
pub(crate) fn compiles_for_itself(step: &Step) -> bool {
    step.program == Program::Cargo && COMPILED_FOR_THEMSELVES.contains(&step.label.as_str())
}

/// The variable that tells the plugin's Gradle build that `target/debug/`
/// holds the binaries its tests start, so that it runs no Cargo build.
const PLUGIN_BINARIES_VARIABLE: &str = "NS_NEXT_BINARIES_ARE_BUILT";

/// `step` run from the extracted archive: a `cargo nextest run` or
/// `cargo nextest list` takes the archive's metadata instead of building,
/// `cargo run -p ns-cli --` becomes the archived `ns-next` and `-p
/// ns-analyzer` the archived `ns-next-analyzer`, and the plugin's tests are
/// told to build none. A step of `COMPILED_FOR_THEMSELVES` or of `GUARD_STEPS` stays
/// as it is.
/// Every other cargo step, and a nextest run in another cargo profile, is
/// refused.
pub(crate) fn from_archive(step: &Step, root: &Path) -> Result<Step, String> {
    let refusal = || {
        format!(
            "`{}` builds, and a gate run from an archive builds nothing",
            step.label
        )
    };
    if compiles_for_itself(step) || GUARD_STEPS.contains(&step.label.as_str()) {
        return Ok(step.clone());
    }
    match step.program {
        Program::Cargo => {}
        Program::Archived(_) => return Ok(step.clone()),
        Program::Gradle if step.label == "plugin" => {
            return Ok(step.clone().with_environment(PLUGIN_BINARIES_VARIABLE, "1"));
        }
        // The plugin's distribution bundles a release build, a Docker group
        // builds in its container, and Lake builds the formal model.
        Program::Gradle | Program::Docker | Program::Lake => return Err(refusal()),
    }
    let arguments: Vec<&str> = step.arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["nextest", command @ ("run" | "list"), rest @ ..] => {
            if rest.contains(&"--cargo-profile") {
                return Err(refusal());
            }
            let metadata = target_directory(root).join("nextest");
            let mut converted: Vec<String> = vec![
                "nextest".to_string(),
                command.to_string(),
                "--binaries-metadata".to_string(),
                metadata
                    .join("binaries-metadata.json")
                    .display()
                    .to_string(),
                "--cargo-metadata".to_string(),
                metadata.join("cargo-metadata.json").display().to_string(),
                "--target-dir-remap".to_string(),
                target_directory(root).display().to_string(),
                "--workspace-remap".to_string(),
                root.display().to_string(),
            ];
            converted.extend(narrowed_by_filters(rest)?);
            Ok(Step {
                arguments: converted,
                ..step.clone()
            })
        }
        [
            "run",
            "-p",
            package @ ("ns-cli" | "ns-analyzer"),
            "--",
            rest @ ..,
        ] => Ok(Step {
            program: Program::Archived(if *package == "ns-cli" {
                "ns-next"
            } else {
                "ns-next-analyzer"
            }),
            arguments: rest.iter().map(|argument| argument.to_string()).collect(),
            ..step.clone()
        }),
        _ => Err(refusal()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A suite runs from the archive's metadata and never names the
    /// workspace to build, the rest of its arguments kept.
    #[test]
    fn a_nextest_run_takes_the_archives_metadata() {
        let root = Path::new("checkout");
        let step = Step::cargo(
            "image round trips",
            &["nextest", "run", "--workspace", "--profile", "images"],
        );
        let converted = from_archive(&step, root).expect("a nextest run");
        assert_eq!(converted.program, Program::Cargo);
        assert!(!converted.arguments.contains(&"--workspace".to_string()));
        assert!(
            converted
                .arguments
                .ends_with(&["--profile".to_string(), "images".to_string()])
        );
        for flag in [
            "--binaries-metadata",
            "--cargo-metadata",
            "--target-dir-remap",
            "--workspace-remap",
        ] {
            assert!(converted.arguments.contains(&flag.to_string()), "{flag}");
        }
    }

    /// A package selection becomes a filter, joined with the run's own
    /// filters into one expression, since nextest runs the union of
    /// several `-E`s.
    #[test]
    fn a_package_selection_becomes_one_filter_with_the_runs_own() {
        let narrowed = narrowed_by_filters(&[
            "-p",
            "ns-cli",
            "--profile",
            "images",
            "-E",
            "not binary(debug_metadata)",
        ])
        .expect("arguments with values");
        assert_eq!(
            narrowed,
            [
                "--profile",
                "images",
                "-E",
                "(package(ns-cli)) and ((not binary(debug_metadata)))"
            ]
        );
        assert_eq!(
            narrowed_by_filters(&["--workspace", "--profile", "stress"]).expect("no values"),
            ["--profile", "stress"]
        );
        assert!(narrowed_by_filters(&["-p"]).is_err());
    }

    /// `run-corpus` runs the archived `ns-next`, its variables kept, and
    /// `parse-corpus` the archived analyzer.
    #[test]
    fn a_corpus_run_takes_the_archived_binary() {
        let step = Step::cargo(
            "run-corpus under MOVE_OBJECTS",
            &["run", "-p", "ns-cli", "--", "run-corpus", "corpus/modules"],
        )
        .with_environment("NS_NEXT_STRESS_MOVE_OBJECTS", "1");
        let converted = from_archive(&step, Path::new("checkout")).expect("a corpus run");
        assert_eq!(converted.program, Program::Archived("ns-next"));
        assert_eq!(converted.arguments, ["run-corpus", "corpus/modules"]);
        assert_eq!(converted.environment, step.environment);
        let parse = from_archive(&crate::corpus_parse_step(), Path::new("checkout"))
            .expect("a corpus parse");
        assert_eq!(parse.program, Program::Archived("ns-next-analyzer"));
        assert_eq!(parse.arguments, ["parse-corpus", "corpus/modules"]);
    }

    /// The plugin's tests run against the archive's binaries, and its build
    /// reads the variable that says so.
    #[test]
    fn the_plugins_tests_build_no_binary() {
        let step = crate::plugin_step();
        let converted = from_archive(&step, Path::new("checkout")).expect("the plugin's tests");
        assert_eq!(converted.arguments, step.arguments);
        assert_eq!(
            converted.environment,
            [(PLUGIN_BINARIES_VARIABLE.to_string(), "1".to_string())]
        );
        let build = crate::checkout::text(
            crate::repository_root().join("editors/jetbrains/build.gradle.kts"),
        );
        assert!(build.contains(&format!(
            "providers.environmentVariable(\"{PLUGIN_BINARIES_VARIABLE}\")"
        )));
    }

    /// What would build is refused: a lint for another target, a build under
    /// a suite's name, a suite in another profile and the plugin's
    /// distribution.
    #[test]
    fn a_step_that_builds_is_refused() {
        let root = Path::new("checkout");
        let lint = Step::cargo("lint without a JIT", &["clippy", "-p", "ns-runtime"]);
        assert!(from_archive(&lint, root).is_err());
        let build = Step::cargo("suite", &["build", "--workspace"]);
        assert!(from_archive(&build, root).is_err());
        let release = Step::cargo(
            "release checks",
            &[
                "nextest",
                "run",
                "--workspace",
                "--cargo-profile",
                "release-checks",
            ],
        );
        assert!(from_archive(&release, root).is_err());
        let plugin = Step::gradle("plugin verification", &["buildPlugin"]);
        assert!(from_archive(&plugin, root).is_err());
    }

    /// The commit gate's lint, type check and doctests compile beside the
    /// archive, as they are.
    #[test]
    fn what_compiles_for_itself_runs_beside_an_archive() {
        for label in COMPILED_FOR_THEMSELVES.into_iter().chain(GUARD_STEPS) {
            let step = Step::cargo(label, &["clippy", "--workspace"]);
            assert_eq!(from_archive(&step, Path::new("checkout")), Ok(step));
        }
    }

    /// A binary written after the extraction is told from the archive's.
    #[test]
    fn a_binary_built_after_the_extraction_is_refused() {
        let scratch = crate::spec::tests::Scratch::new("archived-binaries");
        let root = &scratch.0;
        for directory in ["nextest", "debug"] {
            std::fs::create_dir_all(root.join("target").join(directory)).expect("a directory");
        }
        assert!(record_binaries(root).is_err(), "no binaries");
        for name in BINARIES {
            std::fs::write(binary(root, name), b"archived").expect("a binary");
        }
        assert!(unchanged_binaries(root).is_err(), "nothing extracted");
        record_binaries(root).expect("the binaries");
        assert_eq!(unchanged_binaries(root), Ok(()));
        std::fs::write(binary(root, "ns-next"), b"built again").expect("a binary");
        assert!(unchanged_binaries(root).is_err());
    }

    /// An archive is run from the commit it was built from alone.
    #[test]
    fn an_archive_of_another_commit_is_refused() {
        let scratch = crate::spec::tests::Scratch::new("archived-commit");
        let archive = scratch.0.join("suite.tar.zst");
        let root = crate::repository_root();
        assert!(is_of_this_commit(&archive, &root).is_err(), "no commit");
        record_commit(&archive, &root).expect("the commit");
        assert_eq!(is_of_this_commit(&archive, &root), Ok(()));
        std::fs::write(commit_file(&archive), "another").expect("a commit");
        assert!(is_of_this_commit(&archive, &root).is_err());
    }

    /// Within a CI job an archive extracted once is not extracted again by
    /// the next step's call; another archive, the same one written anew or
    /// another job's call is; outside a CI job every call extracts.
    #[test]
    fn an_archive_is_extracted_once_within_a_job_only() {
        let scratch = crate::spec::tests::Scratch::new("archive");
        let root = &scratch.0;
        std::fs::create_dir_all(root.join("target").join("nextest")).expect("a scratch directory");
        let file = root.join("suite.tar.zst");
        std::fs::write(&file, b"one").expect("an archive");
        assert_eq!(extracted(root), None);
        assert_eq!(identity(&file, None).expect("no identity"), None);
        let first = identity(&file, Some("run/1/stress"))
            .expect("an identity")
            .expect("one inside a job");
        mark_extracted(root, &first).expect("the marker");
        assert_eq!(extracted(root).as_deref(), Some(first.as_str()));
        let other_job = identity(&file, Some("run/1/images")).expect("an identity");
        assert_ne!(other_job.as_deref(), Some(first.as_str()));
        std::fs::write(&file, b"another").expect("a new archive");
        let rewritten = identity(&file, Some("run/1/stress")).expect("an identity");
        assert_ne!(rewritten.as_deref(), Some(first.as_str()));
    }
}
