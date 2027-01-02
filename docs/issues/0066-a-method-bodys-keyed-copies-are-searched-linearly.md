---
title: "A method body's keyed copies are searched linearly"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
---

### What is slow or unexplained

*Costs*: a method body's keyed copies are searched linearly at a push and at a
call past the rows (O(keys)); `Heap::machine_frame_receiver_and_current_class`
repeats its neighbour's read of the frame words.

Freeing the copies of one body is quadratic in their number (2026-12-26): each
copy unlinked finds its row by a linear search (`copy_row`) and writes the
body's dispatching rows afresh. An invalidation that frees all of them, a bulk
forward's or a debugger's switch of a fast path, does so for each. No constant
bounds the number: a body gets a copy for each pair of receiver application and
entered application that runs its budget out, within what the code zone holds.
`drop_stale_requests` and `rearm_after_dropped_requests` search linearly for
each optimization request pending at a safepoint.

### Proposal or hypotheses

Copies found by key, and a body's dispatching rows written once for all its
copies unlinked together.

### Where

`JitSlot::copies`; `copy_row`, `unlink_one` (`jit/zone.rs`),
`drop_stale_requests` and `rearm_after_dropped_requests` (`jit/mod.rs`);
`Heap::machine_frame_receiver_and_current_class`.
