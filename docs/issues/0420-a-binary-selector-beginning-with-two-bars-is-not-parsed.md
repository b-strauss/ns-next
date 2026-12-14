---
title: "A binary selector beginning with `||` and longer than it is not parsed"
kind: spec-deviation
areas: [syntax]
priority: P2
status: closed
opened: 2026-12-10
closed: 2026-12-11
resolution: "Closed by the branch feature/lean-grammar: wherever the grammar expects a binary selector, the parser reads `||` and every token of special characters alone touching it as one selector, `|||`, `||>` and `||=` among them, and a slot section's `||` stays its delimiter (`r[syntax.double-bar-selector]`)"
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
too (the gap `syntax.gap.double-bar-selector`, now
`r[syntax.double-bar-selector]`, and `r[lex.binary-selector]`):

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
        show: (self ||| 1) printString;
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

### Resolution

`ns-syntax`'s parser joins the tokens where the grammar expects a binary
selector. `Parser::binary_selector_end` (`parser/mod.rs`) answers the
index past the selector at the cursor: for a `||`, past every token
after it that touches the one before it -- no whitespace and no comment
between them -- and is spelled with special characters alone, `=`, `<`,
`>`, `|`, `||` or a binary selector that does not begin with `-`; for
any other token, past that token. `Parser::take_binary_selector`
consumes those tokens and answers the selector's spelling, the source
they cover together, and its one span. The binary message and the
cascade's (`at_binary_operator`, `parse_binary_operator_and_argument`
in `parser/expression.rs`), the superclass clause's message and the
binary message pattern (`parse_trailing_sends`,
`at_binary_selector_pattern`, `parse_message_pattern` in
`parser/declaration.rs`) and a where clause's message form
(`parse_message_inference` in `parser/types.rs`) read the selector so.
The lexer, the JetBrains plugin's lexer and the printer are unchanged:
the printer writes the selector's text, so `a ||| b` and
`public ||| other = (` print as one selector and read back the same.
The comment attachment counts a joined selector as the one token the
printer writes: the parser records each joined selector's span in
`attach::Exclusions::joined_selectors` for the clean path, the walk's
prepass and the reference attachment collect them from the tree, and
`Tokens::kept` keeps each run as one binary selector, so that a comment
before or after one stays where it stands and a reprint is a fixed
point (`format_rules.rs`, `a_comment_before_a_joined_selector_stays_before_it`
and its neighbours; `attach.rs`,
`a_joined_selector_is_one_token_to_every_path`).

The book's gap `syntax.gap.double-bar-selector` became the rule
`r[syntax.double-bar-selector]`, with the productions
`doubleBarSelector → "||" (~ specialToken)*` and `specialToken`, which
`binaryOperator` names; `r[syntax.binary-operator]` and
`r[lex.binary-selector]` point at it, and the appendix of differences
lost its gap entry. The parser tests `double_bar_selector_tests`
(`parser/declaration.rs`) pin the joined selector in a binary send, a
keyword message's argument, a cascade, a binary pattern on both sides,
a superclass clause and a where clause; the selector apart where a
whitespace or a comment stands, `a || > b` refused; `||-1` as `||` and
`-1`; simultaneous slots beside a joined selector; a code body that
begins with `|||` refused; and `#|||` a symbol. The format test
`a_double_bar_selector_prints_as_one_selector` holds the printer to a
fixed point, and the golden
`goldens/language/syntax/double_bar_selector.ns` runs methods named
`|||`, `||>` and `||=`, a cascade of them, a slot initialized by one and
a `doesNotUnderstand:` answering `#||<=` and `#||||`. Branch
`feature/lean-grammar`; `docs/design/frontend.md`, "Lexer", describes
the reading.

### Rationale

The user decided on 2026-12-10 that the book reads a selector beginning
with `||` as Bracha's greedy `binSel` does
(`prior-art/newspeak/NewspeakGrammar.ns:88`), with the lexer unchanged
and the grammar joining the adjacent tokens, as `formal-model.md`'s
decision 2 reads a negative number. The parser only reads the adjacent
tokens and builds the selector from their spans, rather than joining
them in the token vector as `Parser::split_current` splits one: a join
in place would have to be logged for `Parser::restore`, and every
speculative parse that reads a `||` both ways -- `looks_like_method`
before a class body's member, a slot section's closing `||` -- would
have to undo it, while a read changes nothing a restore must undo. A
`-` ends the selector because Bracha's `binSel` takes `-` only as its
first character, so `||-1` is `||` and the number `-1`, as before.
Where the grammar expects simultaneous slots, `||` is read as the
lexer left it, as Bracha's `simSlotDecls → vbar , vbar , slotDefs ,
vbar , vbar` reads two bars, so a code body that begins with `|||`
stays refused, as Bracha's grammar refuses it.
