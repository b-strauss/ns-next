---
title: "`vm::run`'s growth from the `fast_path` arm and the looping `vm::unwind` was never timed on its own"
kind: investigation
areas: [interpreter]
priority: P3
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What is slow or unexplained

`vm::run`'s growth from the `fast_path` arm and from `vm::unwind` becoming a
loop (6,486 to 6,561 instructions) was never timed on its own.

### Where

`vm::run`, `vm::unwind`.

Design record: [execution.md](../design/execution.md), the section that measured
the `fast_path` arm.
