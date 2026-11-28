# One program space shared by every actor's heap

Before actors are built, ns-next would separate what is the program --
mixins, compiled bodies, mixin applications and their guard ids, machine
code -- from what is an actor's data, so that many actors run one copy
of the program and a heap per actor holds only class objects and
instances. It serves performance and memory of the actor model the
specification requires (`r[semantics.gap.actors]`), and it decides the
shape of the image and of every guard.

## What it would bring

`docs/design/liveness-and-reflection.md`, "Concurrency: actors, not
threads", plans a heap per actor on a pool of threads, so that a
collection pauses one actor. If each such heap carried the program as a
heap does today, each actor would have its own table of mixins, its own
application ids, its own inline caches, its own compiled bodies and its
own machine code: spawning an actor would cost what loading the program
costs, a thousand actors would hold a thousand copies of the code zone's
contents, and each would warm up from the interpreter. With one program
space, spawning allocates a heap and a stack; a guard id means the same
application in every actor, so machine code compiled once runs in all
of them; and type feedback gathered in one actor serves the others.

No figure exists for ns-next. Eastasia's design states the property it
aims at: compiled code "holds no reference into any actor's heap, so
one copy serves every enclosing instance and every actor"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:337-340`).

## What it would cost the running system

- **Sharing between threads.** Tables that are per-heap today and
  mutated freely -- registered on first sight, reclaimed by a full
  collection, rewritten by an install -- become shared state. Reads on
  the hot path (a guard compare against a constant, a call through a
  cell) must stay lock-free, so writes move to points where every actor
  stands at a safepoint, or the tables become append-only between such
  points. An install already runs with no safepoint inside it; with
  several actors it has to stop them all.
- **Inline caches.** Per-site feedback shared between actors is written
  from several threads: either the cells are written racily with
  idempotent words, or each actor keeps its own feedback and only the
  program and the machine code are shared, which costs the feedback's
  memory per actor.
- **Reclaiming.** A full collection reclaims the application, guard,
  mixin and code ids nothing names
  (`docs/design/object-model.md`, "An application has two ids"). With a
  shared program space, "nothing names it" is a question over every
  actor's heap, so reclaiming becomes a cohort-wide operation.
- **A single actor** pays nothing if the split is only where the tables
  live; one indirection more if the program space is reached through a
  pointer the heap holds.

## Where ns-next stands

- "The tables are `heap/tables.rs`'s, one set per heap because the
  objects naming them are": a `MixinId`, an `ApplicationIndex` and a
  `CodeId` are rows of the heap that registered them
  (`docs/design/object-model.md:2456-2460`).
- Compiled code lives on the mixin and holds no handle
  (`r[vm.compiler.code-holds-no-handle]`); machine code holds no handle
  and no absolute address of its own (`r[vm.machine.code-holds-no-handle]`);
  an inline-cache entry holds no handle
  (`r[vm.dispatch.caches-hold-no-handle]`). Those three rules are what
  sharing needs, and they hold already.
- What is per-heap and would have to be shared or duplicated: the
  tables of `heap/tables.rs`, the machine entry table and the dispatching
  rows (`heap/machine_entries.rs`, `heap/optimized_copies.rs`), the
  optimization budgets, the cache cells, the code zone, and `Mutator`'s
  JIT state.
- Class objects are per enclosing instance and behaviour is the shared
  `MixinApplication` (`r[semantics.class.per-enclosing-object]`), which
  is already the split between an actor's data and the program, inside
  one heap.
- An image writes mixins, code and the graph as sections of one
  artifact (`docs/design/image-format.md`, "Layout"); a running-world
  image with actors is noted as needing design
  (`docs/design/liveness-and-reflection.md`, "Concurrency: actors, not
  threads").

## What other systems do

Bracha's operations document takes the formal semantics' model: "One
program per VM cohort, shared by all its actors: the installed methods
and mixins, with stable identities. Installed program objects are
immutable, so sharing them across actor heaps is safe", and "One heap
per actor, holding that actor's class objects, ordinary objects,
activations and closures"
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:76-83`).

Eurasia keeps one arena and tags each object with its actor's space;
the program space of frozen methods and mixins and a value heap of
strings and numbers are shared, and a collection is global
(`prior-art/newspeak/EURASIA_ACTORS_DESIGN_2026-11-17.md:47-66`,
`:157-160`).

Eastasia plans one heap per actor, collected independently, and "One
program space per cohort for methods, mixins, lineages and compiled
code; it changes only at `commit:`"; lineages -- its counterpart of
ns-next's applications -- are interned in the program space, and an
actor's heap, stack and feedback are its own, "so actors can run on
different threads at once with no shared mutable state but the program
space, which is frozen between commits"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:333-335`, `:353-356`,
`:967-971`). A commit, a population query and a checkpoint bring the
whole cohort to a safepoint. As built, every space of a cohort is still
collected together (`:402-405`).

## How ns-next could build it

1. Name the two sides in the design: the program (mixins and their
   versions, compiled bodies, applications with their guard ids, the
   application cache, machine code and its tables) and an actor (its
   object space, its activation stack, its roots, its feedback if that
   is per actor).
2. Move the program-side tables out of `Heap` into a structure the
   heaps of one cohort share, first with one heap, so that every reader
   goes through the new seam while behaviour is unchanged; the gates
   hold it.
3. Decide the write discipline: which changes need every actor at a
   safepoint (an install, a reclaim, a compaction of the code zone, a
   patch for a breakpoint), and which are safe additions between them.
4. The image: the program sections once, a graph section per actor.
5. The rules: the `vm.dispatch.*` and `vm.machine.*` rules that say
   "per heap" restated for a cohort; a rule that the program space is
   written only with the cohort stopped.

The invariant most at risk is "A handle means nothing against a `Heap`
that did not mint it": an id shared between heaps must never be a
handle, which the three no-handle rules above guarantee for code and
caches and which a mixin's own objects -- its reified `Mixin` object,
its texts -- must be checked against.

## Open questions

- Is the program space shared between actors, as the formal semantics
  has it, or does each actor's heap stay self-contained?
- Is type feedback per actor or shared?
- Do actors share one code zone, and who compiles: each actor's thread,
  or the planned compiler thread?
- Does a full collection of one actor's heap reclaim program ids, or
  only a cohort-wide collection?
- Are values -- strings, large integers, the shipped world -- in a
  shared space too, since they cross by identity?
