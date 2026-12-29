//! Every golden converted into the other dialect -- a Newspeak3 golden
//! to NewspeakNext, a NewspeakNext golden to Newspeak3 -- runs to its
//! recorded outcome -- exit status, stdout and stderr -- under both
//! lowerings: the converter writes a module that means what it meant
//! (`r[syntax.next.conversion]`). One test per golden and lowering,
//! `every_converted_golden_runs_to_its_outcome::<lowering>::<golden>`
//! (`libtest-mimic`, `harness = false`), as in `run_goldens.rs`; a
//! golden is written in one dialect, so its name says the direction.
//!
//! For each direction (`Direction`), a golden the converter refuses for a
//! decided reason is listed with the rule that refuses it, and a golden
//! whose program holds Newspeak source as data in a list of its own; both
//! lists are held to being exactly those. Any other golden that runs
//! otherwise after conversion is a defect of the converter, never an
//! entry of a list.

use std::path::{Path, PathBuf};

use libtest_mimic::{Arguments, Failed, Trial};
use ns_syntax::ast::Dialect;

mod common;
use common::ScratchDirectory;

const LOWERINGS: [&str; 2] = ["optimized", "reference"];

/// The name every golden's trial begins with.
const EVERY_CONVERTED_GOLDEN: &str = "every_converted_golden_runs_to_its_outcome";

/// How a converted golden failed to run to its outcome.
enum Failure {
    /// A module was refused, or its conversion could not be written or
    /// run: the converter's or the harness's defect.
    Conversion(String),
    /// The converted program ran, otherwise than recorded.
    Outcome(String),
}

impl From<Failure> for Failed {
    fn from(failure: Failure) -> Failed {
        match failure {
            Failure::Conversion(message) | Failure::Outcome(message) => message.into(),
        }
    }
}

/// A direction of conversion: the goldens written in `source`, converted to
/// `target`, with the goldens that direction refuses for a decided reason and
/// those that hold Newspeak source as data.
struct Direction {
    source: Dialect,
    target: Dialect,
    decided_refusals: &'static [(&'static str, &'static str)],
    source_as_data: &'static [&'static str],
}

const DIRECTIONS: [Direction; 2] = [
    Direction {
        source: Dialect::Newspeak3,
        target: Dialect::NewspeakNext,
        decided_refusals: &TO_NEWSPEAK_NEXT_REFUSALS,
        source_as_data: &SOURCE_AS_DATA,
    },
    Direction {
        source: Dialect::NewspeakNext,
        target: Dialect::Newspeak3,
        decided_refusals: &TO_NEWSPEAK3_REFUSALS,
        source_as_data: &TO_NEWSPEAK3_SOURCE_AS_DATA,
    },
];

/// The Newspeak3 goldens, by name below `goldens/`, that the converter
/// refuses by a decided refusal -- a name `return`, which NewspeakNext
/// reserves (`r[syntax.reserved-word]`); no golden does today, and one
/// that did would be listed here with its reason.
const TO_NEWSPEAK_NEXT_REFUSALS: [(&str, &str); 0] = [];

/// The NewspeakNext goldens, by name below `goldens/`, that hold what has
/// no Newspeak3 form, so that the converter refuses them: a superclass
/// clause's parenthesized receiver
/// (`r[syntax.next.inheritance-clause.parenthesized]`), and a string
/// holding a code point that is neither visible nor a space, a tab or a
/// line feed (`r[syntax.next.conversion]`).
const TO_NEWSPEAK3_REFUSALS: [(&str, &str); 11] = [
    (
        "language/class/nesting/a_forward_between_clauses_pushes_the_next_on_the_replacement",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/class/nesting/parenthesized_receiver_does_not_see_factory_parameters",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/class/nesting/parenthesized_receiver_once_per_enclosing_object",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/class/nesting/parenthesized_receiver_return_ends_only_its_clause",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/class/nesting/parenthesized_receiver_return_ends_the_clause",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/class/nesting/parenthesized_receiver_self_super_outer",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/class/nesting/the_creation_marker_spans_every_clause",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/module/root_with_a_parenthesized_receiver_is_refused",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/syntax/dialect_newspeak_next",
        "syntax.next.inheritance-clause.parenthesized",
    ),
    (
        "language/syntax/newspeaknext_strings",
        "syntax.next.conversion",
    ),
    (
        "library/mirror-builder/every_clause_is_evaluated_again_in_order",
        "syntax.next.inheritance-clause.parenthesized",
    ),
];

/// The NewspeakNext goldens, by name below `goldens/`, whose program
/// holds NewspeakNext source as its data, as `SOURCE_AS_DATA` holds
/// Newspeak3's.
const TO_NEWSPEAK3_SOURCE_AS_DATA: [&str; 1] =
    ["library/mirror-builder/a_parenthesized_receiver_is_evaluated_for_every_class_object"];

/// The Newspeak3 goldens, by name below `goldens/`, whose program holds
/// Newspeak source as its data -- a declaration's text handed to the
/// MirrorBuilder, which parses it in the dialect of the module it edits,
/// or a declaration's source printed -- so that the text it holds or
/// prints is Newspeak3's however its own module is written: converted,
/// each runs otherwise than recorded, which `source_as_data_runs_otherwise`
/// holds it to, so that the list stays exact.
const SOURCE_AS_DATA: [&str; 90] = [
    "library/mirror-builder/a_body_less_class_made_a_value_checks_its_instances",
    "library/mirror-builder/a_builder_of_a_removed_class_is_refused",
    "library/mirror-builder/a_changed_clause_list_pairs_levels_by_the_classes_its_clauses_name",
    "library/mirror-builder/a_changed_slot_initializer_reaches_only_new_instances",
    "library/mirror-builder/a_class_made_a_value_leaves_no_weak_holder",
    "library/mirror-builder/a_class_object_made_during_the_evaluation_fails_the_commit",
    "library/mirror-builder/a_class_reparented_off_value_under_a_value_s_slot_is_refused",
    "library/mirror-builder/a_class_side_method_is_added_and_removed",
    "library/mirror-builder/a_clause_answering_a_metaclass_is_refused",
    "library/mirror-builder/a_clause_answering_no_class_is_refused",
    "library/mirror-builder/a_clause_runs_only_for_the_class_objects_a_program_reaches",
    "library/mirror-builder/a_clause_that_installs_fails_the_commit",
    "library/mirror-builder/a_clause_that_signals_changes_nothing",
    "library/mirror-builder/a_colliding_identity_is_refused",
    "library/mirror-builder/a_cyclic_superclass_is_refused",
    "library/mirror-builder/a_dead_value_does_not_refuse_a_root_reparented_off_value",
    "library/mirror-builder/a_dead_value_holding_a_class_reparented_off_value_does_not_refuse",
    "library/mirror-builder/a_failed_atomic_install_changes_nothing",
    "library/mirror-builder/a_failed_edit_leaves_the_builder_as_it_was",
    "library/mirror-builder/a_failed_install_changes_nothing",
    "library/mirror-builder/a_gained_mixin_level_starts_nil_beside_a_subclass_level",
    "library/mirror-builder/a_level_naming_a_class_that_gains_a_body_applies_its_mixin",
    "library/mirror-builder/a_level_naming_a_class_that_loses_its_body_applies_what_it_applies",
    "library/mirror-builder/a_lost_mixin_level_leaves_a_subclass_level_its_values",
    "library/mirror-builder/a_method_that_installs_finishes_with_its_old_code",
    "library/mirror-builder/a_migration_keeps_the_identity_hash",
    "library/mirror-builder/a_migration_sends_nothing_to_a_hostile_object",
    "library/mirror-builder/a_mixin_applied_twice_keeps_both_levels_slots",
    "library/mirror-builder/a_mixin_clause_is_added",
    "library/mirror-builder/a_module_and_an_edit_install_as_one",
    "library/mirror-builder/a_module_named_by_as_keeps_its_given_id",
    "library/mirror-builder/a_module_reparented_off_value_under_its_values_is_refused",
    "library/mirror-builder/a_module_root_made_a_value_leaves_no_weak_holder",
    "library/mirror-builder/a_mutable_slot_added_to_a_value_class_with_instances_is_refused",
    "library/mirror-builder/a_nested_class_is_added",
    "library/mirror-builder/a_nested_class_is_replaced_and_its_instances_migrate",
    "library/mirror-builder/a_nested_class_object_survives_an_enclosing_slot_edit",
    "library/mirror-builder/a_nested_value_class_under_a_superclass_reparented_onto_value_is_instantiated",
    "library/mirror-builder/a_nested_value_class_without_instances_under_a_superclass_reparented_off_value_refuses_its_instantiation",
    "library/mirror-builder/a_removed_slot_keeps_the_others",
    "library/mirror-builder/a_rename_to_an_existing_member_is_refused",
    "library/mirror-builder/a_renamed_nested_class_answers_its_new_name",
    "library/mirror-builder/a_renamed_root_rewrites_its_module_id",
    "library/mirror-builder/a_reparenting_onto_a_builtin_keeps_instances_ordinary_objects",
    "library/mirror-builder/a_reparenting_onto_value_keeps_its_instances_only_when_their_slots_hold_values",
    "library/mirror-builder/a_reparenting_onto_value_that_drops_the_mutable_slot_is_installed",
    "library/mirror-builder/a_replaced_method_answers_the_new_value",
    "library/mirror-builder/a_replaced_slot_is_nil_and_the_others_kept",
    "library/mirror-builder/a_shadowing_slot_added_to_a_subclass_starts_nil",
    "library/mirror-builder/a_slot_added_to_a_superclass_under_a_shadowing_one_starts_nil",
    "library/mirror-builder/a_slot_of_a_lost_level_goes_and_a_gained_one_starts_nil",
    "library/mirror-builder/a_subclass_in_another_module_migrates",
    "library/mirror-builder/a_superclass_change_reparents_every_class_object",
    "library/mirror-builder/a_superclass_reparented_off_value_under_a_nested_value_is_refused",
    "library/mirror-builder/a_superclass_slot_is_seen_by_a_subclass_instance",
    "library/mirror-builder/a_value_class_reparented_over_a_mutable_slot_is_refused",
    "library/mirror-builder/a_value_class_without_instances_takes_a_mutable_slot",
    "library/mirror-builder/a_version_change_is_installed_in_place",
    "library/mirror-builder/a_weak_map_loses_the_entry_whose_key_became_a_value",
    "library/mirror-builder/an_access_change_is_installed",
    "library/mirror-builder/an_added_method_is_invisible_until_install",
    "library/mirror-builder/an_added_nested_class_with_a_clause",
    "library/mirror-builder/an_added_slot_is_nil_on_an_old_instance",
    "library/mirror-builder/an_applying_and_a_named_class_change_in_one_install",
    "library/mirror-builder/an_atomic_install_takes_only_builders",
    "library/mirror-builder/an_enclosing_edit_keeps_a_nested_edit",
    "library/mirror-builder/an_enclosing_source_shows_a_nested_edit",
    "library/mirror-builder/an_error_subclass_migrates",
    "library/mirror-builder/an_identity_method_added_to_a_value_class_with_instances_is_refused",
    "library/mirror-builder/an_implicit_send_is_rebound_by_an_enclosing_edit",
    "library/mirror-builder/an_install_from_the_clause_of_a_creation_in_progress_is_refused",
    "library/mirror-builder/an_instance_whose_class_becomes_a_value_while_its_factory_runs_is_under_construction",
    "library/mirror-builder/an_instance_whose_factory_runs_while_its_class_becomes_a_value_leaves_its_weak_slot",
    "library/mirror-builder/an_interrupted_initializer_raises_when_its_slots_changed",
    "library/mirror-builder/an_interrupted_initializer_runs_on_when_its_slots_stayed",
    "library/mirror-builder/an_old_closure_keeps_its_code",
    "library/mirror-builder/an_untouched_clause_level_keeps_its_values_when_a_named_class_gains_a_body",
    "library/mirror-builder/an_untouched_clause_level_keeps_its_values_when_a_named_class_loses_its_body",
    "library/mirror-builder/clauses_run_in_the_order_their_class_objects_were_made",
    "library/mirror-builder/the_builder_source_answers_the_staged_declaration",
    "library/mirror-builder/two_builders_install_as_one",
    "library/mirror-builder/two_builders_of_one_class_are_refused",
    "library/mirror-builder/two_classes_made_values_together_may_hold_each_other",
    "library/mirror-builder/two_nested_class_objects_see_one_edit",
    "library/object/an_abstract_method_an_edit_replaced_is_still_named",
    "library/value/an_instance_whose_class_stops_inheriting_value_loses_its_construction_mark",
    "runtime/jit/own_slots",
    "runtime/optimizer/an_edit_below_an_inlined_frame",
    "runtime/optimizer/an_edit_while_an_optimized_frame_is_below",
    "runtime/optimizer/reading_a_frame_leaves_its_raw_receiver",
];

fn main() {
    let arguments = Arguments::from_args();
    let mut trials = vec![Trial::test(
        "the_refused_goldens_are_exactly_the_decided_ones",
        the_refused_goldens_are_exactly_the_decided_ones,
    )];
    for program in common::golden_programs() {
        let Some(direction) = direction_of(&program) else {
            continue;
        };
        let name = common::golden_name(&program);
        let mut names: Vec<String> = LOWERINGS
            .iter()
            .map(|lowering| format!("{EVERY_CONVERTED_GOLDEN}::{lowering}::{name}"))
            .collect();
        names.push(format!("source_as_data_runs_otherwise::{name}"));
        if !common::any_selected(&arguments, names.iter().map(String::as_str)) {
            continue;
        }
        if direction
            .decided_refusals
            .iter()
            .any(|(refused, _)| *refused == name)
        {
            continue;
        }
        if direction.source_as_data.contains(&name.as_str()) {
            let path = program.clone();
            let trial_name = name.clone();
            trials.push(Trial::test(
                format!("source_as_data_runs_otherwise::{name}"),
                move || source_as_data_runs_otherwise(&path, &trial_name, direction),
            ));
            continue;
        }
        let skipped = common::expectation_of(&program).skipped().is_some();
        for lowering in LOWERINGS {
            let path = program.clone();
            let trial_name = name.clone();
            trials.push(
                Trial::test(
                    format!("{EVERY_CONVERTED_GOLDEN}::{lowering}::{name}"),
                    move || {
                        runs_converted(&path, &trial_name, lowering, direction)
                            .map_err(Failed::from)
                    },
                )
                .with_ignored_flag(skipped),
            );
        }
    }
    libtest_mimic::run(&arguments, trials).exit();
}

/// Each `.ns` file of `program` -- the file itself or a project's
/// modules -- with its text, its line breaks line feeds: a checkout may
/// write them otherwise, and Newspeak3 keeps a carriage return in a
/// multi-line string's value, which no conversion is about.
fn sources(program: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    if program.is_dir() {
        collect(program, &mut files);
    } else {
        files.push(program.to_path_buf());
    }
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            (path, text.replace("\r\n", "\n"))
        })
        .collect()
}

fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("a readable directory") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "ns") {
            files.push(path);
        }
    }
}

/// The direction `program` converts in: every module of it written in
/// that direction's `from` dialect and accepted by `parse`. A golden
/// whose module the parser refuses pins that refusal, the same in both
/// dialects' runs, and has nothing to convert.
fn direction_of(program: &Path) -> Option<&'static Direction> {
    let sources = sources(program);
    DIRECTIONS.iter().find(|direction| {
        sources.iter().all(|(_, text)| {
            ns_syntax::lexer::dialect_of(text) == direction.source && ns_syntax::parse(text).is_ok()
        })
    })
}

/// `program` converted to `direction`'s dialect in a scratch directory --
/// a file of the same name, or a project's directory with every module
/// converted -- run under `lowering` and held to its recorded outcome.
fn runs_converted(
    program: &Path,
    name: &str,
    lowering: &str,
    direction: &Direction,
) -> Result<(), Failure> {
    let expectation = common::expectation_of(program);
    let directory =
        ScratchDirectory::new(&format!("converted-{lowering}-{}", name.replace('/', "-")));
    let converted_program = if program.is_dir() {
        copy_directory(program, directory.path());
        directory.path().to_path_buf()
    } else {
        directory.join(&program.file_name().expect("a file name").to_string_lossy())
    };
    for (path, text) in sources(program) {
        let relative = if program.is_dir() {
            path.strip_prefix(program).expect("inside the project")
        } else {
            Path::new(path.file_name().expect("a file name"))
        };
        let converted = ns_syntax::convert_source(&text, direction.target).map_err(|refusals| {
            let described: Vec<String> = refusals
                .iter()
                .map(|refusal| format!("{} ({})", refusal.message, refusal.rule))
                .collect();
            Failure::Conversion(format!("{} is refused: {described:?}", path.display()))
        })?;
        std::fs::write(directory.path().join(relative), converted)
            .map_err(|error| Failure::Conversion(format!("write the converted module: {error}")))?;
    }
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next"))
        .arg("run")
        .arg(&converted_program)
        .arg("--lowering")
        .arg(lowering)
        .args(common::program_arguments(program))
        .output()
        .map_err(|error| Failure::Conversion(format!("run ns-next: {error}")))?;
    common::compare(
        &output,
        &expectation,
        &format!(
            "converted to {:?}, under the {lowering} lowering",
            direction.target
        ),
    )
    .map_err(Failure::Outcome)
}

/// A golden of a direction's source-as-data list converts -- every module, each text
/// read back as its converted module by `convert_source`'s own check --
/// and runs, otherwise than its recorded outcome, under the optimized
/// lowering: its entry is still needed, and hides no defect of the
/// conversion of its own code.
fn source_as_data_runs_otherwise(
    program: &Path,
    name: &str,
    direction: &Direction,
) -> Result<(), Failed> {
    match runs_converted(program, name, "optimized", direction) {
        Ok(()) => Err(format!(
            "{name} runs to its outcome converted: take it out of its source-as-data list"
        )
        .into()),
        Err(Failure::Outcome(_)) => Ok(()),
        Err(Failure::Conversion(message)) => Err(message.into()),
    }
}

/// Copies every file below `from` into `target_directory`, the project's file and any
/// data beside its modules among them.
fn copy_directory(from: &Path, target_directory: &Path) {
    for entry in std::fs::read_dir(from).expect("a readable directory") {
        let path = entry.expect("a directory entry").path();
        let target = target_directory.join(path.file_name().expect("a file name"));
        if path.is_dir() {
            std::fs::create_dir_all(&target).expect("create a directory");
            copy_directory(&path, &target);
        } else {
            std::fs::copy(&path, &target).expect("copy a file");
        }
    }
}

/// Every golden in a direction's decided refusals is refused, each
/// refusal naming the rule its entry records, and every other golden
/// `parse` accepts converts.
fn the_refused_goldens_are_exactly_the_decided_ones() -> Result<(), Failed> {
    let mut found = Vec::new();
    for program in common::golden_programs() {
        let Some(direction) = direction_of(&program) else {
            continue;
        };
        let name = common::golden_name(&program);
        for (path, text) in sources(&program) {
            if let Err(refusals) = ns_syntax::convert_source(&text, direction.target) {
                for refusal in refusals {
                    found.push((name.clone(), refusal.rule, path.display().to_string()));
                }
            }
        }
    }
    let decided: Vec<(&str, &str)> = DIRECTIONS
        .iter()
        .flat_map(|direction| direction.decided_refusals.iter().copied())
        .collect();
    let mut unexpected = Vec::new();
    for (name, rule, path) in &found {
        if !decided.contains(&(name.as_str(), *rule)) {
            unexpected.push(format!("{path}: {rule}"));
        }
    }
    let unrefused: Vec<&str> = decided
        .iter()
        .filter(|(name, rule)| {
            !found
                .iter()
                .any(|(found_name, found_rule, _)| found_name == name && found_rule == rule)
        })
        .map(|(name, _)| *name)
        .collect();
    if unexpected.is_empty() && unrefused.is_empty() {
        return Ok(());
    }
    Err(
        format!("refused but not decided: {unexpected:?}; decided but not refused: {unrefused:?}")
            .into(),
    )
}
