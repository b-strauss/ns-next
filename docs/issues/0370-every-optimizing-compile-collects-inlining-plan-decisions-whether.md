---
title: "Every optimizing compile collects the inlining plan's decisions whether or not anything reads them"
kind: performance
areas: [jit, devtool]
priority: P3
status: open
opened: 2026-11-19
origin: "Noted 2026-11-19."
---

### What is slow or unexplained

`optimizing::compile_tree_explained` fills a `PlanDecisions` -- small `Vec`s of the scopes the plan inlined and the callees it declined, and the laid-out scopes and the type-case arms, sorted, that `--print-inlining` lists -- whether the `inlining` category is traced, or the plan printed, or not, and drops it unread when not.

### Proposal or hypotheses

A flag telling the planner to keep its decisions would save the allocation, once per optimization.

### Where

`jit/optimizing/mod.rs`, `compile_tree_explained`; [developer-tool.md](../design/developer-tool.md), "The events and their lines".
