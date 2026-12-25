---
title: "The differential runs do not hold the runner's file count to the names handed in"
kind: missing-test
areas: [tooling]
priority: P2
status: open
opened: 2026-12-21
origin: "Found by the final review of `feature/newspeaknext-syntax`, 2026-12-21; older than the branch, filed at the user's word"
related: [453]
---

### What to do

`lexer_differential::compare` and `syntax_differential::compare`
(`xtask/src/lexer_differential.rs`, `xtask/src/syntax_differential.rs`)
hand a list of names to `ns-next-analyzer dump-tokens` or `dump-syntax`,
concatenate the chunks' output into the dump and run the model's runner
over it, and pass when the runner exits successfully. Nothing checks
that the dump holds one document for every name handed in, nor that the
runner compared as many files as that: a chunk that printed fewer
documents, or a runner that stopped reading early, would pass with
files never compared. Each step should hold the number of documents in
the dump, and the number the runner reports compared, to the number of
names it handed in, and fail naming the difference.

### Where

- `xtask/src/lexer_differential.rs`, `compare`, `dump_in_parallel`,
  `run_model`
- `xtask/src/syntax_differential.rs`, `compare`
- `formal-model/Differential/Lexer.lean`,
  `formal-model/Differential/Syntax.lean`, what each prints at its end
- [formal-model.md](../design/formal-model.md), "The differential run"

### Why

A differential run's guarantee is that every source was compared; a
gate step that can pass on fewer files than it was given holds less than
it says, silently.
