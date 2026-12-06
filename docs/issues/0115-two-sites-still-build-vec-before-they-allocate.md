---
title: "Two sites still build a `Vec` before they allocate"
kind: performance
areas: [library, interpreter, memory]
priority: P3
status: open
opened: 2026-10-22
origin: "Noted 2026-10-22, after road step 6 (\"Arrays without a `Vec`\")."
---

### What is slow or unexplained

**Two sites still build a `Vec` before they allocate** (noted 2026-10-22): `Array`'s copy leaf (`builtins/collections.rs`, the `copyFrom:to:` leaf, about line 192) collects the elements into a `Vec` and hands it to `Mutator::new_array`, and `handler_message` (`interpreter/resolve.rs`, about line 613) copies a `doesNotUnderstand:` message's arguments with `to_vec`, as `Array new:`, `MakeArray` and `MakeVector` did before road step 6. [memory.md](../design/memory.md), "Arrays without a `Vec`".

Checked 2026-12-06: still open -- the copy leaf collects into a `Vec` (`builtins/collections.rs`, about line 196), and `interpreter/resolve.rs` calls `arguments.to_vec(&self.heap)` (now about line 847).

### Where

- [memory.md](../design/memory.md), "Arrays without a `Vec`"
- `builtins/collections.rs`
- `Mutator::new_array`
- `interpreter/resolve.rs`
