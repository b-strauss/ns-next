//! The `lean` group's generated texts (`docs/design/formal-model.md`,
//! "The differential run"): the formal model's `generate-lexical` writes
//! random sequences of atoms with their near misses, drawn from a seed
//! fresh at every run and printed in the log, and every text of up to
//! four characters over its reduced alphabet into
//! `target/formal-model/generated/`; the differential run compares
//! `ns-syntax`'s lexer with the model's over them; and the plugin's
//! `lexerComparisonTest` compares the Kotlin lexer with `ns-syntax`'s over
//! the same texts, so that the second lexer meets every text the model
//! met, generated afresh at every run and never committed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::lexer_differential;

/// How many random sequences the gate draws, each with its near misses.
const RANDOM_TEXTS: u64 = 10_000;

/// The longest exhaustive texts the gate writes.
const EXHAUSTIVE_LENGTH: u64 = 4;

/// Where the gate's texts are written, relative to the repository's root.
const GENERATED: &str = "target/formal-model/generated";

/// The dump of every compared text, relative to the repository's root.
const DUMP: &str = "target/formal-model/generated-dump.jsonl";

/// The variable that names the generated texts to the plugin's build,
/// which hands them to `LexerComparisonTest` and declares them an input.
const PLUGIN_TEXTS_VARIABLE: &str = "NS_NEXT_GENERATED_LEXER_TEXTS";

/// How many near misses the generator writes beside each random text:
/// `mutationsPerText` in `Generate.lean`.
const NEAR_MISSES_PER_TEXT: u64 = 6;

/// How many characters the reduced alphabet of the exhaustive texts
/// holds: `reducedAlphabet` in `Generate.lean`.
const REDUCED_ALPHABET: u64 = 27;

/// The variable that names the seed of the random texts, so that a run's
/// failure is repeated by setting it to the seed its log printed.
pub const SEED_VARIABLE: &str = "NS_NEXT_LEXICAL_SEED";

/// The seed of this run: the variable's, or one from the clock.
fn seed() -> Result<u64, String> {
    match std::env::var(SEED_VARIABLE) {
        Ok(value) => value
            .parse()
            .map_err(|error| format!("{SEED_VARIABLE}={value}: {error}")),
        Err(_) => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| format!("read the clock: {error}"))?;
            Ok(now
                .as_secs()
                .wrapping_mul(1_000_000_000)
                .wrapping_add(u64::from(now.subsec_nanos())))
        }
    }
}

/// A command's failure, with its status and its standard error.
fn failure(what: &str, output: &std::process::Output) -> String {
    format!(
        "{what} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

/// The generator's arguments for `random` sequences from `seed` and the
/// exhaustive texts up to `length`, written into `directory`.
fn generator_arguments(random: u64, seed: u64, length: u64, directory: &str) -> Vec<String> {
    vec![
        "--random".to_string(),
        random.to_string(),
        "--seed".to_string(),
        seed.to_string(),
        "--exhaustive".to_string(),
        length.to_string(),
        directory.to_string(),
    ]
}

/// How many files `generate-lexical` writes for `random` sequences and
/// the exhaustive texts up to `length`: each sequence with its near
/// misses, and every text of each length from 0 over the reduced
/// alphabet.
fn expected_files(random: u64, length: u64) -> u64 {
    let exhaustive: u64 = (0..=length)
        .map(|text_length| {
            REDUCED_ALPHABET.pow(u32::try_from(text_length).expect("a short length"))
        })
        .sum();
    random * (1 + NEAR_MISSES_PER_TEXT) + exhaustive
}

/// `directory`, relative to `root`, emptied, then written by
/// `generate-lexical` with `random` sequences from `seed` and the
/// exhaustive texts up to `length`, run in the repository's root; its
/// line is printed. The files it wrote are counted too, so that a
/// generator that answered success without writing every text it was
/// asked for -- a seed whose draws failed, leaving the exhaustive texts
/// alone to compare -- fails here rather than passing on what it wrote.
fn generate(
    root: &Path,
    generator: &Path,
    random: u64,
    seed: u64,
    length: u64,
    directory: &str,
) -> Result<(), String> {
    let arguments = generator_arguments(random, seed, length, directory);
    let directory = root.join(directory);
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("remove {}: {error}", directory.display()))?;
    }
    let output = Command::new(generator)
        .args(&arguments)
        .current_dir(root)
        .output()
        .map_err(|error| format!("start {}: {error}", generator.display()))?;
    if !output.status.success() {
        return Err(failure("generate-lexical", &output));
    }
    print!("{}", String::from_utf8_lossy(&output.stdout));
    let written = files_under(&directory)?.len() as u64;
    let expected = expected_files(random, length);
    if written != expected {
        return Err(format!(
            "generate-lexical wrote {written} files into {} where {expected} were asked",
            directory.display()
        ));
    }
    Ok(())
}

/// Every file under `directory`, relative to it, sorted.
fn files_under(directory: &Path) -> Result<Vec<String>, String> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(current) = pending.pop() {
        let entries = std::fs::read_dir(&current)
            .map_err(|error| format!("read {}: {error}", current.display()))?;
        for entry in entries {
            let path = entry
                .map_err(|error| format!("read {}: {error}", current.display()))?
                .path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    let mut names: Vec<String> = found
        .iter()
        .map(|path| lexer_differential::relative_name(directory, path))
        .collect();
    names.sort();
    Ok(names)
}

/// The texts generated, compared with the model, then compared by the
/// plugin's lexer comparison; each phase's time printed.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let lake = Command::new("lake")
        .args(["build", "generate-lexical"])
        .current_dir(formal_model)
        .output()
        .map_err(|error| format!("start lake build: {error}"))?;
    if !lake.status.success() {
        return Err(failure("lake build generate-lexical", &lake));
    }
    let generator = formal_model
        .join(".lake")
        .join("build")
        .join("bin")
        .join(format!("generate-lexical{}", std::env::consts::EXE_SUFFIX));
    let seed = seed()?;
    println!("seed {seed} (repeat with {SEED_VARIABLE}={seed})");
    let started = Instant::now();
    generate(
        root,
        &generator,
        RANDOM_TEXTS,
        seed,
        EXHAUSTIVE_LENGTH,
        GENERATED,
    )?;
    println!("generated in {:.1?}", started.elapsed());
    let compared = Instant::now();
    let names = lexer_differential::names_under(root, &[GENERATED])?;
    lexer_differential::compare(root, formal_model, &names, DUMP, None)?;
    println!("compared in {:.1?}", compared.elapsed());
    let plugin = Instant::now();
    let status = crate::gradle_command(root)
        .args(["-p", "editors/jetbrains", "lexerComparisonTest"])
        .env(PLUGIN_TEXTS_VARIABLE, root.join(GENERATED))
        .current_dir(root)
        .status()
        .map_err(|error| format!("start the plugin's Gradle wrapper: {error}"))?;
    if !status.success() {
        return Err(format!(
            "the plugin's lexerComparisonTest over {GENERATED} failed ({status})"
        ));
    }
    println!("compared by the plugin's lexer in {:.1?}", plugin.elapsed());
    Ok(())
}
