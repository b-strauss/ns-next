---
title: "A failed condition at an exit by an unwind loses its text"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What happens

*A failed condition at an exit by an unwind loses its text*: a line condition
that fails at the stop after an exit condition failed is named with the exit's
error and its own text dropped, and an exception's stop names the failed exit's
breakpoint without its error (`conditions::failure_named`)
([debugger.md](../design/debugger.md), "Hit counts and temporary breakpoints").

Checked 2026-12-06: both stand in the code -- `conditions::failure_named`
answers `StopReason::ConditionFailed { ids, error }` with the exit's error
alone, and adds the failed ids to an exception's `exits` without any error. A
third case the item named first -- a pause that aborts a method breakpoint's
condition at an exit by an unwind makes the stop report that exit
(`StopReason::MethodExit`) rather than the pause (`conditions::exit_ended`) --
is the design [debugger.md](../design/debugger.md) describes ("Hit counts and
temporary breakpoints", "Method breakpoints"), so it is no part of this issue
(decided with the user 2026-12-06).

### Where

- [debugger.md](../design/debugger.md), "Hit counts and temporary breakpoints"
- `StopReason::MethodExit`
- `conditions::exit_ended`
- `conditions::failure_named`
- `Outcome::Aborted`
- `StopReason::ConditionFailed { ids, error }`
