---
title: "`Object>>==` compares two `LargeInteger`s by identity, two boxed `Float`s by bits"
kind: design-question
areas: [library, interpreter]
priority: P3
status: open
opened: 2026-10-02
origin: "Large integers, 2026-10-02"
related: [124]
---

### The question

**Whether `Object>>==` compares two `LargeInteger`s by state.** The identity
leaf (`builtins/object_class.rs`, `identical`) decides by `ValueKind` first and
compares two boxed `Float`s by their bits, so two allocations of one float are
identical, but two `LargeInteger`s by object identity, so two allocations of one
integer beyond 61 bits are not. A program meets the leaf only by sending
`Object`'s `==` directly: a number reaches `==` through `Value>>==`, which is
`^self = other` and compares by state. Two allocations of one `Fraction` are not
identical to the leaf either. Noted 2026-10-02.

### Options

- A `LargeInteger` pair compares by state in the leaf too, as a value (§3.1.1)
  and as the boxed float does.
- The leaf keeps object identity for a `LargeInteger`.

Whether a `LargeInteger` pair should compare by state in the leaf too is open.
Its counterpart, giving the boxed float's bit identity up so that `==` reads no
heap, is [issue 124](0124-object-reads-heap-for-every-two-distinct-objects.md).
Optimized code rests on that bit identity: it makes a second box of one double
wherever that is cheaper (`r[vm.machine.float-shadow]`), so a leaf that told two
boxes apart would show a program which tier ran it.

### Where

- [core-library.md](../design/core-library.md), "Large integers"
- `builtins/object_class.rs`, `identical`
