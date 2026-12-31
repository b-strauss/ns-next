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
//!
//! What a local holds the scan cannot see, so the types carry the rule: a
//! frame's offset and its register 0 leave `heap` as a `PhysicalFrame` and
//! a `StackPosition`, which have no order. The one conversion of a
//! position to a bare number, `as_machine_words`, for the entry block's
//! word, may be written in `CONVERTING_FILES` alone; the register number
//! `register_at` answers counts from a frame, not from the stack's end.
//!
//! The limit: a machine address (`frame_address`, a `u64` machine code
//! hands over, and `Heap::machine_address_of`'s answer) is not typed, and neither is the number the
//! conversion answered; whoever compares two of those is not found. Nor is
//! an order machine code itself decides, by the instructions it emits.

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

/// The conversion of a stack position to a bare number.
const CONVERSION: &str = "as_machine_words";

/// The files beside the deciding ones that may write it: the entry block's
/// register base is written in `jit/mod.rs`.
const CONVERTING_FILES: [&str; 1] = ["jit/mod.rs"];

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

/// What names an activation by its place on top, for whoever reads its header:
/// code of the JIT may run above a frame optimized code took over, whose header
/// is not in the stack, and names that one by `Heap::innermost_frame`.
const ON_TOP: &str = "top_activation";

/// Each line of `source` that writes `ON_TOP` outside a test module, by the
/// function it stands in. A test module is the last of its file.
fn naming_the_top(source: &str) -> Vec<(usize, &str)> {
    let mut function = "";
    let mut named = Vec::new();
    for (index, line) in source.lines().enumerate() {
        if line.starts_with("mod ") && line.ends_with('{') {
            break;
        }
        if let Some((_, rest)) = line.split_once("fn ") {
            function = rest.split(['(', '<']).next().unwrap_or(rest);
        }
        let code = line.find("//").map_or(line, |start| &line[..start]);
        if code.contains(ON_TOP) {
            named.push((index + 1, function));
        }
    }
    named
}

/// `jit::innermost_of_the_interpreter` alone, which says that the frame is the
/// interpreter's, asks for the activation on top.
// spec: vm.machine.taken-over-header
#[test]
fn the_jit_names_the_frame_on_top_by_its_place() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/jit");
    let mut naming = Vec::new();
    for path in sources(&directory) {
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| name.ends_with("tests.rs")) {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a source is readable");
        for (line, function) in naming_the_top(&source) {
            naming.push(format!("{}:{line}: {function}", path.display()));
        }
    }
    assert!(
        naming.len() == 1 && naming[0].ends_with(": innermost_of_the_interpreter"),
        "code of the JIT asks for the activation on top; ask `Heap::innermost_frame` for the \
         frame, or `jit::innermost_of_the_interpreter` where no optimized code runs on it:\n{}",
        naming.join("\n")
    );
}

/// What `line` writes that only a deciding file may, its `//` comment left
/// out; `converts` says whether its file may take a position's number.
fn forbidden_in(line: &str, converts: bool) -> Option<&'static str> {
    let code = line.find("//").map_or(line, |start| &line[..start]);
    FORBIDDEN
        .into_iter()
        .chain((!converts).then_some(CONVERSION))
        .find(|name| code.contains(name))
}

// spec: vm.activation.offset-fixed
#[test]
fn only_the_walk_compares_stack_offsets() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let deciding = DECIDING_FILES.map(|file| directory.join(file));
    let converting = CONVERTING_FILES.map(|file| directory.join(file));
    let mut violations = Vec::new();
    let mut passed_over = 0;
    for path in sources(&directory) {
        if deciding.contains(&path) {
            passed_over += 1;
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a source is readable");
        let converts = converting.contains(&path);
        for (index, line) in source.lines().enumerate() {
            if let Some(name) = forbidden_in(line, converts) {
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
        "    let words = base.as_machine_words();",
    ] {
        assert!(forbidden_in(refused, false).is_some(), "{refused}");
    }
    for accepted in [
        "    // `caller_offset_of` follows a caller word",
        "    walked.offset == home.offset",
        "    heap.lies_above(activation, floor)",
    ] {
        assert!(forbidden_in(accepted, false).is_none(), "{accepted}");
    }
    assert!(forbidden_in("    let words = base.as_machine_words();", true).is_none());
}

mod support;
