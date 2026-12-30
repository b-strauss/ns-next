---
title: "No mirror reaches an activation or a thread"
kind: spec-deviation
areas: [library, debugger]
priority: P2
status: open
opened: 2026-10-18
origin: "2026-10-18, road step 5a. `ActivationMirror` for programs is part of the debugger's stage 6 in `docs/OPEN-WORK.md`'s \"Next\"."
related: [1, 9, 189, 401]
---

### What the specification says

§8.2 "Reflection" (`newspeak-spec.pdf` p. 47): "It is possible to gain access to
the current activation object and its properties, including its continuation
object." and "*Reflective access to activations supports applications that
otherwise require continuations*." The book records the gap as
`r[semantics.gap.reflection.activation]`.

### What ns-next does

**The activation and thread mirrors** (2026-10-18): road step 5a reads classes,
mixins, methods and objects, not activations. §8.2 asks for "access to the
current activation" through mirrors (`newspeak-spec.pdf` p. 47), and
edit-and-continue needs a mirror on a suspended one; Primordial Soup's
`ActivationMirror` and `ThreadMirror`
(`prior-art/primordialsoup/newspeak/Mirrors.ns:32`, `:2484`) are the model, over
the kernel-private activation objects that exist. An activation holds what the
shipped-level rule withholds -- a shipped frame's registers hold the kernel and
the VM mirror -- so the rule has to reach frames before one is handed out.
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "Mirrors
that read".

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "Mirrors
  that read"
- `prior-art/primordialsoup/newspeak/Mirrors.ns:32`
- `r[semantics.gap.reflection.activation]`
