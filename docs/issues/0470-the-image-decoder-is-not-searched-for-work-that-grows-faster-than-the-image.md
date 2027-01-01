---
title: "The image decoder is not searched for work that grows faster than the image"
kind: performance
areas: [image]
priority: P2
status: open
opened: 2027-01-01
origin: "Two places found by reading while issue 469 was closed, 2027-01-01, branch feature/standing-frames; older than the branch. The user decided the same day that the issue asks for a search of the whole decoder, not for the two places alone"
related: [121, 469]
---

### What is slow or unexplained

An image is untrusted input, and a crafted one can make its load take time that
grows faster than its size. `r[image.bound.linear]` bounds what a refused load
allocates; nothing bounds the time a load takes, and nobody has gone through the
decoder for it. It is no wrong result and no abort, and an honest image does not
notice.

Two places are known, found by reading and not measured. Both spend a name's
whole length at each reference to it. An image stores a name once and refers to
it by a number, so an image of size n can hold a name of n/2 bytes and a number
of references that grows with n: its load costs time quadratic in n.

- `check_member_names` and `slot_accessors` build the setter's name of each
  mutable slot, `format!("{}:", slot.name)`, and intern it, which copies and
  hashes the text again. One name can serve a slot in every row.
- `verify_mixins` formats "method `<selector>`" for every method, for an error
  that is seldom raised, and sorts each row's methods by their texts, which
  compares two long names up to where they differ.

The count of a selector's arguments had the same shape and no longer has it: the
interner counts it once for each text (`Symbol::arity`). Issue 121 is a third
case, of numbers: a `gcd` quadratic in a fraction's length.

### Proposal or hypotheses

Search the whole load for this kind of defect, and fix what is found with the
two places above: everything between an image's first byte and the application's
first instruction, a packaged image's and a started one's alike.

What to look for at each loop, each check and each table:

- work on a whole text, number or array at each reference to it, where the image
  stores it once: a copy, a hash, a comparison, a formatted message;
- a list searched, or a chain or tree walked, once for each record;
- a fixpoint or a pass repeated as often as the image says;
- a check of all pairs of a row's entries.

For each place the search says what it costs in the image's size, and it is
either made linear (a sort's logarithm allowed) or named with the reason it
stays. The result is a list of the places looked at, so that the next search
need not start again. Whether the book then states a bound of a load's time
beside the one of its memory is decided with the result.

For the two known places: a name's setter is made once for each name and kept,
the error's text is built only where the error is raised, and the methods are
checked in an order that compares no texts, if the error stays the same from run
to run.

Each fix has a test that counts work at n and 2n, never time, as
`a_load_reads_a_name_once_for_its_arity_however_often_it_is_named` does.

### Where

- `crates/ns-runtime/src/image/`, the decoder and its checks
- `crates/ns-runtime/src/image/mixins.rs`, `check_member_names`
- `crates/ns-runtime/src/image/decode.rs`, `verify_mixins`
- `crates/ns-runtime/src/mixin.rs`, `slot_accessors`
- [image-format.md](../design/image-format.md), "Verification"
