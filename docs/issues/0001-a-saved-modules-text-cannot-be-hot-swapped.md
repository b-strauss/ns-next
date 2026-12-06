---
title: "A saved module's text cannot be hot-swapped into a running program from the debugger"
kind: enhancement
areas: [debugger, plugin, tooling, library]
priority: P2
status: open
opened: 2026-11-11
origin: "The debugger's stage 6, decided with the user 2026-11-11; hot swap split into three batches with the user, 2026-11-22"
related: [2, 9, 185, 188, 399]
---

### Motivation

**Hot swap in the debugger, the second of hot swap's three batches**
(batch B, split with the user on 2026-11-22;
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
complete install"; [debugger.md](../design/debugger.md), "Hot swap and
edit-and-continue", "Exceptions"). Hot swap is the first part of the
debugger's stage 6 -- hot swap, then edit-and-continue of running
activations ([issue 9](0009-edit-and-continue-of-running-activations-is-not.md)), and `ActivationMirror` for programs
([issue 188](0188-no-mirror-reaches-an-activation-or-a-thread.md)) -- decided with the user on 2026-11-11: the
debugger goes on before road step 9 resumes
([debugger.md](../design/debugger.md), "Planned: the order of building
it"). Hot swap is split into three batches, the complete install, hot
swap in the debugger and developing in an empty world ([issue 2](0002-a-whole-application-cannot-be-developed-in-the.md));
the first is built (2026-11-27;
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
complete install"), and this issue is the second, batch B. Batch C,
developing a whole application in the debugger from an empty world,
follows it ([issue 2](0002-a-whole-application-cannot-be-developed-in-the.md); the gaps of a module declared from source
it closes are [issue 185](0185-module-declared-from-source-is-no-module-of.md)).

### Proposal

A saved module's text installed into the running program over DAP, the
plugin and the MCP server through the complete install, which batch A
built (2026-11-27): hot swap installs a saved module's changed
declarations through the MirrorBuilder's atomic install and sets the
breakpoints again on the new bodies; frames running old code are marked;
"Create Method" for an uncaught `MessageNotUnderstood` and the forced
`nil` from `Object>>doesNotUnderstand:` when it is declined
([debugger.md](../design/debugger.md), "Exceptions"; [issue 399](0399-going-on-from-an-uncaught-messagenotunderstood-ends-the-run.md)).
Over DAP, requests of ns-next's own, and in the plugin a hot-swap action.

A hot swap from text cannot tell a rename from a removal and an
addition, so it takes a rename from its client, and a breakpoint naming
a module's old id or version is its to set again (decisions 4 and 9 of
[debugger.md](../design/debugger.md), "Hot swap and edit-and-continue").
It needs its questions decided and a plan of its own.

From [debugger.md](../design/debugger.md), "Hot swap and
edit-and-continue":

**Hot swap** is the MirrorBuilder's install of the changed classes of a
saved module: the agent compares the module's new text with each
declaration's text, stages the changed declarations through builders and
installs them atomically. What the install cannot do -- a shipped class,
a superclass change, nested classes added, replaced or removed
("Reflection beyond road step 5b2a", an item `docs/OPEN-WORK.md` no longer has) --
is refused as a whole and reported, as IntelliJ reports a schema change
it cannot apply. Breakpoints are set again on the new bodies by source
position.

Checked 2026-12-06: the list of what the install cannot do predates the
complete install, which evaluates a changed superclass clause and makes a
removed nested class obsolete ([liveness-and-reflection.md](../design/liveness-and-reflection.md),
"The complete install"); the plan settles what hot swap still refuses.

### Prior art

Java's RedefineClasses permits only method bodies to change and leaves
running frames in the old code
(`jdk/src/hotspot/share/prims/jvmtiRedefineClasses.cpp:950-1059`,
`:3869-3930`); IntelliJ reports a schema change it cannot apply
([debugger.md](../design/debugger.md), "What it has to do").

### Where

- [debugger.md](../design/debugger.md), "Hot swap and edit-and-continue", "Exceptions", "Planned: the order of building it"
- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The complete install"
- `interpreter/install.rs`, `interpreter/edit.rs`
- `crates/ns-cli/src/debug/` (the DAP agent), `crates/ns-cli/src/mcp/`, `editors/jetbrains/` (the plugin's debugger)
