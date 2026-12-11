---
title: "How a replaced kernel method would be compiled is undecided"
kind: design-question
areas: [compiler, library]
priority: P3
status: open
opened: 2026-09-28
origin: "Road step 5b2a, the MirrorBuilder"
related: [9]
---

### The question

**How a replaced kernel method is compiled.** Its primitive-method mark and
`SendMirror` rest on `Binding::MirrorSend`, which only shipped source gets;
recording it for an edit would hand the edit the whole Rust boundary.

### Options

None is written down yet; recording `Binding::MirrorSend` for an edit is ruled
out by the VM mirror's locks (`r[vm.mirror.binding-only-in-shipped-resolution]`,
`r[vm.mirror.shipped-mixins-never-edited]`).

### What decides it

Road step 5b2a refuses every edit to a shipped mixin, so the question stays open
until editing kernel methods is offered.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md)
- [core-library.md](../design/core-library.md), "The VM mirror is the whole
  Rust boundary"
- `Binding::MirrorSend`, `Instruction::SendMirror`
