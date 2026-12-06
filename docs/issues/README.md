# Issues

Everything ns-next still has to do lives here, one file an issue:
defects and gaps, deviations from the specification, missing tests,
cleanups, planned work, investigations of measurements, open design
questions and research directions. [OPEN-WORK.md](../OPEN-WORK.md) says
what comes next, [ROADMAP.md](../ROADMAP.md) the order of the large
steps, and each design document names the open issues of its mechanism
in an `Open:` paragraph. The skill `filing-an-issue`
(`.claude/skills/filing-an-issue/SKILL.md`) says how an issue is filed,
worked on and closed.

## An issue's file

`<four digits>-<slug>.md`, the number the highest one plus one, never
used twice -- a closed issue's file stays, with its decisions -- and the
slug the title's words in lowercase, joined by hyphens. An issue is
referred to as "issue 42", linked as `[issue 42](0042-<slug>.md)`.

```markdown
---
title: "A `Float`'s floored `\` can answer the divisor itself"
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
  `\` its only escapes;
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
  date, and `resolution`, double-quoted, what closed it;
- `opened` -- the date it was found, `YYYY-MM-DD`;
- `origin` -- double-quoted, where it was found: the review, measurement
  or design discussion, its date, the branch;
- `related` -- optional, the numbers of other issues.

The body's headings, each `###`, by kind:

| Kind | Headings |
|---|---|
| `bug` | What happens · What should happen · Program that shows it · Where |
| `spec-deviation` | What the specification says · What ns-next does · Program that shows it · Where |
| `performance`, `investigation` | What is slow or unexplained · Measurement · Proposal or hypotheses · Where |
| `enhancement` | Motivation · Proposal · Prior art · Where |
| `design-question` | The question · Options · What decides it · Where |
| `research` | The direction · Options and prior art · Where |
| `missing-test`, `code-quality`, `documentation`, `specification` | What to do · Where · Why |

`cargo xtask issues` writes the index below; the commit gate's step
`issues` checks every header, that no number names two files, every
link to an issue, that an `Open:` paragraph names only open issues and
that some document beside the issues names each open one, and that the
index is current.

## Open issues

<!-- index -->
| # | Title | Kind | Areas | Priority |
|---|---|---|---|---|
| [6](0006-resolver-limit-of-1-024-clauses-has-no.md) | The resolver's limit of 1,024 `<:` clauses has no rule in the language chapters | specification | compiler | P2 |
| [4](0004-grammar-peg-stands-in-text-blocks-no-test.md) | The grammar's PEG stands in `text` blocks no test holds to the parser | specification | syntax, tooling | P3 |
| [5](0005-libtest-mimic-trial-cannot-name-rule-of-book.md) | A `libtest-mimic` trial cannot name a rule of the book | specification | tooling, image | P3 |
| [7](0007-book-has-no-chapter-on-core-library.md) | The book has no chapter on the core library | specification | library | P3 |
| [8](0008-many-vm-invariants-bundle-several-clauses-under-one.md) | Many VM invariants bundle several clauses under one identifier | specification | tooling | P3 |
<!-- end index -->
