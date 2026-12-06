---
title: "Chains (`:|`, §5.4.4) are not parsed"
kind: spec-deviation
areas: [syntax]
priority: P2
status: open
opened: 2026-09-28
origin: "From the specification's gap `syntax.gap.chain`; `frontend.md`, \"Possible future extensions\". The OPEN-WORK item covers chains and object literals together; split into two issues. In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
---

### What the specification says

§5.4.4 (`newspeak-spec.pdf` p. 31): "**Chains** *Unimplemented*. A *chain* has
the form `e :|` *μ*. It is equivalent to `(e)` *μ*." The book records the gap as
`r[syntax.gap.chain]` ("*Unimplemented* there and without a grammar, are not
parsed").

### What ns-next does

**Chains (`:|`, §5.4.4) and object literals (§5.1.10)**, both
marked *Unimplemented* by the specification; object literals need the activation
as enclosing object and a syntax choice. [frontend.md](../design/frontend.md),
"Possible future extensions".

### Where

- [frontend.md](../design/frontend.md), "Possible future extensions"
- `r[syntax.gap.chain]`
