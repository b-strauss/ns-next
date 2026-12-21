---
title: "Printing diagnostics is quadratic in their number"
kind: performance
areas: [tooling]
priority: P3
status: open
opened: 2026-12-21
origin: "Found by the final review of `feature/newspeaknext-syntax`, 2026-12-21; older than the branch, filed at the user's word"
---

### What is slow or unexplained

`ns-tooling`'s `print_diagnostics` and `print_diagnostics_with_rules`
(`crates/ns-tooling/src/source.rs`) compute each diagnostic's line and
column with `line_column`, which walks the source from its first
character to the diagnostic's offset. A source with many diagnostics is
walked once per diagnostic, so that printing takes time proportional to
the number of diagnostics times the source's length, though `parse`
itself is linear.

### Measurement

The review measured `ns-next-analyzer parse` over a source of 32,000
nested object literals at 41 s in a debug build, almost all of it in
printing; no release build has been measured.

### Proposal or hypotheses

Compute the line starts once per source -- as `ns-tooling`'s `lines.rs`
does for the language server and the DAP agent -- and find each
diagnostic's line by a binary search, or walk the source once over the
diagnostics sorted by offset.

### Where

- `crates/ns-tooling/src/source.rs`, `print_diagnostics`,
  `print_diagnostics_with_rules`, `line_column`
- `crates/ns-tooling/src/lines.rs`
- [README.md](../design/README.md), the crates' layout and `ns-tooling`
