use std::path::Path;
use std::process::Command;

use libtest_mimic::{Arguments, Failed, Trial};
use ns_runtime::StressMode;

mod common;

/// Both lowerings: the optimized one every program runs under, and the
/// reference lowering it is checked against (`docs/design/compiler.md`, "The
/// reference lowering"). Each must produce the recorded answer.
const LOWERINGS: [&str; 2] = ["optimized", "reference"];

/// One test per golden, named by its path below `goldens/`, so that `cargo
/// test` reports each golden on a line of its own, every failure rather than
/// the first, and runs one or a family by name (`cargo nextest run -p ns-cli --test
/// run_goldens lazy`). libtest's own harness cannot make a test per file it
/// finds at run time, which is why this binary is `harness = false`
/// (`libtest-mimic`). Each golden is a separate process run, so the trials
/// run in parallel like any other tests.
fn main() {
    let arguments = Arguments::from_args();
    let mut trials = vec![
        Trial::test(
            "the_golden_walk_finds_what_a_status_call_per_entry_finds",
            the_golden_walk_finds_what_a_status_call_per_entry_finds,
        ),
        Trial::test(
            "a_filter_builds_every_trial_libtest_mimic_selects_and_no_prefix",
            a_filter_builds_every_trial_libtest_mimic_selects_and_no_prefix,
        ),
        Trial::test(
            "the_guards_on_skipped_refuse_what_they_promise_to",
            the_guards_on_skipped_refuse_what_they_promise_to,
        ),
        Trial::test(
            "every_golden_is_a_complete_pair",
            every_golden_is_a_complete_pair,
        ),
        Trial::test(
            "a_golden_may_name_the_rules_it_checks",
            a_golden_may_name_the_rules_it_checks,
        ),
        Trial::test(
            "a_golden_may_name_the_stress_modes_it_is_written_for",
            a_golden_may_name_the_stress_modes_it_is_written_for,
        ),
        Trial::test(
            "every_golden_of_the_optimizer_names_optimize_early",
            every_golden_of_the_optimizer_names_optimize_early,
        ),
        Trial::test(
            "a_stress_mode_of_the_environment_leaves_optimize_early_alone",
            a_stress_mode_of_the_environment_leaves_optimize_early_alone,
        ),
    ];
    if cfg!(debug_assertions) {
        trials.push(Trial::test(
            "an_entry_of_two_stress_modes_runs_with_both_on",
            an_entry_of_two_stress_modes_runs_with_both_on,
        ));
        trials.push(Trial::test(
            "an_entry_whose_stress_mode_never_acts_fails",
            an_entry_whose_stress_mode_never_acts_fails,
        ));
        trials.push(Trial::test(
            "an_entry_of_machine_code_passes_where_none_can_run",
            an_entry_of_machine_code_passes_where_none_can_run,
        ));
    }
    for source in common::golden_programs() {
        let name = common::golden_name(&source);
        // A golden's `.toml` is read only when a trial of it can be selected,
        // so that a run of one golden by name reads one file.
        let names = [
            format!("golden::optimized::{name}"),
            format!("golden::reference::{name}"),
            format!("golden_with_a_two_entry_global_cache::{name}"),
            format!("golden_with_the_profile::{name}"),
        ];
        if !common::any_selected(&arguments, names.iter().map(String::as_str))
            && !may_select_a_stress_run(&arguments, &name)
        {
            continue;
        }
        let expectation = common::expectation_of(&source);
        // A skipped golden is a recorded intention, not a failure: it is
        // listed as ignored, and `cargo nextest run --run-ignored all` runs it to see
        // whether the gap it records has closed.
        let skipped = expectation.skipped().is_some();
        // One trial per lowering, so nextest runs the two in parallel instead
        // of one trial running both in sequence.
        for lowering in LOWERINGS {
            let checked = source.clone();
            trials.push(
                Trial::test(format!("golden::{lowering}::{name}"), move || {
                    matches_under_one_lowering(&checked, lowering)
                })
                .with_ignored_flag(skipped),
            );
        }
        // Under the optimized lowering alone, the one machine code and the
        // profile's counts follow: the reference lowering's run counts
        // the same way and adds nothing the profile could change.
        let profiled = source.clone();
        let trial_name = name.clone();
        trials.push(
            Trial::test(format!("golden_with_the_profile::{name}"), move || {
                matches_with_the_profile(&profiled, &trial_name)
            })
            .with_ignored_flag(skipped),
        );
        if cfg!(debug_assertions) {
            // Only a debug build has the stress modes.
            if !expectation.stress_modes.is_empty() {
                let environment = Environment::of_this_process();
                for entry in environment.entries_to_run(&expectation.stress_modes) {
                    let checked = source.clone();
                    let environment = environment.clone();
                    trials.push(
                        Trial::test(
                            format!("golden::stress::{}::{name}", entry.name()),
                            move || {
                                matches_under_stress(&checked, &entry, &environment)
                                    .map_err(Failed::from)
                            },
                        )
                        .with_ignored_flag(skipped),
                    );
                }
            }
            trials.push(
                Trial::test(
                    format!("golden_with_a_two_entry_global_cache::{name}"),
                    move || matches_with_a_two_entry_global_cache(&source),
                )
                .with_ignored_flag(skipped),
            );
        }
    }
    libtest_mimic::run(&arguments, trials).exit();
}

/// A golden's exit status, stdout and stderr match its recorded
/// `Expectation` exactly -- every byte, the final newline included -- under
/// `lowering`.
///
/// The run also reports its collector's statistics, which this takes out
/// of stderr before the comparison and holds to
/// `common::no_program_reaches_a_table_limit`: no golden reaches a table's
/// growth limit, checked without a run of its own.
fn matches_under_one_lowering(source: &Path, lowering: &str) -> Result<(), Failed> {
    let expectation = common::expectation_of(source);
    let mut output = common::target_command(env!("CARGO_BIN_EXE_ns-next"))
        .arg("run")
        .arg(source)
        .arg("--lowering")
        .arg(lowering)
        .arg("--collector-statistics")
        .args(common::program_arguments(source))
        .output()
        .map_err(|error| format!("run ns-next: {error}"))?;
    let statistics = common::take_collector_statistics(&mut output);
    common::compare(
        &output,
        &expectation,
        &format!("under the {lowering} lowering"),
    )?;
    if let Some(statistics) = common::require_collector_statistics(statistics, &expectation)? {
        common::no_program_reaches_a_table_limit(&statistics, &expectation)?;
    }
    Ok(())
}

/// A golden's exit status, stdout and stderr are its recorded
/// `Expectation` with the trace's `profile` category on, written into a
/// trace file of its own: counting what leaves machine code and every
/// send the interpreter makes changes nothing the program does
/// (`r[vm.machine.tracing-changes-nothing]`), under every stress mode the
/// suite runs in. The file of every program that ran holds the profile's
/// counts, so that a category that silently counted nothing would fail
/// here too.
fn matches_with_the_profile(source: &Path, name: &str) -> Result<(), Failed> {
    let expectation = common::expectation_of(source);
    let directory = common::ScratchDirectory::new(&format!("profile-{}", name.replace('/', "-")));
    let trace = directory.join("profile.trace");
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next"))
        .arg("run")
        .arg(source)
        .arg("--trace=profile")
        .arg(format!("--trace-file={}", trace.display()))
        .args(common::program_arguments(source))
        .output()
        .map_err(|error| format!("run ns-next: {error}"))?;
    common::compare(&output, &expectation, "with the profile")?;
    // A program the resolver refuses never runs, and no trace file is
    // made for it.
    if String::from_utf8_lossy(&output.stderr).starts_with("resolve error:") {
        return Ok(());
    }
    let records = std::fs::read_to_string(&trace)
        .map_err(|error| format!("read the trace file {}: {error}", trace.display()))?;
    if !records
        .lines()
        .any(|line| line.contains("\"category\":\"profile\""))
    {
        return Err(format!(
            "the trace file holds no count of the profile's:
{records}"
        )
        .into());
    }
    Ok(())
}

/// Whether a run of `arguments` could select one of `name`'s runs under its
/// stress modes, which only its `.toml` names: under `--exact`, as nextest runs
/// each test, only where the filter is such a run's name, so that a run of
/// another golden still reads one file.
fn may_select_a_stress_run(arguments: &Arguments, name: &str) -> bool {
    if !cfg!(debug_assertions) {
        return false;
    }
    match &arguments.filter {
        Some(filter) if arguments.exact => filter
            .strip_prefix("golden::stress::")
            .and_then(|rest| rest.split_once("::"))
            .is_some_and(|(_, filtered)| filtered == name),
        _ => true,
    }
}

/// What this process's environment sets for every program the suite runs.
#[derive(Clone, Default)]
struct Environment {
    /// The stress modes it switches on.
    modes: Vec<StressMode>,
    /// Whether it sets `NS_NEXT_NO_JIT`.
    interpreted: bool,
}

impl Environment {
    /// Reads the modes' variables itself, a mode on where its variable is
    /// neither empty nor `0`: `StressMode::is_on_in_environment` would record
    /// this process as reaching the runtime (`ns_memory::reach`), and the
    /// record of a golden whose child lost its own would look complete.
    fn of_this_process() -> Environment {
        let is_on = |mode: &StressMode| {
            std::env::var_os(mode.variable()).is_some_and(|value| !value.is_empty() && value != "0")
        };
        Environment {
            modes: StressMode::ALL.into_iter().filter(is_on).collect(),
            interpreted: std::env::var_os("NS_NEXT_NO_JIT").is_some_and(|value| value == "1"),
        }
    }

    /// Whether it changes how every program of the suite runs, as in a stress
    /// run (`docs/design/README.md`, "Gates").
    fn is_a_stress_run(&self) -> bool {
        self.interpreted || !self.modes.is_empty()
    }

    /// Which of a golden's `entries` run in this environment: all of them in
    /// a plain one. A stress run has modes of its own, which no entry was
    /// written to go with, so there only an entry of `OPTIMIZE_EARLY` alone
    /// runs, and none where the run switches that mode on already.
    fn entries_to_run(&self, entries: &[common::StressEntry]) -> Vec<common::StressEntry> {
        let optimizes_early = self
            .modes
            .iter()
            .any(|mode| *mode == StressMode::OptimizeEarly || mode.implies_optimize_early());
        entries
            .iter()
            .filter(|entry| {
                !self.is_a_stress_run()
                    || (!optimizes_early && entry.modes == [StressMode::OptimizeEarly])
            })
            .cloned()
            .collect()
    }
}

/// A golden answers alike under the stress modes of one `entry` of its
/// `.toml`, all on at once: what it is written for is forced on it, and it is
/// held to the interpreter's recorded outcome. Under the optimized lowering
/// alone, whose instructions every tier runs.
///
/// Each of the modes must have acted, or the run fails naming it: one that
/// never did would prove nothing. A mode that acts on machine code alone is
/// asked for nothing where the program says that it had none
/// (`--stress-statistics`): in a build without a JIT, or under a strict shadow
/// stack.
///
/// The modes are the child process's, since two of them are decided per
/// process. In a plain `environment` the child is given no other mode and
/// neither a pacing nor a seed, so that it runs alike whatever seed is set.
fn matches_under_stress(
    source: &Path,
    entry: &common::StressEntry,
    environment: &Environment,
) -> Result<(), String> {
    acts_and_answers_alike(stress_command(source, entry, environment), source, entry)
}

/// The command that runs `source` under the modes of `entry`.
fn stress_command(
    source: &Path,
    entry: &common::StressEntry,
    environment: &Environment,
) -> Command {
    let mut command = common::target_command(env!("CARGO_BIN_EXE_ns-next"));
    if !environment.is_a_stress_run() {
        for mode in StressMode::ALL {
            command.env_remove(mode.variable());
        }
        for variable in [
            "NS_NEXT_STRESS_PACING",
            "NS_NEXT_STRESS_SEED",
            "NS_NEXT_NO_JIT",
        ] {
            command.env_remove(variable);
        }
    }
    for mode in &entry.modes {
        command.env(mode.variable(), "1");
    }
    command
        .arg("run")
        .arg(source)
        .arg("--stress-statistics")
        .args(common::program_arguments(source));
    command
}

/// `matches_under_stress` for the `command` made for `source` and `entry`.
fn acts_and_answers_alike(
    mut command: Command,
    source: &Path,
    entry: &common::StressEntry,
) -> Result<(), String> {
    let expectation = common::expectation_of(source);
    let mut output = command
        .output()
        .map_err(|error| format!("run ns-next: {error}"))?;
    let statistics = common::take_stress_statistics(&mut output);
    let machine_code = !statistics
        .as_ref()
        .is_some_and(|line| line.starts_with("stress: without machine code, "));
    if !machine_code {
        common::take_jit_warning(&mut output);
    }
    let condition = format!("under the stress modes {}", entry.name());
    common::compare(&output, &expectation, &condition)?;
    let statistics =
        statistics.ok_or_else(|| "the run printed no `--stress-statistics` line".to_string())?;
    let idle: Vec<&str> = entry
        .modes
        .iter()
        .filter(|mode| machine_code || !mode.needs_machine_code())
        .map(|mode| mode.name())
        .filter(|name| !acted(&statistics, name))
        .collect();
    if idle.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} never acted {condition}, so the run proves nothing of it: {statistics}",
        idle.join(" and ")
    ))
}

/// Whether the line `--stress-statistics` printed counts a turn of `mode`.
fn acted(statistics: &str, mode: &str) -> bool {
    statistics
        .trim_start_matches("stress: ")
        .trim_start_matches("without machine code, ")
        .split(", ")
        .filter_map(|count| count.strip_suffix(" times")?.split_once(" acted "))
        .any(|(name, times)| name == mode && times != "0")
}

/// A golden answers alike when the global cache is one two-slot group, so
/// that every insert contends for the same group
/// (`NS_NEXT_GLOBAL_CACHE_ENTRIES`, read by debug builds only). Only the
/// nextest profile `caches` runs these trials, a job of its own on a pull
/// request that changes the runtime.
fn matches_with_a_two_entry_global_cache(source: &Path) -> Result<(), Failed> {
    let expectation = common::expectation_of(source);
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next"))
        .arg("run")
        .arg(source)
        .args(common::program_arguments(source))
        .env("NS_NEXT_GLOBAL_CACHE_ENTRIES", "2")
        .output()
        .map_err(|error| format!("run ns-next: {error}"))?;
    common::compare(&output, &expectation, "with a two-entry global cache").map_err(Failed::from)
}

/// A golden names the specification's rules it checks on one `rules` line,
/// which `cargo xtask spec` reads and the run ignores; a misspelled key is
/// refused like every unknown one, so a reference never silently vanishes.
fn a_golden_may_name_the_rules_it_checks() -> Result<(), Failed> {
    let expectation = toml::from_str::<common::Expectation>(
        "stdout = \"1\\n\"\nrules = [\"syntax.outer.alone\"]\n",
    )
    .map_err(|error| Failed::from(error.to_string()))?;
    assert_eq!(expectation.rules, ["syntax.outer.alone"]);
    assert_eq!(expectation.stdout, "1\n");
    let refused = toml::from_str::<common::Expectation>("rule = [\"syntax.outer.alone\"]\n");
    assert!(refused.is_err(), "`rule` is no key of an expectation");
    Ok(())
}

/// A golden names the stress modes it is written for on one `stress_modes`
/// line, an entry a mode or several joined by `+`. What names no run, or one
/// run twice, is refused with the file's name: a golden would otherwise lose
/// the run it is written for unseen.
fn a_golden_may_name_the_stress_modes_it_is_written_for() -> Result<(), Failed> {
    let directory = common::ScratchDirectory::new("stress-modes");
    let source = directory.join("named.ns");
    let record = |stress_modes: &str| {
        std::fs::write(
            source.with_extension("toml"),
            format!("stress_modes = {stress_modes}\n"),
        )
        .expect("write expectation");
    };
    record(r#"["FORCE_DEOPTS", "COMPACT_CODE+DISCARD_OPTIMIZED"]"#);
    let entries = common::expectation_of(&source).stress_modes;
    let names: Vec<String> = entries.iter().map(common::StressEntry::name).collect();
    assert_eq!(names, ["FORCE_DEOPTS", "COMPACT_CODE+DISCARD_OPTIMIZED"]);
    assert_eq!(
        entries[1].modes,
        [StressMode::CompactCode, StressMode::DiscardOptimized]
    );

    let refused = [
        (r#"["DEOPT"]"#, "`DEOPT`"),
        (r#"["COMPACT_CODE + FORCE_DEOPTS"]"#, "`COMPACT_CODE `"),
        (r#"["COMPACT_CODE+"]"#, "``"),
        (
            r#"["MOVE_OBJECTS+MOVE_OBJECTS"]"#,
            "names MOVE_OBJECTS twice",
        ),
        (r#"["EXIT_LOOPS", "EXIT_LOOPS"]"#, "`EXIT_LOOPS`"),
        (
            r#"["COMPACT_CODE+FORCE_DEOPTS", "FORCE_DEOPTS+COMPACT_CODE"]"#,
            "`FORCE_DEOPTS+COMPACT_CODE`",
        ),
        // `FORCE_DEOPTS` switches `OPTIMIZE_EARLY` on itself.
        (
            r#"["FORCE_DEOPTS", "FORCE_DEOPTS+OPTIMIZE_EARLY"]"#,
            "`FORCE_DEOPTS+OPTIMIZE_EARLY`",
        ),
        (r#"[""]"#, "is empty"),
        ("[]", "is empty"),
    ];
    // Each refusal is a panic, as a blank `skipped`'s is below.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let answers = refused.map(|(stress_modes, _)| {
        record(stress_modes);
        std::panic::catch_unwind(|| common::expectation_of(&source))
            .err()
            .and_then(|panic| panic.downcast::<String>().ok())
    });
    std::panic::set_hook(hook);
    for ((stress_modes, reason), answer) in refused.iter().zip(answers) {
        let answer = answer.unwrap_or_else(|| panic!("{stress_modes} must be refused"));
        assert!(
            answer.contains(reason) && answer.contains("named.toml"),
            "{stress_modes} is refused with {answer}"
        );
    }
    Ok(())
}

/// Every golden under `goldens/runtime/optimizer/` is a program for the
/// optimizing compiler, so it names the mode that asks for every body's
/// optimization at its first spend: a new one cannot lose that run by leaving
/// the key out.
fn every_golden_of_the_optimizer_names_optimize_early() -> Result<(), Failed> {
    let goldens: Vec<_> = common::golden_programs()
        .into_iter()
        .filter(|source| common::golden_name(source).starts_with("runtime/optimizer/"))
        .collect();
    assert!(!goldens.is_empty(), "no golden lies in runtime/optimizer/");
    let without: Vec<String> = goldens
        .iter()
        .filter(|source| {
            !common::expectation_of(source)
                .stress_modes
                .iter()
                .any(|entry| entry.modes == [StressMode::OptimizeEarly])
        })
        .map(|source| common::golden_name(source))
        .collect();
    assert!(
        without.is_empty(),
        "these name no entry `OPTIMIZE_EARLY` in `stress_modes`: {without:?}"
    );
    Ok(())
}

/// A stress run of the suite runs of a golden's entries `OPTIMIZE_EARLY` alone,
/// and not even that where the run has the mode on or implies it; a plain run
/// runs them all.
fn a_stress_mode_of_the_environment_leaves_optimize_early_alone() -> Result<(), Failed> {
    let entries = [
        "OPTIMIZE_EARLY",
        "COLLECT_HEAP+OPTIMIZE_EARLY",
        "EXIT_LOOPS",
    ]
    .map(|entry| common::StressEntry::try_from(entry.to_string()).expect("an entry"));
    let run = |modes: &[StressMode], interpreted| {
        let environment = Environment {
            modes: modes.to_vec(),
            interpreted,
        };
        environment
            .entries_to_run(&entries)
            .iter()
            .map(common::StressEntry::name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        run(&[], false),
        entries.each_ref().map(|entry| entry.name())
    );
    assert_eq!(run(&[], true), ["OPTIMIZE_EARLY"]);
    for mode in StressMode::ALL {
        let expected: &[&str] = match mode {
            StressMode::OptimizeEarly
            | StressMode::ForceDeopts
            | StressMode::DiscardOptimized
            | StressMode::ReenterLoops
            | StressMode::LeaveCallers => &[],
            _ => &["OPTIMIZE_EARLY"],
        };
        assert_eq!(run(&[mode], false), expected, "{mode:?}");
    }
    Ok(())
}

/// The golden the harness's own runs under a stress mode take: it installs
/// nothing, so that `VERIFY_CACHES` has nothing to check.
const WITHOUT_AN_INSTALL: &str = "runtime/optimizer/counting_loop";

/// Both modes of an entry are on in its one run: one of them alone would leave
/// the other's count at 0 and fail it.
fn an_entry_of_two_stress_modes_runs_with_both_on() -> Result<(), Failed> {
    let entry = common::StressEntry::try_from("COLLECT_NURSERY+WIDEN_INSTRUCTIONS".to_string())?;
    matches_under_stress(
        &common::golden(WITHOUT_AN_INSTALL),
        &entry,
        &Environment::default(),
    )
    .map_err(Failed::from)
}

/// An entry's run whose mode has nothing to act on fails and names the mode,
/// though the outcome is the recorded one.
fn an_entry_whose_stress_mode_never_acts_fails() -> Result<(), Failed> {
    let entry = common::StressEntry::try_from("COLLECT_NURSERY+VERIFY_CACHES".to_string())?;
    let refusal = matches_under_stress(
        &common::golden(WITHOUT_AN_INSTALL),
        &entry,
        &Environment::default(),
    )
    .expect_err("`VERIFY_CACHES` has no install to check");
    assert!(
        refusal.starts_with("VERIFY_CACHES never acted"),
        "{refusal}"
    );
    Ok(())
}

/// Where a process runs no machine code, a mode of machine code never acts,
/// which is no defect of the golden's: the program says so on its line, and
/// only a mode the interpreter runs under too is still held to having acted.
/// The strict shadow stack is simulated in the child.
fn an_entry_of_machine_code_passes_where_none_can_run() -> Result<(), Failed> {
    let run = |entry: &str| -> Result<(), String> {
        let source = common::golden(WITHOUT_AN_INSTALL);
        let entry = common::StressEntry::try_from(entry.to_string())?;
        let mut command = stress_command(&source, &entry, &Environment::default());
        command.env("NS_NEXT_SIMULATE_STRICT_SHADOW_STACK", "1");
        acts_and_answers_alike(command, &source, &entry)
    };
    run("FORCE_DEOPTS+COLLECT_NURSERY")?;
    let refusal = run("FORCE_DEOPTS+VERIFY_CACHES").expect_err("no install to check");
    assert!(
        refusal.starts_with("VERIFY_CACHES never acted"),
        "{refusal}"
    );
    Ok(())
}

/// The two guards on `skipped` itself, which nothing else exercises. Either
/// failure would take a golden out of a sweep without saying so: a reason
/// left blank in a hurry leaves nothing behind that says what would switch
/// the golden back on, and a misspelled key would be ignored rather than
/// refused, so an expectation would quietly stop being checked.
fn the_guards_on_skipped_refuse_what_they_promise_to() -> Result<(), Failed> {
    let refused = toml::from_str::<common::Expectation>(
        "statuss = 1
",
    );
    assert!(
        refused.is_err(),
        "an unknown key must be refused, not ignored"
    );

    let directory = common::ScratchDirectory::new("blank-skip-reason");
    let source = directory.join("blank.ns");
    std::fs::write(&source, "").expect("write source");
    std::fs::write(
        source.with_extension("toml"),
        "skipped = \"   \"
",
    )
    .expect("write expectation");
    // The refusal is a panic, and its message would otherwise be printed by
    // the default hook and read as a failure of this test.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let refused = std::panic::catch_unwind(|| common::expectation_of(&source));
    std::panic::set_hook(hook);
    assert!(refused.is_err(), "a blank `skipped` must be refused");
    Ok(())
}

/// Every golden is a pair, checked in both directions. The floor this
/// replaced counted what the walk found, which cannot detect the thing it
/// was there to detect: a golden that stops being discovered because it was
/// renamed, moved or given another extension. An orphan on either side is
/// exactly that event, and it fails here.
fn every_golden_is_a_complete_pair() -> Result<(), Failed> {
    let mut missing_expectation = Vec::new();
    for source in common::golden_programs() {
        let expectation = source.with_extension("toml");
        if !expectation.exists() {
            missing_expectation.push(source.display().to_string());
        }
    }
    let mut orphaned_expectation = Vec::new();
    for path in common::golden_files("toml") {
        if !path.with_extension("ns").exists()
            && !path.with_extension("").join(common::PROJECT_FILE).exists()
        {
            orphaned_expectation.push(path.display().to_string());
        }
    }
    if missing_expectation.is_empty() && orphaned_expectation.is_empty() {
        return Ok(());
    }
    Err(format!(
        "goldens without an expectation: {missing_expectation:?}; \
         expectations without a golden: {orphaned_expectation:?}"
    )
    .into())
}

/// The goldens as the walk found them before it took each entry's kind from
/// the listing: a status call per entry, one walk for the sources and one for
/// the expectations. The one walk must find exactly these, in the same order.
fn the_golden_walk_finds_what_a_status_call_per_entry_finds() -> Result<(), Failed> {
    fn entries(directory: &Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(directory)
            .expect("read a goldens directory")
            .map(|entry| entry.expect("a directory entry").path())
            .collect()
    }
    fn walk(directory: &Path, extension: &str, files: &mut Vec<std::path::PathBuf>) {
        let found = entries(directory);
        let is_category = found.iter().any(|entry| entry.is_file());
        for path in found {
            if path.is_file() {
                if path.extension().and_then(|found| found.to_str()) == Some(extension) {
                    files.push(path);
                }
            } else if !is_category {
                walk(&path, extension, files);
            }
        }
    }
    fn files_with(extension: &str) -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        for entry in entries(&common::goldens_root()) {
            walk(&entry, extension, &mut files);
        }
        files.sort();
        files
    }
    for extension in ["ns", "toml"] {
        assert_eq!(common::golden_files(extension), files_with(extension));
    }
    let categories: std::collections::BTreeSet<std::path::PathBuf> = files_with("toml")
        .iter()
        .filter_map(|expectation| expectation.parent().map(Path::to_path_buf))
        .collect();
    let mut projects: Vec<std::path::PathBuf> = categories
        .iter()
        .flat_map(|category| entries(category))
        .filter(|entry| entry.is_dir() && entry.join(common::PROJECT_FILE).is_file())
        .collect();
    projects.sort();
    assert_eq!(common::golden_projects(), projects);
    let mut programs = files_with("ns");
    programs.extend(projects);
    programs.sort();
    assert_eq!(common::golden_programs(), programs);
    Ok(())
}

/// A harness builds a golden's trials only when `any_selected` says one can
/// be selected, so the answer must hold every trial libtest-mimic's own
/// selection takes -- under `--exact`, where a name that is the prefix of
/// another's selects only itself, and under a plain filter, which matches
/// anywhere in the name, a `--skip` and `--ignored` included.
fn a_filter_builds_every_trial_libtest_mimic_selects_and_no_prefix() -> Result<(), Failed> {
    let names = [
        "golden::optimized::language/a/b",
        "golden::optimized::language/a/bc",
        "golden::optimized::language/a",
        "golden::reference::language/a/b",
        "golden_with_a_two_entry_global_cache::language/a/b",
    ];
    let filters = [
        None,
        Some(names[0]),
        Some(names[2]),
        Some("a/b"),
        Some("optimized"),
        Some("nonexistent"),
    ];
    for filter in filters {
        for exact in [false, true] {
            for skip in [None, Some(names[1]), Some("reference")] {
                for ignored in [false, true] {
                    let arguments = Arguments {
                        filter: filter.map(str::to_owned),
                        exact,
                        skip: skip.map(str::to_owned).into_iter().collect(),
                        ignored,
                        ..Arguments::default()
                    };
                    for name in names {
                        let selected_by_the_run = !arguments
                            .is_filtered_out(&Trial::test(name, || Ok(())).with_ignored_flag(true));
                        if selected_by_the_run {
                            assert!(
                                common::any_selected(&arguments, [name]),
                                "{name} is selected by {arguments:?} but not built"
                            );
                        }
                    }
                }
            }
        }
    }
    let exact = |filter: &str| Arguments {
        filter: Some(filter.to_owned()),
        exact: true,
        ..Arguments::default()
    };
    let only = exact(names[2]);
    assert!(common::any_selected(&only, [names[2]]));
    assert!(!common::any_selected(
        &only,
        [names[0], names[1], names[3], names[4]]
    ));
    assert!(!common::any_selected(&exact("language/a"), names));
    // A run under a stress mode is named by the golden's `.toml` alone, so
    // the question is asked of the golden, by its whole name.
    if cfg!(debug_assertions) {
        let stress_run = exact("golden::stress::EXIT_LOOPS+FORCE_DEOPTS::language/a/b");
        assert!(may_select_a_stress_run(&stress_run, "language/a/b"));
        assert!(!may_select_a_stress_run(&stress_run, "a/b"));
        assert!(!may_select_a_stress_run(&stress_run, "language/a"));
        assert!(!may_select_a_stress_run(&only, "language/a"));
        assert!(may_select_a_stress_run(&Arguments::default(), "language/a"));
    }
    Ok(())
}
