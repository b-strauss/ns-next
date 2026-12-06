---
title: "Object literals (§5.1.10) are not parsed"
kind: spec-deviation
areas: [syntax, compiler]
priority: P2
status: open
opened: 2026-12-06
origin: "From the specification's gap `syntax.gap.object-literal`; `frontend.md`, \"Possible future extensions\". The OPEN-WORK item covers chains and object literals together; split into two issues."
---

### What the specification says

§5.1.10 "Object Literals" (`newspeak-spec.pdf` p. 28): "*Unimplemented*. An *object literal* expression *e* evaluates to a newly allocated object *o*." The book records the gap as `r[syntax.gap.object-literal]`.

### What ns-next does

**Chains (`:|`, §5.4.4) and object literals (§5.1.10)**, both marked *Unimplemented* by the specification; object literals need the activation as enclosing object and a syntax choice. [frontend.md](../design/frontend.md), "Possible future extensions".

### Where

- [frontend.md](../design/frontend.md), "Possible future extensions"
- `r[syntax.gap.object-literal]`
