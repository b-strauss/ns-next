---
title: "A compaction that frees a live body forgets the optimization budget it spent"
kind: bug
areas: [jit]
priority: P2
status: open
opened: 2026-11-05
origin: "Noted 2026-11-05."
---

### What happens

A compaction's freeing by usage -- and the zone stress mode's, which frees every
body no activation runs -- frees bodies that still live, and clears their budget
rows (`Heap::forget_optimization_budget`, `jit::zone`), so that the next compile
arms a full budget. A body called a little between every two compactions so
never runs its budget out, where a full collection carries what was left of it
over (`jit::budgets_before_collection`).

### What should happen

Carrying the budget over a compaction as a full collection does would close it.
`a_full_collection_keeps_what_is_left_of_a_budget` and
`a_hot_loop_requests_its_body_s_optimization` (`crates/ns-runtime/tests/jit.rs`)
are exempt under `NS_NEXT_STRESS_ZONE` for it, and the exemption's comment names
this item, so that it is removed, and the tests hold under the zone stress mode
again, with the fix.

`a_block_an_assignment_through_a_setter_answers_is_the_block`, in the same file,
leaves out under that mode only its check that a body was optimized, for the
same reason, and names this issue too.

### Where

`Heap::forget_optimization_budget`, `jit/zone.rs`,
`jit::budgets_before_collection`; `crates/ns-runtime/tests/jit.rs`.

Design record: [execution.md](../design/execution.md), "The code zone".

The exemption's comment in `tests/jit.rs` names this item and is to name this
issue.
