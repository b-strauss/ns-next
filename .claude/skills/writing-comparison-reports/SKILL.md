---
name: writing-comparison-reports
description: Use when the user asks to compare ns-next with Gilad Bracha's work -- the design documents in prior-art/newspeak, Eurasia (prior-art/eurasia) or Eastasia (prior-art/eastasia) -- or asks where ns-next stands against them, what it could learn or adopt from them, or for the comparison reports to be made again.
---

# Writing the comparison reports

## Overview

Three reports compare ns-next with Bracha's three Rust-era sources, one
report each, every time in the same shape, so that two runs months apart
can be read side by side:

| Report | Compares ns-next with | Brief |
|---|---|---|
| `newspeak-docs` | the design documents in `prior-art/newspeak/` | [briefs/newspeak-docs.md](briefs/newspeak-docs.md) |
| `eurasia` | `prior-art/eurasia/`, the new reference VM | [briefs/eurasia.md](briefs/eurasia.md) |
| `eastasia` | `prior-art/eastasia/`, the high-performance native VM | [briefs/eastasia.md](briefs/eastasia.md) |

Each brief is the brief the first reports (2026-11-28) were written from,
with this skill's output rules added. Use it verbatim: the shape of the
result comes from it.

A report states clear verdicts. Where one system is better, it says which
and why; where ns-next is worse, it says so plainly; for each difference
it says what ns-next could adopt or should consider, and at what cost.
These reports are private working documents, never published, so their
verdicts are not softened for an audience.

## Steps

1. **Record what is compared.** For each report, the commit of the
   compared repository and of ns-next, and the time:

   ```bash
   git -C prior-art/<repository> rev-parse --short=7 HEAD
   git -C prior-art/<repository> log -1 --format=%cs HEAD
   git rev-parse --short=8 HEAD
   git rev-parse --abbrev-ref HEAD
   date +%Y-%m-%d-%H%M
   ```

   `<repository>` is `newspeak`, `eurasia` or `eastasia`; the Eastasia
   report also reads `newspeak`'s `EASTASIA_DESIGN_*.md`, so record
   `newspeak`'s commit for it too. A submodule not checked out is fetched
   by name: `git submodule update --init <repository>`. The checked-out
   commit is what is compared. When the user asks for the newest state,
   run `git -C prior-art/<repository> fetch` and `git -C
   prior-art/<repository> checkout --detach origin/HEAD` first, and tell
   the user that the superproject now shows the submodule as changed --
   never commit that pointer without their word.
2. **Name each report**
   `.temp/comparison-reports/<report>-<repository commit>-ns-next-<ns-next commit>-<YYYY-MM-DD-HHMM>.md`,
   for example
   `.temp/comparison-reports/eurasia-f2dd5c4-ns-next-80a82b06-2026-11-28-1043.md`.
   Create the directory if it is missing. Never write over an existing
   report, and never write to `.temp/comparison-*.md`, the first reports.
3. **Dispatch one subagent per report, all three at once**, each with its
   brief from `briefs/`, the placeholders filled: `{OUTPUT}` the path of
   step 2, `{REPOSITORY_COMMIT}` and `{NEWSPEAK_COMMIT}` the compared
   commits and their dates, `{NS_NEXT_COMMIT}` and `{NS_NEXT_BRANCH}`
   ns-next's. Use the most capable model; the reading is long. A run the
   user asked for one report of dispatches that one.
4. **Check each report against its brief** when it arrives: every topic
   the brief names has its section; each section says what both sides
   do, with citations, and gives a verdict; the end sections are there
   (the ranked five lessons; for Eurasia and Eastasia also the overall
   assessment of maturity, completeness, performance and robustness, and
   for Eurasia the summary table). A report missing one goes back to its
   subagent with what is missing.
5. **Report to the user**, in German: each report's path, its five
   lessons in one line each, and any defect a report found in ns-next.
   Nothing else changes: no repository document, no `OPEN-WORK.md`
   entry, no fix. What becomes work is the user's next step.

## Rules for every report

- Read-only. Nothing is built or changed in `prior-art/`; a probe of
  ns-next's own behaviour with its existing binary is allowed and named.
- **No code is copied** out of `prior-art/`, into the report or anywhere:
  copying is a licensing decision (`CLAUDE.md`). Describe a mechanism in
  prose and cite its file and line.
- Every claim about either side cites its file and line, section, or
  measurement; a number the report did not measure says where it comes
  from and whether it can be compared.
- Verdicts are explicit: "better", "worse", "ahead", "a tie", "nothing to
  adopt", each with the reason in a sentence, and judged by ns-next's own
  principles (`docs/design/README.md`) where ns-next differs on purpose.
- English, the repository's language; the conversation stays German.
- The reports stay in `.temp/comparison-reports/` and are never deleted,
  committed, pushed or published; cleaning `.temp/` after a branch
  leaves them and the first reports alone.

## Common mistakes

| Mistake | Right |
|---|---|
| Writing to `.temp/comparison-eurasia.md` or replacing an older report | A new file under `.temp/comparison-reports/`, named by both commits and the time |
| A neutral survey without verdicts, "no scoreboard" | Say which is better or worse, and why |
| A structure of one's own | The brief's topics in the brief's order, and its end sections |
| Quoting or adapting the other project's code | Prose and a citation |
| Turning findings into work right away | Report them; the user decides what follows |
