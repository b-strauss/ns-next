---
title: "One pair of stress modes alone runs in a gate, over some of the goldens"
kind: missing-test
areas: [tooling, jit]
priority: P2
status: closed
opened: 2026-11-06
closed: 2026-12-28
resolution: "The stress runs set several modes at once over the whole suite; each defect named here is found by one or by a test"
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
related: [67, 457]
---

### What to do

Failures that no mode shows alone are found only where a gate runs several modes
at once. The seven stress runs do so over the whole suite and both lowerings
([README.md](../design/README.md), "Gates"); whether each defect below shows in
one of them is to be shown by putting it back.

`COMPACT_CODE` with `OPTIMIZE_EARLY` or `FORCE_DEOPTS` had failed on `master`,
unnoticed, until speculation's runs of the pairs found it: a refused call to a
callee a compaction freed abandoned its caller, the deopt countdown's rotation
locked in step with a long activation, and the allocation's verification ran
cubic in a body's size (`729b4eac`, `fbc56be0`, `168f4403`).

`COMPACT_CODE` with `DISCARD_OPTIMIZED` had shown a stale code address after a
compaction that neither mode showed (`8e8b4a0a`): with that defect put back by
hand, 14 of the 91 goldens of `goldens/runtime/jit` and
`goldens/runtime/optimizer` fail under the two, one of them with a wrong output
at exit status 0, and none under either alone (2026-12-27).

**What `moving-code` covers.** It sets `COMPACT_CODE`, `DISCARD_OPTIMIZED` and
`FORCE_DEOPTS`, which implies `OPTIMIZE_EARLY`, beside the three modes that move
objects, so that every pair named here is on in it.

Which modes run together at all is
[issue 457](0457-eighteen-stress-modes-overlap-and-their-names-say-little.md)'s
question.

### Where

`xtask/src/stress.rs` (`STRESS_RUNS`);
`.github/workflows/tests.yml`, `.github/workflows/stress.yml`;
[README.md](../design/README.md), "Gates".

### Why

Three defects in the pairs lay unnoticed on `master`, and a fourth on a branch,
until a run by hand found them.

### Resolution

The seven stress runs of `xtask/src/stress.rs` (`STRESS_RUNS`) set several modes
at once over the whole suite, on every pull request that changes the runtime and
every night `master` changed. Every pair named here is on in `moving-code`. The
defects, on the branch `feature/standing-frames`, pull request 31, 2026-12-28:

- The stale code address (`8e8b4a0a`), put back, fails 56 tests under
  `moving-code`, thin from seed 7.
- The refused call that abandoned its caller (`729b4eac`), put back, fails
  `a_caller_of_callees_never_compiled_is_not_abandoned` with no mode set, so at
  every commit. `moving-code` passes with it: an abandoned body runs
  interpreted, which costs time and changes no result.
- The countdown's rotation (`fbc56be0`) and the verification cubic in a body's
  size (`168f4403`) were defects of a stress mode and of a debug build's check,
  not of the runtime. They were not put back. That every mode still acts beside
  the others of its run is held by
  `every_mode_of_a_stress_run_acts_beside_the_others`, and a check that slow
  would show in a run's length.

Any other pair runs by hand: `cargo xtask gates stress --only
"stress <MODE>+<MODE>"`, or the form of `stress.yml`.
[README.md](../design/README.md), "Gates", has the runs and what they find.

### Rationale

Eighteen modes have 153 pairs, too many for a run each. A run of several modes
covers the pairs among them for little more than the time of one, since most of
it is the suite's own
([issue 457](0457-eighteen-stress-modes-overlap-and-their-names-say-little.md)).
Two modes that share no run are tested together by none, `COMPACT_CODE` with
`REENTER_LOOPS` for one; no defect has needed such a pair so far.
