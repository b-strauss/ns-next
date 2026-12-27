---
title: "The eighteen stress modes run one by one, partly overlap, and their names say little of what each does"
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
nobody has asked since which of them still need a run of their own. The user
wants them consolidated: which are needed, which can run together and save
time, which are worth a run alone, and names that say at first sight what each
does, two words where one is too few.

**The runs repeat one another.** `DEOPT`, `INVALIDATE`, `SWITCH` and `LEAVE`
each switch `OPTIMIZE` on as well, so five runs optimize every body early. The
run without the JIT, which stresses nothing, takes about as long as six of
the modes: for those the time is the suite's, not the mode's, and a mode run
together with another saves nearly a whole run. The jobs of the pull request's
run of 2026-12-27, optimized lowering only, Linux x64, in seconds with
the job's setup; `ZONE` and `COLLECT` were still running and are left out:

| Mode | Seconds | Mode | Seconds |
|---|---|---|---|
| SCAVENGE | 1207 | BREAKPOINTS | 424 |
| MOVES | 939 | CACHES | 404 |
| PAUSE | 861 | JIT | 403 |
| STEP | 860 | WIDE | 381 |
| SWITCH | 626 | EXIT | 371 |
| OPTIMIZE | 560 | NO_JIT | 363 |
| LEAVE | 550 | SUSPEND | 360 |
| INVALIDATE | 498 | INSTALL | 319 |
| DEOPT | 481 | | |

**One mode alone misses defects.** ZONE with INVALIDATE failed in 16 of 91
goldens where each alone passed: a compaction left a stale code address
(found 2026-12-27, fixed on that branch), one of the 16 with a wrong output at
exit status 0. These goldens run under the two together in a job of their own
since. [Issue 68](0068-no-gate-runs-the-stress-modes-in-pairs.md) has
three more defects only pairs showed.

**The names.** `MOVES`, `CACHES`, `ZONE`, `WIDE`, `EXIT` or `INSTALL` name a
thing, not what is done to it; `EXIT`, `LEAVE` and `DEOPT` all sound like
leaving machine code, and `JIT` does not say that every body is compiled at its
first entry.

### Proposal

Three questions, answered in this order; nothing of it is decided:

1. **What does each mode find that no other does?** For each, the mechanism it
   forces, the rules of the table of detectors it is named for, and the defects
   it found (the `fix:` commits that name it). A mode whose occasions another
   run already meets is dropped; `OPTIMIZE`, which four others include, is the
   first to ask about.
2. **Which modes run together?** A combined run must still give each mode its
   occasions: one mode can take another's away, as INVALIDATE takes frames out
   of code a test expects them in. `stress_hold_tests.rs` counts how often a
   mode acts and can say so of a combination. Whether a combination finds
   what its parts find is shown by undoing known fixes and seeing it fail.
   Against the time saved stands the diagnosis: a failure under several modes
   does not say which one it needs, so each mode stays switchable alone, and
   some may run alone only at night.
3. **What are they called?** Two words, a verb and what it acts on, or where it
   acts. A first draft:

| Today | Draft | What it does |
|---|---|---|
| MOVES | MOVE_OBJECTS | moves every object at safepoints |
| COLLECT | COLLECT_FULLY | a full collection at safepoints |
| SCAVENGE | SCAVENGE_NURSERY | a scavenge at safepoints |
| SUSPEND | SUSPEND_FRAMES | suspends every activation at safepoints |
| CACHES | CLEAR_CACHES | vacates every inline cache at safepoints |
| INSTALL | CHECK_INSTALLS | checks every cache after an install |
| WIDE | WIDE_INSTRUCTIONS | every instruction in its wide form |
| JIT | COMPILE_AT_ENTRY | compiles a body at its first entry |
| EXIT | EXIT_AT_POLLS | every poll of machine code exits |
| ZONE | COMPACT_CODE | compacts the code zone at safepoints |
| OPTIMIZE | OPTIMIZE_EARLY | optimizes a body as soon as it can be |
| DEOPT | DEOPTIMIZE_OFTEN | optimized code exits at every n-th point |
| INVALIDATE | FREE_COPIES | frees optimized copies while they run |
| SWITCH | SWITCH_AT_LOOPS | switches into optimized code at loops |
| LEAVE | LEAVE_AT_RETURN | standing frames leave at their return |
| PAUSE | DEBUGGER_PAUSE | stops and reads the stack at safepoints |
| STEP | DEBUGGER_STEP | takes debugger steps at safepoints |
| BREAKPOINTS | PATCH_STATEMENTS | a breakpoint at every statement |

A new name replaces the old one everywhere at once, the variable
`NS_NEXT_STRESS_<NAME>` included; no old name is kept beside it.

### Where

- `xtask/src/main.rs`, `STRESS_MODES`, `STRESS_SUITE_SECONDS`
- `crates/ns-runtime/src/interpreter/safepoint.rs`, `StressModes`;
  `crates/ns-runtime/src/interpreter/stress_hold_tests.rs`
- `.github/workflows/tests.yml`, `.github/workflows/stress.yml`
- [README.md](../design/README.md), "Gates", "The gates in the CI"
- the table of detectors in `docs/spec/vm-invariants.md`
