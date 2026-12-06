---
title: "A code row records the first `MixinMethod` that registered its body"
kind: bug
areas: [memory, interpreter]
priority: P2
status: open
opened: 2026-10-24
origin: "Noted 2026-10-24."
---

### What happens

`Heap::register_code` fills a row's `method` only while it is `None`, and `reify` rebuilds a method frame's `FrameKind::Method` from that row (`Heap::code_method`). Were two methods ever to share one `Rc<CompiledCode>`, a frame of the second would reify naming the first, and a mirror or an image would see the wrong method. Nothing shows that no two do: the image decoder builds a superseded version's method around the decoded body (`image/decode.rs`), and a lazy slot's getter takes the code it is handed (`MixinMethod::lazy_slot_getter`).

### What should happen

Either show in [object-model.md](../design/object-model.md), "An application has two ids", that every `MixinMethod` owns its body, or key the row by method.

### Where

`crates/ns-runtime/src/heap.rs`, `register_code`, `code_method`; [execution.md](../design/execution.md), "Representation".
