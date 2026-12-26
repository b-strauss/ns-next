---
title: "Edit-and-continue of running activations is not built"
kind: enhancement
areas: [debugger, interpreter, jit, memory]
priority: P2
status: open
opened: 2026-11-11
origin: "The debugger's design, its stage 6, decided with the user 2026-11-10 and 2026-11-11; road step 5's complete install, 2026-11-27"
related: [1, 188, 226, 227]
---

### Motivation

The debugger's stage 6 is hot swap, then edit-and-continue of running
activations, and `ActivationMirror` for programs (decided with the user on
2026-11-11: the debugger goes on before road step 9 resumes;
[debugger.md](../design/debugger.md), "The order of building it"). Road step 5's
complete install (2026-11-27) leaves it unbuilt, beside a shape-changing
`setClass:` ([issue
227](0227-no-setclass-changes-an-object-to-another-shape.md)), editing kernel
methods ([issue 226](0226-how-a-replaced-kernel-method-would-be-compiled.md))
and `ActivationMirror` ([issue
188](0188-no-mirror-reaches-an-activation-or-a-thread.md)).

The debugger is to reach IntelliJ's Java debugger, plus edit-and-continue of
running activations: beyond Java's RedefineClasses -- which permits only method
bodies to change and leaves running frames in the old code -- edit-and-continue
of an activation that is running, with added locals, as
[liveness-and-reflection.md](../design/liveness-and-reflection.md), requirement
2, asks ([debugger.md](../design/debugger.md), "What it has to do"). It is the
debugger's stage 6 after hot swap in the debugger ([issue
1](0001-a-saved-modules-text-cannot-be-hot-swapped.md)), and it needs a mirror
on a suspended activation: `ActivationMirror` in `MirrorsFactory.ns` gives a
program the access to activations §8.2 asks of mirrors, withholding a shipped
activation's values ([issue
188](0188-no-mirror-reaches-an-activation-or-a-thread.md)).

### Proposal

Edit-and-continue recompiles an edited method and moves its running activations
onto the new code at a statement boundary, its values moved by name through both
bodies' variable tables, a running activation taken off the stack into an
`Array` of the new body's register count, its frame object staying the same
([object-model.md](../design/object-model.md), "The object layout";
[debugger.md](../design/debugger.md), "Hot swap and edit-and-continue", decision
1, "Evaluation never reaches the VM mirror"). It needs its questions decided and
a plan of its own.

From [debugger.md](../design/debugger.md), "Hot swap and edit-and-continue":

**Edit-and-continue** recompiles the edited method -- new instructions, new
register count, new statement table -- and moves its activations onto the new
code. The top activation goes on at a statement boundary: its current statement
restarts, or its first. A pending activation, stopped mid-statement in a send,
is restarted at its current statement or its first; every frame above it is
unwound first, its `ensure:` blocks run. Statements of the old and the new body
are matched by source, not by index; values move by name through both bodies'
variable tables, a variable that moved between a register and the indirection
vector included; added locals start `nil`. A variable a live closure of the
activation shares through the indirection vector keeps the same vector object,
and one a live closure copied cannot move into a vector; an edit that would need
either is applied by unwinding the activation and restarting it at its first
statement, or refused. A running activation is an entry in a stack where an
entry in the middle cannot grow, so it is suspended: its registers go into an
`Array` a row of the side table names, made for the new body's register count,
its frame object takes the new body's code id and program counter, and execution
continues from there as from any suspended one, resumed onto the stack when
something returns into it ([execution.md](../design/execution.md), "Suspending
and resuming"; [object-model.md](../design/object-model.md), "The object
layout"). A frame object has ten fields whatever its body, so it stays the same
object and no reference to it is rewritten. One made for an activation already
marked to keep its registers has fields for them too, as many as the old body
has, which cannot take the new body's at its return: they go into an `Array`
there as well, where `Heap::keep_registers` asserts today that such an object's
fields are as many as the registers.

The bulk forward behind `become:` (`Heap::forward_identity`) is therefore not
needed for it. What was found of it, should an activation's object have to be
replaced after all: it has no `may_be_forwarded` lock of its own and rewrites
every object, the stack's words, the side tables of suspended activations and
continuations -- pending unwinds among them -- and the host roots, the agent's
`Root`s among them, while `world::forward_identity` forwards the step roots,
`Mutator.depth_reserve` among them; a caller forwards only handles it holds
outside these, and the object forwarded to must never have been hashed. Its
callers are the mirror leaf and the install (the sentence in
`Heap::forward_identity`'s doc that names one caller is stale).

Suspending is the same move as forcing a frame out of optimized code, one level
down. Activations of the old body's blocks keep running the old block code. Cog
forces the contexts running a changed method back to bytecode program counters
the same way (`primitiveVoidVMStateForMethod`, `widowOrForceToBytecodePC`,
`opensmalltalk-vm/src/spur64.cog/cointerp.c:28733`, `:25937`), and Primordial
Soup restarts a frame in the method looked up afresh (`restart:withLookup:` and
`lookupNewMethod:`, `primordialsoup/newspeak/Mirrors.ns:2325-2337`,
`:2307-2315`).

What it does with a breakpoint's token is planned too
([debugger.md](../design/debugger.md), "Stopping at and going past a
breakpoint"): a restart and a forced return leave none; edit-and-continue drops
it explicitly too.

### Prior art

Java's RedefineClasses permits only method bodies to change and leaves running
frames in the old code ([debugger.md](../design/debugger.md), "What it has to
do"). Cog's `primitiveVoidVMStateForMethod` and `widowOrForceToBytecodePC` and
Primordial Soup's `restart:withLookup:`, cited above.

### Where

- [debugger.md](../design/debugger.md), "Hot swap and edit-and-continue",
  "Stopping at and going past a breakpoint", "The order of building it"
- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
  complete install"
- [execution.md](../design/execution.md), "Suspending and resuming"
- `Heap::forward_identity`, `world::forward_identity`
