---
title: "The emitter and the metadata take untyped words and program counters"
kind: code-quality
areas: [jit]
priority: P3
status: open
opened: 2026-12-08
origin: "Road step 9's stage 5 (branch feature/numbers-unboxed), with the user on 2026-12-08: whether Rust's type system could have prevented the stage's defects"
related: [46, 417, 427, 462]
---

### What to do

Give the optimizing tier's emitter and its metadata newtypes that only a
sound source can make, so that two classes of defect the stage met become
compile errors instead of findings of a replay or a stress mode:

- **A restart point.** An exit's program counter is a `RestartPoint`
  that only the builder's step bookkeeping (`Block::step_starts`,
  `end_is_step`) makes, the start of a step not yet executed -- never a
  plain program counter, which can name an instruction already done.
- **Tagged and raw words.** What the emitter stores into a frame word is
  a `TaggedWord`, made only by the tagging idioms (`tag_float`,
  `box_float`, a load of a tagged word); what it stores into a raw slot
  is a `RawFloat`, made only from a float register. The metadata's
  locations take the same distinction.

Widened with the user on 2026-12-08:

- **Proof tokens.** What crosses a frame node does so only with a token
  that the one predicate deciding it returns: `represent::keeps` answers
  a `KeptAcrossFrame` whose constructor is private to it, and the
  builder, the allocator and the metadata take a value across a frame
  node only with one, so a forgotten check is a compile error rather
  than a stress mode's finding. The same for every fact a later pass
  relies on and one pass decides.
- **The pipeline's stages as types.** `Graph<Built>`,
  `Graph<Represented>`, `Graph<Allocated>`: a pass takes the stage it is
  written for and answers the next, so no pass runs on a graph a later
  step has already changed, and the verifier's leniency per stage is
  the type's, not a flag's. Two of the stage's findings were of this
  kind: the verifier's stages lenient where a fold had left `kept`
  stale, and a fold after the repair that left a tagged word across a
  frame node.

The verifiers and the replay stay: they check what the graph decides at
run time, which no Rust type can. These types only fix, at the boundary
the Rust code itself writes, which kind of word goes where.

### Where

`crates/ns-runtime/src/jit/optimizing/emit.rs`, `metadata.rs`,
`represent.rs` (the conversions' exits); `jit/macro_assembler.rs`
(`store_frame_register`, `store_float`); `jit/materialize.rs`.

### Why

Two of the stage's defects were exactly these. Task 3's review found a
conversion whose exit restarted at the program counter of an instruction
already lowered before it, so an exit would have run a send or an
increment twice, silently; and Task 5 had to rule out a `Float64` bound
by a `Copy` being written raw into its frame word, which only the
metadata's replay finds. Both are distinctions the Rust code knows when
it is written; the repository already makes such distinctions types
(`ActivationReference` and `FrameReference`, the `'gc` brand, `Register`
and `FloatRegister`, `FloatInput::Tagged` and `FloatInput::Raw`).
