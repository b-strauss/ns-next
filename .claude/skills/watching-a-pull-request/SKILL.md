---
name: watching-a-pull-request
description: Use when an ns-next pull request has just been opened or pushed to, when CI is running on one, when a check of one has failed, when stress runs are about to run locally on a branch that has an open one, or when the user asks how a pull request, its checks or its review comments are going.
---

# Watching a pull request

## Overview

A pull request is watched from the moment it is opened until its CI has
passed and nothing is left to act on, without the user asking for it. The
watch is a recurring `CronCreate` job whose prompt reads the pull request
through the `gh` CLI, never a `Monitor`, which ends after 30 minutes, nor
a script of its own. Every GitHub operation goes through `gh`, which also
is how Claude Code links the session to its pull request (all decided
with the user 2026-12-23).

A failed check is fixed at once, without asking: the user decided
(2026-11-26) that a CI failure on an open pull request stops the watch,
is fixed, committed and pushed to the pull request's branch, and the
watch starts again. Everything else -- a review comment, a conflict, the
merge -- still waits for the user's word.

## Setting it up

Right after `gh pr create` answers, or after a push to the pull request's
branch. A pull request whose branch's reviews are clean is ready for
review, not a draft, while its checks run (`finishing-a-batch`, step 8):

1. Start the watch: `CronCreate` (deferred, as `CronDelete` and
   `PushNotification` are: load them with `ToolSearch`,
   `select:CronCreate,CronDelete,PushNotification`) with `cron: "*/3 * * *
   *"`, `recurring: true` and this prompt, with the pull request's number
   and what comes after the checks, if the session goes on then:

   > Look at PR #<number> with these two commands:
   > `gh pr checks <number> --json name,bucket --jq 'map(select(.bucket != "skipping")) | "\(map(select(.bucket == "pass")) | length) of \(length) jobs passed", (.[] | select(.bucket != "pass") | "\(.bucket) \(.name)")'`
   > (how many jobs passed, and each that has not) and
   > `gh pr view <number> --json state,mergeable,comments,reviews --jq '"\(.state) \(.mergeable) \(.comments | length) comments \(.reviews | length) reviews"'`.
   > Compare with the last look in this conversation and act on what
   > changed as the table in the skill watching-a-pull-request says. Every
   > answer says how many of how many jobs passed; if nothing else changed,
   > it is that one line, "13 von 22 Jobs durch.", and no push. When a check failed,
   > read why first: a job GitHub cancelled because no runner was free
   > keeps this cron job and is re-run once, as the skill says. Once a check failed for any
   > other reason, none is left, or the pull request is merged or closed,
   > delete this cron job (CronDelete) first. Never merge, and never act on a review
   > comment, without the user's word.

2. Tell the user that the watch runs, what it reports, and that it ends on
   its own.
3. Act on what changed:

   | Change | Do |
   |---|---|
   | A check is gone from the list: it passed | The line with the count; no push notification |
   | A `fail` or a `cancel` | "When a check fails" |
   | A new comment or review, `CONFLICTING` | Read it (`gh pr view <number> --comments`, `gh api`), report it and push it; wait for the user's word |
   | No job is listed below the count: every check passed | Tell the user the result and push it, before anything else, a merge the user already allowed included |
   | `MERGED`, `CLOSED` | Report it and push it |
   | A command fails, look after look | Look why (`gh auth status`) and report it |

Every status of the pull request the user gets, a tick's, an answer to a
question or a mention beside other work, says how many of how many jobs
passed, "13 von 22 Jobs durch", from a look made then (decided with the
user 2026-12-28). Skipped jobs do not count, and that the total grew is not
said. Each case has its short form, without the steps taken:

| Case | The message |
|---|---|
| Jobs still run | 18 von 22 Jobs durch. |
| A job failed | ❌ 17 von 22 Jobs durch. Fehler in `stress moving-code`, wird untersucht. |
| Its fix is pushed | Fehler in `stress moving-code` behoben: <the cause in a few words>. Checks laufen neu, 0 von 22 Jobs durch. |
| No runner was free | ⚠️ 21 von 22 Jobs durch. Kein Runner für `codegen`, wird neu gestartet. |
| Every job passed | ✅ 22 von 22 Jobs durch, alles grün. |
| A comment or review | 18 von 22 Jobs durch. Neuer Kommentar: <what it is about>. Soll ich darauf eingehen? |
| A conflict | 18 von 22 Jobs durch. Konflikt mit `master` in <file>. Soll ich ihn auflösen? |
| Merged, closed | ✔️ PR #31 ist gemergt. / PR #31 ist geschlossen. |

A push notification is German, one line under 200 characters, what to act
on first, without formatting, which it does not show (the forms decided with
the user 2026-12-28):

| Case | The push |
|---|---|
| A job failed | ❌ PR #31: 17 von 22 Jobs durch. Fehler in stress moving-code, wird untersucht. |
| Its fix is pushed | PR #31: Fehler in stress moving-code behoben: <the cause in a few words>. Checks laufen neu. |
| Every job passed | ✅ PR #31: 22 von 22 Jobs durch, alles grün. |
| A comment or review | PR #31: Neuer Kommentar: <what it is about>. Soll ich darauf eingehen? |
| A conflict | PR #31: Konflikt mit master in <file>. Soll ich ihn auflösen? |
| Merged, closed | ✔️ PR #31 ist gemergt. / PR #31 ist geschlossen. |

None while jobs only run, and none for a job run again for want of a runner. Never merge, and never act on a review comment, without the
user's word.

## Pushing beside local stress runs

While a pull request is open and stress runs run locally on its branch,
the committed state is pushed too, without asking, so that the CI runs
beside the work what the machine does not: locally run the lean `commit`
group and the one to three stress modes that fit the change, in the CI
the whole gate and the seven stress runs (decided with the user 2026-12-26 and
2026-12-27):

1. Commit first; what is not committed is not pushed.
2. Bring the description up to date (next section), then `git push`, a
   bare command. The controller pushes, never a subagent; a subagent at
   work on the branch is told that the pushed commits are neither amended
   nor rebased.
3. Start the watch, if none runs.
4. Go on working. Neither the next task nor a review waits for the
   pipeline; a check that fails is handled when the watch reports it.

## Keeping the description true

The description says what the branch does and what is still to come. Bring
it up to date with `gh pr edit <number> --body-file <file>`, without being
asked, before every push that changes either. It names every measured
slowdown beside the gains. The state of the checks never goes into it: the
pull request shows that itself.

## When the user has already allowed the merge

A word like "merge once it is green" allows the merge; it does not
replace the notifications. When every check has passed, send that push
first, then merge, then send a second push that the pull request is
merged, naming the merge commit. The user may have walked away because
they allowed the merge: the push is how they learn it happened.

## When a check fails

Read why the check failed before stopping the watch. A job that GitHub
cancelled because no runner was free is no failure of the branch, though
`gh pr checks` lists it as `fail`: its conclusion is `cancelled` and its
annotation says that no runner acquired it. Keep the watch running, tell
the user, and re-run that job once with `gh run rerun <run> --job <id>`
when the run has finished. If it finds none again, ask the user. macOS is
in no pull request's checks (the user, 2026-12-26): it runs by hand, `gh
workflow run tests.yml --ref <branch> -f os=macos-latest`, once before a
branch that changes the JIT, the memory layer or the assembler is merged,
and a run of it that finds no runner twice is ignored and named as not run.

For every other failure:

1. **Stop the watch:** `CronDelete` the job, so that nothing is reported
   while the fix is under way. Push the failure.
2. **Read the log:** `gh run view --job <id> --log-failed`, the id from the
   check's link (`gh pr checks <number> --json name,bucket,link`); while
   other jobs of the run go on, `gh api
   repos/{owner}/{repo}/actions/jobs/<id>/logs`. Write it to a file in the
   scratchpad and search it. Find the first real error, not the step that
   reported it.
3. **Fix it on the pull request's branch**, by the repository's rules:
   `superpowers:systematic-debugging` for anything not obvious; the
   gates `CLAUDE.md`'s table names for what the fix changes, the `commit`
   group at least, and the failed step itself, by its name (`cargo xtask
   gates commit-full --only <step>`, or `commit-platform` as the job ran it), since the local group may leave it
   out; a commit of its own, conventional (`fix:`, `test:`,
   `chore:`), with the attribution trailer. A failure only the CI's
   platform shows (Linux on x64 or AArch64, macOS) and the local machine
   cannot reproduce is fixed from the log and the code; say so.
4. **Push** it: `git push`, a bare command, never piped.
5. **Start the watch again**, and tell the user and push what failed, what the fix was and
   that the watch runs again.

If the failure is not the branch's for another reason than a missing
runner -- a cache or a download that failed -- re-running is not a fix: report it and
push it, leave the code alone, and start the watch again only once the
user re-ran the job or says so. If a fix would change behaviour, a golden
or a design decision rather than repair what the branch broke, stop after
step 2 and ask, by push too (next section).

## When the pull request needs a decision

Whatever the pull request raises that only the user can decide -- a fix
that would change behaviour or a design, what to do about a review comment
or a conflict, a job to run again, the merge -- goes out as a
`PushNotification` before the message that asks it: German, one line under
200 characters, the question first. That something failed or arrived is
one push, the question it leads to is another, unless one line says both.

## Quick reference

| Situation | Do |
|---|---|
| A pull request was just opened | Start the watch at once |
| Something was pushed to an open pull request whose job is gone | Start it again |
| Stress runs run locally and the pull request is open | Push the committed state, watch, go on working |
| A check failed | "When a check fails": stop, read, fix, commit, push, restart |
| A job was cancelled because no runner was free | Keep the watch, tell the user, re-run the job once when the run has finished |
| A check failed for another infrastructure reason | Report and push; no code change |
| A review comment or a conflict | Report and push; wait for the user's word |
| A question only the user can decide | Push the question, then ask it; wait for the user's word |
| Every check passed and the user already allowed the merge | Push "all green", `gh pr merge <number> --merge`, push "merged" |
| The user wants the watch to cover conflicts and review comments until the merge, for days | Point them at `/steward`, which only the user can start |
| The session is about to end | Say that the job dies with the session |

## Common mistakes

- **Not watching at all.** Opening the pull request is not the end of the
  step. The checks that run there (Linux on x64 and AArch64, Windows)
  are the only place the AArch64 JIT runs natively, so they can fail where
  the local gates passed.
- **Asking before fixing a failed check.** The user's standing decision is
  to fix, commit and push it; asking costs the round trip the watch exists
  to save.
- **Starting the watch again before the fix is pushed.** It would report
  the same failure again.
- **Reading the whole state of every check into the conversation.**
  `--json` and `--jq` keep every `gh` answer to what is asked.
- **A status without its count.** "The checks still run" does not say how
  far they are; "13 von 22 Jobs durch" does.
- **Pushing every green check.** A check that passed while others still
  run is said, not pushed: the user's phone (`PushNotification`, through
  the Claude app when Remote Control is connected) gets only what to act
  on -- a failure, a comment, a conflict, a question to decide, the merge --
  and the one message that every check has passed.
- **Acting on a review comment unasked.** A comment is information, not an
  instruction; report it and wait for the user's word.
