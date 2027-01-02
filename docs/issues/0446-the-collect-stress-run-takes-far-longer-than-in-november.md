---
title: "The stress run COLLECT_HEAP takes far longer than in November"
kind: investigation
areas: [tooling, memory]
priority: P2
status: closed
opened: 2026-12-22
closed: 2026-12-28
resolution: "The runner's speed and tests added to the suite; no test became slower by itself"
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

`COLLECT_HEAP` runs beside other modes in the stress runs `moving-code` and
`suspended-frames`, whose lengths are not comparable with the table's, the whole
suite's under the one mode.

### Where

- `.github/workflows/stress.yml`; `xtask/src/stress.rs`, `STRESS_RUNS`
- [README.md](../design/README.md), "The gates in the CI"

### Resolution

Two of the three hypotheses hold, by the lengths of each test in the logs of the
Linux jobs, compared on 2026-12-28. Seconds of tests, summed:

| Night | Commit | Tests | Seconds | Job, minutes |
|---|---|---|---|---|
| 2026-12-07 | cc4ccc9b | 5,176 | 7,925 | 34 |
| 2026-12-10 | b1ab35f7 | 5,348 | 16,805 | 72 |
| 2026-12-16 | 09208d89 | 5,387 | 8,493 | 36 |
| 2026-12-18 | 09208d89 | 5,387 | 11,656 | 49 |
| 2026-12-22 | 2afac108 | 6,723, cut off | 23,612 | 100 |
| 2026-12-23 | 8aea1792 | 6,879 | 12,431 | 53 |

- **The runner.** The nights of 2026-12-16 and 2026-12-18 ran the same tests of
  the same commit, and each test took 1.4 times as long in the second. The 6,723
  tests that ran on 2026-12-22 took 1.94 times as long as the same tests the
  night after, by about the same factor each. On 2026-12-10 the tests took twice
  as long as on 2026-12-16, the compiler's and the optimizer's analyses, which
  run no program, 1.3 to 1.6 times. No commit between the two touched the
  collector, and the other Linux jobs of that night were not slow, so it was
  most likely that job's machine, whose hardware its log does not name. The
  Windows job of 2026-12-10 took 1.4 times as long per test as on 2026-12-16
  too, so 2026-12-16 may as well have been a fast night.
- **Tests added.** The converted goldens, added between 2026-12-18 and
  2026-12-22, took 3,534 s of the 12,431 on 2026-12-23. What was added between
  2026-12-07 and 2026-12-16 took 2,061 s, the generated number arithmetic a
  third of it.
- **No slowdown of the runtime shows** under the mode: the tests both nights
  have took 7,916 s on 2026-12-07 and 6,432 on 2026-12-16, and by the factor
  of 1.4 about 9,000 on 2026-12-18. The runners differ by more than that, so
  the logs bound a slowdown and do not rule out a small one.

No job runs the suite under `COLLECT_HEAP` alone any more. The stress runs leave
the converted goldens out, and the two that set the mode, `moving-code` and
`suspended-frames`, took 38 and 35 minutes on Linux x64 on 2026-12-28
([README.md](../design/README.md), "The gates in the CI").

### Rationale

The same tests differ between two nights by up to 1.94 times, by the runner
alone, and the tests added explain more of the job's growth, so nothing points
at the collector. A job's timeout is about three times its measured length,
which allows for a runner half as fast.
