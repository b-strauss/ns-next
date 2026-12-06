---
title: "No CI build makes the language server's other five `bin/<os>-<arch>/` binaries"
kind: enhancement
areas: [tooling, plugin]
priority: P3
status: open
opened: 2026-09-28
origin: "From `editor-support.md`, \"Planned later\". In `docs/OPEN-WORK.md` at the latest since `192716cd` (2026-09-28)."
---

### Motivation

**More platforms**: the plugin's build bundles the language server for the
platform it runs on; `ServerBinaryLocator.kt` looks the others up in
`bin/<os>-<arch>/`, where no build puts them. The workflows under
`.github/workflows/` -- `tests.yml` and the others -- build and test the
workspace, but none builds those five binaries.

### Proposal

**More platforms.** A CI build producing the other five binaries into
`bin/<os>-<arch>/`, beside the workflows under `.github/workflows/`.

### Where

- `bin/<os>-<arch>/`
- `.github/workflows/tests.yml`
- `ServerBinaryLocator.kt`
