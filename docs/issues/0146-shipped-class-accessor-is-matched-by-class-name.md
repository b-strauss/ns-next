---
title: "A shipped class accessor is matched by class name across the whole module"
kind: investigation
areas: [image, library]
priority: P3
status: open
opened: 2026-10-13
origin: "2026-10-13."
---

### What is slow or unexplained

**A class accessor is matched by class name across the whole module**
(2026-10-13): `interpreter/shipped_world.rs`'s `accessed_classes` lets a private
class be a value when a public class accessor anywhere in its module, at any
depth, answers a class of its name. That is right while every shipped class is
declared directly in its module's root, which a name requires; it is to be
revisited when a shipped module nests a class deeper (the kernel's views and
`StringBuilder` are declared directly in its root; a later module may nest one).
[image-format.md](../design/image-format.md), "Shipped names".

### Where

- [image-format.md](../design/image-format.md), "Shipped names"
- `interpreter/shipped_world.rs`
