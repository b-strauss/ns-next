---
title: "A method body's keyed copies are searched linearly"
kind: performance
areas: [jit, memory]
priority: P3
status: open
opened: 2026-11-06
origin: "Road step 9's second stage, speculation, 2026-11-06, none a wrong answer"
---

### What is slow or unexplained

*Costs*: a method body's keyed copies are searched linearly at a push
and at a call past the rows (O(keys));
`Heap::machine_frame_receiver_and_current_class` repeats its neighbour's
read of the frame words.

### Where

`JitSlot::copies`; `Heap::machine_frame_receiver_and_current_class`.
