---
title: "Most Markdown prose is not held to 80 columns"
kind: enhancement
areas: [tooling]
priority: P3
status: open
opened: 2026-12-27
origin: "Asked by the user on 2026-12-27, on the branch feature/standing-frames; the user ordered it for after that branch"
related: [451]
---

### Motivation

Lines of prose longer than 80 columns keep coming back, mostly where words are
added in the middle of a paragraph. `cargo xtask issues --check` refuses them in
the issues, `docs/OPEN-WORK.md` and `docs/ROADMAP.md` only, and a commit that
changes only Markdown runs no gate at all.

A rough count on 2026-12-27 -- lines outside fences, tables and lines with a
link left out -- found about 790 in `docs/design/`, 115 in `docs/PROGRESS.md`,
76 in `docs/spec/`, 73 in `CLAUDE.md`, 31 in `.claude/skills/` and 20 in
`README.md`.

### Proposal

1. `cargo xtask wrap`, a formatter of our own. It wraps again only a paragraph,
   list item or quote that holds a line that is too long, and leaves the rest
   byte for byte: tables, code blocks, headings, front matter, the book's rule
   lines and generated regions, a line that is one long link, each file's line
   endings. It keeps its result only where the Markdown still reads the same,
   parsed before and after with `pulldown-cmark`, which xtask has already: a `-`
   or `1.` at the start of a line would begin a list. A second run changes
   nothing, and its time is linear in the file.
2. The commit gate runs it over the changed Markdown files, as it runs `cargo
   fmt`, and is run for a commit that changes only Markdown too: it chooses its
   steps by the changed files already (`xtask/src/commit_choice.rs`), and for
   such a commit takes the wrapping, `cargo xtask spec` and the check of the
   issues, a matter of seconds. `CLAUDE.md`'s "every commit that changes more
   than Markdown" changes with it.
3. The check of the issue files covers every living document. On GitHub it only
   checks, and runs for a pull request that changes only Markdown too, which
   `tests.yml` leaves out today.

A Git hook was weighed and dropped (the user, 2026-12-27): it cannot be
forgotten, but every clone has to switch it on, and it has to deal with files
staged in part and with an xtask in use. A gate forgotten shows on GitHub.

Finished plans under `docs/superpowers/plans/`, the texts under
`docs/references/`, test inputs and what comes from elsewhere (`prior-art/`,
`corpus/`, `THIRD-PARTY-NOTICES.md`) are left alone. The long lines there are
now are wrapped once, in a commit of its own, after `CLAUDE.md` is rebuilt
([issue 451](0451-claude-md-is-too-long-to-be-read-as-rules.md)), so that no
text is wrapped that is about to go.

### Prior art

Prettier wraps prose (`proseWrap: always`), but writes tables, lists and
emphasis in a style of its own as well, which would change most documents once,
and it needs Node, which the repository does not.

### Where

`xtask/src/issues.rs` (`could_be_wrapped`, `check_wrapped`,
`WRAPPED_DOCUMENTS`); `xtask/src/main.rs`; `xtask/src/commit_choice.rs`;
`.github/workflows/`; `CLAUDE.md` and `docs/design/README.md` ("Gates");
`docs/issues/TEMPLATE.md`.
