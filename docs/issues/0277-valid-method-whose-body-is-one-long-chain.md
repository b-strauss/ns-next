---
title: "A valid method whose body is one long chain of messages aborts `ns-next run`"
kind: bug
areas: [compiler, debugger]
priority: P1
status: open
opened: 2026-10-04
origin: "Noted 2026-10-04."
related: [278, 417]
---

### What happens

A chain, `1 + 1 + …`, nests a send per message through its receivers, as deep as
the source is long, and no depth guard bounds it, since every length is valid.
The parser, the AST's drop, the resolver and the language server take a chain
link by link, but the compiler's walks (`crates/ns-runtime/src/compiler/`)
recurse into each receiver: a body that is one chain of 20,000 `+ 1` overflows
the interpreter thread's 8 MiB and aborts the process (release; 10,000 compile
and run).

The debugger reaches the same recursion on a metadata miss: it compiles a
module's text again, and an image's text is untrusted input, so a crafted image
whose text holds a deep chain where its code holds none aborts the process at
the first stop in that declaration rather than answering no metadata
([debugger.md](../design/debugger.md), "Compiling the metadata again"). The
language server's `newspeak/breakableLines`, which compiles the open document,
guards against it: on a worker thread of 64 MiB, it answers `null` for a module
nesting more than 20,000 sends, which closing this issue removes
([editor-support.md](../design/editor-support.md), "Breakable lines").

Until it is closed, the overflow at about 20,000 links sits below the
instruction limit of 2^20, so that limit is not yet the real bound on a chain
([compiler.md](../design/compiler.md), "Limits").

### What should happen

The program runs. Walking the chain from `Send::receiver_chain`, as the language
server does, would close it.

### Program that shows it

`ns-next run` (release) of a method whose body is one chain of 20,000 `+ 1`.

### Where

`crates/ns-runtime/src/compiler/`; `Send::receiver_chain`;
[frontend.md](../design/frontend.md), "Recovery", rule 7;
[execution.md](../design/execution.md), "What the trampoline moved".
