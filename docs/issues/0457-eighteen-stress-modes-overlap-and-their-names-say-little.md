---
title: "The eighteen stress modes run one by one and partly overlap"
kind: enhancement
areas: [tooling, jit, memory, debugger]
priority: P2
status: closed
opened: 2026-12-27
closed: 2026-12-28
resolution: "Seven stress runs of several modes each, under new names, thin on a pull request and dense at night"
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

**The runs** are seven, each a set of modes (decided with the user on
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
them in. `stress_hold_tests.rs` counts how often a mode acts and says so of
each run. Against the time saved stands the diagnosis: a failure under
several modes does not say which one it needs, so each mode stays switchable
alone.

### Where

- `xtask/src/stress.rs`, `STRESS_MODES`, `STRESS_RUNS`, `STRESS_RUN_SECONDS`
- `crates/ns-runtime/src/stress/`, `StressMode`, `Stress` and the refusal
- `crates/ns-runtime/src/interpreter/stress_hold_tests.rs`
- `.github/workflows/tests.yml`, `.github/workflows/stress.yml`
- [README.md](../design/README.md), "Gates", "The gates in the CI"
- the table of detectors in `docs/spec/vm-invariants.md`

### Resolution

The names and the runs are the proposal's, on the branch
`feature/standing-frames`, pull request 31.

- `xtask/src/stress.rs` holds the modes, the runs (`STRESS_RUNS`), what each
  leaves out and how they share a machine's threads. `stress` runs them thin
  from the constant seed 7, `stress-nightly` dense from a fresh seed, but for
  the reference half of `moving-code`, which stays thin. `--only "stress <run>"`
  runs one, `--only "stress <MODE>[+<MODE>…]"` any modes, and the form of
  `stress.yml` the same on GitHub.
- A debug build refuses a variable `NS_NEXT_STRESS_<NAME>` with a name that is
  not a mode's.
- That every mode acts beside the others of its run is held by
  `every_mode_of_a_stress_run_acts_beside_the_others`.
- The stress runs leave out what no mode reaches or another gate runs already.
  [README.md](../design/README.md), "The tests a gate leaves out", has the list.

A pull request's stress jobs take 68 to 85 minutes together, both lowerings, the
longest 24, on three runs of 2026-12-28. A job a mode took 212 minutes, the
longest 27, the optimized lowering alone. A night's seven on Linux x64 take 129
instead of 314 minutes, the archive's job not counted, the longest 38 instead of
66. All seven at once take 376 s on the development machine, against 561.

Five defects put back one at a time are each found by the run meant for them,
thin from seed 7. [README.md](../design/README.md), "Gates", has the table, and
"The gates in the CI" each run's length.

[Issue 131](0131-stress-gate-takes-about-561-s-on-development.md) keeps the
gate's time on the development machine.

### Rationale

- Several modes in one run cost little more than one, since most of a run's time
  is the suite's own, and what goes wrong between two of them shows: a stale
  code address after a compaction failed 56 tests under `moving-code` and none
  of the goldens under `COMPACT_CODE` or `DISCARD_OPTIMIZED` alone.
- Thin pacing and a constant seed on a pull request (decided with the user on
  2026-12-27): a check that fails there was broken by the change it runs over. A
  fresh seed at night looks at other safepoints every time.
- Dense compactions under the reference lowering free nearly every body before
  it is optimized, so that `DISCARD_OPTIMIZED` and `FORCE_DEOPTS` had nothing to
  act on. That half therefore runs thin at night too.
- `REENTER_LOOPS` stays out of `moving-code`. With it `LEAVE_CALLERS` acts in
  405 of the 728 golden programs instead of 693, and no defect needed the two
  together. That loops are entered again while code moves is thus tested by no
  run.
- A failure under several modes does not say which one it needs. Each mode stays
  switchable alone for that, and a run prints the line that repeats it.
- No run takes an hour, so none is split into parts.
