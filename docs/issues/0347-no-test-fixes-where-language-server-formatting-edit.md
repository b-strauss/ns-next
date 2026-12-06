---
title: "No test fixes where the language server's formatting edit ends for a document ending with a line break"
kind: missing-test
areas: [analyzer]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `935b5c4f` (2026-10-12, \"docs: narrow rule 12's continuation rule and record the formatter's open corners\")."
---

### What to do

A test of the end position of the formatting edit for a document ending with a line break, LF and CRLF.

### Where

`crates/ns-tooling/src/lines.rs`, `LineIndex::new`; the analyzer's formatting.

### Why

`LineIndex::new` records a line start after the last break; no test fixes the position the edit ends at.
