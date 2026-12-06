---
title: "The Java benchmarks' reviews left harness and comment leftovers"
kind: code-quality
areas: [tooling]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22."
---

### What to do

- [ ] A lone `--warm-up` or `--measure` without `--timed` is read as a benchmark
  name and answers `Unknown benchmark: --warm-up` rather than the usage, the
  same in both harnesses.
- [ ] `flags::<side>::rejected` does not cover `+5`, an empty value or one past
  the Java harness's range.
- [ ] The adapted DeltaBlue, Havlak and CD files keep upstream's comments, which
  name identifiers the adaptation wrote out
  (`benchmarks/are-we-fast-yet/java/`).
- [ ] The trials' source key is `DefaultHasher`'s, stable per toolchain only, so
  a toolchain change recompiles the classes once
  (`crates/ns-cli/tests/run_benchmarks.rs`).

### Where

`benchmarks/are-we-fast-yet/`; `crates/ns-cli/tests/run_benchmarks.rs`;
`execution.md`, "The Are We Fast Yet benchmarks".

### Why

Review leftovers.

Design record: [execution.md](../design/execution.md), "The Are We Fast Yet
benchmarks".
