---
title: "A doc comment's prose is not escaped as HTML"
kind: bug
areas: [analyzer, plugin]
priority: P2
status: open
opened: 2026-11-01
origin: "From `editor-support.md`, \"Doc comments\". In `docs/OPEN-WORK.md` at the latest since `b01bccd3` (2026-11-01)."
---

### What happens

**A doc comment's prose is not escaped as HTML.** The hover's Markdown and the
rendered view pass the description and the tags' text on as they are. In
JetBrains, the platform's `DocMarkdownToHtmlConverter` escapes a tag it does not
know -- `<Integer>`, `<selector>`, even `<script>` show as written, in prose and
in the section table's cells, which the core library relies on where it writes a
placeholder outside backticks -- but passes a known HTML tag through: `<b>` is
honoured, and `</td></tr></table>` typed in a comment closes the hover's table
early. Another LSP client may render the raw HTML in the hover's Markdown as it
is.

### What should happen

Escaping `<` and `&` outside code spans in both `hover.rs` and `NewspeakDocTags`
would make prose safe everywhere
([editor-support.md](../design/editor-support.md), "Doc comments").

### Where

- [editor-support.md](../design/editor-support.md), "Doc comments"
- `</td></tr></table>`
- `hover.rs`
