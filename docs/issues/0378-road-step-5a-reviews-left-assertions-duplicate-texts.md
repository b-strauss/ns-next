---
title: "Road step 5a's reviews left assertions, duplicate texts and comments that say less or more than the code"
kind: code-quality
areas: [memory, library]
priority: P3
status: open
opened: 2026-10-18
origin: "Noted 2026-10-18, road step 5a's reviews."
related: [462]
---

### What to do

- [ ] The "once" of `Heap::record_mixin_object` is a `debug_assert!` only.
- [ ] A thread that boots both from the embedded shipped code and from source
  holds two copies of a shipped module's text, `shipped_module_text`'s and the
  resolved module's (`interpreter/core_library.rs`).
- [ ] `ClassDeclarationMirror>>=` is asymmetric with an object that answers
  `isKindOfClassDeclarationMirror` falsely, which is harmless, since the
  `MixinMirror>>=` it ends in hands the reified mixin to the module's own
  mirrors only.
- [ ] A class side's `simpleName` is its `name`, `'Klass class'`, which no prior
  art pins.
- [ ] The shipped boundary's walk (`tests/platform.rs`,
  `no_mirror_answers_a_withheld_value`) sends every public unary method of every
  facet, `garbageCollect` and the transcript's `newLine` among them, and pins
  exact counts, seven facets and 37 classes, that change with every facet.
- [ ] Three comments of `MirrorsFactory.ns` and one link say less or more than
  the code: the root's "forces no future it is given" holds for reflectees and
  anchors, while a future passed as the argument of `ObjectMirror>>=` or
  `findMirrorNamed:` is forced by the ordinary sends to it; `ClassMirror>>=`'s
  comment names the asymmetry against a navigated mirror only, though a
  program's subclass against a plain `ClassMirror` is asymmetric too; and
  `object-model.md`'s bullet on futures links "A mirror sends its reflectee
  nothing" rather than "A mirror forces no future".

### Where

As listed.

### Why

Review leftovers; the comments are part of the shipped source (editing one
changes the golden image fixture's fingerprint).
