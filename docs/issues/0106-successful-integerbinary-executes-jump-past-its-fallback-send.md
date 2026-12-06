---
title: "A successful `IntegerBinary` executes a `Jump` past its fallback send"
kind: performance
areas: [compiler, interpreter]
priority: P3
status: open
opened: 2026-09-28
origin: "From the compiler's arithmetic inlining; planned in `compiler.md`, \"Planned: inverting the branch sense to drop the `Jump`\". In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
---

### What is slow or unexplained

**`IntegerBinary` without its `Jump`.** A successful inlined integer operation
executes an unconditional `Jump` past its fallback send
(`compiler/lower.rs:1747`), two dispatches on the hot path. Invert the branch
sense so it jumps on success and falls into the send; that retires instruction
tag 33 and takes the next free tag, 40. [compiler.md](../design/compiler.md),
"Arithmetic inlining".

Checked 2026-12-06: still open -- `lower_integer_binary` (`compiler/lower.rs`,
now about line 3525) emits `IntegerBinary` and then a `Jump` past the fallback
send, no longer at line 1747. Tag 33 is still `OPCODE_INTEGER_BINARY`, and the
next free instruction tag is 53, not 40: 40 to 43 and 46 to 52 have been
assigned since (`OPCODE_SIGNAL_NON_BOOLEAN` 40, `OPCODE_ALLOCATE_INSTANCE` 41,
`OPCODE_INITIALIZE_INSTANCE` 42, `OPCODE_CHECK_APPLIED_CLAUSE` 43, the sends 46
to 49, the initializer instructions 50 to 52), 44 and 45 are retired, and
`image/opcodes.rs` says "Next free number: 53". The proposal below names 53.

### Proposal or hypotheses

**Inverting the branch sense to drop the `Jump`.** An out-of-line fallback block
is not the cheaper form -- it would make `statement_program_counter` ranges
non-contiguous. The cheaper form inverts what `target` means: `IntegerBinary`
would jump to `target` on *success*, landing past the send, and fall through
into the immediately following `SendPublic` when it declines. `vm::run` polls a
safepoint only on a backward jump (`target <= program_counter`), so the forward
jump costs no safepoint, and the hot path becomes one dispatch with no `Jump`
instruction at all. **This requires retiring tag 33 and taking the next free
instruction tag (53 today, per `image/opcodes.rs`) for the changed
instruction**, because the meaning of `target` changes and a stale artifact
would otherwise decode into a different, perfectly valid program and run it
silently (`r[bytecode.wire.tag-assigned-once]`). `patch_target`, `finish`,
`jump_target`, `check_shape` and `no_branch` need no change, because the field
itself is unchanged.

### Where

- [compiler.md](../design/compiler.md), "Arithmetic inlining"
- `compiler/lower.rs:1747`
- `compiler/lower.rs`
- `image/opcodes.rs`
