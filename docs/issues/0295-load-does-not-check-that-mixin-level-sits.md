---
title: "Load does not check that a mixin level sits directly above a class of its applying row"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-09-28
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
related: [469]
---

### What happens

Load does not check that a mixin level sits directly above a class of its
applying row; the run-time arity guard turns a crafted mismatch into a Newspeak
error.

### What should happen

The decoder refuses the image.

### Where

`crates/ns-runtime/src/image/`; [image-format.md](../design/image-format.md).
