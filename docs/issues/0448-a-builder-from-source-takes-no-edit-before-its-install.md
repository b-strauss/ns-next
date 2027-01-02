---
title: "A builder of a new class takes no edit before its first install"
kind: enhancement
areas: [library]
priority: P2
status: open
opened: 2026-12-23
origin: "The user's question on 2026-12-23, asked on the branch feature/standing-frames: a class is to be built by a program piece by piece, with one install at the end, in either dialect"
related: [2, 185, 449]
---

### Motivation

A program cannot build a new class piece by piece and install it once.
`ClassDeclarationBuilder fromSource:` answers a builder that refuses every
edit until its install ("a ClassDeclarationBuilder from source stages
nothing before its install", `r[runtime.install.module]`), so that a program
installs an empty class first and what it adds with a second install:

- between the two the world holds an empty module, which a program can see;
- when the second install is refused, the empty module stays, although an
  install changes everything or nothing
  (`r[semantics.reflection.atomic-install]`).

The design documents name the refusal and give no reason for it
([liveness-and-reflection.md](../design/liveness-and-reflection.md), "The
complete install", decision 7).

There is also no way to begin without a text: the first step is always the
source of a whole, if empty, class.

### Proposal

Not designed; the parts, each a decision of its own:

1. **A builder from source takes edits before its first install**, so that
   the one install declares the finished class or nothing. Each edit is
   checked against the staged text as an edit of an installed class is.
   The builder of a nested class added to it is reachable before the
   install too, or a tree of classes still needs several.
2. **A class is begun from a name**, without a text.
3. **A single slot is added and removed.** Today an eager slot is edited by
   replacing the whole header, as both prior arts have it, a decision of the
   MirrorBuilder's design that this part would reopen.

Members stay source text, as in both prior arts: building a body without
text would need an interface to the syntax tree of its own.

**The interface knows the two dialects** (the user, 2026-12-23). A module's
language id decides its dialect (`r[syntax.dialect]`), and a member's or a
header's text carries none. To be decided with the parts above:

- what dialect a class begun from a name has, and how a program says it;
- that a builder answers its module's dialect, so that a program knows how
  to write the texts it adds;
- what happens to a text of the other dialect: refused with a message that
  names the module's dialect, or converted. The converter, `convert`
  (`crates/ns-syntax/src/convert.rs`), takes a whole module and refuses what
  has no form in the other dialect (`r[syntax.next.conversion]`);
- whether a builder can give a module the other dialect;
- that nothing the builder writes itself -- an empty class, a class side it
  opens, a slot section -- is in the wrong dialect's delimiters.

### Prior art

Primordial Soup and Bracha's Newspeak give the builder an intermediate
declaration of its own from `fromSource:` on. Members, transient slots and
nested classes are added to it, and `install` makes the declaration
(`prior-art/primordialsoup/newspeak/Mirrors.ns`, `MutableNestedClassGroup`
and the method group's `addFromSource:`;
`prior-art/newspeak/MirrorsForSqueak.ns:241-250`). A nested class's
`addFromSource:` answers that class's builder at once. Neither begins a
class from a name alone, and in both a header is replaced whole. Neither
has a second dialect.

### Where

- `crates/ns-runtime/core-library/platform/MirrorsFactory.ns`,
  `ClassDeclarationBuilder`, `ClassHeaderBuilder`, `MixinBuilder`
- `crates/ns-runtime/src/interpreter/edit.rs`, `prepare_edit`,
  `apply_member_edit`
- `docs/spec/runtime.md`, `r[runtime.install.module]`
