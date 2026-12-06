---
title: "3.5 ms of the precompiled shipped code's gain lie outside the boot"
kind: investigation
areas: [interpreter, library]
priority: P3
status: open
opened: 2026-10-14
origin: "Noted 2026-10-14."
---

### What is slow or unexplained

Embedding the shipped modules' compiled code shortened the boot by 12.0 ms and a hello program's whole process by 15.5 ms. The 3.5 ms difference falls outside what the marks cover, and its cause is not established.

### Measurement

Boot 13.6 ms to 1.6 ms, the summed medians of temporary marks; a hello program's whole process 20.8 ms to 5.2 ms, median of 40; release, the measuring workstation, Windows 11. One build per side, one program and one machine were measured.

### Proposal or hypotheses

Marks around what precedes `bootstrap_with` and follows the platform's `build` -- the process start, reading the program, the run, the exit -- would place it.

### Where

[execution.md](../design/execution.md), "What the precompiled shipped code moved".
