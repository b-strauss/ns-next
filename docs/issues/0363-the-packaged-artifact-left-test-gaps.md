---
title: "The packaged artifact left test gaps"
kind: missing-test
areas: [image, tooling]
priority: P3
status: open
opened: 2026-09-30
origin: "Noted 2026-09-30, the packaged artifact."
---

### What to do

- [ ] The refusal of a module set of which only some carry source
  (`modules::encode_modules`).
- [ ] A back-reference into an earlier tree, or a child shared between trees, in
  the mixin forest.
- [ ] A load of an empty mixin table, which answers `ModuleCountMismatch` 1
  against 0.
- [ ] The version word in `image_corruptions.rs`'s corruption sweep.
- [ ] `load --print-source` of an image `image::snapshot` wrote.
- [ ] `run-corpus` refusing a row whose `send` is not unary.
- [ ] `a_module_shadowed_by_an_object_member_is_refused`
  (`crates/ns-cli/tests/run.rs`) asserts an empty stdout although its root has
  no initializer that could print.
- [ ] `two_modules_draw_the_same_identity_hashes_under_run_and_load`'s comment
  claims it pins module order, which a review judged its fixture probably cannot
  tell apart from a load that merely draws no new hash.

### Where

`crates/ns-runtime/src/image/`; `crates/ns-cli/tests/`.

### Why

Refusals and paths no test reaches, and two tests that may pass vacuously.
