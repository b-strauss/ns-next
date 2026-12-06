---
title: "`bench_megamorphic.ns` is 1.3 to 3.1% slower since road step 5b1, undiagnosed"
kind: investigation
areas: [interpreter]
priority: P2
status: open
opened: 2026-10-18
origin: "2026-10-18, road step 5b1; measured again 2026-11-01 (\"What reclamation moved\") and after stage 5."
---

### What is slow or unexplained

**`bench_megamorphic.ns` since road step 5b1** (2026-10-18): +1.3-2.1% against master after the private and super slot accessor check, on all three pinned builds a side, where every other program measured within noise. It is at the edge of build noise and not diagnosed: the check runs only on a private or super slot accessor's send, and the benchmark's megamorphic sends are method sends, so a code-layout effect is as likely as a cost of the check itself. It stayed: "What closures in machine code moved" measured +3.1% against `master` (not reproduced in a second sitting), and "What reclamation moved" +2.8% (4.744 against 4.613 ms, 2026-11-01), with stage 4's tree before the reclamation already +2.7% in the same sitting and level with the head (+0.1%); its loop ran interpreted there, so the cost lies in the interpreter's send or its layout. Since stage 5 its loop runs in machine code, 85.1% faster than `master` ("What on-stack replacement moved" in [execution.md](../design/execution.md)), so the cost is the interpreter's alone, to be diagnosed with the JIT off. [object-model.md](../design/object-model.md), "What a slot access checks"; [execution.md](../design/execution.md), "What reclamation moved".

### Where

- [execution.md](../design/execution.md)
- [object-model.md](../design/object-model.md), "What a slot access checks"
- [execution.md](../design/execution.md), "What reclamation moved"
- `bench_megamorphic.ns`
