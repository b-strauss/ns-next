---
title: "Release binaries hold the building machine's paths"
kind: bug
areas: [tooling]
priority: P2
status: open
opened: 2026-11-19
origin: "Found on 2026-11-19."
---

### What happens

`target/release/ns-next.exe` holds 29 absolute paths of the build machine, the
user's home directory among them -- the panic locations of the dependencies
under Cargo's registry and of the toolchain's library -- and a debug build some
480; the workspace's own paths are relative.

### What should happen

No path of the building machine. Cargo's `trim-paths` profile setting would
remove them, but is unstable in Cargo 1.100 ("feature `trim-paths` is
required"); `rustc --remap-path-prefix` is stable but takes the machine's own
prefixes, so it belongs to whatever builds a release, not to
`.cargo/config.toml`. Nothing builds a release for distribution yet.

### Where

`Cargo.toml`'s release profile; whatever builds a release.

Design record: [README.md](../design/README.md), "Gates" or a release-build
section.
