---
title: "The workspace takes mimalloc from its repository at a tag, not from crates.io"
kind: code-quality
areas: [tooling, memory]
priority: P3
status: open
opened: 2026-11-29
origin: "Noted 2026-11-29."
---

### What to do

Return to a crates.io release once mimalloc's own bindings
(microsoft/mimalloc#1405) or `mimalloc` with mimalloc 3.4 or later are
published.

### Where

`Cargo.toml` (`mimalloc = { git = "https://github.com/microsoft/mimalloc", tag =
"v3.7.1" }`); `docs/design/memory.md`, "The allocator of the Rust side".

### Why

crates.io's `mimalloc` 0.1.52 builds the defective 3.3.2 and the official
bindings are not on crates.io yet.

Design record: [memory.md](../design/memory.md), "The allocator of the Rust
side".
