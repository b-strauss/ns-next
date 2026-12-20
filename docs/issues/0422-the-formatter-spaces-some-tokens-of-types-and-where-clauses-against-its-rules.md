---
title: "The formatter spaces some tokens of types and where clauses against its rules"
kind: bug
areas: [syntax]
priority: P2
status: closed
opened: 2026-12-13
closed: 2026-12-20
resolution: "Fixed on the branch feature/newspeaknext-syntax: `spaced` in `printer/types.rs` spaces a type's tokens by rule 20 in both dialects -- a tuple type as a tuple, `;` as in a cascade, a space between an operand and the word or number after it -- the where clause's braces alone keeping their inner spaces"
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

### Resolution

The spacing between a type's tokens is decided in one place,
`spaced` in `crates/ns-syntax/src/printer/types.rs`, from the role
each token plays, and both dialects reach it. The fix changed it
there:

- A tuple type's brackets, Newspeak3's `{ }` and NewspeakNext's `[ ]`,
  now take the role of a block type's brackets, which have no space
  inside. Before, they took the role of braces, and the arms meant for
  a `where` clause's `{ … }` spaced them and the `<` before them as
  well. A `.` is now followed by a space. So `<{A.B}>` prints as
  `<{A. B}>`, `<{}>` stays `<{}>`, and NewspeakNext's `<[A.B]>` prints
  as `<[A. B]>`, in an annotation, a return type and a `where`
  clause's bound alike. The `where` clause's own braces keep their
  inner spaces, `where { … }`.
- A `;` is followed by a space and has none before it (rule 25).
- An operand followed by a word or a number is spaced from it. The
  operand ends in a name, a number, `)` or `]`. This spaces two types
  written one after the other, `(A; B / C) JS Array[String]`, and an
  inference expression's numbers, `arg 1 of (arg 2)` and `arg -3`.

`docs/design/formatting.md`, rule 20, now names the tuple type and
these spaces. Its clause pointing at this issue after rule 26 was
removed.

Tests in `crates/ns-syntax/tests/format_rules.rs` pin each shape in
each dialect:

- `rule_20_an_inference_spaces_its_numbers_in_newspeak3` and
  `…_in_newspeaknext`;
- `rule_20_a_tuple_type_is_spaced_as_a_tuple_in_newspeak3` and
  `…_in_newspeaknext`;
- `rule_20_a_parenthesized_type_is_spaced_from_its_terms_in_newspeak3`
  and `…_in_newspeaknext`.

`crates/ns-syntax/tests/types.rs`'s
`every_type_form_prints_back_as_itself` now holds `<{A. B}>`.

These files were reformatted, and each golden's outcome is unchanged:

- the fixture `crates/ns-analyzer/tests/fixtures/syntax/every_node_kind.ns`,
  whose abstract syntax, and so its recorded `dump-syntax` line, is
  unchanged;
- the goldens `dialect_newspeak_next.ns`, `newspeaknext_types.ns`,
  `a_type_is_a_term_or_terms_combined.ns` and `block_and_tuple_types.ns`.

### Rationale

Rule 20 says the tokens of a type are spaced as an expression's are.
The fix therefore takes each spacing from the expression it mirrors:

- a tuple type from a tuple expression, `{a. b}` (rule 17);
- the `;` from a cascade (rule 25);
- two terms, and a number and a word, from an operand and its unary
  message.

This issue's "What should happen" gave `<{ A.B }>` for the tuple type,
and called it a block type. That text was copied from the faulty
output, and it contradicts the rule the same paragraph states. It also
contradicts the layout of block types, which have no inner spaces
(`<[:A | B]>`). The controller ruled for rule 20's reading,
`<{A. B}>`, on 2026-12-20, and the expected text for that shape is
corrected to it here.

Reading a NewspeakNext tuple type's brackets as block type brackets
keeps both dialects' layout alike (rule 26) with one role table.
Special-casing the tuple type would have meant a second table in the
printer.

The fix stays in `spaced` because the issue's cause is there. The
writer already decides every space from the tokens alone, and the
wrong arms were the ones that confused a tuple's braces with a `where`
clause's.
