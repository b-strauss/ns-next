# An issue's file

What an issue's file under `docs/issues/` holds and in which form: its
name, its header, the headings of its body and the section that closes
it. The skill `filing-an-issue` (`.claude/skills/filing-an-issue/SKILL.md`)
says when an issue is filed, worked on and closed; the index of the open
ones is [README.md](README.md).

## The name and the header

`<four digits>-<slug>.md`, the number the highest one plus one, never
used twice -- a closed issue's file stays, with its decisions -- and the
slug the title's words in lowercase, joined by hyphens. An issue is
referred to as "issue 42", linked as `[issue 42](0042-<slug>.md)`.

```markdown
---
title: "A `Float`'s floored `\\\\` can answer the divisor itself"
kind: bug
wrong-output: true
areas: [library]
priority: P1
status: open
opened: 2026-10-11
origin: "Review of the numbers sub-project, 2026-10-11"
related: [137]
---

### What happens
…
```

The header's fields stand in this order, one a line:

- `title` -- the state of things, present tense, double-quoted, `\"` and
  `\\` its only escapes;
- `kind` -- one of `bug`, `spec-deviation`, `missing-test`,
  `code-quality`, `performance`, `investigation`, `enhancement`,
  `documentation`, `specification`, `design-question`, `research`;
- `wrong-output: true` -- only beside `kind: bug`, when a correct program
  gets a wrong result silently;
- `areas` -- one or more of `syntax`, `compiler`, `interpreter`, `jit`,
  `memory`, `image`, `debugger`, `devtool`, `library`, `analyzer`,
  `plugin`, `tooling`;
- `priority` -- by what it does, never by how rarely: `P1` a valid
  program or input gets a wrong result, a crash, an abort or undefined
  behaviour; `P2` wrong or missing without a wrong result; `P3` an
  improvement without a defect;
- `status` -- `open` or `closed`, and for a closed issue `closed`, its
  date, no earlier than `opened`, and `resolution`, double-quoted, what
  closed it;
- `opened` -- the date it was found, or the earliest date its origin
  bounds it by, `YYYY-MM-DD`, a date the calendar has;
- `origin` -- double-quoted, where it was found: the review, measurement
  or design discussion, its date, the branch;
- `related` -- optional, the numbers of other issues, each of which
  names this one back in its own `related`.

## The body

The body's headings, each `###`, by kind, in the row's order and none
twice, then for a closed issue `### Resolution` and `### Rationale`
(below); a heading whose section would say nothing is left out:

| Kind | Headings |
|---|---|
| `bug` | What happens · What should happen · Program that shows it · Where |
| `spec-deviation` | What the specification says · What ns-next does · Program that shows it · Where |
| `performance`, `investigation` | What is slow or unexplained · Measurement · Proposal or hypotheses · Where |
| `enhancement` | Motivation · Proposal · Prior art · Where |
| `design-question` | The question · Options · What decides it · Where |
| `research` | The direction · Options and prior art · Where |
| `missing-test`, `code-quality`, `documentation`, `specification` | What to do · Where · Why |

The body's prose and list items are wrapped at 80 columns, as a terminal
or a diff shows the file; a heading, a table row, a code block and a line
that is one word -- a long link or path -- stay as they are.
`docs/OPEN-WORK.md` and `docs/ROADMAP.md`, read beside the issues, are
wrapped the same way.

`cargo xtask issues` writes the index into [README.md](README.md); the
commit gate's step `issues` checks every header, the body's headings and
width, that no number names two files, every link to an issue from
`CLAUDE.md` and the documents under `docs/` -- the design documents, the
specification and the runtime comparison among them -- and every path to
one in a tracked file, that an `Open:` paragraph begins after a blank
line and names only open issues, that some document beside the issues
names each open one, and that the index is current.

## The resolution and its rationale

A closed issue ends with two sections, after every heading of its kind,
written in the commit that closes it: `### Resolution`, what the
solution is, then `### Rationale`, why it is that one. The header's
`resolution` is the one line a reader skimming the files sees; the two
sections are the solution as it stood the day the issue closed, so that
they still read right when the code has moved on.

`### Resolution` says:

- what was built, fixed or decided, and how -- the mechanism in a few
  sentences, the functions and files it lives in, the rules of the
  specification it changed;
- what was measured, with its numbers and the protocol, or the tests
  that pin it;
- the branch and, once known, the pull request and the commits;
- what it leaves open, each piece as the issue it was filed as, and the
  design section that now describes the mechanism.

`### Rationale` says why:

- why this solution and not the others weighed -- each option rejected
  and what decided against it, the prior art it follows or departs from;
- where it departs from the issue's proposal or hypotheses, and why;
- the user's decisions it rests on, with their dates and the reasons
  given;
- for a `design-question`, why the chosen option won -- what the
  section "What decides it" named as the criteria, the question's terms
  before it was answered, applied to the options.

An issue closed for no work -- "won't fix", a duplicate, a question the
user answered -- says what was concluded in the one and why in the
other, as long as that takes. `cargo xtask issues --check` refuses a
closed issue without either section, or with either empty or out of
order, a heading after them, and an open issue with either.

## A new issue to copy

```markdown
---
title: "<the state of things, present tense>"
kind: <kind>
areas: [<area>]
priority: <P1, P2 or P3>
status: open
opened: <YYYY-MM-DD>
origin: "<where it was found, its date, the branch>"
---

### <the kind's first heading>

…

### Where

…
```

Closing it adds, below `status: closed`, `closed:` and `resolution:`,
and at its end:

```markdown
### Resolution

…

### Rationale

…
```
