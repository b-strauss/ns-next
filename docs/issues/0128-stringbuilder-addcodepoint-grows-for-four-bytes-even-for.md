---
title: "`StringBuilder>>addCodePoint:` grows for four bytes even for ASCII"
kind: performance
areas: [library]
priority: P3
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13."
---

### What is slow or unexplained

**`StringBuilder>>addCodePoint:` grows for four bytes even for ASCII.** It reserves a code point's longest encoding before it writes, so a builder whose data are full grows one append early. A builder costs at most one early growth; noted 2026-10-13. [core-library.md](../design/core-library.md), "`StringBuilder`".

### Where

- [core-library.md](../design/core-library.md), "`StringBuilder`"
