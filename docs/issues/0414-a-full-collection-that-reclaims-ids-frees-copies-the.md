---
title: "A full collection that reclaims ids frees copies the program compiles again at once"
kind: performance
areas: [jit, memory]
priority: P2
status: open
opened: 2026-12-07
origin: "The allocating row stubs' bisect of Havlak's 1.35% step, 2026-12-07, branch feature/allocating-row-stubs; sent here by the user"
related: [255, 412]
---

### What is slow or unexplained

A full collection that reclaims an application's id drops every key's row
naming it, with its copy (`forget_freed_copies`; execution.md,
"Speculation"). In Havlak, the full collections reclaim ids every time and
free the four optimized copies of `Som`'s `Dictionary` keyed by
`IdentityDictionary`, which the program then runs hot again at once, so each
of them is compiled again after each such collection. Havlak runs 16 to 20
full collections a sample, so the copies are compiled again about as often.
The work they do between two collections is the same; the compiles are paid
again each time.

On `master` it is the same. Here it surfaced when the branch's exit for a
full eden (`ExitKind::EdenFull`, commit `3ff68bbf`) moved where the scavenges
fall. Survivors then age differently, and one more full collection falls in
a sample.

### Measurement

Havlak alone, release builds by the measuring protocol, three builds a tree
pooled, rounds interleaved in one sitting:

| Tree | Pooled | Builds |
|---|---|---|
| `a7f3bc42` | 286.94 ms | 287.05 / 287.18 / 286.58 |
| `0bbefcf8` | 290.81 ms | 290.83 / 289.80 / 291.79 |
| `a7f3bc42` (second sitting) | 286.91 ms | 287.64 / 286.11 / 286.99 |
| `3ff68bbf` (second sitting) | 292.19 ms | 292.32 / 291.65 / 292.59 |

The builds do not overlap; the step is `3ff68bbf`, and the commits after it
are flat.

**The code is not slower.** In one run timed sample by sample, `3ff68bbf` is
0.2% to 1.5% faster in every sample. Only the harness's middle sample moves;
its minimum (about 281 ms) and maximum (about 296 ms) are the same on both
trees.

**The middle sample collects more.** From the second timed sample on, the
counts per sample repeat exactly:

- the second sample makes 26 scavenges and 19 full collections on
  `3ff68bbf`, against 23 and 18 on `a7f3bc42`;
- that is 8.6 ms more pause, about the 7 ms the sample is slower;
- the `Dictionary` copies are compiled again in 13 rounds against 11, with
  the same interpreted work.

**Not established.** It is not traced which scavenge tips the extra full
collection over. That the ids reclaimed are those of per-instance class
objects' applications, such as an `IdentityEntry`'s, is a reading, not a
trace.

### Proposal or hypotheses

- **Shield the hot copies.** If the reclaimed ids are those of applications
  made afresh per instance, the copies keyed by an application that survives,
  such as `IdentityDictionary`'s, should not be freed with them. Find why
  they are.
- **Don't wait again.** A copy freed by a reclamation (no failure of a
  speculation) could be compiled again without waiting for its budget.
- **Weigh the cost.** What the reclamation itself costs a full collection is
  [issue 255](0255-what-reclamation-of-ids-costs-full-collection-is.md).

### Where

- `forget_freed_copies`, `heap/reclaim.rs`, `interpreter/reclaim.rs`
- [execution.md](../design/execution.md), "Speculation"
- [object-model.md](../design/object-model.md), "An application has two ids"
