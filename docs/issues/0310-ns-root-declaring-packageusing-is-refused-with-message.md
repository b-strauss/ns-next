---
title: "A `.ns` root declaring `packageUsing:` is refused with the message meant for a factory that takes the platform"
kind: bug
areas: [tooling]
priority: P2
status: open
opened: 2026-12-06
origin: "Undated in the open work, where it stands at the latest since `7c98d956` (2026-09-30, \"docs: one artifact packaged before main:args:, and projects with a manifest\")."
---

### What happens

A `.ns` root declaring `packageUsing:` is refused with the message meant for a factory that takes the platform ("a program started from a source file is instantiated with `new` -- the platform arrives as `main:args:`'s first argument"); no test takes that branch.

### What should happen

A message pointing at a project file.

### Where

`crates/ns-cli/src/program.rs`, `instantiate_application`.
