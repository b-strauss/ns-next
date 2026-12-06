---
title: "About one NBody run in thirty-five is slow since its `do:` block is eliminated"
kind: investigation
areas: [jit]
priority: P2
status: open
opened: 2026-11-08
origin: "Road step 9's third stage's measurement, 2026-11-08, none a wrong answer"
related: [59]
---

### What is slow or unexplained

*NBody's rare slow run*: since NBody's `do:` block is eliminated, about one run
in thirty-five takes 1.01 s or more against 0.93 to 0.96 s; `71f65b83` had none
in seventy. Not found ([execution.md](../design/execution.md), "What inlining
moved").

### Measurement

No slow run has been seen with its statistics: 68 runs with `--jit-statistics`,
none of them slow, gave identical statistics, and the flag changes the code. The
steady-state comparison against Java (2026-11-09) showed no slow NBody run: its
nine `bench` medians lay at 926 to 951 ms
([execution.md](../design/execution.md), "Against Java").

### Where

[execution.md](../design/execution.md), "What inlining moved", "Against Java";
`benchmarks/are-we-fast-yet/newspeak/NBody.ns`.
