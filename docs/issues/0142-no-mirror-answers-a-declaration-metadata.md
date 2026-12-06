---
title: "No mirror answers a declaration's metadata"
kind: spec-deviation
areas: [library, image]
priority: P2
status: open
opened: 2026-10-18
origin: "Two OPEN-WORK items of the same section say this -- \"Metadata through the mirrors\" (after `metadata.rs`'s `metadata_of`, `modules.md` decision 6) and \"Metadata through mirrors\" (2026-10-18) -- merged into one issue."
---

### What the specification says

§4.3 "Metadata" (`newspeak-spec.pdf` p. 21): "Metadata comments are available at
runtime via mirrors. *This means that they are available at runtime iff the
platform supports mirrors. Reflective applications have full access to all
metadata. Non-reflective applications are not burdened by it at runtime*."

### What ns-next does

**Metadata through the mirrors** (§4.3: metadata "are available at runtime via
mirrors"): `ns-syntax` collects every metadata comment by its §4.3 target
(`metadata.rs`'s `metadata_of`; [modules.md](../design/modules.md), decision 6),
and only `:module:` is read; a class, method and slot mirror are to answer
theirs. Open is what an image written without source answers, since Primordial
Soup parses metadata from the source on demand
(`prior-art/primordialsoup/newspeak/Mirrors.ns:758, 1216-1223`). Two targets the
collection does not tell yet, which a mirror answering them must: a metadata
comment after a pattern's return type or its where-clause gets no target at all,
and a return statement's metadata is an `Expression` target, not told apart from
its expression's.

**Metadata through mirrors** (2026-10-18): §4.3 makes metadata comments, `(*:id:
... *)`, "available at runtime via mirrors" (`newspeak-spec.pdf` p. 21), as
Primordial Soup's mirrors answer `metadata` (`Mirrors.ns:758`, `:849`, `:1233`,
`:1269`). The parser attaches every comment to its node; nothing carries one
past the front end, so a mixin, a method and a slot would have to keep theirs,
and an image carry them.

### Where

- [modules.md](../design/modules.md)
- `metadata.rs`
- `prior-art/primordialsoup/newspeak/Mirrors.ns:758, 1216-1223`
- `Mirrors.ns:758`
