---
title: "`parse` takes about a mebibyte of a debug build's stack for 128 nested classes in open methods"
kind: bug
areas: [syntax]
priority: P1
status: open
opened: 2026-12-19
origin: "Review of the editor recovery's Task 17.6, 2026-12-19, branch feature/newspeaknext-syntax; the user sent it to an issue the same day"
related: [433]
---

### What happens

`r[syntax.nesting-limit]` lets a text nest 128 levels before the parser
refuses it with one diagnostic and no recursion past that point. The
costliest level for `parse` is a nested class inside a method the text
left open. Each such level passes through the method's statement and its
speculative member parse as well as through the class. On x86-64
Windows, measured as the slope of the smallest thread stack the text
parses on (`docs/design/frontend.md`, "Recovery", rule 7), one level
takes 7.7 KiB of a debug build's stack and 7.2 KiB of a release build's,
in either dialect.

128 such levels therefore need a debug build's whole 1 MiB thread:

| Tree | `parse` at depth 128, open-methods shape, Windows x64 debug |
|---|---|
| merge base 09208d89 (`master`) | 1,281 KiB: does not fit a 1 MiB thread |
| f2879062 (feature/newspeaknext-syntax) | 974 to 1,024 KiB over three runs: at the edge |

A text like that is refused, but `parse` must answer it with
diagnostics. It must never overflow the stack and abort the process.
Windows gives a program's main thread 1 MiB unless the binary asks for
more. A text of this shape, given to a debug `ns-next` or to any thread
of the default size, can abort the process. A release build is a little
below the edge.

The editor's entry, `parse_for_editor`, is held to 1 MiB by
`every_depth_128_shape_recovers_on_a_one_mebibyte_stack`. It reads the
same text at 3.8 KiB a level, because the bracket-repair pass closes
each method before the class after it. No test holds `parse` to a bound.

### What should happen

Every depth-128 shape of both dialects should parse on a 1 MiB thread in
a debug build, with room to spare, and a test should hold `parse` to
that bound as one already holds the editor: the shapes of
`every_depth_128_shape_recovers_on_a_one_mebibyte_stack` read by `parse`
on a 1 MiB thread. That means a smaller frame per level on the path
through an open method's statement and its speculative member parse.
The editor branch's frame work already took the class levels from 705 to
512 KiB at depth 128, by keeping what a frame does before and after the
recursion in frames of their own (`#[inline(never)]`) and boxing the
head, the inheritance and the header's group. Moving the class body's
non-class members into a frame of their own was tried and made this
shape worse, 8.21 KiB a level.

### Program that shows it

The open-methods shape at depth 128, in Newspeak3: each level a method
left open whose body holds the next nested class.

```
class A0 = () (
  m = ( class A1 = () (
    m = ( class A2 = () (
      …
```

Task 17.6's stack probe writes it for every depth and measures the
smallest stack each depth parses on.

### Where

- `crates/ns-syntax/src/parser/declaration.rs`: `parse_statement` and
  `member_holding_error`, the method's statement and the speculative
  member parse each level passes through, beside the class declaration's
  frames.
- `docs/design/frontend.md`, "Recovery", rule 7: the figures and the
  method.
- `crates/ns-syntax/tests/recovery.rs`:
  `every_depth_128_shape_recovers_on_a_one_mebibyte_stack`, the editor's
  bound, which a test of `parse`'s would mirror.
