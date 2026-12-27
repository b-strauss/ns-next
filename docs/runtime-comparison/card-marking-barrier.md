# A card-marking write barrier, measured against the remembered set

ns-next would know by measurement whether an unconditional one-byte
card mark is the cheaper write barrier for its programs than the
conditional remembered-set barrier it has, and adopt it if it is. It
serves performance, of the store-heavy programs first.

## What it would bring

Every store of a pointer into an object runs the barrier. Today that is
two comparisons against `NURSERY_END` -- is the holder old, is the
stored word a young object -- and, when both hold and the holder's
remembered bit is clear, an out-of-line call
(`docs/design/memory.md`, "The write barrier"). A card mark is one
shift and one byte store, with no branch, the same for every holder and
every value. In machine code that is fewer instructions and no
conditional jump per store; whether it is faster depends on how well
the branches predict, which for stores into mostly-young objects is
very well.

The programs to decide it are those that write pointers into old
objects in their hot loops: Havlak, CD, DeltaBlue, Storage, the
collections' growth. `docs/issues/0241-storage-is-one-send-and-object-heavy-program.md`
notes that the send- and
object-heavy programs are barely ahead of CPython and that where their
time goes was not profiled; the barrier's share is one of the unknowns
a measurement would settle. No source measured the alternative: neither
Eastasia, which has cards, nor ns-next, which chose the remembered set
as "simpler, and cheaper to emit" than Strongtalk's cards
(`docs/design/memory.md`, "The write barrier").

## What it would cost the running system

- **Scavenges.** With cards, a scavenge finds old-to-young pointers by
  scanning every dirty card: it needs, per card, the first object that
  starts in it, and it scans all of that card's objects, not only the
  one written. With the exact remembered set a scavenge visits exactly
  the old objects that name young ones. A program that writes few old
  objects scavenges faster as it is; one that writes many may not.
- **Memory.** A card table of one byte per 512 bytes of old space is
  0.2% of it, plus a start table of the same order; the remembered bit
  and the set go.
- **Every store.** The byte store happens for stores into young objects
  and of non-pointers too, where today's barrier does nothing after its
  first comparison; it dirties a cache line of the card table per region
  written.
- **An invariant exchanged.** `r[vm.heap.remembered-set-exact]` would
  be replaced by a rule about cards being a superset, which is a weaker
  statement that the debug build's checks and the stress modes would
  have to hold differently.

## Where ns-next stands

- `Heap::write_barrier` and `Heap::remember`
  (`crates/ns-runtime/src/heap.rs:11660`, `:11702`), forced inline into
  each store accessor; machine code's copy is
  `MacroAssembler::store_with_barrier`
  (`crates/ns-runtime/src/jit/macro_assembler.rs:2335`), which makes the
  same comparisons and calls `remember` through a leaf
  (`r[vm.heap.barrier]`).
- Every old allocation outside the image decoder is born remembered
  (`r[vm.heap.old-allocations-born-remembered]`), which is what lets
  initializing stores skip the barrier.
- A frame's copies are remembered (`r[vm.heap.frame-copies-remembered]`).
- `docs/issues/0090-five-families-of-jit-techniques-beyond-the-stages.md`,
  among the optimizing tier's later techniques, plans
  "Code in step with the collector: a write barrier left out where the
  target is provably young" -- an elision that works with either
  barrier.

## What other systems do

Eastasia's barrier "marks the card (512 bytes) of the object written, not of the
slot: one byte store, the same for old and young objects", in the one function
every write goes through, and its compiled code stores the same byte inline; a
start table finds the first object of a marked card
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:378-382`;
`prior-art/eastasia/crates/eastasia-core/src/object.rs:495-504`). It uses the
cards a second time, to bound the reference update of a full collection
(`EASTASIA_DESIGN_2026-11-23.md:388-392`). Eurasia keeps a remembered bit in the
header and remembers conservatively wherever a mutable slice is handed out
(`prior-art/newspeak/EURASIA_NURSERY_DESIGN_2026-11-19.md:50`, section 3), and
tried and dropped a laxer inline barrier in its compiler
(`prior-art/newspeak/EURASIA_COMPILER_DESIGN_2026-11-19.md:1038`). Strongtalk
and HotSpot mark cards; Spur and Primordial Soup remember objects, as ns-next
does (`prior-art/primordialsoup/vm/object.h:257-273`).

## How ns-next could build it

A measurement first, then a decision.

1. A prototype on a branch: a card table in a reservation beside the
   space, `store_with_barrier` emitting the shift and the byte store,
   `Heap::write_barrier` doing the same, the scavenger's root scan
   walking dirty cards of the old space through a start table the old
   allocator maintains.
2. Timed against `master` as the `measuring-performance` method
   prescribes, on the whole benchmark set, with the scavenge counts and
   times of the collector's statistics beside the scores.
3. If it wins: the rules change -- `r[vm.heap.barrier]` states the
   card store, `r[vm.heap.remembered-set-exact]` becomes a rule that
   every old object naming a young one lies on a dirty card, born
   remembered becomes born on a dirty card -- and the compaction, which
   empties the nursery, clears the table.

What must hold either way: the barrier stays in `heap.rs`'s store
accessors and the macro assembler's one idiom, never in `vm.rs`; the
bulk forward and the collector's own rewrites keep the table
themselves (`r[vm.heap.bulk-forward-atomic]`). An image is unaffected;
a load tenures and allocates old with a clean table. The stress mode
`COLLECT_NURSERY` and `Heap::verify_remembered_set`
(`crates/ns-runtime/src/heap.rs:11757`) are the detectors, the
verification rewritten for cards.

## Open questions

- Is the barrier's cost worth a measurement before the trace's
  `profile` category ([developer-tool.md](../design/developer-tool.md),
  "The profile"), which counts the barrier's `remember` leaf calls by
  the holder's class, has been read for the store-heavy programs?
- Card per object header, as Eastasia marks, or per slot written, which
  scans less and needs the slot's address?
- Would a card table be wanted anyway, to bound a full collection's reference
  update
  ([dense-prefix-in-the-full-collection.md](dense-prefix-in-the-full-collection.md))?
