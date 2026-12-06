---
title: "A started `Stopwatch` carried across a snapshot reads a wrong time in another process"
kind: bug
wrong-output: true
areas: [library, image]
priority: P1
status: open
opened: 2026-09-30
origin: "Undated in the open work, where it stands at the latest since `92f65b23` (2026-09-30, \"docs: the README, provenance scope, stopwatch defect and benchmark paths match the tree\")."
---

### What happens

A `Stopwatch`'s clock counts from an origin taken once per process
(`platform.rs`, `CLOCK_ORIGIN`), where Primordial Soup's primitive reads the
operating system's per-boot monotonic clock, so a start written by one process
and read against another's origin gives a wrong elapsed time, negative whenever
the loading process is younger than the start was, at exit status 0.

### What should happen

The stopwatch reads on from the elapsed time it had. Options, none decided:

- read the operating system's monotonic clock as Primordial Soup does (right
  across processes of one boot, still wrong across a reboot or another machine);
- rebase a started stopwatch on load, so it reads on from the elapsed time it
  had when written;
- record the writing process's clock reading in the image and offset the loading
  process's origin by it, which rebases every reading at once without a rule for
  `Stopwatch`.

### Program that shows it

A program that starts a `Stopwatch`, writes an image with it (`ns-next build`),
and reads it after `ns-next load` in another process.

### Where

`crates/ns-runtime/src/platform.rs`, `CLOCK_ORIGIN`; pinned today only within
one process (`tests/image.rs`, `a_stopwatch_is_a_record_of_its_shipped_class`);
[core-library.md](../design/core-library.md), "The platform".
