---
title: "A module shown by reference keeps its first text in the plugin after an install"
kind: bug
areas: [plugin, debugger]
priority: P2
status: open
opened: 2026-11-14
origin: "The reviews of the debugger's stage 4, 2026-11-14 (\"wrong outcomes among them -- a breakpoint a line off, a stop nobody asked for, a frame over an old text\")."
---

### What happens

*A module shown by reference keeps its first text in the plugin*: the plugin keeps a `sourceReference`'s `LightVirtualFile` for the whole session (`NewspeakSources.kt`), while the agent keeps a module's reference across an install that changes its text, so after such an install the frames' lines and columns, counted in the new text, are shown over the editor's old one; the plugin would have to read the text again when it changed -- the agent knows its revision -- and replace the file's content ([debugger.md](../design/debugger.md), "The JetBrains plugin").

### Where

- [debugger.md](../design/debugger.md), "The JetBrains plugin"
- `NewspeakSources.kt`
