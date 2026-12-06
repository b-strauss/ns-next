---
title: "Compiling an image's text again for the debugger's metadata grows the interner"
kind: bug
areas: [debugger, image, memory]
priority: P2
status: open
opened: 2026-11-12
origin: "The reviews of the debugger's stage 2, 2026-11-12 (\"none of them a wrong outcome\")."
---

### What happens

*Compiling an image's text again grows the interner*: the metadata's compilation
parses and resolves the module's text, which interns every name in it, local
variables' and those of declarations the image's code never named among them;
for an image, whose text is untrusted input, that grows the thread-local
interner at a stop, against `Symbol::lookup`'s rule that no run grows it
([memory.md](../design/memory.md), "Weak references", "Permanent and
program-made"). The growth is bounded by the text the image carries and the
edits made to it, since a name is interned once; a resolution that probes rather
than interns, or an interner of the debugger's compilation's own, would close it
([debugger.md](../design/debugger.md), "Compiling the metadata again").

### Where

- [memory.md](../design/memory.md), "Weak references", "Permanent and
  program-made"
- [debugger.md](../design/debugger.md), "Compiling the metadata again"
- `Symbol::lookup`
