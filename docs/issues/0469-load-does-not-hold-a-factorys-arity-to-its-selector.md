---
title: "Load does not hold a factory's argument count to its selector"
kind: bug
areas: [image]
priority: P2
status: closed
opened: 2027-01-01
closed: 2027-01-01
resolution: "The decoder refuses such a factory, and a heap refuses a hand-built one"
origin: "Re-review of the way from machine code into an interpreted callee, 2027-01-01, branch feature/standing-frames; older than the branch, filed on the user's word"
related: [295, 470]
---

### What happens

The decoder refuses a method record whose argument count is not its selector's
arity (`DecodeError::MethodArityMismatch`) and a send whose count is not
(`DecodeError::SendArityMismatch`). A mixin row's factory it checks against the
limit alone (`check_argument_count`), so an image can carry a factory `ma:` that
takes no argument, and it loads.

No wrong result was found. A decoder made to rename a unary factory to `ma:` ran
4,500 sends of it, each raising the error "factory takes 0, got 1": plain,
without the JIT, and under the stress modes `COMPILE_EARLY`,
`INTERPRET_CALLEES` and `COMPACT_CODE`. What keeps it so is the count made at
run time, and for a call from machine code the miss leaf's refusal before it
counts an entry, so that no cell ever names such a factory.

### What should happen

The decoder refuses the image, as it does for a method, with an error that
names the factory's selector, its arity and the count the row gives.
`r[image.verify.mixin-rows]`, which asks it of each method record alone, asks it
of the factory too, with a test.

### Where

- `crates/ns-runtime/src/image/mixins.rs`, where a row's factory is read
- `crates/ns-runtime/src/image/decode.rs`, `MethodArityMismatch`
- [image-format.md](../design/image-format.md), "Verification"

### Resolution

A row's factory is held to its selector where it is read
(`mixins::read_row`): one of another count is refused with
`DecodeError::FactoryArityMismatch`, which names the selector, its arity and the
count. Every row is read there, a class side's and an obsolete tree's included.
`r[image.verify.mixin-rows]` asks it of the factory as of each method record,
and `r[vm.activation.push-checks-arity]` says that this is what lets machine
code enter a factory's body without counting its arguments.

A host that builds a mixin by hand, through the crate's public types, could
still bring such a factory without an image, and a method filed under a selector
of another count crashed in the same way. A heap refuses both with a panic when
it first names the mixin, and with them a slot's accessor and a primitive of
another count (`Mixin::assert_entries_take_their_selectors`).

That panic must never be an image's, so the decoder asks the same function of
every row's mixin and answers an error (`Mixin::entry_defect`,
`DecodeError::EntryDefect`). By their own errors it refuses a slot's and a
declaration's name that takes arguments, and a row named `class side` that is
none or the other way round.

Tests: `a_factory_whose_argument_count_is_not_its_selectors_is_refused` over
each kind of selector, as a declaration's row and as a class side's;
`a_hand_built_factory_of_another_count_than_its_selectors_is_refused` and
`a_hand_built_method_under_a_selector_of_another_count_is_refused`, which ended
in an access violation without the check; and
`every_kind_of_entry_takes_what_its_selector_does`. For the names,
`a_slot_whose_name_takes_arguments_is_refused`,
`a_declaration_whose_name_takes_arguments_is_refused`,
`a_row_named_as_the_side_it_is_not_is_refused`,
`the_decoder_refuses_every_mixin_a_heap_refuses` and
`no_overwritten_name_of_an_image_panics`. Built on the branch
`feature/standing-frames`; described in
[image-format.md](../design/image-format.md), "Verification". Nothing is left
open.

### Rationale

- **Fixed on this branch.** The issue was filed the same day as harmless: a
  program's sends all raised, since the miss leaf refuses a wrong count. The
  re-review then found a way past it. A host's `instantiate` passes the count
  the factory declares, so its body is compiled without the miss leaf, and the
  program's next sends enter it on the wrong arguments and crash. The newer way
  that pushes an interpreted callee straight from a cell has the same cause.
- **In the decoder**, over a check where a cell's entry is chosen: an image is
  untrusted input, a method's count is already refused there, and no call then
  pays for a check at run time.
- **Every kind of entry, not the factory alone**: nothing past a cell counts a
  method's arguments either, and an accessor's stub or a row's leaf reads what
  its selector should have brought.
- **One rule for the heap and the decoder**: the heap's check alone made an
  image whose slot is named `kep:` end the process, which had loaded before.
  Two rules kept alike by hand would part again with the next kind of entry.
- **A panic for a hand-built mixin**, since it is the host's own mistake and the
  mixin is named before any program code can send to its class. The check runs
  once a mixin.
