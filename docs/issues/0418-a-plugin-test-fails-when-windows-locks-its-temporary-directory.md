---
title: "A plugin test fails when Windows still locks its temporary directory"
kind: bug
areas: [plugin]
priority: P2
status: closed
opened: 2026-12-08
closed: 2026-12-24
resolution: "Closed on the branch feature/standing-frames: IntelliJ IDEA's bundled Code Provenance plugin ran a process in the first test's directory; the tests' sandboxes leave the plugin out (editor-support.md, \"Build and packaging\")"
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

### Resolution

The holder was neither `ns-next` nor the plugin. The tests run in the
whole IntelliJ IDEA distribution, whose bundled plugin "Code Provenance
by Qodana" (`com.intellij.code.provenance`) starts `chatter.exe observe
--repo=<the project's directory>` a few seconds after the first project
of a JVM opens, and that process starts `git -C <the directory>`. In a
test the directory is the platform's `unitTest_<test>_<id>`, which the
teardown deletes; Windows refused while one of the two had it open. So
the failing test was the first its JVM ran, whichever that was, and
only when it ended before the process did.

It was seen, not concluded: a watcher outside the JVM asked Windows every
few milliseconds which processes had each `unitTest_` directory open
(`NtQueryInformationFile`, `FileProcessIdsUsingFileInformation`, since
the Restart Manager takes no directories). Over the failing runs it
answered `chatter.exe`, a child of the test JVM, and its `git`, and
besides them only the test JVM itself, for one poll; no `ns-next`.

`build.gradle.kts` adds the plugin to `disabledPlugins` of every
`prepareTest…` sandbox, which all the test tasks share; the loaded
plugins differ by that one. `TestSandboxTest` fails without it.

Measured on Windows 11 with 20 busy processes on 24 hardware threads,
each run `gradlew --continue` over `NewspeakEditorTest`,
`debugProcessTest` and `breakpointTypesTest`, each task with `--rerun`:
without the change 4 of 4 runs failed, `breakpointTypesTest` in four and
`debugProcessTest` in three; with it 20 runs in a row passed, and no
`chatter.exe` was started.

The branch is `feature/standing-frames`. `editor-support.md`, "Build and
packaging", describes the tests' IDE.

### Rationale

The process is not ours to end or to wait for, and nothing the plugin or
its tests check needs it, so it is not started: no deletion is tried
again, no time-out is longer and no exception is dropped. The sandbox
already left out another bundled plugin that cannot run in tests, by the
same setting.

Rejected were:

- loading only the plugins the tests name (the platform's
  `idea.load.plugins.id`): it would keep out any other bundled plugin
  that starts a process, but the tests would no longer run beside the
  plugins a user's IDE has, and no other process was seen to hold a
  directory;
- the plugin's registry keys (`code.provenance.chatter.analytics.enabled`):
  they turn off one job of a plugin the tests need nothing of, and a key
  an upgrade renames is ignored without a word;
- disabling it in `runIde`'s sandbox too: that IDE is tried by hand as a
  user has it, and deletes no project directory.

`TestSandboxTest` checks the setting and not the process, whose start is
a matter of seconds and load. It also checks that the distribution still
bundles the plugin, so that one renamed by an upgrade fails there.
