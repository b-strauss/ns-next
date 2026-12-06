---
title: "A `String` outside Latin-1 takes four bytes a code point"
kind: performance
areas: [memory, library]
priority: P3
status: open
opened: 2026-10-12
origin: "Noted with the user on 2026-10-12."
---

### What is slow or unexplained

**A two-byte string width.** A `String` outside Latin-1 takes four bytes a code point, where Python's PEP 393 keeps a two-byte width for the Basic Multilingual Plane; the width is canonical and private, so a third one would change no program, only the memory of non-Latin text (noted with the user on 2026-10-12). [object-model.md](../design/object-model.md), "Strings have two widths".

### Where

- [object-model.md](../design/object-model.md), "Strings have two widths"
