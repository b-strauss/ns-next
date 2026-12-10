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
  `sorry`, which Lean reports only as a warning;
- `lake exe check-axioms`, which fails naming every theorem a module of
  the model declares, whatever its namespace and `private` ones
  included, that depends on an axiom other than `propext`,
  `Classical.choice` and `Quot.sound` -- a `sorry` the build let through
  or a `native_decide` among them.

## The layout

- `FormalModel.lean`, the library's root, imports every module of the
  model.
- `FormalModel/Lexical/`, the lexical structure: the characters and the
  tokens, the declarative segmentation (`Segmentation.lean`), its
  determinism (`Determinism.lean`) and its examples (`Examples.lean`),
  and the lexer `lex` (`Lexer.lean`), proved to compute the one
  segmentation (`LexerProofs.lean`).
- `CheckAxioms.lean`, the trust check.
- `LexFile.lean`, `lake exe lex-file <path>`: the lexer compiled, which
  prints the pieces of a file one a line -- `token <kind> <start>
  <stop> joined|alone`, `whitespace <start> <stop>`, `comment <start>
  <stop> metadata|plain` -- or `refused <rule> <position>`, every offset
  a UTF-8 byte offset.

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
