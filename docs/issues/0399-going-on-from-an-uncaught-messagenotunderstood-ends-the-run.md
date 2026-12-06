---
title: "Going on from an uncaught `MessageNotUnderstood` ends the run"
kind: enhancement
areas: [debugger, plugin, library]
priority: P2
status: open
opened: 2026-11-13
origin: "The debugger's stage 3, exceptions, 2026-11-13; part of hot swap's batch B"
related: [1]
---

### Motivation

For an uncaught `MessageNotUnderstood` the debugger is to offer "Create Method":
the method is created and the message sent again
([core-library.md](../design/core-library.md), "Exceptions", the paragraph on
`defaultAction`; [debugger.md](../design/debugger.md), "What it has to do").
"Create Method" for an uncaught `MessageNotUnderstood`, and the forced `nil`
from `Object>>doesNotUnderstand:` when it is declined, need stage 6's install,
the forced return being built; until then going on from such a stop ends the run
([debugger.md](../design/debugger.md), "Exceptions"). It needs no yield path out
of `vm::run`.

### Proposal

From [debugger.md](../design/debugger.md), "Exceptions": an uncaught
`MessageNotUnderstood` will offer "Create Method": the method is created public,
since the send again is a public send, and the exception is resumed, sending the
message again ([core-library.md](../design/core-library.md), "Exceptions").
Declined, the failing send will answer `nil`: the debugger forces
`Object>>doesNotUnderstand:`'s frame to return `nil` -- the one forced return in
a shipped frame the refusal allows. Resuming the exception instead, as
`resume_unhandled_exceptions` does, would send the message again
(`doesNotUnderstand:` sends it again once the exception reached its default
handler, `Kernel.ns`), signal the same `MessageNotUnderstood` again, and stop
again, without end. Until then, going on from it ends the run.

From "Restart frame and force return", "Shipped frames": setting a variable,
restarting and forcing a return are refused in a shipped module's frame, as
evaluation is (`r[vm.mirror.debugger-acts-in-program-frames]`); the one
exception, planned with "Create Method", is the forced `nil` from
`Object>>doesNotUnderstand:` when "Create Method" is declined, which the
debugger will issue itself. A test-only
`Interpreter::resume_unhandled_exceptions` (`#[doc(hidden)]`) resumes the
exception instead, as the debugger's "Create Method" will
([debugger.md](../design/debugger.md), "What exists").

It is part of hot swap in the debugger ([issue
1](0001-a-saved-modules-text-cannot-be-hot-swapped.md)).

### Where

- [debugger.md](../design/debugger.md), "Exceptions", "Restart frame and force
  return"
- [core-library.md](../design/core-library.md), "Exceptions"
- `debugger/exceptions.rs`, `debugger/unwinding.rs`
- `Interpreter::resume_unhandled_exceptions`
