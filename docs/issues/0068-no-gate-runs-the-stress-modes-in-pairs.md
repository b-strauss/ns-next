---
title: "No gate runs the stress modes in pairs"
kind: missing-test
areas: [tooling, jit]
priority: P2
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
related: [67, 457]
---

### What to do

*Gates*: no gate runs the stress modes in pairs. ZONE with OPTIMIZE or DEOPT had
failed on `master`, unnoticed, until speculation's runs of the pairs found it: a
refused call to a callee a compaction freed abandoned its caller, the deopt
countdown's rotation locked in step with a long activation, and the allocation's
verification ran cubic in a body's size (`729b4eac`, `fbc56be0`, `168f4403`). A
gate of the pairs that touch the optimizer would keep such failures found.

### Where

`xtask/src/main.rs` (the stress group); `.github/workflows/stress.yml`;
[README.md](../design/README.md), "Gates".

### Why

Three defects in the pairs lay unnoticed on `master` until a run by hand found
them.
