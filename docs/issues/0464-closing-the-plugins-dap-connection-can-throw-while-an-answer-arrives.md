---
title: "Closing the plugin's DAP connection can throw while an answer arrives"
kind: bug
areas: [plugin, debugger]
priority: P2
status: open
opened: 2026-12-30
origin: "A commit gate on feature/standing-frames, 2026-12-30; older than that branch. Filed by the user's decision, 2026-12-31."
related: [283]
---

### What happens

`NewspeakBreakpointTypesTest`'s `testAConditionIsSentAsTheCondition` failed once
in its `tearDown` with a `NoSuchElementException` thrown in `DapClient.ended`,
and passed in every run since.

The likely cause, by reading: `ended` copies the requests still unanswered with
`pending.keys.toList()`. `pending` is a `ConcurrentHashMap`, and Kotlin's
`toList` asks a collection for its size first and for a size of one takes
`iterator().next()`. The reader thread takes a request out of the map as its
answer arrives (`DapClient.answer`). Where that happens between the two, the
iterator is empty and `next` throws.

The exception leaves `ended` after `closed` is set and before the close
listeners are called, so in the IDE a debug session that ends at such a moment
would not learn that its connection closed.

### What should happen

Closing the connection never throws, fails every request still unanswered and
calls every close listener, whatever arrives meanwhile. The map's own iteration
allows removals beside it, so a loop over `pending.keys` without the copy is
enough there. `closeListeners.toList()` below it has the same shape over a
`CopyOnWriteArrayList`, from which `onClose` removes, and wants the same.

### Where

- `editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/debugger/dap/DapClient.kt`:
  `ended`, `answer`, `onClose`
- [debugger.md](../design/debugger.md), "The JetBrains plugin"
