---
title: "The AST's derived `PartialEq` and `Debug` recurse along a chain of messages"
kind: bug
areas: [syntax]
priority: P2
status: closed
opened: 2026-10-04
closed: 2026-12-14
resolution: "Closed by the branch feature/lean-grammar: `Send`'s `PartialEq` and `Debug` walk a chain of messages link by link through `receiver_chain`"
origin: "Noted 2026-10-04."
related: [277]
---

### What happens

The AST's derived `PartialEq` and `Debug` (`crates/ns-syntax/src/ast.rs`)
recurse along a chain of messages, as the compiler does: only `Send`'s `Drop`
and `Clone` and `Send::receiver_chain` take a chain link by link.
`ns-analyzer`'s `the_editor_parse_agrees_with_parse` compares modules with `==`,
and the snapshot tests print them with `{:?}`; both are safe only because no
fixture holds such a chain.

### What should happen

Hand-written impls that take the chain link by link would close it.

### Where

`crates/ns-syntax/src/ast.rs`; `crates/ns-analyzer/tests/corpus.rs`;
[frontend.md](../design/frontend.md), "Recovery", rule 7.

### Resolution

`Send`'s `PartialEq` and `Debug` are written by hand in
`crates/ns-syntax/src/ast.rs` and take a chain of messages link by link
through `Send::receiver_chain`, as `Drop` and `Clone` already did. The
comparison walks both chains side by side, comparing each link's message
and span, the expression around each inner link and the receivers the
chains start from. The `Debug` output prints the receiver the chain
starts from, then every link from the innermost out with its message and
span and, for every inner link, the expression around the link before
it; `{:#?}` keeps the same order. Both destructure `Send` and every
`Expression` they look at whole, with no `..`, so that a new field fails
to compile there instead of being left out. No other AST type holds a
chain that no bracket bounds, so no other impl changed.

`ast.rs`'s `two_long_chains_of_sends_compare_on_a_small_stack` and
`a_long_chain_of_sends_formats_on_a_small_stack` pin both on a chain of
100,000 sends on a 256 KiB stack, beside
`a_long_chain_of_sends_drops_on_a_small_stack`. The parse snapshot
`parse_snapshot__hello_world_ast.snap` shows the new form. Branch
feature/lean-grammar, commits c82c1cf7 and 3332a3e9 (the comparison) and
1548fb68 (the output). The compiler's own recursion along a chain stays
open as [issue 277](0277-valid-method-whose-body-is-one-long-chain.md).

### Rationale

The grammar's differential run compares the editor's module with
`parse`'s for a chain of 100,000 messages, which the `lean` gate's long
inputs write, and overflowed the stack in the derived `PartialEq`; the
derived `Debug` overflowed the same way. Every chain length is valid
Newspeak, so a depth guard was no option (`frontend.md`, "Recovery",
rule 7), and `receiver_chain` was already the one walk of a chain. The
user decided on 2026-12-14 to fix the `Debug` output on this branch
rather than leave it to this issue.
