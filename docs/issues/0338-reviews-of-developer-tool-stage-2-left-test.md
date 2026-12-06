---
title: "The reviews of the developer tool's stage 2 left test gaps in the listings"
kind: missing-test
areas: [devtool]
priority: P3
status: open
opened: 2026-11-20
origin: "Noted 2026-11-20, from the reviews of the developer tool's stage 2."
---

### What to do

None of them a wrong listing:

- [ ] No System V or AArch64 listing is pinned whole, only Windows x64's
  (`a_leafless_body_pins_its_listing`), so another platform's layout is held by
  the lines' shape alone.
- [ ] `frame_code_marks_where_a_compiled_caller_returns`
  (`tests/debug_adapter.rs`) asserts only when `machineCode` is present, so a
  change of the JIT's thresholds would leave it checking nothing, and it does
  not assert where the mark stands.
- [ ] `an_optimized_copy_lists_its_scopes`'s straight-line check is weaker for
  the earlier fast paths than for the last.
- [ ] No test reaches an inlining listing's arm whose receiver's id a collection
  reclaims before the flush (`name_freed_keys`).
- [ ] `a_refused_optimization_prints_its_plan` sizes its zone by subtraction,
  which alignment padding past half the smallest copy would make flaky.
- [ ] `record_plan` records nothing, unasserted, when a scope's body is missing.
- [ ] An `Inline` arm whose callee is not laid out is left out while an `Always`
  arm the graph does not express is listed.
- [ ] The queue's length counts listings where `recorded` does not.

### Where

`trace_events.rs` (`name_freed_keys`), `jit/mod.rs` (`record_plan`),
`trace_events/listings.rs`; [developer-tool.md](../design/developer-tool.md),
"Stage 2: printing code".

### Why

Each leaves a listing's shape or a branch held by nothing, or a test that can
pass vacuously.
