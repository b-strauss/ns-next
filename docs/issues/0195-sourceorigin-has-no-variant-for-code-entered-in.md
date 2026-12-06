---
title: "`SourceOrigin` has no variant for code entered in the debugger"
kind: enhancement
areas: [debugger]
priority: P3
status: open
opened: 2026-10-05
origin: "From `object-model.md`, \"Source retention and provenance\". In `docs/OPEN-WORK.md` at the latest since `515e5aa9` (2026-10-05)."
---

### Motivation

**A `SourceOrigin` for code entered in the debugger.** `SourceOrigin` has
`File(PathBuf)` and `Embedded(String)` (`types.rs`); code entered live wants a
variant of its own. [object-model.md](../design/object-model.md), "Source
retention and provenance".

### Where

- [object-model.md](../design/object-model.md), "Source retention and
  provenance"
- `types.rs`
