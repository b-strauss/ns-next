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

- `lake build`, which builds the library `FormalModel` and checks every
  proof;
- `lake exe check-axioms`, which fails naming every theorem of the
  namespace `FormalModel` that depends on an axiom other than
  `propext`, `Classical.choice` and `Quot.sound` -- a `sorry` or a
  `native_decide` among them.

## The layout

- `FormalModel.lean`, the library's root, imports every module of the
  model.
- `CheckAxioms.lean`, the trust check.

## References to the book

A theorem or definition that states a rule of the specification names
it in a line `-- spec: <rule>` directly above its declaration, as a Rust
test does; `cargo xtask spec` refuses a rule the book does not declare
and a line above no `theorem`, `def`, `inductive`, `structure`,
`abbrev` or `example`, and the book lists the declaration beside the
rule's tests.

## Raising the toolchain

An upgrade is a commit of its own: `lean-toolchain` set to the new
release, both `rev`s in `lakefile.toml` to the tags Batteries and
Plausible made for it, `lake update`, and the gate run again.
