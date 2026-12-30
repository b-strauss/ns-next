//! The group `generated`: the checks of `ns-runtime` that run generated
//! programs (`crates/ns-runtime/tests/support/generated_programs.rs`), over
//! many fresh ones rather than the few seeds the suite holds. Each check runs
//! every program by the interpreter alone and in both tiers' machine code,
//! under both lowerings, and compares. The seed is printed before anything
//! runs, and a program that fails is printed with the command that repeats
//! it alone and written into `target/generated-programs/`.
//!
//! The stress modes a program runs under are the checks' own draw, so that
//! none is set from outside. `generated-release` is the same over the build
//! without debug assertions, in which a program goes through code a debug
//! build does not have.

use std::path::Path;
use std::time::Duration;

use crate::{INTERNAL_FAILURES_PANIC, Step, archive, stress};

/// How many programs each check runs.
const COUNT_VARIABLE: &str = "NS_NEXT_GENERATED_PROGRAMS";

/// The first program's seed.
const SEED_VARIABLE: &str = "NS_NEXT_GENERATED_SEED";

/// What a program is made without, which a repeated failure sets.
const LEFT_OUT_VARIABLE: &str = "NS_NEXT_GENERATED_LEFT_OUT";

/// How many programs a call runs that names no number.
const DEFAULT_COUNT: u64 = 300;

/// Where the checks write what failed, below the repository's root.
const DIRECTORY: &str = "target/generated-programs";

/// The checks, by the prefix of their names.
const CHECKS: &str = "package(ns-runtime) and test(/(^|::)a_generated_program_/)";

/// The label of the group's one step.
pub(crate) const LABEL: &str = "generated programs";

/// Which build's programs a call runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Build {
    Debug,
    /// The profile `release-checks`, without debug assertions.
    Release,
}

impl Build {
    pub(crate) fn group(self) -> &'static str {
        match self {
            Build::Debug => "generated",
            Build::Release => "generated-release",
        }
    }
}

/// The programs of one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Programs {
    count: u64,
    first: u64,
}

impl Programs {
    /// What the variables' values name, the empty text as none, which a
    /// workflow's form hands on, or else the default number from a seed
    /// `fresh` answers, kept short enough to be typed.
    fn chosen(
        count: Option<&str>,
        seed: Option<&str>,
        fresh: impl FnOnce() -> u64,
    ) -> Result<Programs, String> {
        let named = |name: &str, text: Option<&str>| {
            text.filter(|text| !text.is_empty())
                .map(|text| {
                    stress::seed_named(text)
                        .map_err(|_| format!("{name}: `{text}` is no whole number"))
                })
                .transpose()
        };
        let count = named(COUNT_VARIABLE, count)?.unwrap_or(DEFAULT_COUNT);
        if count == 0 {
            return Err(format!("{COUNT_VARIABLE}: no program checks nothing"));
        }
        let first = named(SEED_VARIABLE, seed)?.unwrap_or_else(|| fresh() % 1_000_000_000);
        Ok(Programs { count, first })
    }

    /// The line that repeats the call.
    fn repeated(self, build: Build) -> String {
        format!(
            "{COUNT_VARIABLE}={} {SEED_VARIABLE}={} cargo xtask gates {}",
            self.count,
            self.first,
            build.group()
        )
    }
}

/// The checks over `programs`, one after another, each on every processor and
/// all past a failure, their output shown as it comes: the tables of what
/// the programs ran are read whether or not one failed.
fn step(build: Build, programs: Programs) -> Step {
    let mut arguments = vec!["nextest", "run", "--workspace"];
    if build == Build::Release {
        arguments.extend(["--cargo-profile", "release-checks"]);
    }
    arguments.extend(["-E", CHECKS, "--no-fail-fast", "--no-capture"]);
    let mut step = Step::cargo(LABEL, &arguments)
        .with_environment(COUNT_VARIABLE, &programs.count.to_string())
        .with_environment(SEED_VARIABLE, &programs.first.to_string())
        .with_environment(LEFT_OUT_VARIABLE, "");
    if build == Build::Release {
        step = step.with_environment(INTERNAL_FAILURES_PANIC, "1");
    }
    step
}

/// Runs the group over `root`, from the archive extracted there where there
/// is one.
pub(crate) fn run(
    root: &Path,
    build: Build,
    from_an_archive: bool,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let set = |name: &str| std::env::var(name).ok();
    let programs = Programs::chosen(
        set(COUNT_VARIABLE).as_deref(),
        set(SEED_VARIABLE).as_deref(),
        stress::fresh_seed,
    )?;
    let mut step = step(build, programs);
    if from_an_archive {
        step = archive::from_archive(&step, root)?;
    }
    let repeated = programs.repeated(build);
    println!(
        "\n==> {LABEL}: {} from the seed {}\n  repeat: {repeated}",
        programs.count, programs.first
    );
    stress::append_to("GITHUB_STEP_SUMMARY", &format!("- {LABEL}: `{repeated}`\n"))?;
    let directory = root.join(DIRECTORY);
    // What an earlier call left would be read as this one's.
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
    }
    let outcome = stress::run_cleared(&step, root, times);
    let died = died(&directory)?;
    if !died.is_empty() {
        println!(
            "\nthe process ended while these ran, one of which ended it:\n{}",
            died.join("\n")
        );
    }
    outcome.map_err(|failure| format!("{failure}; each program that failed is in {DIRECTORY}"))
}

/// The commands that repeat the programs a process died in: each program's file
/// `running-…` is taken away when it ends.
fn died(directory: &Path) -> Result<Vec<String>, String> {
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let refused = |error: std::io::Error| format!("{}: {error}", directory.display());
    let mut lines = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(refused)? {
        let entry = entry.map_err(refused)?;
        if entry.file_name().to_string_lossy().starts_with("running-") {
            let line = std::fs::read_to_string(entry.path()).map_err(refused)?;
            lines.push(format!("  repeat: {line}"));
        }
    }
    lines.sort();
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_runs_what_its_variables_name_and_else_fresh_programs() {
        let fresh = || 7_000_000_005;
        let chosen = |count, seed| Programs::chosen(count, seed, fresh);
        let programs = |count, first| Ok(Programs { count, first });
        assert_eq!(chosen(None, None), programs(DEFAULT_COUNT, 5));
        assert_eq!(chosen(Some(""), Some("")), programs(DEFAULT_COUNT, 5));
        assert_eq!(chosen(Some("20"), Some("3")), programs(20, 3));
        assert!(chosen(Some("0"), None).is_err());
        assert!(chosen(Some("many"), None).is_err());
        assert!(chosen(None, Some("-1")).is_err());
    }

    #[test]
    fn the_line_a_call_prints_repeats_it() {
        let programs = Programs {
            count: 20,
            first: 3,
        };
        assert_eq!(
            programs.repeated(Build::Release),
            "NS_NEXT_GENERATED_PROGRAMS=20 NS_NEXT_GENERATED_SEED=3 cargo xtask gates generated-release"
        );
    }

    /// The variables and the checks' prefix are spelled in `ns-runtime`'s
    /// tests too, and a step that finds no test would say so only when it runs.
    #[test]
    fn the_checks_read_these_variables_and_have_this_prefix() {
        let tests = crate::repository_root().join("crates/ns-runtime");
        let text = |path: &str| crate::checkout::text(tests.join(path));
        let runs = text("tests/support/generated_runs.rs");
        for name in [COUNT_VARIABLE, SEED_VARIABLE, LEFT_OUT_VARIABLE] {
            assert!(runs.contains(&format!("\"{name}\"")), "{name}");
        }
        assert!(runs.contains(&format!("\"{DIRECTORY}\"")));
        for path in ["tests/generated_programs.rs", "src/jit/opening_tests.rs"] {
            assert!(text(path).contains("fn a_generated_program_"), "{path}");
        }
    }

    #[test]
    fn a_program_whose_process_died_is_named() {
        let directory = tempfile_directory();
        std::fs::write(directory.join("running-check-3-1"), "again 3").expect("written");
        std::fs::write(directory.join("check-4.txt"), "seed 4").expect("written");
        assert_eq!(died(&directory), Ok(vec!["  repeat: again 3".to_string()]));
        std::fs::remove_dir_all(&directory).expect("removed");
        assert_eq!(died(&directory), Ok(Vec::new()));
    }

    fn tempfile_directory() -> std::path::PathBuf {
        let directory =
            std::env::temp_dir().join(format!("ns-next-runtime-programs-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("created");
        directory
    }
}
