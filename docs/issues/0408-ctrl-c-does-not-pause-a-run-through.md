---
title: "Ctrl-C does not pause a run through the interrupt word"
kind: enhancement
areas: [debugger, interpreter]
priority: P3
status: open
opened: 2026-11-10
origin: "The debugger's design, 2026-11-10 (`debugger.md`, \"7. Pause arms the poll words from the agent's thread\")"
related: [196]
---

### Motivation

A debugger's pause arms one word the run loop and machine code poll at
every safepoint. The design has Ctrl-C arm the same word, so that an
interrupt from the terminal stops a running program at its next
safepoint instead of ending the process; it is not built, and Ctrl-C
ends the process.

### Proposal

A console handler arms the interrupt word as a debugger's pause does;
what the run does at the stop without a debugger attached -- signal an
interrupt the program may handle, or end -- is decided with it.

### Where

- [debugger.md](../design/debugger.md), "7. Pause arms the poll words from
  the agent's thread"
- [issue 196](0196-there-are-no-actors-asynchronous-send-signals-gap.md),
  the actors' scheduler, which arms the same word
