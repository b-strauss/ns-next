//! What a changed path asks of the formal model's gate at a pull request
//! (`.github/lean-paths.txt`, read by `lean.yml`'s step "Decide the
//! extent"): the whole group `lean`, or `lean-sources`, which leaves out
//! the long and the generated inputs. A path that stood under the wrong
//! class would turn those off for a change they check, silently, so the
//! tests here hold the list to the workflow's triggers, to the
//! directories the differential runs read and to the chapters the
//! grammar blocks stand in.

#[cfg(test)]
mod tests {
    use crate::{grammar_blocks, lexer_differential, syntax_differential};
    use std::collections::BTreeSet;
    use std::path::Path;

    const LIST: &str = ".github/lean-paths.txt";

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask lies inside the repository")
    }

    fn read(path: &str) -> String {
        std::fs::read_to_string(root().join(path)).expect("a file of the repository")
    }

    /// The list's lines, each its class and its pattern.
    fn listed() -> Vec<(String, String)> {
        read(LIST)
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let (class, pattern) = line.split_once(' ').expect("a class and a pattern");
                (class.to_string(), pattern.to_string())
            })
            .collect()
    }

    /// Whether `path` matches `pattern` as bash's `case` matches it, for a
    /// pattern of at most one `*`, which
    /// `every_line_reads_alike_in_bash_and_here` holds each to.
    fn matches(pattern: &str, path: &str) -> bool {
        match pattern.split_once('*') {
            Some((before, after)) => path
                .strip_prefix(before)
                .is_some_and(|rest| rest.ends_with(after)),
            None => path == pattern,
        }
    }

    /// The class of the first line `path` matches.
    fn class(path: &str) -> Option<String> {
        listed()
            .into_iter()
            .find(|(_, pattern)| matches(pattern, path))
            .map(|(class, _)| class)
    }

    /// The group a pull request changing `paths` runs, decided as the
    /// workflow decides it.
    fn group_for(paths: &[&str]) -> &'static str {
        let classes: Vec<Option<String>> = paths.iter().map(|path| class(path)).collect();
        let named = |class: &Option<String>, name: &str| class.as_deref() == Some(name);
        let may_be_short = classes
            .iter()
            .all(|class| named(class, "sources") || named(class, "outside"));
        if may_be_short && classes.iter().any(|class| named(class, "sources")) {
            "lean-sources"
        } else {
            "lean"
        }
    }

    const GOLDEN: &str = "goldens/language/block/closure_variables.ns";
    const CHAPTER: &str = "docs/spec/language/grammar.md";

    /// Sources and the two chapters, alone, together or beside what no
    /// step reads, run the short group.
    #[test]
    fn a_change_to_sources_runs_the_short_group() {
        for paths in [
            &[GOLDEN][..],
            &["corpus/modules/Streams.ns"],
            &["crates/ns-runtime/core-library/platform/TimeFactory.ns"],
            &["benchmarks/micro/bench_send.ns"],
            &[CHAPTER],
            &["docs/spec/language/lexical-structure.md"],
            &[GOLDEN, CHAPTER],
            &[
                GOLDEN,
                "goldens/language/block/closure_variables.toml",
                "crates/ns-runtime/src/vm.rs",
                "docs/design/dispatch.md",
            ],
        ] {
            assert_eq!(group_for(paths), "lean-sources", "{paths:?}");
        }
    }

    /// One path the long or the generated inputs depend on, or one the
    /// list does not know, runs the whole group whatever stands beside it;
    /// so does a change that names no source, and an empty one.
    #[test]
    fn anything_else_runs_the_whole_group() {
        for path in [
            "formal-model/FormalModel/Dialect.lean",
            "formal-model/fixtures/syntax/modules/a_new_one.ns",
            "crates/ns-syntax/src/lexer.rs",
            "crates/ns-runtime/src/number_literal.rs",
            "crates/ns-runtime/src/arbitrary_integer/addition.rs",
            "xtask/src/main.rs",
            ".github/workflows/lean.yml",
            LIST,
            "editors/jetbrains/build.gradle.kts",
            // Unknown to the list.
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            "crates/ns-analyzer/src/main.rs",
            "crates/ns-memory/src/reach.rs",
            "crates/ns-runtime/build.rs",
            "a-new-directory/file.ns",
            "goldens/language/block/closure_variables.ns.orig",
        ] {
            assert_eq!(group_for(&[path]), "lean", "{path}");
            assert_eq!(group_for(&[GOLDEN, path, CHAPTER]), "lean", "{path}");
        }
        assert_eq!(group_for(&["docs/design/dispatch.md"]), "lean");
        assert_eq!(group_for(&[]), "lean");
    }

    /// Every file the differential runs over the sources read, but the
    /// formal model's fixtures, is a source, and so is every chapter whose
    /// blocks are checked.
    #[test]
    fn what_the_short_group_reads_is_listed_as_sources() {
        let lexed = lexer_differential::sources(root()).expect("the lexer's sources");
        let parsed = syntax_differential::sources(root()).expect("the grammar's sources");
        let mut directories = BTreeSet::new();
        for name in lexed.iter().chain(&parsed.modules) {
            let expected = if name.starts_with("formal-model/") {
                "whole"
            } else {
                directories.insert(name.split('/').next().expect("a first component"));
                "sources"
            };
            assert_eq!(class(name).as_deref(), Some(expected), "{name}");
        }
        assert_eq!(
            directories.into_iter().collect::<Vec<_>>(),
            ["benchmarks", "corpus", "crates", "goldens"]
        );
        for chapter in grammar_blocks::CHAPTERS {
            assert_eq!(class(chapter).as_deref(), Some("sources"), "{chapter}");
        }
    }

    /// The paths that start the workflow are the ones the list names as
    /// `sources` or `whole`: a trigger the list lacked would run the whole
    /// group for want of a line, and a line without a trigger would never
    /// be asked. A trigger takes a directory whole, of which the list may
    /// name the `.ns` files alone.
    #[test]
    fn the_workflows_triggers_are_the_lists_sources_and_whole_paths() {
        let workflow = read(".github/workflows/lean.yml");
        let triggers: BTreeSet<String> = workflow
            .lines()
            .map(str::trim)
            .skip_while(|line| *line != "paths:")
            .skip(1)
            .map_while(|line| line.strip_prefix("- "))
            .map(|path| path.trim_matches('"').replace("/**", "/*"))
            .collect();
        let named: BTreeSet<String> = listed()
            .into_iter()
            .filter(|(class, _)| class != "outside")
            .map(|(_, pattern)| pattern.replace("/*.ns", "/*"))
            .collect();
        assert!(!triggers.is_empty());
        assert_eq!(triggers, named);
    }

    /// The workflow reads the list, and runs a group there is under either
    /// extent.
    #[test]
    fn the_workflow_reads_the_list_and_runs_either_group() {
        let workflow = read(".github/workflows/lean.yml");
        assert!(workflow.contains(&format!("< {LIST}")));
        assert!(workflow.contains("cargo xtask gates \"$GROUP\""));
        for name in ["lean", "lean-sources"] {
            let assignment = format!("group={name}");
            assert!(
                workflow.lines().any(|line| line.trim() == assignment),
                "{name}"
            );
            assert!(crate::group(name).is_some(), "{name}");
        }
    }

    /// The list reads alike in the workflow's bash and in these tests: LF
    /// line ends, a known class, one space, and a pattern whose only
    /// character with a meaning of its own is one `*` at most.
    #[test]
    fn every_line_reads_alike_in_bash_and_here() {
        let text = read(LIST);
        assert!(!text.contains('\r'), "the list has LF line ends only");
        for line in text.lines() {
            assert_eq!(line, line.trim(), "{line:?} has surrounding space");
        }
        for (class, pattern) in listed() {
            assert!(
                ["sources", "whole", "outside"].contains(&class.as_str()),
                "{class}"
            );
            assert!(pattern.matches('*').count() <= 1, "{pattern}");
            assert!(
                !pattern.contains([' ', '?', '[', ']', '\\', '(', ')', '|', '$', '~']),
                "{pattern}"
            );
        }
    }
}
