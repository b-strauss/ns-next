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

One pair of stress modes runs in a gate, `COMPACT_CODE` with
`DISCARD_OPTIMIZED`, over the goldens of `goldens/runtime/jit` and
`goldens/runtime/optimizer`. A gate of the other pairs that touch the optimizer,
and of the suite's own tests under a pair, would keep the failures found that no
mode shows alone.

`COMPACT_CODE` with `OPTIMIZE_EARLY` or `FORCE_DEOPTS` had failed on `master`,
unnoticed, until speculation's runs of the pairs found it: a refused call to a
callee a compaction freed abandoned its caller, the deopt countdown's rotation
locked in step with a long activation, and the allocation's verification ran
cubic in a body's size (`729b4eac`, `fbc56be0`, `168f4403`).

**What the gate covers** (decided with the user on 2026-12-27). The step
`goldens under COMPACT_CODE and DISCARD_OPTIMIZED` of the groups `stress` and
`stress-optimized` holds the 91 goldens to their recorded outcomes with both
modes on, in a job of its own: at a pull request under the optimized lowering,
every night under both. The pair had shown a stale code address after a
compaction that neither mode showed (`8e8b4a0a`). Both modes act: under the
optimized lowering every golden meets both, 4,626,729 compactions and 11,764
copies freed over all of them, 12,741,989 stretches left standing in 87. With
that defect put back by hand, 14 of the 91 fail under the pair, one of them with
a wrong output at exit status 0, and none under `COMPACT_CODE` or
`DISCARD_OPTIMIZED` alone.

**What it leaves open:**

- The pairs the three defects above were found in, `COMPACT_CODE` with
  `OPTIMIZE_EARLY` and `COMPACT_CODE` with `FORCE_DEOPTS`. `DISCARD_OPTIMIZED`
  implies `OPTIMIZE_EARLY`, so the first is partly covered; the second is not,
  nor is any pair with a mode that moves objects, `MOVE_OBJECTS`, `COLLECT_HEAP`
  or `COLLECT_NURSERY`. A further pair is a line of `STRESS_PAIRS`
  and of the workflows' `pair:` lists.
- The suite's own tests and every golden outside the two directories.
- The reference lowering: the pair frees copies in 6 of the 91 goldens there and
  no frame stands, so that its nightly half tests little of what the pair is
  for.
- The time: a few goldens bound the step, the longest 127 s of 134 on twelve
  cores.

Which modes run together at all is
[issue 457](0457-eighteen-stress-modes-overlap-and-their-names-say-little.md)'s
question.

### Where

`xtask/src/main.rs` (`STRESS_PAIRS`, the stress group);
`.github/workflows/tests.yml`, `.github/workflows/stress.yml`;
[README.md](../design/README.md), "Gates".

### Why

Three defects in the pairs lay unnoticed on `master`, and a fourth on a branch,
until a run by hand found them.
