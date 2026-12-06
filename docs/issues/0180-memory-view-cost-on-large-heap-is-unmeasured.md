---
title: "The memory view's cost on a large heap is unmeasured"
kind: investigation
areas: [debugger]
priority: P3
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What is slow or unexplained

*The memory view's cost, unmeasured*: every `Instances` and `Referrers` answer walks the whole object space again, a `Referrers` answer more than once -- the referrer walk, then the walks that decide which returned frame objects nothing living refers to -- and the withholding of a closure asks `stack::code_is_shipped` for each closure the walk meets, which searches every registered mixin's members; nothing measures either on a large heap ([debugger.md](../design/debugger.md), "The memory view").

### Where

- [debugger.md](../design/debugger.md), "The memory view"
- `stack::code_is_shipped`
