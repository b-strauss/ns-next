---
title: "The Rust code has grown without its modules being cut anew"
kind: code-quality
areas: [jit, memory, interpreter, compiler, debugger, syntax, analyzer, tooling]
priority: P3
status: open
opened: 2026-12-29
origin: "The user, 2026-12-29, on the size of the code, branch feature/standing-frames"
related: [378, 379, 416]
---

### What to do

A general refactoring of the workspace's Rust code: modules cut anew where a
file holds several subjects, code that says the same thing in two places
written once, and parts separated by what they are about.

**The condition**, the user's: nothing gets worse by it, neither performance,
nor memory use, nor the binary's size, nor maintainability. No program's
outcome changes, and no golden, wire tag or image does. A step that costs one
of the four is changed or not made.

What it needs before a plan:

1. An inventory: for each large file, its subjects, who uses them, and where
   the same decision, check or text is written twice. File size is where to
   look, not the measure: a long file about one thing may stay.
2. A design that says which module owns what and which way the dependencies
   go, put to the user. It says for each cut what becomes easier to change.
3. An order of steps, each a commit that passes the gates. A move and a change
   are separate commits, so that a review can read a move as one.

How each condition is held:

- **Performance:** the `codegen` gate's budgets on the hot functions, and a
  timed comparison of the whole, three builds a side. Moving a function to
  another module can change what the compiler inlines, within one crate
  through its split into code generation units and between crates through
  `#[inline]`, so the hot path is checked at each step that touches it.
- **Memory use:** the size tests of the `release-checks` profile, and the
  committed memory and the generated code's size over the benchmarks.
- **Binary size:** the release binaries of `ns-next` and `ns-next-analyzer`
  before and after. A generic function in the place of two alike ones is
  compiled once a type and can make the binary larger.
- **Maintainability:** visibility gets narrower, never wider, for a cut's
  sake: a `pub(super)` that has to become `pub(crate)` says the cut is in the
  wrong place. An abstraction with one user is not made. The seams the design
  relies on stay: object access through the heap's accessors, no dispatch
  logic in `vm.rs`, no architecture's registers outside the macro assembler,
  `unsafe` in `ns-memory` alone.

It touches nearly every file, so it runs while no other large branch is open.
[Issue 378](0378-road-step-5a-reviews-left-assertions-duplicate-texts.md),
[issue 379](0379-bytearray-sub-project-reviews-left-duplicated-checks-and.md)
and [issue
416](0416-the-emitter-and-the-metadata-take-untyped-words-and-program-counters.md)
name duplicates and loose types found earlier, which belong to its inventory.

### Where

Counted at `e959ea69a`, the 500 Rust files of `crates/` and `xtask/`: 577,000
lines, about 208,000 of them code, 238,000 test code, 105,000 comments and
27,000 blank. Test code is what lies in a test file or a test module.

| Crate | Lines | Code | Test code |
|---|---|---|---|
| `ns-runtime` | 412,000 | 146,000 | 169,000 |
| `ns-syntax` | 58,000 | 21,000 | 24,000 |
| `ns-cli` | 46,000 | 17,000 | 21,000 |
| `ns-analyzer` | 22,000 | 8,000 | 10,000 |
| `xtask` | 19,000 | 9,000 | 7,000 |
| `ns-memory` | 10,000 | 3,000 | 4,000 |
| `ns-assembler` | 9,000 | 3,000 | 3,000 |
| `ns-tooling` | 500 | 200 | 150 |

Files that are not test files, by length, their own test modules included:

| File | Lines |
|---|---|
| `crates/ns-runtime/src/heap.rs`, some 16,400 before its tests | 27,458 |
| `crates/ns-runtime/src/jit/mod.rs` | 16,783 |
| `crates/ns-runtime/src/jit/macro_assembler.rs` | 8,478 |
| `crates/ns-runtime/src/compiler/lower.rs` | 8,214 |
| `crates/ns-runtime/src/jit/optimizing/build.rs` | 7,325 |
| `crates/ns-syntax/src/parser/declaration.rs` | 6,678 |
| `crates/ns-runtime/src/image/decode.rs` | 6,435 |
| `crates/ns-runtime/src/jit/optimizing/represent.rs` | 6,026 |
| `crates/ns-runtime/src/interpreter/inline_cache.rs` | 5,754 |
| `crates/ns-runtime/src/interpreter/install.rs` | 5,750 |
| `crates/ns-runtime/src/interpreter/mod.rs` | 5,281 |
| `crates/ns-cli/src/mcp/trace_tools.rs` | 5,119 |

27 such files are longer than 3,000 lines. The longest test files are
`crates/ns-runtime/tests/image.rs` with 23,302, `tests/debugger.rs` with 21,838
and `tests/jit.rs` with 17,486 lines.

### Why

The code grew feature by feature, and each branch put its part where the
mechanism already lay. A file of many subjects is slower to find one's way in,
its parts reach into each other unseen, and two pieces of work in it get into
each other's way. No duplicate was searched for yet, so how much the code can
shrink is not known.
