# ns-next

A native runtime for [Newspeak](https://newspeaklanguage.org/), written in Rust.

`ns-next` parses and runs Newspeak source directly: a hand-written lexer and parser for
the Newspeak3 textual syntax, a name resolver implementing Newspeak's lexical, `outer`
and `super` scoping, and a register-based bytecode compiler with its own VM. A running
world can be serialized to a versioned image and loaded back.

## Status

Working today: the specification's grammar (§4.2 to §8.1), Newspeak's real name
resolution, nested classes, §6.2's mixin application with a class object per enclosing
instance, metaclasses, value objects, simultaneous and lazy slots, §8.6's exceptions,
integers of any size, the bytecode compiler and a register VM with inline caches, a
second, deliberately naive lowering the compiler is checked against, a mark-compact
garbage collector, a core library written in Newspeak over one VM mirror, a
source-free image format, a baseline JIT for x64 and AArch64, and an
optimizing JIT above it, which keeps values in machine registers across a
body, compiles a method a copy per receiver class and level, reading its
slots at fixed offsets, traps where the feedback says a path never ran, and
inlines its callees, accessors and blocks.
Every `.ns` file in the vendored corpus parses.

Not built yet, and the limits worth knowing before trying it on real code:

- **No exact non-integral literal.** The numbers are a symmetric tower --
  `7 / 2` is the `Fraction` `(7/2)` and `1 = 1.0` is `true` -- but there is no
  fraction literal, and a non-integral literal such as `0.1` is a binary float,
  not the exact decimal §5.1.1 names (a rule of ns-next's own, which the
  specification's appendix lists).
- **The platform is minimal**, and widens only when a whitelisted corpus module or a
  program under `benchmarks/` needs something: a transcript, the kernel's classes
  and exceptions, a collections module with `List`, and `time` with its
  `Stopwatch`. Six of the 211 corpus modules run end to end; the rest ask for
  collections, streams and mirrors that do not exist yet. The fourteen Are We Fast
  Yet benchmarks and Primordial Soup's Ton80 Richards and DeltaBlue run under
  their harness in `benchmarks/are-we-fast-yet/newspeak/`.
- **No actors.** An eventual send and a pattern literal signal an error
  naming their gap when they run, and
  Typed-Newspeak annotations parse and are discarded. Mirrors read a program
  and a MirrorBuilder edits and installs it (`platform mirrors`).
- **A debugger without hot swap yet.** `ns-next run --debug` speaks the
  Debug Adapter Protocol, and the JetBrains plugin debugs with it: line,
  method and exception breakpoints with conditions, hit counts and log
  messages, steps and smart step into, the stack and its values,
  evaluation and setting a variable, restart frame and force return,
  marked objects and a memory view, the shipped modules as a library;
  `ns-next mcp` serves the same to an agent. Hot swap and
  edit-and-continue come next (`docs/design/debugger.md`).
- **A developer tool for the JIT.** `ns-next run --trace=<categories>`
  reports what the JIT does -- compiles, on-stack replacement,
  optimization, inlining, deoptimization, the code zone and the caches --
  and `--print-bytecode`, `--print-code` and `--print-inlining` list a
  body's bytecode, its machine code and its inlining plan;
  `--trace-file` writes all of it as JSON lines, which the JetBrains
  plugin shows in its "Newspeak JIT" tool window and in the editor
  (`docs/design/developer-tool.md`).

`docs/design/` describes how the system works and how much of each aspect exists;
`docs/PROGRESS.md` is the milestone chronology beside it, `docs/issues/` holds
everything that is still to be done, one file an issue, `docs/ROADMAP.md` the
road to a high-performance VM, and `docs/OPEN-WORK.md` names what comes next.

## Requirements

Rust 1.100.0 (edition 2024), pinned by `rust-toolchain.toml` — `rustup` picks it up automatically.
The test suites run under `cargo-nextest`, installed once per machine with
`cargo install cargo-nextest --locked`. The `codegen` gate needs `cargo-show-asm`
(`cargo install cargo-show-asm --locked`) and the target `x86_64-pc-windows-msvc`;
the `benchmarks` gate needs a JDK and a `python` on `PATH`; the commit gate
needs a `python` too, for the tests of the benchmarks' history, and builds the
specification's book with mdBook 0.5.4
(`cargo install mdbook --locked --version 0.5.4`). The project has no external runtime
dependencies. On x86_64 the binaries require an x86-64-v2 processor (SSE4.2,
POPCNT) and say so at start when theirs lacks one. On Windows it needs
Windows 10 version 1803 or Windows Server 2019, for the placeholders the JIT's
code zone is mapped into, and the zone commits at least 1 MiB, its chunk; on an
older Windows the JIT is off, which `run` and `load` say on stderr and
`bench` refuses.

## Build and test

```bash
# build every crate; the ns-next and ns-next-analyzer binaries land in
# target/debug
cargo build --workspace
# the full suite, including every golden under both lowerings, each golden a
# test of its own; nextest runs the tests of every binary in parallel
cargo nextest run --workspace
# the doctests, which nextest does not run
cargo test --workspace --doc
# the goldens alone, or the ones whose name contains a word
cargo nextest run -p ns-cli --test run_goldens
cargo nextest run -p ns-cli --test run_goldens lazy
# the skipped goldens, each named -- the reason it is not run yet is the
# `skipped` line of its .toml
cargo nextest list -p ns-cli --test run_goldens --run-ignored only
# formatting
cargo fmt --all
# lints, must be warning-free
cargo clippy --workspace --all-targets
# parser corpus gate: must report "parsed 211, failed 0"
cargo run -p ns-analyzer -- parse-corpus corpus/modules
# runnable corpus gate: must report "ran 6, failed 0, skipped 205"
cargo run -p ns-cli -- run-corpus corpus/modules
```

An optimized build, which is the one to measure — the debug build is slow enough to
mislead:

```bash
# the binary lands in target/release
cargo build --workspace --release
```

The MCP server `.mcp.json` registers runs from a copy of the debug build in
`target/mcp/`, so that a running server never keeps cargo from writing
`target/debug/ns-next` (`docs/design/debugger.md`, "The MCP server",
"Starting it"). The copy is put once, after a build:

```bash
# copy target/debug/ns-next to target/mcp/ns-next, unless a copy is there;
# builds nothing and starts nothing
cargo build -p ns-cli
cargo xtask mcp
# to refresh it: with no server running from it, delete target/mcp/, run
# the task again and reconnect the MCP client
```

On Windows the C runtime is linked statically (see `.cargo/config.toml`), so
`ns-next.exe` and `ns-next-analyzer.exe` are each one self-contained file: they
need no Rust installation and no VC++ redistributable on the machine that runs
them.

`goldens/` holds end-to-end programs, each a `.ns` source or a project directory
holding a `newspeak.json`, and a `.toml` beside it recording the exit status, stdout and stderr that program must
produce, byte for byte —
under both lowerings, the optimized one and the reference lowering it is checked
against (`docs/design/README.md`, "The goldens"). The corpus is a vendored set of real
Newspeak modules, kept as a non-regression gate for the parser; the six on
`corpus/runnable.toml` also run end to end, under both lowerings.

## The gates and the repository's tasks

`cargo xtask` runs the repository's own tasks (`xtask/`). Each gate group is
one call; several groups also run in one call, one after another, and the
first that fails stops it. `CLAUDE.md`, "The gates", says when each runs.
The whole commit gate runs on GitHub Actions, on Linux on x64 and AArch64
and on Windows x64, at every push to `master` and every pull request that
changes more than Markdown (`.github/workflows/tests.yml`), and the stress
modes run on the same three every night that `master` changed, under both
lowerings, one job a mode and one without the JIT
(`.github/workflows/stress.yml`); both run on macOS on Apple silicon by hand
only. The benchmarks are timed every night that `master` changed, and
<https://b-strauss.github.io/ns-next/benchmarks/> draws their history.

```bash
# every commit: cargo fmt --all, clippy warning-free, the suite with every
# golden under both lowerings, the doctests and the specification's book;
# the analyzer's and the parser's tests, the converted goldens, the parser
# corpus and the plugin's check where a changed file calls for them
cargo xtask gates commit
# the same with nothing left out, as GitHub runs it
cargo xtask gates commit-full
# a commit touching crates/ns-analyzer: the hints' behaviour oracle and
# the incremental entry's shapes
cargo xtask gates analyzer
# every golden through build then load
cargo xtask gates images
# every golden with a two-entry global cache
cargo xtask gates caches
# a commit touching crates/ns-memory: its clippy for Linux, macOS and Windows on ARM
cargo xtask gates memory
# the benchmark programs verified at full size, and their Java and Python
# counterparts; needs a JDK and a `python` on PATH
cargo xtask gates benchmarks
# the suite without debug assertions, which runs the size tests
cargo xtask gates release-checks
# the hot path's machine code against its budgets; needs cargo-show-asm
cargo xtask gates codegen
# the suite under the eighteen stress modes (MOVE_OBJECTS, CLEAR_CACHES,
# COLLECT_HEAP, COLLECT_NURSERY, WIDEN_INSTRUCTIONS, SUSPEND_FRAMES,
# COMPILE_EARLY, EXIT_LOOPS, COMPACT_CODE, OPTIMIZE_EARLY, FORCE_DEOPTS,
# DISCARD_OPTIMIZED, PAUSE_DEBUGGER, PATCH_STATEMENTS, STEP_DEBUGGER,
# VERIFY_CACHES, REENTER_LOOPS and LEAVE_CALLERS) and once without the JIT,
# each into .temp/stress-<MODE>.log (NO_JIT for the last), then run-corpus
# plain and under each mode, then the JIT's and the optimizer's goldens under
# COMPACT_CODE and DISCARD_OPTIMIZED together
cargo xtask gates stress
# the JetBrains plugin against several IDEs, which it downloads
cargo xtask gates plugin-verification
# images, caches, benchmarks, release-checks, codegen and stress at once,
# by hand: the CI runs them on a pull request that changes the runtime
cargo xtask gates end-of-batch
# in Docker, on demand: the suite for x86_64 Linux, and for AArch64 Linux
# under QEMU
cargo xtask gates linux
cargo xtask gates aarch64
# write the embedded shipped code (every gate call also does this first)
cargo xtask shipped-code
# only say whether the embedded shipped code is current
cargo xtask shipped-code --check
# the codegen budgets against another checkout, e.g. an exported older commit
cargo xtask codegen .temp/stage2
# one step of a group, by its label, as the CI runs each: format, lint,
# suite, doctests, "spec book", "corpus parse", plugin, ...
cargo xtask gates commit-full --only lint
# one stress mode alone, on every thread, as the nightly workflow runs each
cargo xtask gates stress --only "stress MOVE_OBJECTS"
# check the specification's book -- rule identifiers, chapters, the tests'
# references to rules, links -- and render it into
# target/spec/html/index.html, which opens in a browser; needs mdBook 0.5.4
cargo xtask spec
# download the reference papers into docs/references/, each checked against
# its SHA-256; needs curl
cargo xtask references
```

## Usage

```bash
# run a file end to end: parse, resolve, bootstrap, compile, instantiate the
# root class with `new`, then send it `main: platform args:`
cargo run -p ns-cli -- run goldens/library/platform/hello.ns
```

A program is one `.ns` file, whose root class is instantiated with `new`, or
a project of several modules, whose root is instantiated with `packageUsing:`
a manifest of the others. Either way the application is then sent `main:
platform args:`, the only way the platform reaches it. A project is a
directory holding a `newspeak.json`, which names its application module,
`main`, and its other modules; paths are relative to it, with either
separator. `run`, `bench` and `build` take the directory or its
`newspeak.json`, and `run` and `bench` the current directory when given no
program:

```json
{
  "main": "App.ns",
  "modules": ["Greeting.ns", "Counter.ns"],
  "scripts": {
    "loud": "--loud 'the World'"
  }
}
```

`App.ns` declares `class App packageUsing: manifest = (...)` and reaches each
module by its id, the name its source declares, `manifest at: 'Greeting'`
(`goldens/tool/manifest/` has three such projects). A script is a command
line for `main:args:`, split into arguments as a POSIX shell splits one, on
every platform and with nothing expanded: `ns-next run --script loud` hands
it `--loud` and `the World`, and arguments after `--` follow them; `bench`
takes `--script` too. The file's schema is `schemas/newspeak.schema.json`;
the JetBrains plugin gives it to every `newspeak.json`, and an editor
without the plugin finds it through a `"$schema"` key, which `ns-next` does
not follow.

```bash
cargo run -p ns-cli -- run goldens/tool/manifest/a_project_reaches_its_modules_through_the_manifest
```

The program's arguments follow `--` (`run app.ns -- first second`) and reach
`main:args:` as an `Array` of `String`s; `load` and `bench` take them the
same way. `--lowering reference` compiles with the naive reference lowering
instead of the optimized one; `run` and `build` take it, as does `ns-next-analyzer disasm`.

`ns-next` runs programs; `ns-next-analyzer` looks at them without running
any: it parses, compiles a body to print it, decodes an image to show its
structure, and is the language server behind the editor plugin.

```bash
# print one compiled body; nothing of the program is instantiated or run.
# Takes a .ns file, which it compiles, or an artifact, whose bodies it decodes
# instead
cargo run -p ns-analyzer -- disasm goldens/language/block/blocks_and_return.ns find:in:
```

```bash
# check that a file parses; --ast prints the syntax tree
cargo run -p ns-analyzer -- parse goldens/library/platform/hello.ns
```

```bash
# package the application: assemble it exactly as `run` does -- its factory and
# every initializer run, with no platform in existence -- and write it just
# before `main:args:` as an image. `load` decodes it and sends it
# `main: platform args:` with its own platform. The image carries every
# module's source, which `load --print-source` prints; --strip-source leaves it out
cargo run -p ns-cli -- build goldens/language/class/instantiation/instance_init.ns app.img
cargo run -p ns-cli -- load app.img
```

```bash
# look inside an artifact without loading or running it: header flags,
# section offsets, the symbol table, every body in the code table, the mixin
# table and the modules
cargo run -p ns-analyzer -- inspect app.img
# everything, the way `javap -v` renders a class file: mixin rows expanded,
# every body disassembled, and the object graph read record by record
cargo run -p ns-analyzer -- inspect app.img --full
```

```bash
# what the JIT does while the program runs, one line per event on stderr;
# --trace=all for every category, --trace-filter to narrow it to methods
cargo run --release -p ns-cli -- run --trace=compile,optimize,deoptimize benchmarks/are-we-fast-yet/newspeak -- Richards
# a method's bytecode and machine code, each listing between `--- <kind>` and `--- end`
cargo run --release -p ns-cli -- run --print-bytecode --print-code "--print-filter=Richards>>..." benchmarks/are-we-fast-yet/newspeak -- Richards
```

```bash
# time main:args: alone, a fresh application assembled untimed for every
# sample; measure with --release, never a debug build
cargo run --release -p ns-cli -- bench benchmarks/micro/bench_loop.ns --iterations 30
```

The Are We Fast Yet benchmarks are one project; a benchmark's name after `--`
picks one, and without a name all sixteen run in turn
(`docs/design/execution.md`, "The Are We Fast Yet benchmarks"):

```bash
# run each benchmark once and verify its result: prints `<Name>: ok`
cargo run --release -p ns-cli -- run benchmarks/are-we-fast-yet/newspeak -- Richards
# time one run of the benchmark: median, minimum and maximum of ten
cargo run --release -p ns-cli -- bench benchmarks/are-we-fast-yet/newspeak -- Richards
# let the harness measure itself: runs per second after a warm-up
cargo run --release -p ns-cli -- run benchmarks/are-we-fast-yet/newspeak -- --timed
# the same, as tests: every benchmark verified at its full size
cargo nextest run -p ns-cli --profile benchmarks-verify
```

`ns-next <command> --help` and `ns-next-analyzer <command> --help` document the
remaining flags.

## Repository layout

```
crates/ns-syntax     lexer, parser, AST, spans
crates/ns-runtime    resolver, object model, dispatch, compiler, VM, core library, image format
crates/ns-cli        the `ns-next` binary: runs, packages and times programs
crates/ns-analyzer   the `ns-next-analyzer` binary: the language server, parse, disasm, inspect; never runs a program
crates/ns-tooling    what both binaries share: loading and resolving a source, collecting `.ns` files, diagnostics
crates/ns-memory     reserved, committed and protected memory, the JIT's code zone: the only crate with unsafe
crates/ns-assembler  the JIT's machine operations and their x64 and AArch64 encoders
xtask/               the repository's own tasks: the gates, shipped-code, mcp, spec
editors/jetbrains/   the JetBrains plugin, over ns-next-analyzer (see its README.md)
corpus/              vendored Newspeak modules used as a parser corpus
goldens/             end-to-end programs, each with its recorded outcome
benchmarks/          Are We Fast Yet with its Java and Python counterparts, and the microbenchmarks
prior-art/           reference implementations as submodules, read but never built (see PROVENANCE.md)
docs/spec/           the specification of ns-next, an mdBook: `cargo xtask spec` renders it; published at https://b-strauss.github.io/ns-next/
docs/design/         living design documents — start at its README.md
docs/PROGRESS.md     milestone chronology
docs/OPEN-WORK.md    what comes next
docs/ROADMAP.md      the road to a high-performance VM
docs/issues/         everything still to be done, one file an issue
docs/superpowers/    implementation plans, kept as execution records
docs/references/     the Newspeak specification, and the papers the design argues from, fetched by `cargo xtask references` (third-party, see PROVENANCE.md)
```

`prior-art/` holds the canonical Newspeak implementation, its benchmark suite,
Primordial Soup, SOMns, Nova, the OpenSmalltalk VM and Strongtalk, so that a
design decision can be grounded in how a working system solved the same
problem. They are submodules, so a plain clone does not fetch them and nothing
in the build, the tests or either gate depends on them;
`git submodule update --init` gets them when you want them — though
`opensmalltalk-vm` alone is about 255 MB, so initializing by name is usually the
better move.

## Acknowledgements

Newspeak is Gilad Bracha's language, and ns-next follows his specification
and the Newspeak project's implementation. Its core library takes the API of
Ryan Macnak's Primordial Soup -- the API only, every body written anew -- and
its benchmarks come from Stefan Marr's SOMns and Are We Fast Yet and from
Primordial Soup. `THIRD-PARTY-NOTICES.md` lists what is adapted from where.

## License

MIT — see [LICENSE](LICENSE). The code adapted from other projects keeps its
own notices — see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). The vendored corpus under `corpus/` is third-party
material with its own terms — see `corpus/PROVENANCE.md` and `corpus/UPSTREAM-LICENSE`.
The papers under `docs/references/` are third-party works, not covered by the
MIT license — see `docs/references/PROVENANCE.md`.
The submodules under `prior-art/` each keep their own license in their own tree;
none of their code is vendored here — see `prior-art/PROVENANCE.md`.
