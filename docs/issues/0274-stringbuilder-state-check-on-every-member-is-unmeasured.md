---
title: "`StringBuilder`'s state check on every member is unmeasured"
kind: investigation
areas: [library]
priority: P3
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13."
---

### What is slow or unexplained

Every member that reads a builder's slots sends the private `checkState:` first, `size` and `isEmpty` included, so that a builder an image crafted is refused with an `ArgumentError` (`faa9447a`); what that costs a program that appends in a loop is not measured.

### Where

`Kernel.ns`, `StringBuilder`; [core-library.md](../design/core-library.md), "`StringBuilder`".
