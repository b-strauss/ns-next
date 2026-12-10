---
title: "A plugin test fails when Windows still locks its temporary directory"
kind: bug
areas: [plugin]
priority: P2
status: open
opened: 2026-12-08
origin: "The commit gate on branch feature/numbers-unboxed, 2026-12-08; the user sent it here"
---

### What happens

`NewspeakDebugProcessTest.testAProjectThatIsNoNewspeakProjectShowsNoLibrary`
failed once in the commit gate's plugin step on Windows: every assertion
held, and the test died in its teardown with a `FileSystemException`
while deleting its temporary directory, a file in it still locked. The
gate's plugin step run again alone (`cargo xtask gates commit --only
plugin`) passed. Every other test of the run passed.

### What should happen

The test passes on every run: whatever holds a file in its directory --
the `ns-next` it starts to write the core library, a file watcher, the
library's refresh still running -- is ended or released before the
teardown deletes the directory, or the teardown waits for it.

### Where

- `editors/jetbrains/src/test/kotlin/io/github/bstrauss/newspeak/debugger/NewspeakDebugProcessTest.kt`,
  `testAProjectThatIsNoNewspeakProjectShowsNoLibrary`
- `editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/library/`
  (`NewspeakCoreLibrary`, the refresh and the store)
