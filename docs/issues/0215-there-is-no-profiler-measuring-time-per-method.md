---
title: "There is no profiler measuring time per method and per send site"
kind: enhancement
areas: [devtool]
priority: P2
status: open
opened: 2026-11-15
origin: "Asked for by the user on 2026-11-15; not designed yet."
---

### Motivation

**A profiler** (asked for by the user on 2026-11-15; not designed yet): the time a program spends per method and per send site. It matters because a slow program today shows where its time goes only to a native sampling profiler, which sees the VM's Rust frames and the code zone's anonymous addresses, never a Newspeak method -- the profiles behind `docs/OPEN-WORK.md`'s "Unexplained measurements and unmeasured decisions" were read so. Whether it samples or counts, what it costs a run, and how an agent and the IDE reach its report are open. The trace's `profile` category counts how often and how a run leaves machine code and how the interpreter's sends went, by site and receiver, but measures no time ([developer-tool.md](../design/developer-tool.md), "The profile").

### Where

- [developer-tool.md](../design/developer-tool.md), "The profile"
- `docs/OPEN-WORK.md`
