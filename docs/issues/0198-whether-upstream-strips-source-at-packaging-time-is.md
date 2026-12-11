---
title: "Whether upstream strips source at packaging time is unsettled"
kind: investigation
areas: [image]
priority: P3
status: open
opened: 2026-10-19
origin: "From `image-format.md`, \"Open questions\". In `docs/OPEN-WORK.md` at the latest since `afb6862f` (2026-10-19)."
related: [230]
---

### What is slow or unexplained

**Whether upstream strips source at packaging time**, a measurement and a switch
in `CompilerApp.ns` that disagree, to be re-checked.
[image-format.md](../design/image-format.md), "Open questions".

### Measurement

**Whether upstream strips source at packaging time.** A measurement of four
`.vfuel` artifacts concluded that nothing is stripped, ~44% long text runs in
each. `CompilerApp.ns`'s `keepSource: (appName = 'TestRunner')` shows a switch
that is false for every ordinary application, which sits in tension with that.
Both can be true — different toolchain, or the measured runs were selectors
rather than source — but the claim should be re-checked rather than left
standing.

### Where

- [image-format.md](../design/image-format.md), "Open questions"
- `CompilerApp.ns`
