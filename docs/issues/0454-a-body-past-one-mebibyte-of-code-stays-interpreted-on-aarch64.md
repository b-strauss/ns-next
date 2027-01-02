---
title: "A body past one mebibyte of machine code stays interpreted on AArch64"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-12-26
origin: "A test of `feature/standing-frames` that failed on macOS on Apple silicon, 2026-12-26; filed at the user's word"
related: [11, 24]
---

### What is slow or unexplained

On AArch64 a conditional branch is one `b.cond`, which reaches 1 MiB either way,
and so do `adr` and a `ldr` literal, by which code reaches its body's data
words. A longer body fails to assemble (`AssemblyError::BranchOutOfReach`) and
is refused for good: it runs interpreted, however often it is entered. Its
result is right. On x64 a branch reaches the whole zone.

The limit is lower than it sounds. A baseline body holds about 920 bytes for
each statement `sum:: sum + (value max: sum).`, two sends and an assignment, so
that some 1,100 such statements are the most a method can have. Hand-written
methods do not come near it; generated ones, a parser's tables or a long list
of data built in one method, can.

### Measurement

The lean baseline code of one method, assembled by both encoders on one host
(2026-12-26, `448bd9b0`):

| Body | x64, bytes | AArch64, bytes |
|---|---|---|
| 500 statements | not taken | 452,800 |
| 1,000 statements | 1,099,776 | 916,160 |
| 2,000 statements | 2,198,784 | refused |
| 2,000 slots with initializers | 2,389,632 | refused |
| 20,000 locals | 1,821,440 | refused |

How much slower a program with such a method runs is not measured.

### Proposal or hypotheses

- **Every conditional branch as an inverted `b.cond` over a `b`** was decided
  against with the user on 2026-11-03: each forward check on the hot path would
  become a taken branch, in every body.
- **A longer form only where the target is too far.** The assembler sizes a
  branch in one pass and does not know a forward target's distance yet. V8
  keeps the one instruction and, before the oldest open branch runs out of
  reach, places *veneers* in the code, each an unconditional `b` that such a
  branch goes to instead (`Assembler::EmitVeneers`,
  `src/codegen/arm64/assembler-arm64.cc`). Bodies under 1 MiB stay as they are.
  An alternative is a second assembly with the long form, once the first
  answered `BranchOutOfReach`.
- **References to data words** need the same: `adrp` with an `add` or a load
  where the word is too far, or the words placed nearer.
- **HotSpot avoids the question**: it compiles no method of more than 8,000
  bytes of bytecode (`HugeMethodLimit`, `DontCompileHugeMethods`).

Less code a send would raise the limit and help every body.

### Where

- `crates/ns-assembler/src/aarch64.rs` (`encode_branch`, `address`),
  `Assembler::finish` in `crates/ns-assembler/src/lib.rs`
- `the_deepest_leaves_fit_the_room_an_entry_checks_for` (`jit/mod.rs`), whose
  bodies are shorter on AArch64 for this reason
- [execution.md](../design/execution.md), "The foundation and the one extension
  point"
