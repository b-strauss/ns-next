---
title: "Road step 4's constants await the user's confirmation"
kind: design-question
areas: [memory]
priority: P3
status: closed
opened: 2026-10-04
closed: 2026-12-06
resolution: "Confirmed by the user as chosen, all six, on 2026-12-06"
origin: "Road step 4, generations, 2026-10-04"
---

### The question

**Road step 4's constants chosen by its plan await the user's confirmation**,
each one line to change and none measured on its own.

### Options

The constants as chosen, each to be confirmed or changed:

- eden's 512 KiB reserve (`EDEN_RESERVE`), the scavenge threshold of 7.5 MiB it
  leaves;
- an allocation that finds eden spent going old, born remembered;
- 264 bytes of slack in every nursery region (`REGION_SLACK`);
- the old space's first 256 KiB committed past the nursery, which is committed
  whole;
- a scavenge leaving resolved futures to the full collection;
- the remembered set's verification under `NS_NEXT_STRESS_SCAVENGE` only.

### What decides it

The user's confirmation. The measurement found nothing for or against the
reserve or the 32 KiB large-object limit.

The user confirmed all six constants as chosen on 2026-12-06. A change
to one is a measurement's to argue for, such as eden's first touch
([issue 258](0258-eden-first-touch-costs-short-allocating-programs-1.md)).

### Where

- [memory.md](../design/memory.md), "Generations"

### Resolution

The user confirmed all six constants as chosen on 2026-12-06. Nothing
changed in the code:

- eden's 512 KiB reserve;
- an allocation that finds eden spent going old, born remembered;
- the 264 bytes of slack in every nursery region;
- the old space's first 256 KiB committed past the nursery;
- a scavenge leaving resolved futures to the full collection;
- the remembered set's verification under `NS_NEXT_STRESS_SCAVENGE`
  only.

A change to one of them is a measurement's to argue for, as issue 258,
eden's first touch, does. [memory.md](../design/memory.md),
"Generations", describes them.

### Rationale

The user confirmed the constants as chosen. Road step 4's measurement
found nothing for or against the reserve or the 32 KiB large-object
limit, and none of the six had been measured on its own, so there was
no reading to move one. Changing one is left to a measurement that
argues for it.
