//! The suites run from a nextest archive, so that a CI run builds the
//! workspace's tests once and every job that runs them -- a stress mode
//! each, the image round trips, the cache contention, the benchmark
//! programs -- only extracts them: `cargo xtask archive <file>` writes
//! the shipped code, then the archive; `cargo xtask gates <group>...
//! --archive <file>` extracts it over the checkout's `target/` and runs
//! each nextest step from it and each `run-corpus` step through its
//! `ns-next`. A CI job extracts it once however many of its calls run
//! steps; anywhere else every call extracts it. A step that would build
//! anything else -- another cargo command, the plugin's Gradle build, a
//! Docker group -- is refused, since what it built would not be what the
//! archive holds. The extraction lands where cargo built the archive's
//! files, since a test names what it starts and writes by the paths cargo
//! gave it then (`CARGO_BIN_EXE_ns-next`, `CARGO_TARGET_TMPDIR`): the
//! archive is meant for a CI job's fresh checkout, the path the same as the
//! one it was built in, and in a developer's checkout it overwrites the
//! build's own files with what they already are.

use std::path::{Path, PathBuf};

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

/// The archived `ns-next`, which a `run-corpus` step runs.
pub(crate) fn ns_next(root: &Path) -> PathBuf {
    target_directory(root)
        .join("debug")
        .join(format!("ns-next{}", std::env::consts::EXE_SUFFIX))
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

/// `step` run from the extracted archive: a `cargo nextest run` takes the
/// archive's metadata instead of building, and `cargo run -p ns-cli --`
/// becomes the archived `ns-next`. Every other cargo step, and a nextest
/// run in another cargo profile, is refused.
pub(crate) fn from_archive(step: &Step, root: &Path) -> Result<Step, String> {
    let refusal = || {
        format!(
            "`{}` builds, and a gate run from an archive builds nothing",
            step.label
        )
    };
    match step.program {
        Program::Cargo => {}
        Program::ArchivedNsNext => return Ok(step.clone()),
        // The plugin's Gradle build runs Cargo, a Docker group builds in
        // its container, and Lake builds the formal model.
        Program::Gradle | Program::Docker | Program::Lake => return Err(refusal()),
    }
    let arguments: Vec<&str> = step.arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["nextest", "run", rest @ ..] => {
            if rest.contains(&"--cargo-profile") {
                return Err(refusal());
            }
            let metadata = target_directory(root).join("nextest");
            let mut converted: Vec<String> = vec![
                "nextest".to_string(),
                "run".to_string(),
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
        ["run", "-p", "ns-cli", "--", rest @ ..] => Ok(Step {
            program: Program::ArchivedNsNext,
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

    /// `run-corpus` runs the archived `ns-next`, its variables kept.
    #[test]
    fn a_corpus_run_takes_the_archived_binary() {
        let step = Step::cargo(
            "run-corpus under MOVES",
            &["run", "-p", "ns-cli", "--", "run-corpus", "corpus/modules"],
        )
        .with_environment("NS_NEXT_STRESS_MOVES", "1");
        let converted = from_archive(&step, Path::new("checkout")).expect("a corpus run");
        assert_eq!(converted.program, Program::ArchivedNsNext);
        assert_eq!(converted.arguments, ["run-corpus", "corpus/modules"]);
        assert_eq!(converted.environment, step.environment);
    }

    /// What would build is refused: a lint, and a suite in another profile.
    #[test]
    fn a_step_that_builds_is_refused() {
        let root = Path::new("checkout");
        let lint = Step::cargo("lint", &["clippy", "--workspace"]);
        assert!(from_archive(&lint, root).is_err());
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
        let plugin = Step::gradle("plugin", &["check"]);
        assert!(from_archive(&plugin, root).is_err());
    }

    /// Within a CI job an archive extracted once is not extracted again by
    /// the next step's call; another archive, the same one written anew or
    /// another job's call is; outside a CI job every call extracts.
    #[test]
    fn an_archive_is_extracted_once_within_a_job_only() {
        let root = std::env::temp_dir().join(format!("xtask-archive-{}", std::process::id()));
        std::fs::create_dir_all(root.join("target").join("nextest")).expect("a scratch directory");
        let file = root.join("suite.tar.zst");
        std::fs::write(&file, b"one").expect("an archive");
        assert_eq!(extracted(&root), None);
        assert_eq!(identity(&file, None).expect("no identity"), None);
        let first = identity(&file, Some("run/1/stress"))
            .expect("an identity")
            .expect("one inside a job");
        mark_extracted(&root, &first).expect("the marker");
        assert_eq!(extracted(&root).as_deref(), Some(first.as_str()));
        let other_job = identity(&file, Some("run/1/images")).expect("an identity");
        assert_ne!(other_job.as_deref(), Some(first.as_str()));
        std::fs::write(&file, b"another").expect("a new archive");
        let rewritten = identity(&file, Some("run/1/stress")).expect("an identity");
        assert_ne!(rewritten.as_deref(), Some(first.as_str()));
        std::fs::remove_dir_all(&root).expect("the scratch directory removed");
    }
}
