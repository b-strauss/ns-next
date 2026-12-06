---
title: "The editor misses a reserved id in a program's file that stands at a shipped source's place"
kind: bug
areas: [analyzer]
priority: P2
status: open
opened: 2026-11-19
origin: "Noted 2026-11-19."
---

### What happens

**The editor misses a reserved id in a program's file that stands at a shipped source's place** (noted 2026-11-19). The analyzer exempts a document from the reserved-namespace finding when it is a copy of the binary's own source: its text that source's byte for byte, or its path ending in that source's place below a `core-library` directory, or a fingerprint's directory within one (`crates/ns-analyzer/src/module_metadata.rs`, `is_the_binary_s_own`), since the copy of `Kernel.ns` being edited is no longer the binary's text. So a program's own `…/core-library/Kernel.ns` declaring `newspeak.core.Kernel` shows clean in the editor, while `ns-next run` refuses it: a false negative of the editor only, never of the loader. [editor-support.md](../design/editor-support.md), "Module metadata".

### Where

- [editor-support.md](../design/editor-support.md), "Module metadata"
- `crates/ns-analyzer/src/module_metadata.rs`
- `Kernel.ns`
- `…/core-library/Kernel.ns`
