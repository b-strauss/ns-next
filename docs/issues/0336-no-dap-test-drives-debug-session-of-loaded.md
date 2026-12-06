---
title: "No DAP test drives a debug session of a loaded image"
kind: missing-test
areas: [debugger, image]
priority: P3
status: open
opened: 2026-11-26
origin: "Noted 2026-11-26, with the image format."
---

### What to do

A test of `crates/ns-cli/tests/debug_adapter.rs` that drives `ns-next
load --debug` rather than `run`.

### Where

`crates/ns-cli/src/commands/load.rs` (`ModuleName::of_identity`);
`crates/ns-cli/tests/debug_adapter.rs`.

### Why

`ns-next load --debug` names a loaded image's modules by their identity, and
`the_tools_name_a_loaded_module_by_its_identity` holds the names the tools
compute from a loaded module, but no test drives `load`.
