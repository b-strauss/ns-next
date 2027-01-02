# A space for large objects that are never moved

An object past the large-object limit would live in a block of its own,
outside the compacted old space: marked like any other, never slid, and
its memory handed back to the operating system when it dies. It serves
performance (a full collection no longer copies megabytes of array) and
memory (a dead large object's pages go back at once, wherever it lay).

## What it would bring

A program holding large arrays or byte arrays -- a `ByteArray` of a
file's contents, a table of a million slots, the backing array of a big
`List` or `Map` -- pays for them in every full collection today: when
anything below a large object dies, the object slides down, a copy of
its whole size. An array of 8 MiB above one dead small object is 8 MiB
of `copy_within` and, for a `ByteArray`, a realignment of its data. In a
space of their own such objects cost a full collection their marking
and nothing else, and a growing `List`, which leaves a dead backing
array behind each time it doubles, gives each back when it dies instead
of when a compaction next lowers the old space's top past it.

No source measured the gain. Eastasia built the space and reports no
figure for it; ns-next has no benchmark whose live set is dominated by
large objects (the typed-array and `ByteArray` programs under
`benchmarks/micro/` are small).

## What it would cost the running system

- **Address tests.** "Is this object young" is one comparison against
  `NURSERY_END` today, in the barrier, the scavenger and machine code's
  inline barrier. A large-object region above or apart from the old
  space keeps that test as it is, as long as large objects are old.
- **Memory.** A block per large object rounds its size up to the page;
  for a 32 KiB object on 4 KiB pages that is at most 12% of slack, less
  for larger ones. Freed blocks either go back to the operating system
  (a system call per death) or wait on a free list.
- **Fragmentation of the reservation.** Blocks never move, so the
  large-object region of the reservation can fragment; with a 64-bit
  reservation of 64 GiB (`docs/design/memory.md`, "The object space")
  address space is plentiful and only committed pages count.
- **Handles.** A handle stays a byte offset into the one reservation,
  so nothing about the brand, the epochs or an image changes; a large
  object's offset simply never changes.
- Nothing on sends or small allocations: the allocation path already
  branches on the size (`heap.rs:3881`).

## Where ns-next stands

- "Large objects are allocated old": 32 KiB or more goes straight to
  the old space (`LARGE_OBJECT_BYTES`,
  `crates/ns-runtime/src/heap.rs:2097`; `docs/design/memory.md`,
  "Generations"), following Primordial Soup's `kLargeAllocationSize`
  (`prior-art/primordialsoup/vm/heap.h:111`), "since copying it through
  the survivor spaces would buy nothing".
- In the old space a large object is an object like any other: the
  mark-and-slide collection slides it (`Heap::compact_with`,
  `heap.rs:12455`), and every mover realigns an `AlignedBytes` object's
  data (`r[vm.heap.every-mover-realigns]`).
- Committed memory goes back only from the top of the old space, by a
  band and a damping (`docs/design/memory.md`, "Giving committed memory
  back"; `Space::release_above`).
- An old allocation is born remembered
  (`r[vm.heap.old-allocations-born-remembered]`), large ones included.

## What other systems do

Eastasia allocates an object over 16 KB in a chunk of its own: "it has
a chunk of its own, is old from the start and is never moved"; a dead
large object's chunk goes back to the system
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:370-373`, `:393-395`;
`prior-art/eastasia/crates/eastasia-core/src/object.rs:264-274`;
`prior-art/eastasia/crates/eastasia-core/src/gc.rs:15`). Its write
barrier marks the card of an object's header, so a large object has one
card. Primordial Soup allocates large objects old and compacts them
with the rest, which is what ns-next follows today.

## How ns-next could build it

1. A third old region in `heap/space.rs`: a part of the reservation
   above the old space's possible extent, carved into page-aligned
   blocks, one object each, with a table of the live blocks.
2. Allocation of `LARGE_OBJECT_BYTES` or more takes a block; the object
   is old and born remembered, as now.
3. Marking sets the mark bit in the header as for any object; the
   compaction's table covers only the old space proper, and
   `ForwardingTable::destination` answers a large object's own position.
   After marking, unmarked blocks are decommitted and their table rows
   freed; marked ones have the bit cleared.
4. Every walker of "all objects" learns the region: the scavenger's
   remembered-set scan (unchanged, it goes by handle), the debugger's
   memory view, the image writer (by reachability, unchanged), the
   verifying walks of the debug build.
5. The stress mode `MOVE_OBJECTS` shifts every object to catch stale handles; a
   large object would no longer move there either, so the mode's
   coverage of large objects ends -- or the mode keeps moving them, as
   the one mover that does, behind `realign`.

Rules: `r[vm.heap.barrier]` and `r[vm.heap.remembered-set-exact]` hold
unchanged, a large object is old; `r[vm.handle.space-relative]` holds,
the region is in the same reservation; a new `vm.*` rule states that a
large object's offset is stable for its life, which machine code may
then rely on. An image does not change: the decoder allocates old, and
a large record would take a block. Tests: a heap with large objects
between dying small ones holds their offsets across a full collection;
committed memory falls when one dies; the stress modes `COLLECT_HEAP` and
`COLLECT_NURSERY`.

## Open questions

- Does the stress mode `MOVE_OBJECTS` still move large objects?
- Is a dead block decommitted at once, or kept on a free list against a
  program that allocates and drops large objects in a loop?
- Is 32 KiB still the right limit once large objects cost a page-rounded
  block each?
- May machine code and the leaves rely on a large object not moving --
  for instance to hold a `ByteArray`'s data address across a safepoint
  -- or does that stay forbidden so the rule can change?
