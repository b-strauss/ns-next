---
title: "`parse_for_editor`'s answer to a source too long for a span has no test"
kind: missing-test
areas: [syntax]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `318e2f84` (2026-10-04, \"fix: bound the editor recovery's work, and take a lazy slot only when it parses cleanly\")."
---

### What to do

A test of `ns_syntax::parse_for_editor`'s answer to a source too long for a span -- an empty module and the one `source_too_long` diagnostic.

### Where

`crates/ns-syntax/`.

### Why

It has none, since it needs a source past 4 GiB.
