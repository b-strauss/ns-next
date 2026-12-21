---
title: "A where clause is a type language of its own"
kind: design-question
areas: [syntax, tooling]
priority: P3
status: open
opened: 2026-12-19
origin: "Discussion with the user on 2026-12-19 on the branch `feature/newspeaknext-syntax`, while NewspeakNext's syntax (issue 421) was built: filed at the user's word, for the checker of the optional types (issue 428)"
related: [421, 428]
---

### The question

A where clause (`r[syntax.where-clause]`, `r[syntax.next.where-clause]`)
says how a checker infers a method's type variable at a call site:

```
method firstOf: collection <Collection> -> <E>
    where { E satisfies Object :: returnType of (at: message of (arg 1)) } {
  return collection at: 1
}
```

`arg 1` is the type of the first argument, `at: message of (…)` the
signature of that type's method `at:`, `returnType of (…)` its return
type. The clause comes from Strongtalk's inference clauses by way of
Bracha's canonical grammar (`NewspeakGrammar.ns`, `TypedNS3Grammar`;
`prior-art/newspeak/formal-semantics/front-end-semantics.tex`, the
inference clause's PEG). It is a small language of its own, with words
that hold only there -- `where`, `arg`, `of`, `message`, `receiverType`,
`returnType` -- and grammar cases of its own, a setter keyword ending a
bound among them (`where { E <: B:: arg 1 }`; `formal-model.md`, "A
setter keyword ends a where clause's bound without a split").

The question is whether NewspeakNext keeps it, or replaces it by two
general mechanisms:

- type parameters inferred at a call site by unification, which take
  the role of `arg 1`:
  `method firstOf: collection <Collection[E]> -> <E> { … }`;
- operators on types, which take the role of the inference expressions:
  `method firstOf: collection <T> -> <ReturnType[T[#at:]]> { … }`, the
  selector a symbol, `#at:` and `#at:put:` with their colons.

No checker exists yet, so nothing reads a where clause today: it is
parsed, kept in the tree and changes nothing a program does.

### Options

- **Keep the where clause**, as Newspeak3 has it. It states the
  dependency in the signature, and a checker checks each method alone,
  never inferring from a body -- Strongtalk's reason, a checker fast and
  predictable.
- **Type parameters and type operators**, as TypeScript has them:
  `function firstOf<T>(c: T): ReturnType<T["at"]>`, the type parameter
  inferred by unification, `T["at"]` the type of the member `at`,
  `ReturnType<…>` its return type. Type expressions stay one grammar
  everywhere, and the where clause's words and special cases leave
  NewspeakNext; Newspeak3 keeps its where clause, which the converter
  (issue 421) then refuses or rewrites.
- **Type parameters alone**, for the common case, the where clause kept
  for what unification cannot say.

### What decides it

- What the checker of the optional types (issue 428) needs to state and
  prove, and whether a type operator can say everything an inference
  expression says: a member's return type, an argument's type, a
  receiver's type, a type argument of a generic.
- The principles of `docs/design/README.md`; NewspeakNext keeps the same
  semantics as Newspeak3 (issue 421, "What decides it"), and a where
  clause has no run-time meaning, so the choice is one of the surface
  and the checker.
- The prior art: Strongtalk's inference clauses, TypeScript's indexed
  access and conditional types, the type parameters of Java, Kotlin and
  Swift.

### Where

- `docs/spec/language/grammar.md`: `r[syntax.where-clause]`,
  `r[syntax.next.where-clause]`.
- `formal-model/FormalModel/Grammar/`: the where clause's productions,
  their labels and the setter-keyword cases.
- `crates/ns-syntax/src/parser/types.rs`: the canonical type grammar.
