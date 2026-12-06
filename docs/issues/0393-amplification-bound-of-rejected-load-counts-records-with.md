---
title: "The amplification bound of a rejected load counts records with two-byte class tags"
kind: documentation
areas: [image, memory]
priority: P3
status: open
opened: 2026-10-13
origin: "Noted 2026-10-13."
---

### What to do

**The amplification bound of a rejected load counts records with two-byte class
tags.** `decode_value`'s doc comment (`image/decode.rs`) and the table in
[memory.md](../design/memory.md), "The amplification bound of a rejected load",
take a class tag at two bytes, the builtin class tag's size, where every live
tag is five (`CLASS_RECORD`, `CLASS_SHIPPED`); only the byte-array record is
counted at five. The record figures are safe upper bounds, not tight ones: the
smallest metaclass record is 23 bytes, not 17. The peak, 8x in a release build,
is a value's word's either way. Redoing the record figures in both places
together would make them tight. Noted 2026-10-13.

### Where

- [memory.md](../design/memory.md), "The amplification bound of a rejected load"
- `image/decode.rs`
