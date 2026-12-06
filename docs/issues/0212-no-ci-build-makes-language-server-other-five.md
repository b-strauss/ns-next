---
title: "No CI build makes the language server's other five `bin/<os>-<arch>/` binaries"
kind: enhancement
areas: [tooling, plugin]
priority: P3
status: open
opened: 2026-12-06
origin: "From `editor-support.md`, \"Planned later\"."
---

### Motivation

**More platforms**: a CI build for the other five `bin/<os>-<arch>/` binaries of
the language server; the repository has no CI.

Checked 2026-12-06: the item's "the repository has no CI" is stale --
`.github/workflows/tests.yml` and the other workflows exist -- but none builds
the plugin's bundled `bin/<os>-<arch>/` binaries (`ServerBinaryLocator.kt` looks
them up there).

### Proposal

**More platforms.** A CI build producing the other five binaries into
`bin/<os>-<arch>/`, beside the workflows under `.github/workflows/`.

### Where

- `bin/<os>-<arch>/`
- `.github/workflows/tests.yml`
- `ServerBinaryLocator.kt`
