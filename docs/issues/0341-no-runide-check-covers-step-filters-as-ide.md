---
title: "No `runIde` check covers the step filters as the IDE draws them"
kind: missing-test
areas: [plugin]
priority: P3
status: open
opened: 2026-11-15
origin: "Noted 2026-11-15, with the step filters' settings."
---

### What to do

A `runIde` check of the toggle "Step Into Kernel and Platform Code" in the debug
tool window's ⋮ | Debugger Settings, shown for a Newspeak session and hidden for
another language's, of Newspeak's section on Debugger | Stepping, and of the
page "Newspeak Step Filters": its chooser's tree of the project's and the core
library's files and classes, a node's expansion asking its classes and the speed
search, Add and Remove, and an invalid entry drawn as one.

### Where

`editors/jetbrains/`; [editor-support.md](../design/editor-support.md), "Plugin
testing and gates".

### Why

The tests run the action, the configurables and the chooser's model directly.
