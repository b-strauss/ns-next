---
title: "The editor's IDE path has no automated test"
kind: missing-test
areas: [plugin, analyzer]
priority: P3
status: open
opened: 2026-10-04
origin: "Undated in the open work, where it stands at the latest since `348c02c7` (2026-10-04, \"docs: the value-class check's bound stated as polynomial, the runIde check worded alike, the chain test in formatdoc\")."
---

### What to do

- [ ] The IDE path, checked by hand under `runIde`: folding, with the `(...)`
  placeholder in the editor's font, and the structure view's tree, navigation,
  breadcrumbs, sticky lines, its icons in light and dark themes, the hovers on a
  row's text and on its icon (the same), first open against a running server,
  the module's play button and the context menu's Run against a running server
  (the daemon restarted by the answer), and a run configuration starting
  `ns-next`.
- [ ] `dump-tokens` on an unreadable file.
- [ ] A block comment over a whole-line selection.
- [ ] TODO markers through the project-wide index.

### Where

`editors/jetbrains/`; `crates/ns-analyzer/`;
[editor-support.md](../design/editor-support.md), "Known gaps".

### Why

Checked by hand only.
