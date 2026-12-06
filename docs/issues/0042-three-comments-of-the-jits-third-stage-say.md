---
title: "Three comments of the JIT's third stage say less or other than the code"
kind: documentation
areas: [jit, library]
priority: P3
status: open
opened: 2026-10-29
origin: "Reviews of road step 8's third stage, 2026-10-28 and 2026-10-29, none of them a wrong outcome"
---

### What to do

*Wording*: the five object rows of `builtins/primitive.rs` share one
comment, part of it false for each; `application_ids.rs`'s rationale for
the table's bound is imprecise; `jit::baseline::lower`'s documentation
does not name `Lowering::Transfer`.

### Where

`crates/ns-runtime/src/builtins/primitive.rs`; `crates/ns-runtime/src/heap/application_ids.rs`; `jit::baseline::lower` (`crates/ns-runtime/src/jit/baseline.rs`).

### Why

Each comment says less or other than the code.
