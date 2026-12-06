---
title: "Nested inlined conditionals compile to code that doubles with each level"
kind: bug
areas: [compiler]
priority: P1
status: open
opened: 2026-10-25
origin: "Measured 2026-10-25, while bounding `bytecode::leftovers`."
---

### What happens

An inlined form's fallback closure holds its blocks compiled again, with their
own inlined forms and fallbacks. `a ifTrue: [b g: a. X]` ten deep compiles to
1,024 bodies, and twenty deep took 4.7 s where ten took 5 ms (measured
2026-10-25, a debug test build, while bounding `bytecode::leftovers`). A source
of about 400 bytes, `(a and: [(b g: a) or: [...]])` ten deep, compiles to
1,048,576 bodies and 18,175,273 instructions under the optimized lowering,
against 21 bodies and 106 instructions under the reference one. The duplication
multiplies the bodies and call sites per family, about 17 instructions per body
there, so the per-body instruction limit of 2^20 does not bound it
([compiler.md](../design/compiler.md), "Limits").

Checked 2026-12-06: nothing in `crates/ns-runtime/src/compiler/` bounds the
bodies of one family or the depth of the duplication. The parser's nesting limit
of 128 bounds the levels, not their product. The family's sends are numbered by
one `u32` counter, and `Lowerer::take_call_site` (`compiler/lower.rs`) panics
with "internal: more than u32::MAX - 1 sends in one code family" past it; long
before that, each level doubling the bodies, a deeper nesting of the same small
source exhausts the memory the compile allocates and ends the process, or runs
for hours -- twenty levels took 4.7 s, so thirty would take about an hour by the
measured doubling. Not run: derived from the code and the measurement above.

### What should happen

Every level is valid Newspeak; a fallback could instead share one closure body
per block literal.

### Program that shows it

`(a and: [(b g: a) or: [...]])` nested ten deep (about 400 bytes).

### Where

`crates/ns-runtime/src/compiler/control_flow.rs`;
[execution.md](../design/execution.md), "Fallback blocks".
