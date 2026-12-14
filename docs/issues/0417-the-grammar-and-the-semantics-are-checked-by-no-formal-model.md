---
title: "The semantics, the printer and the runtime's algorithms are checked by no formal model"
kind: enhancement
areas: [syntax, tooling]
priority: P2
status: open
opened: 2026-12-08
origin: "With the user on 2026-12-08, during road step 9's stage 5 (branch feature/numbers-unboxed): whether Lean could prove what the repository today checks by tests, oracles and stress modes; the user chose to take it up next, beginning with the grammar"
related: [4, 75, 277, 416, 420, 421]
---

### Motivation

What ns-next guarantees beyond its grammar is checked by examples: the
goldens under both lowerings, the corpus, the formatting gate, the
verifiers, the replay and the stress modes. They show that the programs
the repository has behave; they say nothing of the programs it does not
have (`solving-at-the-cause`). The grammar is modelled and proved in
Lean and `ns-syntax` held to it (below), but the specification book
states the semantics in prose, so they cannot be checked mechanically,
and an ambiguity in them, or a gap against Bracha's specification, is
found only when a program meets it; neither the printer's round trip
nor any algorithm of the runtime is proved.

A model in Lean 4 can be proved, and run. The direction decided with the
user is verification-guided development: an algorithm or a rule is
modelled and proved in Lean, the Rust code follows the model's structure,
the proof's invariants become the Rust code's checks, and differential
tests between the executable model and Rust bind the two -- the proof does
not cover the transcription, the tests find its errors. No Rust is
translated to Lean, and no crate depends on Lean.

### Proposal

In layers, each on the one before, beginning with the grammar:

1. **The grammar itself.** The lexical structure and the grammar of
   `docs/spec/language/` as an inductive relation in Lean, close to the
   book's EBNF, and on it the proofs: the grammar is unambiguous -- two
   syntax trees deriving one token sequence are equal, shown through a
   deterministic parser proved complete -- with the places that need it
   named (a cascade against a keyword send, the precedence of unary,
   binary and keyword messages, `<-:` and `::=` against slot declarations,
   type annotations in `< >` against the binary operators, a negative
   literal against the binary `-`); the lexical structure splits every
   text one way (maximal munch, `:` against `::`, radix numbers against
   identifiers, comments and metadata comments); every production is
   reachable and productive. Every gap or ambiguity the mechanisation
   finds in the book or in the specification is decided and recorded --
   in the book, and in its appendix of differences from Bracha's
   Newspeak -- with the canonical implementation's executable grammar
   (`prior-art/newspeak/NewspeakGrammar.ns`) as a third witness beside
   the PDF and the book. The layer closed
   [issue 4](0004-grammar-peg-stands-in-text-blocks-no-test.md), whose
   cause was the same -- the book's PEG stood in `text` blocks nothing
   held to the parser -- and answers the question
   [specification.md](../design/specification.md)'s "Open" leaves for
   later, whether a mechanized model checks the specification.
2. **A reference parser** in Lean, proved sound and complete for the
   grammar, and differential tests of `ns-syntax`'s `parse` against it
   through a canonical syntax tree dump: on the corpus, the goldens, the
   core library and the benchmarks, and on programs Lean generates from
   random syntax trees -- among them chains as long as
   [issue 277](0277-valid-method-whose-body-is-one-long-chain.md)'s.
   `parse_for_editor`'s recovery is outside the model; on valid input it
   is held to answer what `parse` answers. Later the printer's round
   trip: `parse (print tree) = tree` for every tree, which
   `ns-next-analyzer fmt` relies on.
3. **The static semantics**: name resolution through the lexical nesting
   (§5), `outer` and `self`, access control, mixin clauses and slot
   declarations, as a relation over the syntax tree, checking whole
   programs -- every name resolved, no access refused -- with the
   resolver tested against it.
4. **The dynamic semantics**: an executable reference interpreter taken
   from the specification, run on the goldens as a third oracle beside
   the interpreter and the reference lowering, as WebAssembly's
   mechanisations are run beside its prose specification.
5. **Algorithms of the runtime**, modelled and proved where the argument
   is the hard part: the incremental fixed point of the represent pass
   (`liveness::FixedPoint::after`, today held by a debug comparison with a
   fresh one), the SSA repair and `keeps` (a register no block reaches is
   unchanged across a send), the leftover analysis and the inlined
   lifetimes, splitting at a fast path's merge before it is built
   ([issue 75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md)),
   the tagging and the `SmallInteger` operations' bit formulas
   (`bv_decide`), the eight-byte encoding's round trip, and the supertype
   display's jump pointers.
6. **Later**: a checker of Newspeak's optional types proved sound against
   layer 4 -- a program it accepts gets no `doesNotUnderstand:` -- and
   properties of single programs through a program logic.

What does not fit: the moving collector and `ns-memory`'s `unsafe`
(separation logic has no mature Lean framework), machine code and the
stubs (an instruction set model), IEEE doubles bit for bit (Lean has no
complete formalisation), concurrency.

Each lemma names the book's rule it proves in a `-- spec:` line, as a
test's `// spec:` line does. The project lives in `formal-model/`, built
and checked by `cargo xtask gates lean` in a CI job of its own
(`.github/workflows/lean.yml`); the cargo suites need no Lean toolchain.
The first layer's design questions -- among them that the Lean grammar is
the book's one source, its blocks generated from it -- are decided in
[formal-model.md](../design/formal-model.md), with the user on
2026-12-08 and 2026-12-09.

The first layer and the reference parser of item 2 are built, in two
batches on the branch `feature/lean-grammar`. The first, the lexer
(2026-12-10; formal-model.md, "The lexical model", "The differential
run"):

- the project with Lean's core, Batteries and Plausible pinned, its
  executables `check-axioms`, `lex-file`, `lexer-differential` and
  `generate-lexical`, the gate and its CI job;
- the book's lexical structure as a declarative segmentation, proved
  deterministic (`Segments.unique`), and a lexer `lex`, proved to
  compute its one solution (`lex_sound`, `lex_complete`,
  `segmentation_exists_unique`), on Lean's standard axioms only;
- every lexer diagnostic of `ns-syntax` naming its rule, and
  `dump-tokens` writing the tokens' bytes and the refusals;
- the comparison of `ns-syntax`'s lexer with the model, through a
  projection proved to hide no token, over every source, 150 fixtures
  of the refusals and near ties, and generated texts -- random
  sequences of atoms proved to read back as themselves, their near
  misses, and every text of up to four characters over a reduced
  alphabet -- and of the plugin's lexer over a fixed set of them; it
  found four departures of the Rust and Kotlin lexers from the book:
  three fixed in the lexers, among them a symbol's keyword ending only
  in `lex.keyword`'s colon (`#at:=`), which the user kept as a
  difference from Bracha's `kws`; and `#||`, a symbol in both lexers
  that the book refused, decided with the user for Bracha's `binSel`,
  `||` a binary selector wherever the grammar expects one, so that the
  book now reads `#||` as a symbol (2026-12-10).

The second, the grammar (2026-12-14; formal-model.md, "The grammar as
a declarative relation", "The reference parser's theorems", "The
differential run", "The book"):

- the grammar over the model's tokens as a declarative relation,
  `Derives`, with its side conditions on the derived tree and a valid
  module, `Valid`, the PEG points stated as premises of the
  alternatives they decide; the book's PEG as data with labeled
  failures, `grammarTable`, proved admissible, and its interpreter, the
  reference parser `parse`;
- the reference parser proved sound and strongly complete for the
  relation (`parse_sound`, `parse_complete`), the grammar unambiguous
  (`valid_unique`), the labels changing no derivation
  (`labels_change_no_derivation`), its refusals sound
  (`parse_refusal_sound`), and the lexer composed with it
  (`parseText_spec`) -- item 1's unambiguity through a deterministic
  parser proved complete, and item 2's reference parser;
- the abstract syntax of a derivation tree (`abstractOf`), layout
  changing nothing it says (`abstractOf_layout_free`) and every valid
  tree having one (`abstractOf_of_valid`), and `ns-next-analyzer
  dump-syntax`, `ns-syntax`'s AST as the same abstract syntax in JSON,
  which the model reads back byte for byte;
- in `ns-syntax`: type annotations by the canonical type grammar, the
  class header's two readings, pattern literals kept structured, the
  closing `>` and the `||` split where the grammar expects them, a
  binary selector beginning with `||`, the dialect the language id
  selects, and every parser diagnostic naming the rule of the book that
  refuses its text;
- the grammar's differential run, `ns-syntax`'s parser held to the
  reference parser -- the abstract syntax on acceptance, the rule on
  refusal -- and `parse_for_editor` to its two properties, over every
  source, fixtures of every refusal, the ordered choices and the
  dialects, the long inputs, among them a chain of 100,000 messages,
  and generated programs: random derivations of the grammar proved to
  read back as themselves (`parseText_print`), as long as issue 277's
  chains among them, their near misses, and every sequence of up to
  three tokens over a reduced alphabet; it found the departures of
  `ns-syntax` from the book's grammar, fixed in the parser, and one
  language question, decided with the user: a superclass clause's
  message carries no `<-:` (formal-model.md, decision 42);
- the book's grammar blocks printed from the relation's constructors
  and the PEG's table by `generate-grammar`, each premise as a
  predicate proved to read the same declaratively and as the PEG
  (formal-model.md, decision 43), and checked current by the gate,
  which closed issue 4.

The model is 13,044 constants, 6,489 of them theorems, on Lean's
standard axioms only (2026-12-14). Of items 1 and 2, not built: the
proof that every production is reachable and productive, and the
printer's round trip. NewspeakNext's own productions are
[issue 421](0421-newspeaknext-has-no-syntax-of-its-own.md)'s.

### Prior art

- AWS Cedar: its authorization and validation modelled and proved in
  Lean, the production implementation in Rust, the two bound by
  differential random testing ("How We Built Cedar: A Verification-Guided
  Approach", 2024).
- WebAssembly: a prose specification mechanised in Isabelle and Coq
  (WasmCert), the mechanisation finding gaps in the prose.
- CompCert: a verified compiler, its register allocation validated per
  compile by a verified checker rather than verified itself.
- Flückiger et al., "Correctness of Speculative Optimizations with Dynamic
  Deoptimization" (POPL 2018), and Barrière et al., "Formally Verified
  Speculation and Deoptimization in a JIT Compiler" (POPL 2021): the
  optimizing tier's speculation and exits as a proved model.
- Bracha's pluggable types and Strongtalk's optional type system, for
  layer 6.
- CakeML: a verified parser answering a parse tree, a verified
  translation to the abstract syntax, and soundness and completeness
  against a declarative grammar -- the first layer's theorem.

### Where

- [docs/spec/language/grammar.md](../spec/language/grammar.md),
  [lexical-structure.md](../spec/language/lexical-structure.md),
  [semantics.md](../spec/language/semantics.md)
- `crates/ns-syntax` (`parse`, the lexer, the printer),
  `crates/ns-analyzer` (`parse`, the dump), `crates/ns-runtime`'s resolver
- `prior-art/newspeak/NewspeakGrammar.ns`
- `formal-model/`, [formal-model.md](../design/formal-model.md)
