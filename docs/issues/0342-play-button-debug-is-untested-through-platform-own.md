---
title: "The play button's Debug is untested through the platform's own launcher"
kind: missing-test
areas: [plugin]
priority: P3
status: open
opened: 2026-11-15
origin: "Noted 2026-11-15, with the debugger's IDE fixes."
---

### What to do

A check under `runIde` -- Debug from the play button stopping at a line
breakpoint -- recorded in [editor-support.md](../design/editor-support.md)
beside the earlier ones, or a test that runs the platform's launcher with a
stand-in runner.

### Where

`NewspeakRunAction`; `NewspeakRunLineMarkerContributorTest`.

### Why

`NewspeakRunAction` starts a configuration through
`ProgramRunnerUtil.executeConfiguration`, and its test replaces that launcher
with a recording one, so that it shows the Debug executor and the configuration
Run starts handed over but not that the platform then starts the debug session;
no `runIde` check of the button's Debug is recorded either.
