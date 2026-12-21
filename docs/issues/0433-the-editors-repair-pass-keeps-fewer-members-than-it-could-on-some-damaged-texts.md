---
title: "The editor's repair pass keeps fewer members than it could on some damaged texts"
kind: enhancement
areas: [syntax]
priority: P3
status: open
opened: 2026-12-20
origin: "Review of the editor's repair pass, 2026-12-20, branch feature/newspeaknext-syntax; the user decided that member-keeping on damaged text is best effort"
related: [432]
---

### Motivation

The editor's repair pass (`parser/repair.rs`, `repair/skeleton.rs`,
`repair/evidence.rs`) keeps every member outside a single damage's reach
on the modules of the promise's domain, and it keeps the members of
text it cannot read worse than it could on some others. Error reporting
on damaged text is held to its standard: one sensible first error that
names a rule, and no flood. How many members the pass keeps is best
effort, and a damaged text is held only to decision 16, nothing
invented, promise 3 over its domain, linear time and the stack bound.
Each residual below loses members, or reads a class token by token where
a counted skeleton would keep them, on a text a single damage of a valid
module makes.

### Proposal

Each residual is a separate piece, in the order the review found them:

- `class` inside a type, `<Presenter class>`, ends the pass's reading of
  the type (`type_end` in `skeleton.rs`), so a member head such as
  `superButton ^<super ButtonFragment class> = (` is no head to it, and
  a damage in such a module loses its members. Allowing it exposes a
  second defect, `root_side_closer` dropping an instance side's `)`
  after a lost body opener.
- `Heads::head_types` opens a type at any `<` after a name that a `>`
  closes, in code and in a superclass clause too, where the pass opens
  one only in a member head and a class's factory pattern. On
  `NewspeakNext class O {} { class A extends S foo: ( x < [ y > { } )
  {} { method m { return 1 } } }` with the `]` deleted, the pass
  forgets the counted class and places nothing for it.
- An object literal in a counted class's clause is no holder: a reader
  is made only where no skeleton was counted, so its groups hold no
  members. `frontend.md` says an object literal's group holds its members
  as a side does.
- A lazy slot's head is not placed again after a lift, so a lazy slot
  after a lifted member can lose its place.
- A Newspeak3 head whose type lost its `>` is not repaired, because
  `class A < Integer = (` is valid text; the repair would read a valid
  head as damaged.
- A lost class-side colon is recognised only behind a header that holds
  no expression. Otherwise the three groups are read as a group before
  the header, the header and the instance side.
- `KernelForSqueak.ns` of the corpus without the token at index 1696
  loses 12 members, the one deletion of 803,856 in the corpus and the
  goldens that loses members against the earlier pass.
- The stack a nesting level takes is not measured again since
  `parse_class_declaration` gained a frame, so the figures of
  `frontend.md`, "Recovery", rule 7 may be low by one frame per class
  level, on `parse` as well as the editor's entry; see issue
  [432](0432-parse-takes-a-mebibyte-of-stack-for-128-levels-in-open-methods.md).
- One error flood remains on the incremental path: damage 13 of the
  generic-class golden, `class Map <[K,  [ V]> new: ...`, reads 26
  errors against 11 for the whole read, with the same first error. R
  places the stray `[` differently when the nested class's region is
  read alone, since the region ends before the next member. Accepted as
  best effort.
- In 44 cases of the incremental shapes the first error lands in another
  member than the whole read's, each at or nearer the typed damage,
  because a region is read in isolation and its read blames the member
  that left a group open where the whole read runs on. Accepted as best
  effort.

### Where

`crates/ns-syntax/src/parser/repair.rs`, `repair/skeleton.rs`,
`repair/evidence.rs`, `crates/ns-syntax/src/parser/declaration.rs`;
[frontend.md](../design/frontend.md), "Recovery".
