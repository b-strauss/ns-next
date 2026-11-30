//! The paths whose change makes a pull request run the runtime's gates
//! (`.github/runtime-paths.txt`, read by `tests.yml`'s `changes` job):
//! every crate `ns-next` is built from and everything the gates run. A
//! crate the list missed would let a change to it through without a
//! stress run, silently, so the tests here hold the list to the
//! workspace's dependencies.

/// The list's prefixes: every line but a blank one and a `#` comment.
#[cfg(test)]
fn listed_prefixes(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask lies inside the repository")
    }

    fn prefixes() -> Vec<String> {
        let text = std::fs::read_to_string(root().join(".github/runtime-paths.txt"))
            .expect("the runtime paths are listed");
        listed_prefixes(&text)
    }

    fn listed(path: &str) -> bool {
        prefixes()
            .iter()
            .any(|prefix| path.starts_with(prefix.as_str()))
    }

    /// The directories, relative to the root and ending in `/`, of the
    /// crates the crate at `directory` depends on by path, normal, dev and
    /// build dependencies alike, and its own, transitively.
    fn path_dependencies(directory: &str, found: &mut BTreeSet<String>) {
        if !found.insert(directory.to_string()) {
            return;
        }
        let manifest = std::fs::read_to_string(root().join(directory).join("Cargo.toml"))
            .expect("a crate's manifest");
        let manifest: toml::Table = manifest.parse().expect("a manifest is TOML");
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let mut tables: Vec<&toml::Table> = Vec::new();
            if let Some(table) = manifest.get(section).and_then(toml::Value::as_table) {
                tables.push(table);
            }
            if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
                for target in targets.values() {
                    if let Some(table) = target.get(section).and_then(toml::Value::as_table) {
                        tables.push(table);
                    }
                }
            }
            for table in tables {
                for dependency in table.values() {
                    let Some(path) = dependency.get("path").and_then(toml::Value::as_str) else {
                        continue;
                    };
                    let joined = Path::new(directory).join(path);
                    let mut normal = Vec::new();
                    for component in joined.components() {
                        match component {
                            std::path::Component::ParentDir => {
                                normal.pop();
                            }
                            std::path::Component::Normal(name) => {
                                normal.push(name.to_string_lossy().into_owned());
                            }
                            _ => {}
                        }
                    }
                    path_dependencies(&format!("{}/", normal.join("/")), found);
                }
            }
        }
    }

    /// Every crate `ns-next` is built from -- the assembler and the memory
    /// layer among them, which the runtime links -- is a listed prefix.
    #[test]
    fn every_crate_ns_next_is_built_from_is_listed() {
        let mut crates = BTreeSet::new();
        path_dependencies("crates/ns-cli/", &mut crates);
        for expected in [
            "crates/ns-cli/",
            "crates/ns-runtime/",
            "crates/ns-syntax/",
            "crates/ns-tooling/",
            "crates/ns-memory/",
            "crates/ns-assembler/",
        ] {
            assert!(crates.contains(expected), "{expected} among {crates:?}");
        }
        for directory in &crates {
            assert!(
                prefixes().contains(directory),
                "{directory} is built into ns-next but not listed"
            );
        }
    }

    /// What the gates run and how: the tasks, the programs they run, the
    /// build's and nextest's settings and the workflows themselves.
    #[test]
    fn what_the_gates_run_is_listed() {
        for path in [
            "xtask/src/main.rs",
            "goldens/language/block/closure_variables.ns",
            "corpus/runnable.toml",
            "benchmarks/micro/README.md",
            ".config/nextest.toml",
            ".cargo/config.toml",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".github/workflows/tests.yml",
            ".github/actions/from-archive/action.yml",
            ".github/runtime-paths.txt",
        ] {
            assert!(listed(path), "{path} is not listed");
        }
    }

    /// The analyzer and the plugin change nothing a stress mode reaches.
    #[test]
    fn the_analyzer_and_the_plugin_are_not_listed() {
        for path in [
            "crates/ns-analyzer/src/lib.rs",
            "editors/jetbrains/build.gradle.kts",
            "docs/OPEN-WORK.md",
        ] {
            assert!(!listed(path), "{path} is listed");
        }
    }

    /// The list reads alike in the workflow's bash, which neither trims a
    /// line nor drops a carriage return, and in these tests: a prefix with
    /// trailing space or a CRLF line would match no path in the CI and turn
    /// every pull request's runtime gates off unseen.
    #[test]
    fn every_line_is_its_own_trimmed_form() {
        let text = std::fs::read_to_string(root().join(".github/runtime-paths.txt"))
            .expect("the runtime paths are listed");
        assert!(!text.contains('\r'), "the list has LF line ends only");
        for line in text.split('\n') {
            assert_eq!(line, line.trim(), "{line:?} has surrounding space");
        }
    }

    /// Blank lines and comments are no prefixes.
    #[test]
    fn comments_and_blank_lines_are_skipped() {
        assert_eq!(
            listed_prefixes("# a comment\n\ncrates/ns-cli/\n  xtask/  \n"),
            ["crates/ns-cli/", "xtask/"]
        );
    }
}
