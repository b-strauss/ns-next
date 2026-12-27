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

A compaction's freeing by usage -- and `COMPACT_CODE`'s, which frees every
body no activation runs -- frees bodies that still live, and clears their budget
rows (`Heap::forget_optimization_budget`, `jit::zone`), so that the next compile
arms a full budget. A body called a little between every two compactions so
never runs its budget out, where a full collection carries what was left of it
over (`jit::budgets_before_collection`).

### What should happen

Carrying the budget over a compaction as a full collection does would close it.
`a_full_collection_keeps_what_is_left_of_a_budget`,
`a_hot_loop_requests_its_body_s_optimization` and
`a_frame_returned_to_resumes_in_baseline_code`
(`crates/ns-runtime/tests/jit.rs`) are exempt under
`NS_NEXT_STRESS_COMPACT_CODE` for it, and the exemption's comment names this
item, so that it is removed, and the tests hold under the stress mode
`COMPACT_CODE` again, with the fix.

The third needs an optimized copy of its program's body, which it got under the
stress mode `COMPACT_CODE` only while enough turns lay between two compactions.
A bisect found `7c0d4a65`, which made every frame one word longer for its return
address: the run then has 75,000 compactions where it had 79,976, and none of
its bodies is optimized where 12 were, each compaction having cleared the
budgets.

### Where

`Heap::forget_optimization_budget`, `jit/zone.rs`,
`jit::budgets_before_collection`; `crates/ns-runtime/tests/jit.rs`.

Design record: [execution.md](../design/execution.md), "The code zone".

The exemption's comment in `tests/jit.rs` names this item and is to name this
issue.
