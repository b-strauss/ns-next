---
title: "A debugger test runs close to its event wait under MOVE_OBJECTS"
kind: bug
areas: [debugger, memory]
priority: P2
status: open
opened: 2026-11-20
origin: "Noted 2026-11-20, with the developer tool's stage 2."
---

### What happens

`debugger`'s
`evaluation::a_collection_during_an_evaluation_keeps_the_stop_s_values`
(reference lowering) hit the 10 s event wait at `tests/debugger.rs:597` once in
the `stress` gate's MOVE_OBJECTS suite, and passed three times alone in about 7
s each and in a full rerun of that suite; nothing it runs had changed.

### What should happen

Its margin under MOVE_OBJECTS is too small for a loaded machine: the wait, or
the work the test makes MOVE_OBJECTS move, wants a look.

### Where

`crates/ns-runtime/tests/debugger.rs`.
