---
title: "A second class record applying a module's root row still loads"
kind: investigation
areas: [image]
priority: P3
status: open
opened: 2026-10-13
origin: "2026-10-13, when module roots became records."
---

### What is slow or unexplained

**A second class record applying a module's root row** (2026-10-13), beside the one the module section names, still loads, as it did before module roots became records: nothing a run writes has one, and whether the decoder should refuse it is undesigned (`image/modules.rs`, `module_root_classes`). [image-format.md](../design/image-format.md), "Module section".

### Where

- [image-format.md](../design/image-format.md), "Module section"
- `image/modules.rs`
