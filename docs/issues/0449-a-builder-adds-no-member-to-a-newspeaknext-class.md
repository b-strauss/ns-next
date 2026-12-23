---
title: "A builder adds no member to a NewspeakNext class"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-12-23
origin: "Found on 2026-12-23 while issue 448 was written, on the branch feature/standing-frames; there since NewspeakNext's syntax (pull request #29, 2026-12-21); the user sent it here"
related: [448]
---

### What happens

`addFromSource:` refuses every member written in NewspeakNext, the only
dialect a NewspeakNext class can take one in:

- a method is refused with `addFromSource: of A's methods takes one method
  declaration`, whether the class has members already or none, and with an
  access modifier or without;
- a method written in Newspeak3 passes that check and is refused once it
  is spliced into the module: "`^` is not NewspeakNext syntax".

The cause is `read_member_text` (`interpreter/edit.rs`), which reads a
member alone in a scratch module to find its kind and name. The scratch
module is always Newspeak3, `class Scratch = () (`, whatever the edited
module's dialect is. Lazy slots and nested classes are read by the same
function; only methods were run.

A second place has the same cause and was read, not run:
`apply_member_edit` opens a class side a class does not have yet with
` : (` and `)`, where NewspeakNext takes braces
(`r[syntax.next.class-body]`).

### What should happen

A member is read in the dialect of the module it is added to, and what the
edit writes itself is in that dialect, so that a NewspeakNext class takes
members as a Newspeak3 class does. A member of the other dialect is refused
with a message that says so; whether it is converted instead is issue 448's
question.

### Program that shows it

It prints the refusal; a class whose source holds both methods is expected.

```
class Program = Object new () (
  public main: platform args: arguments = (
    | builder |
    builder:: platform mirrors ClassDeclarationBuilder
        fromSource: 'NewspeakNext class A extends Object {} { method a { return 1 } }'.
    builder install.
    [
      builder instanceSide methods addFromSource: 'method b { return 2 }'.
      builder install.
      platform transcript show: builder source.
    ] on: Error do: [:error | platform transcript show: error messageText].
  )
)
```

### Where

- `crates/ns-runtime/src/interpreter/edit.rs`, `SCRATCH_PREFIX`,
  `read_member_text`, `apply_member_edit`
- two goldens under `goldens/library/mirror-builder/` replace a
  NewspeakNext class's header, which works; none adds a member to one
