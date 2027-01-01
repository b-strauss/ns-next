---
title: "Load does not hold a factory's argument count to its selector"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2027-01-01
origin: "Re-review of the way from machine code into an interpreted callee, 2027-01-01, branch feature/standing-frames; older than the branch, filed on the user's word"
related: [295]
---

### What happens

The decoder refuses a method record whose argument count is not its selector's
arity (`DecodeError::MethodArityMismatch`) and a send whose count is not
(`DecodeError::SendArityMismatch`). A mixin row's factory it checks against the
limit alone (`check_argument_count`), so an image can carry a factory `ma:` that
takes no argument, and it loads.

No wrong result was found. A decoder made to rename a unary factory to `ma:` ran
4,500 sends of it, each raising the error "factory takes 0, got 1": plain,
without the JIT, and under the stress modes `COMPILE_EARLY`,
`INTERPRET_CALLEES` and `COMPACT_CODE`. What keeps it so is the count made at
run time, and for a call from machine code the miss leaf's refusal before it
counts an entry, so that no cell ever names such a factory.

### What should happen

The decoder refuses the image, as it does for a method, with an error that
names the factory's selector, its arity and the count the row gives.
`r[image.verify.mixin-rows]`, which asks it of each method record alone, asks it
of the factory too, with a test.

### Where

- `crates/ns-runtime/src/image/mixins.rs`, where a row's factory is read
- `crates/ns-runtime/src/image/decode.rs`, `MethodArityMismatch`
- [image-format.md](../design/image-format.md), "Verification"
