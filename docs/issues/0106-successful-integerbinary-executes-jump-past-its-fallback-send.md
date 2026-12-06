---
title: "A successful `IntegerBinary` executes a `Jump` past its fallback send"
kind: performance
areas: [compiler, interpreter]
priority: P3
status: open
opened: 2026-12-06
origin: "From the compiler's arithmetic inlining; planned in `compiler.md`, \"Planned: inverting the branch sense to drop the `Jump`\"."
---

### What is slow or unexplained

**`IntegerBinary` without its `Jump`.** A successful inlined integer operation executes an unconditional `Jump` past its fallback send (`compiler/lower.rs:1747`), two dispatches on the hot path. Invert the branch sense so it jumps on success and falls into the send; that retires instruction tag 33 and takes the next free tag, 40. [compiler.md](../design/compiler.md), "Planned: inverting the branch sense to drop the `Jump`".

Checked 2026-12-06: still open -- `lower_integer_binary` (`compiler/lower.rs`, now about line 3525) emits `IntegerBinary` and then a `Jump` past the fallback send, no longer at line 1747. Tag 33 is still `OPCODE_INTEGER_BINARY`, and the next free instruction tag is 53, not 40: 40 to 43 and 46 to 52 have been assigned since (`OPCODE_SIGNAL_NON_BOOLEAN` 40, `OPCODE_ALLOCATE_INSTANCE` 41, `OPCODE_INITIALIZE_INSTANCE` 42, `OPCODE_CHECK_APPLIED_CLAUSE` 43, the sends 46 to 49, the initializer instructions 50 to 52), 44 and 45 are retired, and `image/opcodes.rs` says "Next free number: 53". [compiler.md](../design/compiler.md), "Planned: inverting the branch sense to drop the `Jump`", still names 41.

### Where

- [compiler.md](../design/compiler.md), "Planned: inverting the branch sense to drop the `Jump`"
- `compiler/lower.rs:1747`
- `compiler/lower.rs`
- `image/opcodes.rs`
