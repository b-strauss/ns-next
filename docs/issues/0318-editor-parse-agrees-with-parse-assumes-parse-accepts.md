---
title: "`the_editor_parse_agrees_with_parse` assumes `parse` accepts no module with a warning"
kind: code-quality
areas: [analyzer]
priority: P3
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What to do

`the_editor_parse_agrees_with_parse` asserts that the editor parse has no diagnostics at all; it is to filter by severity once a warning exists.

### Where

`crates/ns-analyzer/tests/corpus.rs`, `the_editor_parse_agrees_with_parse`.

### Why

Today `ns-syntax` raises no warning (`Severity::Warning` is declared and unused), so the assumption holds; the first parse warning would make the test fail on a module both parses accept.
