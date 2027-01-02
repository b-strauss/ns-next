//! What a changed path asks of the formal model's gate at a pull request
//! (`.github/lean-paths.txt`, read by `lean.yml`'s step "Decide the
//! extent"): the whole group `lean`, or `lean-sources`, which leaves out
//! the long and the generated inputs. A path that stood under the wrong
//! class would turn those off for a change they check, silently, so the
//! tests here hold the list to the workflow's triggers, to the
//! directories the differential runs read, to the chapters the grammar
//! blocks stand in and to what the dumps name of the runtime, and run the
//! workflow's own script over a scratch repository where a system bash
//! is to be had.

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
        crate::checkout::text(root().join(path))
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
        let known = |path: &&str| matches!(class(path).as_deref(), Some("sources" | "outside"));
        if !paths.is_empty() && paths.iter().all(known) {
            "lean-sources"
        } else {
            "lean"
        }
    }

    const GOLDEN: &str = "goldens/language/block/closure_variables.ns";
    const CHAPTER: &str = "docs/spec/language/grammar.md";

    /// Changes that run the short group: sources and the two chapters,
    /// alone or together, and what no step reads, beside them or alone.
    const SHORT: [&[&str]; 10] = [
        &[GOLDEN],
        &["goldens/a name with spaces and an \u{e4}.ns"],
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
        &["crates/ns-runtime/src/vm.rs", "docs/design/dispatch.md"],
    ];

    /// Paths each of which runs the whole group: those the long or the
    /// generated inputs depend on, then those the list does not know.
    const WHOLE: [&str; 17] = [
        "formal-model/FormalModel/Dialect.lean",
        "formal-model/fixtures/syntax/modules/a_new_one.ns",
        "crates/ns-syntax/src/lexer.rs",
        "crates/ns-runtime/src/number_literal.rs",
        "crates/ns-runtime/src/arbitrary_integer/addition.rs",
        "xtask/src/main.rs",
        ".github/workflows/lean.yml",
        LIST,
        "editors/jetbrains/build.gradle.kts",
        "Cargo.lock",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "crates/ns-analyzer/src/main.rs",
        "crates/ns-memory/src/reach.rs",
        "crates/ns-runtime/build.rs",
        "a-new-directory/file.ns",
        "goldens/language/block/closure_variables.ns.orig",
    ];

    #[test]
    fn a_change_to_sources_or_what_no_step_reads_runs_the_short_group() {
        for paths in SHORT {
            assert_eq!(group_for(paths), "lean-sources", "{paths:?}");
        }
    }

    /// Whatever stands beside such a path; so does an empty change.
    #[test]
    fn anything_else_runs_the_whole_group() {
        for path in WHOLE {
            assert_eq!(group_for(&[path]), "lean", "{path}");
            assert_eq!(group_for(&[GOLDEN, path, CHAPTER]), "lean", "{path}");
        }
        assert_eq!(group_for(&[]), "lean");
    }

    /// Every pattern matches a file git tracks, and one without a `*` is
    /// that file's name, so that a file moved or removed leaves no line
    /// behind that classes nothing.
    #[test]
    fn every_pattern_matches_a_tracked_file() {
        let output = std::process::Command::new("git")
            .args(["ls-files", "-z"])
            .current_dir(root())
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git ls-files failed");
        let tracked = String::from_utf8(output.stdout).expect("paths in UTF-8");
        for (_, pattern) in listed() {
            assert!(
                tracked.split('\0').any(|path| matches(&pattern, path)),
                "{pattern}"
            );
        }
    }

    /// What follows each `prefix` in `text`: the names taken through it.
    fn names_after<'text>(text: &'text str, prefix: &str) -> Vec<&'text str> {
        text.match_indices(prefix)
            .map(|(position, _)| &text[position + prefix.len()..])
            .collect()
    }

    /// Whether `text` names a crate of the workspace the runtime builds on,
    /// but `ns-syntax`, whose every file asks for the whole group.
    fn names_another_crate(text: &str) -> bool {
        text.contains("ns_memory::") || text.contains("ns_assembler::")
    }

    /// The runtime's code is `outside` but for the reader of number
    /// literals and its arithmetic, because a dump runs no more of it: the
    /// dumps name nothing else of `ns-runtime`, the reader nothing but
    /// `ArbitraryInteger` and no module in a file of its own, which would
    /// be `outside` unseen, and the arithmetic nothing beyond its
    /// directory.
    #[test]
    fn a_dump_runs_no_more_of_the_runtime_than_the_list_says() {
        for dump in [
            "crates/ns-analyzer/src/syntax_dump.rs",
            "crates/ns-analyzer/src/token_dump.rs",
            "crates/ns-analyzer/src/commands/dump_syntax.rs",
            "crates/ns-analyzer/src/commands/dump_tokens.rs",
        ] {
            let text = read(dump);
            assert_eq!(
                text.matches("ns_runtime").count(),
                text.matches("ns_runtime::number_literal").count(),
                "{dump} names more of the runtime than its number reader"
            );
        }
        let reader = "crates/ns-runtime/src/number_literal.rs";
        let text = read(reader);
        for name in names_after(&text, "crate::") {
            assert!(
                name.starts_with("ArbitraryInteger;"),
                "{reader}: {name:.40}"
            );
        }
        let (code, _) = text
            .split_once("\nmod tests {")
            .expect("the reader's tests end it");
        assert!(!code.contains("super::"), "{reader} names its parent");
        assert!(!names_another_crate(&text), "{reader} names another crate");
        assert!(
            !text.lines().any(|line| {
                let line = line.trim();
                line.ends_with(';') && line.split(' ').any(|word| word == "mod")
            }),
            "{reader} has a module in a file of its own, which the list needs a `whole` line for"
        );
        let arithmetic = root().join("crates/ns-runtime/src/arbitrary_integer");
        for entry in std::fs::read_dir(arithmetic).expect("the arithmetic") {
            let path = entry.expect("an entry").path();
            let file = path.display();
            assert!(
                path.is_file(),
                "{file}: a directory this test does not read"
            );
            let text = crate::checkout::text(&path);
            for name in names_after(&text, "crate::") {
                assert!(
                    name.starts_with("arbitrary_integer::"),
                    "{file}: {name:.40}"
                );
            }
            assert!(!text.contains("super::super"), "{file} names its parent");
            assert!(!names_another_crate(&text), "{file} names another crate");
            if path.ends_with("mod.rs") {
                let (code, _) = text
                    .split_once("\nmod tests {")
                    .expect("the module's tests end it");
                assert!(!code.contains("super::"), "{file} names its parent");
            }
        }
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

    /// The workflow's own script, run as GitHub runs it over a scratch
    /// repository. Not on Windows, whose `bash` on the path may be another
    /// system's; the workflow runs on Linux.
    #[cfg(unix)]
    mod script {
        use super::{CHAPTER, GOLDEN, LIST, SHORT, WHOLE, read};
        use std::path::{Path, PathBuf};
        use std::process::Command;

        /// A repository of its own, removed when dropped, a failing test's
        /// too.
        struct Repository(PathBuf);

        impl Drop for Repository {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        impl Repository {
            /// A repository whose first commit, tagged `base`, holds the
            /// list, a source and a file of `ns-syntax`.
            fn new(name: &str) -> Repository {
                let path = std::env::temp_dir()
                    .join(format!("ns-next-lean-extent-{name}-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&path);
                std::fs::create_dir_all(&path).expect("a scratch directory");
                let repository = Repository(path);
                repository.git(&["init", "-q"]);
                repository.write(LIST, &read(LIST));
                repository.write(GOLDEN, "a golden\n");
                repository.write("crates/ns-syntax/src/moved.ns", "a text that moves\n");
                repository.commit();
                repository.git(&["tag", "base"]);
                repository
            }

            fn path(&self) -> &Path {
                &self.0
            }

            fn git(&self, arguments: &[&str]) {
                let status = Command::new("git")
                    .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
                    .args(["-c", "core.autocrlf=false"])
                    .args(arguments)
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .current_dir(self.path())
                    .status()
                    .expect("git runs");
                assert!(status.success(), "git {arguments:?}");
            }

            fn write(&self, file: &str, text: &str) {
                let path = self.path().join(file);
                std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
                std::fs::write(path, text).expect("a file");
            }

            fn commit(&self) {
                self.git(&["add", "--all"]);
                self.git(&["commit", "-q", "--allow-empty", "-m", "a change"]);
            }

            /// Back at `base`, `change` made and committed.
            fn changed(&self, change: impl FnOnce(&Repository)) {
                self.git(&["checkout", "-q", "--detach", "base"]);
                change(self);
                self.commit();
            }

            /// The group the script writes for an `event` whose base is
            /// `base`.
            fn decided(&self, event: &str, base: &str) -> String {
                let output = self.path().join(".git/step-output");
                std::fs::write(&output, "").expect("the step's output");
                let run = Command::new("bash")
                    .args(["--noprofile", "--norc", "-eo", "pipefail", "-c"])
                    .arg(script())
                    .env("EVENT", event)
                    .env("BASE", base)
                    .env("RUNNER_TEMP", self.path().join(".git"))
                    .env("GITHUB_OUTPUT", &output)
                    .current_dir(self.path())
                    .output()
                    .expect("bash runs");
                assert!(run.status.success(), "the step failed: {run:?}");
                std::fs::read_to_string(output)
                    .expect("the step's output")
                    .trim_end()
                    .to_string()
            }
        }

        /// The `run:` block of the workflow's step `extent`.
        fn script() -> String {
            let workflow = read(".github/workflows/lean.yml");
            let block: Vec<&str> = workflow
                .lines()
                .skip_while(|line| line.trim() != "id: extent")
                .skip_while(|line| line.trim() != "run: |")
                .skip(1)
                .map_while(|line| {
                    if line.is_empty() {
                        Some(line)
                    } else {
                        line.strip_prefix("          ")
                    }
                })
                .collect();
            assert!(!block.is_empty(), "the step has a script");
            block.join("\n")
        }

        /// The script decides as the tests' own decision does, over the
        /// same changes.
        #[test]
        fn it_decides_every_change_as_the_tests_do() {
            let repository = Repository::new("changes");
            let decide = |paths: &[&str]| {
                repository.changed(|repository| {
                    for path in paths {
                        let before = std::fs::read_to_string(repository.path().join(path))
                            .unwrap_or_default();
                        repository.write(path, &format!("{before}# changed\n"));
                    }
                });
                repository.decided("pull_request", "base")
            };
            for paths in SHORT {
                assert_eq!(decide(paths), "group=lean-sources", "{paths:?}");
            }
            for path in WHOLE {
                assert_eq!(decide(&[path]), "group=lean", "{path}");
                assert_eq!(decide(&[GOLDEN, path, CHAPTER]), "group=lean", "{path}");
            }
            assert_eq!(decide(&[]), "group=lean");
        }

        /// Whatever it cannot read or decide runs the whole group: no
        /// base, one git does not know, another event, a list that is
        /// missing or empty; and a file moved out of a path that asks for
        /// it counts by its old name.
        #[test]
        fn it_never_skips_on_doubt() {
            let repository = Repository::new("doubt");
            repository.changed(|repository| repository.write(GOLDEN, "changed\n"));
            assert_eq!(
                repository.decided("pull_request", "base"),
                "group=lean-sources"
            );
            assert_eq!(repository.decided("pull_request", ""), "group=lean");
            let unknown = "1234567890123456789012345678901234567890";
            assert_eq!(repository.decided("pull_request", unknown), "group=lean");
            for event in ["push", "workflow_dispatch"] {
                assert_eq!(repository.decided(event, ""), "group=lean", "{event}");
            }
            repository.changed(|repository| {
                repository.git(&["mv", "crates/ns-syntax/src/moved.ns", "goldens/moved.ns"]);
            });
            assert_eq!(repository.decided("pull_request", "base"), "group=lean");
            // Only the list's copy in the checkout goes, no path of the diff.
            repository.changed(|repository| repository.write(GOLDEN, "changed\n"));
            repository.write(LIST, "");
            assert_eq!(repository.decided("pull_request", "base"), "group=lean");
            std::fs::remove_file(repository.path().join(LIST)).expect("the list");
            assert_eq!(repository.decided("pull_request", "base"), "group=lean");
        }
    }

    /// The list reads alike in the workflow's bash and in these tests: LF
    /// line ends, a known class, one space, and a pattern whose only
    /// character with a meaning of its own is one `*` at most.
    #[test]
    fn every_line_reads_alike_in_bash_and_here() {
        // As the checkout has it, which `checkout::text` would hide.
        let text = std::fs::read_to_string(root().join(LIST)).expect("the list");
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
