---
title: "`nsNext/instances` of an unknown class answers an empty page"
kind: bug
areas: [debugger]
priority: P2
status: open
opened: 2026-11-17
origin: "The reviews of the debugger's stage 5, 2026-11-17 (\"a stop's reason or text wrong among them\")."
---

### What happens

*Instances of an unknown class*: `nsNext/instances` of a class name no module
declares answers an empty page rather than a refusal
([debugger.md](../design/debugger.md), "The memory view").

### Where

- [debugger.md](../design/debugger.md), "The memory view"
- `nsNext/instances`
