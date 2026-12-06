---
title: "The developer tool's stage 2 leaves a leaf-table assertion and a fallback arm loose"
kind: code-quality
areas: [jit, devtool]
priority: P3
status: open
opened: 2026-11-20
origin: "Noted 2026-11-20, in the final review of the developer tool's stage 2."
---

### What to do

- [ ] `Leaf::ALL`'s const assertion (`jit/leaves.rs`) does not catch a leaf
  added after the last one it names, which would compile and be listed as `leaf
  unknown`; tie it to the leaf table's own count. (The item named `Budget`; the
  assertion now names `EntryBudget`, the same shape.)
- [ ] `AlwaysInlined::name` answers `primitive` for a primitive kind no leaf
  takes by a fallback arm rather than an exhaustive one.
- [ ] An `OutOfLine` position may also stand before alignment padding.

Checked 2026-12-06: since `9adbc42f` (2026-12-05) the last leaf is
`EntryBudget`, not `Budget`, and the assertion names it -- `Leaf::EntryBudget as
usize + 1 == Leaf::ALL.len()` (`jit/leaves.rs`) -- so the defect stands with the
name moved: a leaf added after `EntryBudget` and to `table` and `counting_table`
(`[ns_memory::Leaf<Mutator<'gc>>; 21]`) but not to `Leaf::ALL` still compiles
and is listed as `leaf unknown` (`Leaf::name_of`). Tying the assertion to the
table's own length closes it.

### Where

`crates/ns-runtime/src/jit/leaves.rs`; `AlwaysInlined::name`.

### Why

Left in the code by the stage's final review.
