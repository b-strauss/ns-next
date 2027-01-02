---
title: "`CLAUDE.md` is too long to be read as rules"
kind: documentation
areas: [tooling]
priority: P2
status: open
opened: 2026-12-24
origin: "Asked by the user on 2026-12-24, on the branch feature/standing-frames, while a rule on growth was given its place; the user sent it here, to be done after that branch"
related: [458]
---

### What to do

`CLAUDE.md` has 1,659 lines and 123 KB (measured 2026-12-24). Every session and
every subagent loads it whole, whatever the task. About half of it describes the
crates, tools and directories, `crates/ns-runtime` alone in about 25 KB; the
invariants take about 28 KB, the gates about 23 KB, the conventions about 6 KB.

Rebuild it in three parts:

1. `CLAUDE.md` keeps what holds always: one or two sentences a crate, each
   invariant as a short rule with its pointer into the book, a short table of
   which gate runs when, the conventions and the way of working. The aim is
   about 15 to 20 KB.
2. A `CLAUDE.md` in a crate, `crates/ns-runtime/` first, holds that crate's
   details and invariants. Claude Code loads it when files there are read.
3. What only describes a mechanism goes to its design document, where it does
   not stand there already.

No rule may be lost: each invariant is there because its breach was a real
defect. A table, paragraph by paragraph, says where each rule stands afterwards,
and a review holds the new files to it.

What points at the file is brought along: `docs/design/README.md` ("Gates"),
the skills under `.claude/skills/`, comments in `crates/ns-runtime/src/` and
`crates/ns-assembler/tests/`, and `xtask/src/`, which checks the file's links to
issues and its pointers to rules and would have to read the new files too.

A subagent that never reads a file in a crate does not load that crate's
`CLAUDE.md`; whether a reviewer's brief must name it is to be checked, not
assumed.

### Where

`CLAUDE.md`; `docs/design/`; `.claude/skills/`; `xtask/src/issues.rs`,
`xtask/src/spec.rs`.

### Why

The rules that apply to a task are a small part of what is loaded, and a single
rule is easily missed among the descriptions. The length also takes room in the
context of every session and every subagent.
