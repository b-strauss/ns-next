---
title: "The developer tool's stage 4, `ns-next shell`, is not built"
kind: enhancement
areas: [devtool]
priority: P2
status: open
opened: 2026-11-15
origin: "Asked for by the user on 2026-11-15; designed with the user on 2026-11-18 and (stage 3) 2026-11-21; stages 1 and 2 built 2026-11-20, stage 3 2026-11-21, the MCP trace tools 2026-11-22; stage 4 set back behind the debugger's stage 6 with the user on 2026-11-22."
---

### Motivation

**A developer tool like V8's `d8`** (asked for by the user on 2026-11-15;
designed with the user on 2026-11-18 and, its stage 3, on 2026-11-21; stages 1
and 2 built 2026-11-20, stage 3 2026-11-21): four stages, each reaching the
agent and the IDE as it is built. Stage 1, tracing, is built: typed events with
their reasons reported to a sink the host installs (`ns_runtime::trace_events`),
written by `ns-next run --trace=<categories>`, narrowed by `--trace-filter`,
passed on by `debug_start` into a trace file of the MCP server's. Stage 2,
printing code, is built: bytecode, baseline, twin, optimized and optimized twin
machine code at install and the inlining plan, written by `--print-bytecode`,
`--print-code` and `--print-inlining`, machine code decoded by `iced-x86` and
`yaxpeax-arm` in `ns-cli`, and a stopped frame's code through `nsNext/frameCode`
and `debug_code`. Stage 3, the developer tool in the JetBrains plugin, is built:
the trace and the listings as typed JSON lines in `--trace-file`'s file, each
body described with its source positions, switched on in the run configuration's
"Developer Tool" tab and by watched methods, read live and shown in the
"Newspeak JIT" tool window, the gutter, inlay hints, editor tabs of the code and
Show Frame Code; and the MCP server answers a traced session's file through four
bounded tools (decisions 36 to 39, built 2026-11-22). Open: stage 4, `ns-next
shell`, evaluating against a workspace object as the Newspeak IDE does; it
matters because an expression is still evaluated only at a stop. It is set back
behind the debugger's stage 6, when to take it up not decided (decided with the
user on 2026-11-22). Its open questions are decided in its plan
([developer-tool.md](../design/developer-tool.md), "The decisions", "Stage 4:
the shell").

Stages 1 to 3 are built; the issue is the open stage 4 only. The whole item's
text is kept for its history and pointers.

### Proposal

Stage 4, the shell:

- `ns-next shell [program]`: reads inputs from standard input, an input
  continuing while the parser finds it incomplete; prints each value's
  `printString`, or the error, and goes on.
- The workspace: an instance whose class holds a slot per workspace variable and
  `platform`; with a program given, the module declaration by its name.
- An input runs under the depth limit and its reserve like any program code, and
  an unhandled error ends the input, not the shell.

Its open questions, each decided in its plan:

- **Stage 4:** how an input is compiled -- a method on the workspace's mixin, as
  the Newspeak IDE does, or a block over a top-level activation
  (`FrameKind::TopLevel`) -- and how a new workspace variable becomes a slot (an
  atomic edit through `interpreter/edit.rs` and `install.rs`, or a workspace
  class rebuilt); whether earlier results are named (`r1`, `r2`, as
  `newspeak/AI_IDE_Support.ns:4482-4483` does); how an interrupt stops a running
  input; line editing without a new dependency.

### Where

- [developer-tool.md](../design/developer-tool.md), "The decisions", "Stage 4:
  the shell"
- `ns_runtime::trace_events`
- `nsNext/frameCode`
