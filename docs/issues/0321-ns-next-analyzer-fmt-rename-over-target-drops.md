---
title: "`ns-next-analyzer fmt`'s rename over the target drops the file's permissions and replaces a symlink with a file"
kind: bug
areas: [analyzer]
priority: P2
status: open
opened: 2026-10-12
origin: "Noted 2026-10-12."
---

### What happens

The formatted text is written beside the target and renamed over it, so the result has the new file's default permissions, and a symlink named on the command line becomes a regular file while its target stays unformatted.

### What should happen

The file keeps its permissions, and a symlink's target is formatted.

### Where

`crates/ns-analyzer/src/commands/fmt.rs`, `write_replacing`.
