---
title: "No fixture lands a wrong inlined-depth correction on a frame with a same-index local"
kind: missing-test
areas: [compiler]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What to do

A fixture where a wrong inlined-depth correction would land on a frame with a
same-index local.

### Where

`crates/ns-runtime/src/compiler/`; `r[vm.activation.outer-reach]`.

### Why

Without it a wrong correction reads another frame's local unseen.
