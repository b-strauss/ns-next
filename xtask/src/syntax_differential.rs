//! The `lean` group's differential run of the grammar
//! (`docs/design/formal-model.md`, "The differential run"): every `.ns`
//! source of the repository's corpus, goldens, core library and
//! benchmarks and the formal model's syntax fixtures is parsed by
//! `ns-syntax` through `ns-next-analyzer dump-syntax` -- each module by
//! `parse` and `parse_for_editor`, each code body by `parse_code_body` in
//! the dialect its directory names -- the lines written into
//! `target/formal-model/dump-syntax.jsonl`, and the formal model's
//! compiled `syntax-differential` compares each with what the reference
//! parser and `abstractOf` read of the same file. Then `syntax-round-trip`
//! decodes every line of the same dump and the analyzer's recorded line of
//! a module with every node kind with the model's `FromJson` and writes
//! it again, byte for byte. Any disagreement or difference fails the gate;
//! each runner's last line, the counts compared, is printed.

use std::path::Path;
use std::time::Duration;

use crate::lexer_differential;

/// The directories whose modules are compared, relative to the
/// repository's root: every module the repository runs, parses or
/// ships, and the formal model's module fixtures.
pub const MODULE_DIRECTORIES: [&str; 5] = [
    "corpus",
    "goldens",
    "crates/ns-runtime/core-library",
    "benchmarks",
    // Refusals under every rule, the dialects and the ordered choices,
    // which no source above has: the refusal comparison runs at every
    // gate.
    "formal-model/fixtures/syntax/modules",
];

/// The directory of the code-body fixtures, relative to the repository's
/// root: a directory a dialect, named as `dump-syntax --code-body` takes
/// it, each code body read in it.
pub const CODE_BODY_DIRECTORY: &str = "formal-model/fixtures/syntax/code-bodies";

/// The dialects a code body is read in, each the name of its directory
/// under `CODE_BODY_DIRECTORY`.
pub const DIALECTS: [&str; 2] = ["Newspeak3", "NewspeakNext"];

/// The dump, relative to the repository's root.
pub const DUMP: &str = "target/formal-model/dump-syntax.jsonl";

/// The analyzer's recorded line of a module with every node kind the
/// abstract syntax has, relative to the repository's root, which the
/// round trip reads beside the dump.
pub const EVERY_NODE_KIND: &str = "crates/ns-analyzer/tests/fixtures/syntax/every_node_kind.json";

/// What one comparison reads: the modules, and each dialect's code
/// bodies, every file relative to the repository's root.
pub struct Sources {
    pub modules: Vec<String>,
    pub code_bodies: Vec<(&'static str, Vec<String>)>,
}

/// Every compared file, relative to `root`, with `/` between its
/// components and sorted.
pub fn sources(root: &Path) -> Result<Sources, String> {
    let modules = lexer_differential::names_under(root, &MODULE_DIRECTORIES)?;
    let code_bodies = DIALECTS
        .iter()
        .map(|dialect| {
            let directory = format!("{CODE_BODY_DIRECTORY}/{dialect}");
            lexer_differential::names_under(root, &[directory.as_str()])
                .map(|names| (*dialect, names))
        })
        .collect::<Result<_, _>>()?;
    Ok(Sources {
        modules,
        code_bodies,
    })
}

/// The analyzer built, every source dumped, the runners built and run, in
/// the repository's root so that the dump's relative names resolve.
pub fn check(root: &Path, formal_model: &Path) -> Result<(), String> {
    let sources = sources(root)?;
    compare(root, formal_model, &sources, DUMP, None)?;
    lexer_differential::run_model(root, formal_model, "syntax-round-trip", DUMP, None)?;
    lexer_differential::run_model(
        root,
        formal_model,
        "syntax-round-trip",
        EVERY_NODE_KIND,
        None,
    )
}

/// The analyzer built, `sources` dumped into `dump`, relative to `root`,
/// the modules first and then each dialect's code bodies, and
/// `syntax-differential` built and run over the dump, each dump's process
/// and the runner refused once it has run for `limit` where one is given;
/// its lines are printed.
pub fn compare(
    root: &Path,
    formal_model: &Path,
    sources: &Sources,
    dump: &str,
    limit: Option<Duration>,
) -> Result<(), String> {
    let analyzer = lexer_differential::build_analyzer(root)?;
    let mut buffered = lexer_differential::create_dump(root, dump)?;
    lexer_differential::dump_in_parallel(
        &analyzer,
        root,
        &["dump-syntax"],
        &sources.modules,
        limit,
        &mut buffered,
    )?;
    for (dialect, names) in &sources.code_bodies {
        if !names.is_empty() {
            lexer_differential::dump_in_parallel(
                &analyzer,
                root,
                &["dump-syntax", "--code-body", dialect],
                names,
                limit,
                &mut buffered,
            )?;
        }
    }
    lexer_differential::finish_dump(root, dump, buffered)?;
    lexer_differential::run_model(root, formal_model, "syntax-differential", dump, limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The formal model's syntax fixtures, relative to the repository's
    /// root, which their index lists.
    const FIXTURES: &str = "formal-model/fixtures/syntax";

    fn repository_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the repository's root")
    }

    /// Every directory compared holds sources, every dialect code bodies,
    /// and the names are relative, `/`-separated and sorted, so that a
    /// moved directory cannot leave the run comparing nothing.
    #[test]
    fn the_sources_are_found_under_every_directory() {
        let sources = sources(repository_root()).expect("the sources");
        for directory in MODULE_DIRECTORIES {
            assert!(
                sources
                    .modules
                    .iter()
                    .any(|name| name.starts_with(&format!("{directory}/"))),
                "{directory}"
            );
        }
        assert!(sources.modules.iter().all(|name| !name.contains('\\')));
        assert!(sources.modules.is_sorted());
        assert_eq!(sources.code_bodies.len(), DIALECTS.len());
        for (dialect, names) in &sources.code_bodies {
            assert!(!names.is_empty(), "{dialect}");
            assert!(names.is_sorted());
        }
    }

    /// The fixtures' index names every fixture, once and in its
    /// directory's order, and nothing else, so that a fixture added
    /// without saying what it pins, or a line left for one removed, fails
    /// here.
    #[test]
    fn the_fixtures_index_names_every_fixture() {
        let root = repository_root();
        let directory = root.join(FIXTURES);
        let mut found = Vec::new();
        lexer_differential::collect(&directory, &mut found).expect("the fixtures");
        let mut files: Vec<String> = found
            .iter()
            .map(|path| lexer_differential::relative_name(&directory, path))
            .collect();
        files.sort();
        let index = std::fs::read_to_string(directory.join("README.md")).expect("the index");
        let listed: Vec<String> = index
            .lines()
            .filter_map(|line| line.strip_prefix("- `"))
            .map(|rest| rest.split('`').next().expect("a name").to_string())
            .collect();
        assert!(!files.is_empty());
        // The modules are listed first and each dialect's code bodies
        // after them, every directory's files in their order.
        let mut sorted = listed.clone();
        sorted.sort();
        assert_eq!(sorted, files);
        for file in &files {
            let directory = file.rsplit_once('/').map_or("", |(directory, _)| directory);
            let in_directory: Vec<&String> = listed
                .iter()
                .filter(|name| name.rsplit_once('/').map(|(parent, _)| parent) == Some(directory))
                .collect();
            assert!(in_directory.is_sorted(), "{directory}");
        }
    }
}
