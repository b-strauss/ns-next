---
title: "A read-only local a closure captures before its initializer runs reads nil under the optimized lowering"
kind: bug
wrong-output: true
areas: [compiler]
priority: P1
status: open
opened: 2026-10-14
origin: "Noted 2026-10-14."
---

### What happens

The optimized lowering never puts an immutable (`=`) local in the indirection vector, so a closure made before the local's initializer has run copies its register when it is made, while it is still nil. The argument of [compiler.md](../design/compiler.md)'s "A read-only local is never copied" -- its register is written by its initialization and by nothing after it -- overlooks a capture that precedes the initialization.

### What should happen

The closure reads the local's value, as under the reference lowering. The fix belongs in the closure conversion (`crates/ns-runtime/src/compiler/capture.rs`): putting a read-only local that such a closure captures in the vector, as a written one is, would close it. The editor's hint B stays conservative regardless, never making such a local `=` ([editor-support.md](../design/editor-support.md), "Hints").

### Program that shows it

```
| t = platform transcript. f = [x]. x = 1. |  t show: f value printString
```

prints `nil` optimized and `1` under the reference lowering, and a self-referential `fib = [:n | ... fib value: n - 1 ...]` raises "does not understand #value:" where `fib ::= [...]` answers.

### Where

`crates/ns-runtime/src/compiler/capture.rs` (`Walker::declare`); `r[vm.compiler.read-only-locals]`; [compiler.md](../design/compiler.md), "A read-only local is never copied".
