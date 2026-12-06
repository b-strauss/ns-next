---
title: "The plugin's structure view keeps a stale tree after a timeout and sends duplicate requests"
kind: bug
areas: [plugin]
priority: P2
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
---

### What happens

After an edit whose request times out, the plugin's structure view keeps its last answer, positions stale until the next one; two views of one file (the tool window and the popup) each send their own request; and a question on the EDT counts against the sixty fast retries.

### Where

`NewspeakStructureViewModel` in the plugin's `structure/NewspeakStructureViewFactory.kt`; [editor-support.md](../design/editor-support.md), "Structure" ("Known behaviours").
