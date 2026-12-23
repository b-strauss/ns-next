---
title: "A whole application cannot be developed in the debugger from an empty world"
kind: enhancement
areas: [debugger, plugin, tooling]
priority: P2
status: open
opened: 2026-11-22
origin: "Hot swap split into three batches with the user, 2026-11-22"
related: [1, 185, 448]
---

### Motivation

Hot swap is split into three batches (decided with the user on
2026-11-22): **A**, the complete install in the VM and `MirrorsFactory.ns`,
built (2026-11-27); **B**, hot swap in the debugger ([issue
1](0001-a-saved-modules-text-cannot-be-hot-swapped.md)); **C**, developing a
whole application in the debugger, from an empty world. Batch C follows batch B
([liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
complete install").

### Proposal

Developing a whole application in the debugger from an empty world: a run
without a program, evaluation without a stopped frame, new modules joining the
project. It needs its questions decided and a plan of its own.

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install"
- [debugger.md](../design/debugger.md), "Hot swap and edit-and-continue"
