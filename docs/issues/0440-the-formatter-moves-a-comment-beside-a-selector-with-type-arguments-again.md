---
title: "The formatter moves a comment beside a selector with type arguments again on a second pass"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-12-21
origin: "Found by the final review of `feature/newspeaknext-syntax`, 2026-12-21; older than the branch, filed at the user's word"
---

### What happens

The formatter is not idempotent for a comment that stands between a
keyword's selector and its type arguments. `self <-: foo(* c *)[Integer]: 1.`
formats as `self <-: (* c *) foo[Integer]: 1.`, and that formats again
as `self (* c *) <-: foo[Integer]: 1.`: each pass attaches the comment
to the node before the one the last pass printed it beside. The
attachment of a comment among a send's type arguments
(`crates/ns-syntax/src/attach.rs`) is older than the branch and
untouched by it; NewspeakNext's `extends` header reads type arguments
the same way and inherits it.

### What should happen

A formatted text formats as itself (`docs/design/formatting.md`), the
comment kept beside the token it was written beside.

### Program that shows it

Run `ns-next-analyzer fmt` twice over this file; the second run changes
it again.

```newspeak
class A = () (
  m = (
    self <-: foo(* c *)[Integer]: 1.
  )
)
```

### Where

- `crates/ns-syntax/src/attach.rs`, the type arguments' comments
- `crates/ns-syntax/src/printer/`
- [frontend.md](../design/frontend.md), "Comments";
  [formatting.md](../design/formatting.md)
