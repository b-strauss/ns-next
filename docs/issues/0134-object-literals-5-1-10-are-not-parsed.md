---
title: "Object literals (§5.1.10) are not parsed"
kind: spec-deviation
areas: [syntax, compiler]
priority: P2
status: open
opened: 2026-09-28
origin: "From the specification's gap `syntax.gap.object-literal`; `frontend.md`, \"Possible future extensions\". The OPEN-WORK item covers chains and object literals together; split into two issues. In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
related: [421]
---

### What the specification says

§5.1.10 "Object Literals" (`newspeak-spec.pdf` p. 28): "*Unimplemented*.
An *object literal* expression *e* evaluates to a newly allocated object *o*."
The book records the gap as `r[syntax.gap.object-literal]`.

### What ns-next does

**Chains (`:|`, §5.4.4) and object literals (§5.1.10)**, both
marked *Unimplemented* by the specification; object literals need the activation
as enclosing object and a syntax choice. [frontend.md](../design/frontend.md),
"Possible future extensions".

NewspeakNext has made its syntax choice (issue 421, decided with the
user on 2026-12-15): the contextual word `object` before a class body or
`extends`, `object { … }`, `object extends Panel new: x with Draggable
{ … }`, as Kotlin's object expression and Grace's object constructor
have it (`r[syntax.next.object-literal]`). `ns-syntax` and the formal
model read such a literal whole and refuse it under
`r[syntax.gap.object-literal]` where it begins, and the converter
refuses it going to Newspeak3; Newspeak3 has no syntax for one, and
neither dialect gives it a meaning.

### Where

- [frontend.md](../design/frontend.md), "Possible future extensions"
- `r[syntax.gap.object-literal]`
