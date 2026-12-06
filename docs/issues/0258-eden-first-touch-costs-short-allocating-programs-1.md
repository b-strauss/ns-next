---
title: "Eden's first touch costs the short allocating programs 1.5% to 6.8%"
kind: investigation
areas: [memory]
priority: P2
status: open
opened: 2026-10-04
origin: "Road step 4's measurement; noted 2026-10-04."
---

### What is slow or unexplained

Each short allocating program scavenges at most once, so nearly every allocation lands on a page of the 8 MiB eden the process has never touched -- about 1,800 extra page faults per process and their zeroing.

### Measurement

Measured with road step 4 against its base, Sieve is 6.8% slower (separated), Permute 4.5% and RichardsTon80 3.1% (separated in one sitting), and the four allocating microbenchmarks 1.5% to 3.7%, under `bench --iterations 10`. The kernel's samples are up by about 900 over sixty Sieve or Permute processes, while the barrier holds 0.1% to 0.3% of the samples and `remember` none; at `--iterations 200` every one of them is faster than before.

### Proposal or hypotheses

A smaller eden (2 or 4 MiB) would touch fewer pages and scavenge Havlak, CD and DeltaBlue roughly two to four times as often; pre-faulting eden when the heap is made would move the cost into startup and raise every program's peak working set by 8 MiB (`bench_loop.ns` from 6.5 to about 14.5 MB). Neither is measured: eden variants (2, 4 and 8 MiB, `EDEN_BYTES` in `heap/space.rs`, with `SURVIVOR_BYTES` at an eighth) over all twenty-four sources would settle it.

### Where

`heap/space.rs`; [execution.md](../design/execution.md), "What generations moved"; [memory.md](../design/memory.md), "Generations".
