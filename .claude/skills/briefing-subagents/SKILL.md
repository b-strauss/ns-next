---
name: briefing-subagents
description: Use when writing the prompt or brief for a dispatched ns-next subagent — an implementer, fixer, reviewer, measurer or investigator — or when choosing which model a subagent runs on, especially when the subagent will run commands, make commits or measure.
---

# Briefing subagents in ns-next

## Overview

A subagent inherits nothing from the controller's session: not the standing
instructions, not the memories, not what was learned earlier in the
conversation. Only what the brief states travels. So every convention that
applies to its work is written into the brief, every time.

## What a brief contains

Beside the task itself -- the findings it fixes with their full text or the
report file they are in, what was already ruled out, the decisions the user
took that bound it -- a brief carries a constraints block with each item
below that applies:

1. **Commits.** Conventional commits (`feat:`, `fix:`, `perf:`, `test:`,
   `docs:`, `chore:`), the message written to a file and committed with
   `git commit -F <file>`, and the attribution trailer. The
   `Co-Authored-By:` line names the **subagent's own model**, never the
   controller's; every other attribution line (`Claude-Session:`) is given
   verbatim. If a plan dictates literal commit messages, the trailer is
   part of each one.
2. **Work in progress, never pushed.** A subagent implementing part of a
   batch is told that its commits are work in progress until the pull
   request's checks pass (`CLAUDE.md`, "The gates"), and that it never
   pushes, opens or changes a pull request and never files or closes an
   issue under `docs/issues/` unless the brief says so: it reports, and
   the controller does those (`filing-an-issue`).
3. **Commands in the foreground.** Every command in the foreground, never
   with `run_in_background`; `timeout: 600000` passed explicitly on every
   long command (builds, suites, stress runs, measurements), since a
   command that outlives the default timeout is moved to the background
   automatically; never report or stop while any background work of its
   own is still running.
4. **Gates.** The rows of `CLAUDE.md`'s table "The gates" this task runs,
   named: `cargo xtask gates commit`, the lean local gate, before every
   commit that changes more than Markdown, `analyzer` and `memory` where
   their paths change, and for a change of the runtime the one to three
   stress modes that fit it, named in the brief (`cargo xtask gates
   stress-nightly --only "stress <MODE>[+<MODE>…]"`, densely paced over
   every test a stress run keeps; `gates stress` paces them thinly). The
   rest -- `commit-full`, `release-checks`, `codegen`, `images`, `caches`,
   the seven stress runs -- runs in the CI beside the work, and locally only
   where the brief says so. A subagent
   that copies the whole list from `CLAUDE.md` runs them per commit. A
   focused test run claimed as CI-equivalent -- above all under a stress
   mode -- follows `cargo xtask shipped-code` on the current sources, or is
   run through `--only`, which regenerates it: a Rust edit makes the
   embedded shipped code stale, the boot then compiles the shipped source,
   and a run can differ from the CI's. Tests that call debug-only helpers
   carry `#[cfg(debug_assertions)]` above their `// spec:` lines.
5. **Findings older than the branch** are reported, not fixed: the user
   says where they belong (`handling-review-findings`). A reviewer's brief
   names the open issues of the areas it reviews, from the index
   `docs/issues/README.md`, so that it reports a known defect as "known,
   issue 42" rather than as a new finding.
6. **Design questions.** An investigator, fixer or reviewer that finds the
   fix needs a choice between designs stops and reports, and before it
   reports it prepares the options by the `making-design-decisions` skill:
   the prior art with citations, and the reasons of every earlier decision
   the question leans on checked against the circumstances now, an option
   that drops such a decision among the options where a reason fell. The
   brief says so in one line.
7. **Names.** Every code sample in the brief follows the written-out names
   (`mutator`, not `m`; `program_counter`, not `pc`). Subagents copy
   samples verbatim.
8. **Where to work.** An implementer or fixer works on the checked-out
   feature branch in the main working directory, no worktree. A reviewer
   is read-only: it works in a detached worktree under `.temp/` it creates
   and removes, builds there only with a target directory inside it, and
   writes nothing but its report file.
9. **Measurements.** By the `measuring-performance` skill, release builds
   only. While a measurement runs, nothing else builds or runs tests on the
   machine: a reviewer dispatched beside it is told to read only.
10. **Growth.** An implementer keeps time, memory and generated code at most
    linear in the size of the program, the image or the input, or names the
    bound (`docs/design/README.md`, "Principles"), and tests it by counted
    steps at two sizes. A reviewer's brief names it among the risks to check.
11. **Fix the cause.** In every brief under which something may be fixed --
    an implementer's, a fixer's, a fix round's --, in these words: "Before
    fixing, name what actually goes wrong and list every place the same
    cause acts, in the code around the finding too. Fix the cause, not the
    place that showed it. If a second finding has the same cause as an
    earlier fix, that fix was too narrow: replace it. If the cause needs a
    choice between designs, stop and report. The report names the cause and
    the places looked at." The rule itself is `solving-at-the-cause`, which a
    subagent does not know unless the brief says it. A reviewer's brief asks
    of every fix whether it fixes the cause or only the place, and calls a
    fix of the place alone Important.
12. **No process outlives its work.** A test binary, a program or a loop
    over seeds that a subagent starts itself, outside `cargo xtask gates`,
    runs under a limit of its own, `timeout --kill-after=10 <seconds>`, about
    ten times what it should take: when a command is moved to the background
    or its shell ends, what it started runs on, and nothing else stops it.
    On Windows `timeout` ends the program it started and not that one's
    children, so it stands before the test binary, never before `cargo`.
    Before the subagent reports, it lists the processes it started that still
    run, those whose parent is gone too, and ends them, its own only.

## One committing agent at a time

Two agents committing in one working directory interleave their changes
and their gate runs. Dispatch the next committing agent only when the last
has reported, or send it the further work (`SendMessage`) as a task after
its current ones. Read-only reviewers in their own worktrees may run beside
it.

## Choosing the model

| Work | Model |
|---|---|
| Implementers, task reviews, scoped re-reviews, fix rounds, investigations, measurements | Opus or Sonnet, as the work warrants |
| The one final review of the whole branch, and the comparison reports | Fable |

Fable hits the session limit often; a Fable dispatch that hits it is resumed
after the reset, not re-dispatched from scratch.

## While it runs

Never wait on a notification alone. When a subagent reports that it stopped
with background work running, or has been quiet for a while, check `git log`,
its report file and `ListAgents`. If the work is committed and the report
complete, stop the agent and continue. Wait only in bounded stretches.
After an agent has finished or was stopped, look for processes of its work
that still run, by path and start time, and end them: one ran for a day
before the user noticed it (2026-12-30).

## When a fix is reported

Before a fix is accepted, by the controller as by a reviewer: read which
cause the report names, and compare it with the fixes of the same area
before it on the branch. The same cause a second time means that the
earlier fix was too narrow: the agent goes back to the cause at once, and
no further place is repaired by itself. (Decided with the user 2026-12-30:
a step in the debugger took a place on the stack for a frame, and three
places were repaired one by one before anyone asked for the cause.)
