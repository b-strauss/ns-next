---
title: "`MachineWords::fence`'s unit test tests nothing"
kind: code-quality
areas: [memory]
priority: P3
status: open
opened: 2026-11-11
origin: "The reviews of the debugger's stage 1, 2026-11-11 (\"none of them a wrong outcome\")."
---

### What to do

*A fence that tests nothing*: the unit test `fetch_or_and_fetch_and_change_bits_and_answer_the_previous_value` (`heap/machine_words.rs`) calls `MachineWords::fence` after joining the writer thread, whose join already orders its write.

### Where

- `heap/machine_words.rs`
- `MachineWords::fence`
