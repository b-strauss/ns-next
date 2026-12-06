---
title: "A module on another drive or share than its project is refused"
kind: design-question
areas: [tooling, image]
priority: P2
status: open
opened: 2026-11-19
origin: "Found on 2026-11-19, while building module identity"
---

### The question

**A module on another drive or share than its project is refused** (found on
2026-11-19, while building module identity): a module's identity is its path
relative to the project ([modules.md](../design/modules.md), decision 1), and a
file on another Windows drive or UNC share has none, so `program::read_program`
refuses it before anything runs ([image-format.md](../design/image-format.md),
"Packaging"; `crates/ns-cli/src/program.rs`,
`a_module_on_another_drive_has_no_path_in_the_project`). `run-corpus` copies
each corpus module into its scratch directory beside the generated project for
that reason.

### Options

Open is whether such a module needs a representation or whether the refusal is
the rule:

- an absolute path, which an image would carry as the building machine's
  directory decision 10 keeps out of it;
- a name of the drive relative to something else;
- the refusal as the rule.

### What decides it

That is decision 1's to settle with the user
([modules.md](../design/modules.md)).

### Where

- `crates/ns-cli/src/program.rs`, `program::read_program`,
  `a_module_on_another_drive_has_no_path_in_the_project`
- [modules.md](../design/modules.md), decisions 1 and 10
- [image-format.md](../design/image-format.md), "Packaging"
