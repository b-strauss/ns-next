---
title: "A stop stashes a new `Root` for every mention of a value, and value ids wrap after 2^32"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-11
origin: "The reviews of the debugger's stage 1, 2026-11-11 (\"none of them a wrong outcome\")."
---

### What happens

*A stop holds a value once per mention*: every description
(`values::StopValues::describe`) stashes a new `Root`, so a value the agent
reads twice in one stop takes two `Root`s and two ids, and the table grows with
the reads rather than the values; and the ids, continued across the stops of one
attachment, wrap after 2^32 values handed out, past which an id of an earlier
stop could name a value of a later one ([debugger.md](../design/debugger.md),
"Values the IDE holds").

### Where

- [debugger.md](../design/debugger.md), "Values the IDE holds"
- `values::StopValues::describe`
