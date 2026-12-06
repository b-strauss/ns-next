# ns-next — Open work

Everything that is still to be done, in one list. Each item says what is
open, why it matters, and where it is explained; the mechanism itself is
described in the design document named, under its `Planned:` heading where
it has one ([design/README.md](design/README.md), "How to read these
documents"). [PROGRESS.md](PROGRESS.md) records when things were done; this
file records what is not.

Keep it current: remove an item in the same batch that closes it, and add one
whenever a review, a measurement or a design discussion leaves something open.
Code references of the items dated before 2026-09-30 were checked against
the tree on 2026-09-28; those of the items dated 2026-09-30 to 2026-10-04
when they were written.

## Next

**A placement policy for the code zone** (decided with the user on
2026-12-06, after the profile's findings): where a body, its loops and
the stubs land in the zone moves programs by a few percent on machine
code that is instruction for instruction the same -- CD 2.2% slower
after the inlined lifetimes on a 64-byte phase and an install order,
level once every body was aligned to 64 bytes. The batch decides a
policy -- aligned loop heads padded with NOPs, hot stubs on their own
cache lines, or what the measurements argue for instead -- with the
`ns-assembler` encodings it needs on x64 and AArch64, and measures it
against the lottery the protocol samples by its zone paddings. The
evidence is the item "A program in machine code measures where its
bodies land in the code zone" under "Unexplained measurements and
unmeasured decisions" below ([execution.md](design/execution.md),
"Measurements"). It needs its questions decided and a plan of its own;
hot swap's second batch follows it.

**Hot swap in the debugger, the second of hot swap's three batches**
(batch B, split with the user on 2026-11-22;
[liveness-and-reflection.md](design/liveness-and-reflection.md), "The
complete install"; [debugger.md](design/debugger.md), "Hot swap and
edit-and-continue", "Exceptions"): a saved module's text installed into
the running program over DAP, the plugin and the MCP server through the
complete install, which batch A built (2026-11-27); breakpoints set again
on the new bodies; frames running old code marked; "Create Method" for an
uncaught `MessageNotUnderstood` and the forced `nil` from
`Object>>doesNotUnderstand:` when it is declined. A hot swap from text
cannot tell a rename from a removal and an addition, so it takes a rename
from its client, and a breakpoint naming a module's old id or version is
its to set again (decisions 4 and 9 there). It needs its questions
decided and a plan of its own; batch C, developing a whole application
in the debugger from an empty world, follows it.

**The debugger's stage 6: hot swap, then edit-and-continue of running
activations, and `ActivationMirror` for programs** (decided with the
user on 2026-11-11: the debugger goes on before road step 9 resumes;
[debugger.md](design/debugger.md), "Planned: the order of building
it"). Hot swap installs a saved module's changed declarations through
the MirrorBuilder's atomic install and sets the breakpoints again on the
new bodies; edit-and-continue recompiles an edited method and moves its
running activations onto the new code at a statement boundary, its
values moved by name through both bodies' variable tables, a running
activation divorced into a larger frame object through the bulk
forward; and `ActivationMirror` in `MirrorsFactory.ns` gives a program
the access to activations §8.2 asks of mirrors, withholding a shipped
activation's values ("Hot swap and edit-and-continue", decision 1,
"Evaluation never reaches the VM mirror"; the item "The activation and
thread mirrors" below). With the install, "Create Method" for an
uncaught `MessageNotUnderstood` and the forced `nil` from
`Object>>doesNotUnderstand:` when it is declined ("Exceptions"). Over
DAP, requests of ns-next's own, and in the plugin a hot-swap action.
Hot swap is split into three batches, the complete install, hot swap in
the debugger and developing in an empty world; the first is built
(2026-11-27; [liveness-and-reflection.md](design/liveness-and-reflection.md),
"The complete install"), and the second is the item above.
Stages 1 to 5 are built (2026-11-11 to 2026-11-17; "The debugging API
at the safepoint", "Launching, the start and the end", "The MCP
server", "The JetBrains plugin"): stage 5 evaluates expressions, sets
variables, decides conditions and logpoints, restarts frames and forces
returns, smart-steps into a chosen send, marks objects, shows the memory
view and folds the shipped frames, in the VM, the DAP agent and the
plugin, and `ns-next mcp` lets an agent debug a program, several
numbered sessions served at once, and read a traced session's trace
file through four tools of its own (2026-11-22; "The MCP server",
decisions 18 and 19). It needs its questions decided and a plan of its
own.

**Road step 9, an optimizing JIT with type feedback, inlining and
deoptimization**, Strongtalk's and HotSpot's class: hot code recompiled
along the receiver types the inline caches recorded, built to the
deoptimization contract road step 7c wrote and on the feedback, frames,
assembler and code zone road step 8 left for it
([execution.md](design/execution.md), "Planned: JIT tiers", "Planned:
the deoptimization contract"; the entry in "The road to a
high-performance VM" below). Designed with the user on 2026-11-04 and
2026-11-05 in fourteen decisions ([execution.md](design/execution.md),
"Planned: the optimizing JIT"): one tier, an SSA control-flow graph in
Maglev's shape, the repository's own backend, a compiler thread fed a
snapshot, customization per receiver application, traps by default,
inlining planned by frequency, unboxed numbers, frame objects for
inlined activations, partial escape analysis and invalidation per
application, in ten stages. Its first stage, the foundation without
speculation, is built (2026-11-06; "The optimizing tier's foundation"):
a budget per body that baseline code spends, a snapshot compiled at the
safepoint into an SSA graph, a linear scan that keeps values in machine
registers between interrupt points and writes them back before each,
the code emitted through the baseline's templates and installed beside
its baseline code, abandonment, and the optimize and deopt stress
modes; measured -1.45% on the geometric mean against `master`
("What the optimizing tier's foundation moved"). Its second stage,
speculation, is built (2026-11-06 and 2026-11-07; "Speculation"): a
method body's copies per receiver application and entered application,
reached by receiver-guarded cells, the push and a dispatching entry for
`super`, private lexical and interpreted sends; own slots at fixed
offsets; guards that trap at arithmetic, conditionals and sites never
executed; versions against deoptimization loops, an abandonment one
too, the last compiled without traps; the invalidation of copies by an
edit, a bulk forward and a reclaimed id, and `NS_NEXT_STRESS_INVALIDATE`;
measured -3.17% on the geometric mean against `master` ("What
speculation moved"). Its third stage, inlining, is built (2026-11-07
to 2026-11-09; "Inlining"): a plan over a tree of snapshots of the body
and its callees, by frequency under limits measured; type-cases of up
to four inlined callees in the cache's order; accessors, quick methods,
`==`, `class`, `SmallInteger` operations and indexed access as nodes;
every inlined scope at the interpreter's position in the physical
frame; blocks compiled with their home and eliminated where nothing
lets them escape, made by the exit that finds them live; the
recompilee found by walking up the stack; a frame that left at a poll
gone back into its optimized code there; and a copy freed when anything
it inlined changes; measured -34.0% on the geometric mean against
`master` ("What inlining moved"). Beside it, `Float` in machine code
is built (2026-11-09; "Floats in machine code"): `Float`'s arithmetic,
orderings, `=`, `sqrt`, sign, class tests, roundings and `asInteger`
and a `SmallInteger`'s mixed rows computed bit for bit as their leaves
compute them, through row stubs in baseline code and as tagged nodes in
optimized code, every x86_64 binary built for x86-64-v2; measured
-10.1% on the geometric mean against `master`, Mandelbrot 75% and NBody
72% faster ("What floats in machine code moved"). Its sixth stage,
on-stack replacement into optimized code, is built ahead of its turn
(2026-12-05 and 2026-12-06; "On-stack replacement into optimized
code"): a frame interpreted at a loop's backward jump enters its copy
at the poll of the loop's head once every fact the code past the poll
assumes holds, a reified frame the copy's optimized twin ("A reified
frame enters the copy's twin").

When the work returns to road step 9, its next stage is the **fourth, inlined frame objects
and the non-local return into an inlined home**, with `NS_NEXT_STRESS_INLINED_FRAMES`
("Planned: the optimizing JIT", "Closures, frames and non-local return
in inlined scopes", "Stages"), which lifts the plan's rule that sends
every callee whose scope would create a block that escapes; it gets its
design questions and its plan when it comes up.
Beside them stand what the first three stages left (the items under
step 9) and what the baseline's stages left to the steps after them
(the items under step 8).

Road step 8 is complete (2026-11-04): the baseline JIT, Cog's class,
in six stages ("The baseline JIT's foundation", "Sends, returns and the
exit that materializes", "The entry at a send", "Stage 4: closures,
non-local return, allocation and the barrier", "The code zone", "When a
body is compiled", "Polls and the depth check", "Stages"): `ns-memory`'s
doubly mapped code zone and the entry into machine code, `ns-assembler`
with the x64 and AArch64 encoders, and in `jit/` the
macro assembler of the VM's idioms and its register roles, the stubs and
the baseline compiler's one exhaustive `match`; a cached send calls
through a machine-readable cell beside its cache entry into the callee's
machine code or a stub, the callee returns by `ret`, the miss leaf
compiles a callee from inside machine code, and an exit at any depth
materializes every compiled frame; an interpreter's send calls a
compiled callee's machine code through a call stub, and every compiled
body is entered wherever it runs. Stage 4 put the rest in machine code:
eden's bump and the write barrier inline, the own slots, instantiation
and the initializers as compiled calls, `MakeClosure` and a closure's
activation as a compiled call through the closure stubs, the outer
locals, the futures and their forcing by `resolve`, and the cut of a
non-local return; every body compiles lean, its frame reified only in a
twin compiled on demand. And it made everything that grows reclaimable:
the code zone is compacted and frees the code of dead bodies, the exit
budget decays and an abandoned body is revived, a program-made symbol
takes no number and dies with its object, every table beside the object
space has a growth limit, the site ranges slide at a full collection,
and committed memory is given back by a band and a damping. Measured
with three builds a side, the geometric mean over twenty-three sources
is 54.6% faster than `master` and 5.7% faster than stage 4's tree before
the reclamation ("What reclamation moved"); `bench_megamorphic` (+2.8%),
`bench_recursion` (+0.7%) and, against that tree, `bench_signal` (+0.9%)
were slower, each item below. Stage 5 brought back into machine code
the frames that ran interpreted to their return: an interpreted
backward jump switches its frame into the body's machine code at the
loop's head, the body compiled at its 40th such jump if it has none
(`jit::back_edge_ready`, `jit::at_back_edge`), a frame that left its
machine code for a poll's safepoint goes back into it once the
safepoint is served, a compiled push makes one compare for the depth
and a safepoint request, and the depth count, measured in `rbp`, stays
in its machine word. Measured with three builds a side, the geometric
mean over the twenty-three sources is 8.6% faster than `master`,
stage 4's tree,
`bench_megamorphic` 85.1%, `bench_new` 38.3%, Havlak 2.9% and DeltaBlue
4.5%, Queens' +2.6% the code's placement ("What on-stack replacement
moved"). Stage 6 is all of it on AArch64, on Linux and Apple's
platforms, Windows on ARM staying interpreted: the AAPCS64 roles mapped
one to one from x64's, the return address in a 16-byte slot on `sp`
behind three operations of the call convention that encode on x64 as
nothing, `jmp` and `call`, and the suite run under `qemu-aarch64` in
Docker in the gate group `aarch64`, beside `linux`, both at the end of a
batch ("Fixed registers and the calling convention", "The native stack
carries the return addresses", "Tests"); AArch64 is unmeasured, since
QEMU times nothing. Road step 8 as a whole, Cog's class, for x64 and
arm64, is "The road to a high-performance VM" below.
Road step 7 is complete: 7c wrote the contract the JIT tiers build
to ([execution.md](design/execution.md), "Planned: the deoptimization
contract"). The step between 7 and 8 is built: `Closure>>whileTrue:` and
`whileFalse:` and `Array>>do:` are Newspeak loops, whose sends the JIT
sees through
([core-library.md](design/core-library.md), "Real bodies for control
flow and `do:`"); before the JIT they cost: `bench_do.ns` is 61%
slower, Bounce 17%, CD 3.3%, the geometric mean 4.8%, which the
baseline JIT is to recover by inlining the loops' sends
([execution.md](design/execution.md), "What Newspeak loop bodies
moved").

7a′, 7b and 7a are built. The register windows overlap, in Cog's layout
-- the arguments, then the header, then the other registers, the
header's words left out of the register numbering and 13 words in every
build -- so a send's own callee lies on its caller's slots, which are its
first registers, and its arguments are copied into no window of its own
([execution.md](design/execution.md), "Overlapping register windows").
Built in two stages, each measured against the tree before it: the first
-- a send's arguments contiguous slots or consecutive sources read in
place, the argument buffer gone -- no program slower than `master` with
its builds separated and twelve of twenty-four faster ("What contiguous
arguments moved"); the second level with the first on the geometric
mean, -0.09%; of the two programs slower with their builds separated,
DeltaBlueTon80 is still 0.9% slower once its causes the code could fix
were fixed, and Mandelbrot is level ("What overlapping windows
moved"). Neither a push nor a pop writes a scratch register: the
leftover analysis finds what a frame may read before writing it, the
decoder refuses image code that reads it, and every trace of the stack
nils it ("What the leftover analysis moved";
[memory.md](design/memory.md), "What the collector traces"). A
running activation is suspended into its frame and resumed from it lazily,
the landing point of every later deoptimization, and a sixth stress mode
runs every golden on from suspended frames
([execution.md](design/execution.md), "Suspending and resuming"); every
running activation is a frame of tagged words in one reservation of the
heap's, every word of which is traced, with no stack map, walked frame by
frame (`Heap::trace_stack`), and measured no slower than the stack
of entries before it -- nineteen of twenty-four programs faster, the rest
level, with three builds a side that vary the block layout inside
`vm::run` ([execution.md](design/execution.md), "What frames as words
moved"). Road step 6 and `new` as compiled code are built, so a factory
and the initializers are compiled code the JIT tiers will compile like any
other.

**What 5b1 cost.** Measured in release, three pinned builds a side, against
master (`4c6fe489`) and task by task: every program within noise, but
`bench_megamorphic.ns`, +1.3-2.1% after the private and super accessor
check, at the edge of build noise and not diagnosed ("Planned: performance
and representation" below). Everything up to road step 6 on the road
is built, and `new` as compiled code, road steps 7b, 7a and 7a′, 7c's
contract and the loops' Newspeak bodies after it;
each step has its entry in [PROGRESS.md](PROGRESS.md), and the whole road is below.

**Measuring.** The protocol is [execution.md](design/execution.md)'s "What
removing the re-entries moved"; every compared binary, the current tree
included, is built with the same explicit `RUSTFLAGS` (`CLAUDE.md`,
"Working in this repository"), and the three builds a side vary the block
layout inside `vm::run` as that section says, and the current tree's
three lay the code zone out at three paddings as "What reclamation moved"
says. Seven of the eleven measurement sources are
under `benchmarks/micro/`, `bench_signal.ns` the one an exception's
handler search moves and `bench_while.ns` the one that runs `whileTrue:`
and `whileFalse:` over blocks held in slots, which the compiler does not
inline; the other four -- `bench_new.ns`,
`bench_new2.ns`, `bench_newarg.ns` and `bench_do.ns` -- are not in the tree
and must be written out from [execution.md](design/execution.md), "What
spec-conformant lookup moved", never reconstructed from a prose
description: a reconstruction runs and prints the right answer while
measuring something else. The Are We Fast Yet benchmarks are in the tree
and measured as [execution.md](design/execution.md), "The Are We Fast Yet
benchmarks", describes.

## The road to a high-performance VM

Decided with the user on 2026-09-29, in this order: nine numbered steps,
with the compact instruction encoding after road step 2 and real Newspeak bodies
for the control-flow loops between steps 7 and 8. Steps 1 to 6 give a very good
interpreter on a modern object representation; road step 8 reaches Cog's class,
road step 9 Strongtalk's and HotSpot's, measured against Java with the Are We
Fast Yet benchmarks (Newspeak versions in `prior-art/somns/core-lib/Benchmarks`,
Java counterparts in `benchmarks/are-we-fast-yet/java/`, Python ones in
`benchmarks/are-we-fast-yet/python/`) and `prior-art/newspeak-benchmarks`.

- **Step 1, the memory layer -- built** (`crates/ns-memory`;
  [memory.md](design/memory.md), "The memory layer").
- **Step 2, first plan, large integers -- built**: `LargeInteger` for
  §5.1.1's unbounded integers, adapted from `num-bigint` and `num-integer`.
  [core-library.md](design/core-library.md), "Large integers".
- **Before step 2's second plan, the Are We Fast Yet benchmarks** (decided
  with the user on 2026-09-29, so that every later step is measured on real
  programs rather than only on the microbenchmarks under `benchmarks/micro/`).
  The Newspeak versions in `prior-art/somns/core-lib/Benchmarks` come into
  `benchmarks/are-we-fast-yet/newspeak/`, each a module of the harness's project,
  verified under both lowerings against `benchmarks/are-we-fast-yet/newspeak.toml` and measured as
  [execution.md](design/execution.md), "The Are We Fast Yet benchmarks",
  describes. Each one widens the platform on demand, as `CLAUDE.md` asks,
  so the Newspeak side grows with them. Stage 1 -- Sieve, Permute, Queens,
  Towers, Bounce, Storage and List, with the harness -- is built, and
  follows Primordial Soup's protocol and module shape (decided with the
  user on 2026-09-30, for stage 1). Stage 2 (Mandelbrot, NBody, Richards,
  and Primordial Soup's Ton80 Richards beside them) is built and follows
  Primordial Soup's protocol, as stage 1 does (decided with the user on
  2026-09-30). Stage 3 is built: DeltaBlue, Havlak, CD and Json, and
  Primordial Soup's DeltaBlue as `DeltaBlueTon80`, in Primordial Soup's
  protocol (decided with the user on 2026-10-01).

  Each benchmark file carries a header naming its upstream, and
  `THIRD-PARTY-NOTICES.md` has SOMns's and Primordial Soup's entries;
  `Mandelbrot.ns`, `Havlak.ns` and `CD.ns` keep their upstream files' own
  licence texts in their headers.

  The baseline over all sixteen -- the fourteen Are We Fast Yet benchmarks
  and Primordial Soup's Richards and DeltaBlue -- is recorded in
  [execution.md](design/execution.md), "The Are We Fast Yet benchmarks":
  three pinned release builds of `7afe9a6`, pooled, as that document's
  measurement protocol asks (decided with the user on 2026-09-30).
- **Step 2, second plan, the eight-byte value -- built**, on the arena:
  one tagged 64-bit word -- a `SmallInteger` of 61 bits, a `SmallFloat64`,
  the constants `nil`, `true` and `false`, and handles -- with every other
  number a `LargeInteger`, a boxed `Float` or a `Fraction`.
  [object-model.md](design/object-model.md), "Values and objects".
- **After road step 2, the compact instruction encoding -- built**,
  designed against the one-word value from the dispatch findings of "Where
  the 3% goes": one eight-byte slot per instruction, side tables for the
  rest, measured before it was built (designed with the user on
  2026-10-02, built the same day).
  [execution.md](design/execution.md), "The compact instruction
  encoding".
- **Step 3, the object space -- built.** One header word (the application
  id as the cache guard, the identity hash, format, size, GC bits, a `LargeInteger`'s
  sign) and a class word, the fields inline, variably sized objects in one
  VM-owned space with byte-offset handles. Built in two plans (decided with
  the user on 2026-10-03), as road step 2's value was built on the arena
  first. **3a, the representation -- built** (2026-10-03,
  [its plan](superpowers/plans/2026-10-03-1338-ns-next-object-representation.md)):
  the final layout of an object's words, then on the arena; every object
  kind a format, class objects, closures and reified frames among them, and
  the frame arena gone; strings and symbols
  byte- and 32-bit-indexed objects, `Symbol` under `String`; per-heap ids
  for mixins, applications and code, the application cache keyed by them;
  the image's frames object records, sized in a first pass before anything
  is allocated. [object-model.md](design/object-model.md), "The object
  layout"; [image-format.md](design/image-format.md), "Frames are object
  records", "Two passes". **3b, the space -- built** (2026-10-03,
  [its plan](superpowers/plans/2026-10-03-1934-ns-next-object-space.md)):
  the arena replaced by one space in `ns-memory`'s reservation, handles
  64-bit byte offsets, bump allocation writing each object in place, the
  overflow word, the mark bit in the header and sliding compaction through
  a live-word bitmap. [memory.md](design/memory.md), "The object space";
  [execution.md](design/execution.md), "What the object space moved".
- **Step 4, generations -- built** (2026-10-04,
  [its plan](superpowers/plans/2026-10-04-2030-ns-next-generations.md)):
  eden and two survivor spaces below the old space, a Cheney scavenger with
  age-based tenuring, a remembered bit and set behind the store accessors'
  write barrier, large objects allocated old, a full collection that
  compacts both generations into the old space, an image load that tenures
  once before the graph pass allocates old, and a fifth stress mode that
  verifies the remembered set and poisons the vacated nursery.
  [memory.md](design/memory.md), "Generations";
  [execution.md](design/execution.md), "What generations moved".
- **Step 5, mirrors and atomic installation** (decided with the user on
  2026-10-05), in two plans (decided with the user on 2026-10-17), as road
  step 3 was. **5a, mirrors that read -- built** (2026-10-18,
  [its plan](superpowers/plans/2026-10-17-2355-mirrors-that-read.md)): a
  seventh shipped module, `MirrorsFactory.ns`, behind `platform mirrors`,
  whose `ObjectMirror` and `ClassMirror` lead to mixin, class declaration,
  method and slot mirrors in Primordial Soup's protocol with the canonical
  `ClassMirror` split; a mirror sends its reflectee nothing, reads only the
  slot a name names, and hands out no value it reached through a shipped
  level, a class mirror reached by navigation holding the way to its
  class rather than the class; a mixin reified as one kernel-private
  `Mixin` object per mixin per heap, each mixin knowing its enclosing
  mixin and its module's text, and an image record of its own for it; the
  mirror table past 256 rows. [liveness-and-reflection.md](design/liveness-and-reflection.md),
  "Mirrors that read". **5b, MirrorBuilder and atomic installation**, on
  `become:` as an eager bulk forward after Primordial Soup's, reached only
  through mirrors, in two plans (decided with the user on 2026-10-18).
  **5b1, the VM's half of live editing -- built** (2026-10-18,
  [its plan](superpowers/plans/2026-10-18-1236-become-and-recorded-guards.md)):
  every version of a mixin answers the one id it was first registered
  under, the row holding the current version, its enclosing mixin's id
  and its module's text, so a fresh mixin is installed under an old one's
  id (`Mutator::replace_mixin`) -- Primordial Soup's forward of a mixin,
  done on the Rust side -- and the hidden nested-class slot, the shipped
  world's maps and the reflection leaves name a mixin by its id; `become:`
  as one bulk forward inside one VM-mirror leaf, which validates every
  pair, copies the identity hash, rewrites every reference in one walk of
  the roots and the heap, keeps the remembered set and flushes every
  inline cache, its lock refusing anything but an ordinary instance of a
  class that is no builtin and whose mixin is not shipped; and the
  recorded guard of an activation whose code addresses its own slots,
  recorded at the push only for a receiver that has the entered level, and
  of a private or super slot accessor's cache entry, one compare on the
  hot path and a walk of the receiver's chain on a mismatch, so a
  receiver the forward replaced is never written in the old layout.
  [object-model.md](design/object-model.md), "`become:` is an eager bulk
  forward", "What a slot access checks";
  [liveness-and-reflection.md](design/liveness-and-reflection.md), "An
  edit replaces the mixin under its id". **5b2a, MirrorBuilder and atomic
  installation -- built** (2026-10-18,
  [its plan](superpowers/plans/2026-10-18-2138-mirror-builder-and-atomic-install.md)):
  a minimal MirrorBuilder after Primordial Soup's `Mirrors.ns` and the
  canonical Newspeak's `AtomicInstaller.ns`, reached from the mirrors of
  5a: edits of a class's slots, factory and initializer, through its
  header, of its instance-side and class-side methods and of its lazy
  slots, staged as source apart from the live system, each checked as it
  is staged, and compiled at run time from the module's current text; an
  atomic install, one leaf with no safepoint in its commit, that reaches
  every application of an edited mixin and their subclasses (§6.2),
  records a successor for every level whose slots stayed, migrates the
  instances whose layout changed by their fields' declaring level and name
  and forwards them on the Rust side; every edit to a shipped mixin
  refused. **5b2b, edited programs in images -- built** (2026-10-19,
  [its plan](superpowers/plans/2026-10-19-1702-edited-programs-in-images.md)):
  every declaration holds its own text, its nested declarations cut out,
  and a module's text is assembled from them; an edited program written
  to an image through the ids and loaded back edited, the code an older
  version runs in the code table and every frame naming its body; the
  program's source in every image unless `--strip-source`; and a program
  loaded from an image with source editable, so every golden goes through
  `build` then `load` again. **5b2c, reclaiming ids -- built**
  (2026-10-20,
  [its plan](superpowers/plans/2026-10-20-1318-reclaiming-ids.md)): a
  full collection gathers, while marking, the ids the live objects name
  and frees every application, guard id, successor entry, module tree of
  mixin ids, superseded version, code id and cache range nothing names
  any more, scrubbing from the caches exactly the entries that named a
  freed id; every table mints its smallest free row first and gives its
  trailing free rows back; running out of guard ids requests a full
  collection; the table of reified mixins and the application cache are
  weak; a mixin's nested declarations are named by id; and a nested
  class's cache slot holds a serial per creation, so a forward can no
  longer lose a cyclic-definition diagnosis. **The complete install --
  built** (2026-11-27,
  [its plan](superpowers/plans/2026-11-27-1554-complete-install.md)):
  several builders installed as one through three VM-mirror rows, a
  superclass change evaluated for every class object the program reaches
  in creation order, nested classes added, replaced and removed -- a
  removed one living on obsolete and carried by an image --, renames,
  access changes and a module's identity changed in place, modules
  declared from source, and the invalidation scoped to what an install
  re-applies. Not built: a shape-changing `setClass:`, editing kernel
  methods, `ActivationMirror` and edit-and-continue ("Planned: images,
  liveness and reflection" below).
  [liveness-and-reflection.md](design/liveness-and-reflection.md),
  "A MirrorBuilder and an atomic install", "Edited programs in images",
  "What the id has to carry"; [object-model.md](design/object-model.md),
  "An application has two ids";
  [image-format.md](design/image-format.md), "Edited programs in the
  image"; [memory.md](design/memory.md), "Weak references".
- **Step 6, inline allocation in the interpreter -- built** (2026-10-22,
  [its plan](superpowers/plans/2026-10-22-0008-inline-allocation.md)): a
  bump cursor in the reservation, eden's top, and one comparison against
  a limit below the scavenge threshold before the cold `allocate_block`;
  the headers of instances, closures, frames and boxed floats
  precomputed; a code-id cache per body, checked against its heap's
  epoch; `Array new:`, `MakeArray` and `MakeVector` with no `Vec`; and
  `new` of a class whose application runs no code as a bump and a nil
  fill, with no walk. [memory.md](design/memory.md), "Inline allocation";
  [object-model.md](design/object-model.md), "Instantiation";
  [execution.md](design/execution.md), "What inline allocation moved".
- **After step 6, `new` as compiled code -- built** (2026-10-22,
  [its plan](superpowers/plans/2026-10-22-2051-compiled-new.md)): the
  primary factory is a body the compiler synthesizes -- allocate, run the
  class's initializer, answer the instance -- on the metaclass's factory
  entry, reached by ordinary dispatch and the inline caches; each mixin
  carries a full, an own-part and a standalone initializer body, with its
  clause messages' arguments lowered inline, and each level's initializer
  invokes its superclass's from inside its own activation; the Rust walk
  and road step 6's `new` without an activation are gone. A level a `<:`
  clause added reached from outside is an ordinary class of its mixin; a
  declaration without a body is the mixin application it writes, its own
  code resolving in its own scope; and a nested-class accessor's cache hit
  is a guard and one field load. [object-model.md](design/object-model.md),
  "Instantiation", "Mixin application", "The nested-class accessor";
  [compiler.md](design/compiler.md), "The three initializer bodies".
- **Step 7, an execution model for compiled code**: frames interpreted and
  compiled code share, a calling convention, GC maps for compiled frames, and
  deoptimization metadata, which the debugger needs as much as the optimizer.
  Decided with the user on 2026-10-24, in four parts and this order.
  **7b is built**: a running activation is suspended into its frame
  object, what the frame cannot hold kept in a side table of the heap, and
  resumed lazily, only the top coming back onto the stack and each sender
  when something returns or unwinds into it (Primordial Soup's
  `CreateBaseFrame`, Cog's `makeBaseFrameFor`); `NS_NEXT_STRESS_SUSPEND`,
  the sixth stress mode, runs every golden on from suspended frames, and
  the decoder refuses every frame not marked uncontinuable
  ([execution.md](design/execution.md), "Suspending and resuming";
  [image-format.md](design/image-format.md), "Planned: suspend and
  resume"). **7a is built**: frames as words with a fixed header, every
  word tagged, in one contiguous reservation of `ns-memory`, the depth
  limit kept and a byte bound added only as a net
  ([execution.md](design/execution.md), "Representation", "The depth
  limit"), kept because the interpreter measures no slower in release --
  no program slower with its builds not overlapping `master`'s, nineteen
  of twenty-four faster ("What frames as words moved"). **7a′ is built**:
  register windows that overlap, the caller's outgoing arguments being
  the callee's first registers, in Cog's layout, built in two measured
  stages ([execution.md](design/execution.md), "Overlapping register
  windows"), the first -- contiguous arguments read in place -- faster
  than `master` on twelve of twenty-four programs ("What contiguous
  arguments moved"), the second level with the first on the geometric
  mean ("What overlapping windows moved"), with neither a push nor a pop
  writing a scratch register ("What the leftover analysis moved").
  **7c is written** (2026-10-27): the deoptimization contract and the
  protocol between interpreted and compiled frames
  ([execution.md](design/execution.md), "Planned: the deoptimization
  contract") -- compiled frames at the interpreter's positions on the
  activation stack, no header word written on the hot path, return
  addresses on the native stack of the thread that runs the
  interpreter, every compiled frame
  materialized as interpreted ones at machine code's exit to the run
  loop, before any observer runs; deoptimization and on-stack
  replacement of baseline frames in place, of optimized frames lazily
  through the suspended frames of 7b; metadata only at interrupt points.
- **Between steps 7 and 8, real Newspeak bodies for `whileTrue:`,
  `whileFalse:` and `do:` -- built** (2026-10-27,
  [its plan](superpowers/plans/2026-10-27-1529-loop-bodies.md)):
  `Closure>>whileTrue:` and `whileFalse:` are the loop the compiler
  inlines, `^[self value] whileTrue: [body value]`, and `Array>>do:` reads
  its size through its leaf and walks it with an inlined `whileTrue:`
  sending `at:` and `value:`; the mirror rows, the native loops and their
  continuations are gone, and nothing a program can see changed but the
  level at which a recursion through a loop over blocks held in variables
  overflows, now that `Closure>>whileTrue:` is a counted activation. The
  reference lowering lowers a loop over two block literals as a naive loop
  of `value` sends to real closures, whose activations are exempt from the
  depth count. [core-library.md](design/core-library.md), "Real bodies for
  control flow and `do:`"; [compiler.md](design/compiler.md), "What it
  emits"; [execution.md](design/execution.md), "What Newspeak loop bodies
  moved".
- **Step 8, a baseline JIT -- built**, Cog's class, for x64 and arm64, to the
  contract of 7c, designed ([execution.md](design/execution.md),
  "Planned: the baseline JIT"), its first two stages built (2026-10-27,
  [their plan](superpowers/plans/2026-10-27-2047-baseline-jit-foundation.md);
  "The baseline JIT's foundation"), its third, sends and the caches in
  machine code, built (2026-10-29,
  [its plan](superpowers/plans/2026-10-28-1928-jit-sends.md); "Sends,
  returns and the exit that materializes"), the entry into machine code
  at its cost built (2026-10-29,
  [its plan](superpowers/plans/2026-10-29-2030-jit-entry-cost.md); "The
  entry at a send"), its fourth, closures, non-local return, allocation
  and the write barrier in machine code with the reclamation of
  everything that grows, built (2026-11-01,
  [its plan](superpowers/plans/2026-10-30-0103-jit-closures.md); "Stage
  4: closures, non-local return, allocation and the barrier", "The code
  zone"), its fifth, on-stack replacement at an interpreted backward
  jump, the return into machine code after a poll's safepoint and the
  one compare at a compiled push, built (2026-11-03,
  [its plan](superpowers/plans/2026-11-02-2051-jit-osr.md); "When a body
  is compiled", "Polls and the depth check"), 8.6% faster than `master`
  on the geometric mean over twenty-three sources and no program slower
  but Queens, by the code's placement, the depth count left in its
  machine word after `rbp` measured no faster ("What on-stack
  replacement moved"), and its sixth, the AArch64 encoder, built
  (2026-11-04, [its plan](superpowers/plans/2026-11-03-2047-jit-aarch64.md);
  "Fixed registers and the calling convention", "The native stack carries
  the return addresses", "Tests"), the JIT compiled for AArch64 on Linux
  and Apple's platforms and its suite passing under QEMU, x64's machine
  code byte for byte unchanged and AArch64's unmeasured.
  Left to it, and measured: whether a send calls through its cache cell
  or through a patched direct call, which stage 3's measurement could not isolate
  ("What sends in machine code moved"); and the code zone's default size,
  16 MiB today (`jit::DEFAULT_ZONE_BYTES`), a first guess, which no
  measured program fills: none compacts it in a run of one iteration
  since the guarded nested-class stub ended CD's churn
  ([execution.md](design/execution.md), "Sends, returns and the exit that
  materializes"). What the stages so far leave to the ones
  after them (noted in their reviews and measurements, 2026-10-27 to
  2026-11-01):
  - **Without allocation, a rarely exiting body still spends a bounded
    share interpreted.** In a run that allocates nothing the exit counts
    never decay, and an abandoned body is revived only by its interpreted
    entries: 4,096 of them, doubling at each further abandonment up to
    65,536 (`jit::REVIVAL_ENTRIES`, `jit::MAXIMUM_REVIVAL_DOUBLINGS`;
    [execution.md](design/execution.md), "The baseline JIT's
    foundation"). A body that exits once in N calls so runs 64·N calls in
    machine code between waits of at most 65,536 interpreted calls: an
    interpreted share below 65,536 / (65,536 + 64·N), about half for an
    exit in a thousand calls and a tenth for one in ten thousand, where
    an always-exiting body should be interpreted. Telling the two apart
    needs the count of the body's calls in machine code, which the hot
    path does not keep; whether to count them, or to pace the decay by
    something other than allocation (polls, entries), is open. Stage 4's
    measurement found no program that needs it: of the twenty-three
    sources only CD and `bench_signal` abandon a body at all, and both
    allocate ([execution.md](design/execution.md), "What reclamation
    moved").
  - **A block the interpreter pushes above its sender's window pays the
    bridge** (accepted with the user on 2026-10-29 until stage 4, which
    left these pushes to it): an
    interpreted `value` send and its kin call a block's machine code
    through the closure call stub, as a method's (`jit::called_closure`),
    once a push of the block has written its machine entry row,
    and every compiled send that activates a block calls it through a
    closure stub, but the interpreter's own pushes of a block -- for
    `ifTrue:` and its relatives sent a block that is no literal,
    `ifNotNil:` and its relatives, a mirror row's failure block, a
    future's computation -- are entered at the push, an entry that costs
    about 8.5 ns more than interpreting a one-instruction block -- the
    switch, `jit::run_machine_code`, `jit::entered`, the entry stub saving
    and restoring eight registers ([execution.md](design/execution.md),
    "What the entry at a send moved"). Of the bridge
    itself, `run_machine_code` still clones two `Rc`s at every
    entry, the zone's and the entry block's; and `vm::run_stretch`'s
    `Transfer::Stopped` arm repeats the five reloads of its `Switched`
    arm, left as it is since a change there costs a codegen round for
    nothing measured.
  - **A call refused at the depth bound is counted nowhere.** A call the
    callee's own prologue refuses -- at the depth limit's bound, which
    the machine words' `DepthLimit` keeps at L while a
    `doesNotUnderstand:` handler holds the reserve -- answers
    `Called::Refused`, and the interpreter pushes the callee; no exit
    budget counts it, only the statistics' `exits` and `pushes_refused`
    (`jit::called`). So a
    recursion that stays at the bound pays a round trip through the call
    stub on every send that no budget stops: correct, only slow
    ([execution.md](design/execution.md), "The entry at a send", "A
    refusal is the push's"). Whether such a refusal should spend the
    callee's exit budget, or the bound be read before the call, is open.
  - **A leaf call costs more than the interpreter's step for the same
    target**: the leaf stub's leaf decides the send again
    (`inline_cache::act_at`) for every target but a slot accessor its send
    hit on its site's own cell directly -- a builtin class's accessor, a
    slot accessor whose field lies past the stubs `jit::stub_entry`
    assembles -- writing a frame for a sender machine code pushed, and
    the mirror method leaf finds its send's selector and argument count by
    a hash lookup of the call's return address (`JitState::call_site`).
    Reading the selector and argument count where the leaf can reach them
    without a lookup would remove most of what remains. Such a call costs
    about 3.4 ns (measured 2026-10-31, when 83 million of CD's 85 million
    leaf calls a run were `Float`'s); `Float`'s operations no longer make
    it, run by row stubs and nodes instead ("Floats in machine code" in
    [execution.md](design/execution.md)), nor do `Integer`'s bit
    operations, sizes, identities and a String's `at:` since their row
    stubs (2026-12-05), and of what still does, `Array new:` is the
    hottest left ("`Array new:` through two leaf calls" under "Planned:
    performance and representation").
  - **`jit::entered` is `#[cold]`**, though every push of a compiled
    body that is no send -- a block the interpreter pushes itself among
    them -- enters through it, and so does the push that revives an
    abandoned body; since stage 4 made a closure's activation a compiled
    call, fewer pushes reach it, and its placement is to be measured
    again.
  - **The cut exits at every unwind marker, `on:do:`'s too, and calls a
    leaf per frame it passes** (`jit/cut.rs`; [execution.md](design/execution.md),
    "Stage 4: closures, non-local return, allocation and the barrier").
    An `on:do:` activation runs nothing when an unwind pops it -- the
    unwinder answers a block only for `ensure:` and `ifCurtailed:` -- so
    the cut could pop it as it pops any frame, and an `ensure:` or
    `ifCurtailed:` whose block has run (`complete` set) likewise; a `^`
    out of a protected block now exits instead. And Rust reads no native
    stack, so the walk to the home costs a leaf call per frame above it:
    whether a `^` from a block several calls deep below its home is worth
    a walk in machine code that hands the frames over at once is to be
    measured with the stage.
  - **A cell of a body an exhausted zone holds calls the miss leaf on
    every hit.** A compaction points the cells of every body it frees at
    the miss stub (`jit/zone.rs`), which is right while the body may
    compile at its next due entry. While the zone is exhausted and the
    body does not fit the room left (`JitState::may_compile_now`), the
    miss leaf decides the send, compiles nothing, refuses the call and
    writes the miss stub back, so every hit costs a leaf call and an
    exit until a retry ends the exhaustion -- a wait the doubling of the
    retries lets grow with the run ([execution.md](design/execution.md),
    "The code zone"). A stub of its own for such a cell, which refuses
    the call at once without the leaf and which the end of the exhaustion
    rewrites to the miss stub, would save the leaf call per hit; it is
    not built, because those hits are held compiles that pay towards the
    retry, a stub would need its own way to count them, and an exhausted
    zone needs a body that does not fit in a zone smaller than any
    measured program's (the default zone holds 16 MiB). Worth building
    if a measurement shows a run that stays exhausted.
  - **A body shared by two interpreters would ping-pong between their
    zones.** A body's `JitSlot` names one zone, and `jit::note_entry`
    compiles a body whose slot names another into the running
    interpreter's, so two interpreters running one `CompiledCode` in turn
    would compile it again at every switch, each compile leaving its old
    code in the other's zone until that zone is compacted. No
    body is run by two interpreters today; if code comes to be shared,
    the slot holds code per zone or the stale copy is reclaimed.
  - **`load_frame_register` has no unchecked variant.** Every frame
    register a template loads is checked against the dead-register poison
    in a debug build, as the interpreter checks a read; a send's argument
    placement reads only registers the interpreter reads, so stage 3
    needed none, but a copy the interpreter does not treat as a read
    would.
  - **The idioms' scratch register is guarded by a `debug_assert!` alone**
    (`r11`, `x9` under AAPCS64, `load_frame_register`): a template that kept a value in it
    across an idiom would be found only by a debug build that reaches it.
  - **A panic inside a leaf aborts the process**, by design, since nothing
    unwinds through machine code; a debug build's dead-register read
    inside a leaf therefore ends the whole test run rather than failing
    one test. A leaf that is to report such a defect returns it as a
    value, as a template's read does (`ExitKind::DeadRegister`).
  - **Paths no gate runs** (2026-11-04): `images`, `caches` and the
    benchmark programs run on Linux x64 alone, on a pull request
    (`.github/workflows/tests.yml`); the stress modes run on Linux x64 at
    a pull request and on Linux x64, macOS on Apple silicon and Windows
    x64 nightly (`.github/workflows/stress.yml`), never on Linux AArch64,
    which the gate group `aarch64` reaches under QEMU, when the user asks,
    with no benchmark program. The code
    zone's BSD paths are checked by clippy alone (`memory`) and never
    ran; Apple's JIT runs on GitHub Actions' macOS runners, but QEMU
    models no incoherent instruction cache, so a missing flush on Linux
    AArch64 would pass the `aarch64` group.
  - **AArch64's speed is unmeasured** (2026-11-04). QEMU checks
    correctness only and times nothing, so whether the port's code is
    fast -- the 16-byte return-address slot, the `movz`/`movk`
    constants without a literal pool, the `call_unentered` sequence at
    every entry at a push, a conditional branch's one `b.cond` -- and
    whether the codegen budgets x64 is held to have an AArch64 analogue,
    needs real hardware to measure on, which the project does not have
    ([execution.md](design/execution.md), "Stages").
  - **Windows on ARM runs interpreted** (2026-11-04). `build.rs` sets
    `cfg(ns_jit)` for AArch64 on Linux and Apple's platforms only. Much
    of what the JIT needs there exists: the encoder never uses `x18`,
    the register Windows reserves, so `Roles::of_abi(Abi::Aapcs64)` would
    serve, and `ns-memory`'s Windows code zone and native-stack bounds
    exist and build for that target. What is open is whether Windows on ARM's
    convention and unwinding differ from AAPCS64 in anything a stub
    crosses -- the entry, the leaf shim, the stack probes and the
    unwinder that finds machine code on the stack -- and a machine to
    run it on: no gate builds the JIT for `aarch64-pc-windows-msvc`
    (`release-checks` lints it without one), and nothing of it has ever
    run ([execution.md](design/execution.md), "The baseline JIT's
    foundation").
  - **Small leftovers**: `ns-memory`'s `map_code` is an `unsafe fn` though
    its safety section asks nothing of its caller; the leaf shim could be
    `unsafe extern "C"`; `crates/ns-assembler/tests/encoding_sources.rs`
    reads a raw string as an ordinary one.
  - **What stage 4's reviews and measurement left** (2026-10-30 to
    2026-11-01), none of them a wrong outcome:
    - *A rarely taken path costs an exit*: an object whose header's guard
      is `DispatchId::NONE` -- its application past `DispatchId::LIMIT` --
      exits at every own-slot access; a closure stub declines to copy a
      block's arguments past the ordinary end, so the interpreter's push
      grows the stack, where the growth leaf could make the room; a block
      whose code id lies past the machine entry table's 2^20 rows is
      always called by the interpreter; a future's clause end, which
      exits for a future among a leaf's operands ("A future as a leaf's
      operand leaves machine code" below), is unmeasured.
    - *The decay and the revival walk whole tables*: every scavenge
      halves the exit count of every installed body
      (`JitState::decay_exits`), and every revival writes every cell
      that names the refusing stub afresh by a walk of every site, block
      and global row (`InlineCaches::refresh_all_cells`), at most once
      per scavenge or compile trigger. Neither is measured on its own;
      the final measurement shows no program slower for them.
    - *Statistics*: `JitStatistics::send_exits` does not count a call
      refused at an interpreter's send, which only `exits` counts; and
      `ns-next bench --collector-statistics` prints neither the JIT's
      statistics nor `CollectorStatistics.decommits`, so the final
      measurement read them from a binary with a temporary print.
    - *Tests*: the private and `super` accessor stubs reached through a
      polymorphic block's cell or a global row -- the row's
      `ROW_CHAIN_START` word, the shift by sixteen -- are reached by no
      test, a defect there costing speed only; the barrier's tests and
      most long-run tests of the reclamation (`tests/collector.rs` whole,
      the million program-made symbols, the churn of families, the rare
      exit with allocation) compile only with debug assertions, so the
      `release-checks` build runs few of them; the remembered set's limit
      request that machine code's barrier makes through `Heap::remember`
      is reached by no test of its own; the instantiation test of the
      refusals the inline bump does not make
      (`instantiations_the_inline_bump_does_not_make_answer_as_interpreted`
      in `tests/jit.rs`) holds their outcomes to the interpreter's but
      not that the refusing send ran in machine code; and the class-format
      check of `MacroAssembler::load_instance_header` is reached by no
      program, since a factory body's receiver is always a class object.
    - *Code that says less than it could*: `Heap::machine_word_count_bits`
      builds a header of guard `DispatchId::NONE` and format
      `FixedPointers` and relies on both encoding as 0, where an accessor
      of `heap/header.rs` for a word count's bits would state it.
    - *Wasted writes*: a compaction fills the room it frees with stops
      and a site slide writes vacant cells over ranges that the shrink
      after the collection then gives back (`jit/zone.rs`,
      `InlineCaches::vacate_sites`), dirtying pages just before they go;
      a cost only, worth changing if a measurement shows it.
  - **What stage 3's reviews left** (2026-10-28 and 2026-10-29), none of
    them a wrong outcome:
    - *The architecture scan's blind spots*: `tests/jit_architecture_split.rs`
      sees an `x64` path or `use`, not a `Register(n)` built directly, a
      register re-exported from `macro_assembler.rs`, or an alias declared
      outside `jit/`.
    - *The compiled bit outlives its meaning*: a frame resumed in machine
      code that exits at its own instruction, or a switch that returns for
      a requested safepoint, keeps the bit, so the frame re-enters machine
      code at its next send's return; valid, since a baseline frame is the
      interpreter's at every boundary, but `FrameFlags::compiled`'s
      documentation says "stopped in machine code" (`heap/frames.rs`).
    - *The miss leaf counts an entry the interpreter counts again* when it
      refuses a callee without code, so a body first reached from machine
      code is compiled at its first real entry.
    - *Verification is loose in two places*: `verify_cells` accepts the miss
      stub's address for any expected entry, not only for a method that may
      be compiled; `verify_application_ids`'s check past the bound is
      vacuous; and no test pins why `VACANT_GUARD` is all ones.
    - *The polymorphic stub jumps to any entry but its own* on a
      `VACANT_GUARD` cell; only the megamorphic stub's can be there today.
    - *A non-private lexical site computes N on every guard mismatch*,
      though only the megamorphic probe needs it, and the miss block takes
      the receiver by value (a possible store-forwarding stall); neither is
      measured. `vm::run` gained 48 instructions in its miss blocks.
    - *Statistics*: a stub's hit is not counted in `compiled_calls`, and
      `compiled_calls` counts calls a prologue then refused.
    - *A switch gives up one resumption* just after a served collection,
      since `Heap::real_safepoint_requested` still answers `true` before
      the request is cleared.
    - *The depth words rest on convention*: `Mutator::depth_reserve` is
      still `pub(crate)`, so that every change goes through
      `set_depth_reserve`, which writes `DepthLimit`, is a rule no type
      holds; the immediates' arrays are typed `[_; 5]` beside
      `IMMEDIATE_COUNT`; and `an_immediate_class_word_survives_a_compaction`
      says it covers the move stress mode's move, which it does not run.
    - *Tests*: `send_recursion_overflow.ns` pins the overflow depth to the
      nearest thousand; no test pins that an uncached send, a
      declaration's own lexical send or an exit row's `SendMirror` does not
      count as a transfer; no JIT test pins that a requested safepoint is
      taken at a compiled push and return; the miss leaf's compile on the
      native stack within `NATIVE_STACK_NEED`'s 64 KiB leaf allowance is
      not measured at depth in a debug build.
    - *Wording*: the five object rows of `builtins/primitive.rs` share one
      comment, part of it false for each; `application_ids.rs`'s rationale
      for the table's bound is imprecise; `jit::baseline::lower`'s
      documentation does not name `Lowering::Transfer`.
    - *The stress verification's cost*: a debug build checks every cell
      against its entry before every `NS_NEXT_STRESS_SCAVENGE` scavenge
      (`InlineCaches::verify_cells`), about 1.2 µs a check, which made the
      slowest golden under that mode 32% slower (34 s to 45 s,
      `runtime/jit/counting_loop` under the reference lowering); pacing it
      by the cells checked, as `StressSchedule` paces collections by the
      bytes traced, would cut the stress gate's time if it comes to
      matter.
    - *Trivia*: `GlobalCache::group` is `pub(crate)` for one test, where a
      `#[cfg(test)]` accessor would keep it private;
      `goldens/runtime/jit/mixin_applied_twice.ns` covers the
      implicit-receiver form of an outer send but not the `outer`
      keyword's lowering; `ns-memory`'s Windows stack bounds read a failed
      `SetThreadStackGuarantee` as a guarantee of 0 rather than as no
      answer (`platform/windows.rs`); `the_ordinary_end_follows_growth`
      does not say why three distinct ends prove that the end follows a
      growth.
    - *Smaller costs*: `describe_activations` runs on every unhandled
      error for a test hook; `emit_group` uses `multiply_checked` as a
      plain multiply, four instructions on AArch64; the BSD stack-bounds path is built by
      no gate; the global mirror reserves 64 MiB of address space for
      2^20 rows where 1,024 is the default.
- **Step 9, an optimizing JIT** with type feedback, inlining and
  deoptimization, Strongtalk's and HotSpot's class, designed with the user
  on 2026-11-04 and 2026-11-05 ([execution.md](design/execution.md),
  "Planned: the optimizing JIT"), in ten stages, the first three built:
  the foundation (2026-11-06; "The optimizing tier's foundation");
  speculation with customization, traps and invalidation (2026-11-06
  and 2026-11-07; "Speculation"); inlining (2026-11-07 to 2026-11-09;
  "Inlining"); and the sixth ahead of its turn, on-stack replacement
  into optimized code, a reified frame's into its copy's optimized twin
  (2026-12-05 and 2026-12-06; "On-stack replacement into optimized
  code", "A reified frame enters the copy's twin"); then frame objects for inlined activations, next; numbers,
  with the raw area; counting at polymorphic and megamorphic sites; the compiler thread;
  escape analysis with late inlining; range analysis. The first stage
  measured the budget (240,000 instructions, a sixth of it after a
  cache change) and its spend in baseline code ("What the optimizing
  tier's foundation moved"), the second the trap limit (5) and the last
  version (3), both kept ("What speculation moved"), the third the
  inlining plan's limits, `BLOCK_LIMIT` raised to 140 and the others
  kept, and the walk's least home calls, 4 ("What inlining moved").
  Left by the design to measurement, each in the stage that builds it:
  the share of polymorphic and megamorphic sends in the benchmarks
  before their counting is built, and the counting window's size and
  rhythm. What the first stage left:
  - **Register allocation over a body** (decided with the user on
    2026-11-03): a frame register's value kept in a machine register
    across instructions and merges is built in the first stage, a
    linear scan between interrupt points ("The optimizing tier's
    foundation", "The allocation and the write-back"), its registers
    `Roles::allocatable`, `r13` and `x22` among them. Open: an
    immediate literal taken as an operand, and a `SmallInteger`
    comparison fused with the branch that tests it, which runs at most
    0.08 times per instruction. Only a store a body provably needs no
    longer may be left out, and only once the collector's pre-pass nils
    what the frame did not write, or the leftover analysis is broken;
    the first stage leaves none out. [execution.md](design/execution.md),
    "The register cache", "What a register cache would move".
  - **The stores and reloads at a fast path's merge** (2026-11-05). An
    `IntegerBinary`'s fast path and its fallback send meet in a merge
    whose phis the allocator keeps in registers where the fast way first
    reaches it, so the fallback way writes back every dirty binding
    before its send and reloads after it, and a binding dead and
    untainted at a merge is stored on every pass through its way in,
    as frame consistency at every interrupt point requires. Two rules
    took most of it away: a float-fed site is sent alone
    (`Snapshot::fallback_taken`), and a natural loop's head leaves a
    register its frame word where every way in brings it so. The
    fallback-merge phis remain, on the sites that saw `SmallInteger`s
    and something else; a phi of the optimizer's own for a dead dirty
    register, or the merge's state chosen from the way the counts of
    stage 7 say is taken, would remove them.
    [execution.md](design/execution.md), "The optimizing tier's
    foundation", "What the optimizing tier's foundation moved".
  - **What the first stage's reviews left** (2026-11-05), none a wrong
    answer, each in `crates/ns-runtime/src/jit/`:
    - *Costs*: `sends::call_slots`' path for an instruction that is no
      cached send decodes and clones it, on the exit's, the cut's and
      the materialization's paths only; a frame read valid across a
      forward merge with no frame node between is dropped and read again
      (`optimizing/build.rs`), extra loads only; the bindings kept per
      block for the allocation's verifier are unmeasured in memory.
    - *Checks a debug build lacks*: the back edges' cold polls are
      emitted under a stale hold set rather than each under its own
      (`optimizing/emit.rs`, `emit_polls`); a direct write through
      `assembler()` or a template's `Roles` between two frame nodes is
      documented, not guarded by `MacroAssembler::temporary`.
    - *Tests*: `SnapshotInstruction`'s fidelity tests would pass a slip
      made the same in `convert` and `unsnapshot`; a two-phi swap is
      tested on one shape only; nothing compares baseline code byte for
      byte with the code before the snapshot form, a probe that ran once
      over 14,106 bodies and was removed; `futures_exit` in optimized
      code has no test of its own; `a_deferred_optimization_keeps_its_back_off`
      runs the held path twice and never the full zone's install path
      its comment names; `a_full_collection_keeps_what_is_left_of_a_budget`
      runs in debug builds only, `collect_now` having no release
      counterpart.
    - *Statistics*: `optimized_bodies_resumed` counts the frames returned
      to of every body that has optimized code, not only of frames that
      ran it, and `deepest_forced_exit` counts the points since the last
      safepoint across all optimized code, not per activation.
  - **What the third stage's measurement left** (2026-11-08), none a
    wrong answer; [execution.md](design/execution.md), "What inlining
    moved":
    - *An inlined scope that would create a block is sent*: until
      optimized code creates blocks itself (stage 4), a `MakeClosure` in
      an inlined scope leaves the copy, so the plan sends every callee
      whose scope would create a block it does not eliminate on a way
      that ran (`plan::Planner::creates_a_block`). The rule is stage 4's
      to lift, and it costs eliminated blocks: a callee handed one that
      creates another is sent, and the block handed to it escapes -- the
      inlining corpus eliminates 6 blocks with the rule, 18 without it.
    - *A home with a loop of its own is never taken by the walk*: the
      walk goes up from a block to its home only when the home has been
      called `LEAST_HOME_CALLS` times since its budget was armed, which
      only a body without a backward jump can show (`jit::recompilable`,
      `called_repeatedly`; [execution.md](design/execution.md),
      "Inlining", "The recompilee walk"). A home with a loop of its own
      is refused even when called often, and is optimized at its own
      run-out instead: its budget row cannot tell its entries from its
      back edges; no cost was measured on the twenty-seven sources. A count of entries
      apart from the back edges' spend would let the walk take it, and
      a walk that took a home called once would have its running
      activation enter the copy at its loop's head, as a frame enters
      its own copy there ([execution.md](design/execution.md), "Planned:
      the optimizing JIT", "The walk up to a home called once").
    - *NBody's rare slow run*: since NBody's `do:` block is eliminated,
      about one run in thirty-five takes 1.01 s or more against 0.93 to
      0.96 s; `71f65b83` had none in seventy. No slow run has been seen
      with its statistics: 68 runs with `--jit-statistics`, none of them
      slow, gave identical statistics, and the flag changes the code.
      Not found
      ([execution.md](design/execution.md), "What inlining moved").
      The steady-state comparison against Java (2026-11-09) showed no
      slow NBody run: its nine `bench` medians lay at 926 to 951 ms
      ([execution.md](design/execution.md), "Against Java").
    - *Mandelbrot's one slow median*: in the same steady-state
      comparison one of Mandelbrot's nine `bench` medians, on build c,
      was 1968 ms, two of its three runs slow,
      against 1781 to 1808 ms for the other eight. Not looked into.
    - *A block handed on through a local loses its bonus*: the snapshot
      tree weighs a callee against `METHOD_LIMIT` plus the block
      argument bonus only for an argument a `MakeClosure` wrote, or a
      parameter or copied value (`tree::block_registers`), while the
      plan counts every register that may hold a block of the compile,
      through moves. A block stored in a named temporary and then handed
      to `do:` -- `| add = [...] | collection do: add` -- leaves the tree
      recording a callee heavier than `METHOD_LIMIT` alone (`Array`'s
      `do:` weighs 47 where its loop never ran) as one no plan could
      inline (`CalleeFacts::Other`), so the plan never sees it and the
      block escapes into the send.
    - *`ValueOfParameter` and `CullParameter` stay sends*, and the
      "cheap" weight of a send counts their fast paths, the mirror's and
      a closure's `value` among them, at an accessor's 2 though they may
      run a whole block.
    - *Compile time*: a debug build's verification of every allocation
      takes a quarter to a third of its optimizing compiles; DeltaBlue's
      97 copies take 29 ms in a release build.
  - **What the second stage left** (2026-11-06), none a wrong answer;
    [execution.md](design/execution.md), "Speculation":
    - *A copy past `DISPATCHING_ROWS`*: a body's block holds eight
      rows, so a ninth key's copy stands in none, and a `super` or
      private lexical send of that key runs the baseline code, while
      an interpreted send reaches it through the key's lookup
      (`jit::called`) and a receiver-guarded cell names it directly.
    - *What is not speculated*: an inlined `whileTrue:` or `whileFalse:`
      condition's non-Boolean path, `SignalNonBoolean`, has no site, so
      it keeps its exit, an ordinary one counted against the exit budget.
    - *Approximations*: the budget is one per body, shared by its keys,
      so a re-arm for one key shortens another retired key's wait of 4
      to its version (`rearm_optimization_budget`); the trapped bit is
      per site, shared by every key of the body, so one key's trap
      gives every key's next copy that site's slow path.
    - *Costs*: a method body's keyed copies are searched linearly at a
      push and at a call past the rows (O(keys)); `Heap::machine_frame_receiver_and_current_class`
      repeats its neighbour's read of the frame words.
    - *Tests*: `a_caller_whose_callees_keep_requesting_optimization_is_not_abandoned`
      takes about 95 to 150 s under INVALIDATE and the pairs of ZONE with
      OPTIMIZE or DEOPT, and `counting_loop` 72 to 97 s under the ZONE
      pairs; `a_hot_loop_requests_its_body_s_optimization` skips its pin
      under INVALIDATE in both lowerings, where only the reference
      lowering re-requests; `a_compaction_remaps_the_dispatching_rows`
      cannot fail on its own, the check being `verify_dispatching_rows`
      after every compaction under the zone stress mode.
    - *Gates*: no gate runs the stress modes in pairs. ZONE with
      OPTIMIZE or DEOPT had failed on `master`, unnoticed, until this
      stage's runs of the pairs found it: a refused call to a callee a
      compaction freed abandoned its caller, the deopt countdown's
      rotation locked in step with a long activation, and the
      allocation's verification ran cubic in a body's size (`729b4eac`,
      `fbc56be0`, `168f4403`). A gate of the pairs that touch the
      optimizer would keep such failures found.
  - **What the third stage's callees always inlined leave** (2026-11-07),
    none a wrong answer; [execution.md](design/execution.md),
    "Inlining":
    - *Sent, not expressed*: a builtin class's accessor
      (`MethodFastPath::BuiltinClass`), whose class only the heap's
      tables name, which no simple node reads; `^<parameter> value` and
      `cull:`, which activate a block, whose scope a quick method has no
      way to lay out, so that the block escapes; and every arm with a check in a copy that speculates
      nothing or at a site that trapped (`build::Laying::expressed`).
    - *Traps that recur*: a lazy slot's getter traps for every instance
      whose slot is still empty, and `==` for every pair that holds a
      future; such a site is sent once its trap retired the copy.
    - *Costs*: the barrier of a setter and of an `Array`'s `at:put:`
      calls the remembering leaf out of line, so that every value live
      across either leaves the registers the call clobbers -- moved into
      a survivor or written back -- on the straight line too.
  - **An optimized caller is never recompiled to inline a callee that
    became hot later** (2026-11-08). The recompilee walk
    (`jit::find_recompilee`) stops at every caller whose key has a copy
    installed: optimized code spends no budget, so no row says how long
    a copy has run since its install, and `optimize` drops a request for
    a pair that has its copy. A caller optimized first keeps sending a
    callee that grew hot afterwards, which is then optimized alone.
    Strongtalk recompiles an old nmethod when its own counters fire
    (`recompiler/recompiler.cpp`, `shouldNotRecompileNMethod`,
    `code/nmethod.cpp`'s `isYoung`). The fix needs a spend measure in
    optimized code and a way to recompile a live copy: raise its version,
    compile, install in its place.
  - **A poll whose entry cannot restore a value keeps the full exit**
    (2026-11-08). A frame of optimized code that left at a poll goes back
    in at the poll's entry, which reads every value the code reads past
    the poll back from a frame word the leftover analysis leaves to the
    frame there, or from a constant's word (`optimizing::metadata`'s
    `poll_restores`). A value read past the poll that is bound only to
    registers the analysis taints at the loop's head, and no constant,
    has no such source: the compile gives that poll no entry, and every
    scavenge sends the frame on in baseline code until its next push
    (`JitStatistics::polls_without_an_entry`). Among `ns-runtime`'s
    tests only graphs built by hand compile one; a value the copy loads
    across the back edge without the interpreter holding it -- a receiver
    or a field load hoisted out of the loop -- would, and is rebuilt only
    once a rule shows that no store between the load and the poll wrote
    the field.
  - **What `Float` in machine code left** (2026-11-09), none a wrong
    answer; [execution.md](design/execution.md), "Floats in machine
    code":
    - *The trapped bit conflates two causes.* A site's trapped bit is
      set by a never-run site's trap as by a failed check, and a site
      that trapped is sent in the next copy (`build::Laying::expressed`):
      a `Float` site whose copy was optimized early -- before the site
      ran, at a budget spent inside a long loop -- traps once at its
      first run and stays a send through its row stub in every later
      copy, where the node would have run. A bit of its own for a
      never-run site's trap would keep the node.
    - *An `IntegerBinary` with a mixed operation answers no known
      kind*: an `Integer` arm whose row also takes a `Float` argument
      may answer a `Float`, so a later node tests its tag again where it
      tested none before. Measured level, Sieve +3.8% at forty
      iterations, not separated and without a verdict ("What floats in
      machine code moved"); a kind that says "a `SmallInteger` on the
      fast path's way" would remove the test, and the mixed operation
      can only decline where the right operand is known to be a
      `SmallInteger`, so it could be left out there.
  - **Scalar replacement of value objects** (noted with the user on
    2026-10-22): a value whose allocation the JIT sees can live in
    registers and never be allocated, as escape analysis does for any
    object, and a value need not even keep its identity when it escapes,
    since its `==` is its `=` and its `identityHash` its `hash`
    (`Kernel.ns`, `newspeak-spec.pdf` §3.1.1). `new` as compiled code is
    what makes it possible: allocation and initialization are code the JIT
    can inline. The partial escape analysis of the ninth stage does it;
    four questions are decided one by one when that stage begins (decided
    with the user on 2026-11-05): a value's lazy slot (§6.3.3),
    which each copy would compute again; `self` escaping a value's
    initializer before its slots are filled; whether the bulk forward
    (`become:`) may take a value; and flattening values into other objects
    and arrays, which without static slot types needs speculative layouts.
    [object-model.md](design/object-model.md), "A value object's four
    conditions".
- **Last, after step 9: whether pointer compression pays, measured** (noted
  with the user on 2026-10-11). A value as a 32-bit word -- an object
  space offset divided by 8, addressing 32 GB, which handles that are
  already space-relative make possible -- would halve every slot and
  `Array` element, as V8's pointer compression and HotSpot's compressed
  oops do. It would cost the immediate `Float` (every float boxed, as
  V8's `HeapNumber`), shrink `SmallInteger` from 61 to 31 bits, add a
  base to every pointer access, bound the heap, and rework the word
  layout, the collector, the write barrier, the caches and the leaves.
  Only the optimizing JIT, which keeps floats unboxed in registers, makes
  the comparison fair, so it is decided then, from the heap composition
  of real programs, not before; a large homogeneous run of numbers is
  served meanwhile by the typed arrays of the kernel's fifth sub-project.
- **Last of all, once everything above is done: machine-level
  experiments, each measured** (noted with the user on 2026-11-09, for
  future optimization). Small gains, none worth a step of its own
  before the structural ones above; each needs the encoder form, its
  `iced-x86` check, the AArch64 counterpart where one applies, and a
  measurement. The encoder today has `move_if` (`cmov`) and
  `multiply_checked`, none of these:
  - **`lea` for tagged arithmetic**: an addition with a constant, an
    index or an address computed into another register without
    touching the flags, a `mov` saved per operation (`SmallInteger`
    with a constant, `at:`).
  - **`setcc`/`cmov` for a Boolean result**: a comparison whose value
    is stored or answered rather than branched on made `true` or
    `false` without a jump; pays only where the comparison predicts
    badly. First check what the templates emit for it.
  - **Prefetch at allocation (`prefetchw`)**: the lines past the bump
    pointer fetched ahead, HotSpot's `AllocatePrefetch`; for
    allocation-heavy programs (CD, Storage, Richards); strongly
    CPU-dependent.
  - **`rep stosq` to initialize a large object**: an `Array new:` of
    about 1-2 KB and more filled with `nil` in one instruction, unrolled
    stores below.
  - **Loop heads aligned** to 32 or 64 bytes for the micro-op cache and
    the front end, HotSpot's `OptoLoopAlignment`; 0-3%, sometimes
    negative.
  - **`crc32` (SSE4.2) for the runtime's hash tables**, such as the
    mirror method leaf's lookup by return address. Every x86_64 build
    targets x86-64-v2, which has SSE4.2 ([execution.md](design/execution.md),
    "Floats in machine code"), so the Rust side needs no
    `#[target_feature]` and no runtime switch for it; AArch64's `crc32`
    instructions are optional before ARMv8.1, so the hash there needs
    its own answer.

Steps 7 to 9: [execution.md](design/execution.md), "Planned: JIT tiers".

