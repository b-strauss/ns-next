---
title: "`Exception>>pass` with no outer handler returns into the handler that sent it"
kind: bug
wrong-output: true
areas: [library]
priority: P1
status: open
opened: 2026-11-01
origin: "Found by a review of `Kernel.ns`'s doc comments, 2026-11-01, reproduced by a probe."
---

### What happens

With no enabled handler outside the running one, `pass` runs `defaultAction` and answers its value to the handler that sent `pass`; when that handler then completes, its return signals 'return: sent to an exception that is not being handled'. `Kernel.ns` documents `pass` as it behaves today.

### What should happen

ANSI defines `pass` as `outer`, "except that control does not return to the currently active handler": `defaultAction`'s value should become the value of the `signal` that raised the exception, and the handler should not run on. The fix changes `Kernel.ns`'s comment of `pass` with it. A golden of an exception passed with no outer handler, its expected output established from ANSI's definition, would pin it.

### Program that shows it

Reproduced by a probe, not yet pinned by a golden: a `pass` with no outer handler, in a subclass whose `defaultAction` answers 42, answers 42 to the handler, whose completion then signals 'return: sent to an exception that is not being handled'.

### Where

`crates/ns-runtime/core-library/Kernel.ns`, `Exception>>pass`; [core-library.md](../design/core-library.md).
