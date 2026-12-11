---
title: "The dev profile's `opt-level = 2` against 1 is unmeasured on the stress runs"
kind: investigation
areas: [tooling]
priority: P3
status: open
opened: 2026-11-30
origin: "Estimated by the second profile of the stress runs; decision with the user on 2026-11-30 to measure it in the CI."
related: [131]
---

### What is slow or unexplained

Whether the dev profile should build at `opt-level = 2` instead of 1, a question
of the stress runs' cost, against slower builds and worse stepping in a
debugger.

### Measurement

Estimated by the second profile of the stress runs (before that round's work) at
about 10% off every mode's time -- about 1,400 s summed over the group now. Not
measured.

### Proposal or hypotheses

Decided with the user on 2026-11-30: measured in the CI, both levels on the same
runner over the same suite, build time included, and decided then; the gates run
there since 2026-11-30 ([README.md](../design/README.md), "The gates in the
CI"), so it can be measured now.

### Where

`Cargo.toml`'s dev profile; the `stress` group (`xtask/src/main.rs`).
