---
title: "A loop's head whose entry cannot restore a value takes no frame in"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-08
origin: "Road step 9's third stage, inlining, 2026-11-08"
---

### What is slow or unexplained

A frame enters optimized code at a loop's head from the interpreter, by an entry
that reads every value the code reads from the head on from a frame word the
leftover analysis leaves to the frame there, or from a constant's word
(`optimizing::metadata`'s `head_restores`). A value bound only to registers the
analysis taints at the loop's head, and no constant, has no such source: the
compile gives that head no entry, so that a loop that runs in baseline code or
the interpreter never switches into the copy there, and a frame that leaves the
copy, as for a debugger's stop, goes on in baseline code until its loop ends. A
frame that stands through a safepoint needs no entry.

### Measurement

Among `ns-runtime`'s tests only graphs built by hand compile one.

### Proposal or hypotheses

A value the copy loads across the back edge without the interpreter holding
it -- a receiver or a field load hoisted out of the loop -- would, and is
rebuilt only once a rule shows that no store between the load and the poll wrote
the field.

### Where

`optimizing::metadata`'s `head_restores`;
[execution.md](../design/execution.md), "Back into optimized code after an
exit", "On-stack replacement into optimized code".
