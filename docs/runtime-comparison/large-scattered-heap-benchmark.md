# A benchmark over a large heap of scattered objects

ns-next would have a benchmark whose live data does not fit the
processor's caches: a million small long-lived objects, scattered among
others, walked through their accessors, beside the same walk over a
thousand objects that stay in cache. It serves performance, by
measuring what the existing programs keep constant: the cost of memory
itself, and the collectors' cost on a big live set.

## What it would bring

Every program of the benchmark set works on a live set of at most a few
megabytes; their objects stay in the caches, so their scores measure
instructions. A program with a large live heap -- an IDE's object
graph, a compiler's trees -- pays for cache and TLB misses on every
slot read, and its collections trace and move far more. Decisions that
look free on the benchmark set are not free there: the size of an
object's header, whether a handle is an offset added to a base, the
order in which a compaction or a scavenge leaves objects, whether
large objects move, how long a full collection pauses. A pair of
measurements -- the same number of visits over a scattered million and
over a cached thousand -- separates the cost of the code from the cost
of the memory.

Eurasia measured exactly this pair and found a layout change worth
nothing on its benchmarks and a factor of 1.5 on the large walk: 1770
ms against 1200 ms for the million scattered nodes, 1188 ms against
1190 ms for the thousand in cache
(`prior-art/newspeak/EURASIA_PERFORMANCE_2026-11-19.md:393-423`). Its
finding concerned slots allocated apart from their object, which
ns-next's layout never had; what ns-next's figures would be is
unmeasured.

## What it would cost the running system

Nothing: a benchmark program and its outcome file. Verifying it in the
benchmark gate adds its run time to that gate, with a live heap of some
tens of megabytes.

## Where ns-next stands

- The benchmark set is the fourteen Are We Fast Yet programs, Richards
  and DeltaBlue in their Ton80 form, and the microbenchmarks under
  `benchmarks/micro/` (`docs/design/execution.md`, "The Are We Fast Yet
  benchmarks"); none keeps a large live set.
- An object is a header word, a class word and its fields in one block,
  a handle its byte offset (`docs/design/object-model.md`, "The object
  layout", "Handles into the object space"), so a four-slot object is
  48 bytes in one place.
- The scavenger copies survivors in the order its Cheney scan reaches
  them and the full collection slides them in address order
  (`heap/scavenge.rs`, `heap.rs`'s `compact_with`); what order that
  leaves a large graph in, and what it costs a later walk, was not
  measured.
- The collector's statistics give total and longest pauses
  (`crates/ns-runtime/src/heap.rs:2621-2628`); they have not been taken
  on a large live heap.

## What other systems do

Eurasia's `EurasiaHeapBench.ns`
(`prior-art/newspeak/EurasiaHeapBench.ns`) "builds a million four-slot
nodes, each allocated next to a filler Array so the nodes are scattered
as long-lived objects are in a big image, and walks them by their
accessors; it also walks a thousand nodes, which stay in cache, for the
same number of visits"
(`prior-art/newspeak/EURASIA_PERFORMANCE_2026-11-19.md:395-400`).
Eastasia's design measures nursery sizes on its suite and reports
memory held beside the scores
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:501-505`).

## How ns-next could build it

1. A program under `benchmarks/micro/` written for ns-next -- the idea
   taken, no code copied: build the scattered million, walk them a
   fixed number of visits, walk a cached thousand the same number,
   report both; its `.toml` records the checksum of each walk.
2. Run with the collector's statistics, so that each figure comes with
   the scavenges, the full collections and their pauses.
3. Variants worth their own lines: the walk after a full collection
   (objects in slide order), after scavenges only, and with the nodes
   reached through a `List` or a `Map`.
4. Its figures recorded in `docs/design/memory.md` beside the growth
   policy's, as the baseline for
   [unmoved-large-object-space.md](unmoved-large-object-space.md),
   [dense-prefix-in-the-full-collection.md](dense-prefix-in-the-full-collection.md)
   and [card-marking-barrier.md](card-marking-barrier.md).

It touches no rule; like every benchmark it is verified in the profile
`benchmarks-verify` and never run under a stress mode.

## Open questions

- How large: a live set past the last-level cache of the measuring
  machine, or a fixed size that will age as caches grow?
- Does it join the set whose geometric mean the measurements report, or
  stay a separate figure?
