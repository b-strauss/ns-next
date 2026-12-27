# A digest of the reachable heap, compared between the tiers mid-run

ns-next would check, at chosen points of a program's run and not only
at its end, that the interpreter, the reference lowering, baseline code
and optimized code have built the same object graph. It serves
robustness: a value machine code corrupted is found where it was
corrupted, even if the program prints it much later or never.

## What it would bring

Every golden is held to its three output streams under both lowerings
and wherever the JIT is built (`docs/design/README.md`, "The goldens"),
and the stress modes move, collect, invalidate and deoptimize at every
safepoint under the same comparison. All of it compares what a program
printed. A wrong word in a field that the program never prints, or
prints only after a long run, passes; so does a wrong field that a later
write happens to repair. A digest over everything strongly reachable --
each object's class, its format, its identity hash if it has one, its
fields in order, numbers by value -- taken at the same point of the
program under every tier, and compared, turns every field of every live
object into pinned output. The benchmark programs, which run long and
print one number, are where this adds most: today they are held to
their final results only (`crates/ns-cli/tests/run_benchmarks.rs`).

No number was measured. Eastasia's design calls its form of this check
"the strongest test an optimizer can have"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:1080-1083`) and
records divergences it found only this way, such as the clearing clock
moved by a checkpoint's own collection (`:163-165`).

## What it would cost the running system

Nothing unless asked for: the walk runs only when a test or a host
requests a digest. When it runs it is a full trace of the heap, at the
cost of a full collection's marking, at a safepoint. It adds no word to
an object, no check to a send, an allocation or the barrier, and nothing
to an image. The one cost that can reach a program is a rule it implies:
whatever the digest covers must be the same under every tier, so a
future optimization that would make an observable field differ -- an
identity hash drawn in another order, say -- is refused by a gate rather
than found in the field.

## Where ns-next stands

- The oracles are the recorded outcomes, the reference lowering run
  uncached, and sixteen stress modes plus a run without the JIT
  (`CLAUDE.md`, "The gates"; the detectors' table in
  `docs/spec/vm-invariants.md`).
- The graph is already made tier-independent where a program can see
  it: an identity hash is drawn on first request, so the reference
  lowering's extra closures shift none
  (`r[runtime.memory.identity-hash]`; `docs/design/compiler.md`,
  "Keeping it invisible to a program"), and collections iterate in
  insertion order.
- A deterministic walk exists for another purpose: the image writer,
  which writes one world as one byte sequence before and after a
  collection that moved every object (`r[image.write.deterministic]`).
  `image::snapshot` writes a graph from any roots a host hands it
  (`docs/design/image-format.md`, "The artifact").
- The debugger's memory view walks the heap for counts and referrers
  (`crates/ns-runtime/src/debugger/memory.rs`); the stress mode `PAUSE_DEBUGGER`
  reads the whole stack at the safepoints its schedule picks.
- Missing: any comparison of two runs' heaps, and points of a run that
  every tier reaches in the same state.

## What other systems do

Eurasia records a run as a log at its host boundary; a checkpoint is a
snapshot whose bytes are logged by digest, and a replay must reach every
later checkpoint with the same digest
(`prior-art/eurasia/crates/eurasia-core/src/replay.rs:4-18`, `:118-122`).
Eastasia runs the same image and the same log on both VMs and requires
"the same outputs and byte-identical checkpoints", under different
collector schedules, compiled at a low threshold and interpreted
(`prior-art/eastasia/scripts/agree.sh:9-10`, `:56-57`, `:90`, `:101`).
To make that possible its contract removes from a program's view
everything an optimizer changes: the hash on first request, weak
clearing only at logged points, a canonical traversal order for images
and population queries
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:85-268`).

## How ns-next could build it

1. The digest: the image writer's walk from the run's roots with a hash
   in place of the byte sink, or `image::snapshot`'s bytes hashed; the
   shipped world named by declaration as the writer names it, so the
   digest covers what the program built.
2. The points. A program's end is one. Mid-run points must be the same
   program state under every tier; a statement start is, since the
   debugger's breakpoints stop every tier there with the frame the
   interpreter's (`r[vm.machine.observers-after-exit]`). So: a list of
   positions and hit counts, taken as one-shot breakpoints, the digest
   computed at the stop -- or a mirror row of class resource a test
   program sends, which is a point by construction.
3. What the frames hold: the stack is a root. A register dead by the
   leftover analysis is dropped before a trace
   (`r[vm.activation.dead-registers-nilled]`), but the reference
   lowering keeps closures the optimized lowering never makes, so the
   digest either covers named variables only, as the debugger's
   variables view does, or the two lowerings are compared apart, each
   against its own machine code.
4. A gate: for every golden and every benchmark program, the digests of
   an interpreted run recorded, then compared under the JIT and under
   each stress mode, as a nextest profile at the end of a batch.

It adds a `vm.*` rule -- the reachable graph at a statement start is the same
under every tier -- whose detector is this gate, and gives several existing
rules a detector that is not an output comparison. Weak structures need the rule
of
[record-and-replay-at-the-host-boundary.md](record-and-replay-at-the-host-boundary.md):
what a `WeakArray` still holds depends on when a collection ran, so the walk
either collects first or leaves weak slots out.

## Open questions

- Do the frames' registers belong to the digest, or only what named
  variables and objects reach?
- Are the two lowerings held to one digest, which constrains the
  reference lowering's extra closures, or each to its own machine code?
- Which points: the end of every golden only, a schedule of statement
  starts, or a row a test program sends?
- Is the digest part of the stress group, or a group of its own?
