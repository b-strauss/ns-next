---
title: "The stress run COLLECT_HEAP takes far longer than in November"
kind: investigation
areas: [tooling, memory]
priority: P2
status: open
opened: 2026-12-22
origin: "The nightly stress run of 2026-12-22, looked at while the plan of steps 3 to 7 of standing optimized frames was prepared"
related: [457]
---

### What is slow or unexplained

The nightly suite under `NS_NEXT_STRESS_COLLECT_HEAP`, both lowerings, grew from
about half an hour to one hour and more, and on 2026-12-22 the Linux job
reached its limit of 100 minutes with 6,723 of 6,829 tests run. The part of
its log that was read shows passes only. Why it grew, and why Linux took
twice as long that night as three nights before, is unknown.

### Measurement

The job's whole length in minutes, from GitHub's records; shared runners,
one run each, so a single figure can be off by much:

| Run | Commit | Linux | Windows | macOS |
|---|---|---|---|---|
| 2026-11-30, PR #14 | -- | 33 | 34 | 25 |
| 2026-12-18 | 09208d89 | 50 | 72 | 64 |
| 2026-12-19 | 09208d89 | 50 | 52 | 57 |
| 2026-12-22 | 2afac108 | over 100 | 54 | 66 |

The runs of 2026-12-18 and 2026-12-19 are of one commit, and Windows
differs between them by 20 minutes.

### Proposal or hypotheses

None is tested:

- the suite grew by tests that collect much, which the lengths by test in
  the logs of two nights would show;
- a change to the runtime made a collection or the mode's checks slower;
- the Linux runner of that night was slow, which a second run would show.

The nightly run is two jobs a platform, `stress COLLECT_HEAP 1/2` and `2/2`,
each half the suite (decided with the user on 2026-12-22), which hides the
growth and does not explain it. A job's length in the table is of the
whole suite; a half's is not comparable with it.

### Where

- `.github/workflows/stress.yml`; `xtask/src/main.rs`,
  `STRESS_RUNS_IN_PARTS` and `STRESS_SUITE_SECONDS`
- [README.md](../design/README.md), "The gates in the CI"
