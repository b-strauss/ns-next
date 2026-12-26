//! The `lean` group's generated inputs (`docs/design/formal-model.md`,
//! "The differential run"): the formal model's `generate-lexical` writes
//! random sequences of atoms with their near misses, drawn from a seed
//! fresh at every run and printed in the log, and every text of up to
//! four characters over its reduced alphabet into
//! `target/formal-model/generated/newspeak3/`, and the same of
//! NewspeakNext -- each text after its language id, its catalogue's and
//! its alphabet's own numbers and letters among them, the exhaustive texts
//! up to three characters -- into
//! `target/formal-model/generated/newspeakNext/`, and the lexer's differential run
//! compares `ns-syntax`'s lexer with the model's over them; then the
//! generated programs (`generated_programs.rs`) are written and compared
//! by the grammar's; and the plugin's `lexerComparisonTest` compares the
//! Kotlin lexer with `ns-syntax`'s over the texts and the programs, so
//! that the second lexer meets every input the model met, generated
//! afresh at every run and never committed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::{generated_programs, lexer_differential};

/// How many random sequences the gate draws, each with its near misses.
const RANDOM_TEXTS: u64 = 10_000;

/// The longest exhaustive texts the gate writes of Newspeak3.
const EXHAUSTIVE_LENGTH: u64 = 4;

/// The longest exhaustive texts the gate writes of NewspeakNext, whose
/// alphabet is larger by its base prefixes' letters: three characters
/// meet every near tie of a separator and a prefix -- `1__`, `0x_`,
/// `_.`, `0b2` -- in about a twentieth of four's texts.
const NEXT_EXHAUSTIVE_LENGTH: u64 = 3;

/// Where the gate's texts are written, relative to the repository's root.
const GENERATED: &str = "target/formal-model/generated";

/// Where the gate's Newspeak3 texts are written.
const GENERATED_NEWSPEAK3: &str = "target/formal-model/generated/newspeak3";

/// Where the gate's NewspeakNext texts are written.
const GENERATED_NEWSPEAK_NEXT: &str = "target/formal-model/generated/newspeakNext";

/// The dump of every compared text, relative to the repository's root.
const DUMP: &str = "target/formal-model/generated-dump.jsonl";

/// The variable that names the generated texts to the plugin's build,
/// which hands them to `LexerComparisonTest` and declares them an input.
const PLUGIN_TEXTS_VARIABLE: &str = "NS_NEXT_GENERATED_LEXER_TEXTS";

/// The variable that names the analyzer the gate built to the plugin's
/// build, which then runs no Cargo build of its own.
const PLUGIN_ANALYZER_VARIABLE: &str = "NS_NEXT_BUILT_LANGUAGE_SERVER";

/// How many near misses the generator writes beside each random text:
/// `mutationsPerText` in `Generate.lean`.
const NEAR_MISSES_PER_TEXT: u64 = 7;

/// How many characters the reduced alphabet of the exhaustive texts
/// holds: `reducedAlphabet` in `Generate.lean`.
const REDUCED_ALPHABET: u64 = 27;

/// How many characters NewspeakNext's reduced alphabet holds:
/// `reducedAlphabetOf .newspeakNext`, the base prefixes' `x`, `o` and
/// `b` and the `\` of an escape besides.
const NEXT_REDUCED_ALPHABET: u64 = 31;

/// The variable that names the seed of the random texts, so that a run's
/// failure is repeated by setting it to the seed its log printed.
pub const SEED_VARIABLE: &str = "NS_NEXT_LEXICAL_SEED";

/// The seed of this run: `variable`'s, or one from the clock.
pub fn seed(variable: &str) -> Result<u64, String> {
    match std::env::var(variable) {
        Ok(value) => value
            .parse()
            .map_err(|error| format!("{variable}={value}: {error}")),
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

/// A generator's arguments for `random` inputs of `dialect`, where it
/// names one, from `seed` and the exhaustive inputs up to `length`,
/// written into `directory`.
fn generator_arguments(
    dialect: Option<&str>,
    random: u64,
    seed: u64,
    length: u64,
    directory: &str,
) -> Vec<String> {
    let named = dialect
        .into_iter()
        .flat_map(|dialect| ["--dialect".to_string(), dialect.to_string()]);
    named
        .chain([
            "--random".to_string(),
            random.to_string(),
            "--seed".to_string(),
            seed.to_string(),
            "--exhaustive".to_string(),
            length.to_string(),
            directory.to_string(),
        ])
        .collect()
}

/// How many files `generate-lexical` writes for `random` sequences and
/// the exhaustive texts up to `length` over an alphabet of `alphabet`
/// characters: each sequence with its near misses, and every text of
/// each length from 0.
fn expected_files(random: u64, length: u64, alphabet: u64) -> u64 {
    let exhaustive: u64 = (0..=length)
        .map(|text_length| alphabet.pow(u32::try_from(text_length).expect("a short length")))
        .sum();
    random * (1 + NEAR_MISSES_PER_TEXT) + exhaustive
}

/// What one run of a generator writes: the executable and its name, the
/// dialect its `--dialect` names where it is given one, how
/// many random inputs from which seed, the exhaustive length, the
/// directory relative to the repository's root, and how many files those
/// arguments ask for.
pub struct Generation<'run> {
    pub generator: &'run Path,
    pub name: &'run str,
    pub dialect: Option<&'run str>,
    pub random: u64,
    pub seed: u64,
    pub length: u64,
    pub directory: &'run str,
    pub expected: u64,
}

/// The generation's directory, relative to `root`, emptied, then written
/// by its generator, run in the repository's root; its line is printed.
/// The files it wrote are counted too, so that a generator that answered
/// success without writing every input it was asked for -- a seed whose
/// draws failed, leaving the exhaustive inputs alone to compare -- fails
/// here rather than passing on what it wrote.
pub fn generate(root: &Path, generation: &Generation) -> Result<(), String> {
    let arguments = generator_arguments(
        generation.dialect,
        generation.random,
        generation.seed,
        generation.length,
        generation.directory,
    );
    let directory = root.join(generation.directory);
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("remove {}: {error}", directory.display()))?;
    }
    let output = Command::new(generation.generator)
        .args(&arguments)
        .current_dir(root)
        .output()
        .map_err(|error| format!("start {}: {error}", generation.generator.display()))?;
    if !output.status.success() {
        return Err(failure(generation.name, &output));
    }
    print!("{}", String::from_utf8_lossy(&output.stdout));
    let written = files_under(&directory)?.len() as u64;
    if written != generation.expected {
        return Err(format!(
            "{} wrote {written} files into {} where {} were asked",
            generation.name,
            directory.display(),
            generation.expected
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

/// A formal model's executable built by `lake build`, and its path.
pub fn build_model_executable(formal_model: &Path, name: &str) -> Result<PathBuf, String> {
    let lake = Command::new("lake")
        .args(["build", name])
        .current_dir(formal_model)
        .output()
        .map_err(|error| format!("start lake build: {error}"))?;
    if !lake.status.success() {
        return Err(failure(&format!("lake build {name}"), &lake));
    }
    Ok(formal_model
        .join(".lake")
        .join("build")
        .join("bin")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
}

/// The texts generated and compared with the model, then the programs
/// generated and compared, then both compared by the plugin's lexer
/// comparison; each phase's time printed.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let generator = build_model_executable(formal_model, "generate-lexical")?;
    let seed = seed(SEED_VARIABLE)?;
    println!("seed {seed} (repeat with {SEED_VARIABLE}={seed})");
    let started = Instant::now();
    // A run of an earlier layout leaves no text the comparison would read.
    let generated = root.join(GENERATED);
    if generated.exists() {
        std::fs::remove_dir_all(&generated)
            .map_err(|error| format!("remove {}: {error}", generated.display()))?;
    }
    generate(
        root,
        &Generation {
            generator: &generator,
            name: "generate-lexical",
            dialect: Some("newspeak3"),
            random: RANDOM_TEXTS,
            seed,
            length: EXHAUSTIVE_LENGTH,
            directory: GENERATED_NEWSPEAK3,
            expected: expected_files(RANDOM_TEXTS, EXHAUSTIVE_LENGTH, REDUCED_ALPHABET),
        },
    )?;
    generate(
        root,
        &Generation {
            generator: &generator,
            name: "generate-lexical",
            dialect: Some("newspeakNext"),
            random: RANDOM_TEXTS,
            seed,
            length: NEXT_EXHAUSTIVE_LENGTH,
            directory: GENERATED_NEWSPEAK_NEXT,
            expected: expected_files(RANDOM_TEXTS, NEXT_EXHAUSTIVE_LENGTH, NEXT_REDUCED_ALPHABET),
        },
    )?;
    println!("generated in {:.1?}", started.elapsed());
    let compared = Instant::now();
    let names = lexer_differential::names_under(root, &[GENERATED])?;
    lexer_differential::compare(root, formal_model, &names, DUMP, None)?;
    println!("compared in {:.1?}", compared.elapsed());
    generated_programs::check(root, formal_model)?;
    let plugin = Instant::now();
    // Cargo is asked again, at no cost where the binary is current, since
    // another build of the workspace may have replaced it meanwhile.
    let analyzer = lexer_differential::build_analyzer(root)?;
    let status = crate::gradle_command(root)
        .args(["-p", "editors/jetbrains", "lexerComparisonTest"])
        .env(PLUGIN_ANALYZER_VARIABLE, &analyzer)
        .env(PLUGIN_TEXTS_VARIABLE, root.join(GENERATED))
        .env(
            generated_programs::PLUGIN_PROGRAMS_VARIABLE,
            root.join(generated_programs::GENERATED),
        )
        .current_dir(root)
        .status()
        .map_err(|error| format!("start the plugin's Gradle wrapper: {error}"))?;
    if !status.success() {
        return Err(format!(
            "the plugin's lexerComparisonTest over {GENERATED} and {} failed ({status})",
            generated_programs::GENERATED
        ));
    }
    println!("compared by the plugin's lexer in {:.1?}", plugin.elapsed());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plugin's build reads every variable the gate sets for it: one it
    /// did not read would leave the comparison without the texts or the
    /// programs, or with a workspace build before it, and pass.
    #[test]
    fn the_plugins_build_reads_every_variable_the_gate_sets() {
        let build = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../editors/jetbrains/build.gradle.kts"),
        )
        .expect("the plugin's build");
        for variable in [
            PLUGIN_ANALYZER_VARIABLE,
            PLUGIN_TEXTS_VARIABLE,
            generated_programs::PLUGIN_PROGRAMS_VARIABLE,
        ] {
            assert!(
                build.contains(&format!("environmentVariable(\"{variable}\")")),
                "{variable}"
            );
        }
    }
}
