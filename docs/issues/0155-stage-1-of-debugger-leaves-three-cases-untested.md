---
title: "Stage 1 of the debugger leaves three cases untested and two orders held by review only"
kind: missing-test
areas: [debugger]
priority: P3
status: open
opened: 2026-11-11
origin: "The reviews of the debugger's stage 1, 2026-11-11 (\"none of them a wrong outcome\")."
---

### What to do

*Tests*: `Children` from a `start` past the last child, the pause of a remote
whose debugger was detached rather than replaced, and the refusal's text for a
stale value id (`a_value_id_does_not_outlive_its_stop` asserts only the
command's name) have none; `a_pause_while_a_collection_is_requested_is_served`
cannot tell a pause served before the early return of a safepoint whose service
raised a request from one served at a later safepoint, since no deterministic
setup keeps a collection requested at the stop; and the order in which
`Interpreter::serve_between_runs` clears the commands bit before it drains is
held by review only, since the race needs the agent's `send` between two
instructions of the VM's thread and the runtime has no hook there
([debugger.md](../design/debugger.md), "Commands while the program runs",
"Testing and gates").

### Where

- [debugger.md](../design/debugger.md), "Commands while the program runs",
  "Testing and gates"
- `Interpreter::serve_between_runs`
