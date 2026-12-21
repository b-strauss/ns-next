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
   actually does, with file and line citations: Cog/OpenSmalltalk for
   activations and dispatch, Primordial Soup, Eurasia (Gilad Bracha's Rust VM, Soup's successor as
   the reference implementation), Eastasia (his high-performance native VM
   sharing Eurasia's contract) and SOMns for Newspeak itself,
   Strongtalk for inline caches and deoptimization, Nova for Rust arenas and
   handles, V8 (`v8`) and HotSpot (`jdk`) for the JIT tiers: baseline
   compilation, tiering, code caches and deoptimization.
   `prior-art/PROVENANCE.md` says what each of them is for. A plain clone
   does not fetch them: `git submodule update --init <name>`, by name, since
   `jdk` alone is ~840 MB and `opensmalltalk-vm` ~255 MB. Nothing there is compiled or linked;
   copying code out of one is a licensing decision (`nova` is MPL-2.0, the
   most restrictive), made so far only for `num-bigint` and `num-integer`
   under MIT, with notices in `THIRD-PARTY-NOTICES.md` and a header in every
   adapted file.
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
4. **The cost of each option**: the hot-path cost, the memory, and what it
   forecloses later (the JIT, edit-and-continue, images). Compare by the
   finished system, not by the next step's gain. Judge the reach of each
   option by the programs that will exist, not by the tests, corpus and
   benchmarks: an option that fixes only the shape a finding showed, or
   that leaves a case out because "it does not occur here", is a symptom
   fix (`solving-at-the-cause`).
5. **One recommendation**, stated once, with the reasoning above behind it.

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

| Thought | What holds |
|---|---|
| "They agreed that this small step comes first, so I start it" | They agreed to the order. The step goes into the plan. |
| "It is only a few lines and helps at once" | Size decides nothing here; it came out of a design, so it goes through the plan. |
| "A quick prototype shows whether it works" | Ask for the prototype first, as a throwaway one. |
| "They said yes to the design, so they want it built" | Ask. Design and building are two questions. |

A small change the user asks for directly, outside a design, needs none
of this.

## Afterwards

A decision lands in the living design document for that aspect, in the
present tense. A design decided but not built stays there, says that it
is not built, and names the issue filed for its work
(`filing-an-issue`). A decision that answers a `design-question` issue closes
it, its `resolution` the decision and where it is described; anything it
leaves open is filed as an issue (`filing-an-issue`).
