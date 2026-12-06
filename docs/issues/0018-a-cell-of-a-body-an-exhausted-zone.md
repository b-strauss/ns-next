---
title: "A cell of a body an exhausted zone holds calls the miss leaf on every hit"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-01
origin: "What road step 8's stages left to the ones after them, noted in their reviews and measurements, 2026-10-27 to 2026-11-01"
related: [11]
---

### What is slow or unexplained

A compaction points the cells of every body it frees at the miss stub
(`jit/zone.rs`), which is right while the body may compile at its next
due entry. While the zone is exhausted and the body does not fit the
room left (`JitState::may_compile_now`), the miss leaf decides the send,
compiles nothing, refuses the call and writes the miss stub back, so
every hit costs a leaf call and an exit until a retry ends the
exhaustion -- a wait the doubling of the retries lets grow with the run
([execution.md](../design/execution.md), "The code zone").

### Proposal or hypotheses

A stub of its own for such a cell, which refuses the call at once
without the leaf and which the end of the exhaustion rewrites to the
miss stub, would save the leaf call per hit; it is not built, because
those hits are held compiles that pay towards the retry, a stub would
need its own way to count them, and an exhausted zone needs a body that
does not fit in a zone smaller than any measured program's (the default
zone holds 16 MiB; [issue 11](0011-the-code-zones-default-size-of-16-mib.md)). Worth building if a measurement
shows a run that stays exhausted.

### Where

- `crates/ns-runtime/src/jit/zone.rs`, `JitState::may_compile_now`
- [execution.md](../design/execution.md), "The code zone"
