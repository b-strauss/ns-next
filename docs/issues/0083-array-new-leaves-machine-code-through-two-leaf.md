---
title: "`Array new:` leaves machine code through two leaf calls"
kind: performance
areas: [jit, library]
priority: P2
status: closed
opened: 2026-12-05
closed: 2026-12-07
resolution: "Closed by the branch feature/allocating-row-stubs: the send of `Array` answered by its builtin class's stub (`Node::BuiltinClass` in optimized code), and `new:` of a size from 0 to 253 by the row stub `ArrayNew`, which allocates in eden, and by `Node::NewArray` in optimized code, which leaves for a full eden by an exit that is no trap; one iteration's mirror method leaf and leaf stub calls fall to none and none in Storage, 94 and none at the `Vector` initializer in DeltaBlue, 506 and 15 in CD, 1,336 and 13,751 (none of them `Array`'s) in Havlak, (read again with the exit for a full eden: the same in Storage and DeltaBlue, no trap for a full eden in either), and the programs run 67.7%, 12.0%, 5.9% and 14.6% faster (execution.md, \"What the profile's findings moved\")"
origin: "2026-12-05, the profile's readings after its findings."
---

### What is slow or unexplained

**`Array new:` through two leaf calls** (2026-12-05, the profile's readings
after its findings; [execution.md](../design/execution.md), "What the profile's
findings moved"). It is now the largest count of calls leaving machine code in
the object-heavy programs: the send of the lexical name `Array` -- `Som`'s
`Vector` initializer reaches it at depth 0 (`SendLexical #Array`) -- goes
through the leaf stub (`Leaf::Act`), and the `new:` sent to the class through
its mirror method leaf (`arrayClass:new:ifFail:`), which allocates. Timed
readings (`--timed --warm-up 1000 --measure 5000`): Storage 22.2 million of
each, DeltaBlue 10.6 million, CD 1.71 million; Havlak 737,276 an iteration.

### Proposal or hypotheses

Why the send of `Array` is not served by a stub -- which target its cell
records -- was not established; the allocation wants a row stub that allocates
in eden, as a `Float` row's box is allocated
([execution.md](../design/execution.md), "Floats in machine code"), and a node
in optimized code beside the existing `MakeArray`'s allocation.

### Where

- [execution.md](../design/execution.md), "What the profile's findings moved"
- [execution.md](../design/execution.md), "Floats in machine code"
- `Leaf::Act`
