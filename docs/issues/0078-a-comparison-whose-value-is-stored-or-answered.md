---
title: "A comparison whose value is stored or answered is made `true` or `false` by a jump"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "Machine-level experiments noted with the user on 2026-11-09, last of all on the road"
related: [77]
---

### What is slow or unexplained

Last of all on the road, once everything before it is done:
machine-level experiments, each measured (noted with the user on
2026-11-09, for future optimization). Small gains, none worth a step of
its own before the structural ones; each needs the encoder form, its
`iced-x86` check, the AArch64 counterpart where one applies, and a
measurement. The encoder today has `move_if` (`cmov`) and
`multiply_checked`, none of these experiments' forms.

**`setcc`/`cmov` for a Boolean result**: a comparison whose value is
stored or answered rather than branched on made `true` or `false`
without a jump; pays only where the comparison predicts badly.

### Proposal or hypotheses

First check what the templates emit for it.

### Where

`move_if` (`crates/ns-assembler/`); the templates (`crates/ns-runtime/src/jit/baseline.rs`).
