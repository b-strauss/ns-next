---
title: "A forwarding `Proxy` breaks the contract of `==` and `=`"
kind: design-question
areas: [library, interpreter]
priority: P2
status: open
opened: 2026-11-01
origin: "The kernel's `Proxy`, 2026-11-01"
---

### The question

**A forwarding `Proxy` breaks the contract of `==` and `=`** (noted
2026-11-01). A program's subclass of `Proxy` that forwards every message
sends `==`, `=`, `hash` and `identityHash` on to its target. For a
target of the kernel's classes or of a class without an `=` (and `==`)
of its own -- a target whose `=` asks its argument, as some mirrors'
do, can answer otherwise -- `proxy == target` is true but `target ==
proxy` false, `proxy == proxy` and `proxy = proxy` are false (they are
`target == proxy` and `target = proxy`), and a forwarding proxy stored
as a key of a `Map` or an `IdentityMap`, or an element of a `Set`, is
never found again and is stored twice. §5.5 asks a proxy to be
indistinguishable from its target; a future is, because the runtime sees
through it in every identity and equality leaf (`interpreter/future.rs`),
but no other proxy is. `Kernel.ns`, `Proxy>>==`, `Proxy>>=` and
`Proxy>>identityHash`, state it.

Deliberate and harmless beside it: the `=` of `ObjectMirror`,
`ClassDeclarationMirror`, `MethodMirror` and `SlotDeclarationMirror`
asks the other object whether it is such a mirror and for what it
reflects, so an object of a program's that claims to be one decides the
symmetry with it; the comparison hands it nothing a mirror holds back
(`MirrorsFactory.ns`, each `=`).

### Options

Whether a program's proxy should get the same -- a forwarder the runtime
knows to see through, or an `Object>>==` that unwraps one -- or whether
§5.5's indistinguishability is the forwarder's to arrange, is open:

- a forwarder the runtime knows to see through, as it sees through a
  future;
- an `Object>>==` that unwraps one;
- §5.5's indistinguishability left to the forwarder to arrange.

### What decides it

§5.5 (`newspeak-spec.pdf`), which asks a proxy to be indistinguishable
from its target.

### Where

- `crates/ns-runtime/core-library/Kernel.ns`, `Proxy>>==`, `Proxy>>=`, `Proxy>>identityHash`
- `interpreter/future.rs`
- `MirrorsFactory.ns`, each mirror's `=`
