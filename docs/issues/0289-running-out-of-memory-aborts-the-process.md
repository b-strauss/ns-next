---
title: "Running out of memory aborts the process; there is no Newspeak-level out-of-memory error"
kind: bug
areas: [memory, library]
priority: P1
status: open
opened: 2026-10-03
origin: "Decided with the user on 2026-10-03 that allocation stays infallible"
---

### What happens

**Running out of memory aborts the process; there is no Newspeak-level
out-of-memory error.** A commit the operating system refuses, or the object
space's reservation used up (64 GiB on a 64-bit target), ends in
`std::alloc::handle_alloc_error` (`heap.rs`, `out_of_memory`), as a failed `Vec`
push does -- decided with the user on 2026-10-03, so that allocation stays
infallible and no hot path carries a `Result`.

### What should happen

An error a program can handle, signalled before the space is exhausted, which is
not designed yet. The decision of 2026-10-03 settled the mechanism -- allocation
stays infallible, no hot path carries a `Result` -- not that a valid program
ends in an abort; filed as a defect at `P1` with the user on 2026-12-06, beside
the other aborts of a valid program's allocation.

### Program that shows it

Any program that keeps allocating reachable objects past the object space's
reservation or the memory the operating system commits.

### Where

- `heap.rs`, `out_of_memory`
- [memory.md](../design/memory.md), "The object space"
