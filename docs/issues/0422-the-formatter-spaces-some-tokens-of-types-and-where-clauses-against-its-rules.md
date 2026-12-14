---
title: "The formatter spaces some tokens of types and where clauses against its rules"
kind: bug
areas: [syntax]
priority: P2
status: open
opened: 2026-12-13
origin: "Task 11 of the Lean grammar batch (feature/lean-grammar), formatting the abstract syntax's fixture, 2026-12-13; filed at the user's word"
---

### What happens

`ns-next-analyzer fmt` writes some tokens of a type or a `where` clause
together that rule 20 of `docs/design/formatting.md` spaces, and spaces
one that it writes together:

- an inference expression's unary message after a number touches it:
  `arg 1 of (arg 2)` becomes `arg 1of (arg 2)`;
- a negative number after a unary word loses its space: `arg -3` becomes
  `arg-3`;
- a block type's opening brace gets a space after the `<`: `<{A.B}>`
  becomes `< { A.B }>`;
- a parenthesized type touches the type it is applied to:
  `<(A ; B / C) JS Array[String]>` becomes `<(A;B / C)JS Array[String]>`.

The printed text parses to the same abstract syntax (`dump-syntax`
answers the same line for it), so no program changes; the layout is
wrong, not the meaning.

### What should happen

Rule 20: no space inside the angle brackets, the tokens of a type spaced
as an expression's are -- a space between an operand and its unary
message, around a binary operator, and between two types written one
after the other. So `arg 1 of (arg 2)`, `arg -3`, `<{ A.B }>` and
`<(A; B / C) JS Array[String]>` (the `;`'s spacing as rule 25 gives
it).

### Program that shows it

```newspeak
class Probe = () (
  pick: value <Object> where { E <: Bound :: arg 1 of (arg 2), F <: Object :: arg -3 } = (
    ^value.
  )

  run: first <{A.B}> with: second <(A ; B / C) JS Array[String]> = (
    ^first.
  )
)
```

`ns-next-analyzer fmt` on it writes `arg 1of (arg 2)`, `arg-3`,
`< { A.B }>` and `<(A;B / C)JS Array[String]>`. The abstract syntax's
fixture `crates/ns-analyzer/tests/fixtures/syntax/every_node_kind.ns`
holds the formatted forms as the formatter writes them today.

### Where

`crates/ns-syntax/src/printer/types.rs`: `where_clause` and the writer's
spacing between a type's tokens, decided from the tokens alone;
`docs/design/formatting.md`, rules 20 and 25.
