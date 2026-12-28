# ns-next

A native Rust runtime for [Newspeak](https://newspeaklanguage.org/): lexer, parser,
resolver, bytecode compiler and register VM, and a versioned image format.
Rust 1.100.0, edition 2024, seven crates:

- `crates/ns-syntax` — lexer, recursive-descent + Pratt parser, AST, `Span`;
  the AST is lossless except for layout -- parentheses, literal spellings,
  structured types by the canonical type grammar (`parser/types.rs`),
  structured pattern literals, the
  closing `>` of a type or a pattern touching what follows and a `||`
  where a `|` is expected split in two places in Newspeak3
  (`Parser::take_closing_angle`, `Parser::take_bar`), the prologue, `<-:`, members in
  source order,
  a message's selector tokens' spans -- and every comment is attached to its node (`attach.rs`;
  `docs/design/frontend.md`, "AST", "Comments"); a doc comment's tags and
  summary are `doc_comment.rs`'s, the grammar the JetBrains plugin's
  `NewspeakDocTags` repeats (`docs/design/editor-support.md`, "Doc
  comments"); a metadata comment, `(* :tag: payload *)` (§4.3), is read
  by `Metadata::read` and collected with its target -- the expression,
  slot, parameter, method, class or module declaration it belongs to --
  by `metadata.rs`'s `metadata_of`, the lexer, the attachment and the
  printer unchanged (`docs/design/modules.md`, decision 6); `parse` refuses a source
  with errors, `parse_for_editor` answers a recovered module for the editor,
  its recovery a repair pass over the tokens (`parser/repair.rs`), which
  places each class's skeleton and its members from evidence, and the
  parser's local repair inside those placements, held to contract A's
  promises (`docs/design/frontend.md`,
  "Recovery"), and `parse_code_body` parses a code body that is the whole
  input -- the debugger's evaluated expression -- in the dialect of the
  module it stands in; a module's language id selects its dialect
  (`ast::Dialect`, `Module::dialect`), Newspeak3 for `Newspeak3` or no
  id and NewspeakNext for `NewspeakNext`, whose grammar is its own
  where a `syntax.next.*` rule says -- its class header without
  `=`, its superclass clause after `extends` and each mixin application
  after `with`, which ends the clause's message, its class bodies and
  method bodies in braces without `=`, its closures in braces, its
  tuples in brackets, a `[` after a name opening type arguments
  (`Dialect::brackets`), its block types in braces and tuple types in
  brackets, a bound after `satisfies`, a closing `>` that splits no
  token, a `||` read as one token, a simultaneous slot section's
  delimiter, and never as two `|`, its interpolated strings, whose value is
  that of the sends `'h' , e asString , 't'` the compiler lowers them to
  (`r[semantics.interpolation]`), a superclass clause's or mixin
  application's receiver an expression in parentheses before the
  class's name, each inheritance clause evaluated on its own as an
  instance method of the enclosing class on the enclosing object, a
  `return` in it ending that clause alone (`r[semantics.superclass.parenthesized-receiver]`),
  its contextual words, `extends` before a
  `{` a factory's pattern, `with` before a `{` a clause's unary message,
  `object` before a `{` or `extends` an object literal, refused as
  a gap, `satisfies` after a type parameter's or a where clause entry's
  name a bound's word and `method` at a member's start the word every
  method begins with, each a name elsewhere, its return the word
  `return` and its return type after `->` -- and Newspeak3's
  elsewhere, and any other id
  is refused; the lexer decides the
  same dialect before the first token (`lexer::dialect_of`) and reads
  NewspeakNext's lexical structure, which is its own -- its numbers,
  bars, strings with escapes and interpolations, raw and multi-line
  strings and quoted symbols, `return` reserved as a name and `^`
  refused, the `lex.next.*` rules --, its tokens
  mirrored by the plugin's lexer; every diagnostic names
  the rule of the book that refuses its text (`Diagnostic::rule`),
  `parse`'s in the formal
  model's reference parser's order, so that the grammar's differential
  run compares refusals by rule (`docs/design/frontend.md`, "Errors");
  the printer (`printer/`: `print_module` writes a module back
  as source, `format` parses and reprints one) has one layout and no options
  (`docs/design/formatting.md`), and the converter (`convert.rs`:
  `convert`, `convert_source`) writes a module of one dialect as the
  module of the other that means the same, or refuses what has no form
  there with its rule and place, and refuses its own output where it
  reads back otherwise than the converted module
  (`r[syntax.next.conversion]`).
- `crates/ns-runtime` — resolver, object model, dispatch, the compiler (`compiler/`,
  checked against the reference lowering in `compiler/reference.rs`; a
  parameterless block with temporaries inlined as control flow, its
  temporaries fresh at each evaluation, a captured one in a vector made
  afresh, and a block with a fallback path split -- the Boolean path in
  registers, the fallback's tail duplicated with the temporaries boxed
  (`compiler/control_flow.rs`; `execution.md`, "Inlined blocks with
  temporaries", "Splitting a block at its fallback paths"); each body
  records its *inlined lifetimes*, the stretches over which an inlined
  block's registers live, outside which they are dead, nilled by the
  collector's pre-pass, kept by no returned frame and read by no
  instruction (`compiler.md`, "Control-flow inlining")), the
  instructions (`bytecode.rs`, stored and run in the eight-byte encoding of
  `bytecode/compact.rs`; what a callee leaves in a frame's registers, and
  whether a body reads an inlined block's register outside its lifetimes,
  is `bytecode/leftovers.rs`'s analysis), the VM (`vm.rs`), the baseline JIT
  (`jit/`, on x64 but for macOS and on AArch64 Linux and Apple, the
  targets `build.rs` sets `cfg(ns_jit)` for, Windows on ARM and macOS on
  x86_64 interpreted, and so every process under a strict shadow stack,
  as `jit::available` decides
  (`r[vm.machine.no-strict-shadow-stack]`); every x86_64
  binary built with `target-cpu=x86-64-v2` (`.cargo/config.toml`), which
  `ns-tooling`'s `processor.rs` checks through CPUID first in each
  binary's `main`, refusing a processor without it; AArch64 run under
  QEMU only and unmeasured: a body compiled at its second entry through
  the one exhaustive `match` over `Instruction` in `jit/baseline.rs`, each
  instruction a template, a leaf of `jit/leaves.rs` or an exit that hands
  the frame to the interpreter, and every compiled body entered wherever
  it runs -- an interpreter's send calls it through the call stub
  (`Mutator::enter_sent` in `interpreter/mod.rs`, `jit::called`, and a
  block's through the closure call stub, `jit::called_closure`), a push
  and a frame returned to cross a bridge whose entry block lasts between
  entries -- unless its code exits at once; an interpreted backward jump
  switches its frame into the body's machine code at the loop's head,
  on-stack replacement, the body compiled at the 40th such jump if it has
  none (`jit::back_edge_ready`, `jit::at_back_edge`), and a frame that
  left its code for a poll's safepoint goes back into it there once the
  safepoint is served (`vm::after_safepoint`); a cached send calls through its site's
  machine-readable cell (`interpreter/inline_cache/cells.rs`) into the
  callee's machine code or a stub the cell names (`jit/sends.rs`,
  `jit/targets.rs`: polymorphic, megamorphic, accessor, a nested class's
  accessor -- on a private or `super` chain the guarded one, comparing
  the receiver's guard with the one its entry recorded --, a builtin
  class's accessor, which loads the class's machine word
  (`MachineWord::BuiltinClassWord`), mirror method, leaf, refusing, and
  the closure stubs, which enter a block's machine
  code through the machine entry table, `heap/machine_entries.rs`; and
  the row stubs, each answering what its row's leaf answers for the cases
  it takes and continuing at the mirror method stub for every other
  (`r[vm.machine.row-stub-as-leaf]`): a `Float` row's -- and a
  `SmallInteger` receiver's mixed row's -- computing its operation bit
  for bit as the row's leaf does, a result outside the `SmallFloat64`
  range boxed in eden, by the code `jit/floats.rs` writes once for them
  and for optimized code's `Node::FloatOperation`, the rows it computes
  classified by `jit/float_operations.rs`, compiled without a JIT too;
  `nil`, `true` and `false`'s `=`, Object's `==`, a Symbol's `=`, an
  Array's and a String's `size` and a String's `at:`; `Array new:` of
  a size from 0 to 253, allocated in eden
  (`MacroAssembler::allocate_nil_array`); a String's `,` of a result of
  at most 253 words, allocated in eden and filled with the receiver's
  code points and then the argument's
  (`MacroAssembler::concatenate_strings`); and the
  `SmallInteger` rows of `bitAnd:`, `bitOr:`, `bitXor:`, `<<`, `>>`, `\\`
  and `abs` (`jit/integer_operations.rs`); `execution.md`, "Floats in
  machine code", "Sends, returns and the exit that materializes"); an
  initializer instruction's decision recorded in its initializer cell,
  machine code comparing the record's walk inline (below), the
  callee returns by `ret`, the miss leaf decides
  what the cell did not and may compile the callee, every body compiles
  lean and its `MakeClosure` transfers the frame into a reifying twin
  the twin leaf compiles on demand (`jit/closures.rs`, with the outer
  locals and the futures), a non-local return is cut by
  `jit/cut.rs`, and an exit at any
  depth of compiled frames materializes them (`jit/materialize.rs`); a
  body that keeps exiting is abandoned, its code freed, and revived when
  the decay of its exit count at every collection, or its interpreted
  entries counted inline, say so; the code zone is compacted, Cog's way,
  when a compile finds no room, and a full collection frees the code of
  dead bodies (`jit/zone.rs`); the
  VM's idioms and the register roles in `jit/macro_assembler.rs`, the
  entry, call, exit, miss and cut stubs in `jit/stubs.rs`, the trigger,
  the entry, which bodies are entered and abandonment in `jit/mod.rs`;
  `execution.md`, "The baseline JIT's foundation", "Sends, returns and
  the exit that materializes", "The entry at a send", "Stage 4: closures,
  non-local return, allocation and the barrier", "The code zone"), the
  optimizing JIT's first three stages, its unboxed floats and its
  on-stack replacement (`jit/optimizing/`: a body whose
  budget -- a row per code id in `heap/optimization_budgets.rs`, written
  by `jit/budgets.rs` alone but for the clears, which are the heap's, and
  spent by its baseline code through a data word of each copy's -- runs
  out is snapshotted at the next safepoint (`snapshot.rs`), built into
  an SSA graph (`build.rs`), each value tagged or a raw `Float64`
  (`represent.rs`: a float operation's `Float` and a constant, a phi
  whose every input is one, a loop's entry checked once; a graph
  without one left as built), its values kept in machine registers by a
  linear scan between interrupt points, a `Float64` in a float register
  -- every one caller-saved in machine code, the entry stubs saving the
  host's -- and across an interrupt point in its frame's raw area on
  the native stack below its return address, its tagged word kept as
  its shadow in its frame words, which the exit boxes the rest into
  (`liveness.rs`, `allocate.rs`, `metadata.rs`;
  `r[vm.machine.raw-area]`, `r[vm.machine.float-shadow]`; `execution.md`,
  "Numbers") and emitted through the baseline's templates
  (`emit.rs`), installed beside its baseline code, entered at a push or
  a compiled call and left for the baseline code wherever a frame goes
  on mid-body, but for a frame that left at a poll's safepoint, which
  goes back in there unless the poll has no entry, the exit was forced
  by a stress mode, or the safepoint rebuilt the stack, reified one of
  its scopes, freed or reinstalled its copy, slid its feedback base or
  left its scopes no room (`vm::after_safepoint`, `jit::resumed_at_poll`;
  `execution.md`, "Inlining", "Back into optimized code at a poll"); a
  frame interpreted at a loop's backward jump -- its body's own, or one
  of a body a caller's copy within ten frames inlined -- switching into
  the normal optimized copy at the poll of the loop's head, the poll's
  re-entry for a frame that never left the copy, once a check in Rust
  holds every fact the code past the poll assumes, read off the compile
  (`metadata::entry_facts`), a refusal no trap but a retry at the
  budget's next run-out, the install arming the budget so that a frame in
  baseline code exits to the interpreter at its next backward jump's
  spend, and so a collection's exit for each optimized frame it throws
  out, the wait it replaces kept (`jit::arm_for_switch_back`), a frame a
  trap threw out held out of the copy that trapped until its body's
  budget has run out of its own wait (`jit::held_out_of`), a reified
  frame into the copy's optimized twin, an optimizing compile of its
  own from a tree taken at its first such switch, planned afresh, whose
  own returns divorce the frame, whose own `MakeClosure`s close over it
  and which stores its program counter wherever the interpreter does,
  recording its own dependencies, freed with the copy and alone when
  something only it relied on changes (`jit::optimized_twin`,
  `optimizing::compile_twin`; `execution.md`, "A reified frame enters
  the copy's twin")
  (`jit::switched_into_optimized`,
  `jit::at_back_edge`; `r[vm.machine.switch-into-optimized-code]`;
  `execution.md`, "On-stack replacement into optimized code"); a method's body optimized a copy per receiver
  application and entered application (`jit/mod.rs`'s
  `CustomizationKey`, `JitSlot::copies`), entered by a receiver-guarded
  cell, the push and, for a `super`, a private lexical or an
  interpreted send, the body's dispatching entry and the shared
  dispatching stub (`jit/targets.rs`) over the rows of
  `heap/optimized_copies.rs`; its own slots read at fixed offsets, a
  site the caches' executed and trapped bits say never ran a guard that
  traps, a copy that keeps trapping or exiting retired with its version
  raised, past the last compiled without traps, and the copies an edit,
  a bulk forward or a reclaimed id makes stale freed at once, a full
  collection keeping what a copy whose key lives relied on; and
  inlining: a plan over a tree of snapshots of the body and its callees
  (`tree.rs`, `plan.rs`), a cached send a type-case of inlined callees,
  accessors, quick methods, `==`, `class`, indexed access and tagged
  `Float` operation nodes (an `Integer` arm whose row also takes a
  `Float` an `IntegerBinary` with its `mixed` operation), and the row
  stubs' rows as nodes through their idioms -- `nil`, `true` and
  `false`'s `=` an `IdentityCompare` of a constant receiver, the sizes,
  a String's `at:`, the `SmallInteger` bit operations, `\\` and `abs`,
  and `Array new:` a `NewArray` allocating in eden --, factories,
  initializers and nested classes' accessors never inlined
  (`tree.rs`'s `CalleeFacts::Other`), each
  inlined scope laid out where the interpreter would push its
  activation, a block compiled with its home and eliminated where
  nothing lets it escape, the exit writing every scope's header and
  making the blocks it finds live (`jit/materialize.rs`), the
  recompilee found by walking up the stack (`jit::find_recompilee`),
  and a copy freed when anything it inlined changes
  (`CopyDependencies`); `execution.md`, "The optimizing tier's
  foundation", "Speculation", "Inlining") and
  the send machinery it calls
  (`interpreter/`: inline caches in `inline_cache.rs` in front of the lookups
  in `resolve.rs`, and the initializer cell, an initializer instruction's
  decision recorded at a call site of its own, keyed by the application
  of the class object it starts at -- one compare for a regular
  application, a walk of every irregular level the decision read, of any
  length, which machine code compares inline --, up to four records and
  megamorphic past them, a record that verified its `<:` clauses
  letting the body skip their checks, every cell vacated at an install
  (`inline_cache/initializers.rs`;
  `r[vm.dispatch.clause-checks-skipped-only-when-verified]`;
  `dispatch.md`, "The initializer cell"), the one unwinder in `unwind.rs`, the VM mirror in
  `mirror.rs` and its leaves in `builtins/`, each row of an effect class
  -- pure, heap read, heap write, control, reflective, input, output or
  resource -- that says the most its leaf may do (`builtins/effect.rs`;
  `core-library.md`, "The VM mirror is the whole Rust boundary"), the edits of several
  MirrorBuilders, a module declared from source among them, prepared
  from their modules' current texts in `edit.rs` and installed as one in
  `install.rs` through three mirror rows -- prepare, evaluate a changed
  superclass clause for each class object the program reaches, in the
  order of the creation stamp every class object carries, and commit,
  which re-parents in place, makes a removed nested class obsolete, a
  tree of ids of its own that runs on until nothing reaches it, and
  vacates only the cache entries naming what it re-applied
  (`install/prepared.rs`, `install/superclasses.rs`, and the install's
  prediction and value check, `install/prediction.rs` and
  `install/values.rs`;
  `liveness-and-reflection.md`, "The complete install")), the debugging API at the run loop's
  safepoint (`debugger/`: `Interpreter::attach_debugger` hands out a
  `DebugRemote`, whose thread pauses the run and reads its stack and
  values at the stop -- or whose two halves (`into_parts`), a
  `DebugControl` that is `Clone`, `Send` and `Sync` and a
  `DebugEvents`, let an agent command the VM from several threads and
  hear it on another -- and a module's current text by revision
  (`Command::ModuleText`), every module named by its id and version
  (`ModuleName`, `debugger/remote.rs`; a name without a version covers
  every version), each frame named `id@version/Inner>>selector`
  (`modules.md`, decision 8), placed and its variables named by its
  body's metadata, which `debugger/metadata/` compiles
  again from the module's current text through either lowerer's
  collector, keeps per body only when the body compiled again is alike
  (`bytecode::compiles_alike`), caches weakly and clears at every
  install -- and, for the trace's descriptions, compiles a level again
  from the current text with a family root's own source laid where its
  member stands, so that a body is described as it was compiled
  (`Cache::own_placement`) --, and by which `Interpreter::breakable_statements` answers a
  module's breakable statements without loading it
  (`metadata/breakable.rs`); and breakpoints and stepping: a breakpoint
  patches its slot of the body in place, the original kept beside the
  slots for every reader but the run loop's fetch, whose `Breakpoint`
  arm asks `interpreter/breakpoint.rs` and stops at the safepoint, a
  hit condition counted only in that cold decision, the patched body's
  machine code freed and its method's fast path switched off while it
  stands (`debugger/breakpoints.rs`: line, pending, run to cursor and
  method breakpoints, keyed by body); steps are one-shot breakpoints and
  a request bit held until the next push, a push of a factory or of an
  initializer entered at its class header stopped in, never `Object`'s,
  a frame left otherwise reported by the unwinder and the run loop's cold
  arms, the shipped modules filtered (`debugger/stepping.rs`), and a pause asked between
  runs stops the run's first activation at its first statement;
  exception breakpoints are decided by two mirror rows the kernel's
  handler search sends, a leaf and the exit that reads the handler it
  found (`debugger/exceptions.rs`); and at a stop: an expression
  compiled as a block standing at the stopped frame's program counter
  (`compiler/evaluation.rs`, `resolver::resolve_evaluation`) and pushed
  above it as program code, every breakpoint gone past, its base ending
  every unwind and handler search from within it, with a depth reserve
  of its own and aborted by a sequenced command
  (`debugger/evaluation.rs`), the editor's hover's checked -- run
  interpreted in the run loop's checked instantiation
  (`vm::run_checked`), writing only what it made since its allocation
  marks, running a leaf by its effect class, moving no object, and
  refused where it would change the program (`interpreter/checked.rs`;
  `debugger.md`, "Evaluation", "Checked") --; a variable set as such an assignment,
  refused where a block may already hold a copy
  (`VariableEntry::copied_by`); a breakpoint's condition and a
  logpoint's message evaluated where the hit is counted
  (`debugger/conditions.rs`); a frame restarted or forced to return
  through the one unwinder (`debugger/unwinding.rs`); smart step into a
  chosen send (`stepping::begin_smart`); objects marked with labels later
  evaluations name, and the memory view's instance counts, instances
  and referrers over a heap walk, withheld values never handed out
  (`debugger/memory.rs`, `Mutator::is_withheld`); a stopped frame's
  code (`Command::FrameCode`), its bytecode marked where it stands and,
  for a frame that goes on in baseline or twin code, that code read from
  the zone and assembled again annotated, marked where its call returns
  (`jit::frame_code_listing`); `debugger.md`, "The
  debugging API at the safepoint", "Compiling the metadata again",
  "Where the original lives", "Step over in recursion and blocks",
  "Exceptions", "Hit counts and temporary breakpoints", "Evaluation",
  "Writing a frame", "Restart frame and force return", "Marking
  objects", "The memory view"),
  the developer tool's trace (`trace_events.rs`, `ns_runtime::trace_events`,
  not `trace`, which is the collector's edge enumeration): a sink the
  host installs (`Interpreter::set_trace`) receives typed events, their
  reasons enums with kebab-case names, in eight categories -- `compile`,
  `osr`, `optimize`, `inlining`, `deoptimize`, `code-zone`, `caches`,
  `profile` --
  each site cold and testing its category's bit first, a release build
  tracing too; a site records the event pending, its bodies as
  `Rc<CompiledCode>` and never a handle, and a flush names them as the
  debugger names a frame (`trace_events/names.rs`) -- a class's three
  initializer bodies `X initializer`, `X initializer, own part` and
  `X initializer, standalone`, spelled once by `interpreter/instantiate.rs`'s
  `initializer_name` --, applies the filter
  (`trace_events/filter.rs`) and delivers them at the end of the
  interpreter's compile trigger, at the safepoint, when a host's run
  returns and before a host method that records outside a run returns,
  never in a leaf, whose events wait for the next of those without a
  safepoint requested, so that tracing changes nothing it observes
  (`developer-tool.md`, "Stage 1: tracing"); the profile
  (`trace_events/profile.rs`), a table of counts by kind, call site and
  receiver application of every leaf call, exit and refused push --
  machine code handed a second table of counting leaves at its entry
  while the category is on, the plain leaves holding nothing of it --
  and of every send the interpreter makes, in the counting run loop
  `vm::run` hands a whole host run to (`run_counting`,
  `interpreter/counting.rs`), its bodies held weakly and named at a
  flush, delivered as sums at a host run's end and at every debugger
  stop (`developer-tool.md`, "The profile"); and, in the same queue, the
  listings (`trace_events/listings.rs`, `TraceSettings::printing` and its
  own `print_filter`): a body's bytecode at the first flush after its
  mixin joined the heap's tables, its machine code -- baseline, twin,
  optimized or optimized twin, the last two with their scopes -- captured
  at its install with the positions and annotations the macro assembler
  records only when `CompileSettings::annotate` is set, the bytes unchanged, and every
  optimizing compile's inlining plan with its outcome
  (`developer-tool.md`, "Stage 2: printing code"); the tools' one grammar of
  names, `<id>[@<version>][/<Inner>(.<Inner>)*][ class]>><selector>`
  (`tool_names.rs`), and `KnownModule::resolve`, the one lookup of the
  module a name gives, which the DAP agent, the MCP server's locations
  and the trace filter share,
  the core library
  (`core-library/Kernel.ns`, `PlatformFactory.ns` and, under `platform/`,
  `TranscriptFactory.ns`, `TimeFactory.ns`, `CollectionsFactory.ns`,
  `TypedArraysFactory.ns` and `MirrorsFactory.ns` (the mirrors, whose
  leaves are `builtins/reflection.rs`), every root `= Value`; `Kernel` and
  `PlatformFactory` booted by `interpreter/kernel.rs` and
  `interpreter/core_library.rs`, the other five built on first demand by
  `PlatformFactory.ns`'s lazy slots through two mirror leaves, or by the
  loader when an image names them; every shipped root and `Manifest.ns`
  declares a `newspeak.core.` id in a `(* :module: … *)` above its
  class, the namespace `newspeak.` the binary's alone), module identity
  (`modules.rs`: `ModuleId`, the dotted identifiers ending in the class's
  name, `Version`, semver without build metadata, `VersionRange`, a
  prefix matching no pre-release it does not name, and `ModuleIdentity`,
  a module's path relative to its project, id and version, read from its
  `:module:` by `declared_identity`, held by its root mixin
  (`Mixin::module_identity`), and decided shipped by `Mixin::shipped`,
  never by the id; `modules.md`), the embedded manifest
  (`core-library/Manifest.ns`), asked with strings -- `at: 'com.acme.Json'`
  for an id of one module, `at:version:` the highest version a range
  matches, the host warning of every request that matched several --
  never by a unary send,
  `LargeInteger` arithmetic (`arbitrary_integer/`, adapted
  from `num-bigint` and `num-integer`), the heap (`heap.rs`, one object space
  of variably sized objects in `ns-memory`'s reservation (`heap/space.rs`),
  a nursery of eden and two survivor spaces below the old space,
  each object its words -- header word, class word, fields, in road step 3's
  layout (`heap/header.rs`, `heap/object.rs`; the seam's value types in
  `heap/records.rs`, the per-heap tables of mixins, applications and compiled
  code in `heap/tables.rs`, whose rows and ids a full collection reclaims
  (`heap/reclaim.rs`, `interpreter/reclaim.rs`; `object-model.md`, "An
  application has two ids"), each application's supertype display --
  its depth and its ancestors' application words at the first
  thirty-two depths inline in its row of the application id table,
  HotSpot's primary supers, and Myers' jump pointers past them -- making
  the level check of a push one compare in the interpreter and in
  machine code (`mixin::Display`;
  `r[vm.dispatch.class-chain-is-application-chain]`; `object-model.md`,
  "The display")) -- named by handles that are 64-bit byte
  offsets; an activation stack of frames of tagged words in a reservation
  of its own (`heap/frames.rs`), reified on demand into frame objects; a
  Cheney scavenger with age-based tenuring (`heap/scavenge.rs`) beside a
  mark-and-slide collector, which compacts both generations into the old
  space, the mark bit in the header and the forwarding through a live-word
  bitmap (`heap/compaction.rs`), both run only at run-loop safepoints or
  between entries, and both trace only an object's strong words
  (`heap/object.rs`'s `strong_pointer_ranges`), clearing a `WeakArray`'s
  slots (format `WeakPointers`) and mourning an `Ephemeron` (format
  `Ephemeron`) whose key nothing else reaches; the symbols a program
  makes, numberless, in a weak table of their own (`heap/symbols.rs`);
  each String, Symbol, `LargeInteger` and boxed `Float` literal made once,
  at its first evaluation, into its body's row of the literal table,
  which machine code loads and which lives with the body
  (`heap/literal_rows.rs`; `r[vm.heap.literal-rows-live-with-body]`;
  `memory.md`, "The literal table");
  every region machine code reads or writes by address -- the object
  space, the activation stack, the application id table, the cells, the
  literal rows, the machine entry and optimized copies' tables, the
  budgets, both views of the code zone and the words page of the machine
  words, the entry block and eden's cursor -- at a fixed offset of one
  aligned reservation, the cage, its base drawn from the operating
  system's random source (`heap/layout.rs`, `ns_memory::Cage`;
  `r[vm.heap.fixed-layout]`; `memory.md`, "The cage");
  every table beside the space held to a growth limit that requests a
  full collection, and the reservations beside it -- the stack, the
  cells, the two id tables of machine code, the code zone -- giving back
  what a peak committed after a full collection, by a band and a damping
  (`heap/limits.rs`; `memory.md`, "The trigger and the growth policy",
  "Giving committed memory back"); the write barrier and the
  remembered set in `heap.rs`'s store accessors, and machine code's
  inline barrier beside them; `heap/value.rs`, a value
  as one tagged word, Spur's, and `Word`, the bare word a heap object
  stores; the step state `Mutator` in `interpreter/mod.rs`, held at rest
  by `World` in `heap/world.rs` and reached only through
  `Interpreter::enter`) and the image
  format (`image/`; its module section records each module's path
  relative to the project, id and version, never the building machine's
  directories). `shipped_code/` encodes and decodes the shipped modules'
  compiled mixins; `build.rs` embeds the artifact `cargo xtask shipped-code`
  writes (`core-library/shipped-code.bin`, gitignored) with a fingerprint of
  the sources that compile to it, and an optimized boot decodes it -- every
  other boot, and a stale or missing artifact, compiles the shipped source
  (`core-library.md`, "The embedded shipped code").
  `docs/design/README.md`, "The map", says which document covers each part.
- `crates/ns-cli` — the `ns-next` binary, which runs programs: `run`, `run-corpus`,
  `load`, `bench`, `build`, and `shipped-sources`, which writes the `.ns`
  sources the binary embeds (`Manifest.ns` included) in `core-library/`'s
  layout with a `fingerprint` file, or prints that fingerprint
  (`commands/shipped_sources.rs`; `core-library.md`, "The shipped
  sources as files"). A program is one `.ns` file or a project of several
  modules: a directory whose `newspeak.json` names them, the current directory
  when no program is given (`project.rs`, `program.rs`), a `modules`
  entry a path or `{ "path", "as" }`, whose `as` gives the module another
  id, and two modules no request could pick between, or an id under
  `newspeak.`, refused before anything runs. The file is described
  by `schemas/newspeak.schema.json`, which `crates/ns-cli/tests/project_schema.rs`
  holds the reader to and the JetBrains plugin bundles. `run` and `load`
  take `--debug`, which listens on 127.0.0.1 behind a token from the
  operating system's random source, and `--debug-connect <address>`,
  which connects to a client that listens, as the plugin's does: the DAP
  agent in `debug/`, one thread over the remote's two halves that every
  input reaches on one channel, which writes to the socket only through
  the connection's writer thread, every write and its queue bounded, and
  writes nothing to the program's standard streams but the listening
  line and the line a terminated run prints; the connecting mode returns
  the secret its launcher hands it in `NS_NEXT_DEBUG_SECRET`, and ends
  the program as `terminate` does when its connection is lost before a
  `disconnect`
  (`debugger.md`, "Launching, the start and the end"; tests
  `tests/debug_adapter.rs`); it names a method
  `<id>[@<version>][/<Inner>(.<Inner>)*][ class]>><selector>` and a class
  `<id>[@<version>][/<Inner>(.<Inner>)*]`, as the MCP server's locations
  and the plugin's breakpoint types do, and refuses the dotted form
  `Module.Inner` (`debug/breakpoints.rs`, `debug/sources.rs`). `run`
  takes `--trace=<categories>`, comma-separated or `all`, and
  `--trace-filter=<pattern>`, repeatable, one pattern each -- a `,` is a
  binary selector -- in the tools' method syntax, a trailing `...` making
  a prefix, since `*` is a selector's character; an unknown category, a
  malformed pattern and one naming no module of the program or the binary
  are refused with exit status 2 before the program runs, and each event
  is one line on standard error, `[<category>] {<body>} <event>
  name=value…`, every name in braces (`trace.rs`; `developer-tool.md`,
  decision 8, "The events and their lines"). `run` also takes
  `--print-bytecode`, `--print-code` and `--print-inlining`, each listing
  on standard error between `--- <kind> {<body>} …` and `--- end` in one
  write, machine code decoded by `iced-x86` on x64 and `yaxpeax-arm` on
  AArch64 in offsets from the body's start (`listing.rs`, `listing/`),
  and `--print-filter=<pattern>`, `--trace-filter`'s syntax and
  refusals, which needs a print option (`developer-tool.md`, "Stage 2:
  printing code"). `--trace-file=<path>`, which needs `--trace` or a
  print option, writes the events and the listings into the file
  instead of standard error, as one JSON object a line -- a header, each
  body described once by number with its source range, the text that
  range counts in (`placed`), checksum, statements and sends, each send
  with the selector its instruction names (`name`)
  (`TraceSettings::describe_bodies`,
  `trace_events/descriptions.rs`), then the events and the listings
  naming bodies by number -- flushed at every flush's end, read by the
  plugin and the MCP server, and refuses a
  path no file can be created at with exit status 2 before the program
  runs (`trace_file.rs`; `developer-tool.md`, "Stage 3: the developer
  tool in the IDE", "The trace file"). The agent answers its own request `nsNext/frameCode`,
  a stopped frame's code as those listings print it. `mcp` is a Model
  Context Protocol server on standard input and output (`mcp/`),
  registered by `.mcp.json` from the copy `cargo xtask mcp` puts in
  `target/mcp/`, through whose tools an agent debugs a program: each
  `debug_start` opens a numbered session, which every other tool names
  by `session` -- left out while one is open -- and which lasts until
  `debug_stop` or the server's end, the sessions served concurrently,
  each by a worker thread of its own that a `debug_pause`, a
  `debug_stop`, a cancellation and the server's end reach during a wait,
  one writer thread owning standard output; a session runs its program
  in a child `ns-next run --debug-connect` the server is a DAP client
  of, and each stop is answered as a summary in text; `debug_start`'s
  `trace`, `trace_filter`, `listings` and `listing_filter`, passed on as
  `--trace`, `--trace-filter`, `--print-<kind>` and `--print-filter`,
  have the child write `--trace-file` into a file of the server's in the
  user's own directory, never its output (`traces/<server>/session-<n>.trace`,
  claimed by a lock the server holds and deleted at `debug_stop`;
  `trace_files.rs`), every summary of a traced session carrying one
  `trace:` line of its size and counts, and four tools answer it from an
  index that follows the file and keeps no listing (`trace_index.rs`):
  `debug_trace`, the overview, `debug_trace_method`, a method's journal,
  `debug_trace_listing`, a window of one listing, and
  `debug_trace_events`, the events filtered, a method named in the tools'
  grammar or by its body number `#<n>`; every answer is bounded by its
  page and by 20,000 characters, a cut one ending in `Showing … — next:`
  and the exact call (`pages.rs`), and `debug_code` answers a window of a
  frame's code through `nsNext/frameCode`; a child runs the server's own
  executable unless `runtime` names another, and the server knows
  nothing of the build (`debugger.md`, "The MCP server", decisions 18
  and 19; `developer-tool.md`, decisions 36 to 39; tests
  `tests/mcp.rs`).
- `crates/ns-analyzer` — the `ns-next-analyzer` binary, everything that looks at
  Newspeak without running it: `lsp`, a language server for `.ns` files
  (diagnostics, semantic tokens, fold ranges, document symbols, formatting,
  hints and their quick fixes, a module's metadata checked as the loader
  reads it -- an id not ending in the class's name, a malformed version,
  an id under `newspeak.` outside the core library's own sources, and as
  a warning a malformed expectation before a parameter
  (`module_metadata.rs`) --, the re-parse after an edit reusing the
  last accepted version's members outside the changed region
  (`incremental.rs`, `attach_read_members_comments`, an in-place splice
  that `give_back` undoes), falling back to `parse_for_editor` when the
  region would cover more than 80% of the text (`REGION_SHARE_PERCENT`)
  or the change touches a header, a delimiter or the dialect
  (`editor-support.md`, "Incremental recovery"), a negative radix number
  written with a leading `-` as a warning with the fix that writes the
  sign after the `r` (`radix_sign.rs`), and a hover with a declaration's signature,
  doc comment and `:module:`);
  `dump-tokens`, which the JetBrains plugin's lexer is checked against;
  `dump-syntax`, each file's abstract syntax or refusal as one JSON line
  the formal model reads back byte for byte, a module's with what
  `parse_for_editor` answered beside it (`syntax_dump.rs`);
  `parse`, `parse-corpus`, `disasm` and `inspect`;
  `bench-parse`, which times the lexer, `parse` (NewspeakNext apart) and
  `parse_for_editor` over the `.ns` files `parse` accepts below
  `corpus`, `goldens`, the core library and `benchmarks`, in a release
  build only (a debug build refused with exit status 2 but under
  `NS_NEXT_BENCH_PARSE_DEBUG=1`), `--json` its figures for the nightly
  run's summary, or with `--per-file` each file's medians (`--csv` for
  comparing two trees) (`commands/bench_parse.rs`; `frontend.md`,
  "Benchmarks"); and `fmt`, the one command
  that writes, which rewrites `.ns` files in the formatter's layout
  (`--check` only lists the files that would change), converting each
  module first into the dialect `--to` names, `Newspeak3` or
  `NewspeakNext`, a file the converter refuses reported with its rule
  and place and left as it was. The server's own
  request `newspeak/breakableLines` answers the lines a line breakpoint
  can stand on, and their block variants, from
  `Interpreter::breakable_statements` (`breakable.rs`), and for a shipped
  module's exact text from `Interpreter::shipped_breakable_statements`,
  compiled on a
  worker thread of 64 MiB that bootstraps an interpreter of its own, and
  answered `null`, uncompiled, for a module nesting more than 20,000
  sends -- the chain guard, until the compiler walks a chain link by link
  (`editor-support.md`, "Breakable lines"). Its requests
  `newspeak/methodNames` and `newspeak/moduleIdentity`
  (`method_names.rs`) answer a document's methods by the tools' names,
  with their ranges, and its module's id and version as the loader gives
  them, by which the plugin watches methods (`editor-support.md`,
  "Method names"); its command `newspeak.convertDialect`
  (`workspace/executeCommand`) an open document, or a text the command
  carries, converted into a
  dialect, the edit or the refusals (`editor-support.md`, "Converting
  between the dialects"); and `newspeak/expressionAt` (`expression_at.rs`) the
  expression the debugger's value hint evaluates at a position, a
  selector's send with its receiver, a name read, a cascade's later
  message after the variable it goes to, `null` where nothing is, with
  the code body a frame must stand in to read its names as its text
  does and the bodies inside it that declare one again, by which the
  plugin shows no hint for a frame elsewhere (`editor-support.md`, "The
  hover's expression"). It never runs a program: `disasm` compiles a module or
  decodes an image, `inspect` reads an image without loading it, and neither runs
  the program's code (the interpreters `disasm` and the breakable lines
  bootstrap instantiate only the shipped core library). Its server dependencies
  (`lsp-server`, `lsp-types`) stay in this crate and never reach `ns-runtime` or
  `ns-next`; `serde_json` is shared by `ns-analyzer` and `ns-cli` (the project
  file is JSON) (`docs/design/editor-support.md`). `hints/` holds the hints:
  a local that can take its first value in its declaration, a local that
  can be read-only, each with its fix, and `apply_all`
  (`docs/design/editor-support.md`, "Hints").
- `crates/ns-tooling` — what `ns-next` and `ns-next-analyzer` share: loading and
  resolving a source file, collecting `.ns` files, printing diagnostics,
  the conversion between byte offsets and lines and UTF-16 columns the
  language server and the DAP agent share (`lines.rs`), and
  the start check of the processor's x86-64-v2 features (`processor.rs`). It is a crate
  of its own so the analyzer's server dependencies never reach `ns-next`; it depends
  on `ns-syntax` and `ns-runtime` only.
- `crates/ns-memory` — the memory layer (page-range reservation on Windows and
  POSIX), the bump cursor eden's young allocations take their memory from,
  and the JIT's code zone (`code_zone.rs`): one reservation mapped twice,
  an executable view and a writable one its one writer stores through, the
  entry into machine code and the shim through which machine code calls a
  Rust leaf; the cage (`cage.rs`): one reservation aligned to its own
  size, its base drawn from the random source among the aligned
  positions, the system's pick where none is free, whose regions -- each
  claimed whole by one `Reservation` or one zone, the words page by the
  machine words, the entry block and eden's cursor (`WordsPage`,
  `SharedWords`, `in_place.rs`) -- lie at fixed offsets of one another,
  a region the system does not take back whole staying claimed until the
  cage is released (`docs/design/memory.md`, "The cage"); the native
  stack's remaining room, which every entry into machine code checks (`native_stack.rs`);
  whether a strict shadow stack is in force, under which none is entered
  (`shadow_stack.rs`);
  the operating system's random source, for the debugger's token and the
  cage's base (`random.rs`); and the reach record, in a debug
  build, of what a test's process reaches -- the runtime, the compiler,
  platform-dependent code -- by which the stress and Docker gates leave
  tests out (`reach.rs`, re-exported as `ns_runtime::reach`). The only crate with `unsafe`; `ns-runtime`, `ns-assembler`,
  `ns-tooling` and `ns-analyzer` forbid it.
  The heap's object space is its user (`docs/design/memory.md`, "The memory
  layer", "The object space"), and the JIT (`execution.md`, "Executable
  memory").
- `crates/ns-assembler` — the abstract machine operations the JIT emits,
  double-precision ones among them (SSE2 and SSE4.1's `roundsd` on x64,
  a `FloatRegister` and float conditions with their own flags contract),
  and two encoders, x64 (`x64.rs`) and AArch64 (`aarch64.rs`, which keeps
  `x16`, `x17`, `x18` and `x30` for itself), knowing nothing of the VM:
  labels, branches sized in one pass, a stated contract on the condition
  flags, the call convention's operations (`enter_called` begins every
  address a call reaches, `jump_into_called`, `call_unentered`), every
  encoding constant named and sourced (Conventions, below), every encoding
  checked against `iced-x86` and `yaxpeax-arm`, its dev-dependencies --
  and normal dependencies of `ns-cli` alone, each only for its target
  architecture, which decodes listings with them (`developer-tool.md`,
  decision 4) (`execution.md`, "The foundation and the one extension point").

`xtask/` — the repository's own tasks, run as `cargo xtask <task>`: the gates
of "The gates" below, grouped; `shipped-code`, which writes that
artifact (`--check` only says whether it is current); and `mcp`, which
builds and starts nothing: it copies `target/debug/ns-next` to
`target/mcp/` when no copy is there, and `.mcp.json` starts the server
from that copy, so that neither the server nor its programs lock the
build; refreshing it is deleting `target/mcp/` while no server runs from
it and running the task again (`mcp.rs`; `debugger.md`, "The MCP
server", "Starting it"); and `spec`, which checks the specification's
book -- every rule identifier well formed and unique, every chapter in
`SUMMARY.md`, every test's reference, every link and every pointer naming
a rule, and every VM invariant protecting a rule of the first four parts
and named by a test, a detector or an `Undetected:` line, the table of
detectors held to the stress modes -- and
renders it with mdBook into `target/spec/html/index.html`, each rule
listing the tests and detectors that name it, which `.github/workflows/spec.yml` runs
and publishes on GitHub Pages at every push to `master` that can change
the book, together with the nightly benchmarks' history, for which it runs
after every benchmark run that left scores too (`spec.rs`, the VM
invariants' checks in `spec/invariants.rs`; `specification.md`);
`references`, which downloads the reference papers the repository names
but does not carry into `docs/references/`, which `.gitignore` keeps out
of the tree, each held to its SHA-256 (`references.rs`;
`docs/references/PROVENANCE.md`); `grammar-blocks`, which writes the
grammar and lexical chapters' generated regions
(`docs/spec/language/grammar.md` and `lexical-structure.md`, each
between `<!-- generated: <rule> -->` and `<!-- end generated -->`, a
`lex.` rule's in the lexical chapter) as the formal model's
`generate-grammar` prints them, which the `lean` group checks current,
each under its own rule and no code block outside one but the lexical
chapter's four tables, `reserved-words`, `words-with-tokens`,
`special-characters` and `next-reserved-words`, which `ns-syntax`'s tests read, the blocks read by
`pulldown-cmark` at mdBook 0.5.4's version and with its options, a
dependency of xtask's alone (`grammar_blocks.rs`; formal-model.md, "The
book"); and `issues`, which writes the index
of the open issues into `docs/issues/README.md` and with `--check`, the
commit gate's step, checks the issue files -- every header, every body's
headings and width, a closed issue's `### Resolution` and `### Rationale`
at its end, every
number, every `related` number named back, every link and path to an
issue, every `Open:` paragraph naming open issues only -- and that the index is current (`issues.rs`; the
file's form in `docs/issues/TEMPLATE.md`).

`docs/spec/` — the specification of ns-next, an mdBook of Markdown
chapters: an informal overview, the language (its lexical structure,
grammar and semantics), the run-time semantics as abstract operations,
the bytecode -- each instruction's page, its register effects, its wire
encoding and its eight-byte form, and the rules the image decoder checks
on a body, the tables held to the code by tests -- the image format --
its encodings, header, sections, tags and structure, the tags and the
structure held to the code by tests, the rules the decoder checks on an
image, the bounds of a load and the operations that load and write one
-- and the VM invariants, the internal rules whose breach makes a rule
of the other parts false without a program seeing why, each `vm.*` rule
saying what it protects and what finds its breach -- tests, the
chapter's table of detectors (the stress modes, a debug build's checks,
the Rust compiler's) or an `Undetected:` line with the reason; each
normative rule preceded by an identifier line
`r[lex.comment.line]`, and an appendix of the differences from Bracha's
Newspeak -- the ones adopted as ns-next's own rules and the gaps, the
constructs not built yet, each a rule whose identifier holds `gap` --
which is the book's source and no longer its measure (`docs/design/specification.md`).
`CLAUDE.md` and the documents under `docs/` point at a rule as `` `r[image.bound.sizing]` ``,
and `cargo xtask spec` refuses a pointer that names no rule of the book.

`formal-model/` — the formal model, a Lean 4 project no crate depends on
(`docs/design/formal-model.md`): the grammar modelled and proved, held
to `ns-syntax` by differential tests, the book's grammar and lexical
productions generated from it, built in two batches, the lexer and the
grammar, but for two proofs its plan named, every production reachable
and productive
(`docs/issues/0423-not-every-grammar-production-is-proved-reachable-and-productive.md`)
and the printer's round trip
(`docs/issues/0424-the-printers-round-trip-is-proved-by-no-formal-model.md`);
its later layers -- the static semantics, the dynamic semantics, the
runtime's algorithms and a type checker, issues 425 to 428 -- come
after splitting at a fast path's merge and hot swap (`docs/OPEN-WORK.md`,
"Next"). The library `FormalModel`,
whose root `FormalModel.lean` imports every module of the model, holds
the dialects, `Dialect` and `dialectOfLanguageId`
(`FormalModel/Dialect.lean`), and the lexical structure under
`FormalModel/Lexical/` (formal-model.md, "The lexical model"), which
takes the dialect: the book's lexical rules as a declarative
segmentation, `Segments dialect`, proved deterministic, and the lexer
`lex dialect`, proved in every dialect to compute its one solution
(`lex_sound`, `lex_complete`, `segmentation_exists_unique`), and
`dialectOfText`, the dialect a text decides before its first token, as
`ns-syntax`'s `dialect_of` does (`TextDialect.lean`); the lexical
chapter's productions as data, `production`, each a
`CharacterExpression` read as a parsing expression grammar over
characters by `Matches`, and each proved equal to the segmentation's
relation for its rule (`identifier_matches` to `symbol_matches`,
`ProductionsEquivalence.lean`; formal-model.md, decision 45);
`projectToRust`, the model's tokens projected onto `ns-syntax`'s, proved
to hide no token and compiled as one pass over the text (`@[csimp]`
`projectToRust_eq_projectToRustLoop`); `lexReading`'s pieces of a
refused text, which the differential run compares, proved a chain of
steps and the refusal the reading meets after them, the
interpolations open carried as a stack (`lexReading_refused`,
`StepChain`, `RefusedAt`); and the
generated texts' catalogue of atoms, proved to read back as themselves
(`lex_print_arranged`); and under `FormalModel/Grammar/`
(formal-model.md, "The grammar's alphabet and the abstract syntax") the
grammar's alphabet -- `GrammarToken`, a token with its spelling, and
`tokensOf`, proved to keep the lexer's tokens (`tokensOf_covers`) --
decision 28's two splits, `splitClosingAngle` and `splitDoubleBar`, each
proved to cover the token it splits with what `lex` reads after its
first character in the module's dialect (`SplitCovers`), the rules a
refusal names (`RefusalRule`), and the abstract syntax, `ns-syntax`'s
AST without layout, a chain of messages one send, with the JSON
`dump-syntax` writes and `FromJson` reads strictly (formal-model.md,
"The abstract syntax as JSON"), and `abstractOf`, a derivation tree's
abstract syntax, layout changing nothing it says
(`abstractOf_layout_free`, `Abstract.lean`), every valid tree having one
(`abstractOf_of_valid`, `AbstractTotal.lean`), and a float literal's
value the nearest binary64 number, a tie to even
(`nearestBinary64_isNearest`, `NearestBinary64.lean`); the grammar of
both dialects as a declarative relation, `Derives dialect`, one
constructor an alternative, a rule of NewspeakNext's own a constructor
holding in its dialect alone, each
point where the PEG's order, a predicate or a greedy part decides a
premise of its alternative (`Derivation.lean`), its side conditions on
the derived tree and a valid module, `Valid` (`Conditions.lean`; "The
grammar as a declarative relation"); the book's PEG with labeled
failures as data, `grammarTable` (`PegTable.lean`), one table whose
NewspeakNext arms hold in its dialect alone, its interpreter
(`Peg.lean`) and the reference parser `parse`, the table proved
admissible (`Admissible.lean`; "The reference parser"); the reference
parser proved, in both dialects, sound and strongly complete for the
relation
(`parse_sound`, `parse_complete`, `Exclusion.lean`, on `Weight`,
`Levels`, `Stability`, `Brackets`, `Semantics`, `FrameLoop`,
`Soundness`, `Completeness`, `Shapes`, `FirstFollow`, `Starts`,
`Lockstep`, `SiteCheck`, `Points`, `Deeper` and `ClassSide`), the
grammar unambiguous (`valid_unique`), the labels changing no derivation
(`labels_change_no_derivation`), its refusals sound
(`parse_refusal_sound`, `Unambiguity.lean`), and the lexer composed with
it, `parseText` and `parseCodeBodyText` (`parseText_spec`,
`Composition.lean`; "The reference parser's theorems"); each premise's
predicate as the book writes it, proved to read the same declaratively
and as the PEG (`PremisePredicate`, `Lookaheads.lean`); and the
generated programs, each it writes proved to parse back as exactly its
tree (`parseText_print`, `Generate.lean`, `GenerateProofs.lean`);
`formal-model/README.md`, "The layout", names each module. Eight
executables run it: `lake exe check-axioms` (`CheckAxioms.lean`), which
fails naming every constant a module of the model declares -- theorems,
definitions and instances alike, whatever its namespace, `private` ones
included -- that depends on an axiom beyond `propext`,
`Classical.choice` and `Quot.sound`, a `sorry` or a `native_decide`
among them, every one whose compiled code another function replaces
(`implemented_by` or `extern`, but the `ctorIdx` Lean generates for an
inductive type), and every file under `FormalModel/` the root does not
import (formal-model.md, "Trust"); `lake exe lex-file <path>`
(`LexFile.lean`), the compiled lexer, which prints a file's pieces one a
line; `lake exe lexer-differential <dump.jsonl>`
(`Differential/Lexer.lean`), which compares `ns-next-analyzer
dump-tokens`' documents with the model -- every token and every comment,
its kind, bytes and metadata bit, where the model accepts a text, the
first refusal by rule and byte and the tokens and comments before it
where it refuses one -- and fails on any disagreement; and `lake exe
generate-lexical [--dialect <dialect>] --random <count> --seed <seed>
--exhaustive <length> <out-dir>` (`Differential/GenerateLexical.lean`),
which writes the generated texts of a dialect (formal-model.md, "The
differential run"); and `lake exe syntax-round-trip <dump.jsonl>`
(`Differential/SyntaxRoundTrip.lean`), which decodes each line
`dump-syntax` prints with `FromJson` and writes it again with `ToJson`,
failing on any byte that differs; and `lake exe syntax-differential
<dump.jsonl>` (`Differential/Syntax.lean`), which parses each file the
dump names with `parseText`, or a code body with `parseCodeBodyText`,
and compares the abstract syntax where the model accepts and the rule
where it refuses, and the dump's `editor` with decision 16's two
properties, failing on any disagreement; and `lake exe generate-syntax
--random <count> --seed <seed> --exhaustive <length> <out-dir>`
(`Differential/GenerateSyntax.lean`), which writes the generated
programs, each it claims parsed back as exactly its tree
(`parseText_print`); and `lake exe generate-grammar`
(`Differential/GenerateGrammar.lean`), which prints the book's grammar
blocks, for each rule the grammar as `Derives`'s constructors state it
-- read off the relation by an elaborator as the module is built, each
premise as its predicate in `Grammar/Lookaheads.lean`, proved to hold
where the premise does read declaratively and as the PEG reads it, a
constructor or premise it cannot print failing the build -- and the PEG
as `grammarTable` states it, and the lexical chapter's productions as
`production` states them (formal-model.md, "The book"). The library and
the executables build with `warningAsError`, so a `sorry` already fails
`lake build`. Its toolchain is pinned by `lean-toolchain` to a stable
release, Batteries and Plausible by `lake-manifest.json` at the tags
made for it, an upgrade a commit of its own; Lake's directory `.lake/`
is gitignored. A declaration that states a rule names it in a line `--
spec: <rule>` directly above its `theorem`, `def`, `inductive`,
`structure` or `abbrev` -- never an `example`, which no check sees --
attributes and modifiers allowed before the keyword and a line inside a
block comment not read, which `cargo xtask spec` holds to the book as a
test's `// spec:` line, the book listing the declaration beside the
rule's tests.

`editors/jetbrains/` — the JetBrains plugin (Kotlin, Gradle wrapper inside): a
lexer mirroring `ns-syntax`'s, compared against it token by token over every
module (`LexerComparisonTest`), the connection to `ns-next-analyzer` (Reformat
Code included, through the server's formatting, and Convert to
NewspeakNext and to Newspeak3, through its `newspeak.convertDialect`, in a
"Newspeak" submenu of the Code menu, the editor's and the project view's
context menus, the last converting the selected files and folders), a structure view of its
own over the server's document symbols, the shipped modules as the
library "Newspeak Core Library", written by the `ns-next` it runs
(`library/`), and the debugger (`debugger/`): a
DAP client of its own (`dap/`, on the platform's Gson), Debug on a run
configuration through an `XDebugProcess` that starts `ns-next run
--debug-connect` against a socket it listens on and acts only on the
process it started, named by its PID and a one-time secret, and three
breakpoint types -- line breakpoints on the
server's breakable lines with block variants and pass counts, method
and exception breakpoints, and Show Frame Code, a stopped frame's code
in an editor tab that follows the selected frame (`debugger.md`, "The
JetBrains plugin"); and the developer tool (`devtool/`): a run
configuration's "Developer Tool" tab of trace categories and listing
kinds and a project-wide list of watched methods, named by the server's
`newspeak/methodNames`, from which Run and Debug pass `--trace`, the
print options, their filters and `--trace-file` with a temporary path;
a reader that follows the file into a `TraceRun` off the event dispatch
thread; the "Newspeak JIT" tool window, a tab per traced run with
Methods, Events, Code, Inlining and Profile; and in the editor, a state icon at
each method's header and inlay hints at the sends, stale by the
bodies' checksums, and code listings in editor tabs, linked to the
source statement by statement (`developer-tool.md`, "Stage 3: the
developer tool in the IDE"). A run configuration's further runtime
options are ns-next's own but those the Developer Tool tab owns, placed
after the subcommand, `--debug-connect` and the tab's options, before
`--script` (`editor-support.md`, "The project file and running
projects").

`benchmarks/are-we-fast-yet/newspeak/` — the fourteen Are We Fast Yet benchmarks,
Primordial Soup's Ton80 Richards and DeltaBlue, their harness and the SOM
collection library they share (`Som.ns`), one
project, with their Java counterparts under
`benchmarks/are-we-fast-yet/java/`, compiled with plain
`javac`, and their Python counterparts under
`benchmarks/are-we-fast-yet/python/`; `benchmarks/micro/` — the
microbenchmarks `ns-next bench` times.
Both are held to the outcomes recorded beside them, the Java and Python
counterparts to the same record, by
`crates/ns-cli/tests/run_benchmarks.rs`, in the nextest profile
`benchmarks-verify` only, which verifies them and measures nothing
(`docs/design/execution.md`, "The Are We Fast Yet benchmarks"). Every
night that `master` changed, and by hand, `.github/workflows/benchmarks.yml`
times the Java, the Python and the Newspeak ports one after another on a
Linux runner by the baseline's protocol and writes how ns-next stands
against Java and CPython into the run's summary
(`.github/scripts/benchmark_summary.py`), the scores into an artifact;
a shared runner's numbers show a large regression, never a small change
(`execution.md`, "Against Java and CPython"). Every timed run of `master`
is a point of the page <https://b-strauss.github.io/ns-next/benchmarks/>,
which `.github/scripts/benchmark_history.py` and the one file
`benchmark_history.html` beside it make: the scores are kept on the website
alone, `benchmarks/history.json`, and made again at every publication as a
union with the artifacts' (`execution.md`, "The history on the website").

Read `docs/design/README.md` first — it maps the living design documents and says
how much of each aspect exists. `docs/PROGRESS.md` is the milestone chronology.
`docs/OPEN-WORK.md`'s "Next" names the next piece of work, `docs/ROADMAP.md`
the road to a high-performance VM, and `docs/issues/` everything else still to
be done, one file an issue (`docs/issues/README.md`): file one when a review,
measurement or design leaves something open that belongs to a future topic or
to none the branch works on, and close one -- its file kept, its header saying
`status: closed`, when and by what, its body ending with a `### Resolution`
that describes the solution as it stood then and a `### Rationale` that says
why -- in the commit whose work
closes it. A finding the branch's own work
caused that belongs to its topic -- a small defect, a missing test, a gap a
review names -- is fixed on that branch before it is merged, not written there,
Minors and a re-review's residuals included, each residual by one more fix
commit; a skill's instruction to park findings or to allow a single fix wave
does not apply to them, and the cost of a fix -- a fixture regenerated, gates
run again -- is no reason to leave one. The rounds have no fixed number and
do not run on without end: what the findings show decides, never their
count, and findings that are one cause in new shapes get the cause fixed
instead of the next case. A finding older than the branch in
something it does not work on goes to the user, who says where it belongs.
A finding that shares its cause with one the branch made, or lies in the
mechanism the branch works on, is the branch's own, however old it is: it
is fixed there without asking, and the ruling is recorded.

## Invariants that are easy to break

Each has already produced a real defect. An entry states its rule in short
and points at the book's rules that state it in full, as
`` `r[vm.heap.barrier]` `` --
the `vm.*` ones in `docs/spec/vm-invariants.md`, each saying what it
protects and what finds its breach -- then names the code that enforces
it and the design document's section with the mechanism and its history.
Read that section before changing code the rule governs.

**Program outcomes are pinned, not re-derived.** Every `goldens/**/*.ns`
is held to the `status`, `stdout` and `stderr` in the `.toml` beside it, under
both the optimized and the reference lowering, and `run-corpus` likewise. A
change that alters one is a behaviour change: establish that the new output is
right before updating the golden, never because the code now produces it
(`docs/design/README.md`, "The goldens"; `compiler.md`, "The reference lowering").
A new golden's `.toml` is recorded with `NS_NEXT_NO_JIT=1`, from the
interpreter, so that machine code is held to what it never produced.

**`vm.rs` holds no dispatch logic.** Send, `doesNotUnderstand:`, lexical, super
and native dispatch, frame construction, `instantiate` and the inline caches live
in `interpreter/`; the VM's loop only calls them, so both lowerings and
machine code reach the same dispatch and raise the same errors
(`r[runtime.send]`, `r[runtime.lookup]`, `r[vm.dispatch.cache-records-lookup]`).
Never copy dispatch logic, lookup logic or error text into `vm.rs` or
`compiler/`; widen to `pub(crate)` instead. A send hands `feedback_base`,
`family_size` and the `CallSite` to `interpreter/inline_cache.rs` and does
nothing else with them; `SendMirror`'s arm calls
`interpreter::mirror::send_inlined`, which decides the leaf.

**Compiling an already-resolved module can never raise a `NewspeakError`.** It is
a total, deterministic lowering; a compiler-invariant violation is `panic!` /
`debug_assert!`, and a program-level error is deferred into a literal that
raises when it runs (`Literal::UnresolvedIdentifier`, `Literal::BodyTooLarge`,
`Literal::Unbuilt`), so a method never run never fails (`r[vm.compiler.total]`,
`r[vm.compiler.register-count-checked]`, `r[bytecode.limit.too-large]`;
`compiler.md`, "Compilation cannot fail").

**An expression's value register must still hold that value when its consumer
executes.** A named local's register is live storage, which `lower_operand`
and an assignment through a setter copy whenever something lowered afterwards
can write it -- including a setter send that runs user code before the very
next instruction. Whether something can is a question about the register
(`a_send_can_write(register)`), not the send: only an assignment in the same
body, inlined blocks included, and the fallback closure of an inlinable
conditional that assigns the local can, and parameters and immutable locals
are never copied (`ScopeStack::resolve_setter`, `lower_assign`'s
`debug_assert!`s against `read_only_locals`). Getting it wrong is silent wrong
output at exit status 0 (`r[vm.compiler.value-register]`,
`r[vm.compiler.read-only-locals]`, `r[vm.compiler.simultaneous-temporary-writable]`,
`r[vm.compiler.fallback-closure-by-reference]`; `execution.md`, "Fewer
protective copies").

**A register a frame needs no more is dead, a variable past its last read
included, and only the collector's pre-pass makes it safe to trace.**
Neither a push nor a pop writes a scratch register or the slots a callee
gives back, so the pre-pass every trace of the stack makes
(`Heap::trace_stack`) writes `Word::DEAD_REGISTER`, in every build, into
each register `bytecode::leftovers` answers. A suspension drops the same in
its copy; a divorce asks `Returned` and drops only in the object of a frame
that retains its registers, any other keeping `nil`; and an exit of
optimized code writes the dead word into every register its point does not
list but the body's own arguments, which its sender stored. A register
wrongly called dead is a wrong value at exit status 0, one wrongly kept an
object held longer or a stale handle traced. What is asked is `leftovers::Asked`: `Before` the instruction the
frame stands at; `InSend` where its callee delivers; `Returned` at a
divorce; `Tainted`, the leftovers alone, while a debugger or an evaluation
keeps every variable. A callee's argument is its sender's slot, dead only
where the sender needs it no more either. Whatever looks into a frame from
outside asks `Heap::activation_held` or `Heap::frame_held`; what the runtime
reads of a frame without an instruction naming it goes into the list at
`leftovers::answer_all`. A new instruction declares its register effects
in `bytecode.rs`'s exhaustive matches (`registers_read`, `register_written`,
`jump_target`, `falls_through`, `successors`, `Instruction::argument_slots`,
`Instruction::sent_message`), and a lowering that inlines a block with
temporaries records the stretches its registers live over, or the analysis
misjudges it
(`r[vm.activation.dead-registers-nilled]`, `r[runtime.memory.variable-lifetime]`,
`r[vm.activation.debugger-reads-no-dead-register]`,
`r[vm.activation.top-at-window-end]`,
`r[vm.activation.suspension-copies-registers]`,
`r[vm.compiler.register-effects-declared]`,
`r[vm.compiler.argument-slots-top-live-registers]`,
`r[vm.compiler.inlined-temporaries-fresh]`,
`r[bytecode.register.leftovers]`, `r[bytecode.register-effects]`,
`r[bytecode.register.inlined-lifetimes]`,
`r[bytecode.verify.leftovers]`, `r[bytecode.verify.inlined-lifetimes]`;
`compiler.md`, "What a callee leaves", "What a body still needs",
"Control-flow inlining"; `memory.md`, "What the collector traces").

**An image is untrusted input.** No byte sequence may panic or abort the
process: validate every id, tag, count and length before it indexes, allocates
or slices, bound any recursion the input controls, and never add a
pre-allocation not bounded by `bounded_count`; the decoder sizes every record
from its own bytes before it allocates and fills each placeholder in place,
and `image::load` verifies and reconciles before any decoded code runs
(`r[image.untrusted]`, `r[image.bound.sizing]`, `r[image.bound.linear]`,
`r[vm.heap.no-recursion-over-input-depth]`, `r[vm.image.code-runs-after-stamping]`;
`image-format.md`, "Verification", "Two passes"). The graph is allocated old
after one tenure between entries, the shipped names checked and the binary's
own objects built before it, so nothing collects while its placeholders exist
(`r[image.load.shipped-world]`, `r[vm.image.nothing-collects-while-placeholders]`;
`image-format.md`, "The image under generations"); the peak of a rejected load
is `memory.md`'s, "The amplification bound of a rejected load", derived in
`decode_value`'s and `texts::decode`'s doc comments. The guarantee covers
decoding only: `ns-next load` runs the application's code under the depth
limit (`r[image.run]`, `r[runtime.depth-limit]`).

**Every store into an existing object goes through `heap.rs`'s store
accessors and their write barrier, or, in machine code, through the
inline barrier (`MacroAssembler::store_with_barrier`), which makes the
same decision and calls `Heap::remember` through a leaf.** A scavenge reads
only the young objects and the remembered old ones, so a store into an old
object any other way leaves the young object it names unreachable --
moved or reclaimed, silently, at exit status 0. Only an initializing store
into an object just allocated skips the barrier, which is why every old
allocation outside the image decoder is born remembered; besides those, only
the collector's own rewrites and the bulk forward behind `become:`
(`Heap::forward_identity`), which keep the remembered set themselves, and the
replacement of resolved futures, which runs only before a full collection
empties the nursery, write words without it (`r[vm.heap.barrier]`,
`r[vm.heap.frame-copies-remembered]`, `r[vm.heap.old-allocations-born-remembered]`,
`r[vm.heap.remembered-set-exact]`, `r[vm.heap.bulk-forward-atomic]`,
`r[vm.heap.resolved-future-replaced-in-fields]`; `memory.md`, "Generations").

**Every mover realigns an `AlignedBytes` object's data.** A `ByteArray`'s
data begin at the first 32-byte address in its block, an offset never stored,
so whoever copies such an object to another address -- the scavenger's
`copy`, the compaction's slide, `MOVE_OBJECTS`'s shift, and any new
mover or format aligned the same way -- realigns it through
`heap/object.rs`'s `realign`, or the data read wrong bytes at exit status 0
(`r[vm.heap.every-mover-realigns]`; `memory.md`, "Every mover realigns a
`ByteArray`'s data").

**A wire tag is assigned once and never renumbered or reused.** Every tag lives in
`crates/ns-runtime/src/image/opcodes.rs`, pinned by `tests/opcode_tags.rs`, so
that a stale artifact never decodes into a different, valid program
(`r[bytecode.wire.tag-assigned-once]`, `r[image.tags]`).

**A handle means nothing against a `Heap` that did not mint it, nor across a
move.** An `ObjectReference`, `ClassReference` or `FrameReference` is a byte
offset into its heap's object space, an `ActivationReference` a word offset on
its activation stack: never hold one across the death of its interpreter, reach
the real `Heap` (a `&Heap` parameter, or `interpreter.enter` while it lives),
let a reader of compiled code alone take the mixin (`compiler.md`, "Readers of
compiled code take the mixin"), and keep a value across a run only as a `Root`.
A new Rust-side field holding a handle or a stored `Word` needs its `Trace`
impl, and a new pointer word in an object its format's arm in
`heap/object.rs`'s `pointer_ranges`; the origin guard, the move epochs and the
stress modes catch a miss in a debug build only (`r[vm.handle.space-relative]`,
`r[vm.handle.host-holds-only-roots]`, `r[vm.handle.stored-only-when-current]`,
`r[vm.handle.only-where-rewritable]`, `r[vm.heap.roots-complete]`,
`r[vm.heap.format-decides-pointer-words]`, `r[vm.compiler.code-holds-no-handle]`;
`memory.md`, "A handle is space-relative", "What the collector traces", "The
stress mode `MOVE_OBJECTS`").

**The brand is the compiler's, and needs no cast.** `World::enter` hands the
`Mutator` to a closure generic over `'gc`, in safe Rust: never add a public way
to change a handle's brand (`heap::value`'s `pub(super)` `at_rest`/`branded` are
the only conversions; there is no `unbind`), never give `Mutator` a way to
reach the `Interpreter`, and keep `Heap::load` and `Heap::store`, whose `Word`
carries no brand, `pub(crate)`. Three `compile_fail` doctests on
`Interpreter::enter` pin it (`r[vm.handle.nothing-carried-across-safepoint]`,
`r[vm.heap.no-native-frame-below-safepoint]`; `memory.md`, "The brand").

**A running activation is an `ActivationReference`; only a `FrameReference` is
ever stored.** An activation's offset is reused after its pop, so a closure's
captured frame, a frame object's sender and home and an image record take a
`FrameReference` (`Heap::reify`), and the run loop pops every activation it
runs on every exit (`r[vm.handle.activation-never-stored]`,
`r[vm.activation.reify-once]`, `r[vm.activation.marriage]`,
`r[vm.activation.divorce-on-pop]`, `r[vm.activation.run-balanced]`). **Every
instruction that reads or writes another frame's registers by reference must
answer its depth, never 0, in `bytecode::outer_reach_of`, and its eight-byte
form in `bytecode::compact::narrow_outer_reach`**, or the frame drops its
registers on return and every read answers `nil` at exit status 0; both
matches are exhaustive, and the round-trip tests' `assert_derived_as_decoded`
holds the two to each other (`r[vm.activation.outer-reach]`,
`r[vm.compiler.reach-derived-never-read]`; `execution.md`, "Activations",
"Closure conversion").

**An unwind target is a `FrameReference`.** Non-local return, `return:`,
`resume:`, `retry` and the depth reserve name the target's frame; the unwinder
asks `Heap::frame_activation` afresh each time it carries on, because `ensure:`
and `ifCurtailed:` blocks run meanwhile and can reuse the offset. Release builds
do not check generations (`r[vm.activation.unwind-target-is-frame]`,
`r[vm.activation.depth-reserve-held-by-frame]`, `r[runtime.unwind]`;
`execution.md`, "Unwinding").

**Never `{:?}` a `Value`, and never `.unwrap()` / `.expect()` / `{:?}` an
`EvaluationResult`.** Use `Heap::describe` in Newspeak-facing text. `Signal`,
`HostSignal`, `HostError` and `Root` have no `Debug` on purpose, so these do not
compile; tests use a local `expect_ok` helper — copy a neighbour's.

**A class object is per enclosing instance; behaviour is the
`MixinApplication`, shared.** The application cache is keyed by the
superclass's *application*, never by its class object, or every instance mints
its own application (`r[semantics.class.per-enclosing-object]`,
`r[vm.dispatch.application-cache-key]`, `r[vm.dispatch.guard-names-dependency]`;
`object-model.md`, "Three layers, not one").

**Compiled code lives on the mixin, and `Instruction::InitializeSlot`'s
`own_index` is mixin-relative**, resolved against the `slot_base` of the
application the activation was *entered* at, never the class object's current
one, because one mixin's code is shared by every application of it
(`vm_initializer.rs` pins it; `r[vm.compiler.mixin-relative-slot-index]`,
`r[vm.dispatch.entered-level-successor]`; `compiler.md`, "One body per mixin").
**Every slot access whose index was decided without looking at the receiver
checks a recorded guard first** -- the own-slot instructions, a private or
super slot accessor, a super send's `doesNotUnderstand:` slot handler -- a guard
recorded only for a receiver verified to have the level and a nested class's
hidden cache slot looked up again after its superclass clause ran, or a
receiver the bulk forward replaced is written in the old layout at exit status
0 (`r[runtime.slot.guard]`, `r[vm.dispatch.slot-guard-checked]`,
`r[vm.dispatch.nested-cache-slot-relooked]`, `r[vm.machine.own-slot-access-guarded]`;
`object-model.md`, "What a slot access checks"). A customized copy's own-slot
reads and an inlined callee's field accesses (`Node::OwnSlotLoad`,
`End::ReturnUnlessNil`, `Node::FieldLoad`, `Node::FieldStore`) take no guard,
since the copy's entry or the type-case verified the application, a forward
ends the frame's optimized code and the decoder holds every program instance
to its application's slot count; an inlined scope's own-slot templates keep
theirs (`r[vm.machine.unguarded-slot-reads-verified]`,
`r[vm.machine.copy-per-receiver-and-level]`, `r[image.verify.program-instances]`,
`r[vm.heap.instance-has-application-layout]`; `execution.md`, "Speculation",
"Own slots at fixed offsets", "Inlining", "The snapshot tree and the plan";
`image-format.md`, "Verification").

**`outer` walks the *lexical* declaration chain, never the receiver's dynamic
class** — `current_class`, then each class object's declaring-class field
(`Heap::class_declaring`), a level a `<:` clause adds taking its enclosing
object and declaring class from the class the clause names
(`interpreter/nested.rs`, `build_applied_levels`). A body-less declaration's
own code -- its full initializer and every block created in it -- starts the
walk at the declaration's own enclosing object and declaring class, decided
from the code (`interpreter/sends.rs`, `lexical_origin`,
`CompiledCode::is_declaration_code`), the applied mixin's code at the level's,
and every code's `super` at the class object's superclass
(`r[semantics.outer.lexical]`, `r[semantics.class.declaring]`, `r[runtime.outer]`,
`r[vm.dispatch.lexical-origin-from-code]`; §5.10; `object-model.md`, "Mixin
application").

**A `<:` clause's message runs with the applying class's factory arguments, just
before the initializer of the level it adds**: its arguments are lowered into
the applying declaration's full initializer, right before the
`InitializeAppliedLevel` that runs that level's own part, and a level a program
reaches from outside -- through a mirror -- runs its mixin's standalone body
instead, never the clause's message (`r[semantics.mixin.clause-order]`,
`r[semantics.instantiation.initializer-order]`, `r[semantics.mixin.standalone]`,
`r[runtime.apply-mixin]`; §6.2; `object-model.md`, "Mixin application";
`compiler.md`, "The three initializer bodies"; pinned by
`goldens/language/class/mixin/mixin_initializer_order.ns`).

**The VM mirror is a capability.** Whoever holds it runs every leaf, so only the
shipped core-library modules reach it (`r[runtime.vm-mirror]`; `core-library.md`,
"The VM mirror is the whole Rust boundary"). Never loosen one of the locks that
keep it there, and never add a way for a program to obtain the mirror, its class
or a `MirrorSend` binding:

- Only `resolver::resolve_kernel` records `Binding::MirrorSend`, and only the
  shipped modules are resolved with it; an edit resolves with `resolve`
  (`r[vm.mirror.binding-only-in-shipped-resolution]`).
- Every shipped module's mirror slot is checked before its instance is
  recorded -- at boot, by `recordShippedModule:` or by the loader -- so no
  program reaches a shipped root, nor the mirror or the kernel instance as the
  argument of a send its receiver may not understand
  (`r[vm.mirror.slot-checked-before-recording]`,
  `r[vm.mirror.one-instance-per-shipped-module]`,
  `r[vm.mirror.root-instance-unreachable]`, `r[vm.mirror.facet-classes-private]`).
- The mirror's class has no declaration and so no name, no program can name
  `Top`, and the factory body's allocation (`instantiate::allocate_for_factory`)
  refuses the mirror's class (`r[vm.mirror.class-unnameable]`,
  `r[vm.mirror.not-instantiable]`).
- The encoder names a shipped object by its declaration
  (`image/shipped_names.rs`) and refuses a graph reaching the mirror, its class,
  `Top` or their metaclasses; the decoder refuses `Top`, `Activation` and every
  other shipped name in a position the rule does not allow; and `SendMirror` has
  no wire tag (`r[image.verify.mirror]`, `r[image.shipped.positions]`,
  `r[image.write.refusals]`, `r[vm.mirror.no-wire-tag]`).
- The bulk-forward leaf refuses the mirror, every withheld value and every
  builtin or shipped instance on either side (`builtins/reflection.rs`'s
  `may_be_forwarded`; `r[vm.mirror.forward-refuses-shipped]`,
  `r[runtime.forward-identity]`).
- The MirrorBuilder refuses every edit to a shipped mixin, in `asBuilder` and
  again in `interpreter/edit.rs`'s `prepare_edit`
  (`r[vm.mirror.shipped-mixins-never-edited]`).

**A cache records what the lookup decided; it never decides.** An inline-cache
hit is `act` on the resolution `resolve_*` answered for the same key, and an
entry holds no handle; anything the key does not cover -- a primitive's payload
check, the class object's builtin field (`Heap::class_builtin`), a method's
`MethodFastPath` -- is read afresh on every send, by `act` and machine code's
stubs alike, and a new such read takes its per-send re-check with it. A method
is changed in place only by the debugger's switch of its fast path, which
invalidates every cache and every optimized copy (`MixinMethod::switch_fast_path`;
`debugger.md`, "A breakpoint in a method with a fast path"); a lazy slot's getter
has no fast path (`Instruction::ReturnSlotIfFilled` instead), and the reference
lowering runs every send uncached and is the oracle
(`r[vm.dispatch.cache-records-lookup]`, `r[vm.dispatch.key-covers-every-dependency]`,
`r[vm.dispatch.caches-hold-no-handle]`, `r[vm.dispatch.method-never-changed-in-place]`,
`r[vm.dispatch.invalidation-after-change]`; `dispatch.md`, "Primitive methods",
"3b — The caches").

**Machine code is a lowering of the interpreter's instructions, never a
second interpreter.** Wherever anything observes a frame -- an exit, a leaf, a
safepoint -- the frame is the interpreter's word for word, so the interpreter
carries on from any exit (`r[vm.machine.observers-after-exit]`,
`r[vm.machine.baseline-frame-current]`, `r[vm.machine.optimized-frame-is-interpreters]`;
`execution.md`, "The baseline JIT's foundation"). What keeps it so
(`crates/ns-runtime/src/jit/`):

- A template (`baseline.rs`) stores into the frame only after its last decline
  or exit, and a leaf (`leaves.rs`) runs no Newspeak code, cannot collect, reads
  no other activation and never pushes; only the miss, initializer, forcing and
  twin leaves compile and install code, the budget leaf's exit
  (`ExitKind::BudgetSpent`) leaves the request to the run loop
  (`jit::find_recompilee`, `jit::optimize_requested`, `jit::point_budget_word`),
  and a leaf answers "re-execute" only before it changed anything but a send's
  argument slots (`r[vm.machine.decline-before-write]`, `r[vm.machine.leaf-contract]`,
  `r[vm.activation.reexecuted-instruction-wrote-nothing]`,
  `r[vm.dispatch.declining-leaf-changes-nothing]`).
- Every body compiles lean and its `MakeClosure` transfers the frame into the
  body's reifying twin, so whether a frame reifies is decided by the copy it
  runs (`MachineFrame::reifies`) and no leaf reifies a frame running lean code;
  a twin is freed, abandoned and replaced with its lean body, never alone, the
  lean body's transfer words written afresh wherever the twin moves; a reified
  frame switches into optimized code only through its copy's optimized twin,
  freed with the copy and alone when something only it relied on changes,
  named by no cell or row (`r[vm.machine.reify-only-in-twin]`;
  `execution.md`, "A frame reifies only in its body's twin", "A reified
  frame enters the copy's twin").
- The cut (`cut.rs`), machine code's non-local return, is the one routine that
  reads and pops activations other than its own: it changes nothing before it
  has found the home among the current stretch's compiled frames, pops each as
  its return would, and otherwise answers the exit, so that the one unwinder
  carries the return (`r[vm.machine.cut-pops-as-returns-pop]`; `execution.md`,
  "Stage 4: closures, non-local return, allocation and the barrier").
- A slot a breakpoint patched lowers as an exit, patching or restoring a slot
  frees the body's machine code and every optimized copy that inlined it first
  (`jit::free_for_patch`), and the optimizing tier neither optimizes nor
  inlines a patched body (`r[vm.compiler.patched-slot-runs-original-once]`,
  `r[vm.compiler.patch-kept-with-its-body]`, `r[vm.machine.stale-copies-freed]`;
  `debugger.md`, "Where the original lives").
- A new instruction is one arm of `jit::baseline::lower` plus the
  macro-assembler idioms it lacks, never a second dispatch. Optimized code
  (`jit/optimizing/emit.rs`) emits every instruction it does not lower as a
  simple node through the baseline's own template, after writing back every
  value the frame word does not hold yet -- an inlined scope's receiver and
  current class among them -- and is entered only at its prologue, just past it
  at a push, at the entry of the poll a frame left it at, or at the poll of a
  loop's head a frame interpreted at its backward jump switches into once a
  check holds every fact the code past the poll assumes, restoring what
  `metadata::poll_restores` names. A frame that goes on mid-body otherwise goes
  on in the baseline code, at a send's destination or by running its
  instruction again, never inside one, and a frame the debugger may write goes
  on interpreted (`r[vm.machine.registers-held-between-frame-nodes]`,
  `r[vm.machine.inlined-scope-current-class]`, `r[vm.machine.exit-writes-every-scope]`,
  `r[vm.machine.entered-only-at-entries]`, `r[vm.machine.back-into-optimized-code]`,
  `r[vm.machine.switch-into-optimized-code]`, `r[vm.machine.scope-resumes-at-boundary]`,
  `r[vm.machine.written-frame-goes-on-interpreted]`;
  `execution.md`, "The optimizing tier's foundation", "Inlining", "On-stack
  replacement into optimized code").
- The run loop enters machine code through `jit::entered` and `jit::resumed`
  and delivers a send through `jit::called` and `jit::called_closure`
  (`mod.rs`), and every entry returns to the native frame that made it
  (`r[vm.machine.entry-returns-to-its-caller]`); the entry block's lasting
  words are written only when what they name changes, which marks the block
  stale (`JitState::mark_block_stale`), and hold no handle
  (`r[vm.machine.entry-block-current]`). A cache cell is written only
  from its entry and the JIT's state, and a stub does what
  `Mutator::act_with_base` does for its target and nothing more
  (`r[vm.machine.cells-follow-entries]`, `r[vm.machine.stub-acts-as-interpreter]`).
  A row of the machine entry table (`heap/machine_entries.rs`) is written only
  from the body its code id names, a dispatching row (`heap/optimized_copies.rs`,
  `JitState::write_dispatching_rows`) only from the copy its key names, each
  cleared or written afresh wherever that stops naming its machine code -- a
  stale row is a jump into another body's code
  (`r[vm.machine.machine-entry-rows]`, `r[vm.machine.dispatching-rows]`,
  `r[vm.machine.code-ids-kept-with-code]`, `r[vm.machine.moved-base-rewrites-code]`).
- The code zone is compacted only at the run loop's safepoint, where no return
  address into it exists, and a compaction remaps every cell, row and record
  naming an address in it; a body holds no handle and no address of its own but
  those relative to `rip` (`r[vm.machine.zone-compacted-at-safepoint]`,
  `r[vm.machine.no-return-address-at-safepoint]`,
  `r[vm.machine.compaction-remaps-every-holder]`, `r[vm.machine.code-holds-no-handle]`;
  `execution.md`, "The code zone").
- No word machine code reads or writes between two leaf calls lives inline in
  `Mutator`, which `CodeZone::enter` holds as a protected `&mut`: frame
  registers, object fields, the cells, the id and entry tables and the budget
  rows lie in reservations of their own, a body's closure and outer-local sites
  and each copy's budget word among its data words, written only through the
  zone's writer (`JitState::write_body_words`, `JitState::write_budget_word`,
  pointed afresh after every full collection by
  `jit::point_budget_words_after_collection`), every other such word in the
  heap's machine words (`heap/machine_words.rs`) or the entry block
  (`ns_memory::EntryBlock`). A breach is undefined behaviour no test and no tool
  detects (`r[vm.machine.machine-words-outside-mutator]`,
  `r[vm.machine.budget-words-name-own-row]`, `r[vm.machine.code-ids-read-from-sites]`;
  `execution.md`, "The baseline JIT's foundation", "The machine words").
- No file under `jit/` but `macro_assembler.rs` names an architecture's
  registers or its encoder (`x64`, `aarch64`) outside a test module: a
  template, a send or a stub uses the macro assembler's idioms and its `Roles`,
  and a new register need is a new named role, held by
  `crates/ns-runtime/tests/jit_architecture_split.rs`.
- Every address a call reaches begins with `enter_called`, a stub's tail jump
  into one is `jump_into_called`, and a call into a body's middle -- the entry
  at a push, an on-stack replacement, a resumption -- is `call_unentered`, or on
  AArch64 the return address is saved twice or not at all and every walk of the
  native stack reads the wrong frame, invisibly on x64, where all three are the
  plain `call` and `jmp` (`r[vm.machine.return-address-slot]`; `execution.md`,
  "The native stack carries the return addresses").

**A chain of messages is walked link by link.** `a b + c …` is a left-nested
`Send` as deep as the chain is long, and every chain length is valid
Newspeak, so no depth guard bounds it: never recurse along a receiver —
walk `Send::receiver_chain`; `Send` drops itself iteratively. The compiler
still recurses (`docs/issues/0277-valid-method-whose-body-is-one-long-chain.md`)
(`frontend.md`, "Recovery", "Depth guards", rule 7).

## Working in this repository

Larger work goes in this order: the design, its decisions put to the user
one at a time (`making-design-decisions`); the user's approval of the
design; the question whether it is to be built now; if so, a written plan
(`superpowers:writing-plans`); the user's approval of the plan; then its
implementation (`superpowers:subagent-driven-development`). Before the
plan is approved there is no branch and no change to code or tests. A
small, self-contained change the user asks for directly needs no plan.

A "yes" answers the question that was asked and nothing else: a yes to a
decision is no order to build, and a yes to a merge is no order to start
the next piece of work. What was only announced beside the question is
not approved by it. The next piece of work, its plan and the
investigation for it included, starts on the user's word.

A large plan -- several tasks with a design behind it -- gets a fresh
session, in which it is both written and carried out: once the user
approves the plan, the work starts in that same session. It is never
begun at the end of a session that has already done other large work.
Such a session ends with the handover: the documents and the ledger say
where the work stands, and the user gets the sentence that opens the
next session. In a session opened for the plan the work starts on the
user's word, without proposing yet another one.

A design is built by one plan. It is split into several only where a
result can still overturn a decision the later steps rest on, never
because steps build on each other; the plan ends at that result, and the
split and its reason are put to the user with the plan. A design the user
approved is not changed afterwards without telling them what changed and
why.

The suites run under `cargo-nextest` (`cargo install cargo-nextest --locked`),
and the commit gate builds the specification with mdBook 0.5.4
(`cargo install mdbook --locked --version 0.5.4`).
The gates need, beyond that, the rustup targets of `memory`
(`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `aarch64-pc-windows-msvc`) and `release-checks`
(`aarch64-pc-windows-msvc`, `aarch64-apple-darwin`), `cargo-show-asm` for
`codegen`, a `python` on `PATH` for `commit`, whose suite runs the tests of
`.github/scripts/benchmark_history.py`, and for `benchmarks`, a JDK for
`benchmarks`, and `elan`, `cargo-nextest` and a JDK for `lean`, `elan` alone
for `lean-sources`. `linux` and `aarch64` need Docker
(Docker Desktop, or a Docker engine on x86_64); everything else they need,
QEMU included, is the pinned image `xtask/docker/Dockerfile` describes,
which the groups build themselves, so nothing is set up by hand.

### The gates

This table is the one place that says which gate runs when;
`docs/design/README.md`, "Gates", follows it. Each row is a group of
`cargo xtask gates <group>` (`xtask/src/main.rs`), which says what the
group runs; several groups run in one call, one after another, and the
first that fails stops it, and `--only <step>` runs one step of them --
its label, `lint`, `suite` or `stress <run>`, one stress run alone on
every thread, its output shown and run past a failure, or any modes in a
run's place, `stress <MODE>[+<MODE>…]` -- after the
shipped-code step, as the CI workflows run every group step by step,
each step a step of the job's log, and the stress group a run a job;
`--archive <file>` runs a group's nextest steps and `run-corpus` from a
nextest archive `cargo xtask archive <file>` built, refusing a step that
would build (`xtask/src/archive.rs`), as the CI's jobs do. Every `cargo xtask gates` call runs the
shipped-code step once: it writes the embedded shipped code
(`crates/ns-runtime/core-library/shipped-code.bin`, gitignored;
`docs/design/core-library.md`, "The embedded shipped code") through
`cargo xtask shipped-code` unless the artifact's header already carries
the fingerprint of the sources as they are, which the call computes with
`build.rs`'s own code (`shipped_code/fingerprint.rs`) before anything is
built, and it refuses, failing the call, under
`NS_NEXT_NO_PRIMITIVE_METHODS=1` either way. It runs right after
`cargo fmt --all` in the `commit` group, which is the only step that
rewrites sources, and otherwise before the first group. A plain
`cargo nextest run` after a Rust edit finds the artifact stale and
compiles the shipped source, and a test that boots through `bootstrap`
runs as under the CI's decoded boot, a stress mode's included -- but
the artifact's own tests and the global cache's group placement and
miss count, which a symbol's number decides -- because the boot path is
invisible to a run (`r[vm.compiler.boot-path-invisible]`;
`core-library.md`, "The embedded shipped code"; a debug build's
`NS_NEXT_COMPILE_SHIPPED=1` takes that boot with a current artifact).
"Every commit" is
every commit that changes more than Markdown (check `git diff --stat`): a
change to Rust, a test, a fixture, a golden, a `.ns` or a `Cargo.toml` runs
its gates however small. The nextest profiles are `.config/nextest.toml`'s;
every one runs on 18 threads, but for the `stress` group's suites, which
share the machine's threads among them by their measured lengths
(`stress_threads`).

| Group | Runs | When |
|---|---|---|
| `commit` | the steps of `commit-full`, chosen by the files changed against `HEAD`: ns-analyzer's tests, ns-syntax's, the converted goldens, the corpus parse and the plugin each run only where a changed file reaches them, a change of the runtime's Rust sources leaving all five to GitHub, and the costly runtime tests never (`xtask/src/commit_choice.rs`, which names both; a path it does not know runs all five); it prints what it left out and why | every commit |
| `commit-full` | `cargo fmt --all`; `cargo clippy --workspace --all-targets`, warning-free; `cargo check --workspace --all-targets --profile release-checks`, the workspace type-checked without debug assertions, where code under `cfg(not(debug_assertions))` compiles, which no debug step builds (about 3 s after a Rust edit, 0.2 s warm); `cargo nextest run --workspace`, the default profile, every golden under both lowerings, run with the reach record on (`NS_NEXT_RECORD_REACH`, `ns_memory::reach`) and failing, naming them, when a test `xtask/unreached-tests.txt` lists now reaches more than it says or, on Windows, where the list is measured, and on Linux on x64, is not there any more, or when a golden of a program recorded no program (`cargo xtask unreached-tests` measures the list afresh; `xtask/src/unreached.rs`); `cargo test --workspace --doc`, since nextest runs no doctest; the specification's book, `cargo xtask spec`, its rules, the tests' references to them and its links checked and the book rendered; the issue files under `docs/issues/`, their headers, their numbers, every link to them and their index, `cargo xtask issues --check` (`xtask/src/issues.rs`); `parse-corpus corpus/modules`, "parsed 211, failed 0"; the plugin's `gradlew --no-daemon check`, six test tasks, each rerun by Gradle only when what it runs can change, never for a binary's bytes alone (`editors/jetbrains/build.gradle.kts`): `test`, the tests that start no binary, on the plugin and the `.ns` under `goldens/`, the core library and `benchmarks/`; `lexerComparisonTest`, on the plugin, the `.ns` under those, `corpus/modules` and the formal model's fixtures (`formal-model/fixtures/lexical/` and `formal-model/fixtures/syntax/`), the Rust sources `dump-tokens` runs and the workspace's build settings; and `dapSessionTest`, `debugProcessTest`, `breakpointTypesTest` and `traceFileTest`, which run the debug build of `ns-next`, on the plugin, the sources of `ns-cli`, `ns-runtime` (the core library included), `ns-tooling`, `ns-syntax`, `ns-memory` and `ns-assembler` and the build settings -- so a runtime change reruns those four and a change to the analyzer alone none of them -- up to date in a few seconds otherwise, most of them the start of Gradle's JVM, since no daemon outlives a gate run | every pull request that changes more than Markdown and every push to `master`, in the CI on Linux x64, in two jobs from one build, an archive: `commit-full-front-end`, the tests of `ns-syntax` and `ns-analyzer`, the converted goldens, the corpus parse and the plugin, and `commit-full-runtime`, everything else (`Half` in `xtask/src/commit_choice.rs`) |
| `commit-platform` | the steps of `commit-full` without what cannot differ on the platform it runs on: formatting, the book, the issue files, the corpus parse, the tests of `ns-syntax` and `ns-analyzer`'s integration tests that `xtask/unreached-tests.txt` lists under `[nothing]` -- packages that choose nothing by platform, held by a test, and read a source alike with either line end (`crates/ns-syntax/tests/line_endings.rs`) --, the rest run with the reach record on, and on Linux on AArch64 the plugin's test tasks but `debugProcessTest` and `traceFileTest`, which read its machine code (`docs/design/README.md`, "The gates in the CI"); it prints what it leaves out | with `commit-full`, in the CI on Linux on AArch64 and Windows x64, on macOS by hand, in the same halves from one build each, `commit-platform-front-end` and `commit-platform-runtime`, but that the lint, the type check and the doctests are the front end's everywhere but on Linux |
| `analyzer` | the hints' behaviour oracle and the incremental entry's shapes, profile `hints` | a commit touching `crates/ns-analyzer` |
| `images` | every golden through `build` then `load`, profile `images` | a pull request that changes the runtime, in the CI |
| `caches` | every golden with a two-entry global cache, profile `caches` | a pull request that changes the runtime, in the CI |
| `lean` | in `formal-model/`, `lake build`, which elaborates the model, the kernel checking every declaration, and refuses a `sorry` (`warningAsError`), each module's peak private memory measured as it builds -- the process table polled, `RssAnon` and `RssShmem` on Linux and the private working set on Windows, never the pages of the `.olean`s it maps -- every figure printed, the largest first, and the gate failing naming each module over 3 GB and each module Lake rebuilt that no measurement saw (`xtask/src/lean_memory.rs`), then `lake exe check-axioms`, every constant the model's modules declare held to Lean's three standard axioms and to no `implemented_by` or `extern` of its own, every file under `FormalModel/` imported by the root, then the grammar and lexical chapters' generated regions held to what `lake exe generate-grammar` prints, failing naming each that differs, `cargo xtask grammar-blocks` writing them (`xtask/src/grammar_blocks.rs`), then the compiled lexer, `lex-file`, over a comment nested 10,000 deep, an identifier of one mebibyte, a mebibyte of signed numbers, a NewspeakNext multi-line string of a mebibyte, a NewspeakNext string interpolated 10,000 deep and a NewspeakNext multi-line string of 16,384 lines with an interpolation on each that xtask writes into `target/formal-model/`, its pieces checked, and the differential run over the six, then a chain of 100,000 messages in a module of each dialect, each kind `r[syntax.nesting-limit]` counts at 128 and 129 levels deep, NewspeakNext's nested classes, closures, tuples, block types and tuple types in its own braces and brackets among them, a NewspeakNext interpolation nested 10,000 deep and a mebibyte each of four texts that split a token -- a closing `>>`, a type's `>` touching a method's `=`, a `||` before a block's temporaries and a negative number -- and four number literals of a mebibyte of digits each, decimal and radix, integer and float, through `dump-syntax` and the grammar's differential run, the chains, the first of each pair, the texts of splits and the literals accepted and the second of each pair and the deep interpolation refused naming the rule, every run, each `dump-syntax` process among them, refused after 60 seconds, so that a lexer or parser recursing as deep as its input, or a lexer, a projection or a parser taking time quadratic in it, fails (`xtask/src/long_inputs.rs`), then the differential run, every `.ns` under `corpus`, `goldens`, `crates/ns-runtime/core-library`, `benchmarks`, `formal-model/fixtures/lexical` (near ties and refused texts) and `formal-model/fixtures/syntax` dumped by `ns-next-analyzer dump-tokens` into `target/formal-model/dump-tokens.jsonl` and compared by the compiled `lexer-differential` with the proved lexer, token by token and comment by comment, each comment's metadata bit among what is compared, any disagreement failing it (`xtask/src/lexer_differential.rs`), then the grammar's differential run, the same sources and `formal-model/fixtures/syntax` (a refusal under every rule, the headers, the ordered choices, the split `>`, the `-` beside a number and code bodies in both dialects) dumped by `ns-next-analyzer dump-syntax` into `target/formal-model/dump-syntax.jsonl` and compared by the compiled `syntax-differential` with the reference parser and `abstractOf`, the abstract syntax on acceptance and the rule on refusal, and `parse_for_editor` held to decision 16's two properties, then `syntax-round-trip` over the same dump and the analyzer's recorded line of `every_node_kind.ns` (`xtask/src/syntax_differential.rs`), then the generated texts, `lake exe generate-lexical`'s 10,000 random sequences of atoms from a seed fresh at every run, which the log prints and `NS_NEXT_LEXICAL_SEED` repeats, each with seven near misses, in each dialect, and every text of up to four characters over the reduced alphabet, written into `target/formal-model/generated/newspeak3/`, and every NewspeakNext text of up to three characters over its alphabet of 31 characters, the reduced one, the base prefixes' `x`, `o` and `b` and the escape's `\`, each after its language id, written into `target/formal-model/generated/newspeakNext/`, never committed, and compared the same way, about 120 seconds (`xtask/src/generated_texts.rs`), then the generated programs, `lake exe generate-syntax`'s 10,000 random derivations of the grammar from a seed fresh at every run, which the log prints and `NS_NEXT_SYNTAX_SEED` repeats, each walked over the table of the dialect its header selects and with six near misses, and every sequence of up to three tokens over the reduced token alphabet in seven frames, a code body read in both dialects and a class declaration's head, a class header and an instance side in a module of each dialect, each in its dialect's brackets, written into `target/formal-model/generated-programs/`, never committed, and compared by `dump-syntax` and `syntax-differential`, then every one of both directories `parse` accepts, each also nested in an outer class, placed by the editor's bracket-repair pass where `parse` reads its headers, sides, bodies and members, the check run by nextest in the profile `release-checks`, failing where its filter matches no test (`ns-syntax`'s `on_generated_programs_the_placements_are_parses_members`, about 30 seconds), about 190 seconds (`xtask/src/generated_programs.rs`), then the plugin's `lexerComparisonTest` (`gradlew --no-daemon`) once over both directories, which `NS_NEXT_GENERATED_LEXER_TEXTS` and `NS_NEXT_GENERATED_SYNTAX_PROGRAMS` name to the build, `NS_NEXT_BUILT_LANGUAGE_SERVER` naming it the analyzer the gate has built, so that Gradle builds none, the run never up to date, about 40 seconds; the group about seven minutes where the model is built, `lake build` about two more from a clean library; needs `elan`, which installs the toolchain `lean-toolchain` pins, `cargo-nextest` and a JDK | a commit touching `formal-model/`, `docs/spec/language/grammar.md`, `docs/spec/language/lexical-structure.md`, `crates/ns-syntax`, `crates/ns-analyzer/src/token_dump.rs`, `commands/dump_tokens.rs`, `crates/ns-analyzer/src/syntax_dump.rs`, `commands/dump_syntax.rs`, the runtime's reader of number literals and the arithmetic it reads with (`crates/ns-runtime/src/number_literal.rs`, `crates/ns-runtime/src/arbitrary_integer/`), whose values the dump writes, or the analyzer's syntax fixtures (`crates/ns-analyzer/tests/fixtures/syntax/`), which `syntax-round-trip` reads, a source the differential runs compare, the plugin's lexer (`lexer/`), `NewspeakDocComments.kt`, `LexerComparisonTest` or Gradle build, or the code in `xtask/` that defines the `lean` group or reads the model's `-- spec:` lines, but `lean-sources` where the commit touches, of all these, only what that row names; in the CI at a pull request touching any of those paths, any file under `xtask/`, `.github/lean-paths.txt` or `.github/workflows/lean.yml`, unless `lean-sources` is enough for it, and at every push to `master` (`.github/workflows/lean.yml`) |
| `lean-sources` | `lean` without the long inputs and the generated texts and programs, which no source and no chapter of the book goes into: `lake build`, `check-axioms`, the generated regions and the two differential runs over the sources, about half a minute where the model is built; needs `elan` | a commit touching, of what the `lean` row names, only `.ns` sources outside `formal-model/` or the two chapters; in the CI at a pull request that starts the workflow and whose every changed path `.github/lean-paths.txt` names as such a source or chapter or as read by no step -- a path it does not name, an empty diff or one that cannot be read runs `lean` (`xtask/src/lean_paths.rs`) |
| `memory` | `ns-memory`'s clippy for `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin` and `aarch64-pc-windows-msvc`, a target whose tests take no code zone measurement | a commit touching `crates/ns-memory` |
| `benchmarks` | the benchmark programs verified at full size, and their Java and Python counterparts; needs a JDK (`JAVA_HOME` or `PATH`) and a `python` on `PATH`; profile `benchmarks-verify`; it measures nothing and never runs under a stress mode (`execution.md`, "The Are We Fast Yet benchmarks") | a pull request that changes the runtime, in the CI; when benchmarking |
| `release-checks` | the suite built without debug assertions, profile `release-checks` of `Cargo.toml` (release without its fat LTO), which runs the size tests (below); `ns-runtime`'s clippy, warning-free, for `aarch64-pc-windows-msvc`, a target without a JIT, where no `cfg(ns_jit)` code is compiled, and for `aarch64-apple-darwin`, Apple's JIT (`rustup target add` both) | a pull request that changes the runtime and every push to `master`, in the CI on Linux, in two jobs: `release-checks-syntax`, the tests of `ns-syntax`, the editor's work sweep among them, and `release-checks-rest`, everything else; whole nightly on Linux on AArch64, and by hand on macOS |
| `stress` | the suite under seven stress runs, each several of the eighteen stress modes at once or the JIT off (`xtask/src/stress.rs`, `STRESS_RUNS`; `docs/design/README.md`, "Gates"), all at once, the machine's threads shared among them by each run's measured length, in the nextest profile `stress` (`ns-syntax`, `ns-assembler` and `ns-memory` left out, the slowest tests started first) narrowed by a profile a run that `cargo xtask nextest-config` generates in `target/xtask/nextest.toml`: without the converted goldens, the goldens with the profile, the generated number arithmetic and the tests `xtask/unreached-tests.txt` lists, which run no program, but in the runs that need them, each into `.temp/stress-<run>.log`, then `run-corpus` plain and under each run's modes; thinly paced from the constant seed 7. `stress-nightly` the same densely paced from a fresh seed, which it prints first, but for the reference half of `moving-code`, which stays thin. `NS_NEXT_STRESS_SEED` names the seed for either, so that the line a run prints repeats it | in the CI, a job a run: a pull request that changes the runtime runs `stress` on Linux, and every night that `master` changed runs `stress-nightly` on Linux on x64 and AArch64 and on Windows, on macOS by hand |
| `codegen` | `cargo asm` (`cargo install cargo-show-asm --locked`) over `ns-runtime`'s lib in the `release` profile for `x86_64-pc-windows-msvc`, into `target/codegen`: each hot function of the send, push and return path held to a budget of instructions and of wide stack loads over narrower stores (`xtask/src/codegen.rs`; `execution.md`, "Keeping the hot path in registers") | a pull request that changes the runtime and every push to `master`, in the CI |
| `linux` | in Docker, in an x86_64 container of the image `ns-next-gates` (`xtask/docker/Dockerfile`, built first, cached by Docker), the checkout mounted read-only and rsynced into a working-copy volume of its own, `ns-next-gates-<hash of the checkout's path>-work` (what a `.gitignore` names and `prior-art` excluded; `target`, cargo's registry and cargo's git checkouts in volumes of their own, so a second run builds incrementally and two checkouts never share one; a linked worktree's git metadata mounted read-only instead of copied): `cargo xtask shipped-code`, `cargo clippy --workspace --all-targets` warning-free, the default suite on as many threads as the container has CPUs without the tests of `ns-syntax`, and `ns-analyzer`'s integration tests, that `xtask/unreached-tests.txt` lists under `[nothing]` (the generated profile `platform`, written in the container by `cargo xtask nextest-config`), the doctests, and the Newspeak benchmark programs without their Java and Python counterparts, which run nothing that differs by platform (profile `benchmarks-newspeak`), all for `x86_64-unknown-linux-gnu` | when asked only: the CI's commit gate covers Linux x64, Linux on AArch64, its JIT natively, and Windows x64 at every pull request (decided with the user 2026-11-28 and 2026-12-26) |
| `aarch64` | in Docker, the same image and copy, then the shipped code, clippy for `aarch64-unknown-linux-gnu` warning-free, and the suite cross-compiled for it in the profile `platform`, as `linux` runs it, run through the image's own `qemu-aarch64`, a pinned QEMU release, as the target's runner, which also starts every `ns-next` and `ns-next-analyzer` a test starts (`aarch64-linux-gnu-gcc` the linker, `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=qemu-aarch64`, `QEMU_LD_PREFIX=/usr/aarch64-linux-gnu`, `RUST_MIN_STACK=8388608`), no doctests (`docs/design/execution.md`, "Tests"); about 8 minutes | when asked only, as `linux` |
| `plugin-verification` | `gradlew --no-daemon verifyPlugin buildPlugin`, which downloads several IDEs | a pull request that changes `editors/jetbrains/`, in the CI |

Locally the development machine runs the `commit` group at every commit,
`analyzer`, `memory`, `lean` and `lean-sources` at the commits the table names
and the one to three stress modes that fit a change of the runtime; everything else
runs in the CI beside the work (decided with the user 2026-11-29, 2026-11-30 and 2026-12-27),
and `end-of-batch` -- `images`, `caches`, `benchmarks`, `release-checks`,
`codegen` and `stress` together -- stays a group one may run by hand.
The Docker groups `linux` and `aarch64` run only when the user asks,
since the CI runs every platform (2026-11-28); none runs under a stress
mode. Work reaches `master` through a pull request, merged with a merge
commit once the user agrees, and a batch is finished once every check of
its pull request passed; a commit before that is work in progress, and a
subagent implementing part of a batch is told so explicitly.

The CI (`docs/design/README.md`, "Gates"): `.github/workflows/tests.yml`
runs the `commit-full` group on Linux x64 and `commit-platform` on Linux on
AArch64 -- whose JIT runs natively there -- and Windows x64 at every push
to `master` and every pull request that changes more than Markdown, each
platform's suites built once into a nextest archive
(`.github/workflows/archive.yml`), from which two jobs run at once, the front
end's half and the runtime's (`.github/workflows/commit-gate.yml`; decided
with the user 2026-12-28), and on
macOS on Apple silicon only by hand (`gh workflow run tests.yml --ref
<branch> -f os=macos-latest`, `stress.yml` alike; decided with the user
2026-12-26), once before a branch that changes the JIT, the memory layer or
the assembler is merged; and on
a pull request whose changed paths fall under `.github/runtime-paths.txt`
-- the crates `ns-next` is built from, which `xtask/src/runtime_paths.rs`
holds the list to, and what the gates run: goldens, corpus, benchmarks,
xtask, the build's and nextest's settings, the workflows -- the runtime's
groups on Linux: from the same archive of Linux x64 each stress run of
`stress` is a job, both lowerings, and
`images`, `caches` and `benchmarks` run, `release-checks`, in two jobs,
and `codegen` building their own profiles; and `plugin-verification` when it changes
`editors/jetbrains/`; a push to `master` runs the commit gate and
`release-checks` and `codegen`, which build their profiles into the cache
there, every cache saved on `master` only and only read on a pull request
(2026-11-30), so that the repository's 10 GB of caches keep `master`'s
entries. `.github/workflows/stress.yml` runs `stress-nightly`
every night that `master` changed, and by hand, on Linux
on x64 and AArch64 and on Windows, an archive each, and `release-checks` on
AArch64. Every
workflow builds with `CARGO_PROFILE_DEV_DEBUG=line-tables-only`, and each
job's timeout is about three times its measured length. A pull request
that changes only `crates/ns-analyzer`, the plugin or Markdown runs no
stress mode, no `run-corpus` and no benchmark programs, since the stress
modes test the runtime's behaviour and cannot reach the analyzer
otherwise than the plain suite does.

A change to `crates/ns-syntax/src/lexer.rs` is mirrored in
`editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/lexer/NewspeakLexer.kt`
in the same commit. Runtime work changes neither the lexer nor the grammar
under `crates/ns-syntax`; what it may add there is an entry into the
existing parser for source it compiles outside a module, as the
debugger's `parse_code_body` is.

A commit that changes observable behaviour, a format or an invariant
changes the rule for it in the specification (`docs/spec/`) in the same
commit, for every part the book already writes -- today the lexical
structure, the grammar, the semantics, the run-time semantics, the
bytecode, the image format and the VM invariants. A new test names the
rules it checks: a golden in its `.toml`, `rules = ["syntax.outer.alone"]`,
a Rust test in a comment line `// spec: syntax.outer.alone` directly above
its `#[test]`, or, for a test written inside `for_each_lowering!`,
directly above its `fn`, and a declaration of the formal model in a line
`-- spec: syntax.outer.alone` directly above it;
a reference to a rule the book does not declare, a `// spec:` line
above no test and a `-- spec:` line above no declaration fail the suite
(`xtask/src/spec.rs`).

Never judge performance from a debug build (the `measuring-performance` skill).
Only a build without debug assertions runs the size tests
(`a_handle_and_an_optional_handle_are_one_word`,
`a_resolution_stays_the_size_the_hot_path_was_measured_at`,
`a_signal_fits_in_the_niche_of_its_one_unboxed_error` and their
neighbours): `cargo xtask gates release-checks`, which builds the profile
`release-checks` in well under a minute where `--release`'s fat LTO takes
minutes. A type's size does not depend on LTO, so the profile is never
used to measure.

Every corpus module must parse; there is no list of exceptions. A module that
runs end to end belongs in `corpus/runnable.toml` with the unary selector its
generated application sends it (`send`) and its output. `PlatformFactory.ns`,
`TranscriptFactory.ns` and `TimeFactory.ns` are widened only on demand: an accessor exists because a `runnable.toml`
module or a program under `benchmarks/` needs it, named in the accessor's
comment; the kernel facet (`platform kernel`), the typed arrays facet
(`platform typedArrays`) and the mirrors facet (`platform mirrors`), which
only hand out the classes of `Kernel.ns`, `TypedArraysFactory.ns` and
`MirrorsFactory.ns`, are exempt. `Kernel.ns` and `CollectionsFactory.ns` take Primordial Soup's whole
core API instead, its selectors and behaviour adopted, every body written
here and no other project named in their comments (`core-library.md`,
"The kernel completed to Primordial Soup's core API").

Add no new external dependency without a reason that survives review — the image
format is hand-rolled on purpose.

**Search the whole specification before concluding it is silent.**
`docs/references/newspeak-spec.md` transcribes `newspeak-spec.pdf`; a rule often
sits in a section whose heading looks unrelated. Cite the PDF. The older papers
are background only; where the specification is silent, the canonical
implementation decides (`docs/references/PROVENANCE.md`).

**Design decisions follow the principles in `docs/design/README.md`**: a
deviation from the specification is a defect; no valid construct is carved out
because it is rare; performance decides among semantics-preserving options,
judged by the finished system; a guarantee is made by arranging Newspeak classes
before adding a runtime rule; `unsafe` behind a safe abstraction is acceptable.
Ground each decision in `prior-art/` (the `making-design-decisions` skill;
`prior-art/PROVENANCE.md`). Copying code out of `prior-art/` is a licensing
decision, made so far only for `num-bigint` and `num-integer`
(`arbitrary_integer/`), SOMns and Primordial Soup (`benchmarks/are-we-fast-yet/newspeak/`),
and Are We Fast Yet (`benchmarks/are-we-fast-yet/java/`).

## Conventions

- All code, identifiers, comments, commit messages and developer documentation
  are in English.
- Classic terminology: `blacklist`, `whitelist`, `sane`.
- Newspeak sources (`.ns`) outside `corpus/`, `prior-art/` and the formal
  model's test inputs (`formal-model/fixtures/`) are formatted
  by `ns-next-analyzer fmt` (two spaces, `docs/design/formatting.md`) and
  commented with `///` lines, never `(* … *)` (but in
  `goldens/language/syntax/line_comment.ns`, which pins both forms, and
  for a §4.3 metadata comment, `(* :module: com.acme.Json@1.0.0 *)` and
  every other `(* :tag: … *)`, which has no other form).
  `crates/ns-analyzer/tests/formatting_gate.rs` holds the layout of every
  `.ns` under `goldens/`, `benchmarks/` and `crates/ns-runtime/core-library/`
  (the directories it walks), and `crates/ns-cli/tests/source_formatting.rs`
  the `///`; `corpus/` stays upstream's verbatim copy. After editing a `.ns`
  file run `cargo run -p ns-analyzer -- fmt <paths>`, naming files or those
  directories: `fmt` formats exactly what it is given, so at the repository
  root it would rewrite `corpus/` and `prior-art/` too.
- **Names are written out.** No identifier of one or two characters and no
  truncated word, in every kind of name and every segment of a compound:
  `mutator`, `index`, `error`, `interpreter` (not `interp`), `program_counter`
  (not `pc`), `arguments`, `argument_count` (not `num_args`), `ObjectReference`
  (not `ObjRef`). Exceptions: type parameters and lifetimes (`T`, `'a`, `'gc`);
  the words `ok`, `id`, `min`, `max`, `temp`, `And`, `Or`; `u8`, the byte
  readers' and writers' method beside `u16`, `u32` and `u64`; names the workspace
  does not declare (`str`, `len()`, `fmt`, `Rc`, `Err`); and names bound to a
  file or interface (`vm`, `disasm`, `g1`/`g2`). Clippy's `min_ident_chars`
  enforces the short ones. Code samples in plans follow the same rule.
- Conventional commits (`feat:`, `fix:`, `perf:`, `test:`, `docs:`, `chore:`).
- Design documents in `docs/design/` are living: update the document for the
  aspect rather than adding a dated one. Plans live in
  `docs/superpowers/plans/` as `YYYY-MM-DD-HHMM-<name>.md` and are left as
  written once complete.
- Documentation other than a plan describes the current state — `PROGRESS.md`,
  `OPEN-WORK.md`, `ROADMAP.md` and an issue's motivation included. A
  statement no longer true is deleted or rewritten, never labelled
  historical. A reason still true stays.
- Before a branch is merged, a fresh session must be able to start from the
  documentation alone (the `finishing-a-batch` skill checks it).
- A Newspeak module inline in a test is an `indoc! {"…"}` (or `formatdoc!`),
  indented with spaces with the Rust around it, the closing `"}` on its own
  line — not a one-line literal of `\n` escapes.
- Comments explain the decision — what a check prevents — not the mechanics.
- **Every member of a shipped core-library module is documented** to the
  standard of Javadoc. Every method, slot and class of `Kernel.ns`,
  `Manifest.ns`, `PlatformFactory.ns`, `TranscriptFactory.ns`,
  `TimeFactory.ns`, `CollectionsFactory.ns`, `TypedArraysFactory.ns` and
  `MirrorsFactory.ns` -- public, protected and private -- has a doc
  comment directly above it, a block of two or more `///` lines
  (`docs/design/editor-support.md`, "Doc comments"): a description of
  what it does and what it guarantees about order, identity, copying and
  mutation, as long as that takes, then its tags -- a `@param` for each
  argument, in the pattern's order, saying what it must be; for a method
  one `@answers`, what it answers; a `@signals` for each Error class it
  signals, saying when; and a `@see` for a related member worth naming. A
  class whose header names its factory has one `@factory`, what the
  factory does, and its `@param`s are the factory's. A section that would
  say nothing is left out. It names no other implementation. A comment
  that explains a decision, as the rule above asks, goes after it.
  `crates/ns-runtime/tests/core_library_documentation.rs` holds every
  member to having a doc comment, its `@param`s, its `@answers` and its
  `@factory`. A comment is part of the shipped source, so editing one
  outside `Manifest.ns` changes the fingerprint in
  `crates/ns-runtime/tests/fixtures/golden-image.bin`, which
  `regenerate_the_golden_fixture` (`tests/image.rs`) rewrites in the same
  commit (`core-library.md`, "The embedded shipped code").
- **Every encoding constant of `ns-assembler` is a named `const` documented with its
  official source** -- the Intel SDM volume and section title for x64, the
  support.arm.com page of the instruction (DDI0602) for an AArch64 instruction,
  the section of the AAPCS64 in ARM-software/abi-aa on GitHub for the calling
  convention; a link points at the concrete page or section, never at a
  document -- and no integer literal other than 0 and 1 stands outside a
  `const`; held, for every encoder file under `src/`, by
  `crates/ns-assembler/tests/encoding_sources.rs`.
- **A web link is never wrapped or shortened for line width.** A line
  holding a link may exceed the width, in code comments and documents
  alike: a URL cut across lines or abbreviated points nowhere.
- **Object, frame and activation access goes through
  `crates/ns-runtime/src/heap.rs`.** The handles' inner index is private to the
  `heap` module (`heap.rs` and its submodules, `heap/value.rs` among them, which
  puts the index into a word); add a missing accessor in `heap.rs`. Accessors
  copy out rather than lend out (`memory.md`, "The seam").

## Agent skills

### Issue tracker

Issues are files under `docs/issues/`, never GitHub Issues. See
`docs/agents/issue-tracker.md`.

### Triage labels

No labels: the triage roles map onto an issue's header. See
`docs/agents/triage-labels.md`.

### Domain docs

Single-context, decisions in the living documents of `docs/design/`, no
ADRs. See `docs/agents/domain.md`.
