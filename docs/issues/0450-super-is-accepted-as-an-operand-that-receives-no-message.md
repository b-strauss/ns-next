---
title: "`super` is accepted as an operand that receives no message"
kind: spec-deviation
areas: [syntax]
priority: P2
status: open
opened: 2026-12-24
origin: "Found while task 11 of the standing optimized frames was built, on the branch feature/standing-frames, and checked on 2026-12-24; older than the branch; the user sent it here on 2026-12-24"
---

### What the specification says

§5.10: "A super send consists of the reserved word **super**, followed by a
message clause (5.4.2) *m*." §4.1 reserves the word, and no other section
gives `super` a value. So it stands only as the receiver of a super send, and
an expression in which it receives no message denotes nothing.

Bracha's compiler holds to that. His grammar reads `super` as a name, but the
compiler refuses every `super` that is not a send's receiver:
`NewspeakCompilation.ns`, `variableNode:`, `'"super" is not a valid
expression'`.

The user decided on 2026-09-27 that a bare `super` is refused by the parser
and never reaches the runtime (`docs/design/frontend.md`, "The six reserved
words").

### What ns-next does

The parser asks only whether a message's first tokens follow `super`
(`r[syntax.super]`, the predicate `messageBegins`), not whether that message
goes to `super`. After an operator or in a keyword message's argument, the
precedence of the messages can give it to a larger expression, and `super` is
left as an operand of its own:

| Source | Read as | Outcome |
|---|---|---|
| `1 + super hash` | `1 + (super hash)` | right |
| `1 max: super hash` | `1 max: (super hash)` | right |
| `1 + super foo: 2` | `(1 + super) foo: 2` | fails when it runs |
| `1 + super + 1` | `(1 + super) + 1` | fails when it runs |
| `1 + super == 1` | `(1 + super) == 1` | fails when it runs |
| `1 max: super foo: 2` | `1 max: super foo: 2`, one message `max:foo:` | fails when it runs |

The four that fail are accepted without a diagnostic and raise `internal:
unresolved identifier `super`` when they are evaluated: the resolver records
no binding for a `super` alone and reports nothing. No program gets a wrong
result, but the error comes late, only on the path that runs, and names an
internal state instead of the rule that was broken.

The groupings themselves are right by the precedence of §5. The book adopts
them as valid programs, though: `r[syntax.super]` says that `a + super + 1` is
`(a + super) + 1`, and the formal model derives the same (decision 40 of
`docs/design/formal-model.md`).

What is right: the parser refuses a `super` that ends up without a message of
its own, under `syntax.super`, at the word. That could be a condition on the
tree already derived, as the refusal of reserved words is, so that it steers no
reading. `(super foo: 2)` in parentheses stays what a program writes to send
a keyword message to `super` there.

### Program that shows it

```
class BareSuper = Object new () (
  public main: platform args: arguments = (
    ^1 + super foo: 2
  )
)
```

### Where

- `crates/ns-syntax/src/parser/expression.rs`, the arm `"super"` of the
  primary, which asks `at_message`; the messages after it are read by its
  callers, by precedence.
- `crates/ns-runtime/src/resolver/mod.rs`, `resolve_identifier`, which returns
  without a binding for `super`.
- `docs/spec/language/grammar.md`, `r[syntax.super]`, whose last example of the
  first paragraph changes.
- `formal-model/`: the condition beside the others in
  `FormalModel/Grammar/Conditions.lean`, the reference parser and its theorems,
  the generated programs; the grammar's differential run compares the refusal
  by rule. `docs/design/formal-model.md`, decision 40 and "The reference
  parser".
- `docs/design/frontend.md`, "The six reserved words";
  `docs/design/dispatch.md`, which calls a bare `super` a syntax error.
- Tests: `crates/ns-syntax/tests/parser_refusals.rs`, beside
  `super_takes_a_message_by_its_first_tokens`, for both dialects.
