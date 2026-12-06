---
title: "Files are parsed one after another where they could be parsed in parallel"
kind: performance
areas: [syntax, tooling]
priority: P3
status: open
opened: 2026-10-17
origin: "Noted 2026-10-17."
---

### What is slow or unexplained

Every module parses independently, so the callers that parse many -- `ns-next-analyzer parse-corpus` and `fmt`, the language server once it reads a whole workspace, `cargo xtask shipped-code` and a boot from source that parses several core-library modules -- can parse them on several threads (`std::thread::scope`, no dependency). Within one file the steps are sequential, and the largest file takes about 3.5 ms under mimalloc, too little for threads to pay.

### Measurement

Not measured yet.
