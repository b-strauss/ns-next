//! The `lean` group's generated programs (`docs/design/formal-model.md`,
//! "The differential run"), the grammar's counterpart of the generated
//! texts: the formal model's `generate-syntax` writes random derivations
//! of the grammar, each walked over the table of the dialect its header
//! selects and proved to read back as exactly
//! the tree it was derived as (`parseText_print`), with their near
//! misses, drawn from a seed fresh at every run and printed in the log,
//! and every sequence of up to three tokens over its reduced token
//! alphabet in seven frames -- a code body, and a class declaration's
//! head, a class header and an instance side in a module of each
//! dialect, each in the dialect's own brackets -- into
//! `target/formal-model/generated-programs/`;
//! the grammar's differential run (`syntax_differential.rs`) compares
//! `ns-syntax`'s parser with the reference parser over them, every random
//! program, near miss and framed sequence as a module, the sequences of
//! the code-body frame as code bodies in each dialect. Then the editor's
//! bracket-repair pass is held to the parser over every program of both
//! directories `parse` accepts, each also nested in an outer class: it
//! places each class's header, sides, bodies and members where `parse`
//! reads them (`ns-syntax`'s `parser::repair::tests`,
//! `on_generated_programs_the_placements_are_parses_members`). The
//! plugin's lexer comparison reads the same directory
//! (`generated_texts.rs`). The programs are written at every run and
//! never committed.

use std::path::Path;
use std::process::Command;
use std::time::Instant;

use crate::generated_texts::{self, Generation};
use crate::{lexer_differential, syntax_differential};

/// How many random programs the gate draws, each with its near misses.
const RANDOM_PROGRAMS: u64 = 10_000;

/// The longest exhaustive token sequences the gate writes: the largest
/// length whose sequences, in every frame, the gate writes and compares
/// in about two and a half minutes (`docs/design/formal-model.md`, "The differential run").
const EXHAUSTIVE_LENGTH: u64 = 3;

/// Where the gate's programs are written, relative to the repository's
/// root.
pub const GENERATED: &str = "target/formal-model/generated-programs";

/// The dump of every compared program, relative to the repository's root.
const DUMP: &str = "target/formal-model/generated-programs-dump.jsonl";

/// The variable that names the generated programs to the plugin's build,
/// which hands them to `LexerComparisonTest` beside the generated texts.
pub const PLUGIN_PROGRAMS_VARIABLE: &str = "NS_NEXT_GENERATED_SYNTAX_PROGRAMS";

/// How many near misses the generator writes beside each random program:
/// `nearMissesPerProgram` in `Grammar/Generate.lean`.
const NEAR_MISSES_PER_PROGRAM: u64 = 6;

/// How many tokens the reduced token alphabet holds: `tokenAlphabet` in
/// `Grammar/Generate.lean`, whose length a theorem there pins.
const TOKEN_ALPHABET: u64 = 46;

/// The frames the exhaustive sequences stand in, each the name of its
/// directory: `ExhaustiveFrame.all` in `Grammar/Generate.lean`.
const FRAMES: [&str; 7] = [
    "code-body",
    "class-declaration",
    "class-header",
    "instance-side",
    "class-declaration-newspeaknext",
    "class-header-newspeaknext",
    "instance-side-newspeaknext",
];

/// The frame whose sequences are read as code bodies, the others as
/// modules.
const CODE_BODY_FRAME: &str = "code-body";

/// The dialects the code-body frame's sequences are read in, each
/// sequence once in each, so that a production one dialect has of its
/// own meets them.
const CODE_BODY_DIALECTS: [&str; 2] = syntax_differential::DIALECTS;

/// The variable that names the seed of the random programs, so that a
/// run's failure is repeated by setting it to the seed its log printed.
pub const SEED_VARIABLE: &str = "NS_NEXT_SYNTAX_SEED";

/// How many files `generate-syntax` writes for `random` programs and the
/// exhaustive sequences up to `length`: each program with its near
/// misses, and every sequence of each length from 0 over the reduced
/// alphabet in every frame.
fn expected_files(random: u64, length: u64) -> u64 {
    let sequences: u64 = (0..=length)
        .map(|sequence_length| {
            TOKEN_ALPHABET.pow(u32::try_from(sequence_length).expect("a short length"))
        })
        .sum();
    random * (1 + NEAR_MISSES_PER_PROGRAM) + sequences * FRAMES.len() as u64
}

/// What the grammar's comparison reads of the generated programs: every
/// file a module but the code-body frame's, which are code bodies read in
/// each dialect.
fn sources(root: &Path) -> Result<syntax_differential::Sources, String> {
    let module_directories: Vec<String> = std::iter::once(format!("{GENERATED}/random"))
        .chain(
            FRAMES
                .iter()
                .filter(|frame| **frame != CODE_BODY_FRAME)
                .map(|frame| format!("{GENERATED}/exhaustive/{frame}")),
        )
        .collect();
    let module_directories: Vec<&str> = module_directories.iter().map(String::as_str).collect();
    let modules = lexer_differential::names_under(root, &module_directories)?;
    let code_body_directory = format!("{GENERATED}/exhaustive/{CODE_BODY_FRAME}");
    let code_bodies = lexer_differential::names_under(root, &[code_body_directory.as_str()])?;
    Ok(syntax_differential::Sources {
        modules,
        code_bodies: CODE_BODY_DIALECTS
            .iter()
            .map(|dialect| (*dialect, code_bodies.clone()))
            .collect(),
    })
}

/// The programs generated, then compared with the model by the grammar's
/// differential run; each phase's time printed.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let generator = generated_texts::build_model_executable(formal_model, "generate-syntax")?;
    let seed = generated_texts::seed(SEED_VARIABLE)?;
    println!("seed {seed} (repeat with {SEED_VARIABLE}={seed})");
    let started = Instant::now();
    generated_texts::generate(
        root,
        &Generation {
            generator: &generator,
            name: "generate-syntax",
            dialect: None,
            random: RANDOM_PROGRAMS,
            seed,
            length: EXHAUSTIVE_LENGTH,
            directory: GENERATED,
            expected: expected_files(RANDOM_PROGRAMS, EXHAUSTIVE_LENGTH),
        },
    )?;
    println!("generated in {:.1?}", started.elapsed());
    let compared = Instant::now();
    syntax_differential::compare(root, formal_model, &sources(root)?, DUMP, None)?;
    println!("compared in {:.1?}", compared.elapsed());
    let placed = Instant::now();
    check_placements(root)?;
    println!("placements compared in {:.1?}", placed.elapsed());
    Ok(())
}

/// The test that holds the bracket-repair pass's placements to `parse`'s
/// over every generated program `parse` accepts.
const PLACEMENT_TEST: &str =
    "parser::repair::tests::on_generated_programs_the_placements_are_parses_members";

/// The bracket-repair pass's placements held to `parse`'s over the
/// generated programs, built without debug assertions in the profile
/// `release-checks`, as the size tests are, so that the half a million
/// files read take seconds. Nextest fails a run its filter leaves empty,
/// so a renamed test fails the gate rather than passing it unrun.
fn check_placements(root: &Path) -> Result<(), String> {
    let filter = format!("test(={PLACEMENT_TEST})");
    let status = Command::new(crate::cargo())
        .args([
            "nextest",
            "run",
            "--cargo-profile",
            "release-checks",
            "--package",
            "ns-syntax",
            "--lib",
            "--no-tests",
            "fail",
            "--no-capture",
            "-E",
            filter.as_str(),
        ])
        .env("NS_NEXT_REPAIR_PLACEMENTS", "all")
        .env("NS_NEXT_REPAIR_PROGRAMS", root.join(GENERATED))
        .current_dir(root)
        .status()
        .map_err(|error| format!("start the placement check: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "the bracket-repair pass placed a generated program otherwise than `parse` ({status})"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The count the gate holds `generate-syntax` to: every program with
    /// its six near misses, and the sequences of lengths 0 to 3 over 46
    /// tokens in each of seven frames: a code body, and a class
    /// declaration's head, a class header and an instance side in a
    /// module of each dialect.
    #[test]
    fn the_expected_files_count_programs_near_misses_and_framed_sequences() {
        assert_eq!(expected_files(0, 0), 7);
        assert_eq!(expected_files(10, 1), 70 + 7 * 47);
        assert_eq!(
            expected_files(10_000, 3),
            70_000 + 7 * (1 + 46 + 46 * 46 + 46 * 46 * 46)
        );
    }

    /// The code-body frame's sequences are read in every dialect a code
    /// body has.
    #[test]
    fn the_code_bodies_are_read_in_each_dialect() {
        assert_eq!(CODE_BODY_DIALECTS, ["Newspeak3", "NewspeakNext"]);
    }
}
