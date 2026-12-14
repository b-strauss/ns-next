---
title: "The grammar and the semantics are checked by no formal model"
kind: enhancement
areas: [syntax, tooling]
priority: P2
status: closed
opened: 2026-12-08
closed: 2026-12-14
resolution: "Closed by the branch feature/lean-grammar: the grammar layer is built -- the book's lexical structure and grammar modelled in Lean 4, a lexer and a reference parser proved to compute exactly them, `ns-syntax` held to them by differential runs, and the book's grammar blocks generated from the model; what it leaves open is issues 423 to 428"
origin: "With the user on 2026-12-08, during road step 9's stage 5 (branch feature/numbers-unboxed): whether Lean could prove what the repository today checks by tests, oracles and stress modes; the user chose to take it up next, beginning with the grammar"
related: [4, 75, 277, 416, 420, 421, 423, 424, 425, 426, 427, 428]
---

### Motivation

What ns-next guarantees is checked by examples: the goldens under both
lowerings, the corpus, the lexer comparison with the plugin, the
formatting gate, the verifiers, the replay and the stress modes. They
show that the programs the repository has behave; they say nothing of
the programs it does not have (`solving-at-the-cause`). The specification
book states the grammar in EBNF and the semantics in prose, so neither
can be checked mechanically, and an ambiguity in either, or a gap against
Bracha's specification, is found only when a program meets it.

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

The grammar's layer was built in two batches on the branch
`feature/lean-grammar`, item 1 but for the proof that every production
is reachable and productive, and item 2 but for the printer's round
trip. The first, the lexer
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
  alphabet -- and of the plugin's lexer over every one of them; it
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

### Resolution

The grammar's layer is built in `formal-model/`, a Lean 4 project of
Lean's core, Batteries and Plausible no crate depends on, on the branch
`feature/lean-grammar` in two batches, the lexer (2026-12-10) and the
grammar (2026-12-14) ([formal-model.md](../design/formal-model.md)).

- **The lexical model** (`FormalModel/Lexical/`): the book's lexical
  rules as a declarative segmentation, `Segments`, proved deterministic
  (`Segments.unique`), and the lexer `lex`, proved to compute its one
  solution (`lex_sound`, `lex_complete`, `segmentation_exists_unique`);
  `projectToRust`, the model's pieces projected onto `ns-syntax`'s
  tokens, proved to hide no token; `lexReading`'s pieces before a
  refusal proved a chain of lexemes (`lexReading_refused`); and the
  lexical chapter's productions as data, each proved equal to the
  segmentation's relation for its rule (`ProductionsEquivalence.lean`).
- **The grammar model** (`FormalModel/Grammar/`): the grammar over
  tokens with an adjacency bit as a declarative relation, `Derives`,
  every point where the PEG's order, a predicate or a greedy part
  decides a premise of its alternative, its side conditions on the
  derived tree and a valid module, `Valid`; the book's PEG with labeled
  failures as data, `grammarTable`, proved admissible, and its
  interpreter, the reference parser `parse`, proved sound and strongly
  complete for the relation (`parse_sound`, `parse_complete`); from
  them the grammar unambiguous (`valid_unique`), the labels changing no
  derivation (`labels_change_no_derivation`) and every refusal sound
  (`parse_refusal_sound`); the lexer composed with the grammar
  (`parseText_spec`); a derivation tree's abstract syntax, `abstractOf`,
  layout changing nothing it says (`abstractOf_layout_free`) and every
  valid tree having one (`abstractOf_of_valid`); and each premise's
  predicate as the book writes it, proved to read the same
  declaratively and as the PEG (`PremisePredicate`, `Lookaheads.lean`);
  every literal's value computed from its text, a float's bits proved
  the nearest binary64 number, a tie to the even significand and the
  infinity from 2^1024 - 2^970 (`nearestBinary64_isNearest`,
  `NearestBinary64.lean`), which the dump writes from the runtime's own
  reader of number literals, read by halves in time near a
  multiplication's.
  13,669 constants, 6,824 of them theorems, every one on `propext`,
  `Classical.choice` and `Quot.sound` only, which `lake exe
  check-axioms` holds; a clean `lake build` takes about 134 seconds on
  the development machine.
- **`ns-syntax` held to it** by the gate `cargo xtask gates lean` and
  its CI job (`.github/workflows/lean.yml`): every lexer and parser
  diagnostic names its rule (`Diagnostic::rule`); `dump-tokens` and
  `dump-syntax`, whose JSON the model reads back byte for byte; the
  lexer's differential run over every source and the lexical fixtures,
  1,135 files, and the grammar's, the abstract syntax on acceptance and
  the rule on refusal and `parse_for_editor` held to its two
  properties, over every source and the syntax fixtures, 1,075 files,
  1,023 accepted and 52 refused; the long inputs, among them a chain of
  100,000 messages and every nesting at 128 and 129 levels, refused
  after 60 seconds; and at every run 621,881 generated texts --
  random sequences of atoms proved to read back as themselves
  (`lex_print_arranged`), their near misses and every text of up to
  four characters over 27 characters -- and 415,280 comparisons of
  generated programs -- random derivations proved to parse back as
  exactly their trees (`parseText_print`), their near misses and every
  sequence of up to three tokens over 39 in five frames -- each
  compared with `ns-syntax`, and both by the plugin's lexer. No
  disagreement remained (2026-12-14). The comparisons found the
  departures of both lexers and of the parser from the book, each fixed
  with a test, and the language questions below.
- **The book**: every grammar block of `docs/spec/language/grammar.md`
  is printed by `lake exe generate-grammar` from the relation's
  constructors and the PEG's table, 33 regions, and every production
  block of `lexical-structure.md` from the model's productions, 11
  regions, and the gate fails naming each that differs; `→` reads
  declaratively and `←` as a PEG throughout the book, and the appendix
  of differences records the declarative grammar. That closed
  [issue 4](0004-grammar-peg-stands-in-text-blocks-no-test.md).

What it leaves open, each an issue of its own:
[issue
423](0423-not-every-grammar-production-is-proved-reachable-and-productive.md),
every production reachable and productive;
[issue
424](0424-the-printers-round-trip-is-proved-by-no-formal-model.md),
the printer's round trip;
[issue
425](0425-the-static-semantics-are-checked-by-no-formal-model.md),
the static semantics;
[issue
426](0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md),
the dynamic semantics as a reference interpreter;
[issue
427](0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md),
the runtime's algorithms;
[issue
428](0428-no-checker-of-the-optional-types-is-proved-sound.md),
a checker of the optional types proved sound; and NewspeakNext's own
syntax,
[issue
421](0421-newspeaknext-has-no-syntax-of-its-own.md).

### Rationale

- **The direction** (with the user on 2026-12-08): verification-guided
  development, as AWS Cedar's -- the model proved, the Rust code held to
  it by differential tests, no Rust translated to Lean and no crate
  depending on Lean -- beginning with the grammar, since every later
  layer reads the syntax tree it defines.
- **The design** (with the user on 2026-12-08 and 2026-12-09,
  formal-model.md, decisions 1 to 24): a declarative grammar with its
  side conditions and the book's PEG proved to agree with it, CakeML's
  theorem, since a PEG is deterministic by construction and a proof of
  its determinism alone says nothing of whether it reads what is meant;
  the Lean grammar the book's one source, its blocks generated from it
  rather than a second text held to it by a test; every theorem on
  Lean's standard axioms only, no `native_decide`; the differential
  tests compiled Lean programs, apart from the theorems; mdBook kept,
  Verso not used. The proposal's "close to the book's EBNF" became a
  relation stating each PEG point as a premise, since only so is the
  PEG's order a rule the grammar states.
- **The questions building it raised**, each decided with the user: the
  lexer's on 2026-12-10 (`#||` a symbol, as Bracha's `binSel`; `#at:=`
  read by `lex.keyword`, a difference from his `kws`); the class
  header's two readings, the canonical type grammar, the token splits,
  the dialects and the labeled failures on 2026-12-11 to 2026-12-13
  (decisions 25 to 41); and on 2026-12-14 decision 42 -- a superclass
  clause's or mixin application's message carries no `<-:`, as the
  specification's message clause has none, where Bracha's canonical
  grammar accepts it and his compilers drop it -- and decision 43 --
  throughout the book `→` reads declaratively and `←` as a PEG, every
  lookahead predicate given a declarative reading proved to agree with
  the PEG, so that the normative grammar stands without the PEG; and
  from the final review, decision 44 -- an empty class side reads as
  absent in the abstract syntax -- and decision 45 -- the lexical
  productions are data proved equal to the segmentation, so that the
  lexical chapter's blocks are printed from what is proved; a float
  literal rounds once to the nearest binary64 number, a tie to even,
  as IEEE 754's default rounding.
- **Where it departs from the proposal**: the reachability and
  productivity of every production was not proved, since neither the
  parser's theorems nor the unambiguity rests on it; and the printer's
  round trip, which the proposal left for later, was not built. Both
  are issues of their own, as is every later layer, so that each can be
  taken up and closed alone.
- **The closure** (with the user on 2026-12-14): the issue closes with
  its first layer under the title it was filed with, which names the
  whole aim, rather than a title narrowed to the grammar; what it leaves
  open is filed as issues 423 to 428, one a part, the two proofs of the
  grammar layer and the four later layers; and the work after it goes in
  the order NewspeakNext's own syntax (issue 421), splitting at a fast
  path's merge (issue 75), hot swap's batch B (issue 1), then the formal
  model's later layers.
