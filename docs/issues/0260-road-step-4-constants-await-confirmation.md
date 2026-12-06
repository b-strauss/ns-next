---
title: "Road step 4's constants await the user's confirmation"
kind: design-question
areas: [memory]
priority: P3
status: open
opened: 2026-10-04
origin: "Road step 4, generations, 2026-10-04"
---

### The question

**Road step 4's constants chosen by its plan await the user's
confirmation**, each one line to change and none measured on its own.

### Options

The constants as chosen, each to be confirmed or changed:

- eden's 512 KiB reserve (`EDEN_RESERVE`), the scavenge threshold of
  7.5 MiB it leaves;
- an allocation that finds eden spent going old, born remembered;
- 264 bytes of slack in every nursery region (`REGION_SLACK`);
- the old space's first 256 KiB committed past the nursery, which is
  committed whole;
- a scavenge leaving resolved futures to the full collection;
- the remembered set's verification under `NS_NEXT_STRESS_SCAVENGE` only.

### What decides it

The user's confirmation. The measurement found nothing for or against
the reserve or the 32 KiB large-object limit.

### Where

- [memory.md](../design/memory.md), "Generations"
