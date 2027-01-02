---
name: making-design-decisions
description: Use when an ns-next architecture or semantics question needs an answer or a set of options for the user — how a mechanism should work, which of several designs to build, whether the specification requires something, or whether a measurement argues against a technique other engines use — and when a bug, a test failure, a CI failure or a review finding turns out to need a choice between designs, or shows that something an earlier decision assumed no longer holds. Use also when the user answers a design question ("ja", "ok", "option B") or agrees to a recommendation, before doing anything with that answer.
---

# Making design decisions in ns-next

## Overview

A design answer in this repository rests on three things read before any
recommendation is formed: the specification, the prior art, and the run-time
cost. The recommendation comes last, once, and does not move afterwards. The
principles that decide between options are in `docs/design/README.md`,
"Principles".

## The order

1. **The specification.** Search all of `docs/references/newspeak-spec.md`,
   not only the section whose heading matches — a rule often sits on an
   unrelated page (§3.2 decides how the primary factory is found). Cite the
   PDF's section. The older papers in `docs/references/` are background only;
   where the specification is silent, the canonical implementation
   (`prior-art/newspeak/`) decides. Before calling the specification silent,
   state how widely it was searched. Where cheap, probe the runtime's current
   behaviour with a small program before calling something a deviation.
2. **The prior art.** For each relevant system under `prior-art/`, say what it
   actually does, with file and line citations:

   - Cog/OpenSmalltalk for activations and dispatch,
   - Primordial Soup, Eurasia (Gilad Bracha's Rust VM, Soup's successor as the
     reference implementation), Eastasia (his high-performance native VM
     sharing Eurasia's contract) and SOMns for Newspeak itself,
   - Strongtalk for inline caches and deoptimization,
   - Nova for Rust arenas and handles,
   - V8 (`v8`) and HotSpot (`jdk`) for the JIT tiers: baseline compilation,
     tiering, code caches and deoptimization.

   `prior-art/PROVENANCE.md` says what each of them is for. A plain clone
   does not fetch them: `git submodule update --init <name>`, by name, since
   `jdk` alone is ~840 MB and `opensmalltalk-vm` ~255 MB. Nothing there is
   compiled or linked; copying code out of one is a licensing decision (`nova`
   is MPL-2.0, the most restrictive), made so far only for `num-bigint` and
   `num-integer` under MIT, with notices in `THIRD-PARTY-NOTICES.md` and a
   header in every adapted file.

   The reading is recorded in the evidence table ("The evidence table",
   below), which is part of the answer the user gets.
3. **The constraints the repository already fixes.** Read the design document
   for the aspect (`docs/design/README.md` maps them) and `CLAUDE.md`'s
   invariants; an option that breaks one is not an option. Read the open
   issues of the aspect's areas too (`docs/issues/README.md`, the index):
   an option may close an open defect or make one worse, and each option
   says which.

   An earlier decision -- the user's included, with its date -- binds only
   while the reasons it was taken for still hold. For every earlier decision
   the question leans on, find why it was taken (the design document, the
   issue's `### Rationale`, the commit) and check those reasons against the
   circumstances now: what the code has become since, what was measured
   since, what a later change made untrue. Where a reason no longer holds, or
   a later change broke a premise the decision rested on, the decision is an
   option again: lay out the alternative to it beside the others, with its
   costs, and say which reason fell. Where the reasons still hold, say so in
   one line, so that the user sees the assumption was checked, not inherited.
4. **The cost of each option**: the hot-path cost, the memory, how time,
   memory and generated code grow with the size of the program, the image or
   the input and what bounds that growth, and what it
   does to the work that is planned. Collect that work before the options
   are laid out, from `docs/OPEN-WORK.md`, `docs/ROADMAP.md` and the open
   issues -- an image of a running program, an interpreter in machine code,
   actors, calls back from C, edit-and-continue, splitting among them --
   and say for each option which of it it prepares, which it hinders and
   what of the option would be thrown away again. Planned work is no given
   either: where it speaks against the performance goals, ask whether it
   should stay as planned, and put that to the user. Compare by the
   finished system, not by the next step's gain. Judge the reach of each
   option by the programs that will exist, not by the tests, corpus and
   benchmarks: an option that fixes only the shape a finding showed, or
   that leaves a case out because "it does not occur here", is a symptom
   fix (`solving-at-the-cause`).
5. **One recommendation**, stated once, with the reasoning above behind it,
   and only once the evidence table has no open cell.

   Every question put to the user carries a section of its own on the
   performance of the finished system -- hot code in the optimizing tier,
   with everything planned built: what each option costs there, what of it
   is measured and what only derived. It stands in the first version of the
   question, never only as a clause of the recommendation. What an option
   costs in today's code may stand beside it, marked as such, and decides
   nothing.

## The evidence table

The table has one row an aspect and one column a system. An aspect is a
mechanism that an option changes or relies on. The rows are collected before
the prior art is read, from three places, so that none is forgotten:

1. the rules of `docs/spec/` and the invariants of `CLAUDE.md` that an option
   would change or has to keep,
2. the sections of the design document that describe what it changes,
3. the open issues of the areas.

For the frames of optimized code that gives the frame's layout, how arguments
are passed, calls between the tiers, what the collector reads, exceptions and
non-local return, blocks and their home, reified activations and the
debugger, and code that becomes invalid.

| Aspect                   | HotSpot | V8  | Strongtalk                                                | Cog          |
| ------------------------ | ------- | --- | --------------------------------------------------------- | ------------ |
| What the collector reads | ...     | ... | every word of the frame, all tagged (`frame.cpp:342-350`) | **not read** |

- **The columns** are the systems step 2 names for the aspect. A question
  about the JIT has HotSpot, V8, Strongtalk and Cog, and Eastasia where it
  has the mechanism.
- **A cell holds one of three things:** what the code does, with the file
  and line read; "does not have it", with where that was looked for; or
  **not read**. A comment, a file's name, a search hit whose surrounding
  code was not read, and what one remembers of the system are **not read**.
- **The table is a file** under `.temp/`, written as the reading goes on, a
  cell at a time, since a summary of the conversation drops the places.
  Findings from a summary count with the file and line it gives; without one
  they are **not read**.
- **A subagent's finding** counts with its file and line, and the lines the
  recommendation rests on are opened again before it is made.
- **While a cell is "not read", the answer holds no recommendation** and
  puts no decision to the user. Read on. If the reading cannot go on, show
  the table with its open cells and say what is missing. That the user waits,
  or that the open cells are named in the answer, changes nothing.
- **When the user's own words ask for a view before the table is full**, give
  it, called provisional, with the table and the open cells that could turn
  it over. It is not put to them as the decision, and the reading goes on.
- **Every claim about a system in the options** comes from a cell. A claim
  without a cell is left out or read up.

## Quick reference

| Situation | What to do |
|---|---|
| A measurement says a prior-art technique does not pay | First establish why the prior art uses it, and whether the measurement covered those reasons; state the measurement's scope before concluding |
| An option keeps a specification deviation | Mark it as a defect that option leaves in place, not as "smaller scope" |
| "How do we stop a program from doing X" | First try arranging the shipped Newspeak classes (nesting, access control, facets); a runtime check only where the language cannot express it |
| An option needs `unsafe` | Not an argument by itself; name the guarantee it gives up or the complexity it adds |
| A construct or shape is rare, or absent from the tests and benchmarks | Absence from the repository is irrelevant; rarity counts only as an argument about real applications, and only for priority or a slower path, never for wrong behaviour; judge the option at the cause, for every shape of it (`solving-at-the-cause`) |
| A defect shows that something an earlier decision assumed is no longer true | Reopen that decision as an option, rather than patching around it inside its frame; say which premise fell |
| Asked "did you miss anything?" before finalizing | Go section by section through the documents being extended or replaced, not an impressionistic pass |

## Common mistakes

- **Options derived from the ns-next tree alone.** Prior art repeatedly changed
  the answer rather than decorating it; a one-line nod per option is not the
  research.
- **A few finds taken for the analysis.** One function read in HotSpot and
  one in V8 say nothing about their other mechanisms. A comparison that
  names every system reads as complete, so the user cannot see the gap;
  the open cells show it.
- **Reading until the favoured option is confirmed.** Fill the cells that
  could speak against it first.
- **A recommendation attached to each round of options.** When the research
  happens between rounds, the recommendation shifts, and a shifting
  recommendation is worse than none. Finish steps 1–4 first.
- **"Correct within the current model."** Worth nothing when the model itself
  deviates from the specification.
- **An earlier decision taken as a law.** "It was decided on 2026-12-05"
  says when, not whether it still holds; options drawn only inside an old
  decision's frame miss the one that drops it.
- **Settled vs. proposed.** When summarizing, list as decided only what the
  user decided; own proposals stay marked open.

## After the user's answer

A "yes" answers the question that was asked, and nothing else. It is the
decision, never the order to build it. What comes next depends on what is
open:

1. **Another decision is open:** record the answer as decided and put the
   next decision to the user, one at a time.
2. **Every decision is made:** write the design down, have the user
   approve it, and ask whether it is to be built now, as a question of
   its own. A design may stand without being built.
3. **The user says it is not to be built now:** the design stays in its
   document and its work in an issue ("Afterwards", below). Stop there.
4. **The user says it is to be built:** `superpowers:writing-plans`, then
   the user's approval of the plan, then
   `superpowers:subagent-driven-development`.

Until the user has approved the plan there is no branch and no change to
code or tests. A step the design puts first is part of the plan like
every other.

| Thought                                                       | What holds                                                                       |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| "They agreed that this small step comes first, so I start it" | They agreed to the order. The step goes into the plan.                           |
| "It is only a few lines and helps at once"                    | Size decides nothing here; it came out of a design, so it goes through the plan. |
| "A quick prototype shows whether it works"                    | Ask for the prototype first, as a throwaway one.                                 |
| "They said yes to the design, so they want it built"          | Ask. Design and building are two questions.                                      |

A small change the user asks for directly, outside a design, needs none
of this.

## Afterwards

A decision lands in the living design document for that aspect, in the
present tense. A design decided but not built stays there, says that it
is not built, and names the issue filed for its work
(`filing-an-issue`). A decision that answers a `design-question` issue closes
it, its `resolution` the decision and where it is described; anything it
leaves open is filed as an issue (`filing-an-issue`).
