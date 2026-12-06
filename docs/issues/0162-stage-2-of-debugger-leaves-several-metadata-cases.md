---
title: "Stage 2 of the debugger leaves several metadata cases untested"
kind: missing-test
areas: [debugger]
priority: P3
status: open
opened: 2026-11-12
origin: "The reviews of the debugger's stage 2, 2026-11-12 (\"none of them a wrong outcome\")."
---

### What to do

*Tests*: none of a text that parses but does not resolve, of the class-side
branch of `compile_level` with a registered id, nor of a vector variable read
before its `MakeVector` ran; `a_vector_variable_shows_its_current_value` does
not assert which `VectorHolder` it read through; `a_frame_is_named_and_located`
checks that the top frame waits on no send only under the optimized lowering;
and `tests.rs`'s assertion message names five bodies where it asserts at least
four.

### Where

- `tests.rs`
