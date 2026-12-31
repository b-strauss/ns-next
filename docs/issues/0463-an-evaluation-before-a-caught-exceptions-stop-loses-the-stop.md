---
title: "An evaluation before a caught exception's stop loses the stop"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-12-30
origin: "The review of the generated programs run under a debugger, 2026-12-30, feature/standing-frames; older than that branch, since f7e32e69d (2026-11-13). Filed by the user's decision, 2026-12-31."
related: [147]
---

### What happens

The kernel's handler search records a caught exception that an exception
breakpoint asks for, and the stop comes at the next poll that can serve it
(`exceptions::request`, `DEBUGGER_STOP`). With the shipped modules' frames not
filtered from stepping, a step can stop in the kernel's `Closure>>cull:` while
that stop is still pending. Then:

- an expression evaluated at the step's stop clears `DEBUGGER_STOP` when it
  ends, though the exception is still recorded, so nothing asks for its stop
  any more: the debugger does not stop at the exception;
- a forced return or a restart of a frame from there leaves the exception
  recorded, and it is reported at a later stop it does not belong to.

The program's own results are right in both cases.

### What should happen

The exception's stop comes after the evaluation as it would have come without
it. A forced return or a restart that takes the program away from the handler
forgets the exception it would have stopped for.

### Program that shows it

Found by the generated programs, which since leave the case out
(`is_left_out_in`, `crates/ns-runtime/tests/generated_programs.rs`). By hand,
not run in this form: an exception breakpoint on caught `Error`s, the shipped
filter switched off (`SetStepFilters`), a step into `signal` and on until the
kernel's `cull:`, there an evaluation of `1`, then `Continue`.

```newspeak
public main: platform args: arguments = (
  [Error new signal: 'caught'] on: Error do: [:error | error return: 1]
)
```

### Where

- `crates/ns-runtime/src/debugger/mod.rs`: `serve_evaluation` and
  `serve_stress_evaluation` clear the bit whatever is recorded;
  `unwinding::start` forgets nothing. The likely cure, not tried: the bit
  stays set while an exception is recorded, and `unwinding::start` takes the
  recorded one. The generator's exclusion goes with it.
- `crates/ns-runtime/src/debugger/exceptions.rs`: `request`, `drop_pending`.
- [debugger.md](../design/debugger.md), "Exceptions"
