---
title: "A threaded run loop through `become` is unmeasured"
kind: investigation
areas: [interpreter]
priority: P3
status: open
opened: 2026-10-02
origin: "Decided with the user on 2026-10-02 to note it, not to plan it; `become` checked experimental in Rust 1.100.0 on 2026-11-16."
related: [222]
---

### What is slow or unexplained

**A threaded run loop through `become`, measured.** A loop whose every
instruction is a function ending in `become` (Rust's explicit tail call) would
keep `program_counter`, the code and the register base in machine registers
across instructions and give every instruction its own indirect jump -- the
threaded dispatch Strongtalk's and Cog's interpreters have. `become` is
experimental in Rust 1.100.0 (checked 2026-11-16), so the question is first how
much it would gain: an experiment on a throwaway copy, on nightly, switching
only the dispatch of the eight-byte encoding's loop to `become` and measuring it
against the `match` loop. Whether the project then moves to nightly is a
decision of its own, taken on those numbers (decided with the user on 2026-10-02
to note it, not to plan it). [execution.md](../design/execution.md), "The
compact instruction encoding".

### Where

- [execution.md](../design/execution.md), "The compact instruction encoding"
