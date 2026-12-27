---
title: "What the reclamation of ids costs a full collection is unmeasured"
kind: investigation
areas: [memory]
priority: P3
status: open
opened: 2026-10-20
origin: "Noted 2026-10-20."
related: [414]
---

### What is slow or unexplained

`drain_marking` gained one match arm that records the ids a class object, a
closure and a frame name (`GatheredIds`), and `Mutator::reclaim_ids` walks every
table once per full collection; a superseded version only the table holds has
its bodies decoded once per collection to ask whether a closure, frame or
activation still runs one (`Heap::drop_superseded`, `image::version_bodies`).

### Measurement

None of it was measured in a release build.

### Proposal or hypotheses

A release measurement of a collection-heavy program
(`NS_NEXT_STRESS_COLLECT_HEAP` is a debug-only stress mode, not a measure)
decides whether any of it shows.

### Where

[object-model.md](../design/object-model.md), "An application has two ids";
[memory.md](../design/memory.md), "Marking".
