---
title: "Whether pointer compression pays is unmeasured"
kind: research
areas: [memory, jit]
priority: P3
status: open
opened: 2026-10-11
origin: "Noted with the user on 2026-10-11, last on the road, after road step 9"
related: [46, 468]
---

### The direction

**Last, after road step 9: whether pointer compression pays, measured** (noted
with the user on 2026-10-11). A value as a 32-bit word -- an object space offset
divided by 8, addressing 32 GB, which handles that are already space-relative
make possible -- would halve every slot and `Array` element.

### Options and prior art

V8's pointer compression and HotSpot's compressed oops do it. It would cost the
immediate `Float` (every float boxed, as V8's `HeapNumber`), shrink
`SmallInteger` from 61 to 31 bits, add a base to every pointer access, bound the
heap, and rework the word layout, the collector, the write barrier, the caches
and the leaves.

Only the optimizing JIT, which keeps floats unboxed in registers ([issue
46](0046-the-optimizing-tier-keeps-no-number-unboxed-and.md)), makes the
comparison fair, so it is decided then, from the heap composition of real
programs, not before. That condition is met since 2026-12-08: optimized code
keeps a `Float64` in a float register or its frame's raw area and tags it only
where an object's field, an array, a send or the frame takes its word, so a
boxed `Float` would cost only at those stores, the ones that remain in NBody's
bodies and its indirection vectors ([execution.md](../design/execution.md),
"Numbers", "What unboxed floats moved"); a large homogeneous run of numbers
is served meanwhile by the typed arrays of the kernel's fifth sub-project.

### Where

[object-model.md](../design/object-model.md), "Values and objects";
[memory.md](../design/memory.md), "The object space".
