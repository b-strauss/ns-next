---
title: "Three values of the send, push and return path cross by value through memory"
kind: investigation
areas: [interpreter, memory]
priority: P3
status: open
opened: 2026-10-25
origin: "2026-10-25."
---

### What is slow or unexplained

**Three values of the send, push and return path cross by value through memory** (2026-10-25). Everything else the path passes between functions the compiler keeps apart is at most two scalars, which Rust's ABI passes in registers; these are larger and go through a stack slot: the decided `Step` (56 bytes) that `Mutator::push_sent` and `push_step` take, the pushes' `Result<ActivationReference, Signal>` (40), and the `Popped` (24) that `Heap::pop_activation` answers on every return. The release-only size tests pin them where they are (`what_the_hot_path_passes_through_memory_stays_the_size_it_was_measured_at`, `what_a_pop_answers_stays_the_size_it_was_measured_at`), and the codegen gate counts the wide loads over narrower stores in the functions that pass them. Whether lending them, or answering them in two scalars, removes a measurable cost is unmeasured. [execution.md](../design/execution.md), "Keeping the hot path in registers".

### Where

- [execution.md](../design/execution.md), "Keeping the hot path in registers"
- `Mutator::push_sent`
- `Heap::pop_activation`
