---
title: "The memory bound under a crafted artifact is proportional but large"
kind: bug
areas: [image]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `73ed6d01` (2026-10-24, \"docs: activations as frames of tagged words\")."
---

### What happens

The memory bound under a crafted artifact is proportional but large, about 129 ×
(limit + reserve) stack frames: `MAX_BLOCK_NESTING` is 128, and the encoder does
not refuse deeper nesting.

### What should happen

A smaller bound, and an encoder that refuses what the decoder refuses.

### Where

`crates/ns-runtime/src/image/decode.rs`, `MAX_BLOCK_NESTING`; `image/encode.rs`;
`r[vm.heap.no-recursion-over-input-depth]`.
