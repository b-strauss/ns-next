---
title: "The optimizing tier's first stage left three unmeasured costs"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-05
origin: "Reviews of road step 9's first stage, 2026-11-05, none a wrong answer"
---

### What is slow or unexplained

*Costs*, in `crates/ns-runtime/src/jit/`:

- `sends::call_slots`' path for an instruction that is no cached send
  decodes and clones it, on the exit's, the cut's and the
  materialization's paths only.
- A frame read valid across a forward merge with no frame node between
  is dropped and read again (`optimizing/build.rs`), extra loads only.
- The bindings kept per block for the allocation's verifier are
  unmeasured in memory.

### Where

`sends::call_slots`; `crates/ns-runtime/src/jit/optimizing/build.rs`; the allocation's verifier.
