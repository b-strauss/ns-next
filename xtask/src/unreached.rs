//! The tests no stress mode and no platform reaches, those that run no
//! program though they reach the runtime, and the nextest profiles that leave
//! the first out (`docs/design/README.md`, "Gates").
//!
//! A test whose process makes no interpreter and reads no runtime switch
//! answers the same under every stress mode but the wide encoding's, and
//! the same under that one too unless it compiles a body. A listed test of
//! the front end that reaches none of what is recorded (`[nothing]`:
//! `ns-syntax`'s, and `ns-analyzer`'s integration tests) answers the same on
//! every platform, so another platform's commit gate and the Docker groups
//! leave it out (`is_left_out_beside_linux`).
//! A test that reaches the runtime and runs no Newspeak program runs no
//! Newspeak code but the core library's boot, which every other test runs too;
//! it is listed under `[runtime]`, and no profile but a stress run's leaves it
//! out. Which tests these are is measured: the default profile's suite run with
//! the reach record on (`ns_runtime::reach`), every test that recorded no
//! `program` listed in `LIST` with what it did record, by `cargo xtask
//! unreached-tests`. The commit gate, `commit` and `commit-full`, runs its suite
//! with the record on too and fails when a listed test now reaches more than the
//! list says, so the list never leaves out a test that a change made reachable,
//! and when a listed test is gone. A test the list does not name runs
//! everywhere.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ns_runtime::reach::Reach;

use crate::stress;

/// The list, relative to the repository root.
pub(crate) const LIST: &str = "xtask/unreached-tests.txt";

/// Where a recorded run writes its markers, relative to the repository
/// root: under the gitignored `/target`, emptied before each run.
pub(crate) const RECORD_DIRECTORY: &str = "target/reach";

/// The nextest config the stress and Docker groups run with, relative to
/// the repository root: the repository's own, `.config/nextest.toml`, with
/// the profiles `profiles` appended, written afresh before each
/// use. A file rather than a filterset on the command line, which would
/// pass Windows' limit of 32 KiB, and which a Docker step's command, a
/// command line on the host too, could not carry either.
pub(crate) const GENERATED_CONFIG: &str = "target/xtask/nextest.toml";

/// The repository's nextest config, relative to its root.
const CONFIG: &str = ".config/nextest.toml";

/// The profile the Docker groups run: `default` without what
/// `is_left_out_beside_linux` leaves out.
pub(crate) const PLATFORM_PROFILE: &str = "platform";

/// The same for a platform's commit gate on GitHub, with the settings of the
/// profile `ci`.
pub(crate) const PLATFORM_CI_PROFILE: &str = "platform-ci";

/// The listed tests only Windows builds, `#[cfg(windows)]` on each, by binary
/// and name: the list is measured there, and Linux, which holds it to the tests
/// there are too, knows them by this. None is left out on another platform, or
/// no job on GitHub would run it.
const ONLY_ON_WINDOWS: [(&str, &str); 5] = [
    (
        "ns-cli::bin/ns-next",
        "debug::sources::tests::a_canonical_and_a_spelled_path_of_one_file_agree",
    ),
    (
        "ns-cli::bin/ns-next",
        "debug::sources::tests::a_module_whose_file_is_gone_is_still_named_by_its_path",
    ),
    (
        "ns-cli::bin/ns-next",
        "program::tests::a_module_on_another_drive_has_no_path_in_the_project",
    ),
    (
        "ns-cli::bin/ns-next",
        "program::tests::a_verbatim_path_lies_on_the_drive_its_plain_form_names",
    ),
    (
        "ns-cli::bin/ns-next",
        "project::tests::a_unc_path_is_absolute_with_either_separator",
    ),
];

fn is_built_on_windows_alone(test: &TestId) -> bool {
    ONLY_ON_WINDOWS.contains(&(test.binary.as_str(), test.name.as_str()))
}

/// The test that a checkout's line ends change nothing the front end reads, on
/// which leaving its tests out rests, runs on every platform.
const READS_EITHER_LINE_END: &str = "ns-syntax::line_endings";

/// Whether the platforms beside Linux on x64 leave the listed test `test` out,
/// which reaches `reaches`: one of `ns-syntax`, or of `ns-analyzer`'s
/// integration tests, that reaches nothing the record knows. By package, not by the list alone: the record sees only marked
/// code, and these two choose nothing by platform, which
/// `the_packages_left_out_choose_nothing_by_platform` holds. They are nearly all
/// of what the listed tests cost.
fn is_left_out_beside_linux(test: &TestId, reaches: &BTreeSet<Reach>) -> bool {
    let is_of_the_packages = test.binary == "ns-syntax"
        || test.binary.starts_with("ns-syntax::")
        || test
            .binary
            .strip_prefix("ns-analyzer::")
            .is_some_and(|rest| !rest.starts_with("bin/"));
    is_of_the_packages
        && test.binary != READS_EITHER_LINE_END
        && reaches.is_empty()
        && !is_built_on_windows_alone(test)
}

/// The binaries never listed: the memory layer's, which is the platform
/// layer itself.
const NEVER_LISTED: &str = "ns-memory";

/// A test: nextest's binary id and the test's name in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TestId {
    pub(crate) binary: String,
    pub(crate) name: String,
}

impl TestId {
    pub(crate) fn new(binary: &str, name: &str) -> TestId {
        TestId {
            binary: binary.to_string(),
            name: name.to_string(),
        }
    }
}

/// What each test recorded, or each listed test is listed as reaching.
pub(crate) type Reaches = BTreeMap<TestId, BTreeSet<Reach>>;

/// The markers a recorded run left in `directory`, by test; a temporary
/// file a killed process left before renaming it into a marker is
/// skipped.
pub(crate) fn read_record(directory: &Path) -> Result<Reaches, String> {
    let mut reaches = Reaches::new();
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("read {}: {error}", directory.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("read {}: {error}", directory.display()))?
            .path();
        if path.extension().is_some_and(|extension| extension == "tmp") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        let fields: Vec<&str> = text.trim_end().split('\t').collect();
        let [binary, name, kind] = fields[..] else {
            return Err(format!("{}: not a marker: {text:?}", path.display()));
        };
        let reach =
            Reach::named(kind).ok_or_else(|| format!("{}: no kind {kind}", path.display()))?;
        reaches
            .entry(TestId::new(binary, name))
            .or_default()
            .insert(reach);
    }
    Ok(reaches)
}

/// Whether `text` can stand in a filterset's exact matcher as it is: a
/// name of anything else is not listed, so that it runs everywhere rather
/// than be matched wrongly.
fn writable(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_:./-".contains(character))
}

/// What the list says of a test that recorded `reached`: that, or `runtime`
/// alone once it is among it, since a process records neither the compiler
/// nor the platform after it and what came before says nothing about the
/// test. `None` for a test that ran a program, which is not listed.
fn listed_as(reached: &BTreeSet<Reach>) -> Option<BTreeSet<Reach>> {
    if reached.contains(&Reach::Program) {
        None
    } else if reached.contains(&Reach::Runtime) {
        Some(BTreeSet::from([Reach::Runtime]))
    } else {
        Some(reached.clone())
    }
}

/// The list made from a recorded run of `tests`: each test that recorded
/// no `program`, with what it did record, but the memory layer's and those
/// whose names a filterset could not carry, which `unwritable` collects.
pub(crate) fn unreached_of(
    tests: &[TestId],
    record: &Reaches,
    unwritable: &mut Vec<TestId>,
) -> Reaches {
    let mut unreached = Reaches::new();
    for test in tests {
        if test.binary == NEVER_LISTED || test.binary.starts_with(&format!("{NEVER_LISTED}::")) {
            continue;
        }
        let Some(listed) = listed_as(record.get(test).unwrap_or(&BTreeSet::new())) else {
            continue;
        };
        if !writable(&test.binary) || !writable(&test.name) {
            unwritable.push(test.clone());
            continue;
        }
        unreached.insert(test.clone(), listed);
    }
    unreached
}

/// The heading of the tests that reach `reaches` -- `nothing` for none.
fn heading(reaches: &BTreeSet<Reach>) -> String {
    if reaches.is_empty() {
        return "nothing".to_string();
    }
    reaches
        .iter()
        .map(|reach| reach.name())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The list's text: a heading per set of kinds reached, each followed by
/// its tests, sorted, one per line, binary id and name.
pub(crate) fn format_list(unreached: &Reaches) -> String {
    let mut sections: BTreeMap<Vec<Reach>, Vec<&TestId>> = BTreeMap::new();
    for (test, reaches) in unreached {
        sections
            .entry(reaches.iter().copied().collect())
            .or_default()
            .push(test);
    }
    let mut text = String::from(
        "# The tests of the default profile that run no Newspeak program, under the\n\
         # heading of what they reach: the runtime (an interpreter made, or a\n\
         # runtime switch read), or without it the compiler (the wide encoding's\n\
         # switch read) and platform-dependent code. Written by `cargo xtask\n\
         # unreached-tests`, which measures it; `cargo xtask gates commit` fails\n\
         # when a test listed here reaches more (xtask/src/unreached.rs).\n",
    );
    for (reaches, tests) in sections {
        text.push_str(&format!(
            "\n[{}]\n",
            heading(&reaches.into_iter().collect())
        ));
        for test in tests {
            text.push_str(&format!("{} {}\n", test.binary, test.name));
        }
    }
    text
}

/// The list `text` names, the inverse of `format_list`.
pub(crate) fn parse_list(text: &str) -> Result<Reaches, String> {
    let mut unreached = Reaches::new();
    let mut current: Option<BTreeSet<Reach>> = None;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim_end();
        let number = index + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(heading) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            let no_heading = || format!("line {number}: no heading {heading}");
            let reaches = if heading == "nothing" {
                BTreeSet::new()
            } else {
                heading
                    .split(' ')
                    .map(|name| Reach::named(name).ok_or_else(no_heading))
                    .collect::<Result<_, _>>()?
            };
            if listed_as(&reaches).as_ref() != Some(&reaches) {
                return Err(no_heading());
            }
            current = Some(reaches);
            continue;
        }
        let Some(reaches) = &current else {
            return Err(format!("line {number}: a test before the first heading"));
        };
        let Some((binary, name)) = line.split_once(' ') else {
            return Err(format!("line {number}: not `<binary id> <test name>`"));
        };
        if !writable(binary) || !writable(name) {
            return Err(format!(
                "line {number}: `{line}` cannot stand in a filterset"
            ));
        }
        unreached.insert(TestId::new(binary, name), reaches.clone());
    }
    Ok(unreached)
}

/// The listed tests that a recorded run found reaching more than the list
/// says, each with what it reached. One listed as reaching the runtime is
/// left out of nothing the compiler or the platform decides, so only a
/// program is more.
pub(crate) fn stale(unreached: &Reaches, record: &Reaches) -> Vec<String> {
    unreached
        .iter()
        .filter_map(|(test, listed)| {
            let reached = record.get(test)?;
            let is_covered = match listed_as(reached) {
                None => false,
                Some(reached) => listed.contains(&Reach::Runtime) || reached.is_subset(listed),
            };
            (!is_covered).then(|| {
                format!(
                    "{} {} (reaches {})",
                    test.binary,
                    test.name,
                    heading(reached)
                )
            })
        })
        .collect()
}

/// The listed tests that are not there among `tests`, those of a platform that
/// is Windows or not: a renamed or removed test's entry, which leaves its name
/// in every generated filter. A test only Windows builds is gone where Windows
/// lacks it, and one another platform has is none of them any more.
pub(crate) fn dead(unreached: &Reaches, tests: &[TestId], on_windows: bool) -> Vec<String> {
    let there: BTreeSet<&TestId> = tests.iter().collect();
    unreached
        .keys()
        .filter(|test| {
            let is_expected = on_windows || !is_built_on_windows_alone(test);
            there.contains(test) != is_expected
        })
        .map(|test| format!("{} {}", test.binary, test.name))
        .collect()
}

/// The tests among `tests` the list does not name that the record found
/// running no program: a measurement would list them, so the gates could
/// leave them out too.
pub(crate) fn could_be_listed(
    unreached: &Reaches,
    tests: &[TestId],
    record: &Reaches,
) -> Vec<TestId> {
    let mut unwritable = Vec::new();
    unreached_of(tests, record, &mut unwritable)
        .into_keys()
        .filter(|test| !unreached.contains_key(test))
        .collect()
}

/// The golden a trial of `ns-cli` runs, `goldens/<path>.ns`: its path, or `None`
/// for another test. In `run_goldens` it is named `golden::<lowering>::<path>`
/// or `golden::stress::<modes>::<path>`; in `converted_goldens`, which runs it
/// in the other dialect to the same outcome, after that check's name. Both, so
/// that each half of the commit gate (`commit_choice::Half`) has programs to
/// hold its record to.
fn golden_of(test: &TestId) -> Option<&str> {
    let start = match test.binary.as_str() {
        "ns-cli::run_goldens" => "golden::",
        "ns-cli::converted_goldens" => "every_converted_golden_runs_to_its_outcome::",
        _ => return None,
    };
    let rest = test.name.strip_prefix(start)?;
    Some(rest.rsplit_once("::")?.1)
}

/// Whether the golden at `path` below `goldens/` ends its run with status
/// 0, as its `.toml` records: a program that ran to its end. A golden
/// refused before it runs -- a resolve or parse error -- runs none, and is
/// no sentinel.
pub(crate) fn golden_exits_with_zero(root: &Path, path: &str) -> bool {
    std::fs::read_to_string(root.join("goldens").join(format!("{path}.toml"))).is_ok_and(|text| {
        text.lines()
            .filter_map(|line| line.trim().strip_prefix("status = "))
            .all(|status| status.trim() == "0")
    })
}

/// The sentinel over a recorded run of `tests`: every golden trial whose
/// program runs to status 0 -- `exits_with_zero` says which, by the
/// golden's path -- recorded `program`, and there are such trials. One
/// that did not means the record has come unwired from the interpreter --
/// a marker lost across the child process, say -- and a list measured
/// from it would leave out tests that run programs.
pub(crate) fn sentinel(
    tests: &[TestId],
    record: &Reaches,
    exits_with_zero: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let programs: Vec<&TestId> = tests
        .iter()
        .filter(|test| golden_of(test).is_some_and(&exits_with_zero))
        .collect();
    if programs.is_empty() {
        return Err("the recorded run ran no golden trial of a program".to_string());
    }
    let unrecorded: Vec<String> = programs
        .iter()
        .filter(|test| {
            !record
                .get(test)
                .is_some_and(|reaches| reaches.contains(&Reach::Program))
        })
        .map(|test| format!("{} {}", test.binary, test.name))
        .collect();
    if unrecorded.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the reach record missed the program of {} of {} tests that run a program, so it \
         cannot be trusted to list tests:\n  {}",
        unrecorded.len(),
        programs.len(),
        unrecorded.join("\n  ")
    ))
}

/// A filterset matching the listed tests `leave_out` picks, a term per
/// binary, or `None` when it picks none.
fn exclusion(
    unreached: &Reaches,
    leave_out: impl Fn(&TestId, &BTreeSet<Reach>) -> bool,
) -> Option<String> {
    let mut by_binary: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (test, reaches) in unreached {
        if leave_out(test, reaches) {
            by_binary
                .entry(test.binary.as_str())
                .or_default()
                .push(test.name.as_str());
        }
    }
    if by_binary.is_empty() {
        return None;
    }
    let terms: Vec<String> = by_binary
        .into_iter()
        .map(|(binary, names)| {
            let names: Vec<String> = names.iter().map(|name| format!("test(={name})")).collect();
            format!("(binary_id(={binary}) & ({}))", names.join(" | "))
        })
        .collect();
    Some(terms.join(" | "))
}

/// The `default-filter` of `profile` in the nextest config `config`, as
/// written between its quotes: every profile the generated ones inherit
/// from writes it on one line, as a basic string.
fn default_filter(config: &str, profile: &str) -> Result<String, String> {
    let header = format!("[profile.{profile}]");
    let mut lines = config.lines().skip_while(|line| line.trim() != header);
    if lines.next().is_none() {
        return Err(format!("{CONFIG} has no {header}"));
    }
    for line in lines {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        if let Some(value) = line.strip_prefix("default-filter = ") {
            return value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .map(str::to_string)
                .ok_or_else(|| {
                    format!("{header}'s default-filter is not a one-line basic string")
                });
        }
    }
    Err(format!("{header} in {CONFIG} sets no default-filter"))
}

/// Whether a profile leaves out a listed test, by what it reaches.
type LeavesOut = Box<dyn Fn(&TestId, &BTreeSet<Reach>) -> bool>;

/// A generated profile.
pub(crate) struct Profile {
    pub(crate) name: String,
    /// The profile it takes its settings and overrides from.
    pub(crate) inherits: &'static str,
    /// The profile whose filter it narrows.
    pub(crate) narrows: &'static str,
    pub(crate) leaves_out: LeavesOut,
    /// Filtersets of what else it leaves out.
    pub(crate) also: Vec<String>,
}

/// The generated profiles: the Docker groups', the platforms' commit gates' and
/// the stress runs'.
fn profiles() -> Vec<Profile> {
    let platform = |name: &str, inherits| Profile {
        name: name.to_string(),
        inherits,
        narrows: "default",
        leaves_out: Box::new(is_left_out_beside_linux),
        also: Vec::new(),
    };
    let mut profiles = vec![
        platform(PLATFORM_PROFILE, "default"),
        platform(PLATFORM_CI_PROFILE, "ci"),
    ];
    profiles.extend(stress::profiles());
    profiles
}

/// The repository's nextest config `config` with the generated profiles
/// appended, each leaving out of its parent's filter the listed tests it
/// need not run.
pub(crate) fn generated_config(config: &str, unreached: &Reaches) -> Result<String, String> {
    let mut text = config.to_string();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!(
        "\n# Generated by `cargo xtask nextest-config` from {LIST}: do not edit.\n"
    ));
    for profile in profiles() {
        let narrowed = default_filter(config, profile.narrows)?;
        let left_out: Vec<String> = exclusion(unreached, &profile.leaves_out)
            .into_iter()
            .chain(profile.also)
            .collect();
        let filter = if left_out.is_empty() {
            narrowed
        } else {
            format!("({narrowed}) and not ({})", left_out.join(" | "))
        };
        text.push_str(&format!(
            "\n[profile.{}]\ninherits = \"{}\"\ndefault-filter = \"{filter}\"\n",
            profile.name, profile.inherits
        ));
    }
    Ok(text)
}

/// Reads the list and the repository's config under `root` and writes the
/// generated config, answering its path.
pub(crate) fn write_generated_config(root: &Path) -> Result<std::path::PathBuf, String> {
    let read = |relative: &str| {
        std::fs::read_to_string(root.join(relative))
            .map_err(|error| format!("read {relative}: {error}"))
    };
    let unreached = parse_list(&read(LIST)?).map_err(|error| format!("{LIST}: {error}"))?;
    let text = generated_config(&read(CONFIG)?, &unreached)?;
    let path = root.join(GENERATED_CONFIG);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    std::fs::write(&path, text).map_err(|error| format!("write {}: {error}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reaches(kinds: &[Reach]) -> BTreeSet<Reach> {
        kinds.iter().copied().collect()
    }

    fn example() -> Reaches {
        [
            (TestId::new("ns-syntax", "lexer::a_name"), reaches(&[])),
            (
                TestId::new("ns-cli::debug_metadata", "metadata::Kernel.ns"),
                reaches(&[Reach::Compiler]),
            ),
            (
                TestId::new("ns-cli::bin/ns-next", "project::a_path"),
                reaches(&[Reach::Platform]),
            ),
            (
                TestId::new("ns-runtime", "compact::a_wide_body"),
                reaches(&[Reach::Compiler, Reach::Platform]),
            ),
            (
                TestId::new("ns-runtime::resolver", "a_name_resolves"),
                reaches(&[Reach::Runtime]),
            ),
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn the_list_reads_back_what_it_wrote() {
        let text = format_list(&example());
        assert!(text.contains("\n[nothing]\nns-syntax lexer::a_name\n"));
        assert!(text.contains("\n[compiler platform]\nns-runtime compact::a_wide_body\n"));
        assert!(text.contains("\n[runtime]\nns-runtime::resolver a_name_resolves\n"));
        assert_eq!(parse_list(&text), Ok(example()));
        assert!(
            parse_list("ns-syntax a_test\n").is_err(),
            "before a heading"
        );
        for heading in ["program", "runtime program", "runtime compiler", "else"] {
            assert!(
                parse_list(&format!("[{heading}]\nns-syntax a_test\n")).is_err(),
                "{heading}"
            );
        }
        assert!(parse_list("[nothing]\nns-syntax a(test)\n").is_err());
    }

    /// The real list parses, and names no test of the memory layer.
    #[test]
    fn the_checked_in_list_parses() {
        let text = crate::checkout::text(crate::repository_root().join(LIST));
        let unreached = parse_list(&text).expect("a list");
        assert!(!unreached.is_empty());
        assert!(
            unreached
                .keys()
                .all(|test| !test.binary.starts_with(NEVER_LISTED))
        );
    }

    #[test]
    fn a_test_that_runs_a_program_or_is_the_memory_layers_is_not_listed() {
        let tests = [
            TestId::new("ns-syntax", "lexer::a_name"),
            TestId::new("ns-runtime::vm", "a_send"),
            TestId::new("ns-memory", "a_reservation"),
            TestId::new("ns-memory::reservation", "a_commit"),
            TestId::new("ns-cli::run_goldens", "golden::a name with spaces"),
            TestId::new("ns-cli::debug_metadata", "metadata::Kernel.ns"),
            TestId::new("ns-runtime::resolver", "a_name_resolves"),
        ];
        let record: Reaches = [
            (tests[1].clone(), reaches(&[Reach::Runtime, Reach::Program])),
            (tests[5].clone(), reaches(&[Reach::Compiler])),
            // What it reached before the runtime says nothing more of it.
            (
                tests[6].clone(),
                reaches(&[Reach::Runtime, Reach::Compiler]),
            ),
        ]
        .into_iter()
        .collect();
        let mut unwritable = Vec::new();
        let unreached = unreached_of(&tests, &record, &mut unwritable);
        let listed: Vec<&TestId> = unreached.keys().collect();
        assert_eq!(listed, [&tests[5], &tests[6], &tests[0]]);
        assert_eq!(unreached[&tests[5]], reaches(&[Reach::Compiler]));
        assert_eq!(unreached[&tests[6]], reaches(&[Reach::Runtime]));
        assert_eq!(unwritable, [tests[4].clone()], "runs everywhere instead");
    }

    #[test]
    fn a_listed_test_that_reaches_more_is_stale() {
        let unreached = example();
        let record: Reaches = [
            // Reaches what it is listed as reaching: current.
            (
                TestId::new("ns-cli::debug_metadata", "metadata::Kernel.ns"),
                reaches(&[Reach::Compiler]),
            ),
            // Listed as reaching nothing, now compiles.
            (
                TestId::new("ns-syntax", "lexer::a_name"),
                reaches(&[Reach::Compiler]),
            ),
            // Listed as reaching the platform, now makes an interpreter.
            (
                TestId::new("ns-cli::bin/ns-next", "project::a_path"),
                reaches(&[Reach::Runtime, Reach::Platform]),
            ),
            // Not listed: runs everywhere anyway.
            (
                TestId::new("ns-runtime::vm", "a_send"),
                reaches(&[Reach::Runtime, Reach::Program]),
            ),
            // Listed as reaching the runtime, which covers all but a program.
            (
                TestId::new("ns-runtime::resolver", "a_name_resolves"),
                reaches(&[Reach::Runtime, Reach::Platform]),
            ),
        ]
        .into_iter()
        .collect();
        let runs_a_program: Reaches = [(
            TestId::new("ns-runtime::resolver", "a_name_resolves"),
            reaches(&[Reach::Runtime, Reach::Program]),
        )]
        .into_iter()
        .collect();
        assert_eq!(
            stale(&unreached, &runs_a_program),
            ["ns-runtime::resolver a_name_resolves (reaches runtime program)"]
        );
        assert_eq!(
            stale(&unreached, &record),
            [
                "ns-cli::bin/ns-next project::a_path (reaches runtime platform)",
                "ns-syntax lexer::a_name (reaches compiler)",
            ]
        );
    }

    #[test]
    fn the_platform_profile_leaves_out_what_no_platform_reaches() {
        let unreached = example();
        let profiles = profiles();
        // nextest refuses a config that names a profile twice.
        let names: BTreeSet<&str> = profiles
            .iter()
            .map(|profile| profile.name.as_str())
            .collect();
        assert_eq!(names.len(), profiles.len());
        for (platform, name, inherits) in [
            (&profiles[0], PLATFORM_PROFILE, "default"),
            (&profiles[1], PLATFORM_CI_PROFILE, "ci"),
        ] {
            assert_eq!(
                (platform.name.as_str(), platform.inherits),
                (name, inherits)
            );
            assert_eq!(platform.narrows, "default");
            assert_eq!(
                exclusion(&unreached, &platform.leaves_out).expect("some"),
                "(binary_id(=ns-syntax) & (test(=lexer::a_name)))"
            );
        }
        assert_eq!(exclusion(&Reaches::new(), |_, _| true), None);
    }

    #[test]
    fn a_generated_profile_narrows_its_parents_filter() {
        let config = "[profile.default]\ndefault-filter = \"not binary(slow)\"\n\n\
                      [profile.stress]\ndefault-filter = \"not package(ns-memory)\"\n\n\
                      [[profile.stress.overrides]]\nfilter = 'test(first)'\npriority = 100\n";
        let generated = generated_config(config, &example()).expect("a config");
        assert!(generated.starts_with(config));
        assert!(generated.contains(
            "\n[profile.stress-moving-code]\ninherits = \"stress\"\n\
             default-filter = \"(not package(ns-memory)) and not ((binary_id(=ns-cli::bin/ns-next)"
        ));
        assert!(generated.contains(
            "\n[profile.platform]\ninherits = \"default\"\n\
             default-filter = \"(not binary(slow)) and not ((binary_id(=ns-syntax)"
        ));
        assert!(generated_config("[profile.stress]\n", &example()).is_err());
    }

    /// The repository's own config has the filters the generated profiles
    /// narrow.
    #[test]
    fn the_repositorys_config_has_the_parents_filters() {
        let config = crate::checkout::text(crate::repository_root().join(CONFIG));
        for profile in profiles() {
            assert!(
                default_filter(&config, profile.narrows).is_ok(),
                "{}",
                profile.name
            );
        }
    }

    #[test]
    fn a_marker_is_read_into_the_record() {
        let directory = crate::repository_root()
            .join("target")
            .join("xtask-test-markers");
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a directory");
        std::fs::write(
            directory.join("a-runtime"),
            "ns-runtime::vm\ta_send\truntime\n",
        )
        .expect("a marker");
        std::fs::write(
            directory.join("a-platform"),
            "ns-runtime::vm\ta_send\tplatform\n",
        )
        .expect("a marker");
        let record = read_record(&directory).expect("a record");
        assert_eq!(
            record[&TestId::new("ns-runtime::vm", "a_send")],
            reaches(&[Reach::Runtime, Reach::Platform])
        );
        std::fs::write(directory.join("a-compiler.1234.tmp"), "").expect("a leftover");
        assert_eq!(read_record(&directory).expect("a record").len(), 1);
        std::fs::write(directory.join("broken"), "nothing to read").expect("a marker");
        assert!(read_record(&directory).is_err());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_listed_test_that_did_not_run_is_dead() {
        let unreached = example();
        let ran: Vec<TestId> = unreached.keys().skip(1).cloned().collect();
        let first = unreached.keys().next().expect("a test");
        assert_eq!(
            dead(&unreached, &ran, true),
            [format!("{} {}", first.binary, first.name)]
        );
        let all: Vec<TestId> = unreached.keys().cloned().collect();
        assert!(dead(&unreached, &all, true).is_empty());
    }

    /// A test only Windows builds is gone where Windows lacks it, and named
    /// wrongly where Linux has it.
    #[test]
    fn a_test_only_windows_builds_is_missing_nowhere_else() {
        let (binary, name) = ONLY_ON_WINDOWS[0];
        let windows = TestId::new(binary, name);
        let unreached = Reaches::from([(windows.clone(), BTreeSet::new())]);
        let named = [format!("{binary} {name}")];
        assert_eq!(dead(&unreached, &[], false), Vec::<String>::new());
        assert_eq!(dead(&unreached, &[], true), named);
        let there = [windows];
        assert_eq!(dead(&unreached, &there, true), Vec::<String>::new());
        assert_eq!(dead(&unreached, &there, false), named);
    }

    /// The list as it stands in the repository.
    fn the_list() -> Reaches {
        let text = crate::checkout::text(crate::repository_root().join(LIST));
        parse_list(&text).expect("a list")
    }

    /// Each entry of `ONLY_ON_WINDOWS` is a listed test, or it stands there for
    /// nothing, and is left out nowhere.
    #[test]
    fn every_test_only_windows_builds_is_listed_and_left_out_nowhere() {
        let listed = the_list();
        for (binary, name) in ONLY_ON_WINDOWS {
            let test = TestId::new(binary, name);
            let reaches = listed.get(&test).unwrap_or_else(|| panic!("{name}"));
            assert!(!is_left_out_beside_linux(&test, reaches), "{name}");
        }
    }

    /// Another platform leaves out tests of the two packages alone, those that
    /// reach nothing, and each name of the rule answers to some.
    #[test]
    fn a_platform_leaves_out_the_front_ends_tests_alone() {
        let listed = the_list();
        let left_out: BTreeSet<&str> = listed
            .iter()
            .filter(|(test, reaches)| is_left_out_beside_linux(test, reaches))
            .map(|(test, _)| test.binary.as_str())
            .collect();
        for binary in ["ns-syntax", "ns-syntax::recovery", "ns-analyzer::corpus"] {
            assert!(left_out.contains(binary), "{binary}");
        }
        for binary in &left_out {
            assert!(
                binary.starts_with("ns-syntax") || binary.starts_with("ns-analyzer::"),
                "{binary}"
            );
        }
        // Its file, not its place in the list: a measurement runs this test, and
        // a new list comes only from one that passes.
        let (package, file) = READS_EITHER_LINE_END.split_once("::").expect("a test file");
        assert!(
            crate::repository_root()
                .join(format!("crates/{package}/tests/{file}.rs"))
                .is_file()
        );
        let nothing = BTreeSet::new();
        for binary in [
            READS_EITHER_LINE_END,
            "ns-analyzer",
            "ns-analyzer::bin/ns-next-analyzer",
            "ns-tooling",
            "ns-runtime",
            "ns-cli::bin/ns-next",
            "xtask::bin/xtask",
        ] {
            assert!(
                !is_left_out_beside_linux(&TestId::new(binary, "a_test"), &nothing),
                "{binary}"
            );
        }
        for reach in [Reach::Runtime, Reach::Compiler, Reach::Platform] {
            assert!(!is_left_out_beside_linux(
                &TestId::new("ns-syntax", "a_test"),
                &BTreeSet::from([reach])
            ));
        }
    }

    /// The words by which `text`, a Rust source, asks for the platform it is
    /// built for: inside a `cfg` of any form, over however many lines, a name of
    /// the platform; anywhere, the standard library's constants of it and its
    /// modules by system and architecture. A line that is a comment whole says
    /// nothing. Other text that has the words, a string's, is taken for a choice:
    /// a wrong alarm is seen, a missed choice is not. Each is answered as often
    /// as it stands there, so that a file's choices can be counted.
    fn platform_choices(text: &str) -> Vec<String> {
        let code: String = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .flat_map(|line| [line, "\n"])
            .collect();
        // Each word with where it begins and ends.
        let mut words: Vec<(usize, usize)> = Vec::new();
        let mut begun = None;
        for (index, character) in code.char_indices().chain([(code.len(), ' ')]) {
            if character.is_alphanumeric() || character == '_' {
                begun.get_or_insert(index);
            } else if let Some(start) = begun.take() {
                words.push((start, index));
            }
        }
        let mut choices = Vec::new();
        // Where the outermost `cfg` being read ends.
        let mut configured = 0;
        for (start, end) in words {
            let word = &code[start..end];
            let after = code[end..].trim_start();
            if word.starts_with("cfg") {
                let opened = after.trim_start_matches('!').trim_start();
                if opened.starts_with(['(', '{', '[']) {
                    let opening = code.len() - opened.len();
                    configured = configured.max(opening + group_length(opened));
                }
            }
            let is_of_a_path = after.starts_with("::") || code[..start].trim_end().ends_with("::");
            let is_a_choice = match word {
                "consts" | "is_separator" => true,
                "os" | "arch" => is_of_a_path,
                "windows" | "unix" | "ns_jit" => start < configured,
                _ => {
                    word.starts_with("MAIN_SEPARATOR")
                        || word.starts_with("CARGO_CFG_")
                        || (word.starts_with("target_") && start < configured)
                }
            };
            if is_a_choice {
                choices.push(word.to_string());
            }
        }
        choices
    }

    /// The length of the bracketed group `text` begins with.
    fn group_length(text: &str) -> usize {
        let mut depth = 0_usize;
        for (index, character) in text.char_indices() {
            match character {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return index + 1;
                    }
                }
                _ => {}
            }
        }
        text.len()
    }

    #[test]
    fn every_spelling_of_a_choice_by_platform_is_seen() {
        for choice in [
            "#[cfg(windows)]",
            "#[cfg(not(unix))]",
            "#[cfg(any(\n    windows,\n    test\n))]",
            "#[cfg(any(test, not(debug_assertions)), all(\n// why\ntarget_os = \"linux\"))]",
            "if cfg!(target_family = \"unix\") {}",
            "#[cfg_attr(\n    target_vendor = \"apple\",\n    ignore\n)]",
            "#[cfg(target_arch = \"aarch64\")]",
            "#[cfg(target_pointer_width = \"64\")]",
            "#[cfg(target_env = \"gnu\")]",
            "#[cfg(ns_jit)]",
            "cfg_select! {\n    windows => { 1 }\n    _ => { 2 }\n}",
            "std::env::consts::OS == \"windows\"",
            "use std::env::{self, consts};",
            "std::path::MAIN_SEPARATOR",
            "std::path::MAIN_SEPARATOR_STR",
            "std::path::is_separator('/')",
            "use std::os::windows::fs::OpenOptionsExt;",
            "use std::arch::x86_64::__cpuid;",
            "std::env::var(\"CARGO_CFG_TARGET_OS\")",
        ] {
            assert!(!platform_choices(choice).is_empty(), "{choice}");
        }
        for none in [
            "// #[cfg(windows)]",
            "#[cfg(test)]\nmod tests { fn windows() {} }",
            "#[cfg(debug_assertions)]\nlet windows = text.windows(2);",
            "#[cfg(feature = \"test-support\")] fn a_unix_path() {}",
            "let target_directory = 1;",
        ] {
            assert_eq!(platform_choices(none), Vec::<String>::new(), "{none}");
        }
    }

    /// The Rust sources under `directory`.
    fn sources(directory: &Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![directory.to_path_buf()];
        while let Some(current) = pending.pop() {
            for entry in std::fs::read_dir(&current).expect("a directory") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        found
    }

    /// The workspace's packages `package` is built from, itself among them, by
    /// the paths of its `[dependencies]` and theirs.
    fn built_from(package: &str, found: &mut BTreeSet<String>) {
        if !found.insert(package.to_string()) {
            return;
        }
        let manifest = crate::repository_root()
            .join("crates")
            .join(package)
            .join("Cargo.toml");
        let text = crate::checkout::text(manifest);
        for dependency in text
            .lines()
            .skip_while(|line| line.trim() != "[dependencies]")
            .skip(1)
            .take_while(|line| !line.trim_start().starts_with('['))
            .filter_map(|line| line.split_once("path = \"../"))
            .filter_map(|(_, rest)| rest.split_once('"'))
        {
            built_from(dependency.0, found);
        }
    }

    /// Where the runtime and the crates below it choose by platform, by path or
    /// its beginning: an interpreter's code, its heap and its machine code, which
    /// a process reaches only once it has recorded `runtime`, `compiler` for the
    /// analysis of a compiled body, or `platform` at the memory layer, and a test
    /// that recorded any of them is left out nowhere. So their choices are not
    /// read at all. What a front-end test runs of the runtime -- the
    /// resolver, the names, the literals -- is elsewhere, and chooses nothing.
    const REACHED_WITH_THE_RUNTIME: [&str; 14] = [
        "ns-memory/",
        "ns-runtime/build.rs",
        "ns-runtime/src/builtins/",
        "ns-runtime/src/bytecode/leftovers",
        "ns-runtime/src/heap.rs",
        "ns-runtime/src/heap/",
        "ns-runtime/src/interpreter/",
        "ns-runtime/src/jit/",
        // Its one choice allows code no JIT uses.
        "ns-runtime/src/lib.rs",
        "ns-runtime/src/stress/",
        "ns-runtime/src/trace_events.rs",
        "ns-runtime/src/trace_events/",
        "ns-runtime/src/vm.rs",
        "ns-runtime/tests/",
    ];

    /// The files outside those parts that choose by platform: each with how many
    /// words `platform_choices` finds in it, and why no test left out reaches
    /// one. The count makes a further choice in such a file a decision of its own:
    /// whoever adds one says here why the reason covers it.
    const CHOOSING: [(&str, usize, &str); 5] = [
        (
            "ns-analyzer/src/file_uri.rs",
            1,
            "the host's path style, which `file_path_of` alone reads once it has recorded `platform`",
        ),
        (
            "ns-analyzer/tests/protocol.rs",
            1,
            "the choice is the `#[cfg(unix)]` of one test, which no list has",
        ),
        (
            "ns-runtime/src/debugger/mod.rs",
            1,
            "`serve_commands_under_standing_frames`, which only the safepoint below frames of \
             machine code calls (`interpreter/safepoint.rs`)",
        ),
        (
            "ns-runtime/src/debugger/stepping.rs",
            1,
            "`rebuilt`, which only the exit of optimized code calls (`jit/materialize.rs`)",
        ),
        (
            "ns-tooling/src/processor.rs",
            11,
            "`missing_processor_features`, which alone asks the processor, records `platform`; the \
             rest is what it reads and unit tests of this package, which is left out nowhere",
        ),
    ];

    /// The tests another platform leaves out answer the same there: the two
    /// packages, their tests and what they are built from choose nothing by
    /// platform, but for the choices `CHOOSING` counts and gives a reason for.
    /// What this cannot see is a dependency from outside the workspace and the
    /// standard library's own difference, a path's separator above all, which no
    /// test left out prints.
    #[test]
    fn the_packages_left_out_choose_nothing_by_platform() {
        let crates = crate::repository_root().join("crates");
        let mut packages = BTreeSet::new();
        built_from("ns-syntax", &mut packages);
        built_from("ns-analyzer", &mut packages);
        assert!(packages.contains("ns-memory"), "{packages:?}");
        let mut reached_with_the_runtime = BTreeSet::new();
        let mut found = BTreeMap::new();
        for package in &packages {
            let directory = crates.join(package);
            let manifest = crate::checkout::text(directory.join("Cargo.toml"));
            if !package.starts_with("ns-runtime") && !package.starts_with("ns-memory") {
                assert!(!manifest.contains("[target."), "{package}'s dependencies");
            }
            for file in sources(&directory) {
                let text = crate::checkout::text(&file);
                let choices = platform_choices(&text);
                if choices.is_empty() {
                    continue;
                }
                let name = file
                    .strip_prefix(&crates)
                    .expect("a file of the crates")
                    .to_string_lossy()
                    .replace('\\', "/");
                let start = REACHED_WITH_THE_RUNTIME
                    .iter()
                    .find(|start| name.starts_with(*start));
                match start {
                    Some(start) => {
                        reached_with_the_runtime.insert(*start);
                    }
                    None => {
                        found.insert(name, choices);
                    }
                }
            }
        }
        let counted: BTreeMap<&str, usize> = CHOOSING
            .iter()
            .map(|(name, count, _)| (*name, *count))
            .collect();
        let miscounted: Vec<String> = found
            .keys()
            .map(String::as_str)
            .chain(counted.keys().copied())
            .collect::<BTreeSet<&str>>()
            .into_iter()
            .filter_map(|name| {
                let choices = found.get(name).map_or(&[][..], Vec::as_slice);
                let expected = counted.get(name).copied().unwrap_or(0);
                (choices.len() != expected)
                    .then(|| format!("{name}: {} for {expected}, {choices:?}", choices.len()))
            })
            .collect();
        assert!(
            miscounted.is_empty(),
            "a platform leaves out tests of this code (`is_left_out_beside_linux`), and it \
             chooses by platform otherwise than `CHOOSING` counts:\n  {}",
            miscounted.join("\n  ")
        );
        for start in REACHED_WITH_THE_RUNTIME {
            assert!(
                reached_with_the_runtime.contains(start),
                "{start} chooses nothing"
            );
        }
    }

    #[test]
    fn an_unlisted_test_that_runs_no_program_could_be_listed() {
        let unreached = example();
        let mut tests: Vec<TestId> = unreached.keys().cloned().collect();
        let new_one = TestId::new("ns-syntax", "lexer::a_new_test");
        let running = TestId::new("ns-runtime::vm", "a_send");
        let booting = TestId::new("ns-runtime::vm", "a_boot");
        tests.extend([new_one.clone(), running.clone(), booting.clone()]);
        let record: Reaches = [
            (running, reaches(&[Reach::Runtime, Reach::Program])),
            (booting.clone(), reaches(&[Reach::Runtime])),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            could_be_listed(&unreached, &tests, &record),
            [booting, new_one]
        );
    }

    #[test]
    fn the_sentinel_wants_every_program_run_recorded() {
        let golden = TestId::new("ns-cli::run_goldens", "golden::optimized::language/a");
        let other = TestId::new("ns-cli::run_goldens", "every_golden_is_a_complete_pair");
        let refused = TestId::new("ns-cli::run_goldens", "golden::reference::language/refused");
        let tests = [golden.clone(), other, refused];
        let exits_with_zero = |path: &str| path == "language/a";
        let recorded: Reaches = [(golden.clone(), reaches(&[Reach::Runtime, Reach::Program]))]
            .into_iter()
            .collect();
        assert_eq!(sentinel(&tests, &recorded, exits_with_zero), Ok(()));
        let booted: Reaches = [(golden.clone(), reaches(&[Reach::Runtime]))]
            .into_iter()
            .collect();
        assert!(sentinel(&tests, &booted, exits_with_zero).is_err());
        let error = sentinel(&tests, &Reaches::new(), exits_with_zero).expect_err("unrecorded");
        assert!(error.contains("golden::optimized::language/a"), "{error}");
        let stressed = TestId::new(
            "ns-cli::run_goldens",
            "golden::stress::COLLECT_HEAP+EXIT_LOOPS::language/a",
        );
        assert_eq!(golden_of(&stressed), Some("language/a"));
        // The front end's half runs no trial but the converted goldens', which
        // the record is held to there.
        let converted = [TestId::new(
            "ns-cli::converted_goldens",
            "every_converted_golden_runs_to_its_outcome::reference::language/a",
        )];
        let recorded_converted =
            Reaches::from([(converted[0].clone(), reaches(&[Reach::Program]))]);
        assert_eq!(
            sentinel(&converted, &recorded_converted, exits_with_zero),
            Ok(())
        );
        assert!(sentinel(&converted, &Reaches::new(), exits_with_zero).is_err());
        assert_eq!(
            golden_of(&TestId::new(
                "ns-cli::converted_goldens",
                "source_as_data_runs_otherwise::optimized::language/a"
            )),
            None,
            "a program that ends otherwise than its golden records"
        );
        assert!(
            sentinel(&tests[1..], &recorded, exits_with_zero).is_err(),
            "no golden of a program ran"
        );
        let root = crate::repository_root();
        assert!(golden_exits_with_zero(
            &root,
            "language/block/and_or_fallback_closures_share_variables"
        ));
        assert!(!golden_exits_with_zero(
            &root,
            "language/module/root_superclass_naming_top_is_refused"
        ));
    }
}
