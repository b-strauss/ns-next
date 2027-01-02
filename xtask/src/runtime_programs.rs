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

/// The file this call keeps locked while it runs. Stopping a gate stops it alone,
/// and its checks would run on for nobody: each ends once it can lock the file
/// itself (`crates/ns-runtime/tests/support/generated_runs.rs`).
const GATE_VARIABLE: &str = "NS_NEXT_GENERATED_GATE";

/// What a program is made without, which a repeated failure sets.
const LEFT_OUT_VARIABLE: &str = "NS_NEXT_GENERATED_LEFT_OUT";

/// How many programs a build runs in a call that names no number, decided with
/// the user on 2026-12-30: both builds are to end within a quarter of an hour on
/// the development machine, what they build after a change of the runtime
/// included (`docs/design/README.md`, "Generated programs").
const DEFAULT_COUNT: u64 = 1_500;

/// Where the checks write what failed, below the repository's root.
const DIRECTORY: &str = "target/generated-programs";

/// The file `GATE_VARIABLE` names, below the repository's root.
const LOCK: &str = "target/generated-programs.lock";

/// How often a build goes on after a program that ended its process, before the
/// programs left are given up: a defect that ends one ends many.
const MOST_RESUMED: usize = 3;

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
    let _lock = lock(&root.join(LOCK))?;
    let directory = root.join(DIRECTORY);
    // What an earlier call left would be read as this one's.
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
    }
    let mut failures = Vec::new();
    let mut died = Vec::new();
    for (build, programs, step) in &calls {
        let repeated = programs.repeated(*build);
        println!(
            "\n==> {LABEL}: {} {} from the seed {}\n  repeat: {repeated}",
            programs.count,
            build.describe(),
            programs.first
        );
        stress::append_to("GITHUB_STEP_SUMMARY", &format!("- {LABEL}: `{repeated}`\n"))?;
        let step =
            (step.clone()).with_environment(GATE_VARIABLE, &root.join(LOCK).to_string_lossy());
        let mut calls = std::collections::VecDeque::from([(step.clone(), *programs)]);
        let mut resumed = 0;
        while let Some((call, programs)) = calls.pop_front() {
            if let Err(failure) = stress::run_cleared(&call, root, times) {
                failures.push(format!("{failure}, {}", build.describe()));
            }
            for (check, rest) in left_by_the_dead(&directory, programs, &mut died)? {
                if resumed == MOST_RESUMED {
                    println!(
                        "\n{check} ended once more: its {} programs from the seed {} are not run",
                        rest.count, rest.first
                    );
                    continue;
                }
                resumed += 1;
                println!(
                    "\n==> {check} ended with its process and goes on with {} programs from the seed {}",
                    rest.count, rest.first
                );
                calls.push_back((only(&step, &check, rest), rest));
            }
        }
    }
    died.sort();
    let failed = failed(&directory)?;
    for line in &failed {
        stress::append_to("GITHUB_STEP_SUMMARY", &format!("  - failed: `{line}`\n"))?;
    }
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

/// The lock of a call, which goes with its process however it ends. The files of
/// two calls at once would be read as either's, so the second is refused.
fn lock(path: &Path) -> Result<std::fs::File, String> {
    let refused = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    std::fs::create_dir_all(path.parent().expect("below the root"))
        .map_err(|error| refused(&error))?;
    let file = std::fs::File::create(path).map_err(|error| refused(&error))?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => refused(&"another call runs generated programs here"),
        std::fs::TryLockError::Error(error) => refused(&error),
    })?;
    Ok(file)
}

/// Takes away the files `running-<check>-<seed>-<process>` that processes which
/// died left -- a program's goes when it ends -- and adds the commands in them,
/// which repeat the programs, to `died`. Answers each check that died with the
/// ones of `programs` it had not begun: it takes the seeds in their order.
fn left_by_the_dead(
    directory: &Path,
    programs: Programs,
    died: &mut Vec<String>,
) -> Result<Vec<(String, Programs)>, String> {
    let mut begun = std::collections::BTreeMap::new();
    for (name, line) in files_in(directory)? {
        let Some(named) = name.strip_prefix(RUNNING) else {
            continue;
        };
        let path = directory.join(&name);
        std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        // One ended as it wrote the file says less.
        let check = (line.split_once("-E 'test("))
            .and_then(|(_, rest)| rest.split_once(')'))
            .map(|(check, _)| check.to_string());
        let seed = (named.rsplit('-').nth(1)).and_then(|seed| seed.parse::<u64>().ok());
        if let (Some(check), Some(seed)) = (check, seed) {
            let last = begun.entry(check).or_insert(0);
            *last = u64::max(*last, seed.wrapping_sub(programs.first) + 1);
        }
        died.push(if line.is_empty() { name } else { line });
    }
    Ok(begun
        .into_iter()
        .filter_map(|(check, count)| {
            let mut rest = programs;
            rest.taken(count);
            (rest.count > 0).then_some((check, rest))
        })
        .collect())
}

/// `step` for `check` alone, over `programs`. The check names itself without the
/// module it stands in, as the line that repeats a program does.
fn only(step: &Step, check: &str, programs: Programs) -> Step {
    let mut step = step.clone();
    let own = format!("package(ns-runtime) and test({check})");
    for argument in &mut step.arguments {
        *argument = argument.replace(CHECKS, &own);
    }
    for (name, value) in &mut step.environment {
        match name.as_str() {
            COUNT_VARIABLE => *value = programs.count.to_string(),
            SEED_VARIABLE => *value = programs.first.to_string(),
            _ => {}
        }
    }
    step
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
const NIGHT_COUNT: u64 = 6_000;

/// The platforms' names in `stress.yml`'s jobs, in the order of their seeds. The
/// last runs by hand only.
pub(crate) const PLATFORMS: [&str; 4] = ["linux", "linux-arm", "windows", "macos"];

/// How long a program takes a platform's runner in a build, in thousandths of a
/// second, and how many minutes the job takes before the first. With 400 programs
/// on each on 2026-12-30 it took 3,300, 1,300 and 2,200 in the debug build and 570,
/// 700 and 1,060 in the other, on Linux on x64, on AArch64 and on Windows, and the
/// checks then came to do 41% and 31% more.
///
/// Since then a program makes 35% of the sends it made (26,000 for 73,000, over
/// 3,000 programs), but a debugger stops it about as often, each run still boots,
/// and the debug build runs one check more. So three quarters of those lengths are
/// taken in the debug build, by what a gate's 500 programs took on the development
/// machine, and the whole of them in the other: estimates, on the long side. macOS,
/// never measured, takes the longest of each.
fn estimate(platform: &str, build: Build) -> (u64, u64) {
    match (platform, build) {
        ("linux-arm", Build::Debug) => (1_380, 2),
        ("windows", Build::Debug) => (2_330, 2),
        (_, Build::Debug) => (3_500, 2),
        ("linux", Build::Release) => (750, 4),
        ("linux-arm", Build::Release) => (920, 4),
        (_, Build::Release) => (1_390, 11),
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
            let (milliseconds, building) = estimate(platform, build);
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
                "[{\"group\":\"generated-debug\",\"programs\":\"1500\",\"seed\":\"6005\",\"timeout\":111},\
                 {\"group\":\"generated-debug\",\"programs\":\"1500\",\"seed\":\"7505\",\"timeout\":111},\
                 {\"group\":\"generated-release\",\"programs\":\"3000\",\"seed\":\"9005\",\"timeout\":150}]"
                    .to_string()
            )
        );
        assert!(platforms[2].1.contains("\"seed\":\"12005\""));
        // No job is to run longer than an hour, whatever a program takes there.
        let count = |jobs: &String, build: Build| jobs.matches(build.group()).count();
        let jobs: Vec<_> = (platforms.iter())
            .map(|(_, jobs)| (count(jobs, Build::Debug), count(jobs, Build::Release)))
            .collect();
        assert_eq!(jobs, [(4, 1), (2, 1), (3, 2), (4, 2)]);
        // What an hour is enough for is one job's.
        let (_, jobs) = &night("1400", 0).expect("a night")[0];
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
        let names = [
            COUNT_VARIABLE,
            SEED_VARIABLE,
            LEFT_OUT_VARIABLE,
            GATE_VARIABLE,
        ];
        for name in names {
            assert!(runs.contains(&format!("\"{name}\"")), "{name}");
        }
        assert!(runs.contains(&format!("\"{DIRECTORY}\"")));
        for path in ["tests/generated_programs.rs", "src/jit/opening_tests.rs"] {
            assert!(text(path).contains("fn a_generated_program_"), "{path}");
        }
        // A test that hangs is ended, these later than any other.
        let config = crate::repository_root().join(".config/nextest.toml");
        let config = crate::checkout::text(config);
        let filter = CHECKS.rsplit(' ').next().expect("a filter");
        let limit = format!(
            "filter = \"{filter}\"\nslow-timeout = {{ period = \"60s\", terminate-after = {} }}",
            3 * LONGEST_JOB_MINUTES
        );
        assert!(config.contains(&limit), "{limit}");
    }

    /// The line that repeats one program carries the runtime's variables,
    /// whoever set them, and says of no other that it changes a run. So neither
    /// the steps nor the workflow sets another, but for what a build is and how
    /// its log looks.
    #[test]
    fn a_run_is_changed_by_the_runtimes_variables_alone() {
        let carried = |name: &str| name.starts_with("NS_NEXT_");
        let runs =
            crate::repository_root().join("crates/ns-runtime/tests/support/generated_runs.rs");
        assert!(crate::checkout::text(runs).contains("VARIABLES: &str = \"NS_NEXT_\";"));
        let programs = Programs { count: 1, first: 3 };
        for build in BOTH {
            for (name, _) in &step(*build, programs).environment {
                assert!(carried(name), "{name}");
            }
        }
        let workflow = crate::repository_root().join(".github/workflows/generated.yml");
        let workflow = crate::checkout::text(workflow);
        let mut names = Vec::new();
        // The entries of an `env:` lie below it, further in than it does.
        let mut within = None;
        for line in workflow.lines().filter(|line| !line.trim().is_empty()) {
            let depth = line.len() - line.trim_start().len();
            if within.is_some_and(|outer| depth > outer) {
                names.extend(line.trim().split_once(": ").map(|(name, _)| name));
            } else {
                within = (line.trim() == "env:").then_some(depth);
            }
        }
        names.retain(|name| !carried(name));
        assert_eq!(
            names,
            ["CARGO_PROFILE_DEV_DEBUG", "CARGO_TERM_COLOR", "GROUP"]
        );
    }

    #[test]
    fn a_program_that_failed_or_whose_process_died_is_named() {
        let directory = temporary_directory("failures");
        let said = "seed 4: it\n  repeat: again 4\n  whole:  all 4\n";
        std::fs::write(directory.join("check-4.txt"), said).expect("written");
        let running = |check: &str, seed: u64| {
            let again = format!("again {seed} -E 'test(all::{check})'");
            let name = format!("running-all-{check}-{seed}-77");
            std::fs::write(directory.join(name), &again).expect("written");
            again
        };
        let mut again = vec![running("one", 12), running("one", 14), running("two", 19)];
        // Ended as it began the file.
        std::fs::write(directory.join("running-all-two-18-77"), "").expect("written");
        again.push("running-all-two-18-77".to_string());
        let programs = |count, first| Programs { count, first };
        let mut died = Vec::new();
        // The second check had begun the last program.
        assert_eq!(
            left_by_the_dead(&directory, programs(10, 10), &mut died),
            Ok(vec![("all::one".to_string(), programs(5, 15))])
        );
        died.sort();
        assert_eq!(died, again);
        // They are gone, so that what goes on reads its own.
        let mut died = Vec::new();
        assert_eq!(
            left_by_the_dead(&directory, programs(5, 15), &mut died),
            Ok(Vec::new())
        );
        assert_eq!(died, Vec::<String>::new());
        assert_eq!(failed(&directory), Ok(vec!["again 4".to_string()]));
        std::fs::remove_dir_all(&directory).expect("removed");
        assert_eq!(failed(&directory), Ok(Vec::new()));
    }

    /// What goes on after a process that died is the one check over the programs
    /// left, from an archive too.
    #[test]
    fn a_check_goes_on_alone() {
        let programs = |count, first| Programs { count, first };
        let whole = step(Build::Release, programs(10, 10));
        let rest = only(&whole, "all::one", programs(5, 15));
        assert_eq!(rest.arguments.len(), whole.arguments.len());
        let filter = "package(ns-runtime) and test(all::one)".to_string();
        assert!(rest.arguments.contains(&filter));
        assert!(!rest.arguments.contains(&CHECKS.to_string()));
        let set = |name: &str| {
            let mut named = rest.environment.iter().filter(|(own, _)| own == name);
            named.next().map(|(_, value)| value.as_str())
        };
        assert_eq!(set(COUNT_VARIABLE), Some("5"));
        assert_eq!(set(SEED_VARIABLE), Some("15"));
    }

    /// A call that runs holds the lock its checks look at, against another call too.
    #[test]
    fn a_call_holds_its_lock_while_it_runs() {
        let directory = temporary_directory("lock");
        let path = directory.join("call.lock");
        let held = lock(&path).expect("free");
        assert!(lock(&path).is_err());
        let file = std::fs::File::open(&path).expect("there");
        assert!(file.try_lock_shared().is_err());
        drop(held);
        assert!(file.try_lock_shared().is_ok());
        drop(file);
        std::fs::remove_dir_all(&directory).expect("removed");
    }

    /// A directory of the test's own, which it removes.
    fn temporary_directory(test: &str) -> std::path::PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "ns-next-runtime-programs-{test}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).expect("created");
        directory
    }
}
