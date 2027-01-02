---
title: "No test checks the accessible words' end after `Reservation::record_failure`"
kind: missing-test
areas: [memory]
priority: P3
status: closed
opened: 2026-10-24
closed: 2026-12-24
resolution: "Closed by the branch feature/standing-frames: a unit test records a failure and reads the accessible suffix's end"
origin: "Noted 2026-10-24, frames as words."
---

### What to do

A test of `ns-memory` that checks the accessible words' end after
`Reservation::record_failure`.

### Where

`crates/ns-memory/src/lib.rs`;
`the_accessible_suffix_grows_and_shrinks_at_its_low_end`.

### Why

No portable test can provoke it; `record` refreshes it with the byte end on
every change to the page map, so only the commit and decommit test pins it.

### Resolution

The unit test `a_recorded_failure_ends_the_suffix` in
`crates/ns-memory/src/lib.rs` commits the last two pages of a reservation,
calls `Reservation::record_failure` for the lower one, and checks that
`accessible_suffix` answers one page of words and that `suffix` refuses a word
more. The accessible words are a suffix since the activation stack, their one
user, grows downwards: they are committed and given back at the reservation's
low end. Built in `4f675792` on the branch `feature/standing-frames`, pull
request 31.

### Rationale

No portable test can make the operating system refuse a commit, which is why the
issue was left open. The test does not try to: it calls `record_failure`, which
every failed call goes through, as the test of the lent byte ranges,
`a_range_recorded_after_a_failure_is_not_lent`, does. So it pins what the
reservation does once a failure is recorded, not that the system's failure
reaches it.
