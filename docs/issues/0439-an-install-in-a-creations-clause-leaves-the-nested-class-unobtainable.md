---
title: "An install that migrates the enclosing object inside a creation's clause leaves the nested class unobtainable"
kind: bug
areas: [interpreter, library]
priority: P2
status: open
opened: 2026-12-21
origin: "Found by the final review of `feature/newspeaknext-syntax`, 2026-12-21; older than the branch, filed at the user's word"
related: [405]
---

### What happens

A nested class's superclass clause commits an install that edits its
enclosing class so that the enclosing object's layout changes -- here a
slot added to `Holder`. The install migrates the enclosing object and
forwards the old one to its replacement while the creation of `Mixed`
is in progress. Both clauses run, and then the creation fails with
"cyclic class definition: evaluating the inheritance clauses of class
Mixed requires class Mixed itself". Every later `holder Mixed` fails the
same way without running a clause: the nested class can never be
obtained again from that enclosing object. `master` (`09208d89`)
behaves the same.

The cause, as far as the review traced it: the marker that says a
creation is in progress lives in the nested class's hidden cache slot
of the enclosing object. The migration copies it into the replacement,
and where the slot's index moves, `end_creation`'s check that the slot
is still the one the creation began at fails, so the marker is never
reset (`crates/ns-runtime/src/interpreter/nested.rs`, `end_creation` and
`after_clause`). An edit that keeps the slot count, so that the cache
slot stays where it was, behaves correctly:
`goldens/language/class/nesting/a_forward_between_clauses_pushes_the_next_on_the_replacement.ns`
pins that case.

### What should happen

The creation completes on the replacement, or fails with the clause's
own error, and leaves the nested class obtainable: a later access runs
its clauses again or answers the class made, as it does when the cache
slot does not move.

### Program that shows it

Prints the "cyclic class definition" message twice (run with
`NS_NEXT_NO_JIT=1`; the JIT changes nothing).

```newspeak
class InstallInClause = (
  | edit ::= nil. |
) (
  class Holder = (
    | public a ::= 1. |
  ) (
    public class Root = () ( public kind = ( ^#base ) )
    public class Trait = () ( public trait = ( ^#trait ) )
    public class Mixed = Base <: Trait.
    public Base = ( outer InstallInClause edit install. ^Root )
  )
  public main: platform args: arguments = (
    | transcript = platform transcript.
      ClassMirror = platform mirrors ClassMirror.
      holder = Holder new. |
    edit:: (ClassMirror reflecting: Holder) mixin declaration asBuilder.
    edit header source:
        'class Holder = ( | public a ::= 1. public b ::= 2. | )'.
    transcript
        show: ([holder Mixed printString]
            on: Error do: [:error | error messageText]);
        newLine.
    transcript
        show: ([holder Mixed printString]
            on: Error do: [:error | error messageText]);
        newLine.
  )
)
```

### Where

- `crates/ns-runtime/src/interpreter/nested.rs`, `end_creation`,
  `after_clause`
- `crates/ns-runtime/src/interpreter/install.rs`, the migration
- [liveness-and-reflection.md](../design/liveness-and-reflection.md),
  "The complete install", "Its limits"; issue 405 names the neighbouring
  case, an install that changes the declaration being created
