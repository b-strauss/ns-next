//! The repository's own tasks, run as `cargo xtask <task>` (the alias is in
//! `.cargo/config.toml`). Its main task is `gates`: each group of
//! `CLAUDE.md`'s table "The gates" is a group here, so that the table says
//! when a group runs and this says what it runs. The other tasks are
//! `shipped-code`, which writes the shipped modules' compiled code that the
//! gates build and test against, and `codegen`, which holds the hot
//! functions' machine code to its budgets (`codegen.rs`) in this checkout
//! or in another, given as `<tree>`, so that an older commit exported
//! there can be checked against the same budgets. Written in Rust rather than
//! a shell script so that it runs alike on every platform and can grow the
//! logic a script would make fragile -- choosing what the group `commit`
//! runs from the files a commit changes, for one (`commit_choice.rs`).
//! `unreached-tests` measures which tests no stress mode and no platform
//! reaches and which run no program, and `nextest-config` writes the
//! profiles that leave out the first (`unreached.rs`). `mcp` copies the
//! debug build to `target/mcp/`, which `.mcp.json` starts the repository's
//! MCP server from, so that the server never locks the build (`mcp.rs`).
//! `spec` checks the specification's book (`docs/spec/`) and the tests'
//! references to its rules, and renders it into `target/spec/` (`spec.rs`).
//! `archive` builds the suites into a nextest archive, which `gates`
//! runs them from with `--archive`, so that a CI run builds them once for
//! every job (`archive.rs`).

#![forbid(unsafe_code)]

mod archive;
#[cfg(test)]
mod benchmark_history;
#[cfg(test)]
mod checkout;
mod codegen;
mod commit_choice;
mod generated_programs;
mod generated_texts;
mod grammar_blocks;
mod issues;
mod lean_memory;
mod lean_paths;
mod lexer_differential;
mod long_inputs;
mod mcp;
mod references;
mod runtime_paths;
mod runtime_programs;
mod spec;
mod stress;
mod syntax_differential;
mod unreached;

use commit_choice::{Choice, GatePart, Half};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use stress::{Schedule, Seed, Suite};

const USAGE: &str = "\
usage: cargo xtask gates <group>... [--archive <file>] [--only <step>]
       cargo xtask archive <file>
       cargo xtask shipped-code [--check]
       cargo xtask codegen [<tree>]
       cargo xtask unreached-tests
       cargo xtask nextest-config
       cargo xtask stress-plan
       cargo xtask mcp
       cargo xtask spec
       cargo xtask issues [--check]
       cargo xtask references
       cargo xtask grammar-blocks

groups (CLAUDE.md, \"The gates\", says when each runs):
  commit               fmt, clippy, a check without debug assertions (profile release-checks), the suite with the reach record checked against the list of unreached tests, the doctests, the lint and the tests of the test guard, the specification's book, the issue files and their index, and, of ns-analyzer's and ns-syntax's tests, the converted goldens, parse-corpus and the plugin's check, what the files changed against HEAD can break; the costly runtime tests are left out, and each part left out is named
  commit-full          the commit group with nothing left out, as the CI runs it on Linux x64
  commit-platform      the commit-full group without what cannot differ on this platform, as the CI runs it on every other: formatting, the specification's book, the issue files, the corpus parse, the tests of ns-syntax and ns-analyzer's integration tests listed as reaching nothing the reach record knows, and on Linux on AArch64 the plugin's tests that read no machine code
  commit-full-front-end, commit-full-runtime
                       the halves of commit-full, a job each in the CI on Linux x64, both from its one archive: the front end's has the tests of ns-syntax and ns-analyzer, the converted goldens, the corpus parse and the plugin, the runtime's everything else
  commit-platform-front-end, commit-platform-runtime
                       the halves of commit-platform by the same division, a job each on every other platform, but that clippy, the check without debug assertions and the doctests are the front end's everywhere but on Linux
  analyzer             the hints' behaviour oracle and the incremental entry's shapes (profile hints)
  images               every golden through build then load (profile images)
  caches               every golden with a two-entry global cache (profile caches)
  memory               ns-memory's clippy for Linux, macOS and Windows on ARM
  benchmarks           the benchmark programs verified at full size (profile benchmarks-verify)
  stress               the suite under the seven stress runs, each several stress modes at once, or the JIT off, without the tests a run need not run, then run-corpus plain and under each run's modes: thinly paced from the constant seed 7, or the one NS_NEXT_STRESS_SEED names. `--only \"stress <run>\"` runs one, `--only \"stress <MODE>[+<MODE>...]\"` any modes over the whole list of tests
  stress-nightly       the same densely paced from a fresh seed, which it prints first, or the one NS_NEXT_STRESS_SEED names, but for the reference half of moving-code, which stays thin
  generated            fresh generated programs, each run by the interpreter alone and in machine code, under both lowerings, debugged and not, and compared: 4000 programs, half of them in the debug build and half without debug assertions, within a quarter of an hour, from a fresh seed, which it prints first, or as many as NS_NEXT_GENERATED_PROGRAMS says from the one NS_NEXT_GENERATED_SEED names; each that fails goes into target/generated-programs with the line that repeats it
  generated-debug      the half of the debug build alone, 2000 programs, from an archive too
  generated-release    the half without debug assertions alone (cargo profile release-checks), 2000 programs
  release-checks       the suite without debug assertions (cargo and nextest profile release-checks, the editor's full work sweep included), ns-runtime's clippy for aarch64-pc-windows-msvc, a target without a JIT, and for aarch64-apple-darwin, Apple's JIT
  release-checks-syntax, release-checks-rest
                       the halves of release-checks, a job each in the CI: the tests of ns-syntax, the editor's work sweep among them, and everything else
  codegen              the hot path's machine code against its budgets (cargo asm, release)
  lean                 the formal model: its proofs built (lake build), each module's peak memory held to 3 GB as it builds, then every constant held to the standard axioms and its own compiled code, every module to the root's imports (lake exe check-axioms), then the book's grammar and lexical blocks held to the model's, then the compiled lexer and parser over long inputs, the lexer against ns-syntax's over every source, the parser and the abstract syntax against ns-syntax's over every source and the syntax fixtures, the editor's recovery held to its two properties, the lexer over generated texts and the parser over generated programs, which the plugin's lexer comparison reads too
  lean-sources         the lean group without the long and the generated inputs, for a change to nothing but the sources the differential runs compare or the book's two chapters
  plugin-verification  the plugin against several IDEs (verifyPlugin buildPlugin)
  linux                in Docker: clippy, the suite without the front end's tests, the doctests and the Newspeak benchmark programs for x86_64-unknown-linux-gnu
  aarch64              in Docker: clippy for aarch64-unknown-linux-gnu, and the suite without the front end's tests under the image's qemu-aarch64
  end-of-batch         images, caches, benchmarks, release-checks, codegen and stress, by hand: the CI runs them on a pull request that changes the runtime; linux and aarch64 run on demand";

/// The variable under which a build without debug assertions panics at
/// an optimizing compile's internal failure rather than refuse the copy
/// (`ns_runtime`'s `jit::optimizing::internal_failures::PANIC_VARIABLE`,
/// whose name a test holds this to).
const INTERNAL_FAILURES_PANIC: &str = "NS_NEXT_INTERNAL_FAILURES_PANIC";

/// The command a Docker group runs its suite with, after `nextest_options`'
/// target and threads: the generated config written in the container, then
/// the profile that leaves out the listed tests no platform reaches.
fn platform_suite(nextest_options: &str) -> String {
    format!(
        "cargo xtask nextest-config && cargo nextest run --workspace \
         --config-file {WORKING_COPY}/{} --profile {} {nextest_options}",
        unreached::GENERATED_CONFIG,
        unreached::PLATFORM_PROFILE
    )
}

/// Where `ns-runtime`'s `build.rs` looks for the shipped modules' compiled
/// mixins, relative to the repository root.
const SHIPPED_CODE: &str = "crates/ns-runtime/core-library/shipped-code.bin";

/// The image the groups `linux` and `aarch64` run in, built from
/// `DOCKER_CONTEXT`'s `Dockerfile`, so that the environment they check
/// against is the repository's code.
const DOCKER_IMAGE: &str = "ns-next-gates";

/// The Dockerfile's directory, relative to the repository root: the build
/// context holds nothing else, so a build sends Docker no sources.
const DOCKER_CONTEXT: &str = "xtask/docker";

/// Where a container sees the checkout the gate runs from, read-only.
const CHECKOUT_MOUNT: &str = "/checkout";

/// The platform the image is built for and its containers run on: x86_64,
/// so that rustc runs natively and only the AArch64 binaries are emulated,
/// and so that an arm64 Docker host builds and runs the image the
/// Dockerfile describes -- emulated -- or fails clearly, rather than
/// building an arm64 image the Dockerfile does not describe.
const DOCKER_PLATFORM: &str = "linux/amd64";

/// Where a container sees the working copy it builds in.
const WORKING_COPY: &str = "/work";

/// The named volumes a container mounts, by the suffix of their name and
/// where it sees them: the working copy, so that it and the build directory
/// outlive the container and a second run builds incrementally, and the
/// build never writes into the checkout; its build directory, a volume of
/// its own, which the copy leaves alone; and cargo's registry and git
/// checkouts, so that a run downloads no crate and clones no git dependency
/// (mimalloc) an earlier one did. Each checkout has volumes of
/// its own (`volume_name`).
const VOLUMES: [(&str, &str); 4] = [
    ("work", WORKING_COPY),
    ("target", "/work/target"),
    ("registry", "/usr/local/cargo/registry"),
    ("git", "/usr/local/cargo/git"),
];

/// The name of a checkout's volume `suffix`, `ns-next-gates-<id>-<suffix>`,
/// the id a hash of the checkout's path, so that two checkouts' gates, even
/// run at once, never share a working copy, a build directory or the
/// registry and git checkouts, which cargo locks only within one container. FNV-1a, written
/// out, so that a checkout keeps its volumes across toolchains.
fn volume_name(root: &Path, suffix: &str) -> String {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let hash = root
        .to_string_lossy()
        .bytes()
        .fold(OFFSET_BASIS, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        });
    format!("ns-next-gates-{:012x}-{suffix}", hash >> 16)
}

/// Where a container sees a linked worktree's git metadata, read-only.
const GIT_MOUNT: &str = "/checkout-git";

/// A linked worktree's git metadata: the repository's common directory,
/// and the worktree's own directory relative to it. A linked worktree's
/// `.git` is a file naming that directory by a path on the host, which the
/// copy takes along but a container cannot follow, so the common directory
/// is mounted and git pointed at it (`git_arguments`). `None` for a
/// checkout whose `.git` is the directory itself, which the copy takes
/// along.
fn linked_worktree_git(root: &Path) -> Option<(PathBuf, PathBuf)> {
    if !root.join(".git").is_file() {
        return None;
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--git-dir",
            "--git-common-dir",
        ])
        .output()
        .expect("a linked worktree's gates run git to find its metadata");
    assert!(
        output.status.success(),
        "git rev-parse failed in the linked worktree {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy_owned(output.stdout);
    let mut lines = text.lines().map(PathBuf::from);
    let (Some(git_directory), Some(common_directory)) = (lines.next(), lines.next()) else {
        panic!(
            "git rev-parse named no git directory for {}",
            root.display()
        );
    };
    let relative = git_directory
        .strip_prefix(&common_directory)
        .unwrap_or_else(|_| {
            panic!(
                "the worktree's git directory {} lies outside the repository's {}",
                git_directory.display(),
                common_directory.display()
            )
        })
        .to_path_buf();
    Some((common_directory, relative))
}

/// The `docker run` arguments that give a linked worktree's container its
/// git metadata: the repository's common directory mounted read-only, and
/// `GIT_DIR` and `GIT_WORK_TREE` naming the worktree's directory in it and
/// the working copy, which is all `git ls-files` reads. None for a
/// checkout whose `.git` is a directory.
fn git_arguments(worktree: Option<(PathBuf, PathBuf)>) -> Vec<String> {
    let Some((common_directory, relative)) = worktree else {
        return Vec::new();
    };
    let relative: Vec<String> = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    vec![
        "--mount".to_string(),
        format!(
            "type=bind,source={},target={GIT_MOUNT},readonly",
            common_directory.display()
        ),
        "--env".to_string(),
        format!("GIT_DIR={GIT_MOUNT}/{}", relative.join("/")),
        "--env".to_string(),
        format!("GIT_WORK_TREE={WORKING_COPY}"),
    ]
}

/// The first step of each Docker group after the image: the checkout
/// copied into the working copy, so that uncommitted work is checked too.
/// `.git` is copied, since a test lists the tracked sources with it (a
/// linked worktree's is mounted instead, `linked_worktree_git`). What
/// a `.gitignore` names is not -- the build directories, among them the
/// plugin's Gradle caches of nearly two gigabytes, and `.temp/` -- nor is
/// `prior-art/`, which holds nothing the gates build; an excluded file is
/// also kept from `--delete`, so the working copy's own build directory and
/// shipped code survive. `/target` is excluded by name as well: on a fresh
/// volume the working copy has no `.gitignore` yet when `--delete` runs,
/// and `target` is the mount point of the build directory's volume, which
/// rsync would try to remove.
fn copy_into_working_copy() -> String {
    format!(
        "rsync -a --delete --filter=':- .gitignore' --exclude /target --exclude /prior-art \
         {CHECKOUT_MOUNT}/ {WORKING_COPY}/"
    )
}

/// What the `aarch64` group's cargo runs with: the cross linker; the
/// image's own `qemu-aarch64` as the target's runner, which cargo and
/// nextest start every test binary through, the tests every `ns-next`
/// and `ns-next-analyzer` they start, and `run-corpus` its children of
/// itself (`ns-cli`'s `src/target_runner.rs`), so that what runs the
/// machine code is the QEMU the image pins, never a binfmt handler of the
/// engine's; the target's libraries for it; and a test
/// thread's stack as large as a main thread's, since an emulated test's
/// deep recursion needs more than the default.
const AARCH64_ENVIRONMENT: &str = "export \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=qemu-aarch64 \
    QEMU_LD_PREFIX=/usr/aarch64-linux-gnu RUST_MIN_STACK=8388608";

/// What runs a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Program {
    Cargo,
    /// The plugin's Gradle wrapper, `editors/jetbrains/gradlew`.
    Gradle,
    /// `docker`: the gate image's build, or a bash script in a container
    /// of it.
    Docker,
    /// The binary of that name of the archive a gate runs from (`archive.rs`).
    Archived(&'static str),
    /// Lean's `lake`, run in the formal model's directory, `FORMAL_MODEL`,
    /// whose `lean-toolchain` makes `elan` pick the pinned toolchain.
    Lake,
}

/// The formal model's Lean project (`docs/design/formal-model.md`, "The
/// project and its gate"), relative to the repository's root.
const FORMAL_MODEL: &str = "formal-model";

/// One command of a gate.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    label: String,
    program: Program,
    arguments: Vec<String>,
    /// Variables set for this command only.
    environment: Vec<(String, String)>,
}

impl Step {
    fn cargo(label: &str, arguments: &[&str]) -> Step {
        Step {
            label: label.to_string(),
            program: Program::Cargo,
            arguments: arguments
                .iter()
                .map(|argument| argument.to_string())
                .collect(),
            environment: Vec::new(),
        }
    }

    fn gradle(label: &str, arguments: &[&str]) -> Step {
        Step {
            program: Program::Gradle,
            ..Step::cargo(label, arguments)
        }
    }

    fn lake(label: &str, arguments: &[&str]) -> Step {
        Step {
            program: Program::Lake,
            ..Step::cargo(label, arguments)
        }
    }

    /// The gate image built, or taken from Docker's cache when the
    /// Dockerfile is unchanged.
    fn docker_image(label: &str) -> Step {
        Step {
            program: Program::Docker,
            ..Step::cargo(
                label,
                &[
                    "build",
                    "--platform",
                    DOCKER_PLATFORM,
                    "--tag",
                    DOCKER_IMAGE,
                    DOCKER_CONTEXT,
                ],
            )
        }
    }

    /// `script` run by bash in a fresh x86_64 container of the gate image,
    /// the checkout the gate runs from mounted read-only beside its
    /// volumes. The container's exit status is the script's, so a failing
    /// command fails the step. Docker's init runs as the container's
    /// process 1 and reaps the processes orphaned in it: bash runs a
    /// script's last command in its own place, so that the command would
    /// be process 1 and reap none, and an orphan that ended -- a program
    /// whose MCP server a test killed -- would stay a zombie that still
    /// answers a signal.
    fn docker(label: &str, script: &str) -> Step {
        let root = repository_root();
        let checkout = format!(
            "type=bind,source={},target={CHECKOUT_MOUNT},readonly",
            root.display()
        );
        let mut arguments: Vec<String> = ["run", "--rm", "--init", "--platform", DOCKER_PLATFORM]
            .iter()
            .map(|argument| argument.to_string())
            .collect();
        arguments.extend(["--mount".to_string(), checkout]);
        for (suffix, target) in VOLUMES {
            arguments.extend([
                "--mount".to_string(),
                format!(
                    "type=volume,source={},target={target}",
                    volume_name(&root, suffix)
                ),
            ]);
        }
        arguments.extend(git_arguments(linked_worktree_git(&root)));
        arguments.extend(
            [DOCKER_IMAGE, "bash", "-c", script]
                .iter()
                .map(|argument| argument.to_string()),
        );
        Step {
            label: label.to_string(),
            program: Program::Docker,
            arguments,
            environment: Vec::new(),
        }
    }

    fn with_environment(mut self, name: &str, value: &str) -> Step {
        self.environment.push((name.to_string(), value.to_string()));
        self
    }
}

/// One part of a group: steps run one after another, the stress runs of the
/// suite, run at once, or a check made in this process.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Steps(Vec<Step>),
    /// The default profile's suite with the reach record on, then the
    /// record checked against the list of unreached tests
    /// (`unreached.rs`): the whole suite, or a half's tests.
    RecordedSuite(Option<Half>),
    /// The same without the tests the changed files choose to leave out
    /// and the costly ones (`commit_choice.rs`).
    ChosenSuite,
    /// The suite without the front end's listed tests, in the profile
    /// `platform-ci` (`unreached.rs`), with the reach record on: all of it, or
    /// a half's tests.
    PlatformSuite(Option<Half>),
    /// A step of another group's label that this one leaves out, and why.
    LeftOut(String, String),
    /// A step that runs where a changed file reaches its part of the gate
    /// (`commit_choice.rs`), or where `--only` names it.
    Chosen(GatePart, Step),
    /// The suite under the stress runs named, at once (`stress.rs`): each ends
    /// in a long tail of a few tests that leaves most cores idle, and the
    /// tails overlap. One alone, as `--only "stress <run>"` narrows the group
    /// to, runs on every thread with its output shown.
    StressSuites(Vec<Suite>, Schedule),
    /// `run-corpus` under a stress run's modes.
    StressCorpus(Suite, Schedule),
    /// Many generated programs through `ns-runtime`'s checks of them
    /// (`runtime_programs.rs`).
    GeneratedPrograms(&'static [runtime_programs::Build]),
    /// `cargo xtask shipped-code`, unless the artifact is current
    /// (`run_shipped_code`). The shipped code's fingerprint covers Rust
    /// sources, so it runs after the one step that rewrites them,
    /// `cargo fmt --all`, or else formatting would leave it stale.
    ShippedCode,
    /// The codegen budgets over this checkout (`codegen.rs`).
    Codegen,
    /// The nextest archive at the path extracted over the checkout's
    /// `target/`, unless a call of the same CI job extracted this very
    /// archive already (`archive::identity`).
    ExtractArchive(PathBuf),
    /// The specification's book checked and rendered (`spec.rs`), in this
    /// process: a `cargo run -p xtask` step would rebuild the running
    /// executable, which Windows keeps locked.
    Spec,
    /// The issue files under `docs/issues/`, every link to them and
    /// their index checked (`issues.rs`), in this process as the book is.
    Issues,
    /// The book's grammar and lexical blocks held to the formal model's
    /// (`grammar_blocks.rs`): every region `lake exe generate-grammar`
    /// prints compared with its chapter's, each that differs named.
    GrammarBlocks,
    /// The formal model's compiled lexer, `lake exe lex-file`, run over
    /// the long texts `long_inputs.rs` writes and its pieces checked, so
    /// that a lexer that recurses as deep as its input fails the gate.
    LongInputs,
    /// The lexer's differential run (`lexer_differential.rs`): every
    /// source of the repository lexed by `ns-syntax` and by the formal
    /// model's compiled lexer, and compared.
    LexerDifferential,
    /// The grammar's differential run (`syntax_differential.rs`): every
    /// source of the repository and every syntax fixture parsed by
    /// `ns-syntax` and by the formal model's compiled reference parser,
    /// and compared, then every line of the dump read back by the model's
    /// `FromJson` and written again byte for byte.
    SyntaxDifferential,
    /// The generated inputs (`generated_texts.rs`,
    /// `generated_programs.rs`): random sequences of atoms with their near
    /// misses and every short text over the reduced alphabet written by
    /// the formal model's `generate-lexical`, compared by the lexer's
    /// differential run, then random programs with their near misses and
    /// every short token sequence over the reduced token alphabet written
    /// by its `generate-syntax`, compared by the grammar's, then the
    /// plugin's lexer compared with `ns-syntax`'s over both by its
    /// `lexerComparisonTest`.
    GeneratedInputs,
    /// The formal model built, `lake build` in its directory, with every
    /// module's peak resident memory measured as it builds and held to
    /// the budget (`lean_memory.rs`).
    LeanBuild,
}

/// `cargo xtask shipped-code`, run as a fresh process built in a target
/// directory of its own: the fingerprint is compiled into this binary, so
/// after `cargo fmt --all` rewrote sources only a rebuilt xtask knows the new
/// one, and the running executable cannot be rebuilt in place on Windows. It
/// builds `ns-runtime`, `ns-syntax` and their dependencies a second time in
/// `target/shipped-code` (under the gitignored `/target`), cold on the first
/// run and incrementally again whenever the sources changed, about 5 s
/// after an edit to `ns-runtime`: `run_shipped_code` builds it only when
/// the artifact is stale.
fn shipped_code_step() -> Step {
    Step::cargo(
        "shipped code",
        &[
            "run",
            "--quiet",
            "--package",
            "xtask",
            "--target-dir",
            "target/shipped-code",
            "--",
            "shipped-code",
        ],
    )
}

/// The steps of `xtask/test-guard`, through which nextest runs every test: a
/// workspace of its own, so no other step lints or tests it. Its tests run
/// natively, as the guard does whatever target a run's tests are built for, and
/// outside nextest, one of which they kill.
fn guard_steps() -> [Step; 2] {
    let step = |label, before: &[&str], after: &[&str]| {
        let own = [
            "--offline",
            "--manifest-path",
            "xtask/test-guard/Cargo.toml",
            "--target-dir",
            "target/test-guard",
        ];
        Step::cargo(label, &[before, &own, after].concat())
    };
    [
        step(
            archive::GUARD_STEPS[0],
            &["clippy"],
            &["--all-targets", "--", "-D", "warnings"],
        ),
        step(archive::GUARD_STEPS[1], &["test"], &[]),
    ]
}

/// The commit gate's parts: what `commit` and `commit-full` share, around
/// the three in which they differ.
fn commit_gate(suite: Part, corpus_parse: Part, plugin: Part) -> Vec<Part> {
    let [guard_lint, guard_tests] = guard_steps();
    vec![
        // The guard's files are no member's, so they are named.
        Part::Steps(vec![Step::cargo(
            "format",
            &[
                "fmt",
                "--all",
                "--",
                "xtask/test-guard/src/main.rs",
                "xtask/test-guard/tests/guard.rs",
            ],
        )]),
        Part::ShippedCode,
        Part::Steps(vec![Step::cargo(
            "lint",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        )]),
        // Code under `cfg(not(debug_assertions))` compiles in no debug
        // build, so a type check without debug assertions catches the
        // release-only error the suite cannot: 3 s after a Rust edit,
        // 0.2 s warm, where clippy in that profile took 3.7 and 1.1 s.
        Part::Steps(vec![Step::cargo(
            "release type check",
            &[
                "check",
                "--workspace",
                "--all-targets",
                "--profile",
                "release-checks",
            ],
        )]),
        suite,
        Part::Steps(vec![Step::cargo(
            "doctests",
            &["test", "--workspace", "--doc"],
        )]),
        Part::Steps(vec![guard_lint]),
        Part::Steps(vec![guard_tests]),
        Part::Spec,
        Part::Issues,
        corpus_parse,
        plugin,
    ]
}

/// The steps of `commit-full` whose result no platform changes, each with why:
/// the workflow's runner that runs the whole gate, Linux on x64, runs them for
/// every one.
const ALIKE_EVERYWHERE: [(&str, &str); 4] = [
    (
        "format",
        "rustfmt reads the sources and nothing of the platform",
    ),
    (
        "spec book",
        "it reads the book and the tests' references to it",
    ),
    ("issues", "it reads the issue files and the links to them"),
    ("corpus parse", "the parser asks the platform nothing"),
];

/// A platform's commit gate beside the whole one on Linux x64: the steps of
/// `commit-full` under the same labels, without what cannot differ there. The
/// lint, the type check without debug assertions and the doctests stay whole:
/// the first two read code only this platform compiles, in either profile, and
/// `Interpreter::enter`'s doctests boot an interpreter.
fn platform_commit_gate(plugin: Part) -> Vec<Part> {
    commit_gate(
        Part::PlatformSuite(None),
        Part::Steps(vec![corpus_parse_step()]),
        plugin,
    )
    .into_iter()
    .map(|part| {
        let labels = part_labels(&part);
        ALIKE_EVERYWHERE
            .iter()
            .find(|(label, _)| labels == [*label])
            .map_or(part, |(label, reason)| {
                Part::LeftOut(
                    (*label).to_string(),
                    format!("{reason}; `commit-full` runs it"),
                )
            })
    })
    .collect()
}

/// The groups of the commit gate, which the CI runs in two jobs a platform.
const HALVED: [&str; 2] = ["commit-full", "commit-platform"];

/// The group `name` where it is a half of a commit gate, `<group>-<half>`.
fn half_of_a_gate(name: &str) -> Option<Vec<Part>> {
    HALVED.into_iter().find_map(|whole| {
        let half = name.strip_prefix(whole)?.strip_prefix('-')?;
        let half = Half::ALL.into_iter().find(|known| known.name() == half)?;
        Some(halved(
            group(whole)?,
            whole,
            half,
            compiling_half(whole, std::env::consts::OS),
        ))
    })
}

/// The half of `whole` that has the steps that compile for themselves on the
/// platform `system`, as `std::env::consts` names it: the one that ends sooner
/// without them (decided with the user 2026-12-28). On Linux the plugin's tests
/// make the front end's the longer or they are about equal; elsewhere the front
/// end's tests are few beside the runtime's, since the platform leaves most of
/// them to Linux.
fn compiling_half(whole: &str, system: &str) -> Half {
    if whole == "commit-platform" && system != "linux" {
        Half::FrontEnd
    } else {
        Half::Runtime
    }
}

/// The parts of `whole`, a commit gate's, that are `half`'s, each step of the
/// other half named in its place, so that both have every label and a workflow
/// need not know which runs what. `compiling` has the steps that compile for
/// themselves. The shipped code is written in both, since each builds and tests
/// against it.
fn halved(parts: Vec<Part>, whole: &str, half: Half, compiling: Half) -> Vec<Part> {
    parts
        .into_iter()
        .map(|part| match part {
            Part::ShippedCode | Part::LeftOut(..) => part,
            Part::RecordedSuite(_) => Part::RecordedSuite(Some(half)),
            Part::PlatformSuite(_) => Part::PlatformSuite(Some(half)),
            part => {
                let labels = part_labels(&part);
                let [label] = &labels[..] else {
                    panic!("a step of the commit gate is a part of its own: {labels:?}");
                };
                if half.has_step(label, compiling) {
                    part
                } else {
                    Part::LeftOut(
                        label.clone(),
                        format!(
                            "a step of the other half, `{whole}-{}`",
                            half.other().name()
                        ),
                    )
                }
            }
        })
        .collect()
}

/// The suite without debug assertions, of the packages `selection` names to
/// nextest.
///
/// The size tests are `cfg(not(debug_assertions))`, so only a build without
/// debug assertions runs them; the profile skips the release profile's fat LTO,
/// which a test run does not need. Such a build refuses a copy whose optimizing
/// compile fails a check of its own rather than stop, which the variable turns
/// back into the panic a debug build makes, so that every test and every program
/// the suite runs holds the compiles to no such refusal.
fn release_suite(selection: &[&str]) -> Step {
    let profiles = [
        "--cargo-profile",
        "release-checks",
        "--profile",
        "release-checks",
    ];
    let arguments = [&["nextest", "run"], selection, &profiles].concat();
    Step::cargo("release checks", &arguments).with_environment(INTERNAL_FAILURES_PANIC, "1")
}

/// The lints beside the release checks' suite: for a target without a JIT, where
/// no `cfg(ns_jit)` code is compiled, and for Apple's JIT, whose code zone no
/// other gate builds.
fn release_lints() -> [Step; 2] {
    [
        runtime_lint("lint without a JIT", "aarch64-pc-windows-msvc"),
        runtime_lint("lint for Apple's JIT", "aarch64-apple-darwin"),
    ]
}

/// The plugin's test tasks that can differ on the platform `system` on
/// `architecture`, as `std::env::consts` names them.
///
/// Windows runs them all: the ones that start no binary read its paths and the
/// line ends a checkout has there, and the others start `ns-next` or the
/// analyzer over its pipes and sockets; so does macOS. Linux on AArch64 differs
/// from Linux on x64, which runs them all, by the processor alone. What reads
/// its machine code stays: the trace file with its listings, and a stopped
/// frame's code. The lexers, the protocol's messages and the breakpoints of the
/// other tasks do not depend on it, and the program they debug is the Rust
/// suite's to check there.
fn plugin_platform_step(system: &str, architecture: &str) -> Step {
    if (system, architecture) == ("linux", "aarch64") {
        Step::gradle(
            "plugin",
            &[
                "-p",
                "editors/jetbrains",
                "debugProcessTest",
                "traceFileTest",
            ],
        )
    } else {
        plugin_step()
    }
}

/// Every module of `corpus/modules` parsed.
fn corpus_parse_step() -> Step {
    Step::cargo(
        "corpus parse",
        &[
            "run",
            "-p",
            "ns-analyzer",
            "--",
            "parse-corpus",
            "corpus/modules",
        ],
    )
}

/// The plugin's `check`.
fn plugin_step() -> Step {
    Step::gradle("plugin", &["-p", "editors/jetbrains", "check"])
}

/// The parts of `group`, or `None` for a name that is no group.
fn group(name: &str) -> Option<Vec<Part>> {
    if let Some(half) = half_of_a_gate(name) {
        return Some(half);
    }
    let steps = |steps: Vec<Step>| vec![Part::Steps(steps)];
    Some(match name {
        "commit" => commit_gate(
            Part::ChosenSuite,
            Part::Chosen(GatePart::CorpusParse, corpus_parse_step()),
            Part::Chosen(GatePart::Plugin, plugin_step()),
        ),
        "commit-full" => commit_gate(
            Part::RecordedSuite(None),
            Part::Steps(vec![corpus_parse_step()]),
            Part::Steps(vec![plugin_step()]),
        ),
        "commit-platform" => platform_commit_gate(Part::Steps(vec![plugin_platform_step(
            std::env::consts::OS,
            std::env::consts::ARCH,
        )])),
        "analyzer" => steps(vec![Step::cargo(
            "hints oracle and incremental shapes",
            &["nextest", "run", "-p", "ns-analyzer", "--profile", "hints"],
        )]),
        "images" => steps(vec![Step::cargo(
            "image round trips",
            &["nextest", "run", "-p", "ns-cli", "--profile", "images"],
        )]),
        "caches" => steps(vec![Step::cargo(
            "cache contention",
            &["nextest", "run", "-p", "ns-cli", "--profile", "caches"],
        )]),
        "memory" => steps(
            [
                "x86_64-unknown-linux-gnu",
                "aarch64-apple-darwin",
                "aarch64-pc-windows-msvc",
            ]
            .iter()
            .map(|target| {
                Step::cargo(
                    &format!("lint for {target}"),
                    &[
                        "clippy",
                        "-p",
                        "ns-memory",
                        "--all-targets",
                        "--target",
                        target,
                        "--",
                        "-D",
                        "warnings",
                    ],
                )
            })
            .collect(),
        ),
        "benchmarks" => steps(vec![Step::cargo(
            "benchmark programs",
            &[
                "nextest",
                "run",
                "--workspace",
                "--profile",
                "benchmarks-verify",
            ],
        )]),
        "stress" => stress_parts(Schedule::PullRequest),
        "stress-nightly" => stress_parts(Schedule::Nightly),
        "generated" => vec![Part::GeneratedPrograms(runtime_programs::BOTH)],
        "generated-debug" => vec![Part::GeneratedPrograms(&[runtime_programs::Build::Debug])],
        "generated-release" => vec![Part::GeneratedPrograms(&[runtime_programs::Build::Release])],
        "release-checks" => steps(
            std::iter::once(release_suite(&["--workspace"]))
                .chain(release_lints())
                .collect(),
        ),
        // In halves by package: the editor's work sweep of `ns-syntax`, which
        // keeps every core busy, is half of the suite's work, and that package
        // builds alone, without the runtime. The other half says what it
        // is not, so that a new package is in it, and builds the whole
        // workspace, so that its crates have the features they have in the
        // whole group.
        "release-checks-syntax" => std::iter::once(Part::Steps(vec![release_suite(&[
            "--package",
            "ns-syntax",
        ])]))
        .chain(release_lints().map(|step| {
            Part::LeftOut(
                step.label,
                "a step of the other half, `release-checks-rest`".to_string(),
            )
        }))
        .collect(),
        "release-checks-rest" => steps(
            std::iter::once(release_suite(&[
                "--workspace",
                "-E",
                "not package(ns-syntax)",
            ]))
            .chain(release_lints())
            .collect(),
        ),
        "codegen" => vec![Part::Codegen],
        // The proofs first, each module's memory measured as they build,
        // then the trust check over what they built,
        // then the book's grammar and lexical blocks against the model's, then the
        // compiled lexer and parser over the long inputs and against
        // `ns-syntax`'s over every source.
        "lean" => vec![
            Part::LeanBuild,
            Part::Steps(vec![Step::lake("axiom check", &["exe", "check-axioms"])]),
            Part::GrammarBlocks,
            Part::LongInputs,
            Part::LexerDifferential,
            Part::SyntaxDifferential,
            Part::GeneratedInputs,
        ],
        // The whole group but for the two parts whose inputs no source and
        // no chapter of the book changes, taken from it so that a part
        // added there is run here too unless it is named here.
        "lean-sources" => group("lean")
            .expect("a group")
            .into_iter()
            .filter(|part| !matches!(part, Part::LongInputs | Part::GeneratedInputs))
            .collect(),
        "plugin-verification" => steps(vec![Step::gradle(
            "plugin verification",
            &["-p", "editors/jetbrains", "verifyPlugin", "buildPlugin"],
        )]),
        "linux" => steps(in_docker(
            "linux",
            "",
            &[
                ("shipped code", "cargo xtask shipped-code"),
                (
                    "lint",
                    "cargo clippy --workspace --all-targets -- -D warnings",
                ),
                ("suite", &platform_suite("--test-threads $(nproc)")),
                ("doctests", "cargo test --workspace --doc"),
                (
                    "benchmark programs",
                    "cargo nextest run --workspace --profile benchmarks-newspeak",
                ),
            ],
        )),
        // No doctests: `cargo test --doc` would build them for the host.
        "aarch64" => steps(in_docker(
            "aarch64",
            AARCH64_ENVIRONMENT,
            &[
                ("shipped code", "cargo xtask shipped-code"),
                (
                    "lint",
                    "cargo clippy --workspace --all-targets \
                     --target aarch64-unknown-linux-gnu -- -D warnings",
                ),
                (
                    "suite",
                    &platform_suite("--target aarch64-unknown-linux-gnu --test-threads $(nproc)"),
                ),
            ],
        )),
        "end-of-batch" => [
            "images",
            "caches",
            "benchmarks",
            "release-checks",
            "codegen",
            "stress",
        ]
        .iter()
        .flat_map(|name| group(name).expect("a group"))
        .collect(),
        _ => return None,
    })
}

/// The parts of a stress group: the suite under every run, then run-corpus
/// plain and under each run's modes.
fn stress_parts(schedule: Schedule) -> Vec<Part> {
    let mut parts = vec![
        Part::StressSuites(Suite::all(), schedule),
        Part::Steps(vec![run_corpus_step("run-corpus")]),
    ];
    parts.extend(
        Suite::all()
            .into_iter()
            .map(|suite| Part::StressCorpus(suite, schedule)),
    );
    parts
}

/// Every module of `corpus/runnable.toml` run under both lowerings.
fn run_corpus_step(label: &str) -> Step {
    Step::cargo(
        label,
        &["run", "-p", "ns-cli", "--", "run-corpus", "corpus/modules"],
    )
}

/// `ns-runtime`'s clippy for `target`, warning-free.
fn runtime_lint(label: &str, target: &str) -> Step {
    Step::cargo(
        label,
        &[
            "clippy",
            "-p",
            "ns-runtime",
            "--all-targets",
            "--target",
            target,
            "--",
            "-D",
            "warnings",
        ],
    )
}

/// A Docker group: the image, the checkout copied into the working copy,
/// then each of `commands` run there after `environment`, each step
/// labelled `<name> <label>`. The suites take as many test threads as the
/// container has CPUs, where the profiles' fixed count is the host's.
fn in_docker(name: &str, environment: &str, commands: &[(&str, &str)]) -> Vec<Step> {
    let prefix = if environment.is_empty() {
        String::new()
    } else {
        format!("{environment} && ")
    };
    let mut steps = vec![
        Step::docker_image(&format!("{name} image")),
        Step::docker(&format!("{name} copy"), &copy_into_working_copy()),
    ];
    steps.extend(commands.iter().map(|(label, command)| {
        Step::docker(&format!("{name} {label}"), &format!("{prefix}{command}"))
    }));
    steps
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Some((task, groups)) = arguments.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if task == "shipped-code" {
        return match groups {
            [] => shipped_code(&repository_root(), false),
            [flag] if flag == "--check" => shipped_code(&repository_root(), true),
            _ => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        };
    }
    if task == "codegen" {
        let tree = match groups {
            [] => repository_root(),
            [tree] => PathBuf::from(tree),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        };
        return match codegen::check(&tree) {
            Ok(()) => ExitCode::SUCCESS,
            Err(failure) => {
                eprintln!("\nFAILED: {failure}");
                ExitCode::FAILURE
            }
        };
    }
    if task == "unreached-tests" && groups.is_empty() {
        return report_outcome(unreached_tests(&repository_root()));
    }
    if task == "mcp" && groups.is_empty() {
        return mcp::place(&repository_root());
    }
    if task == "references" && groups.is_empty() {
        return references::fetch(&repository_root());
    }
    if task == "grammar-blocks" && groups.is_empty() {
        let root = repository_root();
        return report_outcome(grammar_blocks::write(&root, &root.join(FORMAL_MODEL)));
    }
    if task == "issues" {
        return match groups {
            [] => report_outcome(issues::run(&repository_root(), false)),
            [flag] if flag == "--check" => report_outcome(issues::run(&repository_root(), true)),
            _ => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        };
    }
    if task == "spec" && groups.is_empty() {
        let root = repository_root();
        let output = root.join("target").join("spec");
        return report_outcome(spec::render(&root, &output).map(|()| {
            println!("{}", output.join("html").join("index.html").display());
        }));
    }
    if task == "stress-plan" && groups.is_empty() {
        return report_outcome(stress::write_plan());
    }
    if task == "nextest-config" && groups.is_empty() {
        return report_outcome(
            unreached::write_generated_config(&repository_root())
                .map(|path| println!("{}", path.display())),
        );
    }
    if task == "archive" {
        return match groups {
            [file] => report_outcome(write_archive(&repository_root(), Path::new(file))),
            _ => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        };
    }
    if task != "gates" || groups.is_empty() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let (groups, only_label) = match groups {
        [names @ .., flag, label] if flag == "--only" => (names, Some(label.as_str())),
        names => (names, None),
    };
    let (groups, archive_file) = match groups {
        [names @ .., flag, file] if flag == "--archive" => (names, Some(PathBuf::from(file))),
        names => (names, None),
    };
    if groups.is_empty() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let mut parts = Vec::new();
    for name in groups {
        match group(name) {
            Some(group_parts) => parts.extend(group_parts),
            None => {
                eprintln!("no group `{name}`\n\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    place_shipped_code(&mut parts);
    if let Some(label) = only_label {
        match only(parts, label) {
            Ok(kept) => parts = kept,
            Err(refusal) => {
                eprintln!(
                    "{refusal}

{USAGE}"
                );
                return ExitCode::from(2);
            }
        }
    }
    let root = repository_root();
    if let Some(file) = &archive_file {
        match from_archive(parts, file, &root) {
            Ok(converted) => parts = converted,
            Err(refusal) => {
                eprintln!("{refusal}");
                return ExitCode::from(2);
            }
        }
    }
    let seed = match stress_seed(&parts) {
        Ok(seed) => seed,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::from(2);
        }
    };
    let stress_settings = |schedule| stress::Settings {
        root: &root,
        schedule,
        seed: seed.map_or(0, |seed| seed.value),
        from_an_archive: archive_file.is_some(),
    };
    if let Some(seed) = seed {
        println!("{}", seed.describe());
    }
    let tested = Tested {
        root: &root,
        from_an_archive: archive_file.is_some(),
    };
    let mut times = Vec::new();
    let mut choice = None;
    for part in &parts {
        let outcome = match part {
            Part::ShippedCode => run_shipped_code(&root, &mut times),
            Part::Steps(steps) => steps
                .iter()
                .try_for_each(|step| run(step, &root, &mut times)),
            Part::RecordedSuite(half) => {
                run_recorded_suite(tested, half.map(Half::tests), &mut times)
            }
            Part::ChosenSuite => {
                let filter = chosen(&mut choice, &root).suite_filter();
                run_recorded_suite(tested, Some(filter), &mut times)
            }
            Part::PlatformSuite(half) => {
                run_platform_suite(tested, half.map(Half::tests), &mut times)
            }
            Part::LeftOut(label, reason) => {
                println!("\n==> {label}: left out here, {reason}");
                Ok(())
            }
            Part::Chosen(gate_part, step) => {
                if chosen(&mut choice, &root).runs(*gate_part) {
                    run(step, &root, &mut times)
                } else {
                    Ok(())
                }
            }
            Part::StressSuites(suites, schedule) => {
                stress::run_suites(suites, stress_settings(*schedule), &mut times)
            }
            Part::StressCorpus(suite, schedule) => {
                stress::run_corpus(suite, stress_settings(*schedule), &mut times)
            }
            Part::GeneratedPrograms(builds) => {
                runtime_programs::run(&root, builds, archive_file.is_some(), &mut times)
            }
            Part::Codegen => run_codegen(&root, &mut times),
            Part::Spec => run_spec(&root, &mut times),
            Part::Issues => run_issues(&root, &mut times),
            Part::GrammarBlocks => run_grammar_blocks(&root, &mut times),
            Part::LongInputs => run_long_inputs(&root, &mut times),
            Part::LexerDifferential => run_lexer_differential(&root, &mut times),
            Part::SyntaxDifferential => run_syntax_differential(&root, &mut times),
            Part::GeneratedInputs => run_generated_inputs(&root, &mut times),
            Part::LeanBuild => run_lean_build(&root, &mut times),
            Part::ExtractArchive(file) => run_extraction(&root, file, &mut times),
        };
        let outcome = outcome.and_then(|()| match &archive_file {
            Some(_) => archive::unchanged_binaries(&root),
            None => Ok(()),
        });
        if let Err(failure) = outcome {
            report(&times);
            eprintln!("\nFAILED: {failure}");
            return ExitCode::FAILURE;
        }
    }
    report(&times);
    if let Some(choice) = &choice {
        println!("\n{}", choice.describe());
    }
    println!("\nevery gate passed");
    ExitCode::SUCCESS
}

/// The seed the stress runs among `parts` draw from, one for all of them, so
/// that one variable repeats the call; `None` where there are none.
fn stress_seed(parts: &[Part]) -> Result<Option<Seed>, String> {
    let schedule = parts.iter().find_map(|part| match part {
        Part::StressSuites(_, schedule) | Part::StressCorpus(_, schedule) => Some(*schedule),
        _ => None,
    });
    let set = std::env::var(stress::SEED_VARIABLE).ok();
    schedule
        .map(|schedule| Seed::chosen(schedule, set.as_deref(), stress::fresh_seed))
        .transpose()
}

/// What the changed files choose, read once a call and at the first part
/// that asks: formatting, which can change a file, has run by then.
fn chosen<'choice>(choice: &'choice mut Option<Choice>, root: &Path) -> &'choice Choice {
    choice.get_or_insert_with(|| {
        let choice = Choice::of_working_tree(root);
        println!("\n{}", choice.describe());
        choice
    })
}

/// A task's exit: success, or the failure named on stderr.
fn report_outcome(outcome: Result<(), String>) -> ExitCode {
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("\nFAILED: {failure}");
            ExitCode::FAILURE
        }
    }
}

/// The checkout whose suite runs, and whether from an archive extracted over
/// it rather than from a build.
#[derive(Clone, Copy)]
struct Tested<'gate> {
    root: &'gate Path,
    from_an_archive: bool,
}

impl Tested<'_> {
    /// `step`, a nextest call, as it runs here.
    fn step(self, step: Step) -> Result<Step, String> {
        if self.from_an_archive {
            archive::from_archive(&step, self.root)
        } else {
            Ok(step)
        }
    }
}

/// The default profile's suite run with the reach record on, into
/// `RECORD_DIRECTORY` emptied first; the record it left. It runs under no
/// stress mode, so that it measures what a test reaches in the default
/// configuration, the one the list is held to. `narrowing` is what nextest
/// is told of the tests it runs: a filterset, or another profile.
fn recorded_suite(
    tested: Tested<'_>,
    label: &str,
    narrowing: &[&str],
    times: &mut Vec<(String, Duration)>,
) -> Result<unreached::Reaches, String> {
    let root = tested.root;
    let directory = root.join(unreached::RECORD_DIRECTORY);
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("empty {}: {error}", directory.display()))?;
    }
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("create {}: {error}", directory.display()))?;
    let mut step = Step::cargo(label, &["nextest", "run", "--workspace"]);
    step.arguments
        .extend(narrowing.iter().map(ToString::to_string));
    let mut step = tested.step(step)?;
    step.environment.push((
        ns_runtime::reach::VARIABLE.to_string(),
        directory.display().to_string(),
    ));
    println!("\n==> {label}");
    let started = Instant::now();
    let mut command = command_of(&step, root);
    stress::clear_modes(&mut command);
    let status = command
        .status()
        .map_err(|error| format!("{label}: could not start: {error}"))?;
    times.push((label.to_string(), started.elapsed()));
    if !status.success() {
        return Err(format!("{label} ({status})"));
    }
    unreached::read_record(&directory)
}

/// The arguments that narrow a nextest call to `filter`.
fn filter_arguments(filter: Option<&str>) -> impl Iterator<Item = &str> {
    filter.into_iter().flat_map(|filter| ["-E", filter])
}

/// The tests of the default profile that `filter` selects, as `nextest
/// list` names them.
fn default_tests(
    tested: Tested<'_>,
    filter: Option<&str>,
) -> Result<Vec<unreached::TestId>, String> {
    let mut arguments = vec![
        "nextest",
        "list",
        "--workspace",
        "--message-format",
        "oneline",
        // The names are parsed: no colour, whatever CARGO_TERM_COLOR asks.
        "--color",
        "never",
    ];
    arguments.extend(filter_arguments(filter));
    let listing = tested.step(Step::cargo("nextest list", &arguments))?;
    let output = command_of(&listing, tested.root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("nextest list: could not start: {error}"))?;
    if !output.status.success() {
        return Err(format!("nextest list ({})", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(binary, name)| unreached::TestId::new(binary, name))
        .collect())
}

/// The commit gate's suite: the default profile with the reach record
/// on, then the record held to the list of unreached tests, so that no
/// gate leaves out a test a change made reachable: the sentinel over the
/// tests that run a program, every listed test reaching no more than the
/// list says, and no listed test missing from the run; the tests a
/// measurement would add to the list are only named.
///
/// With a `filter`, what the changed files choose or a half of the gate, the
/// tests it selects run and are held to the list; which listed or costly test
/// was renamed or removed is told from the names of all of them either way, so
/// that no half takes a test of the other's for one that is gone.
fn run_recorded_suite(
    tested: Tested<'_>,
    filter: Option<String>,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let root = tested.root;
    let narrowing: Vec<&str> = filter_arguments(filter.as_deref()).collect();
    let record = recorded_suite(tested, "suite", &narrowing, times)?;
    let tests = default_tests(tested, filter.as_deref())?;
    unreached::sentinel(&tests, &record, |path| {
        unreached::golden_exits_with_zero(root, path)
    })?;
    let text = std::fs::read_to_string(root.join(unreached::LIST))
        .map_err(|error| format!("read {}: {error}", unreached::LIST))?;
    let listed =
        unreached::parse_list(&text).map_err(|error| format!("{}: {error}", unreached::LIST))?;
    let addable = unreached::could_be_listed(&listed, &tests, &record);
    if !addable.is_empty() {
        println!(
            "\n{} tests run no program but are not listed in {}, so every gate runs \
             them; `cargo xtask unreached-tests` would list them:",
            addable.len(),
            unreached::LIST
        );
        for test in &addable {
            println!("  {} {}", test.binary, test.name);
        }
    }
    let stale = unreached::stale(&listed, &record);
    let mut dead = Vec::new();
    if TELLS_DEAD_ENTRIES {
        let every_test = match filter {
            Some(_) => default_tests(tested, None)?,
            None => tests,
        };
        let missing = commit_choice::missing_costly_tests(&every_test);
        if !missing.is_empty() {
            return Err(format!(
                "COSTLY_TESTS in xtask/src/commit_choice.rs names tests that are not there, \
                 renamed or removed:\n  {}",
                missing.join("\n  ")
            ));
        }
        dead = unreached::dead(&listed, &every_test, cfg!(windows));
    }
    if stale.is_empty() && dead.is_empty() {
        return Ok(());
    }
    let mut failures = Vec::new();
    if !stale.is_empty() {
        failures.push(format!(
            "tests that now reach more than it says, which the stress and Docker groups \
             would leave out:\n  {}",
            stale.join("\n  ")
        ));
    }
    if !dead.is_empty() {
        failures.push(format!(
            "tests that are not there, renamed or removed:\n  {}",
            dead.join("\n  ")
        ));
    }
    Err(format!(
        "{} lists {}\nRun `cargo xtask unreached-tests`.",
        unreached::LIST,
        failures.join("\nand ")
    ))
}

/// The suite a platform's commit gate runs beside the whole one on Linux x64:
/// without what `unreached::is_left_out_beside_linux` leaves out, and with the
/// record on, so that a listed test that reaches more on this platform fails the
/// gate that would otherwise go on leaving it out of a stress run. With a
/// `filter`, the tests of a half of it.
fn run_platform_suite(
    tested: Tested<'_>,
    filter: Option<String>,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let root = tested.root;
    let config = unreached::write_generated_config(root)?
        .display()
        .to_string();
    println!(
        "\nwithout the tests of ns-syntax and ns-analyzer's integration tests that {} lists \
         under `[nothing]`; `commit-full` runs them",
        unreached::LIST
    );
    let profile = [
        "--config-file",
        &config,
        "--profile",
        unreached::PLATFORM_CI_PROFILE,
    ];
    let narrowing: Vec<&str> = profile
        .into_iter()
        .chain(filter_arguments(filter.as_deref()))
        .collect();
    let record = recorded_suite(tested, "suite", &narrowing, times)?;
    unreached::sentinel(
        &default_tests(tested, filter.as_deref())?,
        &record,
        |path| unreached::golden_exits_with_zero(root, path),
    )?;
    let text = std::fs::read_to_string(root.join(unreached::LIST))
        .map_err(|error| format!("read {}: {error}", unreached::LIST))?;
    let listed =
        unreached::parse_list(&text).map_err(|error| format!("{}: {error}", unreached::LIST))?;
    let stale = unreached::stale(&listed, &record);
    if stale.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} lists tests that reach more on this platform than it says:\n  {}\nIt is measured on \
         Windows: record the reach (`ns_runtime::reach`) where that platform passes too, then \
         run `cargo xtask unreached-tests` there.",
        unreached::LIST,
        stale.join("\n  ")
    ))
}

/// Whether this platform's whole suite tells which listed tests are gone:
/// Windows, where the list is measured, and Linux on x64, which runs the whole
/// commit gate on GitHub (`unreached::ONLY_ON_WINDOWS`).
const TELLS_DEAD_ENTRIES: bool =
    cfg!(windows) || cfg!(all(target_os = "linux", target_arch = "x86_64"));

/// `cargo xtask unreached-tests`: the default profile's suite run with
/// the reach record on, after the shipped code it tests against, and the
/// list of unreached tests written from it, once the sentinel says the
/// record saw the tests that run a program.
fn unreached_tests(root: &Path) -> Result<(), String> {
    let mut times = Vec::new();
    run_shipped_code(root, &mut times)?;
    let tested = Tested {
        root,
        from_an_archive: false,
    };
    let record = recorded_suite(tested, "the suite, recorded", &[], &mut times)?;
    let tests = default_tests(tested, None)?;
    unreached::sentinel(&tests, &record, |path| {
        unreached::golden_exits_with_zero(root, path)
    })?;
    let mut unwritable = Vec::new();
    let unreached = unreached::unreached_of(&tests, &record, &mut unwritable);
    let path = root.join(unreached::LIST);
    std::fs::write(&path, unreached::format_list(&unreached))
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    for test in &unwritable {
        println!(
            "not listed, a name no filterset carries: {} {}",
            test.binary, test.name
        );
    }
    let count = |wanted: &[ns_runtime::reach::Reach]| {
        unreached
            .values()
            .filter(|reaches| reaches.iter().copied().eq(wanted.iter().copied()))
            .count()
    };
    use ns_runtime::reach::Reach;
    println!(
        "\n{} of {} tests listed in {}: {} reach nothing, {} the compiler only, \
         {} platform-dependent code only, {} both, {} the runtime without a program",
        unreached.len(),
        tests.len(),
        unreached::LIST,
        count(&[]),
        count(&[Reach::Compiler]),
        count(&[Reach::Platform]),
        count(&[Reach::Compiler, Reach::Platform]),
        count(&[Reach::Runtime]),
    );
    report(&times);
    Ok(())
}

/// The gates build and test against the embedded shipped code, so it runs
/// once per call: right after `cargo fmt --all` when the run includes
/// `commit` or `commit-full` (a group listed before it then sees the
/// artifact as it was before formatting), else before the first group.
fn place_shipped_code(parts: &mut Vec<Part>) {
    let mut placed = false;
    parts.retain(|part| *part != Part::ShippedCode || !std::mem::replace(&mut placed, true));
    if !placed {
        parts.insert(0, Part::ShippedCode);
    }
}

/// The labels a part runs under, each the name `--only` takes for it: the
/// stress runs all together as `stress suites`, and each alone as
/// `stress <run>`.
fn part_labels(part: &Part) -> Vec<String> {
    match part {
        Part::Steps(steps) => steps.iter().map(|step| step.label.clone()).collect(),
        Part::RecordedSuite(_) | Part::ChosenSuite | Part::PlatformSuite(_) => {
            vec!["suite".to_string()]
        }
        Part::LeftOut(label, _) => vec![label.clone()],
        Part::Chosen(_, step) => vec![step.label.clone()],
        Part::StressSuites(suites, _) => std::iter::once("stress suites".to_string())
            .chain(
                suites
                    .iter()
                    .map(|suite| format!("stress {}", suite.name())),
            )
            .collect(),
        Part::StressCorpus(suite, _) => vec![format!("run-corpus under {}", suite.name())],
        Part::GeneratedPrograms(_) => vec![runtime_programs::LABEL.to_string()],
        Part::ShippedCode => vec!["shipped code".to_string()],
        Part::Codegen => vec!["codegen".to_string()],
        Part::Spec => vec!["spec book".to_string()],
        Part::Issues => vec!["issues".to_string()],
        Part::GrammarBlocks => vec!["grammar blocks".to_string()],
        Part::LongInputs => vec!["long inputs".to_string()],
        Part::LexerDifferential => vec!["lexer differential".to_string()],
        Part::SyntaxDifferential => vec!["syntax differential".to_string()],
        Part::GeneratedInputs => vec!["generated inputs".to_string()],
        Part::LeanBuild => vec![LEAN_BUILD.to_string()],
        Part::ExtractArchive(_) => vec!["extract the archive".to_string()],
    }
}

/// `parts` narrowed to the step or part labelled `label`, with the
/// shipped code, which every gate call runs first, so that one step of a
/// group runs as it would in the whole group -- a CI job's step each --
/// but for formatting, which builds nothing and runs before it in the
/// group. A step the changed files would choose runs whatever changed; the
/// suite of `commit` stays the chosen one, and `commit-full`'s is the whole.
/// Refused, naming the labels there are, when no part has it. A stress group
/// also takes any modes for a run's name (`stress_modes_step`).
fn only(parts: Vec<Part>, label: &str) -> Result<Vec<Part>, String> {
    if let Some(part) = stress_modes_step(&parts, label) {
        return Ok(vec![Part::ShippedCode, part?]);
    }
    let labels: Vec<String> = parts.iter().flat_map(part_labels).collect();
    if !labels.iter().any(|known| known == label) {
        return Err(format!(
            "no step `{label}` in these groups; their steps are: {}",
            labels.join(", ")
        ));
    }
    Ok(parts
        .into_iter()
        .filter_map(|part| match part {
            Part::ShippedCode => (label != "format").then_some(Part::ShippedCode),
            Part::Steps(steps) => {
                let kept: Vec<Step> = steps
                    .into_iter()
                    .filter(|step| step.label == label)
                    .collect();
                (!kept.is_empty()).then_some(Part::Steps(kept))
            }
            Part::Chosen(_, step) => (step.label == label).then(|| Part::Steps(vec![step])),
            Part::StressSuites(suites, schedule) if label != "stress suites" => suites
                .into_iter()
                .find(|suite| format!("stress {}", suite.name()) == label)
                .map(|suite| Part::StressSuites(vec![suite], schedule)),
            other => part_labels(&other)
                .iter()
                .any(|known| known == label)
                .then_some(other),
        })
        .collect())
}

/// The step `label` names where it stands for modes set by hand, `stress
/// <MODE>[+<MODE>…]` or `run-corpus under <MODE>[+<MODE>…]`, and `parts` hold
/// the stress runs, whose schedule it takes. `None` for every other label.
fn stress_modes_step(parts: &[Part], label: &str) -> Option<Result<Part, String>> {
    let schedule = parts.iter().find_map(|part| match part {
        Part::StressSuites(_, schedule) => Some(*schedule),
        _ => None,
    })?;
    let corpus = label.strip_prefix("run-corpus under ");
    let named = corpus.or_else(|| label.strip_prefix("stress "))?;
    let suite = match Suite::named(named)? {
        Ok(Suite::Run(_)) => return None,
        Ok(suite) => suite,
        Err(refusal) => return Some(Err(refusal)),
    };
    Some(Ok(match corpus {
        Some(_) => Part::StressCorpus(suite, schedule),
        None => Part::StressSuites(vec![suite], schedule),
    }))
}

/// The shipped-code step of a gate call: nothing but the check when the
/// artifact's header carries the code fingerprint of the sources as they
/// are now, computed here by `build.rs`'s own code, before anything is
/// built -- the boot's judgement of the same bytes (`written_for`). A stale
/// one this process writes itself where it was built from those very sources,
/// as what it generates says, so that no second build of the runtime comes
/// before it, a minute on GitHub's Linux and two on its Windows; only where
/// formatting or an edit left this process behind does `cargo xtask
/// shipped-code` write it, as its own build (`shipped_code_step`). A process
/// whose generation would refuse runs the step anyway, so that the gate
/// refuses with it.
fn run_shipped_code(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    let step = shipped_code_step();
    let started = Instant::now();
    if ns_runtime::shipped_code::generation_refusal().is_none() && shipped_code_is_current(root) {
        println!("\n==> {}", step.label);
        println!("{SHIPPED_CODE} is current");
        times.push((step.label, started.elapsed()));
        return Ok(());
    }
    if let Ok(generated) = ns_runtime::shipped_code::generate()
        && is_written_for_the_sources(&generated, root)
    {
        println!("\n==> {}", step.label);
        write_shipped_code(root, &generated);
        times.push((step.label, started.elapsed()));
        return Ok(());
    }
    run(&step, root, times)
}

/// Whether the artifact under `root` was written for the sources there as
/// they are now.
fn shipped_code_is_current(root: &Path) -> bool {
    std::fs::read(root.join(SHIPPED_CODE))
        .is_ok_and(|bytes| is_written_for_the_sources(&bytes, root))
}

/// Whether the artifact `bytes` was generated from the sources under `root`
/// as they are now. A source that cannot be read answers `false`, leaving the
/// judgement to the step, which reports it.
fn is_written_for_the_sources(bytes: &[u8], root: &Path) -> bool {
    ns_runtime::shipped_code::fingerprint::compute(root)
        .is_ok_and(|fingerprints| ns_runtime::shipped_code::written_for(bytes, fingerprints.code))
}

/// Writes the shipped modules' compiled mixins where `ns-runtime`'s
/// `build.rs` embeds them; with `check`, only says whether the file there
/// is current.
fn shipped_code(root: &Path, check: bool) -> ExitCode {
    let generated = match ns_runtime::shipped_code::generate() {
        Ok(generated) => generated,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::FAILURE;
        }
    };
    if check {
        if std::fs::read(root.join(SHIPPED_CODE)).is_ok_and(|existing| existing == generated) {
            println!("{SHIPPED_CODE} is current");
            return ExitCode::SUCCESS;
        }
        println!("{SHIPPED_CODE} is missing or stale: run `cargo xtask shipped-code`");
        return ExitCode::FAILURE;
    }
    write_shipped_code(root, &generated);
    ExitCode::SUCCESS
}

/// Writes the artifact `generated` under `root`.
///
/// Writing only a changed file keeps `build.rs` from rebuilding `ns-runtime`
/// after an unchanged run. Written beside it and renamed, so that a build
/// running meanwhile embeds the old file or the new one, never a half-written
/// one whose valid header would make every boot of that binary panic.
fn write_shipped_code(root: &Path, generated: &[u8]) {
    let path = root.join(SHIPPED_CODE);
    if !std::fs::read(&path).is_ok_and(|existing| existing == generated) {
        let temporary = path.with_extension("bin.tmp");
        std::fs::write(&temporary, generated).expect("the core library directory is writable");
        std::fs::rename(&temporary, &path).expect("the artifact can be replaced");
    }
    println!("{SHIPPED_CODE}: {} bytes", generated.len());
}

/// The repository's root, the directory above this crate's.
fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies inside the repository")
        .to_path_buf()
}

/// The cargo that runs this task, so that the gates use the same toolchain.
fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

/// The plugin's Gradle wrapper, with no daemon that outlives a gate run.
fn gradle_command(root: &Path) -> Command {
    let wrapper = if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    };
    let mut command = Command::new(root.join("editors/jetbrains").join(wrapper));
    command.arg("--no-daemon");
    command
}

fn command_of(step: &Step, root: &Path) -> Command {
    let mut command = match step.program {
        Program::Cargo => Command::new(cargo()),
        Program::Gradle => gradle_command(root),
        Program::Docker => Command::new("docker"),
        Program::Archived(name) => Command::new(archive::binary(root, name)),
        Program::Lake => Command::new("lake"),
    };
    let directory = if step.program == Program::Lake {
        root.join(FORMAL_MODEL)
    } else {
        root.to_path_buf()
    };
    command.args(&step.arguments).current_dir(directory);
    for (name, value) in &step.environment {
        command.env(name, value);
    }
    command
}

/// `cargo xtask archive <file>`: the shipped code written unless current,
/// then the suites built into the nextest archive `file`, which embeds it, and
/// the commit they were built from written beside it.
fn write_archive(root: &Path, file: &Path) -> Result<(), String> {
    let mut times = Vec::new();
    run_shipped_code(root, &mut times)?;
    run(&archive::archive_step(file), root, &mut times)?;
    archive::record_commit(file, root)?;
    report(&times);
    Ok(())
}

/// `parts` run from the archive `file`: extracted first, then each step
/// converted (`archive::from_archive`), the suites by `Tested`. The shipped
/// code, which the archive's binaries embed, is asked for only where a step
/// compiles for itself, so that it compiles against what they embed. The book
/// is rendered from sources alone. A part that builds what an archive could
/// hold, or chooses from a developer's changes, is refused.
fn from_archive(parts: Vec<Part>, file: &Path, root: &Path) -> Result<Vec<Part>, String> {
    let mut converted = vec![Part::ExtractArchive(file.to_path_buf())];
    let compiles = parts.iter().any(|part| {
        matches!(part, Part::Steps(steps)
            if steps.iter().any(|step| step.label != "format" && archive::compiles_for_itself(step)))
    });
    for part in parts {
        match part {
            Part::ShippedCode if !compiles => {}
            Part::Steps(steps) => converted.push(Part::Steps(
                steps
                    .iter()
                    .map(|step| archive::from_archive(step, root))
                    .collect::<Result<_, _>>()?,
            )),
            Part::StressSuites(..)
            | Part::StressCorpus(..)
            | Part::GeneratedPrograms(_)
            | Part::ExtractArchive(_)
            | Part::ShippedCode
            | Part::RecordedSuite(_)
            | Part::PlatformSuite(_)
            | Part::LeftOut(..)
            | Part::Spec
            | Part::Issues => converted.push(part),
            Part::ChosenSuite
            | Part::Chosen(..)
            | Part::Codegen
            | Part::GrammarBlocks
            | Part::LongInputs
            | Part::LexerDifferential
            | Part::SyntaxDifferential
            | Part::GeneratedInputs
            | Part::LeanBuild => {
                return Err(format!(
                    "`{}` builds, and a gate run from an archive builds nothing",
                    part_labels(&part).join(", ")
                ));
            }
        }
    }
    Ok(converted)
}

/// The archive `file` extracted over the checkout's `target/`, unless a
/// call of the same CI job extracted this very archive already: a job runs
/// a gate's steps one call each, and the suite's and the corpus's would
/// otherwise both unpack it (`archive::identity` says when it may skip).
fn run_extraction(
    root: &Path,
    file: &Path,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let identity = archive::identity(file, archive::ci_job().as_deref())?;
    if let Some(identity) = &identity
        && archive::extracted(root).as_deref() == Some(identity.as_str())
    {
        println!("\n==> extract the archive: extracted already");
        return archive::unchanged_binaries(root);
    }
    archive::is_of_this_commit(file, root)?;
    run(&archive::extract_step(file, root), root, times)?;
    archive::record_binaries(root)?;
    match identity {
        Some(identity) => archive::mark_extracted(root, &identity),
        None => Ok(()),
    }
}

/// Runs `step` with its output shown, and records how long it took.
fn run(step: &Step, root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> {}", step.label);
    let started = Instant::now();
    let status = command_of(step, root)
        .status()
        .map_err(|error| format!("{}: could not start: {error}", step.label))?;
    times.push((step.label.clone(), started.elapsed()));
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} ({status})", step.label))
    }
}

/// The codegen budgets over the checkout at `root`, timed as a step is.
fn run_codegen(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> codegen");
    let started = Instant::now();
    let outcome = codegen::check(root);
    times.push(("codegen".to_string(), started.elapsed()));
    outcome
}

/// The label of the `lean` group's build.
const LEAN_BUILD: &str = "lean build";

/// `lake build` in the formal model's directory with every module's peak
/// memory measured as it builds and held to the budget
/// (`lean_memory.rs`), timed as a step is.
fn run_lean_build(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    let step = Step::lake(LEAN_BUILD, &["build"]);
    println!("\n==> {LEAN_BUILD}");
    let started = Instant::now();
    let outcome = lean_memory::build_and_measure(&root.join(FORMAL_MODEL), command_of(&step, root));
    times.push((LEAN_BUILD.to_string(), started.elapsed()));
    outcome.map_err(|failure| format!("{LEAN_BUILD}: {failure}"))
}

/// The compiled lexer over the long inputs (`long_inputs.rs`), timed as a
/// step is.
fn run_long_inputs(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> long inputs");
    let started = Instant::now();
    let outcome = long_inputs::check(root, &root.join(FORMAL_MODEL));
    times.push(("long inputs".to_string(), started.elapsed()));
    outcome
}

/// The book's grammar and lexical blocks held to the formal model's
/// (`grammar_blocks.rs`), timed as a step is.
fn run_grammar_blocks(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> grammar blocks");
    let started = Instant::now();
    let outcome = grammar_blocks::check(root, &root.join(FORMAL_MODEL));
    times.push(("grammar blocks".to_string(), started.elapsed()));
    outcome
}

/// The lexer's differential run (`lexer_differential.rs`), timed as a
/// step is.
fn run_lexer_differential(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> lexer differential");
    let started = Instant::now();
    let outcome = lexer_differential::check(root, &root.join(FORMAL_MODEL));
    times.push(("lexer differential".to_string(), started.elapsed()));
    outcome
}

/// The grammar's differential run (`syntax_differential.rs`), timed as
/// a step is.
fn run_syntax_differential(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> syntax differential");
    let started = Instant::now();
    let outcome = syntax_differential::check(root, &root.join(FORMAL_MODEL));
    times.push(("syntax differential".to_string(), started.elapsed()));
    outcome
}

/// The generated texts and programs (`generated_texts.rs`,
/// `generated_programs.rs`), timed as a step is.
fn run_generated_inputs(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!("\n==> generated inputs");
    let started = Instant::now();
    let outcome = generated_texts::check(root, &root.join(FORMAL_MODEL));
    times.push(("generated inputs".to_string(), started.elapsed()));
    outcome
}

/// The specification's book checked and rendered into `target/spec/`,
/// timed as a step is.
fn run_spec(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!(
        "
==> spec book"
    );
    let started = Instant::now();
    let outcome = spec::render(root, &root.join("target").join("spec"));
    times.push(("spec book".to_string(), started.elapsed()));
    outcome
}

/// The issue files and their index checked (`issues.rs`), timed as a step
/// is; in this process, as the book is, since a `cargo run -p xtask` step
/// would rebuild the running executable.
fn run_issues(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    println!(
        "
==> issues"
    );
    let started = Instant::now();
    let outcome = issues::run(root, true);
    times.push(("issues".to_string(), started.elapsed()));
    outcome
}

fn report(times: &[(String, Duration)]) {
    println!("\n{:>8}  gate", "seconds");
    for (label, duration) in times {
        println!("{:>8.1}  {label}", duration.as_secs_f64());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every group the usage text names exists, and nothing else does.
    #[test]
    fn the_usage_names_every_group() {
        let named: Vec<&str> = USAGE
            .lines()
            .skip_while(|line| !line.starts_with("groups"))
            .skip(1)
            // Deeper lines go on describing the names above them.
            .filter(|line| !line.starts_with("   "))
            .flat_map(|line| {
                let mut names = Vec::new();
                for word in line.split_whitespace() {
                    let name = word.trim_end_matches(',');
                    names.push(name);
                    if name == word {
                        break;
                    }
                }
                names
            })
            .collect();
        assert!(!named.is_empty());
        for whole in HALVED {
            for half in Half::ALL {
                let name = format!("{whole}-{}", half.name());
                assert!(named.contains(&name.as_str()), "{name}");
            }
        }
        for name in &named {
            assert!(
                group(name).is_some(),
                "the usage names `{name}`, which is no group"
            );
        }
        assert!(group("everything").is_none());
    }

    #[test]
    fn the_end_of_batch_runs_the_runtime_gates_and_the_stress_runs() {
        let labels = labels_of(&group("end-of-batch").expect("a group"));
        assert_eq!(
            labels[..8],
            [
                "image round trips",
                "cache contention",
                "benchmark programs",
                "release checks",
                "lint without a JIT",
                "lint for Apple's JIT",
                "codegen",
                "stress suites"
            ]
        );
        assert_eq!(
            labels
                .iter()
                .filter(|label| label.starts_with("run-corpus"))
                .count(),
            1 + stress::STRESS_RUNS.len()
        );
    }

    /// The labels of `parts`' steps, `shipped code` for the task.
    fn labels_of(parts: &[Part]) -> Vec<String> {
        parts.iter().flat_map(part_labels).collect()
    }

    /// One stress run alone, as a CI job runs it: the suite under it, the
    /// shipped code before it, or the corpus under its modes.
    #[test]
    fn only_one_stress_run_keeps_that_run_alone() {
        for (name, schedule) in [
            ("stress", Schedule::PullRequest),
            ("stress-nightly", Schedule::Nightly),
        ] {
            let mut parts = group(name).expect("a group");
            place_shipped_code(&mut parts);
            for suite in Suite::all() {
                let run = suite.name();
                let kept = only(parts.clone(), &format!("stress {run}")).expect("a stress run");
                assert_eq!(
                    kept,
                    [
                        Part::ShippedCode,
                        Part::StressSuites(vec![suite.clone()], schedule)
                    ]
                );
                let kept =
                    only(parts.clone(), &format!("run-corpus under {run}")).expect("a corpus run");
                assert_eq!(
                    kept,
                    [Part::ShippedCode, Part::StressCorpus(suite, schedule)]
                );
            }
            let kept = only(parts.clone(), "stress suites").expect("every stress run");
            assert_eq!(kept.len(), 2);
            let refusal = only(parts, "stress unknown").expect_err("no run");
            assert!(refusal.contains("stress moving-code"), "{refusal}");
        }
    }

    /// Any modes are named where a run is, with what they stand under: the
    /// suite and the corpus, in either group and in no other.
    #[test]
    fn one_mode_or_several_run_alone() {
        let parts = group("stress-nightly").expect("a group");
        let label = "stress COMPACT_CODE+DISCARD_OPTIMIZED";
        let modes = Suite::Modes(vec!["COMPACT_CODE", "DISCARD_OPTIMIZED"]);
        assert_eq!(
            only(parts.clone(), label),
            Ok(vec![
                Part::ShippedCode,
                Part::StressSuites(vec![modes.clone()], Schedule::Nightly)
            ])
        );
        assert_eq!(
            only(
                parts.clone(),
                "run-corpus under COMPACT_CODE+DISCARD_OPTIMIZED"
            ),
            Ok(vec![
                Part::ShippedCode,
                Part::StressCorpus(modes, Schedule::Nightly)
            ])
        );
        assert!(only(parts.clone(), "stress LEAVE_CALLERS").is_ok());
        for (refused, says) in [
            ("stress ZONE", "no stress mode `ZONE`"),
            ("stress COMPACT_CODE+", "no stress mode ``"),
            ("stress COMPACT_CODE+COMPACT_CODE", "stands twice"),
            ("run-corpus under NO_JIT", "no stress mode `NO_JIT`"),
        ] {
            let refusal = only(parts.clone(), refused).expect_err(refused);
            assert!(refusal.contains(says), "{refusal}");
        }
        assert!(only(group("commit").expect("a group"), label).is_err());
    }

    /// The seed is one for the whole call, and none is asked for where no
    /// stress run is.
    #[test]
    fn only_a_group_of_stress_runs_has_a_seed() {
        assert_eq!(stress_seed(&group("commit").expect("a group")), Ok(None));
        for name in ["stress", "stress-nightly", "end-of-batch"] {
            let seed = stress_seed(&group(name).expect("a group")).expect("a seed");
            assert!(seed.is_some(), "{name}");
        }
    }

    #[test]
    fn only_keeps_the_named_step_and_the_shipped_code() {
        let mut parts = group("commit").expect("a group");
        place_shipped_code(&mut parts);
        let kept = only(parts, "lint").expect("a step of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "lint"]);
    }

    #[test]
    fn only_a_part_of_its_own_keeps_that_part() {
        let mut parts = group("commit-full").expect("a group");
        place_shipped_code(&mut parts);
        let kept = only(parts, "suite").expect("a part of the group");
        assert_eq!(kept, [Part::ShippedCode, Part::RecordedSuite(None)]);
    }

    #[test]
    fn only_the_shipped_code_keeps_it_alone() {
        let mut parts = group("commit").expect("a group");
        place_shipped_code(&mut parts);
        let kept = only(parts, "shipped code").expect("a part of every call");
        assert_eq!(kept, [Part::ShippedCode]);
    }

    #[test]
    fn only_formatting_runs_without_the_shipped_code() {
        let mut parts = group("commit").expect("a group");
        place_shipped_code(&mut parts);
        let kept = only(parts, "format").expect("a step of the group");
        assert_eq!(labels_of(&kept), ["format"]);
    }

    #[test]
    fn only_a_step_the_groups_lack_is_refused_naming_theirs() {
        let mut parts = group("commit").expect("a group");
        place_shipped_code(&mut parts);
        let refusal = only(parts, "codegen").expect_err("no step of the commit group");
        assert!(refusal.contains("`codegen`"), "{refusal}");
        assert!(
            refusal.contains("lint") && refusal.contains("plugin"),
            "{refusal}"
        );
    }

    #[test]
    fn the_shipped_code_runs_once_right_after_formatting() {
        let mut parts = group("images").expect("a group");
        parts.extend(group("commit").expect("a group"));
        parts.extend(group("commit").expect("a group"));
        place_shipped_code(&mut parts);
        let labels = labels_of(&parts);
        assert_eq!(
            labels
                .iter()
                .filter(|label| **label == "shipped code")
                .count(),
            1
        );
        assert_eq!(labels[..3], ["image round trips", "format", "shipped code"]);
    }

    #[test]
    fn without_formatting_the_shipped_code_runs_first() {
        let mut parts = group("images").expect("a group");
        parts.extend(group("caches").expect("a group"));
        place_shipped_code(&mut parts);
        assert_eq!(
            labels_of(&parts),
            ["shipped code", "image round trips", "cache contention"]
        );
    }

    /// The codegen budgets are a group of their own, and the end of a batch
    /// runs them after the release checks and before the stress runs.
    #[test]
    fn the_codegen_group_runs_the_budgets() {
        assert_eq!(group("codegen"), Some(vec![Part::Codegen]));
        let labels = labels_of(&group("end-of-batch").expect("a group")).join(",");
        assert!(labels.contains(
            "release checks,lint without a JIT,lint for Apple's JIT,codegen,stress suites"
        ));
    }

    /// The formal model's group builds the proofs, measuring each
    /// module's memory, then checks their axioms, both in the model's
    /// directory, then holds the book's
    /// grammar and lexical blocks to the model's, then runs the compiled lexer
    /// and parser over the long inputs and against `ns-syntax`'s over
    /// every source, and is no part of a batch's end: a commit touching the model runs
    /// it, as `analyzer` and `memory`.
    #[test]
    fn the_lean_group_builds_the_proofs_checks_their_axioms_and_lexes_long_inputs() {
        let mut parts = group("lean").expect("a group");
        let [
            Part::LeanBuild,
            Part::Steps(steps),
            Part::GrammarBlocks,
            Part::LongInputs,
            Part::LexerDifferential,
            Part::SyntaxDifferential,
            Part::GeneratedInputs,
        ] = parts.as_slice()
        else {
            panic!(
                "lean is the measured build, then the axiom check, then the grammar blocks, \
                 then the long inputs, then the lexer's and the grammar's differential runs, \
                 then the generated inputs"
            );
        };
        assert!(steps.iter().all(|step| step.program == Program::Lake));
        let arguments: Vec<&[String]> = steps.iter().map(|step| &step.arguments[..]).collect();
        assert_eq!(arguments, [&["exe", "check-axioms"][..]]);
        for step in steps {
            let command = command_of(step, Path::new("/repository"));
            assert_eq!(
                command.get_current_dir(),
                Some(Path::new("/repository").join(FORMAL_MODEL).as_path())
            );
        }
        place_shipped_code(&mut parts);
        assert_eq!(
            labels_of(&parts),
            [
                "shipped code",
                "lean build",
                "axiom check",
                "grammar blocks",
                "long inputs",
                "lexer differential",
                "syntax differential",
                "generated inputs"
            ]
        );
        let kept = only(parts.clone(), "lean build").expect("a part of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "lean build"]);
        let kept = only(parts.clone(), "axiom check").expect("a step of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "axiom check"]);
        let kept = only(parts.clone(), "grammar blocks").expect("a part of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "grammar blocks"]);
        let kept = only(parts.clone(), "long inputs").expect("a part of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "long inputs"]);
        let kept = only(parts.clone(), "lexer differential").expect("a part of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "lexer differential"]);
        let kept = only(parts.clone(), "syntax differential").expect("a part of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "syntax differential"]);
        let kept = only(parts, "generated inputs").expect("a part of the group");
        assert_eq!(labels_of(&kept), ["shipped code", "generated inputs"]);
        let batch = labels_of(&group("end-of-batch").expect("a group"));
        assert!(!batch.iter().any(|label| {
            label == "lean build"
                || label == "grammar blocks"
                || label == "long inputs"
                || label == "lexer differential"
                || label == "syntax differential"
                || label == "generated inputs"
        }));
    }

    /// The short extent of the formal model's gate runs every part of the
    /// whole one, in its order, but the long and the generated inputs.
    #[test]
    fn the_lean_sources_group_leaves_out_the_long_and_the_generated_inputs_alone() {
        let short = group("lean-sources").expect("a group");
        assert_eq!(
            labels_of(&short),
            [
                "lean build",
                "axiom check",
                "grammar blocks",
                "lexer differential",
                "syntax differential"
            ]
        );
        let whole = group("lean").expect("a group");
        let left_out: Vec<Part> = whole
            .iter()
            .filter(|part| !short.contains(part))
            .cloned()
            .collect();
        assert_eq!(left_out, [Part::LongInputs, Part::GeneratedInputs]);
    }

    /// The end of a batch runs no Docker group: `linux` and `aarch64` run
    /// on demand (decided with the user 2026-11-15), the stress runs last.
    #[test]
    fn the_end_of_batch_runs_no_docker_group() {
        let parts = group("end-of-batch").expect("a group");
        assert!(parts.ends_with(&group("stress").expect("a group")));
        for docker in ["linux", "aarch64"] {
            for part in group(docker).expect("a group") {
                assert!(
                    !parts.contains(&part),
                    "{docker} is not part of the end of a batch"
                );
            }
        }
    }

    /// The script a Docker step runs, its last argument.
    fn script_of(step: &Step) -> &str {
        step.arguments.last().expect("a script")
    }

    /// Each Docker group first builds the image, then copies the working
    /// tree into the working copy, so that what it checks is the tree on
    /// the host, uncommitted work included; every later step runs in a
    /// container of the image, the checkout read-only beside the volumes.
    #[test]
    fn the_docker_groups_build_the_image_and_copy_the_tree_first() {
        for name in ["linux", "aarch64"] {
            let parts = group(name).expect("a group");
            let [Part::Steps(steps)] = parts.as_slice() else {
                panic!("{name} is one run of steps");
            };
            assert_eq!(steps[0].program, Program::Docker);
            assert_eq!(
                steps[0].arguments,
                [
                    "build",
                    "--platform",
                    "linux/amd64",
                    "--tag",
                    "ns-next-gates",
                    "xtask/docker"
                ]
            );
            assert_eq!(script_of(&steps[1]), copy_into_working_copy());
            for step in &steps[1..] {
                assert_eq!(step.program, Program::Docker);
                assert_eq!(
                    step.arguments[..5],
                    ["run", "--rm", "--init", "--platform", "linux/amd64"]
                );
                let root = repository_root();
                let mounts = [
                    format!(
                        "type=bind,source={},target=/checkout,readonly",
                        root.display()
                    ),
                    format!(
                        "type=volume,source={},target=/work",
                        volume_name(&root, "work")
                    ),
                    format!(
                        "type=volume,source={},target=/work/target",
                        volume_name(&root, "target")
                    ),
                    format!(
                        "type=volume,source={},target=/usr/local/cargo/registry",
                        volume_name(&root, "registry")
                    ),
                    format!(
                        "type=volume,source={},target=/usr/local/cargo/git",
                        volume_name(&root, "git")
                    ),
                ];
                for mount in &mounts {
                    assert!(
                        step.arguments
                            .windows(2)
                            .any(|pair| pair == ["--mount", mount]),
                        "{}: {mount}",
                        step.label
                    );
                }
                let length = step.arguments.len();
                assert_eq!(
                    step.arguments[length - 4..length - 1],
                    ["ns-next-gates", "bash", "-c"]
                );
            }
            assert!(
                steps[2..]
                    .iter()
                    .all(|step| script_of(step).contains("cargo "))
            );
        }
    }

    /// Each checkout has volumes of its own, named the same on every run.
    #[test]
    fn a_volume_is_named_after_its_checkout() {
        let first = Path::new("/checkouts/first");
        let name = volume_name(first, "work");
        assert_eq!(name, volume_name(first, "work"));
        assert!(name.starts_with("ns-next-gates-") && name.ends_with("-work"));
        assert_eq!(name.len(), "ns-next-gates-".len() + 12 + "-work".len());
        assert_ne!(name, volume_name(Path::new("/checkouts/second"), "work"));
        assert_ne!(name, volume_name(first, "target"));
    }

    /// A linked worktree's container reads the repository's git metadata
    /// from a mount, through `GIT_DIR`; a checkout whose `.git` is a
    /// directory needs nothing, since the copy takes it along.
    #[test]
    fn a_linked_worktree_mounts_the_repositorys_git_metadata() {
        assert!(git_arguments(None).is_empty());
        let arguments = git_arguments(Some((
            PathBuf::from("/repository/.git"),
            Path::new("worktrees").join("feature"),
        )));
        assert_eq!(
            arguments,
            [
                "--mount",
                "type=bind,source=/repository/.git,target=/checkout-git,readonly",
                "--env",
                "GIT_DIR=/checkout-git/worktrees/feature",
                "--env",
                "GIT_WORK_TREE=/work",
            ]
        );
        if !repository_root().join(".git").is_file() {
            assert_eq!(linked_worktree_git(&repository_root()), None);
        }
    }

    /// The copy keeps the working copy's build directory, and copies `.git`.
    #[test]
    fn the_copy_leaves_the_build_directory_alone() {
        let copy = copy_into_working_copy();
        assert!(copy.starts_with("rsync -a --delete "));
        assert!(copy.contains("--filter=':- .gitignore' "));
        assert!(
            copy.contains("--exclude /target "),
            "the build directory's mount point"
        );
        assert!(!copy.contains("--exclude /.git "));
        assert!(copy.ends_with("/checkout/ /work/"));
    }

    /// `linux` also verifies the Newspeak benchmark programs, as the
    /// host's `benchmarks` group does, without their Java and Python
    /// counterparts, which run nothing that differs by platform; `aarch64`
    /// does not. Only `linux` runs the doctests: those of
    /// `Interpreter::enter` boot an interpreter and reserve memory, and
    /// `aarch64`'s `cargo test --doc` would build them for the host.
    #[test]
    fn only_linux_runs_the_benchmark_programs() {
        let scripts = |name: &str| -> Vec<String> {
            let parts = group(name).expect("a group");
            let [Part::Steps(steps)] = parts.as_slice() else {
                panic!("{name} is one run of steps");
            };
            steps
                .iter()
                .map(|step| script_of(step).to_string())
                .collect()
        };
        let runs_benchmarks = |name: &str| {
            scripts(name).iter().any(|script| {
                script == "cargo nextest run --workspace --profile benchmarks-newspeak"
            })
        };
        assert!(runs_benchmarks("linux"));
        assert!(!runs_benchmarks("aarch64"));
        let runs_doctests = |name: &str| {
            scripts(name)
                .iter()
                .any(|script| script == "cargo test --workspace --doc")
        };
        assert!(runs_doctests("linux"));
        assert!(!runs_doctests("aarch64"));
    }

    /// Each Docker group's suite runs the generated profile `platform`,
    /// the config written in the container first.
    #[test]
    fn the_docker_suites_leave_out_what_no_platform_reaches() {
        for name in ["linux", "aarch64"] {
            let parts = group(name).expect("a group");
            let [Part::Steps(steps)] = parts.as_slice() else {
                panic!("{name} is one run of steps");
            };
            let suite = steps
                .iter()
                .find(|step| step.label == format!("{name} suite"))
                .expect("a suite");
            let script = script_of(suite);
            assert!(script.contains(
                "cargo xtask nextest-config && cargo nextest run --workspace \
                 --config-file /work/target/xtask/nextest.toml --profile platform "
            ));
        }
    }

    /// The `aarch64` suite runs for its target, through the cross linker
    /// and the emulator's library prefix.
    #[test]
    fn the_aarch64_suite_runs_for_its_target() {
        let parts = group("aarch64").expect("a group");
        let [Part::Steps(steps)] = parts.as_slice() else {
            panic!("aarch64 is one run of steps");
        };
        let suite = script_of(steps.last().expect("a step"));
        assert!(suite.contains("--target aarch64-unknown-linux-gnu"));
        assert!(suite.contains("--test-threads $(nproc)"));
        for variable in [
            "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc",
            "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=qemu-aarch64",
            "QEMU_LD_PREFIX=/usr/aarch64-linux-gnu",
            "RUST_MIN_STACK=8388608",
        ] {
            assert!(suite.contains(variable), "{variable}");
        }
    }

    /// The matrices of `key` in the workflow `name` under
    /// `.github/workflows/`: the lists the lines below each `<key>:` hold.
    fn matrices(name: &str, key: &str) -> Vec<Vec<String>> {
        let workflow =
            crate::checkout::text(repository_root().join(".github/workflows").join(name));
        let lines: Vec<&str> = workflow.lines().map(str::trim).collect();
        lines
            .iter()
            .enumerate()
            .filter(|(index, line)| {
                // `defaults: run:` holds no list.
                **line == format!("{key}:")
                    && lines
                        .get(index + 1)
                        .is_some_and(|next| next.starts_with("- "))
            })
            .map(|(index, _)| {
                lines[index + 1..]
                    .iter()
                    .map_while(|line| line.strip_prefix("- "))
                    .map(str::to_string)
                    .collect()
            })
            .collect()
    }

    /// Every run is a job of the pull request's workflow, and what the plan
    /// says one of each platform of the nightly one: the suite and then the
    /// corpus under it, by the names the groups take. The form offers each.
    #[test]
    fn the_stress_workflows_run_every_run() {
        let runs: Vec<String> = stress::STRESS_RUNS
            .iter()
            .map(|run| run.name.to_string())
            .collect();
        // The seven, or what the form asked for, of a night's plan
        // (`stress-plan`), under the names each group takes.
        for group_name in ["stress", "stress-nightly"] {
            let parts = group(group_name).expect("a group");
            for run in &runs {
                for label in ["stress", "run-corpus under"] {
                    assert!(only(parts.clone(), &format!("{label} {run}")).is_ok());
                }
            }
        }
        let text_of = |workflow: &str| {
            crate::checkout::text(repository_root().join(".github/workflows").join(workflow))
        };
        assert_eq!(matrices("tests.yml", "run"), std::slice::from_ref(&runs));
        let pull_request = text_of("tests.yml");
        for step in [
            "stress ${{ matrix.run }}",
            "run-corpus under ${{ matrix.run }}",
            "run-corpus",
        ] {
            let command = if step == "run-corpus" {
                "tasks/xtask gates stress --archive suite.tar.zst --only run-corpus\n".to_string()
            } else {
                format!("tasks/xtask gates stress --archive suite.tar.zst --only \"{step}\"\n")
            };
            assert_eq!(pull_request.matches(&command).count(), 1, "{step}");
        }

        let nightly = text_of("stress.yml");
        let of_a_platform = |line: &str| {
            assert_eq!(nightly.matches(line).count(), 4, "{line}");
        };
        of_a_platform("        run: ${{ fromJSON(needs.plan.outputs.suites) }}\n");
        of_a_platform("      GROUP: ${{ needs.plan.outputs.group }}\n");
        of_a_platform("      NS_NEXT_STRESS_SEED: ${{ needs.plan.outputs.seed }}\n");
        of_a_platform("      RUN: ${{ matrix.run }}\n");
        for step in ["\"stress $RUN\"", "\"run-corpus under $RUN\"", "run-corpus"] {
            of_a_platform(&format!(
                "        run: tasks/xtask gates \"$GROUP\" --archive suite.tar.zst --only {step}\n"
            ));
        }
        for platform in ["linux", "linux-arm", "macos", "windows"] {
            assert!(
                nightly.contains(&format!("    needs: [plan, archive-{platform}]\n")),
                "{platform}"
            );
        }
        // A run a job's timeouts do not name would get the longest, or none.
        for (text, tables) in [(&pull_request, 1), (&nightly, 3)] {
            let named: Vec<Vec<String>> = text
                .lines()
                .filter(|line| line.contains("timeout-minutes") && line.contains("[matrix.run]"))
                .map(|line| {
                    line.split('"')
                        .skip(1)
                        .step_by(2)
                        .map(str::to_string)
                        .collect()
                })
                .collect();
            assert_eq!(named, vec![runs.clone(); tables]);
        }
        // The form offers the runs there are, and every one.
        let mut choices = vec!["all".to_string()];
        choices.extend(runs);
        choices.push("generated".to_string());
        assert!(
            nightly.contains(&format!("        options: [{}]\n", choices.join(", "))),
            "the form's runs"
        );
    }

    /// The generated programs run on each platform of the nightly workflow as
    /// the plan shares them out, once its stress runs have ended, a failed one
    /// too, and one job's failure stops no other. A job the plan gives nothing
    /// is skipped, since GitHub refuses an empty matrix.
    #[test]
    fn the_nightly_workflow_runs_generated_programs_on_every_platform() {
        let nightly = workflow("stress.yml");
        for (name, runner) in [
            ("linux", "ubuntu-latest"),
            ("linux-arm", "ubuntu-24.04-arm"),
            ("macos", "macos-latest"),
            ("windows", "windows-latest"),
        ] {
            let job = job_of(&nightly, &format!("generated-{name}"));
            for line in [
                format!("needs: [plan, archive-{name}, stress-{name}]"),
                format!(
                    "if: ${{{{ !cancelled() && needs.archive-{name}.result == 'success' && needs.plan.outputs.generated-{name} != '[]' }}}}"
                ),
                "  fail-fast: false".to_string(),
                format!("    include: ${{{{ fromJSON(needs.plan.outputs.generated-{name}) }}}}"),
                "uses: ./.github/workflows/generated.yml".to_string(),
                format!("  os: {runner}"),
                "  group: ${{ matrix.group }}".to_string(),
                "  programs: ${{ matrix.programs }}".to_string(),
                "  seed: ${{ matrix.seed }}".to_string(),
                "  timeout: ${{ matrix.timeout }}".to_string(),
            ] {
                assert!(job.contains(&format!("    {line}\n")), "{name}: {line}");
            }
            assert!(runtime_programs::PLATFORMS.contains(&name));
            assert!(job_of(&nightly, "plan").contains(&format!(
                "      generated-{name}: ${{{{ steps.plan.outputs.generated-{name} }}}}\n"
            )));
            let job = job_of(&nightly, &format!("stress-{name}"));
            assert!(job.contains("    if: ${{ needs.plan.outputs.suites != '[]' }}\n"));
        }
        let called = workflow("generated.yml");
        assert!(called.contains("run: tasks/xtask gates \"$GROUP\" --archive suite.tar.zst\n"));
        assert!(called.contains("run: target/debug/xtask gates \"$GROUP\"\n"));
        for name in ["generated", "generated-debug", "generated-release"] {
            assert!(group(name).is_some(), "{name}");
        }
        assert!(called.contains("if: ${{ inputs.group == 'generated-debug' }}\n"));
        assert!(called.contains("if: ${{ inputs.group == 'generated-release' }}\n"));
    }

    /// The lines of the workflow `text` whose value YAML reads otherwise than
    /// it is written: one without quotes, a block's sign or a bracket, a plain
    /// scalar, which `: ` turns into a mapping and ` #` ends. GitHub refuses a
    /// workflow with the first whole, so that none of its jobs run and no
    /// check says so.
    fn lines_that_need_quotes(text: &str) -> Vec<&str> {
        let is_plain = |value: &str| !value.starts_with(['"', '\'', '|', '>', '[', '{', '#']);
        // The column of the key whose block the lines below lie in.
        let mut block: Option<usize> = None;
        let mut found = Vec::new();
        for line in text.lines() {
            let written = line.trim_start();
            let mut column = line.len() - written.len();
            if written.is_empty() || block.is_some_and(|key| column > key) {
                continue;
            }
            block = None;
            let mut entry = written;
            while let Some(item) = entry.strip_prefix("- ") {
                column += entry.len() - item.trim_start().len();
                entry = item.trim_start();
            }
            // `${{ … }}` and the like are no keys: a value, an item's.
            let value = match entry.split_once(':') {
                Some((key, value))
                    if key
                        .chars()
                        .all(|letter| letter.is_ascii_alphanumeric() || "_-".contains(letter))
                        && (value.is_empty() || value.starts_with(' ')) =>
                {
                    value.trim()
                }
                _ => entry.trim_end(),
            };
            if value.starts_with(['|', '>']) {
                block = Some(column);
            }
            if is_plain(value)
                && (value.contains(": ") || value.ends_with(':') || value.contains(" #"))
            {
                found.push(line);
            }
        }
        found
    }

    #[test]
    fn a_plain_value_yaml_would_split_is_found() {
        let text = "\
# A comment: read by no one # at all
on:
  schedule:
    - cron: '17 1 * * *'
jobs:
  suite:
    timeout-minutes: ${{ fromJSON('{\"codegen\": 25}')[matrix.group] }}
    if: ${{ needs.changes.outputs.plugin == 'true' }}
    name: a name # cut
    env:
      QUOTED: '${{ fromJSON(''{\"codegen\": 25}'')[matrix.group] }}'
      LIST: [\"a: b\"]
    steps:
      - run: |
          echo \"a: b\" # the script's own
        name: beside: the block
      - an item: of two
";
        assert_eq!(
            lines_that_need_quotes(text),
            [
                "    timeout-minutes: ${{ fromJSON('{\"codegen\": 25}')[matrix.group] }}",
                "    name: a name # cut",
                "        name: beside: the block",
                "      - an item: of two",
            ]
        );
    }

    #[test]
    fn no_value_of_a_workflow_needs_quotes_it_lacks() {
        let workflows = repository_root().join(".github/workflows");
        let mut read = 0;
        for entry in std::fs::read_dir(&workflows).expect("the workflows") {
            let path = entry.expect("an entry").path();
            let text = crate::checkout::text(path.clone());
            let lines = lines_that_need_quotes(&text);
            assert!(lines.is_empty(), "{}: {lines:#?}", path.display());
            read += 1;
        }
        assert!(read > 0, "no workflow in {}", workflows.display());
    }

    /// What a person writes into the form reaches a script through its
    /// environment alone, never as text of the script, where a shell would
    /// read it.
    #[test]
    fn no_script_of_the_stress_workflow_holds_an_expression() {
        let text = crate::checkout::text(repository_root().join(".github/workflows/stress.yml"));
        // How far the block's key is indented, while within a `run: |`.
        let mut block: Option<usize> = None;
        for line in text.lines() {
            let indentation = line.len() - line.trim_start().len();
            if block.is_some_and(|key| !line.trim().is_empty() && indentation <= key) {
                block = None;
            }
            let trimmed = line.trim_start().trim_start_matches("- ");
            let script = trimmed.strip_prefix("run: ");
            // A matrix's `run:` is a list, read by no shell.
            let is_a_matrix = script == Some("${{ fromJSON(needs.plan.outputs.suites) }}")
                || script == Some("${{ steps.decide.outputs.run }}");
            if block.is_some() || (script.is_some() && !is_a_matrix) {
                assert!(!line.contains("${{"), "{line}");
            }
            if script.is_some_and(|script| script.starts_with('|')) {
                block = Some(indentation);
            }
        }
    }

    /// `commit` has the steps of `commit-full` in its order, and three of
    /// them run what the changed files choose.
    #[test]
    fn the_local_commit_group_chooses_from_the_whole_one() {
        let whole = group("commit-full").expect("a group");
        let local = group("commit").expect("a group");
        assert_eq!(labels_of(&local), labels_of(&whole));
        assert!(whole.contains(&Part::RecordedSuite(None)));
        assert!(local.contains(&Part::ChosenSuite));
        assert!(!local.contains(&Part::RecordedSuite(None)));
        let chosen = |parts: &[Part]| -> Vec<(GatePart, String)> {
            parts
                .iter()
                .filter_map(|part| match part {
                    Part::Chosen(gate_part, step) => Some((*gate_part, step.label.clone())),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(
            chosen(&local),
            [
                (GatePart::CorpusParse, "corpus parse".to_string()),
                (GatePart::Plugin, "plugin".to_string())
            ]
        );
        assert_eq!(chosen(&whole), []);
    }

    /// A step asked for by its name runs, whatever changed.
    #[test]
    fn only_a_chosen_step_runs_it_unasked_of_the_choice() {
        for label in ["corpus parse", "plugin"] {
            let kept = only(group("commit").expect("a group"), label).expect("a step");
            assert!(
                matches!(&kept[..], [Part::ShippedCode, Part::Steps(steps)] if steps.len() == 1),
                "{label}: {kept:?}"
            );
            assert_eq!(
                kept,
                only(group("commit-full").expect("a group"), label).expect("a step"),
                "{label}"
            );
        }
    }

    #[test]
    fn the_local_suite_builds_and_is_refused_from_an_archive() {
        for (part, label) in [("suite", "suite"), ("plugin", "plugin")] {
            let parts: Vec<Part> = group("commit")
                .expect("a group")
                .into_iter()
                .filter(|kept| part_labels(kept).contains(&part.to_string()))
                .collect();
            let refusal = from_archive(parts, Path::new("suites.tar.zst"), Path::new("."))
                .expect_err("a step that builds");
            assert!(refusal.contains(label), "{refusal}");
        }
    }

    /// What a workflow's `text` says of the commit gate, comments aside.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct WorkflowGate {
        /// The lines that name the group `commit`, a word of its own,
        /// wherever a call may take a group from: after `gates` however
        /// xtask is started, in a matrix, in a variable.
        local: Vec<String>,
        /// The steps of `commit-full` it runs one by one.
        steps: Vec<String>,
    }

    fn workflow_gate(text: &str) -> WorkflowGate {
        let mut gate = WorkflowGate::default();
        for line in text.lines().map(str::trim) {
            // A display text calls nothing.
            if ["#", "name:", "- name:", "description:"]
                .iter()
                .any(|start| line.starts_with(start))
            {
                continue;
            }
            let line = line.split(" #").next().unwrap_or(line);
            let mut words = line.split(|character: char| {
                character.is_whitespace() || "\"'[]{},:=;&|()`".contains(character)
            });
            if words.any(|word| word == "commit") {
                gate.local.push(line.to_string());
            }
            // The test workflow names the group by the platform.
            if let Some((start, step)) =
                line.split_once(" gates commit-full --only ").or_else(|| {
                    line.split_once(" gates ${{ env.GATE }} --archive suite.tar.zst --only ")
                })
                && start.contains("xtask")
            {
                gate.steps.push(step.trim().trim_matches('"').to_string());
            }
        }
        gate
    }

    #[test]
    fn a_workflow_calling_the_local_gate_is_found_in_every_spelling() {
        for local in [
            "run: cargo xtask gates commit --only plugin",
            "run: target/debug/xtask gates commit",
            "run: tasks/xtask gates commit --archive suite.tar.zst --only suite",
            "run: cargo run -p xtask -- gates commit --only suite",
            "run: cargo xtask gates images commit",
            "run: cargo xtask gates 'commit'",
            "- run: cargo xtask gates commit # the gate",
            "- group: commit",
            "group: [images, commit]",
            "group: [\"commit\"]",
            "- commit",
            "GROUP: commit",
            "gates commit \\",
        ] {
            assert_eq!(workflow_gate(local).local.len(), 1, "{local}");
        }
        for other in [
            "# run: cargo xtask gates commit",
            "run: cargo xtask gates commit-full --only suite",
            "commit-gate:",
            "- name: commit gate",
            "key: ${{ github.event.head_commit.id }}",
        ] {
            assert_eq!(workflow_gate(other).local, Vec::<String>::new(), "{other}");
        }
    }

    #[test]
    fn a_step_commented_out_of_a_workflow_is_no_run() {
        let steps = |text: &str| workflow_gate(text).steps;
        assert_eq!(
            steps("run: cargo xtask gates commit-full --only \"spec book\""),
            ["spec book"]
        );
        assert_eq!(
            steps("run: target/debug/xtask gates commit-full --only lint"),
            ["lint"]
        );
        for none in [
            "# run: cargo xtask gates commit-full --only lint",
            "run: echo # cargo xtask gates commit-full --only lint",
            "- name: cargo xtask gates commit-full --only lint",
        ] {
            assert_eq!(steps(none), Vec::<String>::new(), "{none}");
        }
    }

    /// GitHub runs what the local gate leaves out, so no workflow may call
    /// the local group, and the test workflow runs every step of the whole
    /// one.
    #[test]
    fn the_workflows_run_the_whole_commit_gate() {
        // The composite actions the workflows use lie beside them.
        let mut directories = vec![repository_root().join(".github")];
        let mut files = Vec::new();
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(directory).expect("a directory of .github") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    directories.push(path);
                } else if path
                    .extension()
                    .is_some_and(|extension| extension == "yml" || extension == "yaml")
                {
                    files.push(path);
                }
            }
        }
        let mut run = Vec::new();
        for path in files {
            let text = crate::checkout::text(&path);
            let gate = workflow_gate(&text);
            assert_eq!(gate.local, Vec::<String>::new(), "{}", path.display());
            run.extend(gate.steps);
        }
        for label in labels_of(&group("commit-full").expect("a group")) {
            // The archive's build writes it for every job that runs from it.
            if label != "shipped code" {
                assert!(run.contains(&label), "{label}: {run:?}");
            }
        }
    }

    /// Every platform's gate has every step of the whole one, by its label, and
    /// what it leaves out is named here, never in the workflow, which only says
    /// which platform runs the whole.
    #[test]
    fn each_platform_leaves_out_what_cannot_differ_there() {
        let whole = group("commit-full").expect("a group");
        let platform = group("commit-platform").expect("a group");
        assert_eq!(labels_of(&platform), labels_of(&whole));
        let left_out: Vec<&str> = platform
            .iter()
            .filter_map(|part| match part {
                Part::LeftOut(label, _) => Some(label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(left_out, ["format", "spec book", "issues", "corpus parse"]);
        assert!(platform.contains(&Part::PlatformSuite(None)));
        assert!(!platform.contains(&Part::RecordedSuite(None)));
        for part in &whole {
            let labels = part_labels(part);
            if ["lint", "release type check", "doctests"].contains(&labels[0].as_str()) {
                assert!(platform.contains(part), "{labels:?}");
            }
        }

        // The plugin's tasks: all but on Linux on AArch64.
        for (system, architecture) in [
            ("windows", "x86_64"),
            ("macos", "aarch64"),
            ("linux", "x86_64"),
        ] {
            assert_eq!(plugin_platform_step(system, architecture), plugin_step());
        }
        let on_arm = plugin_platform_step("linux", "aarch64");
        let build =
            crate::checkout::text(repository_root().join("editors/jetbrains/build.gradle.kts"));
        let tasks: Vec<&String> = on_arm
            .arguments
            .iter()
            .filter(|argument| argument.ends_with("Test"))
            .collect();
        assert_eq!(tasks, ["debugProcessTest", "traceFileTest"]);
        for task in tasks {
            assert!(
                build.contains(&format!("register<Test>(\"{task}\")")),
                "{task}"
            );
        }

        let workflow = workflow("commit-gate.yml");
        let job = job_of(&workflow, "half");
        assert!(job.contains(
            "      GATE: ${{ inputs.os == 'ubuntu-latest' && 'commit-full' || 'commit-platform' }}\
             -${{ matrix.half }}\n"
        ));
        let by_platform = job
            .lines()
            .filter(|line| !line.trim_start().starts_with('#') && line.contains("inputs.os"))
            .count();
        // The job's name, its runner, its timeout, the group and what needs
        // the cache.
        assert_eq!(
            by_platform, 5,
            "a step chosen by its platform in the workflow"
        );
        // What needs the whole gate's tool or its rewritten sources.
        assert_eq!(job.matches("env.GATE == 'commit-full-runtime'").count(), 2);
    }

    /// The text of the workflow `name`.
    fn workflow(name: &str) -> String {
        crate::checkout::text(repository_root().join(".github/workflows").join(name))
    }

    /// The CI installs the nextest the gates' image has, named wherever it is: what
    /// starts a test through the guard is experimental there, and another version
    /// may refuse the settings, in every job at once.
    #[test]
    fn every_job_installs_the_nextest_of_the_image() {
        let root = repository_root();
        let image = crate::checkout::text(root.join("xtask/docker/Dockerfile"));
        let version = image
            .lines()
            .find_map(|line| line.strip_prefix("ARG NEXTEST_VERSION="))
            .expect("the image names its nextest");
        let installed = format!("cargo-nextest@{version}");
        let mut files = vec![root.join(".github/actions/from-archive/action.yml")];
        let workflows = std::fs::read_dir(root.join(".github/workflows")).expect("workflows");
        files.extend(workflows.map(|entry| entry.expect("a workflow").path()));
        let mut found = 0;
        for file in files {
            let text = crate::checkout::text(&file);
            for line in text.lines().map(str::trim) {
                let tools = line
                    .strip_prefix("tool: ")
                    .or_else(|| line.strip_prefix("tools: "));
                let nextest = tools
                    .into_iter()
                    .flat_map(|tools| tools.split(','))
                    .map(str::trim)
                    .filter(|tool| tool.starts_with("cargo-nextest"));
                for tool in nextest {
                    assert_eq!(tool, installed, "{}", file.display());
                    found += 1;
                }
            }
        }
        assert!(found > 0, "no job installs nextest");
    }

    /// The two halves of a gate together are the gate, and share nothing but the
    /// shipped code each builds against: every step runs in one of them, as it
    /// would in the whole, and is named left out in the other, and the suite's
    /// halves are a filterset and its negation, so that a test of a package or
    /// binary no one thought of runs in exactly one.
    #[test]
    fn the_halves_of_the_commit_gate_are_the_whole_and_share_nothing() {
        let gates = HALVED
            .into_iter()
            .flat_map(|name| ["linux", "windows", "macos"].map(|system| (name, system)));
        for (name, system) in gates {
            let whole = group(name).expect("a group");
            let compiling = compiling_half(name, system);
            let [front_end, runtime] =
                Half::ALL.map(|half| halved(whole.clone(), name, half, compiling));
            if system == std::env::consts::OS {
                assert_eq!(
                    [Some(front_end.clone()), Some(runtime.clone())],
                    Half::ALL.map(|half| group(&format!("{name}-{}", half.name())))
                );
            }
            // Beside the front end's tests on Linux nothing compiles, and
            // elsewhere everything that does.
            let compiled = if name == "commit-platform" && system != "linux" {
                &front_end
            } else {
                &runtime
            };
            for label in ["lint", "release type check", "doctests"] {
                assert!(
                    compiled
                        .iter()
                        .any(|part| matches!(part, Part::Steps(steps) if steps[0].label == label)),
                    "{name} on {system}: {label}"
                );
            }
            assert_eq!((front_end.len(), runtime.len()), (whole.len(), whole.len()));
            for ((part, front_end), runtime) in whole.iter().zip(&front_end).zip(&runtime) {
                assert_eq!(part_labels(front_end), part_labels(part));
                assert_eq!(part_labels(runtime), part_labels(part));
                match part {
                    Part::ShippedCode | Part::LeftOut(..) => {
                        assert_eq!((front_end, runtime), (part, part));
                    }
                    Part::RecordedSuite(None) => {
                        assert_eq!(*front_end, Part::RecordedSuite(Some(Half::FrontEnd)));
                        assert_eq!(*runtime, Part::RecordedSuite(Some(Half::Runtime)));
                    }
                    Part::PlatformSuite(None) => {
                        assert_eq!(*front_end, Part::PlatformSuite(Some(Half::FrontEnd)));
                        assert_eq!(*runtime, Part::PlatformSuite(Some(Half::Runtime)));
                    }
                    part => {
                        let is_left_out = |half: &Part| matches!(half, Part::LeftOut(..));
                        assert!(
                            (front_end == part && is_left_out(runtime))
                                || (runtime == part && is_left_out(front_end)),
                            "{part:?}: {front_end:?}, {runtime:?}"
                        );
                    }
                }
            }
            for label in ["corpus parse", "plugin"] {
                assert!(
                    runtime.iter().any(
                        |part| matches!(part, Part::LeftOut(left_out, _) if left_out == label)
                    ),
                    "{label}"
                );
            }
        }
        assert_eq!(
            Half::FrontEnd.tests(),
            "package(ns-analyzer) | package(ns-syntax) | binary(converted_goldens)"
        );
        assert_eq!(
            Half::Runtime.tests(),
            format!("not ({})", Half::FrontEnd.tests())
        );
        assert!(
            group("commit-front-end").is_none(),
            "no half of the local group"
        );
    }

    /// The release checks' halves are the group: the suite's a package and all
    /// but that package, the lints in one of them.
    #[test]
    fn the_halves_of_the_release_checks_are_the_whole_and_share_nothing() {
        let steps_of = |name: &str| -> Vec<Step> {
            group(name)
                .expect("a group")
                .into_iter()
                .flat_map(|part| match part {
                    Part::Steps(steps) => steps,
                    Part::LeftOut(..) => Vec::new(),
                    other => panic!("{other:?}"),
                })
                .collect()
        };
        let labels = labels_of(&group("release-checks").expect("a group"));
        for half in ["release-checks-syntax", "release-checks-rest"] {
            assert_eq!(labels_of(&group(half).expect("a group")), labels, "{half}");
        }
        let whole = steps_of("release-checks");
        let syntax = steps_of("release-checks-syntax");
        let rest = steps_of("release-checks-rest");
        assert_eq!(syntax.len(), 1);
        assert_eq!(rest[1..], whole[1..]);
        // The suites are the whole's but for the tests they select.
        let selecting = |suite: &Step, selection: &[&str]| {
            let mut step = suite.clone();
            let start = step
                .arguments
                .windows(selection.len())
                .position(|window| window == selection)
                .unwrap_or_else(|| panic!("{selection:?} in {:?}", suite.arguments));
            step.arguments
                .splice(start..start + selection.len(), ["--workspace".to_string()]);
            step
        };
        assert_eq!(selecting(&syntax[0], &["--package", "ns-syntax"]), whole[0]);
        assert_eq!(
            selecting(&rest[0], &["--workspace", "-E", "not package(ns-syntax)"]),
            whole[0]
        );
    }

    /// Every platform's commit gate runs in both its halves, from its own
    /// archive and whatever became of that one, so that a build that failed or
    /// was skipped leaves a failed gate and never a skipped one, which GitHub
    /// counts as passed. The release checks are two jobs too.
    #[test]
    fn the_test_workflow_runs_every_gate_from_its_platforms_archive() {
        let tests = workflow("tests.yml");
        let platforms = [
            ("linux", "ubuntu-latest", "linux"),
            ("linux-arm", "ubuntu-24.04-arm", "linux"),
            ("windows", "windows-latest", "windows"),
            ("macos", "macos-latest", "macos"),
        ];
        for called in ["archive.yml", "commit-gate.yml"] {
            assert_eq!(
                tests
                    .matches(&format!("    uses: ./.github/workflows/{called}\n"))
                    .count(),
                platforms.len(),
                "{called}"
            );
        }
        let halves = workflow("commit-gate.yml");
        let half = job_of(&halves, "half");
        let names = Half::ALL.map(Half::name).join(", ");
        assert!(half.contains(&format!("        half: [{names}]\n")));
        // The half that compiles, and so reads the cache, is xtask's.
        assert!(half.contains(
            "      COMPILES: ${{ startsWith(inputs.os, 'ubuntu') == (matrix.half == 'runtime') }}\n"
        ));
        for (name, runner, system) in platforms {
            let gate = if runner == "ubuntu-latest" {
                "commit-full"
            } else {
                "commit-platform"
            };
            let compiling = if runner.starts_with("ubuntu") {
                Half::Runtime
            } else {
                Half::FrontEnd
            };
            assert_eq!(compiling_half(gate, system), compiling, "{runner}");

            let asked_for = format!("contains(fromJSON('[\"all\", \"{runner}\"]'), inputs.os)");
            let (built, tested) = if name == "macos" {
                let by_hand = format!("github.event_name == 'workflow_dispatch' && {asked_for}");
                (by_hand.clone(), by_hand)
            } else {
                let always = format!("github.event_name != 'workflow_dispatch' || {asked_for}");
                (always.clone(), format!("({always})"))
            };
            let archive = job_of(&tests, &format!("archive-{name}"));
            let gate = job_of(&tests, &format!("commit-gate-{name}"));
            for (job, line) in [
                (archive, format!("if: ${{{{ {built} }}}}")),
                (archive, format!("  os: {runner}")),
                (gate, format!("needs: archive-{name}")),
                (gate, format!("if: ${{{{ !cancelled() && {tested} }}}}")),
                (gate, format!("  os: {runner}")),
                (
                    gate,
                    format!("  built: ${{{{ needs.archive-{name}.result }}}}"),
                ),
            ] {
                assert!(job.contains(&format!("    {line}\n")), "{name}: {line}");
            }
        }

        // Without an archive the first step fails, and every step of the gate
        // waits for the archive.
        let steps = steps_of(half);
        assert_eq!(
            value_of(steps[0], "if: "),
            Some("${{ inputs.built != 'success' }}")
        );
        assert!(steps[0].contains("\n          exit 1\n"), "{}", steps[0]);
        for step in &steps {
            if value_of(step, "run: ").is_some_and(|run| run.contains("xtask gates ")) {
                assert_eq!(
                    value_of(step, "if: "),
                    Some("${{ !cancelled() && steps.archive.outcome == 'success' }}"),
                    "{step}"
                );
            }
        }

        // What runs from Linux x64's archive beside the gate waits for it.
        for name in ["stress", "from-archive"] {
            let job = job_of(&tests, name);
            for line in [
                "needs: [changes, archive-linux]",
                "if: ${{ needs.changes.outputs.runtime == 'true' }}",
                "runs-on: ubuntu-latest",
            ] {
                assert!(job.contains(&format!("    {line}\n")), "{name}: {line}");
            }
        }
        assert_eq!(
            tests
                .matches("uses: ./.github/actions/from-archive\n")
                .count(),
            2
        );

        let groups: Vec<&str> = tests
            .lines()
            .filter_map(|line| line.trim().strip_prefix("- group: release-checks"))
            .collect();
        assert_eq!(groups, ["-syntax", "-rest"]);
    }

    /// One job a build saves the cache every other one reads, for `master`
    /// alone: the archive's for the debug build, and of the release checks'
    /// halves the one that builds the whole workspace.
    #[test]
    fn one_job_saves_each_cache() {
        let tests = workflow("tests.yml");
        assert_eq!(
            tests
                .matches("      save: ${{ github.ref == 'refs/heads/master' }}\n")
                .count(),
            4
        );
        assert!(tests.contains(
            "          save-if: ${{ github.ref == 'refs/heads/master' && matrix.group != \
             'release-checks-syntax' }}\n"
        ));
        assert!(workflow("archive.yml").contains("          save-if: ${{ inputs.save }}\n"));
        for name in [
            "tests.yml",
            "archive.yml",
            "commit-gate.yml",
            "stress.yml",
            "lean.yml",
        ] {
            let text = workflow(name);
            let saving: Vec<&str> = text
                .split("- uses: Swatinem/rust-cache@v2\n")
                .skip(1)
                .filter(|step| {
                    step.lines()
                        .find_map(|line| line.trim().strip_prefix("shared-key: "))
                        == Some("debug-build")
                })
                .filter_map(|step| {
                    step.lines()
                        .find_map(|line| line.trim().strip_prefix("save-if: "))
                })
                .filter(|condition| *condition != "false")
                .collect();
            let expected: &[&str] = if name == "archive.yml" {
                &["${{ inputs.save }}"]
            } else {
                &[]
            };
            assert_eq!(saving, expected, "{name}");
        }
    }

    /// Every job of the test and stress workflows that can run on Windows
    /// quiets the runner before anything else, by the same step, which a job
    /// passes whatever becomes of it.
    #[test]
    fn every_windows_job_quiets_its_runner_first() {
        let named = "- name: Quiet the Windows runner\n";
        let mut quieting = Vec::new();
        for (name, job) in [
            ("archive.yml", "archive"),
            ("commit-gate.yml", "half"),
            ("stress.yml", "stress-windows"),
            ("generated.yml", "generated"),
        ] {
            let text = workflow(name);
            assert_eq!(text.matches(named).count(), 1, "{name}");
            let steps = steps_of(job_of(&text, job));
            let index = steps
                .iter()
                .position(|step| step.contains(named))
                .unwrap_or_else(|| panic!("{name}: the job {job} does not"));
            assert!(
                steps[index + 1].contains("uses: actions/checkout@"),
                "{name}"
            );
            for line in ["continue-on-error: true", "timeout-minutes: 2"] {
                assert!(
                    steps[index].contains(&format!("\n        {line}\n")),
                    "{name}: {line}"
                );
            }
            quieting.push(steps[index].trim_end().to_string());
        }
        quieting.dedup();
        assert_eq!(quieting.len(), 1, "{quieting:#?}");
    }

    /// What in a workflow or an action passes over its failure: the name of each
    /// step that sets `continue-on-error`, and the line itself where a job sets
    /// it or the step has no name.
    fn passing_over_failure(text: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().collect();
        lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                line.contains("continue-on-error") && !line.trim_start().starts_with('#')
            })
            .map(|(index, line)| {
                // A step's own keys stand at this depth and no job's do.
                let of_a_step = line.starts_with("        continue-on-error:");
                lines[..index]
                    .iter()
                    .rev()
                    .find_map(|above| above.strip_prefix("      - "))
                    .and_then(|first| first.strip_prefix("name: "))
                    .filter(|_| of_a_step)
                    .unwrap_or(line)
                    .to_string()
            })
            .collect()
    }

    /// No check passes over its failure, which would leave it green: only what
    /// checks nothing may: the Windows runner's quieting, the lint's
    /// dependencies compiled for the cache, which the gate's own lint judges,
    /// and the benchmarks' history, whose failure leaves the scores standing.
    #[test]
    fn only_steps_that_check_nothing_pass_over_a_failure() {
        let quieting = "Quiet the Windows runner";
        let github = repository_root().join(".github");
        let mut directories = vec![github.join("workflows"), github.join("actions")];
        let mut read = 0;
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(&directory).expect("a directory of .github") {
                let path = entry.expect("an entry of the directory").path();
                if path.is_dir() {
                    directories.push(path);
                    continue;
                }
                let name = path
                    .file_name()
                    .expect("a file's name")
                    .to_string_lossy()
                    .into_owned();
                if !name.ends_with(".yml") && !name.ends_with(".yaml") {
                    continue;
                }
                read += 1;
                let allowed: &[&str] = match name.as_str() {
                    "archive.yml" => &[quieting, "The lint's dependencies for the cache"],
                    "commit-gate.yml" | "generated.yml" | "stress.yml" => &[quieting],
                    "benchmarks.yml" => &["Keep the whole history"],
                    _ => &[],
                };
                let text = crate::checkout::text(path);
                assert_eq!(passing_over_failure(&text), allowed, "{name}");
            }
        }
        assert!(read >= 8, "{read} files read");

        // The key where it would hide a failure is seen: on the suite, on the
        // check that there is an archive, and on the whole job.
        let gate = workflow("commit-gate.yml");
        for (place, key, found) in [
            (
                "      - name: Suite\n",
                "        continue-on-error: true\n",
                "Suite",
            ),
            (
                "      - name: The archive was built\n",
                "        continue-on-error: true\n",
                "The archive was built",
            ),
            (
                "    runs-on: ${{ inputs.os }}\n",
                "    continue-on-error: true\n",
                "    continue-on-error: true",
            ),
        ] {
            assert_eq!(gate.matches(place).count(), 1, "{place}");
            let changed = gate.replace(place, &format!("{place}{key}"));
            let mut findings = passing_over_failure(&changed);
            findings.retain(|finding| finding != quieting);
            assert_eq!(findings, [found]);
        }
    }

    /// A half runs from an archive whole, the shipped code before what compiles
    /// alone, and a step of it alone as in the half.
    #[test]
    fn a_half_runs_from_an_archive() {
        let root = Path::new("checkout");
        let file = Path::new("suite.tar.zst");
        for name in HALVED {
            for half in Half::ALL {
                let parts = group(&format!("{name}-{}", half.name())).expect("a half");
                let whole = from_archive(parts.clone(), file, root).expect("a half's steps");
                assert_eq!(whole[0], Part::ExtractArchive(file.to_path_buf()));
                let compiles = labels_of(&parts).contains(&"lint".to_string())
                    && !parts
                        .iter()
                        .any(|part| matches!(part, Part::LeftOut(label, _) if label == "lint"));
                assert_eq!(whole.contains(&Part::ShippedCode), compiles);
                for label in labels_of(&parts) {
                    let step = only(parts.clone(), &label).expect("a step");
                    let step = from_archive(step, file, root).expect("a step from the archive");
                    let asks = compiles
                        && ["lint", "release type check", "doctests"].contains(&label.as_str());
                    assert_eq!(step.contains(&Part::ShippedCode), asks, "{label}");
                }
            }
        }
    }

    /// What the expressions of one job of a workflow's matrix name, by name:
    /// `matrix.half`, `env.GATE`.
    type JobValues = std::collections::BTreeMap<String, String>;

    fn job_values(values: &[(&str, &str)]) -> JobValues {
        values
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    /// The text of the job `name` in the workflow `text`.
    fn job_of<'text>(text: &'text str, name: &str) -> &'text str {
        let (_, rest) = text
            .split_once(&format!("\n  {name}:\n"))
            .unwrap_or_else(|| panic!("no job {name}"));
        let end = rest
            .match_indices("\n  ")
            .map(|(index, _)| index)
            .find(|index| rest[index + 3..].starts_with(|next: char| next.is_ascii_lowercase()))
            .unwrap_or(rest.len());
        &rest[..end]
    }

    /// The jobs `job`'s matrix lists under `include:`, each by its values.
    fn included(job: &str) -> Vec<JobValues> {
        let mut jobs: Vec<JobValues> = Vec::new();
        for line in job
            .lines()
            .skip_while(|line| line.trim() != "include:")
            .skip(1)
            .take_while(|line| line.starts_with("          "))
        {
            let mut entry = line.trim();
            if let Some(first) = entry.strip_prefix("- ") {
                jobs.push(JobValues::new());
                entry = first;
            }
            let (name, value) = entry.split_once(": ").expect("a value of the matrix");
            jobs.last_mut()
                .expect("an entry of the matrix")
                .insert(format!("matrix.{name}"), value.to_string());
        }
        assert!(!jobs.is_empty(), "no matrix that lists its jobs");
        jobs
    }

    /// The steps of `job`, each by its text.
    fn steps_of(job: &str) -> Vec<&str> {
        let starts: Vec<usize> = job
            .match_indices("\n      - ")
            .map(|(index, _)| index + 1)
            .chain([job.len()])
            .collect();
        starts
            .windows(2)
            .map(|bounds| &job[bounds[0]..bounds[1]])
            .collect()
    }

    /// What `step` says at `key`, `run: ` for one.
    fn value_of<'text>(step: &'text str, key: &str) -> Option<&'text str> {
        step.lines()
            .find_map(|line| line.trim_start_matches([' ', '-']).strip_prefix(key))
    }

    /// Whether `step` runs in a job with `values`, once every step of `before`,
    /// those before it, that runs there passed.
    fn step_runs(step: &str, before: &[&str], values: &JobValues) -> bool {
        value_of(step, "if: ").is_none_or(|condition| {
            let condition = condition
                .strip_prefix("${{ ")
                .and_then(|condition| condition.strip_suffix(" }}"))
                .unwrap_or_else(|| panic!("`{condition}` is no expression"));
            condition_holds(condition, before, values)
        })
    }

    /// Whether a step's `condition` holds in a job with `values`, once every
    /// step of `before`, those before it, that runs there passed. It is read as
    /// what may stand there: that the run goes on, that an earlier step of the
    /// job passed, which one that the job skips did not, and that a value of the
    /// job is, or is not, a text. Anything else is refused, so that no condition
    /// passes unread, a text that holds a quote among them, which would be two
    /// texts and what stands between them.
    fn condition_holds(condition: &str, before: &[&str], values: &JobValues) -> bool {
        condition.split(" && ").all(|term| {
            if term == "!cancelled()" {
                return true;
            }
            if let Some(id) = term
                .strip_prefix("steps.")
                .and_then(|rest| rest.strip_suffix(".outcome == 'success'"))
            {
                let named = before
                    .iter()
                    .position(|step| value_of(step, "id: ") == Some(id))
                    .unwrap_or_else(|| panic!("`{condition}`: no step before it has the id {id}"));
                return step_runs(before[named], &before[..named], values);
            }
            let compared =
                [(" == ", true), (" != ", false)]
                    .into_iter()
                    .find_map(|(sign, is_equal)| {
                        let (name, text) = term.split_once(sign)?;
                        let text = text.strip_prefix('\'')?.strip_suffix('\'')?;
                        if text.contains('\'') {
                            return None;
                        }
                        Some((values.get(name)? == text) == is_equal)
                    });
            compared.unwrap_or_else(|| panic!("`{condition}`: `{term}` is not known here"))
        })
    }

    /// The gate steps that `job` runs with `values`, each as its group and its
    /// label.
    fn gate_steps(job: &str, values: &JobValues) -> Vec<(String, String)> {
        let mut run = Vec::new();
        let mut calls = 0;
        let steps = steps_of(job);
        for (index, step) in steps.iter().enumerate() {
            let Some((_, call)) =
                value_of(step, "run: ").and_then(|run| run.split_once("xtask gates "))
            else {
                continue;
            };
            calls += 1;
            if !step_runs(step, &steps[..index], values) {
                continue;
            }
            let call = values.iter().fold(call.to_string(), |call, (name, value)| {
                call.replace(&format!("${{{{ {name} }}}}"), value)
            });
            let (group, label) = call.split_once(" --only ").expect("one step of a group");
            let group = group.split(' ').next().expect("a group");
            run.push((group.to_string(), label.trim_matches('"').to_string()));
        }
        let written = job
            .lines()
            .filter(|line| !line.trim_start().starts_with('#') && line.contains("xtask gates "))
            .count();
        assert_eq!(calls, written, "a call the steps above do not show");
        run
    }

    /// Each job of the test workflow runs every step of its group, once: the
    /// steps' conditions are held to the groups themselves, so that one that no
    /// job meets, which would leave its check out of a green run, fails here.
    /// Which half does a step's work is the group's to say, and the other half's
    /// job runs it too, where it says that it is left out.
    #[test]
    fn every_job_of_the_test_workflow_runs_each_step_of_its_group() {
        let halves = workflow("commit-gate.yml");
        let workflow = workflow("tests.yml");
        let runs_its_group = |job: &str, values: &JobValues, name: &str| {
            let mut expected = labels_of(&group(name).unwrap_or_else(|| panic!("no group {name}")));
            let run: Vec<String> = gate_steps(job, values)
                .into_iter()
                .map(|(group, label)| {
                    assert_eq!(group, name, "{label}");
                    label
                })
                .collect();
            // Every call writes the shipped code first, so that a job may do it
            // in a step of its own.
            let shipped_code = "shipped code".to_string();
            if run.contains(&shipped_code) && !expected.contains(&shipped_code) {
                expected.insert(0, shipped_code);
            }
            assert_eq!(run, expected, "{name}");
        };

        // From the archive, whose build wrote the shipped code; the suite goes
        // before what compiles.
        let commit_gate = job_of(&halves, "half");
        for whole in HALVED {
            for half in Half::ALL.map(Half::name) {
                let gate = format!("{whole}-{half}");
                let values = job_values(&[("matrix.half", half), ("env.GATE", &gate)]);
                let mut expected: Vec<(String, String)> = labels_of(&group(&gate).expect("a half"))
                    .into_iter()
                    .filter(|label| label != "shipped code")
                    .map(|label| (gate.clone(), label))
                    .collect();
                let mut run = gate_steps(commit_gate, &values);
                expected.sort();
                run.sort();
                assert_eq!(run, expected, "{gate}");
            }
        }

        for name in ["own-build", "from-archive"] {
            let job = job_of(&workflow, name);
            for values in included(job) {
                runs_its_group(job, &values, &values["matrix.group"]);
            }
        }
        let verification = job_of(&workflow, "plugin-verification");
        runs_its_group(verification, &JobValues::new(), "plugin-verification");

        // The stress group is divided among its runs' jobs.
        let stress = job_of(&workflow, "stress");
        let mut run: Vec<String> = Suite::all()
            .iter()
            .flat_map(|suite| gate_steps(stress, &job_values(&[("matrix.run", &suite.name())])))
            .map(|(group, label)| {
                assert_eq!(group, "stress", "{label}");
                label
            })
            .collect();
        let mut expected = labels_of(&group("stress").expect("a group"));
        expected.retain(|label| label != "stress suites");
        run.sort();
        expected.sort();
        assert_eq!(run, expected);
    }

    /// The commit group runs the suite with the reach record checked, in
    /// the place of the plain suite.
    #[test]
    fn the_commit_group_checks_the_reach_record() {
        let labels = labels_of(&group("commit").expect("a group")).join(",");
        assert!(
            labels.contains("lint,release type check,suite,doctests"),
            "{labels}"
        );
    }

    /// Every commit builds the specification's book, so that a broken rule,
    /// reference or link fails at once (`docs/design/specification.md`,
    /// decision 6).
    /// The gates run in `target/debug/xtask`, which a `cargo run -p xtask`
    /// step would have to rebuild while it runs -- on Windows a locked file
    /// -- so the book is built in this process, and the one step that runs
    /// xtask again does so in a target directory of its own.
    #[test]
    fn no_step_rebuilds_the_running_xtask() {
        let parts = group("commit-full").expect("a group");
        assert!(
            parts.contains(&Part::Spec),
            "the book is built in this process"
        );
        for part in parts {
            if let Part::Steps(steps) = part {
                for step in steps {
                    let runs_xtask = step.arguments.iter().any(|argument| argument == "xtask");
                    let elsewhere = step
                        .arguments
                        .iter()
                        .any(|argument| argument == "--target-dir");
                    assert!(
                        !runs_xtask || elsewhere,
                        "{} rebuilds the running xtask",
                        step.label
                    );
                }
            }
        }
    }

    #[test]
    fn the_commit_group_builds_the_specification() {
        let labels = labels_of(&group("commit").expect("a group")).join(",");
        assert!(
            labels.contains("doctests,guard lint,guard tests,spec book,issues,corpus parse"),
            "{labels}"
        );
    }

    /// The release checks' suite runs with the variable under which a
    /// build without debug assertions replays every allocation and panics
    /// at an optimizing compile's internal failure, named as the runtime
    /// names it, so that no such refusal of a copy passes unseen.
    #[test]
    fn the_release_checks_panic_at_an_internal_failure() {
        let parts = group("release-checks").expect("a group");
        let Part::Steps(steps) = &parts[0] else {
            panic!("the release checks are steps");
        };
        assert_eq!(
            steps[0].environment,
            [(INTERNAL_FAILURES_PANIC.to_string(), "1".to_string())]
        );
        let runtime = crate::checkout::text(
            repository_root().join("crates/ns-runtime/src/jit/optimizing/internal_failures.rs"),
        );
        assert!(
            runtime.contains(&format!(
                "PANIC_VARIABLE: &str = \"{INTERNAL_FAILURES_PANIC}\";"
            )),
            "the runtime reads the variable the release checks set"
        );
        assert!(
            runtime.contains("cfg!(debug_assertions) || panics()"),
            "a build without debug assertions replays its allocations under the variable"
        );
    }
}
