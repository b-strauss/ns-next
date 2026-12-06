---
title: "Ctrl-C does not pause a run through the poll words"
kind: enhancement
areas: [debugger, interpreter]
priority: P3
status: open
opened: 2026-11-10
origin: "The debugger's design, 2026-11-10 (`debugger.md`, \"7. Pause arms the poll words from the agent's thread\")"
related: [196]
---

### Motivation

A debugger's pause arms the poll words: it sets a pause bit in the
request word and lowers `DepthLimit` to 0, so that the next poll --
interpreted or compiled, at a push or a loop's head -- takes the
safepoint. The design has Ctrl-C arm the same words, so that an
interrupt from the terminal stops a running program at its next poll
instead of ending the process; it is not built, and Ctrl-C ends the
process.

### Proposal

A console handler arms the poll words as a debugger's pause does, under
the same arming lock; what the run does at the stop without a debugger
attached -- signal an interrupt the program may handle, or end -- is
decided with it.

### Where

- [debugger.md](../design/debugger.md), "7. Pause arms the poll words from
  the agent's thread"
- [issue 196](0196-there-are-no-actors-asynchronous-send-signals-gap.md),
  the actors' scheduler, which arms the same words
