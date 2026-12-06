---
title: "A running world's image is trusted: no dataflow check lets it be untrusted input"
kind: enhancement
areas: [image]
priority: P2
status: open
opened: 2026-10-12
origin: "2026-10-12."
---

### Motivation

**A running world's image is trusted** (2026-10-12): a snapshot may hold frames
of shipped code whose registers hold the kernel, a module instance or an
`Activation`, and a crafted frame could pass one to the program's code, so such
an image is loaded only when its host decides to. A check over each body's
dataflow, which would let it be untrusted input like a started image, is
undesigned. [image-format.md](../design/image-format.md), "Shipped names".

### Where

- [image-format.md](../design/image-format.md), "Shipped names"
