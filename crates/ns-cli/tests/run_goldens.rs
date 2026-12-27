use ns_runtime::StressMode;
use std::path::Path;

use libtest_mimic::{Arguments, Failed, Trial};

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
    ];
    for source in common::golden_programs() {
        let name = common::golden_name(&source);
        // A golden's `.toml` is read only when a trial of it can be selected,
        // so that a run of one golden by name reads one file.
        let mut names = vec![
            format!("golden::optimized::{name}"),
            format!("golden::reference::{name}"),
            format!("golden_with_a_two_entry_global_cache::{name}"),
            format!("golden_with_the_profile::{name}"),
        ];
        if let Some(optimizer_name) = name.strip_prefix("runtime/optimizer/") {
            names.push(format!("golden::optimizer::{optimizer_name}"));
        }
        if !common::any_selected(&arguments, names.iter().map(String::as_str)) {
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
            // The optimizer's goldens also run with every body requested
            // for optimization at its first spend, which the stress mode
            // is only built to do in a debug build.
            if let Some(optimizer_name) = name.strip_prefix("runtime/optimizer/") {
                let checked = source.clone();
                trials.push(
                    Trial::test(format!("golden::optimizer::{optimizer_name}"), move || {
                        matches_under_optimize_early(&checked)
                    })
                    .with_ignored_flag(skipped),
                );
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

/// A golden under `goldens/runtime/optimizer/` answers alike when the
/// optimizing compiler is asked for every body at its first spend
/// (`NS_NEXT_STRESS_OPTIMIZE_EARLY`, `docs/design/execution.md`), so that what
/// it compiles is held to the interpreter's recorded outcome.
fn matches_under_optimize_early(source: &Path) -> Result<(), Failed> {
    let expectation = common::expectation_of(source);
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next"))
        .arg("run")
        .arg(source)
        .args(common::program_arguments(source))
        .env(StressMode::OptimizeEarly.variable(), "1")
        .output()
        .map_err(|error| format!("run ns-next: {error}"))?;
    common::compare(
        &output,
        &expectation,
        "under the stress mode OPTIMIZE_EARLY",
    )
    .map_err(Failed::from)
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
    Ok(())
}
