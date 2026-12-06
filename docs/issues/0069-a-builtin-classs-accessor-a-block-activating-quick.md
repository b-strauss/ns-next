---
title: "Outer sends of fixed structure, a builtin class's accessor, a block-activating quick method and a checked arm are sent, not expressed"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-07
origin: "Road step 9's third stage, the callees always inlined, 2026-11-07, none a wrong answer"
related: [61, 402]
---

### What is slow or unexplained

*Sent, not expressed*: a builtin class's accessor
(`MethodFastPath::BuiltinClass`), whose class only the heap's tables name, which
no simple node reads; `^<parameter> value` and `cull:`, which activate a block,
whose scope a quick method has no way to lay out, so that the block escapes; and
every arm with a check in a copy that speculates nothing or at a site that
trapped (`build::Laying::expressed`).

From [execution.md](../design/execution.md), "The optimizing JIT",
"Inlining", **always inlined, still sent**: outer sends of fixed structure; a
builtin class's accessor; and `^<parameter> value` and `cull:`, which activate a
block, so that a block a quick method evaluates escapes and its callee is sent.
Strongtalk inlines its `always_inline` methods and critical selectors regardless
of size (`compiler/inliner.cpp:132-206`) and its primitives through
`PrimInliner` (`compiler/primInliner.cpp:823-930`). That `ValueOfParameter` and
`CullParameter` stay sends and weigh as cheap as an accessor is [issue
61](0061-valueofparameter-and-cullparameter-stay-sends-and-weigh-as.md); an
outer walk's structure fixed at compile time is [issue
402](0402-optimized-code-fixes-no-inherited-slot.md).

### Where

`MethodFastPath::BuiltinClass`; `build::Laying::expressed`
(`crates/ns-runtime/src/jit/optimizing/build.rs`);
[execution.md](../design/execution.md), "Inlining".
