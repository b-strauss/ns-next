---
title: "A plugin debugger test timed out once under load"
kind: bug
areas: [plugin, debugger]
priority: P2
status: open
opened: 2026-11-18
origin: "Noted 2026-11-18, with the trace's stage 1."
related: [464]
---

### What happens

`NewspeakBreakpointTypesTest`'s `testATemporaryBreakpointIsRemovedAfterItsStop`
failed with a `TimeoutException` in one `cargo xtask gates commit` while the
machine was busy, and passed on the rerun; nothing it runs had changed. Not
reproduced since: 20 runs while `ns-runtime`'s suite loaded the machine passed
in about 4 s each, against the 30 s wait.

### What should happen

The test passes under load. The removal of a temporary breakpoint is ordered
before the resume -- IntelliJ removes it in `sessionResumed`, which runs before
`XDebugProcess.resume`, and the handler sends the emptied set before the
`continue` on the one connection -- and the stop's breakpoint ids are known
before the program starts. Each of the test's waits now says which it was, with
the stops made and the program's output (`Debugging.awaitEnd`), so that a
recurrence names where the run stood.

### Where

`editors/jetbrains/`, `NewspeakBreakpointTypesTest`;
[debugger.md](../design/debugger.md), "The JetBrains plugin", "Hit counts and
temporary breakpoints".
