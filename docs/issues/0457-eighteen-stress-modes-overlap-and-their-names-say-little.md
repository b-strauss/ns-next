---
title: "The eighteen stress modes run one by one and partly overlap"
kind: enhancement
areas: [tooling, jit, memory, debugger]
priority: P2
status: open
opened: 2026-12-27
origin: "The user, 2026-12-27, while a stress run of the pull request of standing optimized frames was looked at"
related: [68, 131, 391, 446]
---

### Motivation

Every stress mode runs the whole suite alone, and a further run does so without
the JIT. The modes came one at a time, each with the mechanism it tests, and
nobody had asked since which of them still need a run of their own. The user
wants them consolidated: run together where that saves time and gives every
mode its occasions, each still switchable alone.

**The runs repeat one another.** `FORCE_DEOPTS`, `DISCARD_OPTIMIZED`,
`REENTER_LOOPS` and `LEAVE_CALLERS` each switch `OPTIMIZE_EARLY` on as well, so
five runs optimize every body early. The run without the JIT, which stresses
nothing, takes about as long as six of the modes: for those the time is the
suite's, not the mode's, and a mode run together with another saves nearly a
whole run. The jobs of the pull request's run of 2026-12-27, optimized lowering
only, Linux x64, in seconds with the job's setup; `COMPACT_CODE` and
`COLLECT_HEAP` were still running and are left out:

| Mode | Seconds | Mode | Seconds |
|---|---|---|---|
| COLLECT_NURSERY | 1207 | PATCH_STATEMENTS | 424 |
| MOVE_OBJECTS | 939 | CLEAR_CACHES | 404 |
| PAUSE_DEBUGGER | 861 | COMPILE_EARLY | 403 |
| STEP_DEBUGGER | 860 | WIDEN_INSTRUCTIONS | 381 |
| REENTER_LOOPS | 626 | EXIT_LOOPS | 371 |
| OPTIMIZE_EARLY | 560 | NO_JIT | 363 |
| LEAVE_CALLERS | 550 | SUSPEND_FRAMES | 360 |
| DISCARD_OPTIMIZED | 498 | VERIFY_CACHES | 319 |
| FORCE_DEOPTS | 481 | | |

**One mode alone misses defects.** COMPACT_CODE with DISCARD_OPTIMIZED failed
in 16 of 91 goldens where each alone passed: a compaction left a stale code
address (found 2026-12-27, fixed on that branch), one of the 16 with a wrong
output at exit status 0. These goldens run under the two together in a job of
their own since. [Issue 68](0068-no-gate-runs-the-stress-modes-in-pairs.md) has
three more defects only pairs showed.

### Proposal

**The names** say what each mode does, two words, a verb and what it acts on
(decided with the user on 2026-12-27). A debug build refuses a variable
`NS_NEXT_STRESS_<NAME>` whose name is not among them:

| Mode | What it does |
|---|---|
| MOVE_OBJECTS | moves every object at safepoints |
| COLLECT_HEAP | a full collection at safepoints |
| COLLECT_NURSERY | a scavenge at safepoints |
| SUSPEND_FRAMES | suspends every activation at safepoints |
| CLEAR_CACHES | vacates every inline cache at safepoints |
| VERIFY_CACHES | checks every cache after an install |
| WIDEN_INSTRUCTIONS | every instruction in its wide form |
| COMPILE_EARLY | compiles a body at its first entry |
| EXIT_LOOPS | every poll of machine code exits |
| COMPACT_CODE | compacts the code zone at safepoints |
| OPTIMIZE_EARLY | optimizes a body as soon as it can be |
| FORCE_DEOPTS | optimized code exits at every n-th point |
| DISCARD_OPTIMIZED | frees optimized copies while they run |
| REENTER_LOOPS | switches into optimized code at loops |
| LEAVE_CALLERS | standing frames leave at their return |
| PAUSE_DEBUGGER | stops and reads the stack at safepoints |
| STEP_DEBUGGER | takes debugger steps at safepoints |
| PATCH_STATEMENTS | a breakpoint at every statement |

**The runs** are to become seven, each a set of modes (decided with the user on
2026-12-27), "heap" being MOVE_OBJECTS, COLLECT_HEAP and COLLECT_NURSERY:

| Run | Modes | Lowerings |
|---|---|---|
| `moving-code` | heap, COMPACT_CODE, DISCARD_OPTIMIZED, FORCE_DEOPTS, LEAVE_CALLERS, WIDEN_INSTRUCTIONS, VERIFY_CACHES | both |
| `suspended-frames` | heap, SUSPEND_FRAMES, OPTIMIZE_EARLY | both |
| `debugger-pauses` | PAUSE_DEBUGGER, OPTIMIZE_EARLY | both |
| `debugger-steps` | STEP_DEBUGGER; CLEAR_CACHES in the optimized half | both |
| `patched-code` | PATCH_STATEMENTS, WIDEN_INSTRUCTIONS | both |
| `tier-changes` | REENTER_LOOPS, FORCE_DEOPTS, EXIT_LOOPS, COMPILE_EARLY | optimized |
| `interpreter-only` | `NS_NEXT_NO_JIT`, VERIFY_CACHES | both |

A combined run must still give each mode its occasions: one mode can take
another's away, as DISCARD_OPTIMIZED takes frames out of code a test expects
them in. `stress_hold_tests.rs` counts how often a mode acts and is to say so
of each run. Against the time saved stands the diagnosis: a failure under
several modes does not say which one it needs, so each mode stays switchable
alone.

### Where

- `xtask/src/main.rs`, `STRESS_MODES`, `STRESS_SUITE_SECONDS`
- `crates/ns-runtime/src/stress.rs`, `STRESS_MODES` and the refusal
- `crates/ns-runtime/src/interpreter/safepoint.rs`, `StressModes`;
  `crates/ns-runtime/src/interpreter/stress_hold_tests.rs`
- `.github/workflows/tests.yml`, `.github/workflows/stress.yml`
- [README.md](../design/README.md), "Gates", "The gates in the CI"
- the table of detectors in `docs/spec/vm-invariants.md`
