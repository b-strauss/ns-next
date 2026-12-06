---
title: "`bench_newarg.ns` and `bench_new.ns` are slower without primitive methods, and four instantiating sources after mixin application"
kind: investigation
areas: [interpreter, library]
priority: P2
status: open
opened: 2026-12-06
origin: "The core library's move and mixin application's measurements; undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

`bench_newarg.ns` 2.5% and `bench_new.ns` 2.4% slower without primitive methods, and four instantiating sources +0.5% to +1.4% after mixin application; neither isolated.

### Where

[execution.md](../design/execution.md), "What the core library's move cost" ("What is left unexplained") and "What mixin application cost".
