---
title: "A body has no link to the declaration text that compiled it"
kind: enhancement
areas: [image, library]
priority: P2
status: open
opened: 2026-10-19
origin: "2026-10-19."
related: [188]
---

### Motivation

**A body's link to its declaration text** (2026-10-19), so that an image carries
the text of code an older version runs, with the activation mirror that reads
it. A closure or a frame of a method an install replaced or removed runs its old
body after a load, but the image carries only the texts of the declarations'
current versions, and nothing links a body to the text of the version that
compiled it; in the live heap the superseded version keeps its text only while
something holds it or a closure, frame or activation runs code compiled in it.
Nothing asks a body for its text yet -- a method mirror reads the current
version's methods -- so the link, and an image carrying the old text it names,
come with the activation mirror ([issue
188](0188-no-mirror-reaches-an-activation-or-a-thread.md)).
[liveness-and-reflection.md](../design/liveness-and-reflection.md), "Edited
programs in images"; [image-format.md](../design/image-format.md), "Edited
programs in the image".

### Where

- [liveness-and-reflection.md](../design/liveness-and-reflection.md), "Edited
  programs in images"
- [image-format.md](../design/image-format.md), "Edited programs in the image"
