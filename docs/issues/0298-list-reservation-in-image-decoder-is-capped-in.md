---
title: "A list's reservation in the image decoder is capped in elements, not bytes"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `bba7ac9e` (2026-09-29, \"docs: describe large integers as built\")."
---

### What happens

`reserve_for` caps a capacity at the bytes remaining, not at the bytes its elements need, so a list whose element is larger in memory than on the wire can reserve several times the bytes still unread: the image's roots (`decode_values`, 8 bytes of `Value` a byte in a release build and 16 in a debug one -- the root-list term of the stated bound, [memory.md](../design/memory.md), "The amplification bound of a rejected load"), and, before the graph section, a body's instructions and an instruction's register operands (`decode_registers`), which that bound does not count. The graph's records reserve nothing: every record is filled into its placeholder in place. A decoder table's `Vec` doubling slack is not counted either.

### What should happen

The fix belongs in `reserve_for` itself, for every caller at once: a cap in bytes rather than elements, `count.min(reader.remaining() / size_of::<T>())`, so no reservation exceeds the bytes still unread.

### Where

`crates/ns-runtime/src/image/decode.rs`, `reserve_for`; `r[image.bound.sizing]`, `r[image.bound.linear]`.
