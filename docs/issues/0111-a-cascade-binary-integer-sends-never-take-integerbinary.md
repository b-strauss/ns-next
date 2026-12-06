---
title: "A cascade's binary integer sends never take `IntegerBinary`"
kind: performance
areas: [compiler]
priority: P3
status: open
opened: 2026-12-06
origin: "From the compiler's arithmetic inlining."
---

### What is slow or unexplained

**Cascades through the integer fast path.** `lower_cascade` emits every message
with `emit_ordinary_send_with_receiver`, so a cascade's binary integer sends
never get `IntegerBinary` (`compiler/lower.rs:1514`).

Checked 2026-12-06: still open -- `lower_cascade` (`compiler/lower.rs`, now
about line 2865) still emits `emit_ordinary_send_with_receiver`.

### Where

- `compiler/lower.rs:1514`
- `compiler/lower.rs`
