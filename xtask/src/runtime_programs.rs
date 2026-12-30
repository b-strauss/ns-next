//! The group `generated`: the checks of `ns-runtime` that run generated
//! programs (`crates/ns-runtime/tests/support/generated_programs.rs`), over
//! many fresh ones rather than the few seeds the suite holds. Each check runs
//! every program by the interpreter alone and in both tiers' machine code,
//! under both lowerings, and compares. The seed is printed before anything
//! runs, and a program that fails is printed with the command that repeats
//! it alone and written into `target/generated-programs/`.
//!
//! The stress modes a program runs under are the checks' own draw, so that
//! none is set from outside. Half of the programs run in the debug build and
//! half in the one without debug assertions, in which a program goes through
//! code a debug build does not have; `generated-debug` and `generated-release`
//! are one of the two alone. A night runs more of them on each platform, whose
//! jobs [`night`] shares out (`.github/workflows/stress.yml`).

use std::path::Path;
use std::time::Duration;

use crate::{INTERNAL_FAILURES_PANIC, Step, archive, stress};

/// How many programs a call runs, each through every check of its build.
const COUNT_VARIABLE: &str = "NS_NEXT_GENERATED_PROGRAMS";

/// The first program's seed.
const SEED_VARIABLE: &str = "NS_NEXT_GENERATED_SEED";

/// What a program is made without, which a repeated failure sets.
const LEFT_OUT_VARIABLE: &str = "NS_NEXT_GENERATED_LEFT_OUT";

/// How many programs a build runs in a call that names no number: as many as
/// both builds end within a quarter of an hour on the development machine,
/// what they build after a change of the runtime included (decided with the
/// user on 2026-12-30; `docs/design/README.md`, "Generated programs").
const DEFAULT_COUNT: u64 = 2_000;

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
            Build::Debug => "generated-debug",
            Build::Release => "generated-release",
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Build::Debug => "in the debug build",
            Build::Release => "without debug assertions",
        }
    }
}

/// The builds of the group `generated`.
pub(crate) const BOTH: &[Build] = &[Build::Debug, Build::Release];

/// The programs of one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Programs {
    count: u64,
    first: u64,
}

impl Programs {
    /// What the variables' values name, the empty text as none, which a
    /// workflow's form hands on, or else the default number from a seed
    /// `fresh` answers.
    fn chosen(
        default: u64,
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
        let count = named(COUNT_VARIABLE, count)?.unwrap_or(default);
        if count == 0 {
            return Err(format!("{COUNT_VARIABLE}: no program checks nothing"));
        }
        let first = named(SEED_VARIABLE, seed)?.unwrap_or_else(|| typeable(fresh()));
        Ok(Programs { count, first })
    }

    /// These shared among `builds`, a range of seeds each, the first the larger
    /// one, and none for a build that is left without a program.
    fn shared(self, builds: &[Build]) -> Vec<(Build, Programs)> {
        let mut rest = self;
        let mut shares = Vec::new();
        for (index, build) in builds.iter().enumerate() {
            let left = u64::try_from(builds.len() - index).expect("a few builds");
            let share = rest.taken(rest.count.div_ceil(left));
            if share.count > 0 {
                shares.push((*build, share));
            }
        }
        shares
    }

    /// The first `count` of these, which keeps the others.
    fn taken(&mut self, count: u64) -> Programs {
        let taken = Programs {
            count: count.min(self.count),
            first: self.first,
        };
        self.count -= taken.count;
        self.first = self.first.wrapping_add(taken.count);
        taken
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

/// `seed` short enough to be typed.
fn typeable(seed: u64) -> u64 {
    seed % 1_000_000_000
}

/// The checks over `programs`, one after another, each on every processor and
/// all past a failure, their output shown as it comes: the tables of what
/// the programs ran are read whether or not one failed.
fn step(build: Build, programs: Programs) -> Step {
    // An archive holds the workspace's debug build; the other is built here,
    // the checks' package alone.
    let mut arguments = vec!["nextest", "run"];
    match build {
        Build::Debug => arguments.push("--workspace"),
        Build::Release => {
            arguments.extend([
                "--package",
                "ns-runtime",
                "--cargo-profile",
                "release-checks",
            ]);
        }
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

/// Runs the checks of `builds` over `root`, one build after the other and both
/// past a failure, from the archive extracted there where there is one.
pub(crate) fn run(
    root: &Path,
    builds: &[Build],
    from_an_archive: bool,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let set = |name: &str| std::env::var(name).ok();
    let builds_count = u64::try_from(builds.len()).expect("a few builds");
    let programs = Programs::chosen(
        DEFAULT_COUNT * builds_count,
        set(COUNT_VARIABLE).as_deref(),
        set(SEED_VARIABLE).as_deref(),
        stress::fresh_seed,
    )?;
    // A build no archive holds is refused before any program runs.
    let mut calls = Vec::new();
    for (build, programs) in programs.shared(builds) {
        let mut step = step(build, programs);
        if from_an_archive {
            step = archive::from_archive(&step, root)?;
        }
        calls.push((build, programs, step));
    }
    let directory = root.join(DIRECTORY);
    // What an earlier call left would be read as this one's.
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
    }
    let mut failures = Vec::new();
    for (build, programs, step) in &calls {
        let repeated = programs.repeated(*build);
        println!(
            "\n==> {LABEL}: {} {} from the seed {}\n  repeat: {repeated}",
            programs.count,
            build.describe(),
            programs.first
        );
        stress::append_to("GITHUB_STEP_SUMMARY", &format!("- {LABEL}: `{repeated}`\n"))?;
        if let Err(failure) = stress::run_cleared(step, root, times) {
            failures.push(format!("{failure}, {}", build.describe()));
        }
    }
    let failed = failed(&directory)?;
    for line in &failed {
        stress::append_to("GITHUB_STEP_SUMMARY", &format!("  - failed: `{line}`\n"))?;
    }
    let died = died(&directory)?;
    for line in &died {
        stress::append_to(
            "GITHUB_STEP_SUMMARY",
            &format!("  - ran as it died: `{line}`\n"),
        )?;
    }
    if !failed.is_empty() {
        println!("\nthese failed:\n  {}", failed.join("\n  "));
    }
    if !died.is_empty() {
        println!(
            "\nthe process ended while these ran, one of which ended it:\n  {}",
            died.join("\n  ")
        );
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{}; each program that failed is in {DIRECTORY}",
        failures.join("; ")
    ))
}

/// The commands that repeat the programs that failed, each alone, as the head
/// of its file `<check>-<seed>.txt` gives it.
fn failed(directory: &Path) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for (name, text) in files_in(directory)? {
        if !name.starts_with(RUNNING) {
            let line = (text.lines()).find_map(|line| line.trim_start().strip_prefix("repeat: "));
            lines.push(line.map_or(name, str::to_string));
        }
    }
    lines.sort();
    Ok(lines)
}

/// The commands that repeat the programs a process died in: each program's file
/// `running-…` is taken away when it ends.
fn died(directory: &Path) -> Result<Vec<String>, String> {
    let mut lines: Vec<String> = files_in(directory)?
        .into_iter()
        .filter(|(name, _)| name.starts_with(RUNNING))
        .map(|(_, line)| line)
        .collect();
    lines.sort();
    Ok(lines)
}

/// What the name of a running program's file begins with.
const RUNNING: &str = "running-";

/// The names and texts of `directory`'s files, none where it is not there.
fn files_in(directory: &Path) -> Result<Vec<(String, String)>, String> {
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let refused = |error: std::io::Error| format!("{}: {error}", directory.display());
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(refused)? {
        let entry = entry.map_err(refused)?;
        files.push((
            entry.file_name().to_string_lossy().into_owned(),
            std::fs::read_to_string(entry.path()).map_err(refused)?,
        ));
    }
    Ok(files)
}

/// How many programs a night runs on a platform (decided with the user on
/// 2026-12-30).
const NIGHT_COUNT: u64 = 8_000;

/// The platforms' names in `stress.yml`'s jobs, in the order of their seeds. The
/// last runs by hand only.
pub(crate) const PLATFORMS: [&str; 4] = ["linux", "linux-arm", "windows", "macos"];

/// How long a program takes a runner of four processors in a build, in
/// thousandths of a second, estimated from the development machine's 24
/// threads, and how many minutes the build does before it.
fn estimate(build: Build) -> (u64, u64) {
    match build {
        Build::Debug => (2_000, 0),
        Build::Release => (750, 15),
    }
}

/// A job runs an hour at the most, as estimated: a build's share that takes
/// longer is split into as few jobs as that needs, all of one length.
const LONGEST_JOB_MINUTES: u64 = 60;

/// The most a form may ask for: GitHub refuses a matrix of more than 256 jobs,
/// and with it the workflow.
const MOST_OF_A_PLATFORM: u64 = 100_000;

/// The jobs that run a night's generated programs, by platform, or as many on
/// each as `count` says, the empty text as none: half in each build, as `run`
/// shares them, a platform's seeds after the ones of the platform before it,
/// from the night's `seed`. Each platform's are the list of a matrix, in JSON,
/// each with the timeout of three times its estimated length.
pub(crate) fn night(count: &str, seed: u64) -> Result<Vec<(&'static str, String)>, String> {
    let mut rest = Programs::chosen(NIGHT_COUNT, Some(count), None, || seed)
        .map_err(|refusal| refusal.replace(COUNT_VARIABLE, "programs"))?;
    let each = rest.count;
    if each > MOST_OF_A_PLATFORM {
        return Err(format!(
            "programs: {each} on a platform, more than {MOST_OF_A_PLATFORM}"
        ));
    }
    let mut platforms = Vec::new();
    for platform in PLATFORMS {
        rest.count = each;
        let mut jobs = Vec::new();
        for (build, mut share) in rest.taken(each).shared(BOTH) {
            let (milliseconds, building) = estimate(build);
            let most = (LONGEST_JOB_MINUTES - building) * 60_000 / milliseconds;
            for jobs_left in (1..=share.count.div_ceil(most)).rev() {
                let part = share.taken(share.count.div_ceil(jobs_left));
                let minutes = building + (part.count * milliseconds).div_ceil(60_000);
                jobs.push(format!(
                    "{{\"group\":\"{}\",\"programs\":\"{}\",\"seed\":\"{}\",\"timeout\":{}}}",
                    build.group(),
                    part.count,
                    part.first,
                    (3 * minutes).max(30)
                ));
            }
        }
        platforms.push((platform, format!("[{}]", jobs.join(","))));
    }
    Ok(platforms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_runs_what_its_variables_name_and_else_fresh_programs() {
        let fresh = || 7_000_000_005;
        let chosen = |count, seed| Programs::chosen(2_000, count, seed, fresh);
        let programs = |count, first| Ok(Programs { count, first });
        assert_eq!(chosen(None, None), programs(2_000, 5));
        assert_eq!(chosen(Some(""), Some("")), programs(2_000, 5));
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

    #[test]
    fn two_builds_share_the_programs_and_repeat_none() {
        let shared = |count| Programs { count, first: 10 }.shared(BOTH);
        let programs = |count, first| Programs { count, first };
        assert_eq!(
            shared(5),
            [
                (Build::Debug, programs(3, 10)),
                (Build::Release, programs(2, 13))
            ]
        );
        assert_eq!(shared(1), [(Build::Debug, programs(1, 10))]);
    }

    #[test]
    fn a_nights_platforms_run_programs_of_their_own() {
        let platforms = night("", 7_000_000_005).expect("a night");
        assert_eq!(
            platforms[1],
            (
                "linux-arm",
                "[{\"group\":\"generated-debug\",\"programs\":\"1334\",\"seed\":\"8005\",\"timeout\":135},\
                 {\"group\":\"generated-debug\",\"programs\":\"1333\",\"seed\":\"9339\",\"timeout\":135},\
                 {\"group\":\"generated-debug\",\"programs\":\"1333\",\"seed\":\"10672\",\"timeout\":135},\
                 {\"group\":\"generated-release\",\"programs\":\"2000\",\"seed\":\"12005\",\"timeout\":120},\
                 {\"group\":\"generated-release\",\"programs\":\"2000\",\"seed\":\"14005\",\"timeout\":120}]"
                    .to_string()
            )
        );
        assert!(platforms[2].1.contains("\"seed\":\"16005\""));
        // What an hour is enough for is one job's.
        let (_, jobs) = &night("2000", 0).expect("a night")[0];
        assert_eq!(jobs.matches("generated-debug").count(), 1);
        assert_eq!(jobs.matches("generated-release").count(), 1);
        assert_eq!(
            night("0", 1),
            Err("programs: no program checks nothing".to_string())
        );
        assert!(night("many", 1).is_err());
        assert!(night("100001", 1).is_err());
        let (_, jobs) = &night("100000", 0).expect("a night")[0];
        assert!(jobs.matches("group").count() < 256);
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
    fn a_program_that_failed_or_whose_process_died_is_named() {
        let directory = tempfile_directory();
        std::fs::write(directory.join("running-check-3-1"), "again 3").expect("written");
        let said = "seed 4: it\n  repeat: again 4\n  whole:  all 4\n";
        std::fs::write(directory.join("check-4.txt"), said).expect("written");
        assert_eq!(died(&directory), Ok(vec!["again 3".to_string()]));
        assert_eq!(failed(&directory), Ok(vec!["again 4".to_string()]));
        std::fs::remove_dir_all(&directory).expect("removed");
        assert_eq!(failed(&directory), Ok(Vec::new()));
        assert_eq!(died(&directory), Ok(Vec::new()));
    }

    fn tempfile_directory() -> std::path::PathBuf {
        let directory =
            std::env::temp_dir().join(format!("ns-next-runtime-programs-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("created");
        directory
    }
}
