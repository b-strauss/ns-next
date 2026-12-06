---
title: "The resolver lives in `ns-runtime`, not in a crate of its own"
kind: design-question
areas: [compiler, tooling]
priority: P3
status: open
opened: 2026-10-04
origin: "Resolver and tooling crates, 2026-10-04"
---

### The question

**The resolver as a crate of its own.** It lives in `ns-runtime`
(`resolver/`). A crate of its own would separate the front end from the VM
and let a tool that needs only bindings — a lighter language server —
leave the runtime unlinked (the formatter needs none: it is
`ns-syntax`'s).

### Options

- **Leave it in `ns-runtime`.** It is not worth it yet: the resolver uses
  the runtime's symbol interner, `Binding`, `ResolvedModule`,
  `SourceOrigin`, `instantiate::method_name`, `mixin`'s `RootClauseDefect`
  and `CLAUSE_INDEX_LIMIT`, and `nested::superclass_clause_message`, which
  would all move with it; and the VM mirror's first lock (`CLAUDE.md`, "The
  VM mirror is a capability") rests on `resolve_kernel` being `pub(crate)` —
  in a crate of its own it would turn public, and any Rust host could
  resolve a module with `Binding::MirrorSend`. No tool today would gain:
  the analyzer links the runtime for `disasm` and `inspect`, and
  `ns-tooling` resolves through it.
- **A crate of its own**, deciding first how the mirror's lock survives
  the split — for example the runtime setting `MirrorSend` into the
  bindings after resolving, instead of the resolver recording it.

### What decides it

Revisit when a tool must run without the runtime or compile times show
it, deciding first how the mirror's lock survives the split
(`r[vm.mirror.binding-only-in-shipped-resolution]`).

### Where

- `crates/ns-runtime/src/resolver/`
- `resolver::resolve_kernel`, `Binding::MirrorSend`
