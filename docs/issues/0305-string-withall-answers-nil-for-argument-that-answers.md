---
title: "`String withAll:` answers nil for an argument that answers `isKindOfArray` or `isKindOfString` true without being one"
kind: bug
wrong-output: true
areas: [library]
priority: P1
status: open
opened: 2026-10-10
origin: "Found by the collections and strings sub-project's review, 2026-10-10."
related: [306]
---

### What happens

The class side (`Kernel.ns`, `String class>>withAll:`) asks the leaf, and when
the leaf declines it gathers the argument into an Array -- unless the argument
claims to be an Array or a String, in which case it answers nil, the answer
meant for a subclass of `String` as receiver. A program's class that answers
`isKindOfArray` (or `isKindOfString`) true and `do:` its code points gets nil at
exit status 0 instead of a String.

Checked 2026-12-06: still so, and the method's doc comment states it as its
contract (`Kernel.ns`, `String class>>withAll:`: "@answers … nil for an argument
that answers `isKindOfArray` or `isKindOfString` true without being an Array or
a String"). The leaf (`crates/ns-runtime/src/builtins/text.rs`,
`from_code_points`) declines for a receiver that is not `String` itself and for
an argument that is neither a String's code points nor an Array's elements -- an
instance of a program's subclass of `String` among them, which answers
`isKindOfString` true and holds no code points ([issue
306](0306-instance-of-program-subclass-of-string-passes-string.md)), so `String
withAll:` of such an instance answers nil too.

### What should happen

A String. Telling the two declines apart -- a subject that is not `String`
itself from an argument the leaf does not read -- would close it.

### Where

`Kernel.ns`, `String class>>withAll:`;
[core-library.md](../design/core-library.md), "What exists".
