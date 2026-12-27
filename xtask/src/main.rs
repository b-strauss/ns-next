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
mod spec;
mod syntax_differential;
mod unreached;

use commit_choice::{Choice, GatePart};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const USAGE: &str = "\
usage: cargo xtask gates <group>... [--archive <file>] [--only <step>]
       cargo xtask archive <file>
       cargo xtask shipped-code [--check]
       cargo xtask codegen [<tree>]
       cargo xtask unreached-tests
       cargo xtask nextest-config
       cargo xtask mcp
       cargo xtask spec
       cargo xtask issues [--check]
       cargo xtask references
       cargo xtask grammar-blocks

groups (CLAUDE.md, \"The gates\", says when each runs):
  commit               fmt, clippy, a check without debug assertions (profile release-checks), the suite with the reach record checked against the list of unreached tests, the doctests, the specification's book, the issue files and their index, and, of ns-analyzer's and ns-syntax's tests, the converted goldens, parse-corpus and the plugin's check, what the files changed against HEAD can break; the costly runtime tests are left out, and each part left out is named
  commit-full          the commit group with nothing left out, as the CI runs it
  analyzer             the hints' behaviour oracle and the incremental entry's shapes (profile hints)
  images               every golden through build then load (profile images)
  caches               every golden with a two-entry global cache (profile caches)
  memory               ns-memory's clippy for Linux, macOS and Windows on ARM
  benchmarks           the benchmark programs verified at full size (profile benchmarks-verify)
  stress               the suite under the eighteen stress modes and without the JIT, the unreached tests left out, then run-corpus plain and under each mode, then the JIT's and the optimizer's goldens under COMPACT_CODE and DISCARD_OPTIMIZED together
  stress-optimized     the stress group with each suite's tests under the optimized lowering only, as a pull request's CI runs it
  release-checks       the suite without debug assertions (cargo and nextest profile release-checks, the editor's full work sweep included), ns-runtime's clippy for aarch64-pc-windows-msvc, a target without a JIT, and for aarch64-apple-darwin, Apple's JIT
  codegen              the hot path's machine code against its budgets (cargo asm, release)
  lean                 the formal model: its proofs built (lake build), each module's peak memory held to 3 GB as it builds, then every constant held to the standard axioms and its own compiled code, every module to the root's imports (lake exe check-axioms), then the book's grammar and lexical blocks held to the model's, then the compiled lexer and parser over long inputs, the lexer against ns-syntax's over every source, the parser and the abstract syntax against ns-syntax's over every source and the syntax fixtures, the editor's recovery held to its two properties, the lexer over generated texts and the parser over generated programs, which the plugin's lexer comparison reads too
  lean-sources         the lean group without the long and the generated inputs, for a change to nothing but the sources the differential runs compare or the book's two chapters
  plugin-verification  the plugin against several IDEs (verifyPlugin buildPlugin)
  linux                in Docker: clippy, the platform-dependent tests, the doctests and the Newspeak benchmark programs for x86_64-unknown-linux-gnu
  aarch64              in Docker: clippy for aarch64-unknown-linux-gnu, and the platform-dependent tests under the image's qemu-aarch64
  end-of-batch         images, caches, benchmarks, release-checks, codegen and stress, by hand: the CI runs them on a pull request that changes the runtime; linux and aarch64 run on demand";

/// The stress switches the runtime reads in a debug build
/// (`docs/design/README.md`, "Gates").
const STRESS_MODES: [&str; 18] = [
    "MOVE_OBJECTS",
    "CLEAR_CACHES",
    "COLLECT_HEAP",
    "COLLECT_NURSERY",
    "WIDEN_INSTRUCTIONS",
    "SUSPEND_FRAMES",
    "COMPILE_EARLY",
    "EXIT_LOOPS",
    "COMPACT_CODE",
    "OPTIMIZE_EARLY",
    "FORCE_DEOPTS",
    "DISCARD_OPTIMIZED",
    "PAUSE_DEBUGGER",
    "PATCH_STATEMENTS",
    "STEP_DEBUGGER",
    "VERIFY_CACHES",
    "REENTER_LOOPS",
    "LEAVE_CALLERS",
];

/// The suite run beside the stress modes with the JIT off: every other
/// run compiles bodies where the JIT is built, so without this one no
/// gate would run the interpreter alone. Its log's name and its variable.
const WITHOUT_JIT: (&str, &str) = ("NO_JIT", "NS_NEXT_NO_JIT");

/// The stress group's runs of the suite: each log's name, `stress-<name>.log`,
/// and the variable it sets to `1`.
fn stress_suite_runs() -> Vec<(String, String)> {
    let mut runs: Vec<(String, String)> = STRESS_MODES
        .iter()
        .map(|mode| (mode.to_string(), format!("NS_NEXT_STRESS_{mode}")))
        .collect();
    runs.push((WITHOUT_JIT.0.to_string(), WITHOUT_JIT.1.to_string()));
    runs
}

/// The stress runs that can also run in parts, each with the number of its
/// parts: the nightly workflow runs each part as a job of its own, since
/// COLLECT_HEAP whole outgrew a job's time limit.
const STRESS_RUNS_IN_PARTS: &[(&str, u32)] = &[("COLLECT_HEAP", 2)];

/// Two stress modes switched on together over the goldens of some
/// directories: what one mode does to the state the other leaves shows
/// under neither alone. The whole suite under each mode alone is
/// `STRESS_MODES`'.
#[derive(Debug, PartialEq, Eq)]
struct StressPair {
    modes: [&'static str; 2],
    /// The goldens' directories, below `goldens/`.
    goldens: &'static [&'static str],
}

/// The pairs the stress group runs, each a step of its own
/// (`StressPair::label`) and a job of its own in the CI, which the
/// workflows' `pair:` lists name.
const STRESS_PAIRS: &[StressPair] = &[
    // A compaction moves the code of frames whose copies the same
    // safepoint gives up: it left a stale code address that failed 16 of
    // these goldens and none under either mode alone (2026-12-27).
    StressPair {
        modes: ["COMPACT_CODE", "DISCARD_OPTIMIZED"],
        goldens: &["runtime/jit", "runtime/optimizer"],
    },
];

impl StressPair {
    /// The pair as the table of detectors and the workflows name it.
    fn name(&self) -> String {
        self.modes.join(" and ")
    }

    /// The step's label, which `--only` takes.
    fn label(&self) -> String {
        format!("goldens under {}", self.name())
    }

    /// The names of the tests the pair runs begin with, each of which must
    /// match a golden: one for each of its directories and `lowerings`.
    fn test_prefixes(&self, lowerings: Lowerings) -> Vec<String> {
        let halves: &[&str] = match lowerings {
            Lowerings::Both => &["optimized", "reference"],
            Lowerings::OptimizedOnly => &["optimized"],
        };
        halves
            .iter()
            .flat_map(|half| {
                self.goldens
                    .iter()
                    .map(move |directory| format!("golden::{half}::{directory}/"))
            })
            .collect()
    }

    /// The nextest options that select the pair's tests: the goldens held
    /// to their recorded outcomes, and none of the harness's other runs of
    /// them, which set switches of their own.
    fn selection(&self, lowerings: Lowerings) -> Vec<String> {
        let tests: Vec<String> = self
            .test_prefixes(lowerings)
            .iter()
            .map(|prefix| format!("test(/^{}/)", prefix.replace('/', r"\/")))
            .collect();
        [
            "-p",
            "ns-cli",
            "-E",
            &format!("binary(run_goldens) and ({})", tests.join(" | ")),
        ]
        .iter()
        .map(|argument| argument.to_string())
        .collect()
    }

    /// The run: every golden past a failure, on `threads` threads, both
    /// modes on.
    fn step(&self, lowerings: Lowerings, threads: usize) -> Step {
        let mut arguments = vec!["nextest".to_string(), "run".to_string()];
        arguments.extend(self.selection(lowerings));
        arguments.extend([
            "--test-threads".to_string(),
            threads.to_string(),
            "--no-fail-fast".to_string(),
        ]);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        self.modes
            .iter()
            .fold(Step::cargo(&self.label(), &arguments), |step, mode| {
                step.with_environment(&format!("NS_NEXT_STRESS_{mode}"), "1")
            })
    }

    /// The step that lists the tests `step` runs.
    fn listing(&self, lowerings: Lowerings) -> Step {
        let mut arguments = vec!["nextest".to_string(), "list".to_string()];
        arguments.extend(self.selection(lowerings));
        // The names are parsed: no colour, whatever CARGO_TERM_COLOR asks.
        for argument in ["--message-format", "oneline", "--color", "never"] {
            arguments.push(argument.to_string());
        }
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        Step::cargo(&self.label(), &arguments)
    }

    /// Refuses a run whose `listed` tests, a line each as nextest lists
    /// them, leave out a directory or a lowering: nextest fails a run of no
    /// test, but a directory renamed would leave the others' running.
    fn check_listed(&self, lowerings: Lowerings, listed: &str) -> Result<(), String> {
        let names: Vec<&str> = listed
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(_, name)| name)
            .collect();
        let missing: Vec<String> = self
            .test_prefixes(lowerings)
            .into_iter()
            .filter(|prefix| !names.iter().any(|name| name.starts_with(prefix)))
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{}: no golden's test begins with {}",
                self.label(),
                missing.join(", ")
            ))
        }
    }
}

/// What the table of detectors has a `stress` row for: each mode the
/// group runs alone, then each pair.
fn stress_detectors() -> Vec<String> {
    STRESS_MODES
        .iter()
        .map(|mode| mode.to_string())
        .chain(STRESS_PAIRS.iter().map(StressPair::name))
        .collect()
}

/// The names the stress run `mode` runs under: whole, then, for a run in
/// parts, each part as `<mode> <part>/<parts>`. A part's name, which a
/// narrowed group holds, runs under itself alone.
fn stress_run_and_parts(mode: &str) -> Vec<String> {
    let mut names = vec![mode.to_string()];
    for (_, parts) in STRESS_RUNS_IN_PARTS.iter().filter(|(run, _)| *run == mode) {
        names.extend((1..=*parts).map(|part| format!("{mode} {part}/{parts}")));
    }
    names
}

/// The mode a stress run's `name` runs, and which part of its suite,
/// `<part>/<parts>`, where it does not run it whole.
fn mode_and_part(name: &str) -> (&str, Option<&str>) {
    name.split_once(' ')
        .map_or((name, None), |(mode, part)| (mode, Some(part)))
}

/// The stress runs `names` names, in their order, each with the variable it
/// sets: a part of a run that of its mode.
fn stress_runs_named(names: &[String]) -> Vec<(String, String)> {
    let runs = stress_suite_runs();
    names
        .iter()
        .filter_map(|name| {
            let (mode, _) = mode_and_part(name);
            runs.iter()
                .find(|(run, _)| run == mode)
                .map(|(_, variable)| (name.clone(), variable.clone()))
        })
        .collect()
}

/// The nextest arguments of the stress group's run `name`, a mode or a part
/// of one, with the generated config at `config`: the profile `stress`
/// without the listed tests that do not reach the runtime, or under
/// WIDEN_INSTRUCTIONS, which changes what the compiler builds, without those of
/// them that compile nothing (`unreached.rs`). `ns-cli`'s `debug_metadata` is
/// left out too but under WIDEN_INSTRUCTIONS: it boots an interpreter, so it
/// is not among them, but runs no program -- only the boot every other
/// test runs -- and only WIDEN_INSTRUCTIONS changes what it compiles. Under
/// `Lowerings::OptimizedOnly` the reference-lowered halves are left out too
/// (`REFERENCE_HALVES`). A part takes its share of the tests by nextest's hash
/// of their names, so that the parts divide the suite without a list of which
/// test is whose.
fn stress_suite_arguments(
    name: &str,
    config: &Path,
    threads: usize,
    lowerings: Lowerings,
) -> Vec<String> {
    let (mode, part) = mode_and_part(name);
    let profile = if mode == "WIDEN_INSTRUCTIONS" {
        unreached::WIDEN_INSTRUCTIONS_PROFILE
    } else {
        unreached::STRESS_PROFILE
    };
    let config = config.display().to_string();
    let mut arguments = vec![
        "nextest",
        "run",
        "--workspace",
        "--config-file",
        &config,
        "--profile",
        profile,
    ];
    // One expression: nextest runs the union of several `-E`s.
    let mut left_out = Vec::new();
    if mode != "WIDEN_INSTRUCTIONS" {
        left_out.push("binary(debug_metadata)");
    }
    if lowerings == Lowerings::OptimizedOnly {
        left_out.push(REFERENCE_HALVES);
    }
    let filter = (!left_out.is_empty()).then(|| format!("not ({})", left_out.join(" | ")));
    if let Some(filter) = &filter {
        arguments.extend(["-E", filter]);
    }
    let threads = threads.to_string();
    arguments.extend(["--test-threads", &threads]);
    let partition = part.map(|part| format!("hash:{part}"));
    if let Some(partition) = &partition {
        arguments.extend(["--partition", partition]);
    }
    arguments
        .iter()
        .map(|argument| argument.to_string())
        .collect()
}

/// The variable under which a build without debug assertions panics at
/// an optimizing compile's internal failure rather than refuse the copy
/// (`ns_runtime`'s `jit::optimizing::internal_failures::PANIC_VARIABLE`,
/// whose name a test holds this to).
const INTERNAL_FAILURES_PANIC: &str = "NS_NEXT_INTERNAL_FAILURES_PANIC";

/// How long each stress suite's tests ran, summed, in seconds, in the
/// stress group's run of 2026-11-30 on the development machine's 24 cores
/// (each suite at the threads these weights gave before; `.temp/stress-<MODE>.log`):
/// the weights by which `stress_threads` shares the threads out, but
/// `REENTER_LOOPS`'s, scaled from `OPTIMIZE_EARLY`'s by the two suites' wall
/// times run alone on every thread on 2026-12-05 (31.2 s against 29.9 s), and
/// `LEAVE_CALLERS`'s, scaled so on 2026-12-27 (71.3 s against 64.3 s). Only
/// their ratios matter; a mode missing here weighs as the heaviest.
const STRESS_SUITE_SECONDS: &[(&str, u32)] = &[
    ("MOVE_OBJECTS", 1577),
    ("CLEAR_CACHES", 722),
    ("COLLECT_HEAP", 2969),
    ("COLLECT_NURSERY", 1162),
    ("WIDEN_INSTRUCTIONS", 562),
    ("SUSPEND_FRAMES", 495),
    ("COMPILE_EARLY", 392),
    ("EXIT_LOOPS", 366),
    ("COMPACT_CODE", 1140),
    ("OPTIMIZE_EARLY", 401),
    ("FORCE_DEOPTS", 404),
    ("DISCARD_OPTIMIZED", 532),
    ("PAUSE_DEBUGGER", 1117),
    ("PATCH_STATEMENTS", 555),
    ("STEP_DEBUGGER", 1144),
    ("VERIFY_CACHES", 403),
    ("REENTER_LOOPS", 418),
    ("LEAVE_CALLERS", 445),
    ("NO_JIT", 380),
];

/// The test threads each of the stress group's suites `modes` takes, in
/// their order, out of a budget of the machine's `threads` rounded up to
/// a multiple of the suites. The suites run at once: at the profile's 18
/// threads apiece the nineteen suites would put 342 test processes on 24
/// cores, and at 288 a test that waits on a process it started -- a debug
/// agent's connection, a language server's answer -- stalled past its
/// wall-clock bound. An even share left the short suites' cores idle while the long
/// ones ran on, so each suite starts with one thread and every further
/// thread goes to the suite whose measured length per thread is the
/// longest (`STRESS_SUITE_SECONDS`).
fn stress_threads(modes: &[&str], threads: usize) -> Vec<usize> {
    let suites = modes.len().max(1);
    let budget = threads.max(1).div_ceil(suites) * suites;
    let heaviest = STRESS_SUITE_SECONDS
        .iter()
        .map(|(_, seconds)| *seconds)
        .max()
        .unwrap_or(1);
    let weights: Vec<u64> = modes
        .iter()
        .map(|mode| {
            let seconds = STRESS_SUITE_SECONDS
                .iter()
                .find(|(name, _)| name == mode)
                .map_or(heaviest, |(_, seconds)| *seconds);
            u64::from(seconds)
        })
        .collect();
    let mut shares = vec![1usize; modes.len()];
    for _ in modes.len()..budget {
        // The suite that would run longest per thread; compared as
        // `weight_a * threads_b > weight_b * threads_a`, without division.
        let Some(longest) = (0..modes.len()).reduce(|best, index| {
            if weights[index] * shares[best] as u64 > weights[best] * shares[index] as u64 {
                index
            } else {
                best
            }
        }) else {
            break;
        };
        shares[longest] += 1;
    }
    shares
}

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
    /// The `ns-next` of the archive a gate runs from (`archive.rs`).
    ArchivedNsNext,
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

/// One part of a group: steps run one after another, or the stress runs of
/// the suite, run at once.
/// Which of a test's two lowerings a stress suite runs: a test written
/// with `for_each_lowering!`, and a golden, runs once under each, its
/// halves named `optimized` and `reference`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lowerings {
    /// Both halves, as the nightly stress run on `master` runs them.
    Both,
    /// The optimized half alone, as a pull request's stress run does: the
    /// reference lowering is the larger share of the long modes' time, and
    /// what it checks under stress the nightly run still checks.
    OptimizedOnly,
}

/// The tests that are a reference-lowered half: `for_each_lowering!`'s
/// `reference`, and a golden's or a metadata check's `reference::<path>`.
/// The reference lowering's own unit tests (`compiler::reference::tests`)
/// are no half, and stay.
const REFERENCE_HALVES: &str = r"test(/::reference$/) | test(/::reference::[a-z_]+\//)";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Steps(Vec<Step>),
    /// The default profile's suite with the reach record on, then the
    /// record checked against the list of unreached tests
    /// (`unreached.rs`).
    RecordedSuite,
    /// The same without the tests the changed files choose to leave out
    /// and the costly ones (`commit_choice.rs`).
    ChosenSuite,
    /// A step that runs where a changed file reaches its part of the gate
    /// (`commit_choice.rs`), or where `--only` names it.
    Chosen(GatePart, Step),
    /// The suite under the stress runs named, each a mode or a part of one,
    /// and without the JIT if `NO_JIT` is among them, at once
    /// (`stress_suite_runs`): each ends in a long tail of a few depth-limit
    /// tests that leaves most cores idle, and the tails overlap. One of them
    /// alone, as `--only stress <mode>` or `stress <mode> <part>/<parts>`
    /// narrows the group to, runs on every thread with its output shown.
    StressSuites(Vec<String>, Lowerings),
    /// The goldens under a pair of stress modes (`STRESS_PAIRS`), once the
    /// listing of its tests shows a golden in each of its directories.
    GoldensUnderPair(&'static StressPair, Lowerings),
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

/// The commit gate's parts: what `commit` and `commit-full` share, around
/// the three in which they differ.
fn commit_gate(suite: Part, corpus_parse: Part, plugin: Part) -> Vec<Part> {
    vec![
        Part::Steps(vec![Step::cargo("format", &["fmt", "--all"])]),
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
        Part::Spec,
        Part::Issues,
        corpus_parse,
        plugin,
    ]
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
    let steps = |steps: Vec<Step>| vec![Part::Steps(steps)];
    Some(match name {
        "commit" => commit_gate(
            Part::ChosenSuite,
            Part::Chosen(GatePart::CorpusParse, corpus_parse_step()),
            Part::Chosen(GatePart::Plugin, plugin_step()),
        ),
        "commit-full" => commit_gate(
            Part::RecordedSuite,
            Part::Steps(vec![corpus_parse_step()]),
            Part::Steps(vec![plugin_step()]),
        ),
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
        "stress" => stress_parts(Lowerings::Both),
        "stress-optimized" => stress_parts(Lowerings::OptimizedOnly),
        // The size tests are `cfg(not(debug_assertions))`, so only a build
        // without debug assertions runs them; the profile skips the release
        // profile's fat LTO, which a test run does not need. Such a build
        // refuses a copy whose optimizing compile fails a check of its own
        // rather than stop, which the variable turns back into the panic a
        // debug build makes, so that every test and every program the suite
        // runs holds the compiles to no such refusal. Beside them,
        // `ns-runtime`'s lint for a target without a JIT, where no
        // `cfg(ns_jit)` code is compiled, and for Apple's JIT, whose code
        // zone no other gate builds.
        "release-checks" => steps(vec![
            Step::cargo(
                "release checks",
                &[
                    "nextest",
                    "run",
                    "--workspace",
                    "--cargo-profile",
                    "release-checks",
                    "--profile",
                    "release-checks",
                ],
            )
            .with_environment(INTERNAL_FAILURES_PANIC, "1"),
            runtime_lint("lint without a JIT", "aarch64-pc-windows-msvc"),
            runtime_lint("lint for Apple's JIT", "aarch64-apple-darwin"),
        ]),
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

/// The stress group's parts: the suites under every mode and without the
/// JIT, their tests under `lowerings`, then run-corpus plain and under
/// each mode, then the goldens under each pair of modes.
fn stress_parts(lowerings: Lowerings) -> Vec<Part> {
    let corpus = |label: &str| {
        Step::cargo(
            label,
            &["run", "-p", "ns-cli", "--", "run-corpus", "corpus/modules"],
        )
    };
    let mut runs = vec![corpus("run-corpus")];
    runs.extend(STRESS_MODES.iter().map(|mode| {
        corpus(&format!("run-corpus under {mode}"))
            .with_environment(&format!("NS_NEXT_STRESS_{mode}"), "1")
    }));
    let modes = stress_suite_runs().into_iter().map(|(mode, _)| mode);
    let mut parts = vec![
        Part::StressSuites(modes.collect(), lowerings),
        Part::Steps(runs),
    ];
    parts.extend(
        STRESS_PAIRS
            .iter()
            .map(|pair| Part::GoldensUnderPair(pair, lowerings)),
    );
    parts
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
    let from_an_archive = archive_file.is_some();
    let mut times = Vec::new();
    let mut choice = None;
    for part in &parts {
        let outcome = match part {
            Part::ShippedCode => run_shipped_code(&root, &mut times),
            Part::Steps(steps) => steps
                .iter()
                .try_for_each(|step| run(step, &root, &mut times)),
            Part::RecordedSuite => run_recorded_suite(&root, None, &mut times),
            Part::ChosenSuite => {
                let choice = chosen(&mut choice, &root);
                run_recorded_suite(&root, Some(choice), &mut times)
            }
            Part::Chosen(gate_part, step) => {
                if chosen(&mut choice, &root).runs(*gate_part) {
                    run(step, &root, &mut times)
                } else {
                    Ok(())
                }
            }
            Part::StressSuites(names, lowerings) => {
                run_stress_suites(&root, names, *lowerings, from_an_archive, &mut times)
            }
            Part::GoldensUnderPair(pair, lowerings) => {
                run_goldens_under_pair(&root, pair, *lowerings, from_an_archive, &mut times)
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

/// The variables a recorded run of the suite clears, so that it measures
/// what a test reaches in the default configuration, the one the list is
/// held to.
const RUNTIME_VARIABLES: [&str; 2] = ["NS_NEXT_STRESS_", "NS_NEXT_NO_JIT"];

/// The default profile's suite run with the reach record on, into
/// `RECORD_DIRECTORY` emptied first; the record it left. With a `filter`,
/// the tests that nextest filterset selects of them.
fn recorded_suite(
    root: &Path,
    label: &str,
    filter: Option<&str>,
    times: &mut Vec<(String, Duration)>,
) -> Result<unreached::Reaches, String> {
    let directory = root.join(unreached::RECORD_DIRECTORY);
    if directory.exists() {
        std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("empty {}: {error}", directory.display()))?;
    }
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("create {}: {error}", directory.display()))?;
    let mut step = Step::cargo(label, &["nextest", "run", "--workspace"]);
    step.arguments
        .extend(filter_arguments(filter).map(str::to_string));
    step.environment.push((
        ns_runtime::reach::VARIABLE.to_string(),
        directory.display().to_string(),
    ));
    println!("\n==> {label}");
    let started = Instant::now();
    let mut command = command_of(&step, root);
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if RUNTIME_VARIABLES
            .iter()
            .any(|variable| name.starts_with(variable))
        {
            command.env_remove(name.as_ref());
        }
    }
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
fn default_tests(root: &Path, filter: Option<&str>) -> Result<Vec<unreached::TestId>, String> {
    let output = Command::new(cargo())
        .args([
            "nextest",
            "list",
            "--workspace",
            "--message-format",
            "oneline",
            // The names are parsed: no colour, whatever CARGO_TERM_COLOR asks.
            "--color",
            "never",
        ])
        .args(filter_arguments(filter))
        .current_dir(root)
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
/// With a `choice`, the tests it leaves in run; which listed or costly test
/// was renamed or removed is told from the names of all of them either way.
fn run_recorded_suite(
    root: &Path,
    choice: Option<&Choice>,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let filter = choice.map(Choice::suite_filter);
    let record = recorded_suite(root, "suite", filter.as_deref(), times)?;
    let tests = default_tests(root, filter.as_deref())?;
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
    // The list is measured on Windows, and another platform builds other
    // tests -- Windows' paths, x64's CPUID -- and names the corpus tests'
    // byte ranges by files whose line ends Windows checks out as CRLF: there
    // a listed test that is not there may never have existed, so only
    // Windows tells it from one renamed or removed.
    let mut dead = Vec::new();
    if cfg!(windows) {
        let every_test = match filter {
            Some(_) => default_tests(root, None)?,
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
        dead = unreached::dead(&listed, &every_test);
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

/// `cargo xtask unreached-tests`: the default profile's suite run with
/// the reach record on, after the shipped code it tests against, and the
/// list of unreached tests written from it, once the sentinel says the
/// record saw the tests that run a program.
fn unreached_tests(root: &Path) -> Result<(), String> {
    let mut times = Vec::new();
    run_shipped_code(root, &mut times)?;
    let record = recorded_suite(root, "the suite, recorded", None, &mut times)?;
    let tests = default_tests(root, None)?;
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
/// `stress <mode>`, a run in parts also each part as
/// `stress <mode> <part>/<parts>`.
fn part_labels(part: &Part) -> Vec<String> {
    match part {
        Part::Steps(steps) => steps.iter().map(|step| step.label.clone()).collect(),
        Part::RecordedSuite | Part::ChosenSuite => vec!["suite".to_string()],
        Part::Chosen(_, step) => vec![step.label.clone()],
        Part::StressSuites(names, _) => std::iter::once("stress suites".to_string())
            .chain(
                names
                    .iter()
                    .flat_map(|name| stress_run_and_parts(name))
                    .map(|name| format!("stress {name}")),
            )
            .collect(),
        Part::GoldensUnderPair(pair, _) => vec![pair.label()],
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
/// Refused, naming the labels there are, when no part has it.
fn only(parts: Vec<Part>, label: &str) -> Result<Vec<Part>, String> {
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
            Part::StressSuites(names, lowerings) if label != "stress suites" => names
                .iter()
                .flat_map(|name| stress_run_and_parts(name))
                .find(|name| format!("stress {name}") == label)
                .map(|name| Part::StressSuites(vec![name], lowerings)),
            other => part_labels(&other)
                .iter()
                .any(|known| known == label)
                .then_some(other),
        })
        .collect())
}

/// The shipped-code step of a gate call: nothing but the check when the
/// artifact's header carries the code fingerprint of the sources as they
/// are now, computed here by `build.rs`'s own code, before anything is
/// built -- the boot's judgement of the same bytes (`written_for`) -- and
/// otherwise `cargo xtask shipped-code` as its own build
/// (`shipped_code_step`), which writes it. A process whose generation would
/// refuse runs the step anyway, so that the gate refuses with it.
fn run_shipped_code(root: &Path, times: &mut Vec<(String, Duration)>) -> Result<(), String> {
    let step = shipped_code_step();
    let started = Instant::now();
    if ns_runtime::shipped_code::generation_refusal().is_none() && shipped_code_is_current(root) {
        println!("\n==> {}", step.label);
        println!("{SHIPPED_CODE} is current");
        times.push((step.label, started.elapsed()));
        return Ok(());
    }
    run(&step, root, times)
}

/// Whether the artifact under `root` was written for the sources there as
/// they are now. A source that cannot be read answers `false`, leaving the
/// judgement to the step, which reports it.
fn shipped_code_is_current(root: &Path) -> bool {
    let Ok(fingerprints) = ns_runtime::shipped_code::fingerprint::compute(root) else {
        return false;
    };
    std::fs::read(root.join(SHIPPED_CODE))
        .is_ok_and(|bytes| ns_runtime::shipped_code::written_for(&bytes, fingerprints.code))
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
    let path = root.join(SHIPPED_CODE);
    let current = std::fs::read(&path).is_ok_and(|existing| existing == generated);
    if check {
        if current {
            println!("{SHIPPED_CODE} is current");
            return ExitCode::SUCCESS;
        }
        println!("{SHIPPED_CODE} is missing or stale: run `cargo xtask shipped-code`");
        return ExitCode::FAILURE;
    }
    // Writing only a changed file keeps `build.rs` from rebuilding
    // `ns-runtime` after an unchanged run. Written beside it and renamed, so
    // that a build running meanwhile embeds the old file or the new one,
    // never a half-written one whose valid header would make every boot of
    // that binary panic.
    if !current {
        let temporary = path.with_extension("bin.tmp");
        std::fs::write(&temporary, &generated).expect("the core library directory is writable");
        std::fs::rename(&temporary, &path).expect("the artifact can be replaced");
    }
    println!("{SHIPPED_CODE}: {} bytes", generated.len());
    ExitCode::SUCCESS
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
        Program::ArchivedNsNext => Command::new(archive::ns_next(root)),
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
/// then the suites built into the nextest archive `file`, which embeds it.
fn write_archive(root: &Path, file: &Path) -> Result<(), String> {
    let mut times = Vec::new();
    run_shipped_code(root, &mut times)?;
    run(&archive::archive_step(file), root, &mut times)?;
    report(&times);
    Ok(())
}

/// `parts` run from the archive `file`: extracted first, then without the
/// shipped code, which the archive's binaries embed, each step converted
/// (`archive::from_archive`). A part that builds -- the recorded suite,
/// the codegen budgets, the book -- is refused.
fn from_archive(parts: Vec<Part>, file: &Path, root: &Path) -> Result<Vec<Part>, String> {
    let mut converted = vec![Part::ExtractArchive(file.to_path_buf())];
    for part in parts {
        match part {
            Part::ShippedCode => {}
            Part::Steps(steps) => converted.push(Part::Steps(
                steps
                    .iter()
                    .map(|step| archive::from_archive(step, root))
                    .collect::<Result<_, _>>()?,
            )),
            Part::StressSuites(..)
            | Part::GoldensUnderPair(..)
            | Part::ExtractArchive(_)
            | Part::Issues => converted.push(part),
            Part::RecordedSuite
            | Part::ChosenSuite
            | Part::Chosen(..)
            | Part::Codegen
            | Part::Spec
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
        return Ok(());
    }
    run(&archive::extract_step(file, root), root, times)?;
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

/// The suite under each of the stress runs `names` names at once, each
/// into its own log under `.temp/`; then each log's summary line. A run
/// alone writes no log: it runs on every thread with its output shown, as
/// a CI job reads it, every test run past a failure so that it reports
/// them all.
fn run_stress_suites(
    root: &Path,
    names: &[String],
    lowerings: Lowerings,
    from_an_archive: bool,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let runs = stress_runs_named(names);
    let run_names: Vec<&str> = runs.iter().map(|(name, _)| name.as_str()).collect();
    let config = unreached::write_generated_config(root)?;
    let machine = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    if let [(name, variable)] = runs.as_slice() {
        let label = format!("stress {name}");
        let mut arguments = stress_suite_arguments(name, &config, machine, lowerings);
        arguments.push("--no-fail-fast".to_string());
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let mut step = Step::cargo(&label, &arguments).with_environment(variable, "1");
        if from_an_archive {
            step = archive::from_archive(&step, root)?;
        }
        return run(&step, root, times);
    }
    println!("\n==> the suite under {}, at once", run_names.join(", "));
    let logs = root.join(".temp");
    std::fs::create_dir_all(&logs).map_err(|error| format!("create .temp/: {error}"))?;
    let shares = stress_threads(&run_names, machine);
    let listed: Vec<String> = run_names
        .iter()
        .zip(&shares)
        .map(|(name, threads)| format!("{name} {threads}"))
        .collect();
    println!("    test threads: {}", listed.join(", "));
    let started = Instant::now();
    let mut children = Vec::new();
    for ((name, variable), threads) in runs.iter().zip(shares) {
        let log_path = logs.join(format!("stress-{name}.log"));
        let log = std::fs::File::create(&log_path)
            .map_err(|error| format!("create {}: {error}", log_path.display()))?;
        let error_log = log
            .try_clone()
            .map_err(|error| format!("{}: {error}", log_path.display()))?;
        let arguments = stress_suite_arguments(name, &config, threads, lowerings);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let mut step = Step::cargo("", &arguments).with_environment(variable, "1");
        if from_an_archive {
            step = archive::from_archive(&step, root)?;
        }
        let child = command_of(&step, root)
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(error_log))
            .spawn()
            .map_err(|error| format!("stress {name}: could not start: {error}"))?;
        children.push((name, log_path, child));
    }
    let mut failed = Vec::new();
    for (name, log_path, mut child) in children {
        let status = child
            .wait()
            .map_err(|error| format!("stress {name}: {error}"))?;
        let summary = std::fs::read_to_string(&log_path)
            .unwrap_or_default()
            .lines()
            .find(|line| line.contains("Summary"))
            .map(|line| line.trim().to_string())
            .unwrap_or_else(|| "no summary".to_string());
        println!("  {name}: {summary}");
        if !status.success() {
            failed.push(format!("stress {name}: {}", log_path.display()));
        }
    }
    times.push((
        "the suite under every stress mode".to_string(),
        started.elapsed(),
    ));
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join(", "))
    }
}

/// The goldens under `pair`, on every thread with the output shown, once
/// the listing of its tests shows that each of its directories has one
/// (`StressPair::check_listed`).
fn run_goldens_under_pair(
    root: &Path,
    pair: &StressPair,
    lowerings: Lowerings,
    from_an_archive: bool,
    times: &mut Vec<(String, Duration)>,
) -> Result<(), String> {
    let machine = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let mut listing = pair.listing(lowerings);
    let mut step = pair.step(lowerings, machine);
    if from_an_archive {
        listing = archive::from_archive(&listing, root)?;
        step = archive::from_archive(&step, root)?;
    }
    let output = command_of(&listing, root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("{}: could not start: {error}", listing.label))?;
    if !output.status.success() {
        return Err(format!(
            "{}: nextest list ({})",
            listing.label, output.status
        ));
    }
    pair.check_listed(lowerings, &String::from_utf8_lossy(&output.stdout))?;
    run(&step, root, times)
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
            .filter_map(|line| line.split_whitespace().next())
            .collect();
        assert!(!named.is_empty());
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
        let parts = group("end-of-batch").expect("a group");
        let labels: Vec<&str> = parts
            .iter()
            .filter_map(|part| match part {
                Part::Steps(steps) => Some(steps.iter().map(|step| step.label.as_str())),
                Part::RecordedSuite
                | Part::ChosenSuite
                | Part::Chosen(..)
                | Part::StressSuites(..)
                | Part::GoldensUnderPair(..)
                | Part::ShippedCode
                | Part::Codegen
                | Part::Spec
                | Part::Issues
                | Part::GrammarBlocks
                | Part::LongInputs
                | Part::LexerDifferential
                | Part::SyntaxDifferential
                | Part::GeneratedInputs
                | Part::LeanBuild
                | Part::ExtractArchive(_) => None,
            })
            .flatten()
            .collect();
        assert_eq!(
            &labels[..4],
            [
                "image round trips",
                "cache contention",
                "benchmark programs",
                "release checks"
            ]
        );
        assert!(
            parts
                .iter()
                .any(|part| matches!(part, Part::StressSuites(modes, Lowerings::Both) if modes.len() == STRESS_MODES.len() + 1))
        );
        assert!(parts.contains(&Part::Codegen));
        assert_eq!(
            labels
                .iter()
                .filter(|label| label.starts_with("run-corpus"))
                .count(),
            1 + STRESS_MODES.len()
        );
    }

    /// The labels of `parts`' steps, `shipped code` for the task.
    fn labels_of(parts: &[Part]) -> Vec<String> {
        parts.iter().flat_map(part_labels).collect()
    }

    /// One stress run alone, as a CI job runs it: the suite under that
    /// mode, or without the JIT, and the shipped code before it.
    #[test]
    fn only_one_stress_run_keeps_that_run_alone() {
        let mut parts = group("stress").expect("a group");
        place_shipped_code(&mut parts);
        let kept = only(parts.clone(), "stress MOVE_OBJECTS").expect("a stress run");
        assert_eq!(
            kept,
            [
                Part::ShippedCode,
                Part::StressSuites(vec!["MOVE_OBJECTS".to_string()], Lowerings::Both)
            ]
        );
        let kept = only(parts.clone(), "stress NO_JIT").expect("the run without the JIT");
        assert_eq!(
            kept,
            [
                Part::ShippedCode,
                Part::StressSuites(vec!["NO_JIT".to_string()], Lowerings::Both)
            ]
        );
        let kept = only(parts.clone(), "run-corpus under MOVE_OBJECTS").expect("a corpus run");
        assert_eq!(
            labels_of(&kept),
            ["shipped code", "run-corpus under MOVE_OBJECTS"]
        );
        let kept = only(parts.clone(), "stress suites").expect("every stress run");
        assert_eq!(kept.len(), 2);
        assert!(only(parts, "stress UNKNOWN").is_err());
    }

    /// Half a stress run is the whole run's arguments with nextest's
    /// partition after them, under the whole run's variable, so that the
    /// two halves together are the run the group does whole.
    #[test]
    fn half_a_stress_run_partitions_the_suite() {
        let mut parts = group("stress").expect("a group");
        place_shipped_code(&mut parts);
        let config = Path::new("generated.toml");
        let whole = stress_suite_arguments("COLLECT_HEAP", config, 3, Lowerings::Both);
        assert!(!whole.contains(&"--partition".to_string()));
        assert!(only(parts.clone(), "stress COLLECT_HEAP").is_ok());
        for part in ["1/2", "2/2"] {
            let run = format!("COLLECT_HEAP {part}");
            let kept = only(parts.clone(), &format!("stress {run}")).expect("half a run");
            assert_eq!(
                kept,
                [
                    Part::ShippedCode,
                    Part::StressSuites(vec![run.clone()], Lowerings::Both)
                ]
            );
            let mut expected = whole.clone();
            expected.extend(["--partition".to_string(), format!("hash:{part}")]);
            assert_eq!(
                stress_suite_arguments(&run, config, 3, Lowerings::Both),
                expected
            );
            assert_eq!(
                stress_runs_named(std::slice::from_ref(&run)),
                [(run, "NS_NEXT_STRESS_COLLECT_HEAP".to_string())]
            );
        }
    }

    /// A part a run does not have would test a share of the suite that
    /// nothing completes, so it is no label.
    #[test]
    fn an_unknown_part_is_refused() {
        let mut parts = group("stress").expect("a group");
        place_shipped_code(&mut parts);
        for label in [
            "stress COLLECT_HEAP 0/2",
            "stress COLLECT_HEAP 3/2",
            "stress COLLECT_HEAP 1/3",
            "stress MOVE_OBJECTS 1/2",
        ] {
            let refusal = only(parts.clone(), label).expect_err(label);
            assert!(
                refusal.starts_with(&format!("no step `{label}`")),
                "{refusal}"
            );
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
        assert_eq!(kept, [Part::ShippedCode, Part::RecordedSuite]);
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

    /// The modes the group runs are the ones the runtime reads, which refuses
    /// every other name: a mode added or renamed in one place alone would run
    /// nowhere.
    #[test]
    fn the_stress_group_runs_every_mode_of_the_runtime() {
        assert_eq!(
            STRESS_MODES,
            ns_runtime::StressMode::ALL.map(ns_runtime::StressMode::name)
        );
    }

    /// The matrices of `key` in the workflow `name` under
    /// `.github/workflows/`: each `<key>:` key's list, written inline
    /// (`run: [MOVE_OBJECTS, …]`) or as the lines below it (`- MOVE_OBJECTS`).
    fn matrices(name: &str, key: &str) -> Vec<Vec<String>> {
        let workflow =
            std::fs::read_to_string(repository_root().join(".github/workflows").join(name))
                .expect("the workflow");
        let lines: Vec<&str> = workflow.lines().map(str::trim).collect();
        let mut matrices = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if let Some(inline) = line.strip_prefix(&format!("{key}: [")) {
                let inline = inline
                    .strip_suffix(']')
                    .expect("an inline list ends its line");
                matrices.push(
                    inline
                        .split(',')
                        .map(|run| run.trim().to_string())
                        .collect(),
                );
            } else if *line == format!("{key}:")
                && lines
                    .get(index + 1)
                    .is_some_and(|next| next.starts_with("- "))
            {
                // `defaults: run:` holds no list.
                matrices.push(
                    lines[index + 1..]
                        .iter()
                        .map_while(|line| line.strip_prefix("- "))
                        .map(str::to_string)
                        .collect(),
                );
            }
        }
        matrices
    }

    /// Every matrix of stress runs -- the nightly workflow's one per
    /// platform, the pull request's one -- runs every one of the group's
    /// runs, and nothing else, one a job: the pull request's each run
    /// whole, the nightly ones COLLECT_HEAP in all of its parts and not whole.
    /// The corpus under COLLECT_HEAP, which no part's name reaches by itself,
    /// is named by each nightly job.
    #[test]
    fn the_stress_workflows_run_every_stress_run() {
        let runs: Vec<String> = stress_suite_runs()
            .into_iter()
            .map(|(mode, _)| mode)
            .collect();
        let in_parts: Vec<String> = runs
            .iter()
            .flat_map(|run| match run.as_str() {
                "COLLECT_HEAP" => vec![
                    "COLLECT_HEAP 1/2".to_string(),
                    "COLLECT_HEAP 2/2".to_string(),
                ],
                _ => vec![run.clone()],
            })
            .collect();
        let nightly = matrices("stress.yml", "run");
        assert_eq!(
            nightly.len(),
            4,
            "Linux on x64 and AArch64, macOS and Windows"
        );
        for matrix in &nightly {
            assert_eq!(matrix, &in_parts);
        }
        let pull_request = matrices("tests.yml", "run");
        assert_eq!(pull_request, std::slice::from_ref(&runs), "Linux");
        let parts = group("stress").expect("a group");
        for run in nightly.iter().chain(&pull_request).flatten() {
            assert!(
                only(parts.clone(), &format!("stress {run}")).is_ok(),
                "{run}"
            );
        }
        let workflow =
            std::fs::read_to_string(repository_root().join(".github/workflows/stress.yml"))
                .expect("the workflow");
        assert_eq!(
            workflow
                .matches("matrix.run == 'COLLECT_HEAP 1/2' && 'run-corpus under COLLECT_HEAP'")
                .count(),
            nightly.len(),
            "each nightly job runs the corpus under COLLECT_HEAP in its first part"
        );
    }

    /// Every pair of the group is a job on each platform the stress runs
    /// have one on, in the nightly workflow and in the pull request's, by
    /// the name the step's label is made of.
    #[test]
    fn the_stress_workflows_run_every_pair() {
        let pairs: Vec<String> = STRESS_PAIRS.iter().map(StressPair::name).collect();
        assert_eq!(
            matrices("stress.yml", "pair"),
            vec![pairs.clone(); matrices("stress.yml", "run").len()]
        );
        assert_eq!(matrices("tests.yml", "pair"), std::slice::from_ref(&pairs));
        for (workflow, group_name, jobs) in [
            ("stress.yml", "stress", 4),
            ("tests.yml", "stress-optimized", 1),
        ] {
            let text =
                std::fs::read_to_string(repository_root().join(".github/workflows").join(workflow))
                    .expect("the workflow");
            let command = format!(
                "gates {group_name} --archive suite.tar.zst --only \"goldens under ${{{{ matrix.pair }}}}\""
            );
            assert_eq!(text.matches(&command).count(), jobs, "{workflow}");
            for pair in &pairs {
                let parts = group(group_name).expect("a group");
                assert!(only(parts, &format!("goldens under {pair}")).is_ok());
            }
        }
    }

    /// A pair sets both of its modes' variables, each a mode the group
    /// also runs alone, over the goldens' own tests, the reference-lowered
    /// ones only where the group keeps them, and runs from an archive.
    #[test]
    fn a_pair_runs_the_goldens_under_both_of_its_modes() {
        for pair in STRESS_PAIRS {
            assert_ne!(pair.modes[0], pair.modes[1]);
            let step = pair.step(Lowerings::Both, 4);
            for mode in pair.modes {
                assert!(STRESS_MODES.contains(&mode), "{mode}");
                let variable = (format!("NS_NEXT_STRESS_{mode}"), "1".to_string());
                assert!(step.environment.contains(&variable), "{mode}");
            }
            for directory in pair.goldens {
                assert!(
                    repository_root().join("goldens").join(directory).is_dir(),
                    "{directory}"
                );
            }
        }
        let pair = &STRESS_PAIRS[0];
        assert_eq!(
            pair.label(),
            "goldens under COMPACT_CODE and DISCARD_OPTIMIZED"
        );
        assert_eq!(
            pair.selection(Lowerings::OptimizedOnly),
            [
                "-p",
                "ns-cli",
                "-E",
                r"binary(run_goldens) and (test(/^golden::optimized::runtime\/jit\//) | test(/^golden::optimized::runtime\/optimizer\//))"
            ]
        );
        assert!(pair.selection(Lowerings::Both)[3].contains("golden::reference::"));
        let root = Path::new("checkout");
        for step in [pair.step(Lowerings::Both, 4), pair.listing(Lowerings::Both)] {
            let archived = archive::from_archive(&step, root).expect("a nextest step");
            assert_eq!(archived.environment, step.environment);
            assert!(!archived.arguments.contains(&"-p".to_string()));
        }
        let converted = from_archive(
            vec![Part::GoldensUnderPair(pair, Lowerings::Both)],
            Path::new("suite.tar.zst"),
            root,
        )
        .expect("a part that builds nothing");
        assert_eq!(converted.len(), 2);
    }

    /// A directory without a golden, or a lowering without one, fails the
    /// step, though the other tests would run.
    #[test]
    fn a_pair_without_a_golden_in_one_of_its_directories_is_refused() {
        let pair = &STRESS_PAIRS[0];
        let listed = "ns-cli::run_goldens golden::optimized::runtime/jit/one\n\
                      ns-cli::run_goldens golden::optimized::runtime/optimizer/two\n";
        assert_eq!(pair.check_listed(Lowerings::OptimizedOnly, listed), Ok(()));
        let refusal = pair
            .check_listed(Lowerings::Both, listed)
            .expect_err("no reference-lowered golden");
        assert!(
            refusal.contains("golden::reference::runtime/jit/"),
            "{refusal}"
        );
        let first = listed.lines().next().expect("a line");
        let refusal = pair
            .check_listed(Lowerings::OptimizedOnly, first)
            .expect_err("no golden of the optimizer's");
        assert!(
            refusal.ends_with("golden::optimized::runtime/optimizer/"),
            "{refusal}"
        );
        assert!(pair.check_listed(Lowerings::OptimizedOnly, "").is_err());
    }

    #[test]
    fn the_stress_group_also_runs_the_suite_without_the_jit() {
        let runs = stress_suite_runs();
        assert_eq!(runs.len(), STRESS_MODES.len() + 1);
        assert!(runs.contains(&("NO_JIT".to_string(), "NS_NEXT_NO_JIT".to_string())));
        assert!(runs.contains(&(
            "COMPILE_EARLY".to_string(),
            "NS_NEXT_STRESS_COMPILE_EARLY".to_string()
        )));
        let names: std::collections::HashSet<&str> =
            runs.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names.len(), runs.len(), "every run has a log of its own");
    }

    /// The stress suites share the machine's threads by their measured
    /// lengths: every suite at least one, the budget the threads rounded up
    /// to a multiple of the suites, the longest suite the most, and every
    /// mode the group runs weighed.
    #[test]
    fn the_stress_suites_share_the_threads_by_their_lengths() {
        let runs = stress_suite_runs();
        let modes: Vec<&str> = runs.iter().map(|(name, _)| name.as_str()).collect();
        for mode in &modes {
            assert!(
                STRESS_SUITE_SECONDS.iter().any(|(name, _)| name == mode),
                "{mode} has no measured length"
            );
        }
        let shares = stress_threads(&modes, 24);
        assert_eq!(shares.iter().sum::<usize>(), 38);
        assert!(shares.iter().all(|threads| *threads >= 1));
        let collect = modes
            .iter()
            .position(|mode| *mode == "COLLECT_HEAP")
            .expect("COLLECT_HEAP");
        let no_jit = modes
            .iter()
            .position(|mode| *mode == "NO_JIT")
            .expect("NO_JIT");
        assert_eq!(shares.iter().max(), Some(&shares[collect]));
        assert!(shares[collect] > shares[no_jit]);
        assert_eq!(stress_threads(&modes, 1), vec![1; modes.len()]);
        assert_eq!(stress_threads(&["UNKNOWN", "NO_JIT"], 3), vec![3, 1]);
        let arguments = stress_suite_arguments(
            "MOVE_OBJECTS",
            Path::new("generated.toml"),
            3,
            Lowerings::Both,
        );
        assert!(
            arguments
                .windows(2)
                .any(|pair| pair == ["--test-threads", "3"]),
            "{arguments:?}"
        );
    }

    /// A pull request's stress runs leave the reference-lowered halves out
    /// in the same expression as `debug_metadata`, since nextest runs the
    /// union of several `-E`s; the nightly runs keep them.
    #[test]
    fn the_optimized_stress_group_leaves_the_reference_halves_out() {
        let config = Path::new("generated.toml");
        let filters = |mode: &str, lowerings| {
            let arguments = stress_suite_arguments(mode, config, 2, lowerings);
            arguments
                .windows(2)
                .filter(|pair| pair[0] == "-E")
                .map(|pair| pair[1].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            filters("MOVE_OBJECTS", Lowerings::OptimizedOnly),
            [format!("not (binary(debug_metadata) | {REFERENCE_HALVES})")]
        );
        assert_eq!(
            filters("WIDEN_INSTRUCTIONS", Lowerings::OptimizedOnly),
            [format!("not ({REFERENCE_HALVES})")]
        );
        assert!(filters("WIDEN_INSTRUCTIONS", Lowerings::Both).is_empty());
        assert!(group("stress-optimized").expect("a group").iter().any(
            |part| matches!(part, Part::StressSuites(modes, Lowerings::OptimizedOnly) if modes.len() == STRESS_MODES.len() + 1)
        ));
    }

    /// Every stress run takes a generated profile: WIDEN_INSTRUCTIONS the one
    /// that keeps the listed tests that compile, every other mode the one
    /// without any listed test, and without `debug_metadata`.
    #[test]
    fn every_stress_run_leaves_out_the_tests_it_cannot_reach_and_only_widen_instructions_checks_the_metadata()
     {
        let config = Path::new("generated.toml");
        for (mode, _) in stress_suite_runs() {
            let arguments = stress_suite_arguments(&mode, config, 2, Lowerings::Both);
            assert!(
                arguments
                    .windows(2)
                    .any(|pair| pair == ["--config-file", "generated.toml"]),
                "{mode} runs the generated config"
            );
            let profile = if mode == "WIDEN_INSTRUCTIONS" {
                "stress-widen-instructions-reached"
            } else {
                "stress-reached"
            };
            assert!(
                arguments
                    .windows(2)
                    .any(|pair| pair == ["--profile", profile]),
                "{mode} runs {profile}"
            );
            let checks_metadata = !arguments.contains(&"not (binary(debug_metadata))".to_string());
            assert_eq!(checks_metadata, mode == "WIDEN_INSTRUCTIONS", "{mode}");
        }
    }

    /// `commit` has the steps of `commit-full` in its order, and three of
    /// them run what the changed files choose.
    #[test]
    fn the_local_commit_group_chooses_from_the_whole_one() {
        let whole = group("commit-full").expect("a group");
        let local = group("commit").expect("a group");
        assert_eq!(labels_of(&local), labels_of(&whole));
        assert!(whole.contains(&Part::RecordedSuite));
        assert!(local.contains(&Part::ChosenSuite));
        assert!(!local.contains(&Part::RecordedSuite));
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
            if let Some((start, step)) = line.split_once(" gates commit-full --only ")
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
            let text = std::fs::read_to_string(&path).expect("a workflow");
            let gate = workflow_gate(&text);
            assert_eq!(gate.local, Vec::<String>::new(), "{}", path.display());
            run.extend(gate.steps);
        }
        for label in labels_of(&group("commit-full").expect("a group")) {
            assert!(run.contains(&label), "{label}: {run:?}");
        }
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
            labels.contains("doctests,spec book,issues,corpus parse"),
            "{labels}"
        );
    }

    #[test]
    fn a_stress_run_of_the_corpus_sets_its_switch() {
        let parts = group("stress").expect("a group");
        let Part::Steps(runs) = &parts[1] else {
            panic!("the corpus runs follow the suites");
        };
        assert!(runs[0].environment.is_empty(), "the first run is plain");
        assert_eq!(
            runs[1].environment,
            [("NS_NEXT_STRESS_MOVE_OBJECTS".to_string(), "1".to_string())]
        );
        assert_eq!(runs.len(), 1 + STRESS_MODES.len());
        for mode in ["SUSPEND_FRAMES", "COMPILE_EARLY", "EXIT_LOOPS"] {
            assert!(
                runs.iter()
                    .any(|run| run.environment
                        == [(format!("NS_NEXT_STRESS_{mode}"), "1".to_string())]),
                "the corpus also runs under the {mode} stress mode"
            );
        }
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
        let runtime = std::fs::read_to_string(
            repository_root().join("crates/ns-runtime/src/jit/optimizing/internal_failures.rs"),
        )
        .expect("the runtime's guard of a compile");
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
