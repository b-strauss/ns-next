//! The frame walk's split (`docs/design/execution.md`, "Activations"):
//! whoever reads a frame other than the running one reaches it by the
//! cursor in `heap/walk.rs` and asks there how two frames lie to one
//! another, so that where a frame's words lie, and which way the stack
//! grows, is decided in three files.
//!
//! The rule, for every file under `src/` but those three: no code, a
//! test module's included, follows a caller word (`caller_offset_of`,
//! `frame_header::CALLER`), takes a frame's position as a number
//! (`activation_position`, `married_offset`) or orders two stack offsets (`.offset <`, and
//! its kin). Two offsets compared for equality ask whether two names are
//! one frame, which no direction decides.

use std::path::{Path, PathBuf};

/// The files that follow caller words and compare stack offsets.
const DECIDING_FILES: [&str; 3] = ["heap.rs", "heap/frames.rs", "heap/walk.rs"];

/// What only those files may write.
const FORBIDDEN: [&str; 6] = [
    "caller_offset_of",
    "frame_header::CALLER",
    "activation_position",
    "married_offset",
    ".offset <",
    ".offset >",
];

/// Every `.rs` file under `directory`, subdirectories included.
fn sources(directory: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let entries = std::fs::read_dir(directory).expect("the runtime's sources are readable");
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            found.extend(sources(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// What `line` writes that only a deciding file may, its `//` comment left
/// out.
fn forbidden_in(line: &str) -> Option<&'static str> {
    let code = line.find("//").map_or(line, |start| &line[..start]);
    FORBIDDEN.into_iter().find(|name| code.contains(name))
}

// spec: vm.activation.offset-fixed
#[test]
fn only_the_walk_compares_stack_offsets() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let deciding = DECIDING_FILES.map(|file| directory.join(file));
    let mut violations = Vec::new();
    let mut passed_over = 0;
    for path in sources(&directory) {
        if deciding.contains(&path) {
            passed_over += 1;
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a source is readable");
        for (index, line) in source.lines().enumerate() {
            if let Some(name) = forbidden_in(line) {
                violations.push(format!(
                    "{}:{}: `{name}` in {}",
                    path.display(),
                    index + 1,
                    line.trim()
                ));
            }
        }
    }
    assert_eq!(
        passed_over,
        DECIDING_FILES.len(),
        "the scan met every deciding file"
    );
    assert!(
        violations.is_empty(),
        "a frame is walked or placed outside {DECIDING_FILES:?}; ask `heap::walk`'s cursor \
         instead:\n{}",
        violations.join("\n")
    );
}

// spec: vm.activation.offset-fixed
#[test]
fn the_scan_finds_a_comparison_but_not_prose_or_an_equality() {
    for refused in [
        "        let sender = frames::caller_offset_of(word);",
        "    if heap.activation_position(activation) < floor {",
        "    walked.offset < home.offset",
        "    innermost.offset >= activation.offset",
    ] {
        assert!(forbidden_in(refused).is_some(), "{refused}");
    }
    for accepted in [
        "    // `caller_offset_of` follows a caller word",
        "    walked.offset == home.offset",
        "    heap.lies_above(activation, floor)",
    ] {
        assert!(forbidden_in(accepted).is_none(), "{accepted}");
    }
}

mod support;
