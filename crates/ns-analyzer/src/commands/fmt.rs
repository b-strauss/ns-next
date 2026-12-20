//! `ns-next-analyzer fmt`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ns_syntax::ast::Dialect;
use ns_tooling::source::{collect_ns_files, print_diagnostics, print_diagnostics_with_rules};

/// Formats every file in `paths` (a directory stands for the `.ns` files
/// below it; none stands for the current directory), converting each
/// module into `target` first where a dialect is given
/// (`r[syntax.next.conversion]`). With `check`, nothing is written and
/// each file that would change is listed on stdout.
///
/// One bad file never stops the run: it is reported -- a syntax error or
/// what has no form in `target` --, left as it was, and the status says that
/// something failed.
pub(crate) fn execute(paths: &[PathBuf], check: bool, target: Option<Dialect>) -> ExitCode {
    let mut files = Vec::new();
    if paths.is_empty() {
        collect_ns_files(Path::new("."), &mut files);
    }
    for path in paths {
        if path.is_dir() {
            collect_ns_files(path, &mut files);
        } else {
            files.push(path.clone());
        }
    }
    files.sort();
    files.dedup();

    let mut succeeded = true;
    for file in &files {
        succeeded &= format_file(file, check, target);
    }
    if succeeded {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

const BYTE_ORDER_MARK: &str = "\u{feff}";

/// Whether `file` is formatted afterwards -- in `target`, where a dialect is
/// given -- or, with `check`, already is.
fn format_file(file: &Path, check: bool, target: Option<Dialect>) -> bool {
    let source = match std::fs::read_to_string(file) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("error: cannot read {}: {error}", file.display());
            return false;
        }
    };
    // A byte-order mark is no Newspeak character, but an editor saving
    // "UTF-8 with BOM" writes one: the text after it is formatted, and the
    // mark is written back, so the file keeps its encoding.
    let (mark, text) = match source.strip_prefix(BYTE_ORDER_MARK) {
        Some(text) => (BYTE_ORDER_MARK, text),
        None => ("", source.as_str()),
    };
    let rewritten = match target {
        Some(dialect) => ns_syntax::convert_source(text, dialect),
        None => ns_syntax::format(text),
    };
    let formatted = match rewritten {
        Ok(formatted) => format!("{mark}{formatted}"),
        Err(diagnostics) => {
            if target.is_some() {
                print_diagnostics_with_rules(file, text, &diagnostics);
            } else {
                print_diagnostics(file, text, &diagnostics);
            }
            return false;
        }
    };
    if formatted == source {
        return true;
    }
    if check {
        println!("{}", file.display());
        return false;
    }
    match write_replacing(file, &formatted) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("error: cannot write {}: {error}", file.display());
            false
        }
    }
}

/// Writes beside the target and renames over it, so that a failure part way
/// never leaves a truncated source behind.
fn write_replacing(file: &Path, text: &str) -> std::io::Result<()> {
    ns_runtime::reach::record(ns_runtime::reach::Reach::Platform);
    let mut temporary_name = file.file_name().unwrap_or_default().to_os_string();
    temporary_name.push(".fmt-temporary");
    let temporary = file.with_file_name(temporary_name);
    let result = std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, file));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
