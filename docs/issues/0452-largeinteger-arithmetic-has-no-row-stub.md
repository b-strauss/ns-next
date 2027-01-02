---
title: "`LargeInteger` arithmetic has no row stub"
kind: performance
areas: [jit, library]
priority: P3
status: open
opened: 2026-12-24
origin: "A question of the user's about row stubs, 2026-12-24, during the work on `feature/standing-frames`"
related: [123]
---

### What is slow or unexplained

Machine code computes a `Float` row, a `SmallInteger`'s bit operations and
several other rows in row stubs, without a Rust leaf
(`r[vm.machine.row-stub-as-leaf]`). Every `LargeInteger` row runs its leaf, and
so does a `SmallInteger` sum, difference or product that leaves 61 bits, whose
leaf promotes it. A program whose numbers lie just past that range, 64-bit
hashes or random numbers, calls a leaf at every operation. Unmeasured.

### Proposal or hypotheses

First
[issue 123](0123-largeinteger-arithmetic-copies-its-operands-digits-out.md):
the leaves copy their operands' digits, and removing that helps at every length.
Then measure how often each `largeInteger:` row runs in programs with such
numbers (the trace category `profile`), and what of its time is the call.

What a stub can take, a `LargeInteger` being its 64-bit digits, least
significant first, and its sign in the header:

- `=` and the orderings: the sign, the length, then the digits, no object made;
- `+` and `-`: a loop with carry over the digits;
- an overflowing `SmallInteger` operation: a `LargeInteger` of one digit, or of
  two for a product, made at once;
- `*` of short operands: both architectures compute the 128-bit product of two
  digits.

The result is allocated in eden, as `Array new:` does it
(`MacroAssembler::allocate_nil_array`). Whatever the stub does not take, an
operand past a bounded length, another class, no room in eden, goes on at the
mirror method stub and so to the leaf. A result that fits 61 bits must be a
`SmallInteger` again, and leading zero digits must go
(`r[vm.heap.number-one-representation]`).

Division, the product of long operands and `printString` stay in Rust, where the
computation outweighs the call.

### Where

- `builtins/numbers/large_integer.rs`, `execute_large_integer`
- `jit/targets.rs`, `jit/integer_operations.rs`, `jit/macro_assembler.rs`
- [core-library.md](../design/core-library.md), "Large integers"
- [execution.md](../design/execution.md), "Sends, returns and the exit that
  materializes"
