---
title: "A debug build protects no vacated page against generated code's stale loads"
kind: enhancement
areas: [memory, jit]
priority: P3
status: open
opened: 2026-10-03
origin: "Deferred with the user on 2026-10-03, for road step 8 (the baseline JIT)."
---

### Motivation

**A debug build's no-access protection of vacated pages**, for when generated code dereferences addresses itself (road step 8, the baseline JIT). The heap protects no page today: its accessors lend only the words below the old space's top, so a stale offset into the tail a compaction vacated already finds no word, one below the top is caught by the debug build's epoch check, and a word naming the nursery a scavenge vacated reads the debug build's poison. Generated code that loads through base plus handle bypasses the slice, and protecting what a compaction or a scavenge vacates is what turns its stale load into a fault (deferred with the user on 2026-10-03; `ns-memory` already supplies `Protection::NoAccess`). [memory.md](../design/memory.md), "The object space", "The memory layer".

### Where

- [memory.md](../design/memory.md), "The object space", "The memory layer"
- `Protection::NoAccess`
