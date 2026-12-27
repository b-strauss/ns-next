# A foreign function interface whose callbacks cannot break a turn

When ns-next gains a way for a program to call the host and for the
host to call back -- a foreign function interface, a GUI's event
handlers -- it would start from a set of rules for what a synchronous
callback may do, each drawn from a crash another implementation
recorded. It serves robustness and safety of a runtime feature ns-next
does not have yet, and it meets two of ns-next's own invariants head
on.

## What it would bring

A program that can open a file, draw a window or call a C library needs
calls out, and most hosts call back: an event handler, a comparison
function, a completion routine. The dangerous part is the callback that
arrives while the program is inside a call out. Rules decided before
the first line is written give:

- an exception in a callback that is reported where it happened, with
  its stack alive for a debugger, instead of unwinding through host
  frames that cannot be unwound;
- a non-local return out of a callback that signals `CannotReturn`
  instead of jumping over the host's frames;
- a bound on nested callbacks, with a defined error past it;
- turns that stay atomic: a nested callback runs only itself, and never
  the other events that are waiting;
- host objects with a defined lifetime and a defined failure when used
  after it.

Bracha's crash triage records that every crash it examined in
Primordial Soup's web host lay at this boundary
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:105`).

## What it would cost the running system

A program that calls nothing foreign pays nothing. A call out costs the
marshalling of its arguments and the bookkeeping of a boundary frame; a
callback costs an entry into the run loop from the host. That entry is
the structural cost: today no native frame lies below a safepoint, so a
collection never has to care about one
(`r[vm.heap.no-native-frame-below-safepoint]`). A synchronous callback
puts host frames, and the Rust frames of the call out, below the
callback's activations for as long as it runs. Either the collector and
the code zone's compaction learn to run with such frames below them
-- everything the call out held must be rooted, and no machine-code
return address may be live in them -- or collections are deferred
inside callbacks, which bounds how much a callback may allocate. Both
are costs to the finished system, and choosing between them is the
design.

## Where ns-next stands

- There is no foreign function interface and no callback; the only way
  from Newspeak to Rust is a mirror row, and "nothing re-enters the run
  loop from Rust" (`docs/design/execution.md`, "No re-entry from
  Rust").
- A leaf runs no Newspeak code and cannot collect
  (`r[vm.machine.leaf-contract]`); a handle is a compile error across a
  safepoint (`r[vm.handle.nothing-carried-across-safepoint]`); every
  entry into machine code returns to the native frame that made it
  (`r[vm.machine.entry-returns-to-its-caller]`).
- The debugger's evaluation is the nearest thing to a nested run: an
  expression pushed above a stopped frame, its base ending every unwind
  and handler search from within it, with a depth reserve of its own
  (`docs/design/debugger.md`, "Evaluation"). It stays inside the one
  run loop.
- The depth limit signals a Newspeak error and keeps a reserve
  (`r[runtime.depth-limit]`); `CannotReturn` exists for a home that is
  gone.
- The platform is widened only on demand (`CLAUDE.md`), and files,
  sockets and a GUI are not among its facets.

## What other systems do

Bracha's kernel contract states the rules
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:103-158`):
a host call is one step of the current turn, with exact passing of
operands; a synchronous callback runs above an explicit boundary frame;
an exception does not cross the boundary -- it is reported there with
the live stack, the callback is abandoned and the host caller sees a
host error; a non-local return across the boundary raises
`cannotReturn:`; nesting is bounded (64) and exceeding it fails the
call out with a defined exception; "A nested callback runs only that
callback. Other queued turns wait" -- it is a sub-step of the turn on
the stack, and the semantics is extended to say so; a callback
belonging to another actor than the one whose turn is running becomes
a message to its owner; a host object's handle lives until its
Newspeak object is collected, and a callable block handed to the host
has a defined lifetime and a defined failure after it. And the
interface is the only host-specific part of the kernel: files and
operating system services are libraries over it.

The operations document lists the interface's operations
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:504-596`), and
the triage names the failure modes they answer -- one array used as
both handle table and operand stack, a result protocol that assumed
exactly one pushed value, a queue drained inside a nested callback,
handle tables that only grow
(`prior-art/newspeak/VM_CRASH_TRIAGE_2026-11-09.md:213-220`). Eurasia's
`Host` trait carries the callback entry
(`prior-art/eurasia/crates/eurasia-core/src/host.rs:42-47`), and its
record and replay log callbacks as inputs.

## How ns-next could build it

As the first decisions of the feature's design:

1. What lies below a callback: a callback as a run of its own entered
   from the host with the calling run's activation stack kept and
   rooted, or call outs made only from a place where the whole Rust
   state is already in roots. The brand must hold in either: no handle
   in a Rust frame across the callback.
2. The boundary as a continuation kind, like the evaluation's base:
   handler searches and unwinds end there; `^` across it signals
   `CannotReturn`; an unhandled exception ends the callback with a host
   error and is reported to the debugger first.
3. A nesting bound beside the depth limit, signalling an `Error` of its
   own.
4. Machine code: a call out is an exit, never a leaf, since the host
   may call back and collect; no compiled frame's return address may be
   live across it (`r[vm.machine.no-return-address-at-safepoint]`).
5. Host objects as a builtin format with a table the collector sweeps; in an
   image they are dead
   ([resume-rules-for-a-running-world-image.md](resume-rules-for-a-running-world-image.md)).
6. The capability: the interface is a facet of the platform, never the
   mirror; a program without the facet can call nothing.
7. Tests: each failure mode of the triage as a golden with a test host
   -- an exception in a callback, a non-local return across one,
   nesting past the bound, a callback during a collection under the
   stress modes `COLLECT_HEAP` and `MOVE_OBJECTS`.

## Open questions

- Does ns-next get a foreign function interface, or do host services
  stay mirror rows and shipped facets written in Rust?
- May a callback collect, or is collection deferred until it returns?
- Is a callback's exception reported at the boundary, as Bracha
  decides, or propagated to the Newspeak caller of the call out?
- With actors, is a callback for another actor's block always turned
  into a message?
