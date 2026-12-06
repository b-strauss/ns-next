---
title: "A `^` into an initializer that is still running ends the run as an internal error"
kind: bug
areas: [interpreter]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `192716cd` (2026-09-28, \"docs: list the open work in one document and bring the docs to the current state\")."
---

### What happens

A `^` into an initializer that is still running ends the run as "internal:
non-local return escaped the entry send".

### What should happen

A Newspeak error.

### Program that shows it

Pinned by `tests/trampoline.rs`'s
`a_return_into_a_running_initializer_escapes_the_run`:

```
class E = Object new (
) (
    class Inner = Object new ( | a = [^1] value. | ) ( ) : ()
    public make = ( Inner new. ^0 )
) : ()
```

### Where

`crates/ns-runtime/tests/trampoline.rs`; [execution.md](../design/execution.md),
"Activations".
