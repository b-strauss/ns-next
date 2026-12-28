---
title: "One pair of stress modes alone runs in a gate, over some of the goldens"
kind: missing-test
areas: [tooling, jit]
priority: P2
status: open
opened: 2026-11-06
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
