---
title: "Stage 5 of the debugger's tests assert too little or not at all"
kind: missing-test
areas: [debugger]
priority: P3
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What to do

*Tests*: `an_error_is_the_result_and_the_program_goes_on` asserts only that the
error's description is not empty,
`a_collection_during_an_evaluation_keeps_the_stop_s_values` does not show that a
collection ran, and
`a_block_an_evaluation_stored_reads_the_frame_after_it_returned` asserts only
that the answer has a class name; none evaluates in a frame whose optimized code
inlined scopes, restarts the initializer of a declaration with no slots,
smart-steps in a `whileFalse:` loop over a bare local, or detaches with marks
set; and the endless evaluations' tests (`start_endless`) wait for the
evaluation to start by a sleep (`crates/ns-runtime/tests/debugger.rs`). The
refusal of `PAUSE_DEBUGGER`'s reader to evaluate while a breakpoint's token
waits (`Breakpoints::waits_for_a_fetch`) is exercised only beside the stress
mode `SUSPEND_FRAMES`, by one test, never by `PAUSE_DEBUGGER` alone; and the two
regression tests of the stage's end-of-batch fixes,
`a_suspended_frame_refers_from_the_stack` and
`a_stress_pause_beside_suspensions_leaves_a_token_to_its_frame`, do not assert
their precondition -- that a frame was suspended, that a token waited when the
mode stopped -- so a change that stopped producing it would leave them passing
vacuously.

### Where

- `crates/ns-runtime/tests/debugger.rs`
- `Breakpoints::waits_for_a_fetch`
