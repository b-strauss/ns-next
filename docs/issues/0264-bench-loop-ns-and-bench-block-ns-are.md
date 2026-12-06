---
title: "`bench_loop.ns` and `bench_block.ns` are 1.4–1.9% slower after removing the re-entries"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-12-06
origin: "The measurement of removing the re-entries; undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

`bench_loop.ns` and `bench_block.ns` are 1.4–1.9% slower after removing the
re-entries.

### Proposal or hypotheses

Code placement suspected, not verified.

### Where

[execution.md](../design/execution.md), "What removing the re-entries moved".
