---
title: "The global cache's replacement rule is unmeasured"
kind: investigation
areas: [interpreter]
priority: P3
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

The global cache's replacement rule (least-recently-used groups, on Strongtalk's precedent) is unmeasured; `bench_megamorphic.ns` measures the probe only.

### Proposal or hypotheses

Needs a program with cache pressure.

### Where

[dispatch.md](../design/dispatch.md).
