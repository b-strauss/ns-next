---
title: "Why Havlak still makes 85 full collections cannot be seen"
kind: investigation
areas: [memory]
priority: P3
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What is slow or unexplained

Road step 4 took Havlak from 780 full collections to 85, and its scavenges are
the expensive ones, 0.65 ms each. Whether its survivors are tenured early -- by
a full survivor space or the adaptive threshold -- or its graph is long-lived
and rightly tenured, `--collector-statistics` cannot say, since it reports no
promoted bytes, no survivor occupancy and no tenuring threshold.

### Proposal or hypotheses

Recording the three per scavenge would answer it before the survivor spaces'
size or the threshold's rule is revisited.

### Where

`crates/ns-cli/src/entry.rs`, `print_collector_statistics`;
`Heap::collector_statistics`; [execution.md](../design/execution.md), "What
generations moved".
