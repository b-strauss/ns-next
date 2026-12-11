---
title: "`to:do:` and `to:by:do:` are sent, not inlined"
kind: performance
areas: [compiler, library]
priority: P3
status: open
opened: 2026-09-30
origin: "From the core library's loops; Primordial Soup's compiler inlines both. In `docs/OPEN-WORK.md` at the latest since `8ba4be06` (2026-09-30)."
related: [273]
---

### What is slow or unexplained

**Inlining `to:do:` and `to:by:do:`.** Primordial Soup's compiler inlines both
(`:inlineBytecode:`,
`prior-art/primordialsoup/newspeak/KernelForPrimordialSoup.ns:2106`;
`tryInlineToDo:` in `NewspeakCompilation.ns`); ours sends them to `Number`,
whose Newspeak loop costs one activation for the send and a `value:` send and a
block activation per iteration. An inlined form would need a guard on the
receiver and the send as its fallback, as the inlined conditionals have. Whether
to inline is decided by measuring the Are We Fast Yet benchmarks, which loop
with both. It relates to "Between steps 7 and 8, real Newspeak bodies for
`whileTrue:`, `whileFalse:` and `do:`" in [ROADMAP.md](../ROADMAP.md).
[core-library.md](../design/core-library.md), "What exists".

### Where

- [core-library.md](../design/core-library.md), "What exists"
- `prior-art/primordialsoup/newspeak/KernelForPrimordialSoup.ns:2106`
- `NewspeakCompilation.ns`
- [ROADMAP.md](../ROADMAP.md)
