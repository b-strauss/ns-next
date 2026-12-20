//! `ns-next-analyzer`, the binary that looks at Newspeak without running
//! it; what it offers is `Cli`'s description below, which `--help` shows.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod commands;

/// Looks at Newspeak without running it: the language server (`lsp`), the
/// token dump (`dump-tokens`), the abstract syntax dump (`dump-syntax`),
/// parsing (`parse`, `parse-corpus`), a compiled body's bytecode
/// (`disasm`), an image's structure (`inspect`) and the front end's
/// benchmarks (`bench-parse`). Its one
/// command that writes is `fmt`, which rewrites sources in the formatter's
/// layout. Running a program is `ns-next`'s.
#[derive(Parser)]
#[command(name = "ns-next-analyzer", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Which lowering compiles a source (`docs/design/compiler.md`, "The
/// reference lowering"): `optimized` is what every program runs under,
/// `reference` the naive lowering it is checked against.
// A copy of `ns-next`'s: the one crate both binaries share, `ns-tooling`, has
// no `clap`, and a command-line type is no reason to give it one.
#[derive(Clone, Copy, clap::ValueEnum)]
enum LoweringArgument {
    Optimized,
    Reference,
}

impl From<LoweringArgument> for ns_runtime::Lowering {
    fn from(argument: LoweringArgument) -> Self {
        match argument {
            LoweringArgument::Optimized => ns_runtime::Lowering::Optimized,
            LoweringArgument::Reference => ns_runtime::Lowering::Reference,
        }
    }
}

/// The dialect `fmt --to` converts a module into (`r[syntax.next.conversion]`).
#[derive(Clone, Copy, clap::ValueEnum)]
enum DialectArgument {
    #[value(name = "Newspeak3")]
    Newspeak3,
    #[value(name = "NewspeakNext")]
    NewspeakNext,
}

impl From<DialectArgument> for ns_syntax::ast::Dialect {
    fn from(argument: DialectArgument) -> Self {
        match argument {
            DialectArgument::Newspeak3 => ns_syntax::ast::Dialect::Newspeak3,
            DialectArgument::NewspeakNext => ns_syntax::ast::Dialect::NewspeakNext,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Speak the Language Server Protocol on stdin and stdout.
    Lsp,
    /// Print each file's tokens as JSON, one document per file.
    DumpTokens {
        /// Every argument is a file, one beginning with `-` included.
        #[arg(allow_hyphen_values = true)]
        files: Vec<String>,
    },
    /// Print each file's abstract syntax as JSON, or the rule that refuses
    /// it, one line per file, for the formal model's differential run.
    DumpSyntax {
        /// Read each file as a code body standing alone in this dialect,
        /// `Newspeak3` or `NewspeakNext`, rather than as a module.
        #[arg(long, value_name = "DIALECT")]
        code_body: Option<String>,
        /// Every argument is a file, one beginning with `-` included.
        #[arg(allow_hyphen_values = true)]
        files: Vec<String>,
    },
    /// Parse a single .ns file.
    Parse {
        file: PathBuf,
        #[arg(long)]
        ast: bool,
    },
    /// Parse every .ns file under a directory.
    ParseCorpus { directory: PathBuf },
    /// Print compiled code: one method, or with --initializer the target
    /// class's instance initializer bodies and its factory's. Takes either a .ns file, which is
    /// compiled first, or a serialized artifact, whose bodies are decoded
    /// rather than compiled. Nothing of the program is instantiated or run
    /// either way.
    Disasm {
        file: PathBuf,
        /// The method selector, e.g. `main:args:`.
        selector: Option<String>,
        /// Disassemble the target's instance initializer instead: the full
        /// body, its own part, the standalone body when the class applies
        /// mixins, and the factory's body.
        #[arg(long)]
        initializer: bool,
        /// A dot-separated mixin path rooted at the module's own class
        /// name, e.g. `Outer.Inner` for a nested class or `Outer.class`
        /// for a class side. Defaults to the root class itself.
        #[arg(long)]
        class: Option<String>,
        /// The lowering to compile a .ns source with; optimized when absent.
        /// Refused for an artifact, which carries the code it was built with.
        #[arg(long, value_enum)]
        lowering: Option<LoweringArgument>,
    },
    /// Formats Newspeak sources in the one layout ns-next has. A directory
    /// stands for the `.ns` files below it; with no path, the current
    /// directory is formatted. A file with a syntax error is reported and
    /// left as it is.
    Fmt {
        /// Write nothing; list each file that would change and fail if any
        /// does.
        #[arg(long)]
        check: bool,
        /// Convert each module into this dialect, `Newspeak3` or
        /// `NewspeakNext`, and write it in the layout; a module with
        /// something that has no form there is reported and left as it is.
        /// Newspeak source the program holds in strings -- text for a
        /// MirrorBuilder -- stays in its old dialect.
        #[arg(long = "to", value_enum)]
        target: Option<DialectArgument>,
        paths: Vec<PathBuf>,
    },
    /// Time the lexer, `parse` and the editor's parse over the `.ns`
    /// files `parse` accepts below the directories, in a release build
    /// only, and print a line a set: the median pass, the minimum and
    /// maximum and the bytes per second; with --per-file, each file's
    /// median per operation instead.
    BenchParse {
        /// Time only this set; repeatable. Every set when absent.
        #[arg(
            long = "set",
            value_enum,
            value_name = "SET",
            conflicts_with = "per_file"
        )]
        sets: Vec<commands::bench_parse::Set>,
        /// How many timed runs each set takes, after its warm-up.
        #[arg(
            long,
            default_value_t = 10,
            conflicts_with = "per_file",
            value_parser = clap::value_parser!(u16).range(1..)
        )]
        runs: u16,
        /// Also write the figures as JSON into this file.
        #[arg(long, value_name = "PATH", conflicts_with = "per_file")]
        json: Option<PathBuf>,
        /// Time each file on its own: the lexer, `parse` and the editor's
        /// parse once per file per round, the files taken in turn.
        #[arg(long)]
        per_file: bool,
        /// With --per-file, the rounds timed after a warm-up round.
        #[arg(long, default_value_t = 20, requires = "per_file",
              value_parser = clap::value_parser!(u16).range(1..))]
        rounds: u16,
        /// With --per-file, the order of the table: the slowest first by
        /// an operation, the highest parse time per token, the largest
        /// file, or by name.
        #[arg(long, value_enum, default_value = "parse", requires = "per_file")]
        sort: commands::bench_parse::SortKey,
        /// With --per-file, only the first this many files of the table.
        #[arg(long, value_name = "COUNT", requires = "per_file",
              value_parser = clap::value_parser!(u32).range(1..))]
        top: Option<u32>,
        /// With --per-file, only the files whose path contains this text.
        #[arg(long, value_name = "TEXT", requires = "per_file")]
        filter: Option<String>,
        /// With --per-file, also write every file's medians in nanoseconds
        /// as CSV into this file, for comparing two trees.
        #[arg(long, value_name = "PATH", requires = "per_file")]
        csv: Option<PathBuf>,
        /// The directories whose `.ns` files the sets take; the
        /// repository's `corpus`, `goldens`, `crates/ns-runtime/core-library`
        /// and `benchmarks` when absent.
        directories: Vec<PathBuf>,
    },
    /// Print an artifact's structure: header flags, section offsets, the
    /// symbol table, the code table with every body named, the mixin table,
    /// and -- for an image -- its object graph, read record by record.
    Inspect {
        artifact: PathBuf,
        /// Render everything: the mixin rows expanded, and every compiled
        /// body disassembled. The default is a table of contents.
        #[arg(long)]
        full: bool,
    },
}

/// The stack every command runs on. Each parses and most resolve, which
/// recurse; the parser's nesting ceiling bounds the depth -- a chain of
/// messages, which nests as deep as the source is long, is dropped and walked
/// link by link (`ns_syntax::ast::Send::receiver_chain`) by the server, and
/// walked by recursion by the compiler `disasm` runs -- so this is the 8 MiB
/// `ns-next` runs the same front end and compiler on
/// (`crates/ns-cli/src/main.rs`, `INTERPRETER_STACK_BYTES`). The thread is
/// needed regardless: the symbol interner is thread-local, so everything
/// that interns must run on one.
const ANALYZER_STACK_BYTES: usize = 8 * 1024 * 1024;

/// The allocator for everything Rust allocates; the Newspeak heap is
/// `ns-memory`'s own reservation and never comes through it. mimalloc rather
/// than the platform's: the workspace manifest gives the measurement.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // First, before anything else runs: the workspace's crates are built for
    // x86-64-v2, the precompiled standard library is not, so nothing before
    // this check executes a v2 instruction.
    if let Some(refusal) = ns_tooling::processor::refusal_for_missing_features("ns-next-analyzer") {
        eprintln!("{refusal}");
        return ExitCode::from(1);
    }
    let command = Cli::parse().command;
    let worker = std::thread::Builder::new()
        .name("ns-next-analyzer".to_string())
        .stack_size(ANALYZER_STACK_BYTES)
        .spawn(move || execute(command))
        .expect("spawn the analyzer thread");
    worker.join().unwrap_or_else(|_| ExitCode::from(101))
}

fn execute(command: Command) -> ExitCode {
    match command {
        Command::Lsp => commands::lsp::execute(),
        Command::DumpTokens { files } => commands::dump_tokens::execute(&files),
        Command::DumpSyntax { code_body, files } => {
            commands::dump_syntax::execute(code_body.as_deref(), &files)
        }
        Command::Parse { file, ast } => commands::parse::execute(&file, ast),
        Command::ParseCorpus { directory } => commands::parse_corpus::execute(&directory),
        Command::Disasm {
            file,
            selector,
            initializer,
            class,
            lowering,
        } => commands::disasm::execute(
            &file,
            selector.as_deref(),
            initializer,
            class.as_deref(),
            lowering.map(Into::into),
        ),
        Command::Fmt {
            check,
            target,
            paths,
        } => commands::fmt::execute(&paths, check, target.map(Into::into)),
        Command::Inspect { artifact, full } => commands::inspect::execute(&artifact, full),
        Command::BenchParse {
            sets,
            runs,
            json,
            per_file,
            rounds,
            sort,
            top,
            filter,
            csv,
            directories,
        } => {
            let per_file = per_file.then(|| commands::bench_parse::PerFileOptions {
                rounds: usize::from(rounds),
                sort,
                top: top.and_then(|count| usize::try_from(count).ok()),
                filter,
                csv,
            });
            commands::bench_parse::execute(
                &sets,
                usize::from(runs),
                json.as_deref(),
                &directories,
                per_file.as_ref(),
            )
        }
    }
}
