---
name: generating-test-inputs
description: Use when ns-next work produces many test inputs — fuzzing, generated or random texts, exhaustive enumerations, differential runs, property tests, near misses, a corpus written by a program — when a change to the JIT, the debugger, the collector or the compiler is about to go to review — or when a diff, a plan or a subagent's report is about to commit more than a handful of generated files, or a test reads its inputs from a checked-in directory a generator wrote.
---

# Generating test inputs in ns-next

## Overview

Inputs a program can write are written when the test runs, never
committed. A fuzzing or differential run generates its texts into
`target/` (or a temporary directory) at the start of the run, from a seed
the run prints and an environment variable repeats, and compares them
there; the repository holds the generator, never its output. Thousands of
generated files in the tree bloat every clone and its history for good,
drown a diff, and test nothing a regeneration would not (decided with the
user 2026-12-11, after the formal model's lexer batch had committed 27,440
generated texts for the plugin and they were removed from the history).

## The rule

- **Generate at run time.** The test, or the gate step that runs it,
  calls the generator and writes into `target/<area>/`. A fresh seed each
  run, printed in the log; a variable (`NS_NEXT_<AREA>_SEED`) repeats a
  failing one.
- **A test in another language reads the generated directory.** Pass the
  path in (a system property, an environment variable) and declare it as
  the task's input, so that a build tool never calls the run up to date.
  The test without the path compares only the real sources and the
  hand-written fixtures.
- **Run the heavy comparison where it can find something.** A generated
  run belongs to the gate whose paths can change its outcome -- the
  group's trigger and the CI workflow's `paths` -- not to the commit gate
  of every commit (`CLAUDE.md`, "The gates").
- **What may be committed:** hand-written fixtures, each a case someone
  chose -- a near tie, a regression, a refusal -- kept small and with an
  index saying what each is; and the generator. A found failure becomes
  one hand-written fixture, not a dump of the run.
- **Never** commit a generator's output to save a test from needing the
  generator's toolchain. Run the comparison in the gate that has the
  toolchain instead.

## Generated Newspeak programs

`ns-runtime` runs programs made from a seed by the interpreter and in
machine code, under both lowerings, debugged and not, and compares them
(`docs/design/README.md`, "Generated programs"). The suite holds a few
fixed seeds; the many run by hand and every night.

- **Whoever changes the JIT, the debugger, the collector or the compiler
  runs fresh programs before the review:**
  `cargo xtask gates generated`, 3,000 from a fresh seed, half in the
  debug build and half without debug assertions, within a quarter of an
  hour on the development machine, its builds included. The report names
  the seed and the number.
- **A large change to the JIT, the debugger or the collector also runs
  once with a higher number**, on the CI by hand
  (`gh workflow run stress.yml --ref <branch> -f os=all -f run=generated
  -f programs=10000`) or locally (`NS_NEXT_GENERATED_PROGRAMS=20000`): a
  defect that hits one program in a thousand is seldom seen by the run
  above.
- **A construct or a path no program reaches is added to the generator in
  the same change**: one row of `CONSTRUCTS`
  (`crates/ns-runtime/tests/support/generated_programs.rs`) with its
  weight, or one command of the debugger's in
  `crates/ns-runtime/tests/generated_programs.rs`. The table a run prints
  says how often each construct ran; one that never ran fails the run.
- **The generator has to be able to reach a defect's shape, not to find
  the defect in every run** (decided with the user 2026-12-31): some run
  finds it in time. No weight, seed or run length is tuned so that a
  known defect put back shows each time.
- **Each failure becomes one small test of its own**, written by hand for
  the cause; the seed is never pinned in its place, since the next change
  to the generator makes another program of it. The run prints the
  command that repeats a failure alone, made smaller.

## Catching it

- Before a commit, `git diff --cached --stat`: more than a few dozen new
  files under one directory, or files named by an index
  (`000.ns`, `random/123-deleted.ns`), is a generator's output. Stop and
  move it to run time.
- A plan or a brief that says "write the set into the repository",
  "check in the generated texts" or "regenerate and diff the committed
  set" is changed before it is dispatched, and a subagent's brief says
  so in one line.
- A reviewer flags a checked-in generated set as Important.
- Already committed on an unpushed branch: delete it in a commit and,
  with the user's word, rewrite the branch's history so that no commit
  carries it (`git filter-branch --index-filter 'git rm -r --cached
  --ignore-unmatch <path>' -- master..<branch>`, then expire the reflog
  and `git gc --prune=now`). On a pushed or merged branch, ask the user.
