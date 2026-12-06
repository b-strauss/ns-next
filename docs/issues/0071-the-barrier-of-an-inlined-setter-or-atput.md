---
title: "The barrier of an inlined setter or `at:put:` calls its leaf out of line and spills every live value"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-07
origin: "Road step 9's third stage, the callees always inlined, 2026-11-07, none a wrong answer"
---

### What is slow or unexplained

*Costs*: the barrier of a setter and of an `Array`'s `at:put:` calls the
remembering leaf out of line, so that every value live across either leaves the
registers the call clobbers -- moved into a survivor or written back -- on the
straight line too.

### Where

`MacroAssembler::store_with_barrier`; [execution.md](../design/execution.md),
"Inlining".
