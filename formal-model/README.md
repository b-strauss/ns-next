# The formal model

ns-next's grammar modelled and proved in Lean 4. The design, its
decisions and their reasons are in
[`docs/design/formal-model.md`](../docs/design/formal-model.md).

## Building and checking

The toolchain is pinned by `lean-toolchain`, the dependencies --
Batteries and Plausible, at the tags made for that toolchain -- by
`lake-manifest.json`. `elan` installs the toolchain on the first run.
From the repository's root, `cargo xtask gates lean` runs, in this
directory:

- `lake build`, which elaborates the library `FormalModel`, the kernel
  checking every declaration, and with `warningAsError` refuses a
  `sorry`, which Lean reports only as a warning; each module's peak
  private memory, its mapped `.olean`s left out, is measured as it
  builds, every figure printed, and a module over 3 GB fails the gate
  (`xtask/src/lean_memory.rs`);
- `lake exe check-axioms`, which fails naming every constant a module of
  the model declares -- theorems, definitions and instances alike,
  whatever its namespace and `private` ones included -- that depends on
  an axiom other than `propext`, `Classical.choice` and `Quot.sound` (a
  `sorry` the build let through or a `native_decide` among them), every
  one whose compiled code an `implemented_by` or an `extern` replaces,
  but the `ctorIdx` Lean generates for an inductive type, and every file
  under `FormalModel/` that `FormalModel.lean` does not import;
- the book's grammar and lexical blocks, every region of
  `docs/spec/language/grammar.md` and of
  `docs/spec/language/lexical-structure.md` between
  `<!-- generated: <rule> -->` and `<!-- end generated -->` compared
  with what `lake exe generate-grammar` prints, each that differs
  named; `cargo xtask grammar-blocks` writes them
  (`xtask/src/grammar_blocks.rs`);
- `lex-file` over six long texts, then the differential run over
  them, then a chain of 100,000 messages in a module of each dialect,
  every kind the nesting limit counts at 128 and 129 levels deep,
  NewspeakNext's braces and brackets among them, and a NewspeakNext
  interpolation 10,000 deep through the grammar's
  differential run, each run refused after 60 seconds
  (`xtask/src/long_inputs.rs`);
- the differential run, `ns-next-analyzer dump-tokens` over every source
  compared by `lexer-differential`, from the repository's root
  (`xtask/src/lexer_differential.rs`);
- the grammar's differential run, `ns-next-analyzer dump-syntax` over
  every source and the syntax fixtures compared by
  `syntax-differential`, then every line of that dump and the
  analyzer's recorded line of a module with every node kind read back
  by `syntax-round-trip` (`xtask/src/syntax_differential.rs`);
- the generated texts, written by `generate-lexical` -- random ones from
  a seed fresh at every run, which the log prints and the variable
  `NS_NEXT_LEXICAL_SEED` repeats, and every text of up to four
  characters -- compared the same way (`xtask/src/generated_texts.rs`);
- the generated programs, written by `generate-syntax` -- random
  derivations of the grammar from a seed fresh at every run, which the
  log prints and the variable `NS_NEXT_SYNTAX_SEED` repeats, each walked
  over the table of the dialect its header selects, their near misses,
  and every sequence of up to three tokens over the reduced token
  alphabet in seven frames, a code body read in both dialects and a
  class declaration's head, a class header and an instance side in a
  module of each dialect, each in its dialect's brackets --
  compared as the grammar's differential run compares the sources
  (`xtask/src/generated_programs.rs`);
- the plugin's `lexerComparisonTest`, once over the generated texts and
  the generated programs, which the variables
  `NS_NEXT_GENERATED_LEXER_TEXTS` and
  `NS_NEXT_GENERATED_SYNTAX_PROGRAMS` point at.

On the development machine the group takes about seven minutes where
the model is built, six of them the generated inputs, and
`lake build` about two minutes more from a clean library.
`cargo xtask gates lean-sources` leaves out the long inputs, the
generated texts and programs and the plugin's comparison over them, for a
change to nothing but sources outside this directory or the book's two
chapters.

## The layout

- `FormalModel.lean`, the library's root, imports every module of the
  model.
- `FormalModel/Dialect.lean`, the dialects and the one a language id
  selects, which both layers import.
- `FormalModel/ProveApart.lean`, `prove_apart`, which proves a goal in
  a metavariable context of its own and closes it by an auxiliary
  theorem, so that a large proof's steps are dropped once it is found;
  the grammar's examples and the generated-text steps use it.
- `FormalModel/Lexical/`, the lexical structure, every relation and
  function choosing among the productions taking the dialect: the
  character classes
  (`Characters.lean`); the positions in a text and their facts
  (`Positions.lean`); the tokens with their adjacency bit and the pieces
  of a text (`Token.lean`); the declarative segmentation
  (`Segmentation.lean`), its determinism (`Determinism.lean`) and its
  examples, the near ties and the refusals (`Examples.lean`); the lexer
  `lex` (`Lexer.lean`), proved to compute the one segmentation
  (`LexerProofs.lean`); the projection of the model's pieces onto
  `ns-syntax`'s tokens, proved to hide no token, and `lexReading`, `lex`
  with the pieces before a refusal kept (`Projection.lean`); the
  dialect a text decides before its first token, `dialectOfText`
  (`TextDialect.lean`); the
  lexical chapter's productions as data, `production`, with their
  meaning, `Matches` (`Productions.lean`), the facts about reading them
  (`ProductionsProofs.lean`), and each proved equal to the
  segmentation's relation for its rule (`ProductionsEquivalence.lean`);
  and the generated texts: a catalogue of atoms -- a token, whitespace or a
  comment, each spelled -- for each dialect, and what may follow each, `arrange`, which
  separates atoms that may not touch, the random sequences drawn with
  Plausible, their near misses, and the reduced alphabet the exhaustive
  texts are spelled in (`Generate.lean`), each atom read as itself
  before whatever may follow it (`GenerateSteps.lean`, the selectors
  and the punctuation `GenerateOperatorSteps.lean`, the numbers
  `GenerateNumberSteps.lean`, NewspeakNext's numbers
  `GenerateNextNumberSteps.lean`, each dialect's other own atoms and
  the whole catalogue `GenerateOwnSteps.lean`), and every
  arranged sequence read back as its pieces (`lex_print_arranged`,
  `GenerateProofs.lean`), and a NewspeakNext program's atoms with the
  interpolated strings' parts among them read back as their pieces
  where every interpolation closes (`lex_print_interpolated`,
  `GenerateInterpolations.lean`).
- `FormalModel/Grammar/`, the grammar, in the order the root imports it:
  - the alphabet, the lexer's tokens with their spellings, and the two
    token splits, each proved to cover the token it splits
    (`Alphabet.lean`); the rules a refusal names and the abstract syntax
    with its JSON (`Syntax.lean`);
  - the grammar as a declarative relation, `Derives`, one constructor
    an alternative, each PEG point a premise of the alternative it
    decides (`Derivation.lean`); the side conditions on a derived tree
    and a valid module, `Valid` (`Conditions.lean`); and the texts the
    book decides by its PEG points and its splits, each a named theorem
    (`Examples.lean`, from the splits on `SplitExamples.lean`,
    NewspeakNext's `NextExamples.lean`), proved by the
    search and the inversion of `ExampleTactics.lean`;
  - the book's PEG as data with labeled failures and its interpreter,
    `evaluate` (`Peg.lean`), memoized (`PegMemo.lean`); the book's
    table, `grammarTable` (`PegTable.lean`); its admissibility, a
    ranking the kernel checks, and the reference parser `parse` and
    `parseModule` (`Admissible.lean`); and the relation's examples run
    through the parser (`PegExamples.lean`);
  - the reference parser's theorems: the weight the interpreter carries
    (`Weight.lean`); a derivation reading its frontier (`Levels.lean`);
    the levels of readings agreeing above the input's weight
    (`Stability.lean`); every derivation bracket-balanced
    (`Brackets.lean`); the PEG's big-step meaning, proved deterministic
    (`Semantics.lean`), which the frame loop computes (`FrameLoop.lean`);
    its successes deriving (`Soundness.lean`); completeness reduced to
    obligations at the PEG's choice points (`Completeness.lean`),
    discharged over the shapes a token takes (`Shapes.lean`), the
    relation's first tokens and follows (`FirstFollow.lean`), where an
    expression fails, reads nothing or throws by its first token
    (`Starts.lean`), the lockstep clause (`Lockstep.lean`) and the check
    of every site (`SiteCheck.lean`), their literal tables recomputed
    (`Tables.lean`), and at the PEG points (`Points.lean`); each
    premise's predicate as the book writes it, proved to hold where the
    premise does both read as the grammar reads it (`Reads`) and
    evaluated as the PEG (`Lookaheads.lean`); completeness's hypotheses
    on the examples, imported by no proof
    (`CompletenessExamples.lean`); an expression without a labeled
    choice answering one level deeper (`Deeper.lean`); the class-side
    lemma (`ClassSide.lean`); the negative premises answered by one
    induction on the input's weight, giving `parse_sound` and
    `parse_complete` (`Exclusion.lean`); the grammar unambiguous
    (`valid_unique`), the labels changing no derivation
    (`labels_change_no_derivation`) and the refusals sound
    (`parse_refusal_sound`) (`Unambiguity.lean`); and the lexer
    composed with the grammar, `parseText` and `parseCodeBodyText`
    (`parseText_spec`, `Composition.lean`);
  - a derivation tree's abstract syntax, `abstractOf`, layout changing
    nothing it says (`Abstract.lean`), and every valid tree having one
    (`AbstractTotal.lean`);
  - a float literal's bits the binary64 number nearest its exact value,
    a tie to even and the range's ends as the book's rules say
    (`nearestBinary64_isNearest`, `NearestBinary64.lean`);
  - the generated programs: a depth-bounded walk over the PEG's table of
    the dialect a program's header selects, drawn with Plausible, its
    tokens spelled by the lexical catalogue's atoms, the check a draft
    must pass to be written (`ClaimedProgram`), the near misses, and the
    reduced token alphabet the exhaustive sequences are spelled in
    (`Generate.lean`), and every written program parsed back as exactly
    its tree (`parseText_print`, `GenerateProofs.lean`).
- `CheckAxioms.lean`, `lake exe check-axioms`: the trust check.
- `LexFile.lean`, `lake exe lex-file <path>`: the lexer compiled, which
  prints the pieces of a file one a line -- `token <kind> <start>
  <stop> joined|alone`, `whitespace <start> <stop>`, `comment <start>
  <stop> metadata|plain` -- or `refused <rule> <position>`, every offset
  a UTF-8 byte offset.
- `Differential/Lexer.lean`, `lake exe lexer-differential <dump.jsonl>`:
  the differential run, which compares `ns-next-analyzer dump-tokens`'
  documents with the compiled `lex` and fails on any disagreement.
- `Differential/GenerateLexical.lean`, `lake exe generate-lexical
  [--dialect <dialect>] --random <count> --seed <seed> --exhaustive
  <length> <out-dir>`: the random texts of the dialect and their near
  misses into `random/`, every text of each length up to `<length>`
  over the dialect's reduced alphabet into `exhaustive/<length>/`,
  each a `.ns` file of its exact bytes. The `lean` gate writes each
  dialect's into its directory of `target/formal-model/generated/` at
  every run and compares them with
  `ns-syntax` and with the plugin's lexer; none is committed.
- `Differential/SyntaxRoundTrip.lean`, `lake exe syntax-round-trip
  <dump.jsonl>`: decodes each line `ns-next-analyzer dump-syntax`
  prints with the model's strict `FromJson`, writes it again with
  `ToJson` and fails on any byte that differs.
- `Differential/Syntax.lean`, `lake exe syntax-differential
  <dump.jsonl>`: the grammar's differential run, which parses each file
  the dump names with `parseText`, or a code body with
  `parseCodeBodyText`, compares its abstract syntax or its refusal's
  rule with `ns-syntax`'s and the editor's recovery with decision 16,
  and fails on any disagreement.
- `Differential/GenerateSyntax.lean`, `lake exe generate-syntax
  --random <count> --seed <seed> --exhaustive <length> <out-dir>`: the
  random programs and their near misses into `random/`, every framed
  sequence of each length up to `<length>` into `exhaustive/`. The
  `lean` gate writes them into
  `target/formal-model/generated-programs/` at every run and compares
  them with `ns-syntax` and with the plugin's lexer; none is committed.
- `Differential/GenerateGrammar.lean`, `lake exe generate-grammar`: the
  book's grammar and lexical blocks -- for each rule of the lexical
  chapter with productions, its productions as `production` states
  them --, and for each rule of the grammar chapter with
  productions the grammar as the constructors of `Derives` state it --
  read off the relation by an elaborator when the module is built, each
  premise printed as its predicate of `Lookaheads.lean` -- and
  the PEG as `grammarTable` states it, a production the dialects state
  differently once for each. It imports Lean for the elaborator and links
  its library, so it runs through `lake exe`, which puts that library on
  its path.
- `fixtures/lexical/`, texts the differential run compares beside the
  repository's modules: the near ties the book decides, every lexical
  refusal and characters no module holds, byte for byte
  (`.gitattributes`), formatted by no one; its `README.md` says what
  each pins.
- `fixtures/syntax/`, texts the grammar's differential run compares,
  and the lexer's too, beside the repository's modules: a refusal under every rule a text
  can break, the headers and their dialects, the ordered choices, the
  split `>`, the `-` beside a number, and code bodies under
  `code-bodies/<dialect>/`; its `README.md` says what each pins.

## References to the book

A theorem or definition that states a rule of the specification names
it in a line `-- spec: <rule>` directly above its declaration, as a Rust
test does; `cargo xtask spec` refuses a rule the book does not declare
and a line above no `theorem`, `def`, `inductive`, `structure` or
`abbrev`, reads no such line inside a block comment, and the book lists
the declaration beside the rule's tests, counted apart from them. An
`example` states no rule: it never reaches the environment, so neither
the book nor the axiom check could see it.

## Raising the toolchain

An upgrade is a commit of its own: `lean-toolchain` set to the new
release, both `rev`s in `lakefile.toml` to the tags Batteries and
Plausible made for it, `lake update`, and the gate run again.
