---
title: "The book has no chapter on the core library"
kind: specification
areas: [library]
priority: P3
status: open
opened: 2026-11-27
origin: "Noted 2026-11-27, with the VM invariants."
---

### What to do

**The book has no chapter on the core library** (2026-11-27, with the VM invariants). The behaviour of `ByteArray`, its contents and its format, of a symbol's hash, and of `=` and `hash` for numbers across representations, for fractions and for strings has no rule of the first four parts. The invariants that keep it true -- `r[vm.heap.every-mover-realigns]`, `r[vm.heap.byte-array-own-format]`, `r[vm.heap.symbol-hash-from-text]`, `r[vm.heap.number-one-representation]`, `r[vm.heap.fraction-normal-form]` and `r[vm.heap.string-canonical-width]` -- protect the closest rules instead. Whether the book gets a part on the core library is undecided.

### Where

- `r[vm.heap.every-mover-realigns]`
- `r[vm.heap.byte-array-own-format]`
- `r[vm.heap.symbol-hash-from-text]`
- `r[vm.heap.number-one-representation]`
- `r[vm.heap.fraction-normal-form]`
- `r[vm.heap.string-canonical-width]`
