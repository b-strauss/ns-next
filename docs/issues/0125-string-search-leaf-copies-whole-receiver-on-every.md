---
title: "`String`'s search leaf copies the whole receiver on every call"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-10-10
origin: "Found by the collections and strings sub-project's review, 2026-10-10."
---

### What is slow or unexplained

**`String`'s search leaf copies the whole receiver on every call.** `search`
(`crates/ns-runtime/src/builtins/text.rs`), behind `indexOf:startingAt:` and
`lastIndexOf:startingAt:`, collects the receiver's code points and the
argument's into two `Vec<u32>` before it compares, so `startsWith:` and
`endsWith:`, which compare one position, still take time and an allocation in
the receiver's size. Comparing the code points in place, in either width, would
remove the copy. Unmeasured; found by the collections and strings sub-project's
review, 2026-10-10. [core-library.md](../design/core-library.md), "What exists".

### Where

- [core-library.md](../design/core-library.md), "What exists"
- `crates/ns-runtime/src/builtins/text.rs`
