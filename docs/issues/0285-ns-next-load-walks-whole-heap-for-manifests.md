---
title: "`ns-next load` walks the whole heap for the manifests an image kept"
kind: performance
areas: [image]
priority: P3
status: open
opened: 2026-11-19
origin: "Noted 2026-11-19."
---

### What is slow or unexplained

To warn of an ambiguous `at:version:` that `main:args:` makes, as `run` does ([modules.md](../design/modules.md), decision 4), `load` finds the instances of the manifest's class by one walk of the occupied object space (`program::kept_manifests`, `Heap::instances_of`), on every load of a project image, also where the application kept no manifest.

### Measurement

Unmeasured.

### Proposal or hypotheses

The decoder fills every graph record in its graph pass already and could note the instances of the manifest's root class there at no extra pass; measure the walk before choosing.

### Where

`crates/ns-cli/src/program.rs`, `kept_manifests`; `Heap::instances_of`.
