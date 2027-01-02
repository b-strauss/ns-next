---
title: "A golden cannot name the stress modes it is written for"
kind: enhancement
areas: [tooling]
priority: P3
status: closed
opened: 2026-11-08
closed: 2026-12-27
resolution: "The key `stress_modes` in a golden's `.toml`, each entry run by a debug build's default suite as `golden::stress::<entry>::<path>`"
origin: "2026-11-08."
related: [457]
---

### Motivation

**A golden cannot name the stress modes it is written for** (2026-11-08). Only a
directory binds a mode today: every golden under `goldens/runtime/optimizer/`
runs a second time in a debug build as `golden::optimizer::<name>` with
`NS_NEXT_STRESS_OPTIMIZE_EARLY=1` ([README.md](../design/README.md), "The
goldens"); every other mode reaches a golden only through the stress runs of a
pull request and of the night.

### Proposal

A golden written for a mode -- an exit inside an inlined scope for
`FORCE_DEOPTS`, a freed copy for `DISCARD_OPTIMIZED`, a moved frame for
`MOVE_OBJECTS` -- should say so in its `.toml` (a key such as `stress_modes =
["FORCE_DEOPTS", "DISCARD_OPTIMIZED"]`), and the default suite in a debug build
should run it under each mode it names, so that a defect in the very scenario it
pins is found at the commit, not at the batch's end, and which golden pins which
mode is recorded rather than left to comments. It adds to the `stress` gate's
run of every golden under every mode, never replaces it: most defects the modes
found were in code not written with that mode in mind (24 `fix:` commits name a
mode, a lower bound, since a defect found during a feature is fixed in its own
commit). There is no opt-out key: a golden's outcome is the same under every
mode, and a mode that makes its scenario impossible still checks its output. The
directory rule then goes: each of the 33 goldens under
`goldens/runtime/optimizer/` names `OPTIMIZE_EARLY` (several also `FORCE_DEOPTS`
or `DISCARD_OPTIMIZED`), `crates/ns-cli/tests/run_goldens.rs` drops its prefix
test, and a test holds every golden under that directory to naming
`OPTIMIZE_EARLY`, so that a new one cannot lose the run by forgetting the key.

### Where

- [README.md](../design/README.md), "The goldens"
- `goldens/runtime/optimizer/`
- `golden::optimizer::<name>`
- `.toml`
- `crates/ns-cli/tests/run_goldens.rs`

### Resolution

A golden's `.toml` takes the key `stress_modes`, a list whose entries are each a
mode or several joined by `+`, all on at once. In a debug build the default
suite runs the golden once more for each entry, as
`golden::stress::<entry>::<path>`, under the optimized lowering and against the
outcome already recorded (`crates/ns-cli/tests/run_goldens.rs`,
`matches_under_stress`; the entry's form is `StressEntry` in
`crates/ns-cli/tests/common/mod.rs`). An unknown mode, a mode twice in an entry,
two entries that switch on the same modes, an implied one included, an empty
entry and a key without entries are refused with the file's name.

- An entry's run fails and names the mode where one of its modes never acted. It
  reads the counts from `ns-next run --stress-statistics`, a hidden option a
  release build refuses, which prints `Interpreter::stress_count` for each mode
  the environment switches on. A mode of machine code is excused where that line
  says that the process had none.
- Under a stress mode of the environment, or without the JIT, only entries of
  `OPTIMIZE_EARLY` alone run, and none where that mode is on or implied, so that
  the stress runs hold what they held.
- The directory rule and `golden::optimizer` are gone. Each of the 56 goldens
  under `goldens/runtime/optimizer/` names `OPTIMIZE_EARLY`, held by
  `every_golden_of_the_optimizer_names_optimize_early`. With the goldens
  elsewhere, 90 name 109 entries, 53 more runs than before, which are about
  22 seconds of work spread over the suite's threads: the sum of the 53 tests'
  times in one run of the commit gate, 2026-12-28.

Built on the branch `feature/standing-frames`, pull request 31. The section "The
goldens" of [README.md](../design/README.md) describes the key.

### Rationale

- The key stands in the `.toml`, as the issue proposed, since a directory binds
  one mode, and a golden about an exit, a collection or an edit is no less one
  about its own subject. A list of goldens in the harness would be forgotten
  where a golden is renamed.
- Entries of several modes were added to the proposal with the user on
  2026-12-27: what one mode does to the state another leaves shows under neither
  alone, as the stale code address COMPACT_CODE and DISCARD_OPTIMIZED left
  together had shown the same day.
- The mode must have acted, which the proposal did not ask for: a run whose mode
  has nothing to force is green and proves nothing. That kept one golden from
  naming a mode: under REENTER_LOOPS
  `a_float_loop_entered_by_on_stack_replacement` counts 0, its 150,000 switches
  refused as `value-kind` (measured). The cause, traced 2026-12-27: the copy of
  `main:args:`, which inlined the loop, was compiled before one turn of it had
  run, so its additions are SmallInteger paths that trap; the frame holds a
  Float where the check before the switch asks for the SmallInteger such an
  addition answers, though the loop's head itself assumes no kind of the value;
  and a refusal is no trap, so nothing compiles the copy again.
- The modes are set for a child process rather than by
  `Interpreter::set_stress`, since WIDEN_INSTRUCTIONS and EXIT_LOOPS are decided
  per process and a golden runs in a process of its own already.
- There is no key to leave a mode out, as proposed: a golden's outcome is the
  same under every mode.
