---
title: "An image records no script: `build` takes no `--script`"
kind: enhancement
areas: [image, tooling]
priority: P3
status: open
opened: 2026-10-05
origin: "Noted 2026-10-05."
---

### Motivation

**A script recorded into an image.** `ns-next build` takes no `--script`: it sends no `main:args:`, and `load` takes only the arguments after `--`. Recording a project's script, or its `scripts`, so that `load --script` could start an image with them would need a section of the image format of its own. Noted 2026-10-05. [image-format.md](../design/image-format.md), "Packaging".

### Where

- [image-format.md](../design/image-format.md), "Packaging"
