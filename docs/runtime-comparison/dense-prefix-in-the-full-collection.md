# A full collection that leaves the old space's live prefix alone

A full collection would neither walk, copy nor rewrite the headers of
the long-lived objects at the bottom of the old space when nothing
before them died, and would update references only in the objects that
can hold a moved one. It serves performance: the pause of a full
collection would follow what changed since the last one, not the size
of the heap.

## What it would bring

After a few full collections, most of a long-running program's old
space is objects that survived the last one and will survive this one:
the shipped world, the program's classes and mixins, its long-lived
data. The mark-and-slide collector slides survivors down in address
order, so those objects already lie packed at the bottom, and for each
of them the slide's destination is its own address. Leaving that prefix
alone removes, for those objects, the slide's walk and the write of
every header; and if references into the moved part can only be held by
objects known to have been written since, the pass that rewrites
handles shrinks to the moved objects, the roots and those writers.

For a program with a large stable heap -- an IDE's object graph, a
compiler's tables -- that is most of a full collection's pause. No
source measured it: Eastasia states the mechanism without a figure, and
ns-next has no pause measurements of full collections on a large heap
([warm-code-and-pause-measurements.md](warm-code-and-pause-measurements.md)).

## What it would cost the running system

If the mark bit is cleared by writing each surviving header, the prefix
must still be walked once; avoiding that needs a mark whose meaning
alternates between collections, which costs nothing per object and one
flag per heap, but touches every reader of the bit. Shrinking the
handle-rewriting pass needs to know which prefix objects were written
since the last full collection. The remembered set records only old
objects naming young ones (`r[vm.heap.remembered-set-exact]`), so that
knowledge would be new state: a second bit and a store-time test on the
barrier's cold side, or cards -- and then the barrier's cost is the
question of [card-marking-barrier.md](card-marking-barrier.md). Without
that second part nothing is added to any store, and the gain is the
slide's share only. Marking still visits every live object. No change
to an image.

## Where ns-next stands

`Heap::compact_with` (`crates/ns-runtime/src/heap.rs:12455`) makes
three passes after marking: a walk of every object of the three
occupied ranges that sets the live bits of the marked ones in the
forwarding table; the slide, which for every marked object computes its
destination, calls `copy_within` on its words -- also when the
destination is its own position -- realigns an `AlignedBytes` object,
and writes the header with the mark and the age cleared; and the
forwarding of every handle in every survivor, in the roots and in the
side tables. The forwarding table is "one bit per word of the space ...
and per chunk of 64 words the live words before the chunk"
(`crates/ns-runtime/src/heap/compaction.rs:9-16`), and a collection
writes and reads only the chunks covering occupied ranges. The mark bit
is cleared in the slide, so no separate pass clears marks; but every
survivor's header is written.

`docs/design/memory.md`, "Compaction and forwarding", describes the
table; nothing there or in `docs/issues/` treats a live prefix.

## What other systems do

Eastasia's full collection marks, then slides survivors down in address
order with forwarding computed from a live bitmap and a count per card.
Two details bound its work: "The mark is a header bit whose meaning
flips at each full collection, so no pass clears marks", and "A chunk in
which everything is marked and before which nothing died is not walked.
If that holds for every old chunk, only the nursery and the old objects
with marked cards are scanned for references to update"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:384-392`). Its card
table, written by the barrier, is what tells it which old objects can
name a moved one. HotSpot's G1 full collector keeps a dense prefix it
does not compact (`prior-art/jdk/src/hotspot/share/gc/g1/g1FullCollector.cpp`).

## How ns-next could build it

1. Find the prefix: after the table is summarized, the first chunk of
   the old space whose live count is short of full ends it; everything
   below has destination equal to source. One scan of the table's old
   range.
2. Skip it in the slide. For the headers, either still clear mark and
   age in the prefix (a header write per object, no copy), or flip the
   mark's meaning: a heap-wide parity that `Header::marked` is read
   against, with allocation writing the "unmarked" value of the current
   parity, the scavenger and the image decoder too.
3. Forwarding: as long as any object moved, a prefix object may name
   one, so its fields are forwarded unless it is known unwritten since
   the last full collection. That knowledge is the separate decision
   above; without it step 3 stays as it is.
4. `r[vm.heap.every-mover-realigns]` is unaffected for skipped objects,
   which do not move. The stress mode `MOVE_OBJECTS` shifts every object and so
   never has a prefix; a test builds a heap with a stable bottom and holds that
   the prefix's words are untouched and every handle still right, and the stress
   mode `COLLECT_HEAP` runs the suite through it.

The debug build's move epochs advance for every handle at a compaction;
a skipped object's offset is unchanged, which the epoch check does not
mind.

## Open questions

- Is the full collection's pause on large heaps a goal now, or once a
  program with a large stable heap exists to measure?
- Is the first step alone -- skipping the slide -- worth having, or only
  together with a way to bound the forwarding pass?
- Flip the mark's meaning, or keep one header write per prefix object?
