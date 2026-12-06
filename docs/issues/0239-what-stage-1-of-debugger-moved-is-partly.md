---
title: "What stage 1 of the debugger moved is partly unexplained and partly unmeasured"
kind: investigation
areas: [debugger, interpreter]
priority: P2
status: open
opened: 2026-11-11
origin: "The debugger's stage 1 measurement, 2026-11-11."
---

### What is slow or unexplained

Permute at forty iterations is separated slower after the debugger's stage 1,
unexplained. And the cold path the batch moved into `vm::take_safepoint` was
never timed with safepoints actually requested: an attached debugger with its
defaults was measured with stage 4 and costs nothing measurable ("What stage 4
moved"), but no measured program paused, queued a command or stopped, so what
those cost a running program is unknown, as is the poll's cost inside machine
code beyond what the benchmark programs exercise.

### Measurement

The measurement against `master` (2026-11-11) found no slowdown (-0.61% on the
geometric mean), but Permute at forty iterations is separated slower, +1.4% on a
75 microsecond program (+0.8%, +0.9% and +2.6% by build; +2.0% and not separated
at eight iterations).

### Proposal or hypotheses

A sweep of the zone paddings, which shift its code's layout, would say whether
Permute's is layout. A measurement of a program that pauses, queues commands and
stops would time the cold path.

### Where

`vm::take_safepoint`; [debugger.md](../design/debugger.md), "What stage 1
moved".
