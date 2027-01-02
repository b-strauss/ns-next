# Population queries through the mirrors, independent of the collector

The mirrors would answer "all instances of this class", "all
applications of this mixin" and "all subclasses of this class" for a
program's own classes, answering only strongly reachable objects and in
an order the object graph fixes. It serves liveness and tooling -- the
queries an in-program inspector, a migration script or a test needs --
and robustness, because the answer would not depend on when a
collection last ran.

## What it would bring

A live program that wants to find its instances -- to migrate data by
hand after an edit, to check an invariant over every object of a class,
to build an inspector in Newspeak -- has no way to ask today; only the
debugger's memory view, from outside, can. Bracha's reflective protocol
has the three queries. Defining them as "strongly reachable, in
traversal order" makes two runs of one program answer alike under any
tier and any collection schedule: an object that is garbage but not yet
collected is not answered, an object held only through a weak reference
is not answered, and the order does not follow addresses.

Eastasia measured what the alternative costs: its queries used to force
a full collection first, "11,000 times in the kernel tests", before
they were changed to walk and not collect
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:416-419`).

## What it would cost the running system

Nothing until a query is sent. A query is a trace of the whole heap
from the roots, at a safepoint: the cost of a full collection's marking
without its compaction, proportional to the live heap, plus an array
for the answer. The traversal order needs the walk to follow each
object's fields in order from roots in a fixed order, which a marking
walk can do at no extra cost if it is written so. With the optimizing
tier's eliminated blocks and any future scalar replacement, a query
must first materialize what optimized frames hold virtually -- an exit
of every optimized frame on the stack, once per query.

## Where ns-next stands

- `platform mirrors` hands out `ObjectMirror` and `ClassMirror`; a
  program navigates to mixins, declarations, methods and slots and
  reads its own objects' slots
  (`docs/design/liveness-and-reflection.md`, "Mirrors that read").
  There is no `allInstances`, no enumeration of applications or
  subclasses, in `MirrorsFactory.ns`.
- The debugger's memory view answers instance counts, the instances of
  a class and an object's referrers from a heap walk, withheld values
  left out (`crates/ns-runtime/src/debugger/memory.rs`;
  `docs/design/debugger.md`, "The memory view"). Whether it walks by
  reachability or by address, it is a tool's view from outside the
  program.
- The install finds every class object of an edited mixin "the program
  reaches", in the order of the creation stamp every class object
  carries (`CLAUDE.md`, the complete install;
  `crates/ns-runtime/src/interpreter/install/superclasses.rs`). So an
  order by creation for class objects exists.
- No mirror hands out a value reached through a shipped level, and the
  mirror itself is never reachable (`r[runtime.vm-mirror]`); a query
  must keep both.

## What other systems do

Bracha's operations list has `allInstancesOf:`, `mixinApplicationsOf:`
and `subclassesOf:` as reflective kernel operations over the whole
cohort, at a safepoint
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:247-265`).
Eastasia's revision of the contract decides their answers: classes keep
numbers assigned at creation, and the two class queries answer in that
order; "`allInstancesOf:` answers in a canonical traversal order: the
order a walk from the roots reaches the instances, roots in role order
and each object's references in slot order"; "Population queries answer
strongly reachable objects only"; the walk does not follow a weak
array's elements or an ephemeron's key
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:191-207`). An
optimizing VM "must present the same activations and temporaries", and
a query first brings every actor to a safepoint and materializes what
optimized frames hold virtually (`:208-219`).

## How ns-next could build it

1. Mirror rows of the reflective effect class
   (`r[vm.mirror.effect-classified]`; `crates/ns-runtime/src/builtins/effect.rs`),
   that run as exits: the run loop serves them at a safepoint, where
   every frame is the interpreter's (`r[vm.machine.observers-after-exit]`).
2. The walk: the collector's strong trace (`strong_pointer_ranges`),
   depth first in field order from the roots in a fixed order, the
   stack pre-pass dropping dead registers first
   (`r[vm.activation.dead-registers-nilled]`) so that a stale register
   keeps nothing alive.
3. The answer filtered as every mirror's is: no shipped instance, no
   withheld value (`Mutator::is_withheld`), nothing of the mirror; the
   class asked about must be one the asking mirror could reach.
4. In `MirrorsFactory.ns`, the queries on `ClassMirror` and the mixin
   mirror, documented to the core library's standard; the golden image
   fixture regenerated.
5. Rules in the book's reflection part: what is answered, in what
   order, and that a query clears no weak reference. Goldens under
   `goldens/library/mirror/`: instances across enclosing objects,
   garbage not answered, a weakly held object not answered, the same
   output under every stress mode -- `COLLECT_HEAP` and `COLLECT_NURSERY` are
   the detectors of an order that follows addresses.

An image is unaffected. With actors, a query is cohort-wide and stops
every actor
([program-space-shared-by-actors.md](program-space-shared-by-actors.md)).

## Open questions

- Does ns-next want population queries in the mirrors at all, given
  that they let a holder of a class mirror reach every instance --
  an authority question before a mechanism?
- Instances of exactly one class object, of every class object of a
  mixin application, or of a declaration across all enclosing objects?
- Is the order part of the rule, or is the answer a set?
- Should the debugger's memory view answer by the same walk?
