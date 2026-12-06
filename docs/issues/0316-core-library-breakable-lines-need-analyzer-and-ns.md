---
title: "The core library's breakable lines need the analyzer and `ns-next` to be one build"
kind: bug
areas: [analyzer, plugin]
priority: P2
status: open
opened: 2026-11-15
origin: "Noted 2026-11-15."
---

### What happens

The plugin bundles `ns-next-analyzer` and takes `ns-next` from the settings; the
library's files are the runtime's shipped sources, and the analyzer answers a
file as a shipped module only when its text is, byte for byte, one of its own
shipped texts. When the two binaries are different builds whose shipped sources
differ, `Kernel.ns` and the others are answered as ordinary modules: their
breakable lines are approximate, a line breakpoint may be refused where the
runtime would take it, or offered where it moves.

### What should happen

The analyzer would need the runtime's shipped sources -- the fingerprint
directory the plugin shows, or the runtime's binary itself -- to compile a
library file as that build's shipped module.

### Where

`crates/ns-analyzer/src/breakable.rs`;
[editor-support.md](../design/editor-support.md), "Breakable lines", "The core
library".
