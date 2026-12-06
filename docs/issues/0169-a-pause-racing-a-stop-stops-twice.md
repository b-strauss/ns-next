---
title: "A pause racing a stop stops twice"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What happens

*A pause racing a stop stops twice*: a `pause` sent as the VM makes a stop of
its own -- a breakpoint's, a step's -- reaches the VM after that stop, so its
bit stays set and stops the program again at the next safepoint after the
client's `continue`, a stop the client did not ask for there
([debugger.md](../design/debugger.md), "The stop").

### Where

- [debugger.md](../design/debugger.md), "The stop"
