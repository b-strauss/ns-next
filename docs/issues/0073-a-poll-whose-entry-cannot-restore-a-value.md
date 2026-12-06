---
title: "A poll whose entry cannot restore a value keeps the full exit"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage, inlining, 2026-11-08"
---

### What is slow or unexplained

A frame of optimized code that left at a poll goes back in at the poll's entry,
which reads every value the code reads past the poll back from a frame word the
leftover analysis leaves to the frame there, or from a constant's word
(`optimizing::metadata`'s `poll_restores`). A value read past the poll that is
bound only to registers the analysis taints at the loop's head, and no constant,
has no such source: the compile gives that poll no entry, and every scavenge
sends the frame on in baseline code until its next push
(`JitStatistics::polls_without_an_entry`).

### Measurement

Among `ns-runtime`'s tests only graphs built by hand compile one.

### Proposal or hypotheses

A value the copy loads across the back edge without the interpreter holding
it -- a receiver or a field load hoisted out of the loop -- would, and is
rebuilt only once a rule shows that no store between the load and the poll wrote
the field.

### Where

`optimizing::metadata`'s `poll_restores`;
`JitStatistics::polls_without_an_entry`; [execution.md](../design/execution.md),
"Back into optimized code at a poll".
