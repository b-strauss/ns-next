---
title: "Editor recovery keeps only the first of more than 128 consecutive unclosed methods"
kind: bug
areas: [syntax]
priority: P2
status: closed
opened: 2026-10-04
closed: 2026-12-20
resolution: "The editor's repair pass closes each body before the next certain head, so no run of unclosed methods nests"
origin: "Noted 2026-10-04."
---

### What happens

Each method's statement parses the method after it speculatively, and that one
the next, so the speculative parses nest one per method of the run and reach
`MAX_DEPTH`. Measured in a file of nothing else (release): a run of up to 128
keeps every method, one diagnostic each, in at most 7 ms; from 129 on only the
first survives, the rest inside its body, in 8 ms at 200 and 60 ms at 1,000.
Nothing is invented.

### What should happen

Every method of the run kept, one diagnostic each.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".

### Resolution

The editor no longer reads a run of unclosed methods by nested
speculative parses. The repair pass (`parser/repair.rs`) places every
member's head from evidence and closes each unclosed body before the
certain head after it, so nothing nests as deep as the run, and the
parser's local repair works inside those placements. Pinned by
`more_than_128_consecutive_unclosed_methods_keep_every_method`
(`crates/ns-syntax/tests/recovery.rs`): 1,000 unclosed methods, every
one kept, one diagnostic each, in both dialects. Branch
`feature/newspeaknext-syntax`; the design is `frontend.md`,
"Recovery". `parse` refuses a text with errors and answers no module,
and a run of 1,000 unclosed methods gives it one diagnostic for each
method as well.

### Rationale

Contract A (`frontend.md`, "Recovery") has the pass decide only the
skeleton and the members' evidence, and the parser repair the rest, so
that the depth of the speculative parses no longer limits which members
survive: the run's length never reaches `MAX_DEPTH`. The alternative,
raising the guard or making the speculation iterative, would have kept
the quadratic nesting and left the same defect at the next bound.
