# A profile by kind of what leaves machine code

ns-next would gain a histogram of every way compiled code stops being
compiled code -- each leaf call, each exit, each stub that declines --
by leaf, exit kind, instruction, selector and receiver application, so
that the next thing to take in line is read off a list instead of
guessed. It serves performance, through tooling.

## What it would bring

`docs/OPEN-WORK.md` holds unexplained measurements: "CD runs slower on
ns-next than on CPython", "The send- and object-heavy programs are
barely ahead of CPython" (Richards, DeltaBlue, Storage) and
"ParserCombinators and Splay run slower than Primordial Soup's
interpreter", each saying that what would settle it is a profile nobody
has. A count by kind
answers the first question such a profile asks: of the sends and
operations a program's hot code makes, which leave machine code, how
often, and for what. The remaining stages of the optimizing tier are
chosen by where the time goes (`docs/design/execution.md`, "Planned: the
optimizing JIT"), and the count turns that choice into reading the top
of a table.

Eastasia grew its compiled coverage this way and reports the list
falling from 128 million helper calls to 11 million over eleven steps,
each step taking the top entries in line: closure `value`, closure
creation, non-local returns, `==`, getters of enclosing objects, string
concatenation, `size` and `at:` of a `String`, array literals
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:804-832`). Its
figures are for its own compiler and benchmark runner; they say what
kind of finding the list produces, not what ns-next's would hold.

## What it would cost the running system

With the profile off: one test of a flag where a count would be taken,
or nothing if the counting leaves are separate functions installed only
on request, as `CompileSettings::annotate` selects the annotating
assembler today. The leaves and exits are already out-of-line calls, so
the hot paths inside machine code are untouched either way.

With it on: a counter increment per leaf call and per exit, keyed by a
small record, in a table that grows with the number of distinct keys.
That slows exactly the paths being measured, which is why the profile
reports counts and not times, and why it is never on by default. No
cost to the heap, to images or to start-up.

## Where ns-next stands

- `JitStatistics` (`crates/ns-runtime/src/jit/mod.rs:179`) counts in
  total: `leaf_calls`, `miss_leaf_calls`, `act_leaf_calls`, `send_exits`,
  `safepoint_exits`, `materialized_frames`, the optimized exits by a few
  kinds. `ns-next run` prints them with its JIT statistics option
  (`crates/ns-cli/src/commands/run.rs`).
- A leaf is counted by a function of its own per leaf
  (`crates/ns-runtime/src/jit/leaves.rs:186-192`), all into one number.
- The trace (`ns_runtime::trace_events`) reports compiles, on-stack
  replacement, optimization, inlining decisions, deoptimizations and
  cache transitions as events with reasons; it reports that a body
  exited, not how often each site of a hot body calls which leaf.
- Nothing names the receiver's application or the selector of a send
  that went through `act` rather than a callee's machine code.

## What other systems do

Eastasia has one helper that runs any instruction as its interpreter
would, and `EASTASIA_JIT_PROFILE=1` counts the helper's calls by kind;
later the profile names the receiver's kind and the instruction
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:804-805`, `:823-825`).
Eurasia used a counting build before it wrote its compiler: sends per
instruction, the share of sends that reach accessors and natives, per
benchmark (`prior-art/newspeak/EURASIA_PERFORMANCE_2026-11-19.md:440`,
section 12), and found from it that no pair of opcodes was frequent
enough for a superinstruction.

## How ns-next could build it

1. A table in the JIT's state keyed by (kind, detail): the leaf's name;
   an exit's `ExitKind` with the instruction it exited at; for `act` and
   the miss leaf the selector and the receiver's application; for a row
   stub that declined, the row.
2. The counting at the leaves' and exits' one entry each
   (`jit/leaves.rs`, `jit::entered`'s exit handling), behind a setting a
   host switches on; a leaf still changes nothing it is not allowed to
   (`r[vm.machine.leaf-contract]`), since a counter in the JIT's state is
   no word machine code reads.
3. Output through the developer tool: a trace category or a statistics
   option that prints the table sorted, each body named in the tools'
   grammar (`tool_names.rs`), and a line in the trace file so the plugin
   and the MCP server's trace tools can show it per method.
4. The names resolved at the flush, never in a leaf, as the trace's
   are (`docs/design/developer-tool.md`, "Stage 1: tracing").

No specification rule changes; the profile is not observable to a
program. Tests: a program with a known number of declined sends holds
the table's counts; the suite under the stress modes with the profile on
changes no golden.

## Open questions

- A trace category of its own, or a statistics option beside the
  existing ones?
- Does the table key on the call site as well, which names the place to
  fix but grows with the program?
- Should the interpreter count the same kinds, so that the share of
  sends never reaching machine code shows in one table?
