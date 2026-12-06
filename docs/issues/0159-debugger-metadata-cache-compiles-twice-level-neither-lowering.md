---
title: "The debugger's metadata cache compiles twice a level neither lowering can pair"
kind: performance
areas: [debugger]
priority: P3
status: open
opened: 2026-11-12
origin: "The reviews of the debugger's stage 2, 2026-11-12 (\"none of them a wrong outcome\")."
---

### What is slow or unexplained

*A level neither lowering pairs is compiled twice*: the cache compiles a level
again under the other lowering whenever the first left one of its bodies
unpaired, also when no lowering can pair it -- a superseded version an edit
changed, a body past the compiler's limits -- once per level, since the result
is cached ([debugger.md](../design/debugger.md), "Compiling the metadata again",
"Which lowering").

### Where

- [debugger.md](../design/debugger.md), "Compiling the metadata again", "Which
  lowering"
