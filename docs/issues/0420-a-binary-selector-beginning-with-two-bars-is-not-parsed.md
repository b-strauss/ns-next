---
title: "A binary selector beginning with `||` and longer than it is not parsed"
kind: spec-deviation
areas: [syntax]
priority: P2
status: open
opened: 2026-12-10
origin: "Decisions round of the formal model's first batch, 2026-12-10, branch feature/lean-grammar"
related: [417]
---

### What the specification says

Bracha's §4.2 has `specialCharacter` include `|` and reads a binary
selector greedily, `binSel → (specialCharacter | "-") specialCharacter*`
(`docs/references/newspeak-spec.md`, §4.2;
`prior-art/newspeak/NewspeakGrammar.ns:66` for `specialCharacter` and
`:88` for `binSel`), so `|||`, `||>` and `||=` are each one binary
selector. The user decided on 2026-12-10 that this book reads them so
too (`r[syntax.gap.double-bar-selector]`, `r[lex.binary-selector]`):

- a binary selector that begins with `||` and goes on is one selector,
  wherever the grammar expects a binary selector -- a binary method
  pattern, a binary send, a cascade's binary message and every other
  place the grammar takes one;
- the lexer stays as it is: it reads the token `||` and the special
  characters after it as tokens of their own;
- the parser joins the adjacent tokens there, those with no whitespace
  and no comment between them -- the tokens' joined bit, as decision 2
  of `formal-model.md` reads a negative number;
- where the grammar expects simultaneous slots, `||` stays the
  delimiter.

### What ns-next does

`ns-syntax`'s parser takes `||` alone as a binary selector, and refuses
one longer than it:

- `public ||| other = ( … )` is refused, "expected a method, nested
  class, or lazy slot declaration";
- `self ||> 1` is refused, ``expected `)` …, found DoubleBar``.

### Program that shows it

```newspeak
class Bars = Object new () (
  public ||| other = (
    ^other.
  )

  public main: platform args: arguments = (
    platform transcript
        show: (self ||> 1) printString;
        newLine.
  )
)
```

### Where

`crates/ns-syntax/src/parser/expression.rs` (`at_binary_operator`) and
`crates/ns-syntax/src/parser/declaration.rs`
(`at_binary_selector_pattern`), which take `DoubleBar` as a selector
but not the tokens joined after it. The second batch of the formal
model takes it up with the grammar over the model's tokens and its
joined bit, and holds the parser to it by the grammar's differential
test ([issue
417](0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md);
`docs/design/formal-model.md`). `docs/design/frontend.md`, "Lexer",
describes the reading.
