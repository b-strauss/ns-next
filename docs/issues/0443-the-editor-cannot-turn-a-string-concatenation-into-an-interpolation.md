---
title: "The editor cannot turn a string concatenation into an interpolation"
kind: enhancement
areas: [analyzer, plugin]
priority: P3
status: open
opened: 2026-12-21
origin: "The user's wish on 2026-12-21, during the final review of the branch `feature/newspeaknext-syntax`, to be built later on a branch of its own."
---

### Motivation

A NewspeakNext module writes a string built from parts as an
interpolation, `"x = \(a + 1)!"`, which means the sends
`'x = ' , (a + 1) asString , '!'` (`r[semantics.interpolation]`). Code
written before the interpolation existed, and every module converted
from Newspeak3, holds the concatenations instead. Nothing in the editor
rewrites them; each one is retyped by hand.

### Proposal

An editor action in a NewspeakNext module, offered on a chain of `,`
sends whose receiver is a string literal, that rewrites the chain as one
interpolated string: each literal part's characters re-spelled for the
interpolated string's quotes and escapes, each other operand placed in
`\( … )`.

The rewrite keeps the meaning only where every non-literal operand is
sent `asString` already, or answers a String whose `asString` is itself:
`'a' , 3` is refused by `,` today, while `"a\(3)"` answers `'a3'`. So the
action is offered where the parts are `e asString` sends, string
literals or other interpolations, and otherwise not, or only with a
warning that the meaning changes for an operand that is no String. The
`asString` send keeps its kind: `self asString` becomes `\(self)`, which
the compiler sends as a self send, as `e asString` would be.

The action is the language server's, a code action of the module's
dialect as the hints' fixes are (`hints/`), and the plugin shows it as
an intention, so that both editors share the one implementation.

### Prior art

IntelliJ's Kotlin plugin offers "Convert concatenation to template" on a
`+` chain of strings, and its JavaScript support "Replace with template
string"; both rewrite the literals' escapes for the template's quotes.

### Where

- `crates/ns-analyzer/src/hints/`, the code actions and their edits
  written in the module's dialect (`docs/design/editor-support.md`,
  "Hints");
- the plugin's intentions, which take the server's code actions;
- `crates/ns-syntax/src/convert.rs`'s `as_string`, the reverse rewrite the
  converter makes going to Newspeak3.
