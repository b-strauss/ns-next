---
name: finishing-a-batch
description: Use when a stretch of ns-next work is about to be handed back, merged into master, or declared finished — after the last commit of a batch, before a merge, or before deleting a scratch workspace under .temp/.
---

# Finishing a batch of ns-next work

## Overview

The per-commit gates in `CLAUDE.md` do not finish a batch. A batch is
finished when every check of its pull request has passed -- locally run
only the lean `commit` group and the one to three stress modes that fit a
change, the CI runs the whole gate and all the rest beside the work --
and a fresh session, with no conversation history, could continue
from the repository alone -- every decision and finding in it, every
open piece of work an issue under `docs/issues/`, named by the design
section of its mechanism. Until both hold, the work is in progress.

## Checklist

Create a todo for each item.

1. **Decide which checks the pull request runs** from `CLAUDE.md`'s table
   "The gates" against `git diff --stat master...HEAD` (or the batch's
   commits): every pull request that changes more than Markdown the whole
   commit gate (`commit-full`) on Linux on x64 and AArch64 and on Windows,
   and one that changes the JIT, the memory layer or the assembler once by hand on macOS before the
   merge (`gh workflow run tests.yml --ref <branch> -f os=macos-latest`); one that changes a path under
   `.github/runtime-paths.txt` also the runtime's groups -- the suites
   archived once, every stress run under the optimized lowering a job,
   `images`, `caches`, `benchmarks`, `release-checks` and `codegen`; one
   that changes `editors/jetbrains/` also `plugin-verification`. A change
   to the gates' own paths that the list misses is a defect of the list,
   which `xtask/src/runtime_paths.rs` holds to the crates; fix it on the
   branch. The Docker groups `linux` and `aarch64` run only when the user
   asks, locally. Only Markdown changed → no checks; go to step 3.
2. **The checks pass** on the pull request (step 8 opens it, the skill
   `watching-a-pull-request` follows it): every job green, a skipped one
   only where its condition says so. A failed check is read in its log and
   fixed on the branch. Under the stress modes, which act only in debug
   builds, a failure is the runtime's, not the job's: MOVE_OBJECTS moves every
   object at the run loop's safepoints, CLEAR_CACHES vacates every inline cache
   at every safepoint, COLLECT_HEAP collects at every safepoint, COLLECT_NURSERY
   verifies the remembered set and scavenges at every safepoint,
   WIDEN_INSTRUCTIONS encodes every instruction in its wide form, SUSPEND_FRAMES
   suspends every activation into its frame and runs on from the frames,
   COMPILE_EARLY compiles every body at its first entry and enters it at every
   push even when its machine code exits at once, EXIT_LOOPS makes every poll in
   machine code take its exit, COMPACT_CODE compacts the code zone at every
   safepoint, freeing every body no activation runs -- every other compaction
   keeping each body that has optimized code, which it slides -- OPTIMIZE_EARLY
   arms every body's optimization budget at 0, so that the next safepoint
   compiles its optimized code once its baseline code first spends -- under it
   the back-off after an abandonment or a trap is void, the budget times 4 to
   the version still 0 -- FORCE_DEOPTS does what OPTIMIZE_EARLY does and makes
   optimized code leave at every n-th interrupt point it passes, n drawn afresh
   at each safepoint, DISCARD_OPTIMIZED does what OPTIMIZE_EARLY does and makes
   optimized code leave for a safepoint at every tenth interrupt point it
   passes, which frees every body's optimized copies -- a body freed often
   sitting out ever more rounds -- before it installs what was requested since,
   PAUSE_DEBUGGER stops the run as a debugger's pause does at the safepoints its
   schedule picks, reads its whole stack and every value one level deep, and
   continues, PATCH_STATEMENTS patches every statement start of the bodies it
   finds running at its safepoints with a breakpoint that never stops, each gone
   past through the run loop's arm, STEP_DEBUGGER stops the run at the
   safepoints its schedule picks and takes a burst of steps into, over and out
   from there, the shipped filter on and off, reading the stack at every stop,
   REENTER_LOOPS does what OPTIMIZE_EARLY does and keeps the budget of every
   body with an optimized copy armed at 0, so that every backward jump of its
   baseline code leaves for the interpreter, whose next backward jump switches
   the frame into the copy wherever the copy's facts allow, and VERIFY_CACHES
   checks, after every install's commit, every cache entry against a fresh
   lookup for its key and every cell against its entry; beside them the run
   without the JIT, `NS_NEXT_NO_JIT=1`, the interpreter alone. Each suite leaves
   out the tests `xtask/unreached-tests.txt` lists as reaching no switch
   (WIDEN_INSTRUCTIONS keeps those that compile; `docs/design/README.md`, "The
   tests a gate leaves out"), and `run-corpus` reports "ran 6, failed 0, skipped
   205". The pull request runs them under the optimized lowering only; the
   nightly run on `master` runs both lowerings on Linux on x64 and AArch64 and
   on Windows, so a failure there after the merge is the batch's too, and is
   fixed at once on a branch of its own. `cargo xtask gates <group>` still runs
   any group by hand, `end-of-batch` all of the runtime's at once, for a
   failure to reproduce locally. Report failures with their output.
3. **Open work.** Every issue the batch closed is closed in its file --
   `status: closed`, `closed:`, `resolution:` naming the branch, and a
   `### Resolution` and `### Rationale` at its body's end that say what
   was merged and why, brought
   up to date with every later fix of the branch -- its line
   leaves its mechanism's `Open:` paragraph, and the design section
   describes what is built (`filing-an-issue`). Before filing anything,
   sort what the reviews, measurements and design discussions left open: a
   finding the batch's own work caused that belongs to its topic -- small
   defects, missing tests, gaps a review names, Minors included -- is fixed
   on the branch now, a further fix round decided case by case without
   letting the rounds run on; only what belongs to a future topic or to
   none the batch works on is filed as an issue, with everything learned
   about it in its file. `cargo xtask issues` writes the index.
4. **Progress.** Update `docs/PROGRESS.md`: the milestone's entry and the
   milestone table; `docs/OPEN-WORK.md`'s "Next", which must agree with
   the table and names the issues its next step takes up; and
   `docs/ROADMAP.md`, where the batch finished or began a step.
5. **Fresh-session check**, concretely:
   - every new module or file that cuts across a subsystem appears in
     `docs/design/README.md`'s map and in the status block of each document
     describing that subsystem, not only the one that introduced it;
   - every status block still names the code as it now is;
   - every issue the batch filed is named by its mechanism's `Open:`
     paragraph, and no issue it closed still is (the step `issues` of
     the commit gate refuses an `Open:` paragraph naming a closed issue
     and an open issue no document names, not a line in the wrong
     section);
   - `CLAUDE.md`'s crate descriptions still match;
   - the specification's book (`docs/spec/`) says what the code does, read
     against the code, not the other documents: every rule the batch added
     or changed and every other rule naming what it touched, the bytecode's
     and the image format's tables, the VM invariants' detectors and
     `Undetected:` lines, and the appendix of differences from Bracha's
     Newspeak; `cargo xtask spec` passing checks only identifiers, pointers
     and links, never whether a rule is true;
   - the design documents, the book and the code agree with one another,
     each statement of one matching what the other two say about the same
     thing. Where two disagree, establish which is right before changing
     either: a rule is never rewritten to the code because the code does
     it, nor the code to a document that was never decided.
6. **Stale statements.** Anything the batch made untrue is deleted or rewritten
   as current fact — never kept and labelled historical.
7. **Scratch space.** Before deleting anything under `.temp/`, write deferred
   findings and decisions carried forward into the repository documents.
   Then delete what is there but the comparison reports, which are never
   deleted: everything under `.temp/comparison-reports/`.
8. **The pull request.** Work reaches `master` only through a pull request,
   so offer it, in one question: push the branch and open the pull request
   against `master`. Send that question as a push notification too, before
   the message that asks it (`PushNotification`, deferred: load it with
   `ToolSearch`; German, one line under 200 characters, the question
   first), since the user has often walked away by the end of a batch. On
   the user's word, push with a bare `git push -u
   origin <branch>` (never piped), open the pull request with
   `gh pr create --body-file <file>` (its body what the batch built, the
   decisions taken, the gates run and their results, a section "Closes" and a section "Opens" listing the issues
   the batch closed and filed, each as a link to its file on the branch,
   `https://github.com/b-strauss/ns-next/blob/<branch>/docs/issues/<file>`,
   with its title -- or "none" -- and the attribution lines), and start
   watching it at once with the skill `watching-a-pull-request`. A pull
   request is a draft only while findings of the branch's reviews are
   still open; once the last review and its re-reviews are clean, it is
   marked ready for review (`gh pr ready`) with
   the push of their fixes, not after its checks pass (decided with the
   user 2026-12-06). The merge, a merge commit, waits for the user's word
   as well.

## Common mistakes

- **Trusting the task reviews for step 5.** Each looked at one diff; none
  followed the reader's entry path (`docs/design/README.md`, then
  `docs/OPEN-WORK.md`'s "Next"), which is where the gaps are.
- **Calling a batch finished at its last local commit gate.** The gates
  of the end of a batch run on the pull request; until its checks have
  passed, the batch is work in progress.
- **Leaving an open item only in a PROGRESS.md entry.** It belongs in an
  issue under `docs/issues/`.
- **Ending at the last local commit.** A batch that is finished but never
  pushed and opened as a pull request has not reached `master`; offer it
  (step 8) rather than wait to be asked.
- **Asking for the pull request in the terminal only.** The batch then
  waits unseen; the question goes out as a push notification too.
- **Parking an in-topic finding in an issue to save a fix round.** A small
  gap the branch made in its own topic is fixed on the branch; issues are
  for future topics and unrelated ones.
- **A pull request left a draft with its review clean.** Mark it ready
  with the push of the last fixes; the checks running do not keep it a
  draft.
