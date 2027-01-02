//! The stress runs: the suite under several stress modes at once
//! (`docs/design/README.md`, "Gates"). `STRESS_RUNS` is the one table of them,
//! which the groups `stress` and `stress-nightly` run, the workflows' jobs are
//! held to, and `ns-runtime`'s own check that every mode acts beside the
//! others in its run (`interpreter/stress_hold_tests.rs`) is compared with.
//!
//! A run is one or two nextest calls: one where both lowerings run alike, one
//! a lowering where the two differ in a mode or a pacing, and one where the
//! run has the optimized half alone (`calls`). Every call sets its modes, its
//! pacing and its seed itself and nothing of the kind is left from the
//! environment `xtask` runs in, so that the line printed before it repeats it.
//!
//! What a run leaves out it says by name (`LEFT_OUT`) or by what the list of
//! unreached tests measured (`ListedTests`); both stand in the run's nextest
//! profile (`profiles`). A rule by name that no test answers to fails the run
//! before it starts (`check_listed`), since a renamed test would otherwise be
//! left out no longer, or a renamed binary leave the run without its tests.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ns_runtime::StressMode;
use ns_runtime::reach::Reach;

use crate::unreached::{Profile, TestId};
use crate::{Step, archive, command_of, runtime_programs, unreached};

/// The stress switches the runtime reads in a debug build.
pub(crate) const STRESS_MODES: [&str; 19] = [
    "MOVE_OBJECTS",
    "CLEAR_CACHES",
    "COLLECT_HEAP",
    "COLLECT_NURSERY",
    "WIDEN_INSTRUCTIONS",
    "SUSPEND_FRAMES",
    "COMPILE_EARLY",
    "EXIT_LOOPS",
    "COMPACT_CODE",
    "OPTIMIZE_EARLY",
    "FORCE_DEOPTS",
    "DISCARD_OPTIMIZED",
    "PAUSE_DEBUGGER",
    "PATCH_STATEMENTS",
    "STEP_DEBUGGER",
    "VERIFY_CACHES",
    "REENTER_LOOPS",
    "LEAVE_CALLERS",
    "INTERPRET_CALLEES",
];

/// The variable that switches the JIT off.
const WITHOUT_JIT: &str = "NS_NEXT_NO_JIT";

/// What every variable that switches or times a stress mode begins with.
const MODE_PREFIX: &str = "NS_NEXT_STRESS_";

const PACING_VARIABLE: &str = "NS_NEXT_STRESS_PACING";

/// The variable that names the seed of every draw: the runtime's own, which a
/// gate reads too, so that a failure is repeated by the seed its log printed.
pub(crate) const SEED_VARIABLE: &str = "NS_NEXT_STRESS_SEED";

/// The seed of the group `stress`, a pull request's and a local run's: one
/// that never changes, so that a check that fails there was broken by the
/// change it runs over.
const CONSTANT_SEED: u64 = 7;

/// Which of a test's two lowerings a run has: a test written with
/// `for_each_lowering!`, and a golden, runs once under each, its halves named
/// `optimized` and `reference`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lowerings {
    Both,
    /// The optimized half alone: the modes of the run have nothing to act on
    /// under the reference lowering.
    OptimizedOnly,
}

/// One half of the suite: the tests under the reference lowering, or every
/// other test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Half {
    Optimized,
    Reference,
}

impl Half {
    fn name(self) -> &'static str {
        match self {
            Half::Optimized => "optimized",
            Half::Reference => "reference",
        }
    }

    /// The nextest filterset of the half's tests.
    fn filterset(self) -> String {
        match self {
            Half::Optimized => format!("not ({REFERENCE_HALVES})"),
            Half::Reference => REFERENCE_HALVES.to_string(),
        }
    }

    /// Whether the half has the test named `name`, as `REFERENCE_HALVES` says.
    fn has(self, name: &str) -> bool {
        let is_reference = name.ends_with("::reference")
            || name.split("::reference::").skip(1).any(|rest| {
                rest.split_once('/').is_some_and(|(first, _)| {
                    !first.is_empty()
                        && first
                            .chars()
                            .all(|character| character.is_ascii_lowercase() || character == '_')
                })
            });
        is_reference == (self == Half::Reference)
    }
}

/// The tests that are a reference-lowered half: `for_each_lowering!`'s
/// `reference`, and a golden's or a metadata check's `reference::<path>`.
/// The reference lowering's own unit tests (`compiler::reference::tests`)
/// are no half, and run with the optimized one.
const REFERENCE_HALVES: &str = r"test(/::reference$/) | test(/::reference::[a-z_]+\//)";

/// How often the modes that act by a schedule act (`docs/design/memory.md`,
/// "Thin pacing and a seed").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pacing {
    Dense,
    Thin,
}

impl Pacing {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Pacing::Dense => "dense",
            Pacing::Thin => "thin",
        }
    }
}

/// The two groups that run the stress runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Schedule {
    /// `stress`: a pull request's and a local run, every half thin.
    PullRequest,
    /// `stress-nightly`: every half dense but the one `StressRun` says is
    /// not, from a fresh seed.
    Nightly,
}

impl Schedule {
    pub(crate) fn group(self) -> &'static str {
        match self {
            Schedule::PullRequest => "stress",
            Schedule::Nightly => "stress-nightly",
        }
    }
}

/// Which of the tests `xtask/unreached-tests.txt` lists -- those that run no
/// Newspeak program -- a run keeps. One that neither reaches the runtime nor
/// compiles is in no run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListedTests {
    LeftOut,
    /// Those that reach the runtime, but for the optimizer's own tests, which
    /// are the slow ones and compile what the goldens compile, and
    /// `ns-cli`'s `debug_metadata`: installs, the code zone, collections made
    /// by hand and what the boot built are tested there.
    ButTheOptimizers,
    /// The comparison of a body assembled for the other architecture.
    CrossAssembly,
    /// Those that reach the runtime or the compiler.
    Kept,
}

impl ListedTests {
    fn keeps(self, test: &TestId, reaches: &BTreeSet<Reach>) -> bool {
        let runtime = reaches.contains(&Reach::Runtime);
        match self {
            ListedTests::LeftOut => false,
            ListedTests::ButTheOptimizers => {
                runtime && !OPTIMIZERS.contain(test) && !DEBUG_METADATA.contain(test)
            }
            ListedTests::CrossAssembly => runtime && CROSS_ASSEMBLY.contain(test),
            ListedTests::Kept => runtime || reaches.contains(&Reach::Compiler),
        }
    }
}

/// A stress run: the modes one pass of the suite sets at once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StressRun {
    pub(crate) name: &'static str,
    /// Set under either lowering.
    pub(crate) modes: &'static [&'static str],
    /// Set in the optimized half alone.
    pub(crate) optimized_only_modes: &'static [&'static str],
    /// Whether it runs with the JIT off.
    pub(crate) without_jit: bool,
    pub(crate) lowerings: Lowerings,
    /// The reference half's pacing at night: thin where a dense one starves
    /// another mode of the run.
    pub(crate) reference_at_night: Pacing,
    listed_tests: ListedTests,
}

pub(crate) const STRESS_RUNS: [StressRun; 7] = [
    // Objects, code and copies moved and given up under one another: a
    // compaction of the code zone moves the code of frames whose copies the
    // same safepoint gives up, which left a stale code address neither mode
    // shows alone. Dense compactions under the reference lowering free
    // nearly every body before it is entered often enough to be optimized,
    // which starves DISCARD_OPTIMIZED and FORCE_DEOPTS.
    StressRun {
        name: "moving-code",
        modes: &[
            "MOVE_OBJECTS",
            "COLLECT_HEAP",
            "COLLECT_NURSERY",
            "COMPACT_CODE",
            "DISCARD_OPTIMIZED",
            "FORCE_DEOPTS",
            "LEAVE_CALLERS",
            "WIDEN_INSTRUCTIONS",
            "VERIFY_CACHES",
        ],
        optimized_only_modes: &[],
        without_jit: false,
        lowerings: Lowerings::Both,
        reference_at_night: Pacing::Thin,
        listed_tests: ListedTests::ButTheOptimizers,
    },
    // A collection, a move and a suspension over a caller that stands below the
    // callee the interpreter runs, and one that is to leave its code once that
    // callee returns. INTERPRET_CALLEES stays out of the runs with FORCE_DEOPTS
    // or DISCARD_OPTIMIZED, which have optimized code leave before it calls, and
    // has optimized code run no callee's prologue, which `moving-code` runs.
    // COMPACT_CODE stays out: dense, its compactions free the optimized copies
    // the run is about, and the run's tests take 2.6 times as long; goldens
    // name it beside INTERPRET_CALLEES instead. The reference lowering's sends
    // are no calls, so that no caller stands there.
    StressRun {
        name: "suspended-frames",
        modes: &[
            "MOVE_OBJECTS",
            "COLLECT_HEAP",
            "COLLECT_NURSERY",
            "SUSPEND_FRAMES",
            "OPTIMIZE_EARLY",
        ],
        optimized_only_modes: &["INTERPRET_CALLEES", "LEAVE_CALLERS"],
        without_jit: false,
        lowerings: Lowerings::Both,
        reference_at_night: Pacing::Dense,
        listed_tests: ListedTests::LeftOut,
    },
    StressRun {
        name: "debugger-pauses",
        modes: &["PAUSE_DEBUGGER", "OPTIMIZE_EARLY"],
        optimized_only_modes: &[],
        without_jit: false,
        lowerings: Lowerings::Both,
        reference_at_night: Pacing::Dense,
        listed_tests: ListedTests::LeftOut,
    },
    // The reference lowering runs every send uncached.
    StressRun {
        name: "debugger-steps",
        modes: &["STEP_DEBUGGER"],
        optimized_only_modes: &["CLEAR_CACHES"],
        without_jit: false,
        lowerings: Lowerings::Both,
        reference_at_night: Pacing::Dense,
        listed_tests: ListedTests::LeftOut,
    },
    StressRun {
        name: "patched-code",
        modes: &["PATCH_STATEMENTS", "WIDEN_INSTRUCTIONS"],
        optimized_only_modes: &[],
        without_jit: false,
        lowerings: Lowerings::Both,
        reference_at_night: Pacing::Dense,
        listed_tests: ListedTests::Kept,
    },
    StressRun {
        name: "tier-changes",
        modes: &[
            "REENTER_LOOPS",
            "FORCE_DEOPTS",
            "EXIT_LOOPS",
            "COMPILE_EARLY",
        ],
        optimized_only_modes: &[],
        without_jit: false,
        lowerings: Lowerings::OptimizedOnly,
        reference_at_night: Pacing::Dense,
        listed_tests: ListedTests::CrossAssembly,
    },
    StressRun {
        name: "interpreter-only",
        modes: &["VERIFY_CACHES"],
        optimized_only_modes: &[],
        without_jit: true,
        lowerings: Lowerings::Both,
        reference_at_night: Pacing::Dense,
        listed_tests: ListedTests::LeftOut,
    },
];

/// Whether `OPTIMIZE_EARLY` is on where `modes` are.
fn optimizes_early(modes: &[&str]) -> bool {
    StressMode::ALL.into_iter().any(|mode| {
        modes.contains(&mode.name())
            && (mode == StressMode::OptimizeEarly || mode.implies_optimize_early())
    })
}

/// Tests named by their binary and, but for a whole one, by how the name
/// begins or what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tests {
    Binary(&'static str),
    Prefix(&'static str, &'static str),
    Named(&'static str, &'static str),
}

impl Tests {
    fn filterset(self) -> String {
        match self {
            Tests::Binary(binary) => format!("binary_id(={binary})"),
            Tests::Prefix(binary, prefix) => {
                format!("(binary_id(={binary}) & test(/^{prefix}/))")
            }
            Tests::Named(binary, name) => format!("(binary_id(={binary}) & test(={name}))"),
        }
    }

    fn contain(self, test: &TestId) -> bool {
        match self {
            Tests::Binary(binary) => test.binary == binary,
            Tests::Prefix(binary, prefix) => test.binary == binary && test.name.starts_with(prefix),
            Tests::Named(binary, name) => test.binary == binary && test.name == name,
        }
    }
}

/// `ns-cli`'s compiled positions, held to the source.
const DEBUG_METADATA: Tests = Tests::Binary("ns-cli::debug_metadata");

/// The optimizer's own tests.
const OPTIMIZERS: Tests = Tests::Prefix("ns-runtime", "jit::optimizing::");

/// Each body assembled for the other architecture and compared.
const CROSS_ASSEMBLY: Tests = Tests::Prefix("ns-runtime", "jit::cross_assembly_tests::");

/// A rule by which a run leaves tests out, each run in the commit gate.
struct LeftOut {
    tests: Tests,
    /// Whether a run keeps them all the same.
    kept_by: fn(&StressRun) -> bool,
}

/// What the runs leave out by name.
const LEFT_OUT: [LeftOut; 8] = [
    // The goldens again, in NewspeakNext: the same bodies.
    LeftOut {
        tests: Tests::Binary("ns-cli::converted_goldens"),
        kept_by: |_| false,
    },
    // Each golden again, its counts on.
    LeftOut {
        tests: Tests::Prefix("ns-cli::run_goldens", "golden_with_the_profile::"),
        kept_by: |run| run.name == "tier-changes",
    },
    // Each golden the run already runs under the mode.
    LeftOut {
        tests: Tests::Prefix("ns-cli::run_goldens", "golden::stress::OPTIMIZE_EARLY::"),
        kept_by: |run| !optimizes_early(run.modes),
    },
    // Minutes of generated arithmetic, whose boxed floats a collection moves.
    LeftOut {
        tests: Tests::Binary("ns-runtime::number_differential"),
        kept_by: |run| ["moving-code", "suspended-frames", "interpreter-only"].contains(&run.name),
    },
    // These set the modes of their processes themselves, whatever the
    // environment says, so that they do the same under every run.
    LeftOut {
        tests: Tests::Named(
            "ns-runtime",
            "interpreter::stress_hold_tests::every_mode_of_a_stress_run_acts_beside_the_others",
        ),
        kept_by: |_| false,
    },
    LeftOut {
        tests: Tests::Named(
            "ns-cli::run_goldens",
            "an_entry_of_two_stress_modes_runs_with_both_on",
        ),
        kept_by: |_| false,
    },
    LeftOut {
        tests: Tests::Named(
            "ns-cli::run_goldens",
            "an_entry_whose_stress_mode_never_acts_fails",
        ),
        kept_by: |_| false,
    },
    LeftOut {
        tests: Tests::Named(
            "ns-cli::run_goldens",
            "an_entry_of_machine_code_passes_where_none_can_run",
        ),
        kept_by: |_| false,
    },
];

/// The suite as `--only "stress <name>"` names it: a run of the table, or any
/// modes, on over the whole list of tests under both lowerings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Suite {
    Run(&'static StressRun),
    Modes(Vec<&'static str>),
}

/// One nextest call of a suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// The half it runs; both where there is none.
    pub(crate) half: Option<Half>,
    pub(crate) modes: Vec<&'static str>,
    pub(crate) without_jit: bool,
    pub(crate) pacing: Pacing,
}

impl Call {
    /// What it sets, `seed` the seed of every draw.
    pub(crate) fn environment(&self, seed: u64) -> Vec<(String, String)> {
        let mut variables: Vec<(String, String)> = self
            .modes
            .iter()
            .map(|mode| (format!("{MODE_PREFIX}{mode}"), "1".to_string()))
            .collect();
        if self.without_jit {
            variables.push((WITHOUT_JIT.to_string(), "1".to_string()));
        }
        variables.push((PACING_VARIABLE.to_string(), self.pacing.name().to_string()));
        variables.push((SEED_VARIABLE.to_string(), seed.to_string()));
        variables
    }

    fn half_name(&self) -> &'static str {
        self.half.map_or("both lowerings", Half::name)
    }
}

impl Suite {
    /// Every run of the table.
    pub(crate) fn all() -> Vec<Suite> {
        STRESS_RUNS.iter().map(Suite::Run).collect()
    }

    /// The suite `name` names, or `None` for a name that is no run's and not
    /// written as modes are; refused where it is written so and names a mode
    /// there is none of, or one twice.
    pub(crate) fn named(name: &str) -> Option<Result<Suite, String>> {
        if let Some(run) = STRESS_RUNS.iter().find(|run| run.name == name) {
            return Some(Ok(Suite::Run(run)));
        }
        let is_written_as_modes = !name.is_empty()
            && name
                .chars()
                .all(|character| character.is_ascii_uppercase() || "_+".contains(character));
        is_written_as_modes.then(|| modes_named(name).map(Suite::Modes))
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Suite::Run(run) => run.name.to_string(),
            Suite::Modes(modes) => modes.join("+"),
        }
    }

    fn profile(&self) -> String {
        match self {
            Suite::Run(run) => profile_of(run),
            Suite::Modes(_) => MODES_PROFILE.to_string(),
        }
    }

    /// The nextest calls it takes on `schedule`: one, unless its two halves
    /// differ in what they set.
    pub(crate) fn calls(&self, schedule: Schedule) -> Vec<Call> {
        let at_night = |pacing| match schedule {
            Schedule::PullRequest => Pacing::Thin,
            Schedule::Nightly => pacing,
        };
        let run = match self {
            Suite::Modes(modes) => {
                return vec![Call {
                    half: None,
                    modes: modes.clone(),
                    without_jit: false,
                    pacing: at_night(Pacing::Dense),
                }];
            }
            Suite::Run(run) => run,
        };
        let optimized = Call {
            half: Some(Half::Optimized),
            modes: [run.modes, run.optimized_only_modes].concat(),
            without_jit: run.without_jit,
            pacing: at_night(Pacing::Dense),
        };
        if run.lowerings == Lowerings::OptimizedOnly {
            return vec![optimized];
        }
        let reference = Call {
            half: Some(Half::Reference),
            modes: run.modes.to_vec(),
            without_jit: run.without_jit,
            pacing: at_night(run.reference_at_night),
        };
        if optimized.modes == reference.modes && optimized.pacing == reference.pacing {
            return vec![Call {
                half: None,
                ..optimized
            }];
        }
        vec![optimized, reference]
    }

    /// The nextest filterset that narrows its profile to `call`'s tests, or
    /// `None` where it runs them all.
    fn filterset(&self, call: &Call) -> Option<String> {
        match self {
            Suite::Run(_) => call.half.map(Half::filterset),
            // It runs no program, and one mode alone changes what it
            // compiles.
            Suite::Modes(modes) => (!modes.contains(&"WIDEN_INSTRUCTIONS"))
                .then(|| format!("not ({})", DEBUG_METADATA.filterset())),
        }
    }
}

/// The modes `text` names, `<MODE>[+<MODE>…]`.
pub(crate) fn modes_named(text: &str) -> Result<Vec<&'static str>, String> {
    let mut modes = Vec::new();
    for name in text.split('+') {
        let Some(mode) = STRESS_MODES.into_iter().find(|mode| *mode == name) else {
            return Err(format!(
                "no stress mode `{name}` in `{text}`: <MODE>[+<MODE>…] of {}",
                STRESS_MODES.join(", ")
            ));
        };
        if modes.contains(&mode) {
            return Err(format!("the stress mode {mode} stands twice in `{text}`"));
        }
        modes.push(mode);
    }
    Ok(modes)
}

/// The profile of modes set by hand: every test the runs run between them.
const MODES_PROFILE: &str = "stress-modes";

fn profile_of(run: &StressRun) -> String {
    format!("stress-{}", run.name)
}

/// The nextest profiles of the runs, for the generated config
/// (`unreached.rs`).
pub(crate) fn profiles() -> Vec<Profile> {
    let left_out_by_name = |kept_by: &dyn Fn(&LeftOut) -> bool| {
        LEFT_OUT
            .iter()
            .filter(|rule| !kept_by(rule))
            .map(|rule| rule.tests.filterset())
            .collect()
    };
    let mut profiles: Vec<Profile> = STRESS_RUNS
        .iter()
        .map(|run| Profile {
            name: profile_of(run),
            inherits: "stress",
            narrows: "stress",
            leaves_out: Box::new(|test, reaches| !run.listed_tests.keeps(test, reaches)),
            also: left_out_by_name(&|rule| (rule.kept_by)(run)),
        })
        .collect();
    profiles.push(Profile {
        name: MODES_PROFILE.to_string(),
        inherits: "stress",
        narrows: "stress",
        leaves_out: Box::new(|test, reaches| !ListedTests::Kept.keeps(test, reaches)),
        also: left_out_by_name(&|rule| STRESS_RUNS.iter().any(|run| (rule.kept_by)(run))),
    });
    profiles
}

/// How the stress runs divide the machine's threads among them: how long each
/// one's tests ran in seconds, summed over them, thin, alone on 24 threads
/// (2026-12-28; `suspended-frames`'s scaled by what `INTERPRET_CALLEES` and then
/// `LEAVE_CALLERS` added to it the day after, 21% and 14%). Only their ratios
/// matter.
const STRESS_RUN_SECONDS: [(&str, u32); 7] = [
    ("moving-code", 2064),
    ("suspended-frames", 1680),
    ("debugger-pauses", 1437),
    ("debugger-steps", 1351),
    ("patched-code", 1090),
    ("tier-changes", 504),
    ("interpreter-only", 661),
];

/// The test threads each of the runs `names` takes, in their order, out of a
/// budget of the machine's `threads` rounded up to a multiple of the runs. The
/// runs run at once: at the profile's 18 threads apiece they would put five
/// test processes on every core, and a test that waits on a process it
/// started -- a debug agent's connection, a language server's answer -- stalls
/// past its wall-clock bound. An even share leaves the short runs' cores idle
/// while the long ones run on, so each starts with one thread and every
/// further thread goes to the run whose measured length per thread is the
/// longest (`STRESS_RUN_SECONDS`).
fn stress_threads(names: &[&str], threads: usize) -> Vec<usize> {
    let runs = names.len().max(1);
    let budget = threads.max(1).div_ceil(runs) * runs;
    let heaviest = STRESS_RUN_SECONDS
        .iter()
        .map(|(_, seconds)| *seconds)
        .max()
        .unwrap_or(1);
    let weights: Vec<u64> = names
        .iter()
        .map(|name| {
            let seconds = STRESS_RUN_SECONDS
                .iter()
                .find(|(run, _)| run == name)
                .map_or(heaviest, |(_, seconds)| *seconds);
            u64::from(seconds)
        })
        .collect();
    let mut shares = vec![1usize; names.len()];
    for _ in names.len()..budget {
        // The run that would run longest per thread; compared as
        // `weight_a * threads_b > weight_b * threads_a`, without division.
        let Some(longest) = (0..names.len()).reduce(|best, index| {
            if weights[index] * shares[best] as u64 > weights[best] * shares[index] as u64 {
                index
            } else {
                best
            }
        }) else {
            break;
        };
        shares[longest] += 1;
    }
    shares
}

/// The nextest call `call` of `suite`, on `threads` threads, with the
/// generated config at `config`: every test past a failure.
fn suite_step(suite: &Suite, call: &Call, seed: u64, config: &Path, threads: usize) -> Step {
    let label = match call.half {
        Some(half) => format!("stress {}, {}", suite.name(), half.name()),
        None => format!("stress {}", suite.name()),
    };
    let config = config.display().to_string();
    let profile = suite.profile();
    let threads = threads.to_string();
    let filterset = suite.filterset(call);
    let mut arguments = vec![
        "nextest",
        "run",
        "--workspace",
        "--config-file",
        &config,
        "--profile",
        &profile,
    ];
    if let Some(filterset) = &filterset {
        arguments.extend(["-E", filterset]);
    }
    arguments.extend(["--test-threads", &threads, "--no-fail-fast"]);
    let mut step = Step::cargo(&label, &arguments);
    step.environment = call.environment(seed);
    step
}

/// `run-corpus` under the modes of `suite`, whose lanes run both lowerings in
/// one process: every mode of the run and the pacing of its optimized half.
fn corpus_step(suite: &Suite, schedule: Schedule, seed: u64) -> Step {
    let mut step = crate::run_corpus_step(&format!("run-corpus under {}", suite.name()));
    step.environment = suite.calls(schedule)[0].environment(seed);
    step
}

/// `command_of` a step, with none of the variables that change how a program
/// runs but the step's own.
fn command_without_modes(step: &Step, root: &Path) -> Command {
    let mut command = command_of(step, root);
    clear_modes(&mut command);
    command.envs(step.environment.iter().cloned());
    command
}

/// Takes from `command` every variable of this process's environment that
/// switches or times a stress mode or switches the JIT off.
pub(crate) fn clear_modes(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if name.starts_with(MODE_PREFIX) || name.starts_with(WITHOUT_JIT) {
            command.env_remove(name.as_ref());
        }
    }
}

/// The seed a gate's stress runs draw from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seed {
    pub(crate) value: u64,
    pub(crate) origin: SeedOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeedOrigin {
    /// `SEED_VARIABLE` names it.
    Set,
    Constant,
    /// Drawn for this call.
    Fresh,
}

impl Seed {
    /// The seed of a call on `schedule`: the one `set` -- the variable's
    /// value, the empty text as none -- names, or else the group's own,
    /// `fresh` drawn for a nightly call.
    pub(crate) fn chosen(
        schedule: Schedule,
        set: Option<&str>,
        fresh: impl FnOnce() -> u64,
    ) -> Result<Seed, String> {
        if let Some(text) = set.filter(|text| !text.is_empty()) {
            return Ok(Seed {
                value: seed_named(text).map_err(|refusal| format!("{SEED_VARIABLE}: {refusal}"))?,
                origin: SeedOrigin::Set,
            });
        }
        Ok(match schedule {
            Schedule::PullRequest => Seed {
                value: CONSTANT_SEED,
                origin: SeedOrigin::Constant,
            },
            Schedule::Nightly => Seed {
                value: fresh(),
                origin: SeedOrigin::Fresh,
            },
        })
    }

    /// The line a gate prints before its first step.
    pub(crate) fn describe(self) -> String {
        let value = self.value;
        let origin = match self.origin {
            SeedOrigin::Set => format!("as {SEED_VARIABLE} says"),
            SeedOrigin::Constant => "the constant one".to_string(),
            SeedOrigin::Fresh => format!("drawn for this call; {SEED_VARIABLE}={value} repeats it"),
        };
        format!("stress seed {value}, {origin}")
    }
}

/// The seed `text` names, as the runtime reads it.
pub(crate) fn seed_named(text: &str) -> Result<u64, String> {
    // `u64`'s parser takes a leading `+`.
    if text.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(seed) = text.parse()
    {
        return Ok(seed);
    }
    Err(format!(
        "`{text}` is no seed: a whole number from 0 to {}",
        u64::MAX
    ))
}

/// A seed no call before drew, from the hasher keys the standard library draws
/// from the operating system's random source.
pub(crate) fn fresh_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::hash::RandomState::new().build_hasher().finish()
}

/// What a call sets, as the line before it says it.
fn describe_call(suite: &Suite, call: &Call, seed: u64, schedule: Schedule) -> String {
    let variables: Vec<String> = call
        .environment(seed)
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    format!(
        "stress {}, {}: pacing {}, seed {seed}\n  sets: {}\n  repeat: {}",
        suite.name(),
        call.half_name(),
        call.pacing.name(),
        variables.join(" "),
        repeat_line(suite, seed, schedule)
    )
}

/// The command that repeats a suite's run, here or in a checkout of the same
/// commit.
fn repeat_line(suite: &Suite, seed: u64, schedule: Schedule) -> String {
    format!(
        "{SEED_VARIABLE}={seed} cargo xtask gates {} --only \"stress {}\"",
        schedule.group(),
        suite.name()
    )
}

/// What a run by hand of `.github/workflows/stress.yml` asks for, from its
/// form's fields, or a night, which fills in none: the first job hands it to
/// the jobs that run it.
#[derive(Debug, PartialEq, Eq)]
struct Plan {
    /// The names `--only "stress <name>"` takes.
    suites: Vec<String>,
    schedule: Schedule,
    seed: Seed,
    /// Whether it is every run, as a night's, and so what else a night checks.
    is_whole: bool,
    /// The jobs of the generated programs on each platform
    /// (`runtime_programs::night`), a night's after the stress runs, or by hand
    /// with none of those; an empty list where they do not run.
    generated: Vec<(&'static str, String)>,
}

/// The value of the form's field `run` that means every run.
const EVERY_RUN: &str = "all";

/// The value of the form's field `run` that means the generated programs alone.
const GENERATED: &str = "generated";

/// The fields of the form as `stress-plan` reads them from its environment,
/// each empty where it is not filled in.
#[derive(Debug, Default)]
struct Form {
    run: String,
    modes: String,
    pacing: String,
    seed: String,
    programs: String,
}

impl Form {
    fn of_the_environment() -> Result<Form, String> {
        let field = |name: &str| match std::env::var(name) {
            Ok(value) => Ok(value),
            Err(std::env::VarError::NotPresent) => Ok(String::new()),
            Err(error) => Err(format!("{name}: {error}")),
        };
        Ok(Form {
            run: field("STRESS_RUN")?,
            modes: field("STRESS_MODES")?,
            pacing: field("STRESS_PACING")?,
            seed: field("STRESS_SEED")?,
            programs: field("STRESS_PROGRAMS")?,
        })
    }

    /// The modes it names, or else the run, or else every run, densely paced
    /// unless it says otherwise, from a fresh seed unless it names one.
    fn plan(&self, fresh: impl FnOnce() -> u64) -> Result<Plan, String> {
        let schedule = match self.pacing.as_str() {
            "" | "dense" => Schedule::Nightly,
            "thin" => Schedule::PullRequest,
            other => return Err(format!("no pacing `{other}`: dense or thin")),
        };
        let seed = if self.seed.is_empty() {
            Seed {
                value: fresh(),
                origin: SeedOrigin::Fresh,
            }
        } else {
            Seed {
                value: seed_named(&self.seed)?,
                origin: SeedOrigin::Set,
            }
        };
        let is_whole = self.modes.is_empty() && (self.run.is_empty() || self.run == EVERY_RUN);
        let is_generated = self.modes.is_empty() && self.run == GENERATED;
        let suites = if is_generated {
            Vec::new()
        } else if !self.modes.is_empty() {
            vec![Suite::Modes(modes_named(&self.modes)?)]
        } else if is_whole {
            Suite::all()
        } else {
            let run = STRESS_RUNS.iter().find(|run| run.name == self.run);
            vec![Suite::Run(run.ok_or_else(|| {
                format!(
                    "no stress run `{}`: {EVERY_RUN}, {GENERATED}, {}",
                    self.run,
                    STRESS_RUNS.map(|run| run.name).join(", ")
                )
            })?)]
        };
        let mut generated = runtime_programs::night(&self.programs, seed.value)?;
        if !is_whole && !is_generated {
            for (_, jobs) in &mut generated {
                *jobs = "[]".to_string();
            }
        }
        Ok(Plan {
            suites: suites.iter().map(Suite::name).collect(),
            schedule,
            seed,
            is_whole,
            generated,
        })
    }
}

impl Plan {
    /// Its lines for `GITHUB_OUTPUT`. A suite's name is letters, `-`, `_` and
    /// `+`, so that it needs no escape in JSON.
    fn outputs(&self) -> String {
        let suites: Vec<String> = self
            .suites
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect();
        let generated: String = self
            .generated
            .iter()
            .map(|(platform, jobs)| format!("generated-{platform}={jobs}\n"))
            .collect();
        format!(
            "suites=[{}]\ngroup={}\nseed={}\nwhole={}\n{generated}",
            suites.join(","),
            self.schedule.group(),
            self.seed.value,
            self.is_whole
        )
    }
}

/// `cargo xtask stress-plan`: checks the form's fields before anything is
/// built and writes what the jobs run to `GITHUB_OUTPUT`, or to standard
/// output where there is none.
pub(crate) fn write_plan() -> Result<(), String> {
    let plan = Form::of_the_environment()?.plan(fresh_seed)?;
    print!("{}", plan.outputs());
    append_to("GITHUB_OUTPUT", &plan.outputs())
}

/// Appends `text` to the file the variable `name` names, one of those GitHub
/// gives a step; nothing where it is not set.
pub(crate) fn append_to(name: &str, text: &str) -> Result<(), String> {
    use std::io::Write;
    let Some(path) = std::env::var_os(name).filter(|path| !path.is_empty()) else {
        return Ok(());
    };
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| format!("{name}: {error}"))
}

/// What GitHub says of the runner and the branch a gate runs on.
struct Runner {
    system: String,
    architecture: String,
    branch: String,
    /// The commit it runs, the pull request's own and not its merge's.
    commit: String,
}

impl Runner {
    fn of_the_environment() -> Runner {
        let variable = |name: &str| std::env::var(name).unwrap_or_default();
        let commit = variable("STRESS_COMMIT");
        // A pull request's own branch; `GITHUB_REF_NAME` is its merge's there.
        let head = variable("GITHUB_HEAD_REF");
        Runner {
            system: variable("RUNNER_OS"),
            architecture: variable("RUNNER_ARCH"),
            branch: if head.is_empty() {
                variable("GITHUB_REF_NAME")
            } else {
                head
            },
            commit: if commit.is_empty() {
                variable("GITHUB_SHA")
            } else {
                commit
            },
        }
    }

    /// The value of the form's field `os` that names it.
    fn label(&self) -> &'static str {
        match (self.system.as_str(), self.architecture.as_str()) {
            ("Linux", "ARM64") => "ubuntu-24.04-arm",
            ("Windows", _) => "windows-latest",
            ("macOS", _) => "macos-latest",
            _ => "ubuntu-latest",
        }
    }
}

/// The line of the workflow run's summary that says how `what`, a step of
/// `suite`, ran on `runner` and at which commit, and the command that repeats
/// its job: GitHub starts a workflow on a branch, not a commit, so that it
/// repeats this one only while the branch stands there.
fn summary_line(
    what: &str,
    suite: &Suite,
    pacing: Pacing,
    settings: (Schedule, u64),
    runner: &Runner,
) -> String {
    let (schedule, seed) = settings;
    let named = match suite {
        Suite::Run(run) => format!("-f run={}", run.name),
        Suite::Modes(_) => format!("-f modes={}", suite.name()),
    };
    let form_pacing = match schedule {
        Schedule::PullRequest => Pacing::Thin,
        Schedule::Nightly => Pacing::Dense,
    };
    // A branch's name may hold what a shell reads as more than a name.
    let is_plain =
        |character: char| character.is_ascii_alphanumeric() || "/._-".contains(character);
    let branch = if !runner.branch.is_empty() && runner.branch.chars().all(is_plain) {
        runner.branch.as_str()
    } else {
        "<branch>"
    };
    format!(
        "- {what} ({}) at {}: pacing {}, seed {seed}; repeated, on a branch that stands at that commit, by `gh workflow run stress.yml --ref {branch} -f os={} {named} -f pacing={} -f seed={seed}`\n",
        runner.label(),
        runner.commit,
        pacing.name(),
        runner.label(),
        form_pacing.name()
    )
}

/// Adds a step's line to the workflow run's summary, before it runs, so that
/// a job that is stopped has it too.
fn add_to_the_summary(
    what: &str,
    suite: &Suite,
    call: &Call,
    settings: Settings<'_>,
) -> Result<(), String> {
    append_to(
        "GITHUB_STEP_SUMMARY",
        &summary_line(
            what,
            suite,
            call.pacing,
            (settings.schedule, settings.seed),
            &Runner::of_the_environment(),
        ),
    )
}

/// Refuses `suites` whose rules by name, or whose calls, no test of `tests`
/// answers to: `tests` are those of the profile the runs' narrow.
fn check_listed(suites: &[Suite], schedule: Schedule, tests: &[TestId]) -> Result<(), String> {
    let mut refusals = Vec::new();
    for rule in &LEFT_OUT {
        if !tests.iter().any(|test| rule.tests.contain(test)) {
            refusals.push(format!(
                "no test answers to {}, which LEFT_OUT in xtask/src/stress.rs names",
                rule.tests.filterset()
            ));
        }
    }
    for suite in suites {
        for call in suite.calls(schedule) {
            let runs = |test: &&TestId| {
                call.half.is_none_or(|half| half.has(&test.name))
                    && match suite {
                        Suite::Modes(_) => true,
                        Suite::Run(run) => LEFT_OUT
                            .iter()
                            .all(|rule| (rule.kept_by)(run) || !rule.tests.contain(test)),
                    }
            };
            if !tests.iter().any(|test| runs(&test)) {
                refusals.push(format!(
                    "stress {}, {}: its filter matches no test",
                    suite.name(),
                    call.half_name()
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

/// The tests of the profile every run's narrows, as nextest lists them.
fn listed_tests(root: &Path, config: &Path, from_an_archive: bool) -> Result<Vec<TestId>, String> {
    let config = config.display().to_string();
    let mut listing = Step::cargo(
        "the stress runs' tests",
        &[
            "nextest",
            "list",
            "--workspace",
            "--config-file",
            &config,
            "--profile",
            "stress",
            "--message-format",
            "oneline",
            // The names are parsed: no colour, whatever CARGO_TERM_COLOR asks.
            "--color",
            "never",
        ],
    );
    if from_an_archive {
        listing = archive::from_archive(&listing, root)?;
    }
    let output = command_without_modes(&listing, root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("{}: could not start: {error}", listing.label))?;
    if !output.status.success() {
        return Err(format!(
            "{}: nextest list ({})",
            listing.label, output.status
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(binary, name)| TestId::new(binary, name))
        .collect())
}

/// What a group's stress steps run with.
#[derive(Clone, Copy)]
pub(crate) struct Settings<'gate> {
    pub(crate) root: &'gate Path,
    pub(crate) schedule: Schedule,
    pub(crate) seed: u64,
    pub(crate) from_an_archive: bool,
}

/// `run-corpus` under the modes of `suite`.
pub(crate) fn run_corpus(
    suite: &Suite,
    settings: Settings<'_>,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let mut step = corpus_step(suite, settings.schedule, settings.seed);
    if settings.from_an_archive {
        step = archive::from_archive(&step, settings.root)?;
    }
    let call = &suite.calls(settings.schedule)[0];
    println!(
        "\n==> {}: pacing {}, seed {}",
        step.label,
        call.pacing.name(),
        settings.seed
    );
    add_to_the_summary(&step.label, suite, call, settings)?;
    run_cleared(&step, settings.root, times)
}

/// `run` a step whose environment is its own.
pub(crate) fn run_cleared(
    step: &Step,
    root: &Path,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let started = Instant::now();
    let status = command_without_modes(step, root)
        .status()
        .map_err(|error| format!("{}: could not start: {error}", step.label))?;
    times.push((step.label.clone(), started.elapsed()));
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} ({status})", step.label))
    }
}

/// The suite under each of `suites` at once, each into its own log under
/// `.temp/`; then each log's summary lines. One alone writes no log: it runs
/// on every thread with its output shown, as a CI job reads it. Every test
/// runs past a failure, and a run's second half past its first's.
pub(crate) fn run_suites(
    suites: &[Suite],
    settings: Settings<'_>,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let Settings {
        root,
        schedule,
        seed,
        from_an_archive,
    } = settings;
    let config = unreached::write_generated_config(root)?;
    check_listed(
        suites,
        schedule,
        &listed_tests(root, &config, from_an_archive)?,
    )?;
    let machine = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let steps_of = |suite: &Suite, threads: usize| -> Result<Vec<(Call, Step)>, String> {
        suite
            .calls(schedule)
            .into_iter()
            .map(|call| {
                let step = suite_step(suite, &call, seed, &config, threads);
                let step = if from_an_archive {
                    archive::from_archive(&step, root)?
                } else {
                    step
                };
                Ok((call, step))
            })
            .collect()
    };
    if let [suite] = suites {
        let mut failed = Vec::new();
        for (call, step) in steps_of(suite, machine)? {
            println!("\n==> {}", describe_call(suite, &call, seed, schedule));
            let what = format!("stress {}, {}", suite.name(), call.half_name());
            add_to_the_summary(&what, suite, &call, settings)?;
            failed.extend(run_cleared(&step, root, times).err());
        }
        return failure_of(failed);
    }
    let names: Vec<String> = suites.iter().map(Suite::name).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    println!("\n==> the stress runs {}, at once", names.join(", "));
    let logs = root.join(".temp");
    std::fs::create_dir_all(&logs).map_err(|error| format!("create .temp/: {error}"))?;
    let shares = stress_threads(&names, machine);
    let mut planned = Vec::new();
    for (suite, threads) in suites.iter().zip(shares) {
        println!("  {} on {threads} test threads", suite.name());
        planned.push((suite, steps_of(suite, threads)?));
    }
    let started = Instant::now();
    let outcomes: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let running: Vec<_> = planned
            .iter()
            .map(|(suite, steps)| {
                let log = logs.join(format!("stress-{}.log", suite.name()));
                scope.spawn(move || run_into_log(suite, steps, settings, &log))
            })
            .collect();
        running
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("a stress run's thread panicked".to_string()))
            })
            .collect()
    });
    times.push(("the stress runs".to_string(), started.elapsed()));
    failure_of(outcomes.into_iter().filter_map(Result::err).collect())
}

fn failure_of(failed: Vec<String>) -> Result<(), String> {
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join(", "))
    }
}

/// The calls of one run, one after another into the log at `path`, each after
/// the line that says what it sets; then the log's summary lines printed.
fn run_into_log(
    suite: &Suite,
    steps: &[(Call, Step)],
    settings: Settings<'_>,
    path: &Path,
) -> Result<(), String> {
    use std::io::Write;
    let failure = |error: std::io::Error| format!("{}: {error}", path.display());
    let mut log = std::fs::File::create(path).map_err(failure)?;
    let mut has_failed = false;
    for (call, step) in steps {
        writeln!(
            log,
            "==> {}",
            describe_call(suite, call, settings.seed, settings.schedule)
        )
        .map_err(failure)?;
        let status = command_without_modes(step, settings.root)
            .stdout(Stdio::from(log.try_clone().map_err(failure)?))
            .stderr(Stdio::from(log.try_clone().map_err(failure)?))
            .status()
            .map_err(|error| format!("{}: could not start: {error}", step.label))?;
        has_failed |= !status.success();
    }
    let text = std::fs::read_to_string(path).map_err(failure)?;
    let summaries: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("Summary"))
        .map(str::trim)
        .collect();
    let summary = if summaries.is_empty() {
        "no summary".to_string()
    } else {
        summaries.join("\n    ")
    };
    println!("  {}: {summary}", suite.name());
    if has_failed {
        Err(format!("stress {}: {}", suite.name(), path.display()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository_root;

    fn run_named(name: &str) -> &'static StressRun {
        STRESS_RUNS
            .iter()
            .find(|run| run.name == name)
            .expect("a run")
    }

    /// The runs as they are decided: each one's modes, the modes of its
    /// optimized half alone, whether it runs without the JIT, and its
    /// lowerings.
    #[test]
    fn the_stress_group_runs_seven_runs() {
        type Row = (
            &'static str,
            &'static [&'static str],
            &'static [&'static str],
            bool,
            Lowerings,
        );
        const TABLE: [Row; 7] = [
            (
                "moving-code",
                &[
                    "MOVE_OBJECTS",
                    "COLLECT_HEAP",
                    "COLLECT_NURSERY",
                    "COMPACT_CODE",
                    "DISCARD_OPTIMIZED",
                    "FORCE_DEOPTS",
                    "LEAVE_CALLERS",
                    "WIDEN_INSTRUCTIONS",
                    "VERIFY_CACHES",
                ],
                &[],
                false,
                Lowerings::Both,
            ),
            (
                "suspended-frames",
                &[
                    "MOVE_OBJECTS",
                    "COLLECT_HEAP",
                    "COLLECT_NURSERY",
                    "SUSPEND_FRAMES",
                    "OPTIMIZE_EARLY",
                ],
                &["INTERPRET_CALLEES", "LEAVE_CALLERS"],
                false,
                Lowerings::Both,
            ),
            (
                "debugger-pauses",
                &["PAUSE_DEBUGGER", "OPTIMIZE_EARLY"],
                &[],
                false,
                Lowerings::Both,
            ),
            (
                "debugger-steps",
                &["STEP_DEBUGGER"],
                &["CLEAR_CACHES"],
                false,
                Lowerings::Both,
            ),
            (
                "patched-code",
                &["PATCH_STATEMENTS", "WIDEN_INSTRUCTIONS"],
                &[],
                false,
                Lowerings::Both,
            ),
            (
                "tier-changes",
                &[
                    "REENTER_LOOPS",
                    "FORCE_DEOPTS",
                    "EXIT_LOOPS",
                    "COMPILE_EARLY",
                ],
                &[],
                false,
                Lowerings::OptimizedOnly,
            ),
            (
                "interpreter-only",
                &["VERIFY_CACHES"],
                &[],
                true,
                Lowerings::Both,
            ),
        ];
        let runs = STRESS_RUNS.iter().map(|run| {
            (
                run.name,
                run.modes,
                run.optimized_only_modes,
                run.without_jit,
                run.lowerings,
            )
        });
        assert_eq!(runs.collect::<Vec<_>>(), TABLE);
        for group in ["stress", "stress-nightly"] {
            let parts = crate::group(group).expect("a group");
            let labels: Vec<String> = parts.iter().flat_map(crate::part_labels).collect();
            for run in &STRESS_RUNS {
                for label in ["stress", "run-corpus under"] {
                    let label = format!("{label} {}", run.name);
                    assert!(labels.contains(&label), "{group}: {label}");
                }
            }
        }
    }

    /// The modes are the ones the runtime reads, which refuses every other
    /// name, and none is in no run.
    #[test]
    fn every_mode_belongs_to_a_run() {
        assert_eq!(STRESS_MODES, StressMode::ALL.map(StressMode::name));
        for mode in STRESS_MODES {
            assert!(
                STRESS_RUNS
                    .iter()
                    .any(|run| [run.modes, run.optimized_only_modes]
                        .concat()
                        .contains(&mode)),
                "{mode} is in no run"
            );
        }
    }

    /// `ns-runtime` checks that every mode acts beside the others in its run
    /// over a table of its own, which no crate can hand to `xtask`: its text
    /// is compared with the one the runs here would be written as, the nights'
    /// pacings and the constant seed included.
    #[test]
    fn the_runtimes_own_table_says_the_same() {
        let text = crate::checkout::text(
            repository_root().join("crates/ns-runtime/src/interpreter/stress_hold_tests.rs"),
        );
        let written: String = text.split_whitespace().collect();
        let written = written.replace(",]", "]");
        let both_dense = "[(\"optimized\",\"dense\"),(\"reference\",\"dense\")]";
        assert!(written.contains(&format!(
            "constDENSE_AT_NIGHT:[(&str,&str);2]={both_dense};"
        )));
        assert!(written.contains(&format!("(\"thin\",\"{CONSTANT_SEED}\")")));
        let modes = |names: &[&str]| {
            let modes: Vec<String> = names
                .iter()
                .map(|name| {
                    let mode = StressMode::ALL
                        .into_iter()
                        .find(|mode| mode.name() == *name)
                        .expect("a mode");
                    format!("StressMode::{mode:?}")
                })
                .collect();
            modes.join(",")
        };
        let expected: Vec<String> = STRESS_RUNS
            .iter()
            .map(|run| {
                let halves: Vec<String> = Suite::Run(run)
                    .calls(Schedule::Nightly)
                    .iter()
                    .flat_map(|call| {
                        call.half
                            .map_or(vec![Half::Optimized, Half::Reference], |half| vec![half])
                            .into_iter()
                            .map(|half| {
                                format!("(\"{}\",\"{}\")", half.name(), call.pacing.name())
                            })
                    })
                    .collect();
                format!(
                    "Run{{name:\"{}\",modes:&[{}],optimized_only:&[{}],halves:&[{}],interpreted:{},}}",
                    run.name,
                    modes(run.modes),
                    modes(run.optimized_only_modes),
                    halves.join(","),
                    run.without_jit
                )
            })
            .collect();
        let expected = format!("constRUNS:[Run;7]=[{}];", expected.join(","));
        let table = written
            .split_once("constRUNS:")
            .and_then(|(_, rest)| rest.split_once("];"))
            .expect("the table")
            .0;
        assert_eq!(
            format!("constRUNS:{table}];").replace("&DENSE_AT_NIGHT", &format!("&{both_dense}")),
            expected
        );
    }

    /// Two halves that set the same are one call; those that differ in a mode
    /// or at night in the pacing are two, and a pull request's are thin.
    #[test]
    fn a_run_is_one_call_or_one_a_half() {
        let halves = |name: &str, schedule| {
            Suite::Run(run_named(name))
                .calls(schedule)
                .iter()
                .map(|call| (call.half, call.pacing))
                .collect::<Vec<_>>()
        };
        let (optimized, reference) = (Some(Half::Optimized), Some(Half::Reference));
        assert_eq!(
            halves("moving-code", Schedule::PullRequest),
            [(None, Pacing::Thin)]
        );
        assert_eq!(
            halves("moving-code", Schedule::Nightly),
            [(optimized, Pacing::Dense), (reference, Pacing::Thin)]
        );
        assert_eq!(
            halves("suspended-frames", Schedule::Nightly),
            [(optimized, Pacing::Dense), (reference, Pacing::Dense)]
        );
        for run in ["debugger-pauses", "patched-code", "interpreter-only"] {
            assert_eq!(halves(run, Schedule::PullRequest), [(None, Pacing::Thin)]);
            assert_eq!(halves(run, Schedule::Nightly), [(None, Pacing::Dense)]);
        }
        assert_eq!(
            halves("tier-changes", Schedule::Nightly),
            [(optimized, Pacing::Dense)]
        );
        let steps = Suite::Run(run_named("debugger-steps")).calls(Schedule::PullRequest);
        assert_eq!(
            steps.iter().map(|call| &call.modes[..]).collect::<Vec<_>>(),
            [&["STEP_DEBUGGER", "CLEAR_CACHES"][..], &["STEP_DEBUGGER"]]
        );
        assert_eq!(steps[1].half, reference);
        let suspended = Suite::Run(run_named("suspended-frames")).calls(Schedule::PullRequest);
        assert_eq!(
            suspended
                .iter()
                .map(|call| (call.half, call.modes.contains(&"INTERPRET_CALLEES")))
                .collect::<Vec<_>>(),
            [(optimized, true), (reference, false)]
        );
        // What a call sets, all of it.
        assert_eq!(
            Suite::Run(run_named("interpreter-only")).calls(Schedule::PullRequest)[0]
                .environment(7),
            [
                ("NS_NEXT_STRESS_VERIFY_CACHES", "1"),
                ("NS_NEXT_NO_JIT", "1"),
                ("NS_NEXT_STRESS_PACING", "thin"),
                ("NS_NEXT_STRESS_SEED", "7"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
        );
    }

    #[test]
    fn a_half_is_what_its_filterset_says() {
        for name in [
            "a_send::reference",
            "golden::reference::language/block/a",
            "debug_metadata::reference::library/a",
        ] {
            assert!(
                Half::Reference.has(name) && !Half::Optimized.has(name),
                "{name}"
            );
        }
        for name in [
            "a_send::optimized",
            "golden::optimized::language/block/a",
            "compiler::reference::tests::a_block",
            "a_reference",
            "golden::reference::Upper/a",
        ] {
            assert!(
                Half::Optimized.has(name) && !Half::Reference.has(name),
                "{name}"
            );
        }
    }

    /// The tests each run leaves out that another one runs, one assertion a
    /// row of the decision.
    #[test]
    fn each_run_leaves_out_what_it_need_not_run() {
        use Reach::{Compiler, Platform, Runtime};
        // `None` for a test the list does not name: it runs a program.
        let kept_by = |binary: &str, name: &str, listed: Option<&[Reach]>| {
            let test = TestId::new(binary, name);
            let reaches = listed.map(|kinds| kinds.iter().copied().collect::<BTreeSet<_>>());
            STRESS_RUNS
                .iter()
                .filter(|run| {
                    reaches
                        .as_ref()
                        .is_none_or(|reaches| run.listed_tests.keeps(&test, reaches))
                        && LEFT_OUT
                            .iter()
                            .all(|rule| (rule.kept_by)(run) || !rule.tests.contain(&test))
                })
                .map(|run| run.name)
                .collect::<Vec<_>>()
        };
        let every: Vec<&str> = STRESS_RUNS.iter().map(|run| run.name).collect();
        let none: [&str; 0] = [];
        let goldens = "ns-cli::run_goldens";
        assert_eq!(kept_by("ns-runtime::vm", "a_send", None), every);
        assert_eq!(kept_by(goldens, "golden::optimized::a/b", None), every);
        assert_eq!(kept_by("ns-cli::converted_goldens", "a", None), none);
        assert_eq!(
            kept_by(goldens, "golden_with_the_profile::a/b", None),
            ["tier-changes"]
        );
        assert_eq!(
            kept_by(goldens, "golden::stress::OPTIMIZE_EARLY::a/b", None),
            ["debugger-steps", "patched-code", "interpreter-only"]
        );
        assert_eq!(
            kept_by("ns-runtime::number_differential", "a", None),
            ["moving-code", "suspended-frames", "interpreter-only"]
        );
        for name in [
            "an_entry_of_two_stress_modes_runs_with_both_on",
            "an_entry_whose_stress_mode_never_acts_fails",
            "an_entry_of_machine_code_passes_where_none_can_run",
        ] {
            assert_eq!(kept_by(goldens, name, None), none, "{name}");
        }
        let every_mode_acts =
            "interpreter::stress_hold_tests::every_mode_of_a_stress_run_acts_beside_the_others";
        assert_eq!(kept_by("ns-runtime", every_mode_acts, None), none);
        // The tests that run no program.
        assert_eq!(
            kept_by("ns-runtime::heap", "a", Some(&[Runtime])),
            ["moving-code", "patched-code"]
        );
        assert_eq!(
            kept_by("ns-runtime", "jit::optimizing::a", Some(&[Runtime])),
            ["patched-code"]
        );
        assert_eq!(
            kept_by("ns-cli::debug_metadata", "a", Some(&[Runtime])),
            ["patched-code"]
        );
        assert_eq!(
            kept_by(
                "ns-runtime",
                "jit::cross_assembly_tests::a",
                Some(&[Runtime])
            ),
            ["moving-code", "patched-code", "tier-changes"]
        );
        for reaches in [&[Compiler][..], &[Compiler, Platform]] {
            assert_eq!(
                kept_by("ns-runtime::image", "a", Some(reaches)),
                ["patched-code"]
            );
        }
        for reaches in [&[][..], &[Platform]] {
            assert_eq!(kept_by("ns-runtime", "a", Some(reaches)), none);
        }
    }

    /// Each run's step takes the run's own profile of the generated config,
    /// which holds every rule by name, and narrows it to its half.
    #[test]
    fn a_run_takes_the_profile_that_leaves_its_tests_out() {
        let config = Path::new("generated.toml");
        let suite = Suite::Run(run_named("debugger-steps"));
        let calls = suite.calls(Schedule::PullRequest);
        let step = suite_step(&suite, &calls[1], 7, config, 3);
        assert_eq!(step.label, "stress debugger-steps, reference");
        assert_eq!(
            step.arguments,
            [
                "nextest",
                "run",
                "--workspace",
                "--config-file",
                "generated.toml",
                "--profile",
                "stress-debugger-steps",
                "-E",
                REFERENCE_HALVES,
                "--test-threads",
                "3",
                "--no-fail-fast"
            ]
        );
        let archived = archive::from_archive(&step, Path::new("checkout")).expect("a nextest step");
        assert_eq!(archived.environment, step.environment);
        let profiles = profiles();
        assert_eq!(profiles.len(), STRESS_RUNS.len() + 1);
        for run in &STRESS_RUNS {
            let profile = profiles
                .iter()
                .find(|profile| profile.name == profile_of(run))
                .expect("a profile a run");
            for rule in &LEFT_OUT {
                assert_eq!(
                    profile.also.contains(&rule.tests.filterset()),
                    !(rule.kept_by)(run),
                    "{}: {}",
                    run.name,
                    rule.tests.filterset()
                );
            }
        }
    }

    /// Modes set by hand run over every test some run keeps, `debug_metadata`
    /// where the one mode it answers to is among them.
    #[test]
    fn modes_set_by_hand_run_over_the_whole_list() {
        let profile = profiles().pop().expect("a profile");
        assert_eq!(profile.name, MODES_PROFILE);
        assert!(
            !profile
                .also
                .iter()
                .any(|filter| filter.contains("number_differential")
                    || filter.contains("golden_with_the_profile")
                    || filter.contains("OPTIMIZE_EARLY"))
        );
        assert_eq!(profile.also.len(), 5, "{:?}", profile.also);
        let filterset = |name: &str| {
            let suite = Suite::named(name).expect("modes").expect("known ones");
            let calls = suite.calls(Schedule::Nightly);
            assert_eq!(calls.len(), 1);
            assert_eq!((calls[0].half, calls[0].pacing), (None, Pacing::Dense));
            suite.filterset(&calls[0])
        };
        assert_eq!(
            filterset("COMPACT_CODE").as_deref(),
            Some("not (binary_id(=ns-cli::debug_metadata))")
        );
        assert_eq!(filterset("COMPACT_CODE+WIDEN_INSTRUCTIONS"), None);
    }

    /// A list of tests every rule and every run matches one of.
    fn some_tests() -> Vec<TestId> {
        let mut tests: Vec<TestId> = LEFT_OUT
            .iter()
            .map(|rule| match rule.tests {
                Tests::Binary(binary) => TestId::new(binary, "a_test"),
                Tests::Prefix(binary, prefix) => TestId::new(binary, &format!("{prefix}a/b")),
                Tests::Named(binary, name) => TestId::new(binary, name),
            })
            .collect();
        tests.push(TestId::new("ns-runtime::vm", "a_send::optimized"));
        tests.push(TestId::new("ns-runtime::vm", "a_send::reference"));
        tests
    }

    #[test]
    fn a_filter_that_matches_no_test_fails_the_run() {
        let suites = Suite::all();
        let tests = some_tests();
        for schedule in [Schedule::PullRequest, Schedule::Nightly] {
            assert_eq!(check_listed(&suites, schedule, &tests), Ok(()));
        }
        for rule in &LEFT_OUT {
            let without: Vec<TestId> = tests
                .iter()
                .filter(|test| !rule.tests.contain(test))
                .cloned()
                .collect();
            let refusal = check_listed(&suites, Schedule::PullRequest, &without)
                .expect_err("a rule no test answers to");
            assert!(refusal.contains(&rule.tests.filterset()), "{refusal}");
        }
        let without_a_half: Vec<TestId> = tests
            .iter()
            .filter(|test| !test.name.ends_with("::reference"))
            .cloned()
            .collect();
        let refusal = check_listed(&suites, Schedule::PullRequest, &without_a_half)
            .expect_err("no reference half");
        assert_eq!(
            refusal,
            "stress suspended-frames, reference: its filter matches no test\n\
             stress debugger-steps, reference: its filter matches no test"
        );
    }

    #[test]
    fn the_nightly_group_prints_its_seed_and_takes_one_that_is_set() {
        let fresh = || 12_345;
        let drawn = Seed::chosen(Schedule::Nightly, None, fresh).expect("a seed");
        assert_eq!((drawn.value, drawn.origin), (12_345, SeedOrigin::Fresh));
        assert_eq!(
            drawn.describe(),
            "stress seed 12345, drawn for this call; NS_NEXT_STRESS_SEED=12345 repeats it"
        );
        assert_eq!(Seed::chosen(Schedule::Nightly, Some(""), fresh), Ok(drawn));
        for schedule in [Schedule::Nightly, Schedule::PullRequest] {
            let set = Seed::chosen(schedule, Some("99"), fresh).expect("a seed");
            assert_eq!((set.value, set.origin), (99, SeedOrigin::Set));
        }
        let constant = Seed::chosen(Schedule::PullRequest, None, fresh).expect("a seed");
        assert_eq!((constant.value, constant.origin), (7, SeedOrigin::Constant));
        for refused in ["seven", "-1", "+1", " 7", "18446744073709551616"] {
            let refusal = Seed::chosen(Schedule::Nightly, Some(refused), fresh).expect_err(refused);
            assert!(refusal.starts_with("NS_NEXT_STRESS_SEED: `"), "{refusal}");
        }
        assert_ne!(fresh_seed(), fresh_seed());
        // Every call's line says its pacing, its seed and how it is repeated.
        let suite = Suite::Run(run_named("moving-code"));
        let lines: Vec<String> = suite
            .calls(Schedule::Nightly)
            .iter()
            .map(|call| describe_call(&suite, call, 99, Schedule::Nightly))
            .collect();
        assert!(lines[0].starts_with("stress moving-code, optimized: pacing dense, seed 99\n"));
        assert!(lines[1].starts_with("stress moving-code, reference: pacing thin, seed 99\n"));
        for line in &lines {
            assert!(line.contains("NS_NEXT_STRESS_VERIFY_CACHES=1 "), "{line}");
            assert!(
                line.ends_with(
                    "NS_NEXT_STRESS_SEED=99 cargo xtask gates stress-nightly --only \"stress moving-code\""
                ),
                "{line}"
            );
        }
    }

    /// Every run weighed, each at least one thread, the budget the threads
    /// rounded up to a multiple of the runs, the longest the most.
    #[test]
    fn the_stress_runs_share_the_threads_by_their_lengths() {
        let names = STRESS_RUNS.map(|run| run.name);
        assert_eq!(STRESS_RUN_SECONDS.map(|(name, _)| name), names);
        let shares = stress_threads(&names, 24);
        assert_eq!(shares.iter().sum::<usize>(), 28);
        assert!(shares.iter().all(|threads| *threads >= 1));
        let longest = STRESS_RUN_SECONDS
            .iter()
            .enumerate()
            .max_by_key(|(_, (_, seconds))| *seconds)
            .expect("a run")
            .0;
        assert_eq!(shares.iter().max(), Some(&shares[longest]));
        assert_eq!(stress_threads(&names, 1), vec![1; names.len()]);
    }

    /// The corpus runs under every mode of a run, those of its optimized half
    /// among them: each of its lanes runs one lowering in one process group.
    #[test]
    fn the_corpus_runs_under_a_runs_modes() {
        let step = corpus_step(
            &Suite::Run(run_named("debugger-steps")),
            Schedule::Nightly,
            3,
        );
        assert_eq!(step.label, "run-corpus under debugger-steps");
        assert_eq!(
            step.environment,
            [
                ("NS_NEXT_STRESS_STEP_DEBUGGER", "1"),
                ("NS_NEXT_STRESS_CLEAR_CACHES", "1"),
                ("NS_NEXT_STRESS_PACING", "dense"),
                ("NS_NEXT_STRESS_SEED", "3"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
        );
    }

    fn form(run: &str, modes: &str, pacing: &str, seed: &str) -> Form {
        Form {
            run: run.to_string(),
            modes: modes.to_string(),
            pacing: pacing.to_string(),
            seed: seed.to_string(),
            programs: String::new(),
        }
    }

    /// A night fills in no field, whatever the form's defaults are.
    #[test]
    fn a_night_runs_every_run_densely_from_a_fresh_seed() {
        let every = STRESS_RUNS.map(|run| run.name.to_string()).to_vec();
        for form in [Form::default(), form("all", "", "dense", "")] {
            let plan = form.plan(|| 42).expect("a plan");
            assert_eq!(plan.suites, every);
            assert_eq!(plan.schedule, Schedule::Nightly);
            assert_eq!((plan.seed.value, plan.seed.origin), (42, SeedOrigin::Fresh));
            assert!(plan.is_whole);
            assert_eq!(Ok(plan.generated), runtime_programs::night("", 42));
        }
    }

    #[test]
    fn a_form_runs_what_it_names() {
        let outputs = |form: Form| form.plan(|| 42).expect("a plan").outputs();
        let none = "generated-linux=[]\ngenerated-linux-arm=[]\ngenerated-windows=[]\ngenerated-macos=[]\n";
        assert_eq!(
            outputs(form("tier-changes", "", "thin", "7")),
            format!("suites=[\"tier-changes\"]\ngroup=stress\nseed=7\nwhole=false\n{none}")
        );
        // Modes stand in place of the run, and a thin run by hand is given a
        // fresh seed too, not the group's constant one.
        assert_eq!(
            outputs(form("all", "COMPACT_CODE+DISCARD_OPTIMIZED", "thin", "")),
            format!(
                "suites=[\"COMPACT_CODE+DISCARD_OPTIMIZED\"]\ngroup=stress\nseed=42\nwhole=false\n{none}"
            )
        );
        // The generated programs alone, whose seed is the run's.
        let mut alone = form("generated", "", "dense", "7");
        alone.programs = "1".to_string();
        let alone = outputs(alone);
        assert!(
            alone.starts_with(
                "suites=[]\ngroup=stress-nightly\nseed=7\nwhole=false\n\
                 generated-linux=[{\"group\":\"generated-debug\",\"programs\":\"1\",\"seed\":\"7\","
            ),
            "{alone}"
        );
        // Each name is one the group takes.
        for run in STRESS_RUNS.map(|run| run.name) {
            let plan = form(run, "", "dense", "").plan(|| 42).expect("a plan");
            assert_eq!(plan.suites, [run]);
            assert!(!plan.is_whole && plan.generated.iter().all(|(_, jobs)| jobs == "[]"));
        }
    }

    #[test]
    fn a_form_filled_in_wrongly_is_refused() {
        for (form, says) in [
            (
                form("moving", "", "dense", ""),
                "no stress run `moving`: all, generated, moving-code",
            ),
            (
                form("all", "ZONE", "dense", ""),
                "no stress mode `ZONE` in `ZONE`",
            ),
            (
                form("all", "COMPACT_CODE, EXIT_LOOPS", "", ""),
                "no stress mode",
            ),
            (
                form("all", "COMPACT_CODE\nseed=1", "", ""),
                "no stress mode",
            ),
            (form("all", "$(id)", "", ""), "no stress mode"),
            (
                form("all", "moving-code", "", ""),
                "no stress mode `moving-code`",
            ),
            (
                form("all", "", "slow", ""),
                "no pacing `slow`: dense or thin",
            ),
            (form("all", "", "dense", "seven"), "`seven` is no seed"),
            (form("all", "", "dense", "7 "), "`7 ` is no seed"),
            (form("all", "", "dense", "-7"), "`-7` is no seed"),
        ] {
            let refusal = form.plan(|| 42).expect_err(says);
            assert!(refusal.contains(says), "{refusal}");
        }
    }

    /// Whether the test's source has `tests`: a listed test answers to it, or,
    /// for one that runs a program and stands in no list, its file and its name.
    fn exists(tests: Tests, listed: &unreached::Reaches) -> bool {
        if listed.keys().any(|test| tests.contain(test)) {
            return true;
        }
        let (binary, name) = match tests {
            Tests::Binary(binary) => (binary, ""),
            Tests::Prefix(binary, name) | Tests::Named(binary, name) => (binary, name),
        };
        let package = crate::repository_root()
            .join("crates")
            .join(binary.split("::").next().expect("a package"));
        // A trial's name is a string of its harness; a unit test's is its
        // module's path and its function.
        let (file, needle) = match binary.split_once("::") {
            Some((_, file)) => {
                // The harness writes a stress entry's modes after its prefix.
                let needle = name
                    .strip_suffix("OPTIMIZE_EARLY::")
                    .unwrap_or(name)
                    .to_string();
                (package.join("tests").join(format!("{file}.rs")), needle)
            }
            None => {
                let (module, function) = name.rsplit_once("::").expect("a module's test");
                let file = format!("{}.rs", module.replace("::", "/"));
                (package.join("src").join(file), format!("fn {function}("))
            }
        };
        file.is_file() && crate::checkout::text(file).contains(&needle)
    }

    /// A rename leaves no name of a filter behind: a prefix that answers to
    /// nothing would take tests out of a run, or put them back, and no run would
    /// fail.
    #[test]
    fn every_name_a_filter_holds_is_a_tests() {
        let text = crate::checkout::text(crate::repository_root().join(unreached::LIST));
        let listed = unreached::parse_list(&text).expect("a list");
        // These pick among listed tests.
        for tests in [DEBUG_METADATA, OPTIMIZERS, CROSS_ASSEMBLY] {
            assert!(
                listed.keys().any(|test| tests.contain(test)),
                "no listed test answers to {}",
                tests.filterset()
            );
        }
        for rule in &LEFT_OUT {
            assert!(
                exists(rule.tests, &listed),
                "no test answers to {}",
                rule.tests.filterset()
            );
        }
        // The halves, by a golden's name and a check's.
        for half in [Half::Optimized, Half::Reference] {
            assert!(
                listed
                    .keys()
                    .any(|test| { DEBUG_METADATA.contain(test) && half.has(&test.name) })
            );
        }
        assert!(!exists(
            Tests::Named("ns-runtime", "interpreter::stress_hold_tests::renamed"),
            &listed
        ));
        assert!(!exists(Tests::Binary("ns-runtime::renamed"), &listed));
        assert!(!exists(
            Tests::Prefix("ns-cli::run_goldens", "renamed::"),
            &listed
        ));
    }

    /// The summary's command fills in the form as the job's steps ran.
    #[test]
    fn a_summary_line_repeats_its_job() {
        let runner = |system: &str, architecture: &str, branch: &str| Runner {
            system: system.to_string(),
            architecture: architecture.to_string(),
            branch: branch.to_string(),
            commit: "0123abcd".to_string(),
        };
        let suite = Suite::Run(run_named("moving-code"));
        assert_eq!(
            summary_line(
                "stress moving-code, reference",
                &suite,
                Pacing::Thin,
                (Schedule::Nightly, 99),
                &runner("Linux", "ARM64", "feature/frames")
            ),
            "- stress moving-code, reference (ubuntu-24.04-arm) at 0123abcd: pacing thin, seed 99; \
             repeated, on a branch that stands at that commit, by `gh workflow run stress.yml --ref feature/frames -f os=ubuntu-24.04-arm \
             -f run=moving-code -f pacing=dense -f seed=99`\n"
        );
        let modes = Suite::Modes(vec!["COMPACT_CODE", "EXIT_LOOPS"]);
        let line = summary_line(
            "run-corpus",
            &modes,
            Pacing::Thin,
            (Schedule::PullRequest, 7),
            &runner("Windows", "X64", "a`$(id)`"),
        );
        assert!(line.contains(
            "--ref <branch> -f os=windows-latest -f modes=COMPACT_CODE+EXIT_LOOPS -f pacing=thin -f seed=7"
        ), "{line}");
        for (system, architecture, label) in [
            ("Linux", "X64", "ubuntu-latest"),
            ("macOS", "ARM64", "macos-latest"),
        ] {
            assert_eq!(runner(system, architecture, "master").label(), label);
        }
    }
}
