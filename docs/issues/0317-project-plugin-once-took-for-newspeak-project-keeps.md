---
title: "A project the plugin once took for a Newspeak project keeps its core library"
kind: bug
areas: [plugin]
priority: P2
status: open
opened: 2026-11-15
origin: "Noted 2026-11-15."
---

### What happens

`NewspeakCoreLibrary`'s `newspeak` flag is set when the project's files say so,
or when a debug session starts, and never reset: a project whose `newspeak.json`
is deleted, or whose last `.ns` file is removed, shows the library until the IDE
restarts.

### What should happen

The flag would have to be decided again at every refresh.

### Where

`editors/jetbrains/`, `NewspeakCoreLibrary`;
[editor-support.md](../design/editor-support.md), "The core library".
