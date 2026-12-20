---
title: "`parse`'s diagnostics stop at the depth limit in a run of more than 128 unclosed methods"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What happens

Each method's statement parses the method after it speculatively, and that one
the next, so the speculative parses nest one per method of the run and reach
`MAX_DEPTH`. Measured in a file of nothing else (release): a run of up to 128
keeps every method, one diagnostic each, in at most 7 ms; from 129 on only the
first survives, the rest inside its body, in 8 ms at 200 and 60 ms at 1,000.
Nothing is invented.

The editor no longer shows this. The repair pass (`parser/repair.rs`)
closes each unclosed body before the certain head after it, so the
speculative parses do not nest one per method, and
`more_than_128_consecutive_unclosed_methods_keep_every_method`
(`crates/ns-syntax/tests/recovery.rs`) pins 1,000 unclosed methods, each
kept with one diagnostic, in both dialects. `parse` still shows it: it
refuses the text, and its diagnostics after the first come from rule 1's
speculative member parses, which nest one per method and stop at
`MAX_DEPTH`. No test pins `parse`'s diagnostics for such a run.

### What should happen

Every method of the run kept, one diagnostic each.

### Where

`crates/ns-syntax/src/parser/`; [frontend.md](../design/frontend.md),
"Recovery".
