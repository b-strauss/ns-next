---
title: "The comparison with Java and Python runs only natively, never in containers with PyPy"
kind: design-question
areas: [tooling]
priority: P3
status: open
opened: 2026-11-10
origin: "The three-language comparison, 2026-11-10"
---

### The question

**A comparison in containers** (2026-11-10). The three-language
comparison ran natively on Windows, ns-next, Java and CPython only. A
second mode is open: ns-next, Java, CPython and PyPy each in a
container from a pinned image, kept beside the native mode, so that the
comparison is repeatable on Linux and includes a JIT for Python.

### Options

The gate image (`xtask/docker/Dockerfile`) already has a JDK and
Python 3.14.4 and runs ns-next, Java and Python; what drives the runs
and collects the scores, and how PyPy enters the image, are open.

### What decides it

They are to be decided with the user.

### Where

- [execution.md](../design/execution.md), "Against Java and CPython"
- `xtask/docker/Dockerfile`
