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

On the branch `feature/lean-grammar`, from 2026-12-11 to 2026-12-14,
the same test failed the same way at least twelve times, always in the
commit gate's plugin step run right after the suite, its teardown's
`FileSystemException` the Windows sharing violation ("the process cannot
access the file because it is being used by another process"). Once it
failed in two runs in a row; the plugin step run alone passed every
time there, with the branch's changes and without them, so it does not
depend on what a commit changes.

A rerun alone does not always pass. On the branch
`feature/standing-frames`, on 2026-12-23, the test failed the same way
seven times: in four commit gates, and then in the plugin step run
alone, which passed at the third rerun after the first gate, at the
second after the second and at the first after the other two. Three more
gates that day passed.

It is not that test's alone. In a commit gate there on 2026-12-24
`NewspeakBreakpointTypesTest.testAPassCountIsSentAsTheHitCondition`
failed with the same sharing violation on its temporary directory; the
plugin step run alone passed at the third rerun.

### What should happen

The test passes on every run: whatever holds a file in its directory --
the `ns-next` it starts to write the core library, a file watcher, the
library's refresh still running -- is ended or released before the
teardown deletes the directory, or the teardown waits for it.

### Where

- `editors/jetbrains/src/test/kotlin/io/github/bstrauss/newspeak/debugger/NewspeakDebugProcessTest.kt`,
  `testAProjectThatIsNoNewspeakProjectShowsNoLibrary`
- `editors/jetbrains/src/test/kotlin/io/github/bstrauss/newspeak/debugger/NewspeakBreakpointTypesTest.kt`,
  `testAPassCountIsSentAsTheHitCondition`
- `editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/library/`
  (`NewspeakCoreLibrary`, the refresh and the store)
