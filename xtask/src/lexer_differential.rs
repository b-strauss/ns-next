//! The `lean` group's differential run of the lexer
//! (`docs/design/formal-model.md`, "The differential run"): every `.ns`
//! source of the repository's corpus, goldens, core library and
//! benchmarks is lexed by `ns-syntax` through `ns-next-analyzer
//! dump-tokens`, the documents written into
//! `target/formal-model/dump-tokens.jsonl`, and the formal model's
//! compiled `lexer-differential` compares each with what the proved lexer
//! reads of the same file. Any disagreement fails the gate; the runner's
//! last line, the counts compared, is printed.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The directories whose sources are compared, relative to the
/// repository's root: every module the repository runs, parses or
/// ships, and the formal model's lexical fixtures.
pub const SOURCE_DIRECTORIES: [&str; 5] = [
    "corpus",
    "goldens",
    "crates/ns-runtime/core-library",
    "benchmarks",
    // Near ties and refused texts, which no source above has: the
    // refusal comparison runs at every gate.
    "formal-model/fixtures/lexical",
];

/// The dump, relative to the repository's root.
pub const DUMP: &str = "target/formal-model/dump-tokens.jsonl";

/// How many files one `dump-tokens` takes: few enough that the command
/// line stays well inside Windows' 32,767 characters.
const FILES_PER_DUMP: usize = 100;

/// The `.ns` files under `directory`, recursively.
fn collect(directory: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("read {}: {error}", directory.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("read {}: {error}", directory.display()))?
            .path();
        if path.is_dir() {
            collect(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "ns") {
            found.push(path);
        }
    }
    Ok(())
}

/// Every compared file, relative to `root`, with `/` between its
/// components and sorted, so that the dump and the runner's lines read
/// alike on every platform and run.
pub fn sources(root: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for directory in SOURCE_DIRECTORIES {
        collect(&root.join(directory), &mut found)?;
    }
    let mut names: Vec<String> = found
        .iter()
        .map(|path| {
            let relative = path.strip_prefix(root).unwrap_or(path);
            relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    names.sort();
    Ok(names)
}

/// A command's failure, with its status and its standard error.
fn failure(what: &str, output: &std::process::Output) -> String {
    format!(
        "{what} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

/// The analyzer built, every source dumped, the runner built and run,
/// in the repository's root so that the dump's relative names resolve.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let built = Command::new("cargo")
        .args([
            "build",
            "-q",
            "-p",
            "ns-analyzer",
            "--bin",
            "ns-next-analyzer",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("start cargo build: {error}"))?;
    if !built.status.success() {
        return Err(failure("cargo build -p ns-analyzer", &built));
    }
    let analyzer = root
        .join("target")
        .join("debug")
        .join(format!("ns-next-analyzer{}", std::env::consts::EXE_SUFFIX));
    let names = sources(root)?;
    let mut dump = Vec::new();
    for chunk in names.chunks(FILES_PER_DUMP) {
        let output = Command::new(&analyzer)
            .arg("dump-tokens")
            .args(chunk)
            .current_dir(root)
            .output()
            .map_err(|error| format!("start {}: {error}", analyzer.display()))?;
        if !output.status.success() {
            return Err(failure("ns-next-analyzer dump-tokens", &output));
        }
        dump.extend_from_slice(&output.stdout);
    }
    let path = root.join(DUMP);
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("create {}: {error}", directory.display()))?;
    }
    std::fs::write(&path, &dump).map_err(|error| format!("write {}: {error}", path.display()))?;
    let lake = Command::new("lake")
        .args(["build", "lexer-differential"])
        .current_dir(formal_model)
        .output()
        .map_err(|error| format!("start lake build: {error}"))?;
    if !lake.status.success() {
        return Err(failure("lake build lexer-differential", &lake));
    }
    // Run directly rather than through `lake exe`, which needs the formal
    // model's directory for its toolchain, so that the dump's names
    // resolve against the root.
    let runner = formal_model
        .join(".lake")
        .join("build")
        .join("bin")
        .join(format!(
            "lexer-differential{}",
            std::env::consts::EXE_SUFFIX
        ));
    let output = Command::new(&runner)
        .arg(DUMP)
        .current_dir(root)
        .output()
        .map_err(|error| format!("start {}: {error}", runner.display()))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    print!("{printed}");
    if !output.status.success() {
        return Err(failure("lexer-differential", &output));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every directory compared holds sources, and the names are relative,
    /// `/`-separated and sorted, so that a moved directory cannot leave
    /// the run comparing nothing.
    #[test]
    fn the_sources_are_found_under_every_directory() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the repository's root");
        let names = sources(root).expect("the sources");
        for directory in SOURCE_DIRECTORIES {
            assert!(
                names
                    .iter()
                    .any(|name| name.starts_with(&format!("{directory}/"))),
                "{directory}"
            );
        }
        assert!(names.iter().all(|name| !name.contains('\\')));
        assert!(names.is_sorted());
    }
}
