---
title: "A program-made symbol an image carries becomes permanent at load"
kind: bug
areas: [image, memory]
priority: P2
status: open
opened: 2026-10-31
origin: "Noted 2026-10-31."
---

### What happens

The decoder interns every text of an image's symbol table, so a symbol a program made, which takes no number and dies with its object, takes a number for good once an image carrying it is loaded, bounded by the images loaded.

### What should happen

It stays weak. Making it weak there would need the decoder's first pass to tell a symbol record's text from a text the code names.

### Where

`crates/ns-runtime/src/image/decode.rs`; `heap/symbols.rs`; [memory.md](../design/memory.md), "Weak references", "A program-made symbol takes no number and dies with its object".
