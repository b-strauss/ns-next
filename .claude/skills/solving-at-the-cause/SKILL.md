---
name: solving-at-the-cause
description: Use when deciding how far an ns-next fix or optimization reaches — when a defect, a review finding or a blocked task could be fixed for the one node, shape or site that showed it, or more generally; when someone argues that a case "does not occur" in the tests, the goldens, the corpus or the benchmarks; or when an optimization is about to be narrowed, deferred or dropped because the measured programs do not need it.
---

# Solving at the cause in ns-next

## Overview

A defect or a missed optimization is fixed where it arises, so that the
fix helps every program that meets the same cause -- not only the node,
shape or site through which it was found. What the repository's tests,
goldens, corpus and benchmarks contain is a sample of today's programs;
the question is what later, real programs will look like
(`docs/design/README.md`, "Principles": rarity describes today's
programs, not the language). Decided with the user on 2026-12-08, from
stage 5's unboxed floats, where a fix for one node was about to be built
and another deferred because no benchmark reached it.

## The rule

1. **Find the cause, then every shape of it.** Before fixing, name what
   actually goes wrong and list every place the same cause acts -- the
   sibling instruction forms, the other lowering, the other node kinds,
   the other paths out of a frame. The finding is one shape of it.
2. **"It does not occur in our code" is no argument** -- rare in the
   repository is not rare in real applications -- not for leaving a
   case unfixed, not for narrowing an optimization, not for deferring
   one. Ask instead whether a plausible program reaches it: mixed
   arithmetic, an overflow into a `LargeInteger`, a cascade, a `super`
   send, a weak collection, a debugger attached. If one can, the case is
   in scope.
3. **Fix it once, where the distinguishing condition lives**, rather than
   enumerating the positions where it happened to show. An enumeration
   invites the next omission.
4. **Do not patch the symptom.** A fix that re-does work to hide a loss
   (a second box, a re-test, a retry) instead of keeping what was known
   is a symptom fix; say so, and look for the mechanism that keeps it.
5. **Special cases may stay special** -- where a case truly differs, it
   gets its own handling, stated with its reason: "its semantics differ",
   "it cannot be reached by any program" (shown, not assumed), or "it is
   rare in real applications". That last one is a reason only when it is
   argued about real Newspeak programs -- what kind of code writes it and
   why that code is uncommon -- never read off the repository's own
   tests, goldens, corpus or benchmarks. Even then rarity may lower a
   case's priority or let it take a slower path; it never makes it wrong.

## The issues the cause touches

A cause rarely has one issue. Before the work is planned, search
`docs/issues/` -- open and closed, by the mechanism's names, not only the
finding's words -- for every issue the same cause produces or the fix
changes:

- **An issue with the same cause** -- another shape of it, a cost it
  brings, a workaround it forced -- is fixed by the same work, in the same
  branch, and closed in the commit that fixes it, with its `### Resolution`
  and `### Rationale` (`filing-an-issue`). It is not left open because the
  plan was written around a different issue's title.
- **An issue the fix only refines or prepares** -- a profile that would
  sharpen a budget, a later stage that would use the mechanism -- stays
  open, but gets what the work learned and what it now needs added to its
  body in the same branch.
- **An issue the fix makes wrong** -- a proposal the new mechanism
  replaces, a measurement it explains differently -- is corrected in the
  same branch: its body says what is now known, never erased.

The plan and the pull request name each issue and which of the three it
is. Decided with the user on 2026-12-08, when splitting at a fast path's
merge turned out to be the cause behind issues 53 and 75 and to need a
count issue 47 had not yet planned.

## In practice

| Situation | What to do |
|---|---|
| A fix's cause is behind several open issues | Fix and close every issue with that cause in the same branch; add to those it only refines (above) |
| A review names one node or site | Ask which mechanism lost what, and where else that mechanism runs; fix the mechanism |
| An implementer reports a case "no source program produces" | Accept only with the reason it cannot be produced (a compiler guarantee, asserted); otherwise handle it |
| A planned optimization turns out to reach only rare shapes | Look for the general form of the same loss before shrinking or dropping it |
| A measurement shows no gain on the benchmarks | State the measurement's scope; it says nothing about programs it did not contain |
| A narrow fix is cheaper now | Effort is not a criterion (`docs/design/README.md`, "Principles"); judge the finished system |

## Common mistakes

- **Scoping by the test suite.** The goldens pin behaviour; they do not
  bound which programs exist.
- **A fix per finding.** Three findings that are one cause in three
  shapes get the cause fixed (`CLAUDE.md`, on review rounds).
- **Deferring with "no benchmark shows it".** Defer only for a reason
  about the design, and record it in an issue (`filing-an-issue`).
