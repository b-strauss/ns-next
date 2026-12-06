---
title: "A golden's `.toml` records trailing spaces in `stdout` an editor could strip"
kind: code-quality
areas: [tooling]
priority: P3
status: open
opened: 2026-12-06
origin: "Listed in `docs/OPEN-WORK.md`, \"Goldens and documentation\", without a date or source."
---

### What to do

`goldens/language/slot/accessor/spec_6_3_3_a_lazy_slot_is_initialized_on_first_use.toml`
records trailing spaces in `stdout` that an editor could strip silently.

Checked 2026-12-06: still open -- the `stdout` line `before: ` ends in a space.

### Where

- `goldens/language/slot/accessor/spec_6_3_3_a_lazy_slot_is_initialized_on_first_use.toml`
