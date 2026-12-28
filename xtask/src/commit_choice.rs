//! What the group `commit` runs of the commit gate, chosen from the files
//! changed against `HEAD`, so that a commit waits only for what it can break
//! (decided with the user 2026-12-27). The group `commit-full`, which every
//! pull request runs in the CI, leaves out nothing.
//!
//! Five parts of the gate are chosen (`GatePart`). `ROWS` says of each path
//! which of them it reaches: those run. A part the user left to GitHub for a
//! change of the runtime, though the runtime reaches it, is named so there; a
//! part no row names is one the path cannot reach. A path no row knows, a
//! clean tree and a git that does not answer run every part, so that a row
//! missing here costs time, never a check.
//!
//! The same parts divide the gate where the CI runs it in two jobs (`Half`):
//! they are the front end's half, and what is no `GatePart` the other's, but
//! for what compiles for itself, which is with the half whose tests are shorter
//! there.
//!
//! `COSTLY_TESTS` are the runtime tests the group leaves to GitHub, whatever
//! changed but the few files a test is a check of.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use crate::unreached::TestId;

/// A part of the commit gate that runs only where a change reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GatePart {
    AnalyzerTests,
    SyntaxTests,
    ConvertedGoldens,
    CorpusParse,
    Plugin,
}

use GatePart::{AnalyzerTests, ConvertedGoldens, CorpusParse, Plugin, SyntaxTests};

impl GatePart {
    const ALL: [GatePart; 5] = [
        AnalyzerTests,
        SyntaxTests,
        ConvertedGoldens,
        CorpusParse,
        Plugin,
    ];

    fn name(self) -> &'static str {
        match self {
            AnalyzerTests => "the tests of ns-analyzer",
            SyntaxTests => "the tests of ns-syntax",
            ConvertedGoldens => "the converted goldens",
            CorpusParse => "the corpus parse",
            Plugin => "the plugin",
        }
    }

    /// The part's tests as a nextest filterset, or `None` for one that is a
    /// step of its own.
    fn tests(self) -> Option<&'static str> {
        match self {
            AnalyzerTests => Some("package(ns-analyzer)"),
            SyntaxTests => Some("package(ns-syntax)"),
            ConvertedGoldens => Some("binary(converted_goldens)"),
            CorpusParse | Plugin => None,
        }
    }

    /// The label of the step the part is, or `None` for one that is tests of
    /// the suite.
    fn step(self) -> Option<&'static str> {
        match self {
            AnalyzerTests | SyntaxTests | ConvertedGoldens => None,
            CorpusParse => Some("corpus parse"),
            Plugin => Some("plugin"),
        }
    }
}

/// The steps that compile the workspace for themselves, whichever job runs
/// them: their half is chosen by the platform's lengths.
const COMPILING_STEPS: [&str; 3] = ["lint", "release type check", "doctests"];

/// One of the two jobs the CI runs a platform's commit gate in, both from one
/// build (decided with the user 2026-12-28). The front end's is every
/// `GatePart`, by its tests or its step; the runtime's is what is left, said as
/// such and never listed, so that a new package, test binary or step is in one
/// of them without anyone placing it. `COMPILING_STEPS` are either's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Half {
    FrontEnd,
    Runtime,
}

impl Half {
    pub(crate) const ALL: [Half; 2] = [Half::FrontEnd, Half::Runtime];

    /// What a group's name ends in for the half of it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Half::FrontEnd => "front-end",
            Half::Runtime => "runtime",
        }
    }

    pub(crate) fn other(self) -> Half {
        match self {
            Half::FrontEnd => Half::Runtime,
            Half::Runtime => Half::FrontEnd,
        }
    }

    /// The suite's tests in this half, as a nextest filterset.
    pub(crate) fn tests(self) -> String {
        let front_end: Vec<&str> = GatePart::ALL
            .into_iter()
            .filter_map(GatePart::tests)
            .collect();
        let front_end = front_end.join(" | ");
        match self {
            Half::FrontEnd => front_end,
            Half::Runtime => format!("not ({front_end})"),
        }
    }

    /// Whether the gate's step `label` is this half's, where `compiling` has
    /// the steps that compile for themselves.
    pub(crate) fn has_step(self, label: &str, compiling: Half) -> bool {
        let is_a_part = GatePart::ALL
            .into_iter()
            .any(|part| part.step() == Some(label));
        let owner = if is_a_part {
            Half::FrontEnd
        } else if COMPILING_STEPS.contains(&label) {
            compiling
        } else {
            Half::Runtime
        };
        owner == self
    }
}

/// What a changed path asks of the gate.
struct Row {
    /// The path, or a pattern in which one `*` stands for any characters,
    /// `/` among them. The first row a path matches decides.
    pattern: &'static str,
    /// The parts the path reaches.
    runs: &'static [GatePart],
    /// The parts it reaches that the user left to GitHub.
    on_github: &'static [GatePart],
}

const fn row(
    pattern: &'static str,
    runs: &'static [GatePart],
    on_github: &'static [GatePart],
) -> Row {
    Row {
        pattern,
        runs,
        on_github,
    }
}

/// Not here, and so running every part: the build's and nextest's settings,
/// every `Cargo.toml` and `build.rs`, and `xtask/`, which holds this choice.
const ROWS: &[Row] = &[
    // The front end, which every part reads its sources with.
    row("crates/ns-syntax/src/*", &GatePart::ALL, &[]),
    row("crates/ns-syntax/tests/*", &[SyntaxTests], &[]),
    // What `dump-tokens` runs, which the plugin's lexer is compared with
    // (`editors/jetbrains/build.gradle.kts`, `dumpTokensSources`).
    row(
        "crates/ns-analyzer/src/main.rs",
        &[AnalyzerTests, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-analyzer/src/lib.rs",
        &[AnalyzerTests, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-analyzer/src/commands/mod.rs",
        &[AnalyzerTests, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-analyzer/src/commands/dump_tokens.rs",
        &[AnalyzerTests, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-analyzer/src/token_dump.rs",
        &[AnalyzerTests, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-tooling/src/lib.rs",
        &[AnalyzerTests, ConvertedGoldens, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-tooling/src/processor.rs",
        &[AnalyzerTests, ConvertedGoldens, CorpusParse, Plugin],
        &[],
    ),
    row(
        "crates/ns-memory/src/reach.rs",
        &[Plugin],
        &[AnalyzerTests, SyntaxTests, ConvertedGoldens, CorpusParse],
    ),
    row(
        "crates/ns-tooling/src/*",
        &[AnalyzerTests, ConvertedGoldens, CorpusParse],
        &[Plugin],
    ),
    row(
        "crates/ns-analyzer/src/*",
        &[AnalyzerTests, CorpusParse],
        &[],
    ),
    // The converter's and the formatter's tests read these too.
    row(
        "crates/ns-analyzer/tests/fixtures/syntax/*",
        &[AnalyzerTests, SyntaxTests],
        &[],
    ),
    row("crates/ns-analyzer/tests/*", &[AnalyzerTests], &[]),
    // `ns-next`, which the converted goldens and the plugin's debugger
    // tests start. The analyzer's tests share its target runner.
    row(
        "crates/ns-cli/src/target_runner.rs",
        &[AnalyzerTests, ConvertedGoldens],
        &[Plugin],
    ),
    row("crates/ns-cli/src/*", &[ConvertedGoldens], &[Plugin]),
    row(
        "crates/ns-cli/tests/converted_goldens.rs",
        &[ConvertedGoldens],
        &[],
    ),
    row("crates/ns-cli/tests/common/*", &[ConvertedGoldens], &[]),
    row("crates/ns-cli/tests/*", &[], &[]),
    // The core library is a source the front end's tests read, and the
    // runtime's code.
    row(
        "crates/ns-runtime/core-library/*.ns",
        &[AnalyzerTests, SyntaxTests, Plugin],
        &[ConvertedGoldens, CorpusParse],
    ),
    // The runtime: every part but the syntax crate's tests is built on it,
    // and the user left all five to GitHub for a change of it.
    row("crates/ns-runtime/src/*", &[], &GatePart::ALL),
    row("crates/ns-runtime/tests/*", &[], &GatePart::ALL),
    row("crates/ns-memory/src/*", &[], &GatePart::ALL),
    row("crates/ns-memory/tests/*", &[], &GatePart::ALL),
    row("crates/ns-assembler/src/*", &[], &GatePart::ALL),
    row("crates/ns-assembler/tests/*", &[], &GatePart::ALL),
    // A golden's recorded outcome is read by who runs it alone.
    row("goldens/*.toml", &[ConvertedGoldens], &[]),
    row(
        "goldens/*",
        &[AnalyzerTests, SyntaxTests, ConvertedGoldens, Plugin],
        &[],
    ),
    // `run-corpus`' list, which ns-cli's tests read.
    row("corpus/runnable.toml", &[], &[]),
    row(
        "corpus/*",
        &[AnalyzerTests, SyntaxTests, CorpusParse, Plugin],
        &[],
    ),
    row(
        "benchmarks/*.ns",
        &[AnalyzerTests, SyntaxTests, Plugin],
        &[],
    ),
    row("benchmarks/*", &[], &[]),
    row(
        "formal-model/fixtures/*",
        &[AnalyzerTests, SyntaxTests, Plugin],
        &[],
    ),
    row("formal-model/*", &[], &[]),
    row("editors/jetbrains/*", &[Plugin], &[]),
    // The project file's schema, which the plugin bundles.
    row("schemas/*", &[Plugin], &[]),
    // The rules and the tables the front end's tests hold it to.
    row("docs/spec/language/*", &[SyntaxTests], &[]),
    row("docs/*", &[], &[]),
    row(".github/*", &[], &[]),
    row(".claude/*", &[], &[]),
    row("CLAUDE.md", &[], &[]),
    row("README.md", &[], &[]),
];

/// The row that decides for `path`.
fn row_of(path: &str) -> Option<&'static Row> {
    ROWS.iter().find(|row| match row.pattern.split_once('*') {
        Some((before, after)) => path
            .strip_prefix(before)
            .is_some_and(|rest| rest.ends_with(after)),
        None => path == row.pattern,
    })
}

/// Whether a part runs, and what decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Decision {
    /// It runs, for the reason given.
    Runs(String),
    /// The path reaches it, and GitHub runs it.
    OnGithub(String),
    Unreached,
}

/// Which parts of the commit gate a change runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    decisions: Vec<(GatePart, Decision)>,
    /// The changed paths, none where git did not name them.
    changed: Vec<String>,
}

/// A test the group `commit` leaves to GitHub, whatever changed but the few
/// files it is a check of.
struct CostlyTest {
    binary: &'static str,
    name: &'static str,
    /// How long it took in the commit gate of 2026-12-27 on the development
    /// machine, 18 tests at once.
    seconds: f32,
    /// Tests that assert the same of the same subject, by binary and name,
    /// over less, and that every commit runs. A test that alone holds a
    /// subject's main assertion is none of these, however long it takes.
    covered_by: &'static [(&'static str, &'static str)],
    /// The files it is a check of, each a path or how one begins: a change of
    /// one of them runs it.
    checks: &'static [&'static str],
}

impl CostlyTest {
    fn is_a_check_of(&self, changed: &[String]) -> bool {
        changed
            .iter()
            .any(|path| self.checks.iter().any(|checked| path.starts_with(checked)))
    }
}

const COSTLY_TESTS: &[CostlyTest] = &[
    // Programs of random arithmetic, in machine code and in the interpreter:
    // every commit runs the first module of probes, random programs too.
    CostlyTest {
        binary: "ns-runtime::number_differential",
        name: "generated_arithmetic_prints_alike_optimized_and_interpreted",
        seconds: 32.5,
        covered_by: &[
            (
                "ns-runtime::number_differential",
                "generated_probes_print_alike_optimized_and_interpreted",
            ),
            (
                "ns-runtime::number_differential",
                "a_float_stored_into_an_array_is_tagged_again_past_the_store",
            ),
        ],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::number_differential",
        name: "generated_loop_carried_floats_print_alike_optimized_and_interpreted",
        seconds: 15.0,
        covered_by: &[
            (
                "ns-runtime::number_differential",
                "generated_probes_print_alike_optimized_and_interpreted",
            ),
            (
                "ns-runtime::number_differential",
                "a_loop_whose_back_edge_a_fold_removes_keeps_its_float_accumulator",
            ),
        ],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::number_differential",
        name: "generated_probes_of_the_other_modules_print_alike_optimized_and_interpreted",
        seconds: 5.5,
        covered_by: &[(
            "ns-runtime::number_differential",
            "generated_probes_print_alike_optimized_and_interpreted",
        )],
        checks: &[],
    },
    // The halves under the reference lowering, whose machine code leaves
    // more often: the optimized half asserts the same of the same program.
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "a_refused_send_leaves_no_code_address_in_a_register::reference",
        seconds: 18.9,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "a_refused_send_leaves_no_code_address_in_a_register::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "a_copy_with_a_raw_area_calls::reference",
        seconds: 18.4,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "a_copy_with_a_raw_area_calls::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "doubles_in_a_raw_area_survive_a_refused_call_and_the_depth_limit::reference",
        seconds: 12.2,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "doubles_in_a_raw_area_survive_a_refused_call_and_the_depth_limit::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "every_way_in_has_its_frame_popped_unread::reference",
        seconds: 10.4,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "every_way_in_has_its_frame_popped_unread::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "a_block_of_none_to_three_arguments_returns_exits_and_is_cut::reference",
        seconds: 5.4,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "a_block_of_none_to_three_arguments_returns_exits_and_is_cut::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "a_body_entered_in_its_middle_stands_at_its_extent::reference",
        seconds: 2.6,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "a_body_entered_in_its_middle_stands_at_its_extent::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "a_frame_divorced_at_its_return_returns_through_its_own_word::reference",
        seconds: 0.8,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "a_frame_divorced_at_its_return_returns_through_its_own_word::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime::return_addresses",
        name: "an_initializer_of_a_passed_level_returns_exits_and_collects::reference",
        seconds: 0.4,
        covered_by: &[(
            "ns-runtime::return_addresses",
            "an_initializer_of_a_passed_level_returns_exits_and_collects::optimized",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime",
        name: "jit::leaving_tests::optimized_code_answers_alike_whatever_runs_above_its_frames::reference",
        seconds: 16.5,
        covered_by: &[(
            "ns-runtime",
            "jit::leaving_tests::optimized_code_answers_alike_whatever_runs_above_its_frames::optimized",
        )],
        checks: &[],
    },
    // That a dead body is freed, and that a full zone compacts and goes on
    // compiling every hot method.
    CostlyTest {
        binary: "ns-runtime::jit",
        name: "thousands_of_edits_keep_compiling_in_a_small_zone::optimized",
        seconds: 19.8,
        covered_by: &[
            (
                "ns-runtime::jit",
                "a_full_collection_frees_the_code_of_a_dead_body::optimized",
            ),
            (
                "ns-runtime::jit",
                "a_full_zone_compacts_and_compiles_again::optimized",
            ),
        ],
        checks: &[],
    },
    // A debug build's compile replays its allocation and holds every point's
    // description to it, so that compiling the inlining corpus's trees for
    // one convention holds each of them to the same checks.
    CostlyTest {
        binary: "ns-runtime",
        name: "jit::optimizing::allocate::tests::every_inlined_allocation_verifies",
        seconds: 26.3,
        covered_by: &[(
            "ns-runtime",
            "jit::optimizing::emit::tests::an_inlined_body_assembles_for_aapcs64",
        )],
        checks: &[],
    },
    CostlyTest {
        binary: "ns-runtime",
        name: "jit::optimizing::description::tests::every_call_poll_trap_and_exit_of_every_golden_body_has_a_description",
        seconds: 18.0,
        covered_by: &[
            (
                "ns-runtime",
                "jit::optimizing::emit::tests::an_inlined_body_assembles_for_aapcs64",
            ),
            (
                "ns-runtime",
                "jit::optimizing::description::tests::a_description_lists_the_registers_the_rule_keeps_and_no_other",
            ),
        ],
        checks: &[],
    },
    // A tagging reused across a frame node is what the graph's verification
    // refuses; one made again needlessly costs a box and no more.
    CostlyTest {
        binary: "ns-runtime",
        name: "jit::optimizing::represent::tests::the_frame_nodes_between_two_points_are_found_as_a_fresh_walk_finds_them",
        seconds: 18.1,
        covered_by: &[(
            "ns-runtime",
            "jit::optimizing::represent::tests::every_represented_graph_verifies",
        )],
        checks: &[],
    },
    // The same assertions over one optimized copy's listing, and the bytes
    // of two optimized bodies and of every baseline body.
    CostlyTest {
        binary: "ns-runtime",
        name: "jit::optimizing::emit::tests::positions_ascend_and_cover_the_code",
        seconds: 16.8,
        covered_by: &[
            (
                "ns-runtime::printing",
                "code::an_optimized_copy_lists_its_scopes",
            ),
            (
                "ns-runtime",
                "jit::optimizing::emit::tests::annotating_changes_no_byte_of_optimized_code",
            ),
            (
                "ns-runtime",
                "jit::cross_assembly_tests::annotating_changes_no_byte",
            ),
        ],
        checks: &[],
    },
    // The same oracle over generated bodies.
    CostlyTest {
        binary: "ns-runtime",
        name: "bytecode::leftovers::tests::what_every_compiled_body_needs_agrees_with_the_oracle",
        seconds: 11.4,
        covered_by: &[(
            "ns-runtime",
            "bytecode::leftovers::tests::what_crafted_bodies_need_agrees_with_the_oracle",
        )],
        checks: &[],
    },
    // The same comparison over the goldens, the debugger's tables beside it.
    CostlyTest {
        binary: "ns-runtime",
        name: "compiler::shared_literals::tests::every_maker_of_a_literal_makes_the_same_body",
        seconds: 8.6,
        covered_by: &[(
            "ns-runtime",
            "compiler::shared_literals::tests::every_maker_of_a_literal_records_the_same_tables",
        )],
        checks: &[],
    },
    // Fifty processes, one a half of each stress run, pacing and seed: every
    // commit holds each mode alone to the same.
    CostlyTest {
        binary: "ns-runtime",
        name: "interpreter::stress_hold_tests::every_mode_of_a_stress_run_acts_beside_the_others",
        seconds: 9.0,
        covered_by: &[(
            "ns-runtime",
            "interpreter::stress_hold_tests::every_stress_mode_acts_as_long_as_the_program_runs",
        )],
        checks: &[
            "crates/ns-runtime/src/stress/",
            "crates/ns-runtime/src/interpreter/stress_hold_tests.rs",
        ],
    },
];

impl Choice {
    /// What the working tree under `root` changed runs.
    pub(crate) fn of_working_tree(root: &Path) -> Choice {
        Choice::of_changes(changed_files(root))
    }

    /// What `changed` runs, or everything, for the reason it was not told.
    fn of_changes(changed: Result<Vec<String>, String>) -> Choice {
        let everything = |reason: String, changed: Vec<String>| Choice {
            changed,
            decisions: GatePart::ALL
                .map(|part| (part, Decision::Runs(reason.clone())))
                .to_vec(),
        };
        let paths = match changed {
            Ok(paths) if paths.is_empty() => {
                return everything("nothing changed against HEAD".to_string(), paths);
            }
            Ok(paths) => paths,
            Err(failure) => return everything(failure, Vec::new()),
        };
        let mut rows = Vec::new();
        for path in &paths {
            match row_of(path) {
                Some(row) => rows.push((path, row)),
                None => {
                    let reason =
                        format!("{path}, which no row of xtask/src/commit_choice.rs names");
                    return everything(reason, paths);
                }
            }
        }
        let first_naming = |part: GatePart, parts: fn(&Row) -> &'static [GatePart]| {
            rows.iter()
                .find(|(_, row)| parts(row).contains(&part))
                .map(|(path, _)| path.to_string())
        };
        let decide = |part| {
            if let Some(path) = first_naming(part, |row| row.runs) {
                Decision::Runs(path)
            } else if let Some(path) = first_naming(part, |row| row.on_github) {
                Decision::OnGithub(path)
            } else {
                Decision::Unreached
            }
        };
        Choice {
            decisions: GatePart::ALL.map(|part| (part, decide(part))).to_vec(),
            changed: paths,
        }
    }

    /// The costly tests it leaves to GitHub.
    fn costly_tests_left_out(&self) -> impl Iterator<Item = &'static CostlyTest> {
        COSTLY_TESTS
            .iter()
            .filter(|test| !test.is_a_check_of(&self.changed))
    }

    pub(crate) fn runs(&self, part: GatePart) -> bool {
        self.decisions
            .iter()
            .any(|(decided, decision)| *decided == part && matches!(decision, Decision::Runs(_)))
    }

    /// The nextest filterset of the suite: the default profile's tests but
    /// for those of the parts left out and the costly ones.
    pub(crate) fn suite_filter(&self) -> String {
        let parts = GatePart::ALL
            .into_iter()
            .filter(|part| !self.runs(*part))
            .filter_map(GatePart::tests)
            .map(str::to_string);
        let costly = self
            .costly_tests_left_out()
            .map(|test| format!("(binary_id(={}) & test(={}))", test.binary, test.name));
        let left_out: Vec<String> = parts.chain(costly).collect();
        format!("not ({})", left_out.join(" | "))
    }

    /// What runs, what does not and why, a line each.
    pub(crate) fn describe(&self) -> String {
        let mut lines: Vec<String> = self
            .decisions
            .iter()
            .map(|(part, decision)| {
                let part = part.name();
                match decision {
                    Decision::Runs(reason) => format!("runs: {part} -- {reason}"),
                    Decision::OnGithub(path) => {
                        format!("left out: {part} -- runs on GitHub: {path}")
                    }
                    Decision::Unreached => {
                        format!("left out: {part} -- no changed file reaches it")
                    }
                }
            })
            .collect();
        lines.push(format!(
            "left out: {} costly tests of the runtime -- run on GitHub:",
            self.costly_tests_left_out().count()
        ));
        lines.extend(
            self.costly_tests_left_out()
                .map(|test| format!("  {:>4.1} s  {} {}", test.seconds, test.binary, test.name)),
        );
        lines.join("\n")
    }
}

/// The files changed against `HEAD` -- staged, unstaged and untracked, a
/// renamed one under both names --, or why git did not say.
fn changed_files(root: &Path) -> Result<Vec<String>, String> {
    // `--relative`: in a tree exported below another checkout git answers
    // for that one, whose paths are not this tree's.
    let working_tree = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--relative",
        "HEAD",
    ];
    let mut changed = git_paths(root, &working_tree)?;
    // The index too: a file staged and then put back differs in the commit
    // alone.
    changed.extend(git_paths(
        root,
        &[&working_tree[..], &["--cached"]].concat(),
    )?);
    changed.extend(git_paths(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    Ok(changed)
}

/// The paths `git <arguments>` prints under `root`, each ended by a NUL.
fn git_paths(root: &Path, arguments: &[&str]) -> Result<Vec<String>, String> {
    let command = format!("git {}", arguments.join(" "));
    let output = Command::new("git")
        .args(arguments)
        .current_dir(root)
        .output()
        .map_err(|error| format!("{command}: could not start: {error}"))?;
    if !output.status.success() {
        return Err(format!("{command} ({})", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}

/// The tests `COSTLY_TESTS` names, themselves and those that cover them,
/// that are not among `tests`: renamed or removed ones.
pub(crate) fn missing_costly_tests(tests: &[TestId]) -> Vec<String> {
    let named: BTreeSet<(&str, &str)> = COSTLY_TESTS
        .iter()
        .flat_map(|test| {
            std::iter::once((test.binary, test.name)).chain(test.covered_by.iter().copied())
        })
        .collect();
    named
        .into_iter()
        .filter(|(binary, name)| !tests.contains(&TestId::new(binary, name)))
        .map(|(binary, name)| format!("{binary} {name}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask lies inside the repository")
    }

    fn choice(paths: &[&str]) -> Choice {
        Choice::of_changes(Ok(paths.iter().map(|path| path.to_string()).collect()))
    }

    fn parts_run(paths: &[&str]) -> Vec<GatePart> {
        let choice = choice(paths);
        GatePart::ALL
            .into_iter()
            .filter(|part| choice.runs(*part))
            .collect()
    }

    const RUNTIME: &str = "crates/ns-runtime/src/vm.rs";
    const GOLDEN: &str = "goldens/language/block/closure_variables.ns";

    #[test]
    fn a_change_of_the_runtime_leaves_every_chosen_part_to_github() {
        for path in [
            RUNTIME,
            "crates/ns-runtime/tests/jit.rs",
            "crates/ns-memory/src/cage.rs",
            "crates/ns-assembler/src/x64.rs",
        ] {
            assert_eq!(parts_run(&[path]), [], "{path}");
            let described = choice(&[path]).describe();
            for part in GatePart::ALL {
                assert!(
                    described.contains(&format!(
                        "left out: {} -- runs on GitHub: {path}",
                        part.name()
                    )),
                    "{described}"
                );
            }
        }
    }

    #[test]
    fn a_change_of_a_part_or_of_what_it_reads_runs_it() {
        for (path, expected) in [
            ("crates/ns-syntax/src/parser.rs", &GatePart::ALL[..]),
            ("crates/ns-syntax/tests/types.rs", &[SyntaxTests]),
            (
                "crates/ns-analyzer/src/hover.rs",
                &[AnalyzerTests, CorpusParse],
            ),
            (
                "crates/ns-analyzer/src/token_dump.rs",
                &[AnalyzerTests, CorpusParse, Plugin],
            ),
            ("crates/ns-analyzer/tests/corpus.rs", &[AnalyzerTests]),
            (
                "crates/ns-tooling/src/lines.rs",
                &[AnalyzerTests, ConvertedGoldens, CorpusParse],
            ),
            ("crates/ns-cli/src/project.rs", &[ConvertedGoldens]),
            (
                "crates/ns-cli/tests/converted_goldens.rs",
                &[ConvertedGoldens],
            ),
            ("crates/ns-cli/tests/mcp.rs", &[]),
            (
                "crates/ns-runtime/core-library/platform/TimeFactory.ns",
                &[AnalyzerTests, SyntaxTests, Plugin],
            ),
            (
                GOLDEN,
                &[AnalyzerTests, SyntaxTests, ConvertedGoldens, Plugin],
            ),
            (
                "goldens/language/block/closure_variables.toml",
                &[ConvertedGoldens],
            ),
            (
                "corpus/modules/Streams.ns",
                &[AnalyzerTests, SyntaxTests, CorpusParse, Plugin],
            ),
            (
                "editors/jetbrains/src/main/resources/META-INF/plugin.xml",
                &[Plugin],
            ),
            ("docs/spec/language/lexical-structure.md", &[SyntaxTests]),
            ("docs/design/dispatch.md", &[]),
        ] {
            assert_eq!(parts_run(&[path]), expected, "{path}");
        }
    }

    /// A part runs where any changed file reaches it, whatever the others
    /// leave out.
    #[test]
    fn a_change_of_several_files_runs_what_each_reaches() {
        assert_eq!(
            parts_run(&[RUNTIME, "docs/spec/language/grammar.md"]),
            [SyntaxTests]
        );
        assert_eq!(
            parts_run(&[RUNTIME, "corpus/modules/Streams.ns", RUNTIME]),
            [AnalyzerTests, SyntaxTests, CorpusParse, Plugin]
        );
    }

    #[test]
    fn a_setting_the_tasks_and_an_unknown_path_run_everything() {
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "crates/ns-runtime/Cargo.toml",
            "crates/ns-runtime/build.rs",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".config/nextest.toml",
            "xtask/src/commit_choice.rs",
            "xtask/unreached-tests.txt",
            "a-new-directory/file.ns",
            "crates/ns-new/src/lib.rs",
        ] {
            assert_eq!(parts_run(&[path]), GatePart::ALL, "{path}");
            assert_eq!(parts_run(&[RUNTIME, path]), GatePart::ALL, "{path}");
        }
    }

    #[test]
    fn no_change_and_no_answer_run_everything() {
        assert_eq!(parts_run(&[]), GatePart::ALL);
        let unanswered = Choice::of_changes(Err("git is not there".to_string()));
        assert!(GatePart::ALL.iter().all(|part| unanswered.runs(*part)));
        assert!(unanswered.describe().contains("git is not there"));
    }

    #[test]
    fn a_part_no_changed_file_reaches_is_named_so() {
        let described = choice(&["docs/design/dispatch.md"]).describe();
        assert!(
            described.contains("left out: the plugin -- no changed file reaches it"),
            "{described}"
        );
        let described = choice(&[GOLDEN]).describe();
        assert!(
            described.contains(&format!("runs: the plugin -- {GOLDEN}")),
            "{described}"
        );
        for test in COSTLY_TESTS {
            assert!(described.contains(test.name), "{described}");
        }
    }

    #[test]
    fn the_suite_leaves_out_the_parts_not_run_and_the_costly_tests() {
        let everything = choice(&[]).suite_filter();
        assert!(!everything.contains("package("), "{everything}");
        let runtime = choice(&[RUNTIME]).suite_filter();
        for filter in [
            "package(ns-analyzer)",
            "package(ns-syntax)",
            "binary(converted_goldens)",
        ] {
            assert!(runtime.contains(filter), "{runtime}");
        }
        assert!(!COSTLY_TESTS.is_empty());
        for filter in [everything, runtime] {
            assert!(filter.starts_with("not ("), "{filter}");
            for test in COSTLY_TESTS {
                let costly = format!("binary_id(={}) & test(={})", test.binary, test.name);
                assert!(filter.contains(&costly), "{filter}");
            }
        }
    }

    /// A costly test that checks a few files runs where one of them changed,
    /// and only there.
    #[test]
    fn a_costly_test_runs_where_what_it_checks_changed() {
        let every_mode_acts = "every_mode_of_a_stress_run_acts_beside_the_others";
        for (path, runs) in [
            ("crates/ns-runtime/src/stress/schedule.rs", true),
            (
                "crates/ns-runtime/src/interpreter/stress_hold_tests.rs",
                true,
            ),
            ("crates/ns-runtime/src/interpreter/sends.rs", false),
            ("xtask/src/stress.rs", false),
        ] {
            let choice = choice(&["crates/ns-runtime/src/vm.rs", path]);
            assert_eq!(
                !choice.suite_filter().contains(every_mode_acts),
                runs,
                "{path}"
            );
            assert_eq!(!choice.describe().contains(every_mode_acts), runs, "{path}");
        }
        for test in COSTLY_TESTS {
            for checked in test.checks {
                assert!(root().join(checked).exists(), "{checked}");
            }
        }
    }

    /// Every costly test names one that covers its subject and is not left
    /// out itself, so that no subject leaves the local gate whole.
    #[test]
    fn a_costly_test_is_covered_by_one_that_runs() {
        for test in COSTLY_TESTS {
            assert!(!test.covered_by.is_empty(), "{}", test.name);
            assert!(test.seconds > 0.0, "{}", test.name);
            for (binary, name) in test.covered_by {
                assert!(
                    !COSTLY_TESTS
                        .iter()
                        .any(|other| other.binary == *binary && other.name == *name),
                    "{}: {name} is left out itself",
                    test.name
                );
            }
        }
    }

    #[test]
    fn a_costly_test_that_is_gone_is_named() {
        let mut tests: Vec<TestId> = COSTLY_TESTS
            .iter()
            .flat_map(|test| {
                std::iter::once((test.binary, test.name)).chain(test.covered_by.iter().copied())
            })
            .map(|(binary, name)| TestId::new(binary, name))
            .collect();
        assert_eq!(missing_costly_tests(&tests), Vec::<String>::new());
        let first = COSTLY_TESTS[0].name;
        tests.retain(|test| test.name != first);
        let missing = missing_costly_tests(&tests);
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].contains(first), "{missing:?}");
    }

    /// Git's answer in a scratch repository: staged, unstaged, untracked and
    /// removed files, a renamed one under both names, an ignored one not.
    #[test]
    fn the_changed_files_are_gits_against_the_head() {
        let directory =
            std::env::temp_dir().join(format!("ns-next-commit-choice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(directory.join("sub")).expect("a scratch directory");
        let git = |arguments: &[&str]| {
            let output = Command::new("git")
                .args([
                    "-c",
                    "user.name=x",
                    "-c",
                    "user.email=x@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.autocrlf=false",
                ])
                .args(arguments)
                .current_dir(&directory)
                .output()
                .expect("git runs");
            assert!(output.status.success(), "{arguments:?}: {output:?}");
        };
        let write = |name: &str, text: &str| {
            std::fs::write(directory.join(name), text).expect("a scratch file");
        };
        git(&["init", "--quiet"]);
        assert!(
            changed_files(&directory).is_err(),
            "no HEAD to compare with"
        );
        for name in [
            "kept",
            "staged",
            "put back",
            "unstaged",
            "removed",
            "sub/old name",
        ] {
            write(name, &format!("the text of {name}\n").repeat(20));
        }
        write(".gitignore", "ignored\n");
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "first"]);
        assert_eq!(changed_files(&directory), Ok(Vec::new()));
        write("staged", "changed\n");
        git(&["add", "staged"]);
        write("put back", "changed\n");
        git(&["add", "put back"]);
        write("put back", &"the text of put back\n".repeat(20));
        write("unstaged", "changed\n");
        std::fs::remove_file(directory.join("removed")).expect("removed");
        git(&["mv", "sub/old name", "sub/n\u{e4}w"]);
        write("sub/untracked", "new\n");
        write("ignored", "new\n");
        let mut changed = changed_files(&directory).expect("git answers");
        changed.sort();
        changed.dedup();
        assert_eq!(
            changed,
            [
                "put back",
                "removed",
                "staged",
                "sub/n\u{e4}w",
                "sub/old name",
                "sub/untracked",
                "unstaged"
            ]
        );
        std::fs::remove_dir_all(&directory).expect("the scratch directory goes");
    }

    /// Every pattern matches a file git tracks and is the first some
    /// tracked file matches, so that a row behind a wider one, or of a file
    /// that moved, does not stand for a check it no longer makes.
    #[test]
    fn every_row_decides_for_a_tracked_file() {
        let output = Command::new("git")
            .args(["ls-files", "-z"])
            .current_dir(root())
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git ls-files failed");
        let tracked = String::from_utf8(output.stdout).expect("paths in UTF-8");
        for row in ROWS {
            assert!(
                tracked
                    .split('\0')
                    .any(|path| row_of(path).is_some_and(|first| first.pattern == row.pattern)),
                "{}",
                row.pattern
            );
        }
    }

    /// The quoted strings between `marker` and the next `end` of `file`.
    fn quoted_after(file: &str, marker: &str, end: &str) -> Vec<String> {
        let text = crate::checkout::text(root().join(file));
        let start = text
            .find(marker)
            .unwrap_or_else(|| panic!("{file} has no {marker}"));
        let rest = &text[start + marker.len()..];
        quoted(&rest[..rest.find(end).expect("the list ends")])
    }

    /// The string literals of `text`, none of which holds a quote.
    fn quoted(text: &str) -> Vec<String> {
        text.split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    /// Every path of the repository's sources that a line of the Rust
    /// files below `directory` names in a string literal, from the
    /// repository's root or, as `../../goldens`, from a crate's directory: a
    /// directory a test walks, or a file it reads.
    fn sources_named_below(directory: &Path, named: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(directory).expect("a directory of the repository") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                sources_named_below(&path, named);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = crate::checkout::text(&path);
                let literals = text.lines().flat_map(quoted);
                let paths = literals.map(|literal| literal.trim_start_matches("../").to_string());
                named.extend(paths.filter(|path| {
                    let first = path.split('/').next().unwrap_or_default();
                    SOURCE_ROOTS.contains(&first) && root().join(path).exists()
                }));
            }
        }
    }

    /// The top-level directories the front end's tests read sources from.
    const SOURCE_ROOTS: [&str; 5] = ["goldens", "corpus", "benchmarks", "formal-model", "crates"];

    /// A source `named` holds, or a new one below the directory it names.
    fn source_of(named: &str) -> String {
        if root().join(named).is_dir() {
            format!("{named}/a_new_one.ns")
        } else {
            named.to_string()
        }
    }

    /// Whatever source or directory of sources the front end's crates name
    /// anywhere runs their tests, so that a test that reads a new one
    /// cannot go unnoticed; and what Gradle reruns the plugin's lexer
    /// comparison for runs the plugin.
    #[test]
    fn what_a_part_reads_runs_it() {
        for (part, package) in [
            (SyntaxTests, "crates/ns-syntax"),
            (AnalyzerTests, "crates/ns-analyzer"),
        ] {
            let mut named = BTreeSet::new();
            for directory in ["src", "tests"] {
                sources_named_below(&root().join(package).join(directory), &mut named);
            }
            for known in ["goldens", "corpus", "crates/ns-runtime/core-library"] {
                assert!(named.contains(known), "{package} names {known}: {named:?}");
            }
            for name in &named {
                let source = source_of(name);
                assert!(parts_run(&[&source]).contains(&part), "{package}: {source}");
            }
        }
        let walked = quoted_after(
            "editors/jetbrains/build.gradle.kts",
            "// The directories `LexerComparisonTest` walks.",
            "\n    )",
        );
        assert!(walked.len() >= 3, "{walked:?}");
        for directory in walked {
            let source = format!("{directory}/a_new_one.ns");
            assert!(parts_run(&[&source]).contains(&Plugin), "{source}");
        }
        let dumped = quoted_after(
            "editors/jetbrains/build.gradle.kts",
            "\"dumpTokensSources\",",
            ".map {",
        );
        assert!(dumped.len() > 5, "{dumped:?}");
        for path in dumped {
            let path = if path.ends_with(".rs") {
                path
            } else {
                format!("{path}/lexer.rs")
            };
            assert!(parts_run(&[&path]).contains(&Plugin), "{path}");
        }
    }
}
