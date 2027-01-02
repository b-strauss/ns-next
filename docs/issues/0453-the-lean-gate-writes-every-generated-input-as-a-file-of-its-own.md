---
title: "The lean gate writes every generated input as a file of its own"
kind: performance
areas: [tooling]
priority: P3
status: open
opened: 2026-12-25
origin: "The user's question where the `lean` gate loses its time, 2026-12-25, during the work on `feature/standing-frames`; the user's decision to file it rather than build it there"
related: [441]
---

### What is slow or unexplained

The step `generated inputs` of `cargo xtask gates lean` is most of the
group's time. It writes about 1.5 million files, one an input: 742,665
lexical texts and 766,493 programs. Every reader opens each again: the
dumps, the model's differential runners, the placement test and the
plugin's comparison. The gate runs `generate-lexical` once a dialect, one
process after the other, and then `generate-syntax` once, each writing its
inputs one after another, though the dialects' texts, the random and the
exhaustive inputs and each frame's sequences do not depend on one another.

### Measurement

Seconds, one run each. The CI's is run 51610051177 of 2026-12-24, on 4
threads; the development machine's, on 24, of 2026-12-19 and, with no
Cargo build of the workspace inside Gradle any more, of 2026-12-25.

| Phase | CI | 2026-12-19 | 2026-12-25 |
|---|---|---|---|
| Texts written | 23.2 | 81 | 77.6 |
| Texts compared with the model | 39.5 | 46 | 46.4 |
| Programs written | 51.8 | 101 | 106.7 |
| Programs compared with the model | 112.9 | 80 | 80.6 |
| Placements compared | 41.5 | -- | 30.4 |
| The plugin's comparison | 533.2 | 71 | 40.3 |

The whole step took 802.6 seconds in the CI, of the group's 17 minutes 16
seconds, and 382.5 on 2026-12-25, of the group's 7 minutes 5. Of the
plugin's comparison in the CI, 5 minutes 23 seconds were a Cargo build of
the workspace inside Gradle, which the gate no longer makes. How the
writing's time divides between computing the inputs and the file system is
not measured; that the development machine writes more slowly than the
runner is a hint, no more, that the file system's share is large on
Windows.

### Proposal or hypotheses

- **Packed inputs:** one file of many inputs, each with its name and its
  length, in place of a file an input, read by the dumps and the runners
  as they read a file today.
- **Independent parts at the same time:** the generators' runs there are,
  the two dialects' texts and the programs, beside one another in place of
  one after another; and the random and the exhaustive inputs and each
  frame's sequences as runs of their own among them, as many at a time as
  the machine has threads.

Together they would save 2 to 3 minutes of the group on the development
machine: an estimate, not a measurement. The first step is to separate
the writing's time from the generation's, which decides how much of it
packing can save.

A failure must still name one input, which can be read and run alone: the
runner's line gives the input's name in its pack, and a way to write that
one input into a file of its own belongs to the change. The count of the
inputs written, which the gate holds to the count asked, must survive the
packing, and a pack is read in time linear in its size.

### Where

- `formal-model/Differential/GenerateLexical.lean`,
  `formal-model/Differential/GenerateSyntax.lean`, the generators
- `crates/ns-analyzer/src/commands/dump_tokens.rs`,
  `crates/ns-analyzer/src/commands/dump_syntax.rs`, the dumps, which take
  file names
- `formal-model/Differential/Lexer.lean`,
  `formal-model/Differential/Syntax.lean`, the runners, which read each
  file the dump names
- `crates/ns-syntax/src/parser/repair/tests.rs`,
  `on_generated_programs_the_placements_are_parses_members`
- `editors/jetbrains/src/test/kotlin/io/github/bstrauss/newspeak/lexer/LexerComparisonTest.kt`
- `xtask/src/generated_texts.rs`, `xtask/src/generated_programs.rs`,
  `xtask/src/lexer_differential.rs`, `xtask/src/syntax_differential.rs`
- [formal-model.md](../design/formal-model.md), "The differential run"
