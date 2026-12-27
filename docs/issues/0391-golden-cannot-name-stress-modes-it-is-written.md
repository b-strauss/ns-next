---
title: "A golden cannot name the stress modes it is written for"
kind: enhancement
areas: [tooling]
priority: P3
status: open
opened: 2026-11-08
origin: "2026-11-08."
related: [457]
---

### Motivation

**A golden cannot name the stress modes it is written for** (2026-11-08). Only a
directory binds a mode today: every golden under `goldens/runtime/optimizer/`
runs a second time in a debug build as `golden::optimizer::<name>` with
`NS_NEXT_STRESS_OPTIMIZE_EARLY=1` ([README.md](../design/README.md), "The
goldens"); every other mode reaches a golden only through the stress runs of a
pull request and of the night.

### Proposal

A golden written for a mode -- an exit inside an inlined scope for
`FORCE_DEOPTS`, a freed copy for `DISCARD_OPTIMIZED`, a moved frame for
`MOVE_OBJECTS` -- should say so in its `.toml` (a key such as `stress_modes =
["FORCE_DEOPTS", "DISCARD_OPTIMIZED"]`), and the default suite in a debug build
should run it under each mode it names, so that a defect in the very scenario it
pins is found at the commit, not at the batch's end, and which golden pins which
mode is recorded rather than left to comments. It adds to the `stress` gate's
run of every golden under every mode, never replaces it: most defects the modes
found were in code not written with that mode in mind (24 `fix:` commits name a
mode, a lower bound, since a defect found during a feature is fixed in its own
commit). There is no opt-out key: a golden's outcome is the same under every
mode, and a mode that makes its scenario impossible still checks its output. The
directory rule then goes: each of the 33 goldens under
`goldens/runtime/optimizer/` names `OPTIMIZE_EARLY` (several also `FORCE_DEOPTS`
or `DISCARD_OPTIMIZED`), `crates/ns-cli/tests/run_goldens.rs` drops its prefix
test, and a test holds every golden under that directory to naming
`OPTIMIZE_EARLY`, so that a new one cannot lose the run by forgetting the key.

### Where

- [README.md](../design/README.md), "The goldens"
- `goldens/runtime/optimizer/`
- `golden::optimizer::<name>`
- `.toml`
- `crates/ns-cli/tests/run_goldens.rs`
