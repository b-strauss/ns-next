---
name: filing-an-issue
description: Use when something ns-next leaves open must be recorded for later — a future-topic finding of a review, a defect older than the branch the user assigned to an issue, an unexplained measurement, a missing test or cleanup outside the branch's topic, an open design question — or when an issue under docs/issues/ is filed, changed, worked on or closed.
---

# Filing an issue in ns-next

## Overview

Everything ns-next still has to do is an issue: one Markdown file under
`docs/issues/`, its header the facts a tracker would hold -- kind, areas,
priority, status -- and its body everything learned about it:
measurements with their numbers, causes found, analyses, the user's
decisions with their dates, what the prior art does. The repository is
the tracker (decided with the user 2026-12-06): a fresh clone holds every
open piece of work and its history, and every change to one is reviewed
in a pull request. GitHub's issue tracker is not used.

`docs/issues/TEMPLATE.md` describes the file -- the header's fields in
their order, the values each takes, the body's headings by kind, the
`### Resolution` and `### Rationale` a closed issue ends with -- and
holds a new issue to copy. `docs/issues/README.md` holds the index of
the open issues, which `cargo xtask issues` writes.
`docs/OPEN-WORK.md` says only what comes next and `docs/ROADMAP.md` the
order of the large steps; both name issues.

## Before filing

1. **Is it this branch's to fix?** A finding the branch's own work caused
   in its own topic is fixed on the branch, not filed
   (`handling-review-findings`). A finding older than the branch in
   something it does not work on goes to the user first; it is filed only
   once the user says it belongs in an issue.
2. **Search first.** `grep -ril "<key words>" docs/issues/`, open and
   closed. An open issue that covers it gets what is new added to its
   body; a closed one the defect is back in is reopened -- `status: open`,
   `closed` and `resolution` removed, the return described below what was
   there -- not filed again.
3. **One issue, one thing that can be closed.** Two causes are two
   issues; one cause in several shapes is one issue naming every shape.

## The file

- **Number and name:** the highest number under `docs/issues/` plus one,
  four digits, then the title's words in lowercase joined by hyphens,
  short enough to read: `0137-an-exact-divisor-too-small-for-a-double.md`.
  A number is never reused; two branches that took the same one are
  caught by the gate at the second merge, which renumbers its own.
- **Title:** the state of things as a statement, present tense, without
  a trailing period -- what is wrong or missing, not the fix.
- **Kind**, exactly one: `bug` (with `wrong-output: true` when a correct
  program gets a wrong result silently), `spec-deviation`,
  `missing-test`, `code-quality`, `performance`, `investigation`,
  `enhancement`, `documentation`, `specification`, `design-question`,
  `research`.
- **Areas**, at least one: `syntax`, `compiler`, `interpreter`, `jit`,
  `memory`, `image`, `debugger`, `devtool`, `library`, `analyzer`,
  `plugin`, `tooling`.
- **Priority**, exactly one, by what it does, never by how rarely it
  happens (`docs/design/README.md`, "Principles": no valid construct is
  carved out because it is rare):
  - `P1` -- a valid program or input gets a wrong result, a crash, an
    abort or undefined behaviour: every `wrong-output`, a panic on an
    untrusted image, a breach of an invariant `CLAUDE.md` lists;
  - `P2` -- wrong or missing without a wrong result: every other `bug`
    and gap, every `spec-deviation` (a construct not built fails loudly;
    one that silently misbehaves is `wrong-output` and `P1`), a missing
    test for an invariant, performance work with a measured gain, the
    investigation of a measured slowdown, a planned `enhancement`, a
    `design-question` that planned work waits on;
  - `P3` -- an improvement without a defect: `code-quality`, an idea or
    an unmeasured optimization, `documentation`, `research`, an
    `enhancement` nothing asks for yet.

  The priority says how much an issue weighs; the order of work is
  `docs/OPEN-WORK.md`'s "Next".
- **`opened`** the date it was found, or the earliest date its origin
  bounds it by, **`origin`** where: the review,
  measurement or design discussion, its date, the branch, the user's
  decision that sent it here. **`related`** the numbers of the issues it
  depends on or touches, each of which names it back: adding one adds
  this number to that issue's `related` too.
- **Body:** the headings of its kind (`docs/issues/TEMPLATE.md`), each
  `###`, in their order and none twice, one left out only where it
  would say nothing. Everything known
  goes in: a Newspeak program in a fenced block, small enough to read; a
  measurement's numbers, builds, commit and protocol
  (`measuring-performance`), never a judgement from a debug build; the
  files, functions and the book's rules as `` `r[vm.heap.barrier]` ``;
  links to the design sections that explain the mechanism. Prose and
  list items wrapped at 80 columns, which the gate holds them to.
- **Public:** the repository is public -- no path of this machine,
  nothing under `.temp/`, no personal detail, no secret.

## In the same commit

- **The `Open:` paragraph.** The design section of the issue's mechanism
  names it: a paragraph beginning `Open:` after a blank line, each issue as
  `[issue 42](../issues/0042-<slug>.md)` and one clause of what is open,
  separated by semicolons. The design document says what is built; what
  is planned or missing stands in the issue, and the paragraph points at
  it. A `design-question` or `research` issue without a mechanism yet is
  named by `docs/ROADMAP.md` or `docs/OPEN-WORK.md`.
- **The index:** `cargo xtask issues` writes it; the commit gate's step
  `issues` refuses a stale index, a malformed header, a body's heading
  out of its kind's order or a line too wide, a fence never closed, a
  number twice, a link or a path in a file git does not ignore to an
  issue file that is not there, an
  `Open:` line that begins no paragraph, an `Open:` paragraph naming a
  closed issue, an open issue nothing beside the issues names, and a
  closed issue without its `### Resolution` and `### Rationale` at the
  end of its body.

## Working on and closing an issue

- Work on one issue starts with a search for the others with the same
  cause: those are fixed and closed with it, those it only refines get
  what it learned (`solving-at-the-cause`, "The issues the cause
  touches").
- What work learns -- a measurement, a cause, a shape -- is added to the
  issue's body in the commit that learns it; what was there stays,
  corrected where it was wrong, never erased to hide it.
- The commit that finishes the work closes the issue: `status: closed`,
  `closed:` the date, `resolution:` what closed it in one line -- the
  branch and, once known, the pull request -- or why it is not done
  ("won't fix: …", "duplicate of issue 12"). The body stays as written,
  and two sections are added at its end (`docs/issues/TEMPLATE.md`, "The
  resolution and its rationale"). `### Resolution` is the solution as it
  stood that day, in full: what was built, fixed or decided and how,
  with its functions, files and rules; the measurements with their
  numbers and protocol, or the tests that pin it; the branch, the pull
  request and the commits; what it leaves open, as the issues filed for
  it. `### Rationale` is why it is that solution: the options weighed
  and what decided against each, the prior art; where it departs from
  the proposal and why; the user's decisions with their dates and
  reasons. Both are written for a reader who meets the code later,
  changed: what was true then, not a pointer to what is true now. The issue's clause leaves the
  `Open:` paragraph, and the design section describes what is built.
- An issue whose work closes on one branch but changes afterwards --
  the branch's own later fixes, a re-review's -- has both sections brought
  up to date before the merge, so that it says what was merged.
- A `design-question` closes with the user's decision as its
  `resolution` and in its `### Resolution`, and in its `### Rationale`
  why that option won against the criteria its "What decides it" named;
  the decision is described in its design document.
- The pull request lists the issues it closes and the issues it files
  (`finishing-a-batch`, step 8).

## Common mistakes

- **Filing what the branch must fix.** Its own findings in its own topic
  are fixed on it, Minors included.
- **Filing an older finding without asking.** The user decides where a
  finding older than the branch goes.
- **A priority by frequency.** "Rare" lowers nothing; the consequence
  decides.
- **A shortened body.** Every number, cause and decision goes into the
  file; a link to a design section explains the mechanism, it does not
  replace what was learned about the issue.
- **A closed issue deleted.** Its file stays; its decisions are history
  the tree keeps.
- **A resolution only in the header.** The one line is the summary; the
  `### Resolution` says what was done and the `### Rationale` why, and
  the gate refuses a closed issue without either.
- **Local detail in a public file.** Paths of this machine, `.temp/`
  reports, personal details.
