# The specification of ns-next

ns-next gets a specification of its own: the language it runs, the
run-time semantics, the bytecode, the image format and the invariants the
implementation keeps, written in Markdown, rendered as an HTML book, and
bound to the tests that check each rule. This document records what was
decided and in which order it is built. All five batches are
built. The first: the book under `docs/spec/`, its title page and introduction followed by an
informal overview of the language that states no rule
(`docs/spec/overview.md`), `cargo xtask spec`, which checks its rule
identifiers, the tests' references to them and its links and renders it,
the commit gate's step, the rule of `CLAUDE.md` that a change keeps the
book with it, and the language's lexical structure and grammar, each
rule with its tests, the special characters, the reserved words and the
words with tokens of their own as tables the lexer's and the parser's
tests hold to the code, and the appendix of the differences from
Bracha's Newspeak. The second: the language's semantics
(`docs/spec/language/semantics.md`) and the run-time semantics as
abstract operations (`docs/spec/runtime.md`), each rule named by the
goldens and tests that check it, the deviations below carried into the
book, and an asynchronous send and a pattern literal that run signalling
an error naming their gap (`Literal::Unbuilt`; [compiler.md](compiler.md),
"Compilation cannot fail"). The third: the bytecode
(`docs/spec/bytecode.md`) -- bodies and their registers, every
instruction on a page of its own, the register effects, the wire encoding
and the eight-byte form, both normative (below, "The third batch's
decision"), and the rules the image decoder checks on a body -- its four
tables held to `bytecode.rs`'s matches, `image/opcodes.rs`, the encoder
and `CompactInstruction` by tests, and the decoder refusing a statement
map that leaves its body. The fourth: the image format
(`docs/spec/image-format.md`) -- its encodings, its header, its
sections, the tags of its fourteen spaces and its structure, the tags
held to `image/opcodes.rs` and `mixins::access_tag` and the structure
walked over images the encoder writes by tests (`ns-runtime`'s
test-only `spec_tables/`: `image_format.rs`, the tag table's test, and
`image_structure.rs`, the walker, beside `spec_tables.rs`, the reader of
the chapters' `spec-table` blocks); the rules the decoder
checks on an image, numbered; the bounds of a load; and the operations
*LoadImage* and *WriteImage*, every refusal of the writer stated with its
text -- all normative (below, "The fourth batch's decisions"), and the
decoder refusing a send, a method record and a factory whose argument count
is not their selector's. The fifth: the VM invariants
(`docs/spec/vm-invariants.md`) -- 227 `vm.*` rules in eight sections, the
heap and the collector, handles and the brand, activations and frames,
the compiler, dispatch and the caches, machine code, the VM mirror and
the image loader, after a section of the terms they are stated in, each
rule naming no code, with a `Protects:` line linking the rules of the
first four parts it keeps true, and named by tests, by a detector of the
table of detectors (a stress mode, a check of a debug build, a check of
the compiler) or by an `Undetected:` line with its reason; `cargo xtask
spec` checks all of it (below, "The fifth batch's decisions";
`xtask/src/spec/invariants.rs`), and `CLAUDE.md` and the documents
under `docs/` point at the rules by their identifiers in backticks.

## Why

The rules ns-next keeps are spread over the design documents, the
invariants of `CLAUDE.md` and the code, each told in prose beside its
reasoning, its prior art and its mechanism. A question such as what an
install does to a removed class's objects had to be answered from five
documents at once, and every invariant of `CLAUDE.md` has already produced
a real defect. Bracha's specification (`docs/references/newspeak-spec.pdf`)
leaves parts open or marked *Unimplemented*, and ns-next has already
decided syntax and semantics it departs from, which the book's appendix
lists. The specification states the rules once,
normatively; the design documents keep the reasoning and the mechanism and
point at the rules (decided with the user on 2026-11-23, before the
complete install, [liveness-and-reflection.md](liveness-and-reflection.md),
"The complete install", went on).

## The decisions

Each decided with the user on 2026-11-23.

1. **A self-contained specification of ns-next, Bracha's document its
   source.** It defines the language as ns-next implements it, derived
   from Bracha's document where that holds and completed where it is
   silent; Bracha's document is no longer the measure, so the principle
   that a deviation from the specification is a defect
   ([README.md](README.md), "Principles") refers to this one once it
   stands. An appendix lists where it differs from Bracha's Newspeak and
   why.
2. **Five parts.** (1) The language: its lexical structure, its grammar
   and its semantics, modules, their identity and metadata included. (2)
   The run-time semantics as abstract operations: lookup and access,
   instantiation, slot access, `outer`, unwinding and exceptions,
   `become:`, the install and the mirrors, the VM mirror as a capability,
   the depth limit and what a program observes of memory. (3) The
   bytecode: the instructions, their encoding, each one's register
   effects, and the rules the decoder checks. (4) The image format: its
   structure, sections and tags, its validation and its bounds. (5)
   Separately, the VM's invariants: the internal rules no program sees
   whose breach is silent wrong output -- the write barrier, handles and
   the brand, what the collector traces, the rules of machine code --
   each naming the rule of parts 1 to 4 it protects.
3. **For the language and the run-time semantics, every current deviation
   is decided on its own.** It is adopted as a normative rule, or marked
   in the text as a gap, as Bracha marks what is *Unimplemented*; what was
   never discussed stays a marked gap and nothing is invented for it. For
   the formats the current state is the contract.
4. **Prose in fixed forms.** The grammar is a declarative grammar over
   tokens with the PEG that reads it beside it, both printed from the
   formal model into each rule's generated region of the grammar chapter
   ([formal-model.md](formal-model.md), "The book"), with a lexical
   grammar beneath them, a PEG over characters printed from the formal
   model's data into each lexical rule's generated region, each
   production proved equal to the relation the model's lexer is proved
   against (formal-model.md, decision 45), `→` throughout the book a
   production read declaratively and `←` one read as a PEG
   (formal-model.md, decision 43); the semantics are named abstract
   operations in numbered steps, as ECMA-262 writes them; each instruction
   has a page in the frame of the JVM specification's chapter 6 --
   operands, encoding, the registers read and written, outer reach, jump
   targets, effect, errors; the image is structure tables with numbered
   validation rules.
5. **Markdown, rendered by mdBook, each rule named as the Rust Reference
   names its rules.** The source is Markdown under `docs/spec/`, a chapter
   per part and the appendix, readable on GitHub as it is. Every normative
   rule is preceded by an identifier line, `r[runtime.lookup]`, as
   the Rust Reference's `mdbook-spec` has it
   ([its dev guide](https://rust-lang.github.io/reference/dev-guide/tooling/mdbook-spec.html)).
   A preprocessor of `xtask`'s own, in Rust, checks the identifiers --
   unique, well formed -- turns them into anchors and links, and collects
   the tests that name a rule: a golden in a line of its `.toml`, a Rust
   test in a comment, as a test of `rust-lang/rust` names its rule in a
   `//@ reference:` header. The book shows each rule's tests, as a
   list folded shut beneath the rule's anchor, and an appendix the rules
   no golden, no Rust test and no detector names. The grammar, the instruction
   table and the tag table stand in marked, machine-readable blocks that
   Rust tests hold to the code -- `opcodes.rs` to the tag table among
   them. `cargo xtask spec` builds the HTML into `target/spec/`, to be
   opened in a browser, and the workflow `.github/workflows/spec.yml`
   runs it at every push to `master` that can change the book and
   publishes the HTML on GitHub Pages, at
   <https://b-strauss.github.io/ns-next/>, together with the nightly
   benchmarks' history under `benchmarks/`, since a deployment replaces the
   whole website; it runs after a benchmark run too
   ([execution.md](execution.md), "The history on the website"). mdBook is a development tool, installed as
   `cargo-nextest` is, and reaches no binary. The alternatives weighed
   were Sphinx (WebAssembly, Python, the Ferrocene Language
   Specification), ecmarkup (ECMA-262) and Bikeshed (W3C, WHATWG), and,
   before them, an executable model in Lean 4 written in Verso, dropped
   because the toolchain it would take on is more than the specification
   needs now: Verso's precompiled libraries do not link on Windows at
   v4.36.0.
6. **Every commit checks it.** The identifiers, the tests' references to
   them and the machine-readable tables are checked by Rust tests in the
   default `cargo nextest run`, and the commit gate builds the book, so a
   broken link or block fails at once. A commit that changes observable
   behaviour, a format or an invariant changes the specification's rule
   for it in the same commit, for every part already written.
7. **The specification is living.** It describes ns-next as it is at
   every commit, as the design documents do, and has no versions or
   editions of its own: a rule no longer true is rewritten, never kept
   beside its successor (decided with the user on 2026-11-23).

## The order of building it

Semantics first (decided with the user on 2026-11-23), then the bytecode
before the image format (2026-11-24), each its own plan, branch and
end-of-batch gates:

1. **The foundation and the syntax**, built: mdBook, the preprocessor, the checks
   of identifiers and references, the rule in `CLAUDE.md`, the book's
   skeleton of five parts and the appendix; and the lexical structure and
   the grammar, the syntax deviations decided one by one, the parser's
   tests and the syntax goldens naming their rules.
2. **The language and the run-time semantics**, built: the other
   deviations decided; the install as it is.
3. **The bytecode**, built: the instruction pages and the register
   effects, both encodings, the decoder's rules.
4. **The image format**, built: the structure, the tags, the validation
   rules, the bounds of a load, and the load and the write as abstract
   operations.
5. **The VM invariants**, built, and the design documents and `CLAUDE.md`
   pointing at the rules by identifier.

The complete install ([liveness-and-reflection.md](liveness-and-reflection.md),
"The complete install"), built after the fifth part, changed the
specification as it changed the runtime: its rules are
`r[runtime.install]`, `r[runtime.install.superclass]`,
`r[runtime.install.epoch]`, `r[runtime.install.module]`,
`r[image.load.obsolete]`, `r[image.load.class-stamps]` and
`r[vm.heap.obsolete-mixin-out-of-tree]`, and the gap of several builders
is gone.

## The fifth batch's decisions

Decided with the user on 2026-11-26:

1. **Every invariant, found by reading the design documents section by
   section.** The chapter "VM invariants" holds every internal rule whose
   breach makes a rule of the first four parts false without a program
   seeing why -- not only the ones `CLAUDE.md` lists because each has
   already produced a defect. [memory.md](memory.md),
   [execution.md](execution.md), [compiler.md](compiler.md),
   [dispatch.md](dispatch.md), [object-model.md](object-model.md),
   [image-format.md](image-format.md) and the rest are read section by
   section for them. The alternatives weighed: `CLAUDE.md`'s internal
   invariants alone, which leaves the collector's safepoints, the tracing
   of weak objects and an optimized copy's dependencies without a rule,
   though their breach is as silent; and those plus what the design
   documents state as a rule in so many words, a boundary no reader can
   draw.
2. **An abstract machine, no Rust names.** The chapter opens with the
   terms it states its rules in -- the object space, an object and its
   words, a handle, the activation stack, an activation and a frame
   object, the nursery and the old space, the remembered set, a
   safepoint, a cache entry, a body and its copies, the code zone, a
   cell, an entry table -- as WebAssembly's specification defines its
   store and its frames, and names no Rust type, function or file, as
   the other four parts name none. Where a rule is enforced in the code
   is the design documents' to say, which point at it. The alternatives
   weighed: the Rust names in the rules, as `CLAUDE.md` gives them, which
   a rename makes false unseen; and the abstract rule with an informative
   line naming the code, a second copy of what the design documents say
   that no test holds.
3. **A rule says what it protects, and the check holds it.** Every
   `vm.*` rule has a line `Protects:` linking the rules it protects;
   `cargo xtask spec` refuses a `vm.*` rule without one, and one whose
   links, followed through other `vm.*` rules, reach no rule of the
   first four parts. The chapter's sections follow the subsystems: the
   model, the heap and the collector, handles and the brand, activations
   and frames, the compiler, dispatch and the caches, machine code, the
   VM mirror and the image loader. Each
   rule's reasoning and the defects it has produced stay in the design
   documents. The alternatives weighed: the same line as a convention no
   check holds, and judgements over the store and the frames as
   WebAssembly's appendix "Soundness" writes them, which would need a
   formal model of the interpreter the book has nowhere.
4. **What finds a breach is named, and every rule has something or says
   it has nothing.** The stress modes and the debug build's checks are
   what finds most breaches, and no `#[test]` names them, so the chapter
   holds a table of detectors -- each stress mode, each stress run that
   finds what none of its modes finds alone, each check of a debug build
   and each check the Rust compiler makes, with the `vm.*` rules whose
   breach it finds -- whose stress rows a test holds to the modes and the
   runs of the stress gate; the book lists a rule's detectors beside its tests. Every `vm.*` rule is named by a test or a detector; where
   neither is possible the rule says so in a line `Undetected:` with the
   reason, and `cargo xtask spec` refuses a rule with none of the three.
   The alternatives weighed: Rust tests alone, which would list nearly
   every `vm.*` rule as untested though the stress gate checks it; and
   the table without the obligation, which leaves a rule nothing checks
   unmarked.
5. **`CLAUDE.md` keeps each invariant short, with its identifiers and
   where the code enforces it.** Each entry of "Invariants that are easy
   to break" keeps its rule in one to three sentences, the identifiers of
   the book's rules, the Rust names of the places that enforce it and the
   section of the design document with its mechanism and history; what
   the book states in full leaves it. The entries that are rules of the
   repository's work rather than of the VM -- the goldens pinned, no
   `{:?}` of a `Value`, a chain walked link by link -- stay as they are.
   The alternatives weighed: a list of identifiers with a line each,
   which takes the rule and its place in the code out of every session's
   context, and today's text with identifiers added, which keeps every
   rule twice.
6. **The design documents point at every rule they state, and say it no
   more.** Wherever a design document states a rule of the book -- of
   any part -- it points at the rule by identifier, and its own
   statement of the rule shrinks to a sentence beside the pointer; the
   reasoning, the alternatives, the prior art, the measurements and the
   mechanism stay whole. The alternatives weighed: pointers added beside
   the prose as it is, which keeps every rule twice, and a block of
   pointers at each section's head, which loses which sentence is which
   rule.
7. **A pointer is the rule's line in backticks, and the check holds it.**
   A design document, `CLAUDE.md` and every other document under `docs/`
   name a rule as `` `r[image.bound.sizing]` ``, the form the book
   declares it in, and `cargo xtask spec` refuses one that names no rule
   of the book. The bare identifiers in backticks the
   design documents used are rewritten so. The alternatives weighed: a
   link into the published book, clickable but showing `master`'s state
   and too long for `CLAUDE.md`, and the bare identifier, which a check
   cannot tell from a file name -- `vm.rs` is a well-formed identifier.
   A relative link to the chapter's Markdown lands at the chapter's head,
   since the anchor exists only in the rendered book.

## The fourth batch's decisions

Decided with the user on 2026-11-26:

1. **The format, the load and the write are normative.** The image
   chapter gives the structure, the tags and the validation, and beside
   them the abstract operations *LoadImage* and *WriteImage*, each in
   numbered steps, so that everything a program observes after `build`
   and `load` is a rule. The alternatives weighed: the format alone, and
   the format with the load, each of which would have left
   program-observable behaviour -- what a weak slot holds after a load,
   the packaging point -- without a rule.
2. **The bound of a rejected load is normative as a property, its
   factors informative.** The decoder refuses before it allocates any
   object of the graph when the sized objects would take more than eight
   words a byte of the input left, and what a rejected load allocates is
   bounded by a constant multiple of the image's length plus a constant.
   The factors -- 8x of the graph bytes and the rest -- stay in
   [memory.md](memory.md), "The amplification bound of a rejected
   load", as the implementation's derivation. The alternatives weighed:
   the factors as the rule, which depend on the build and which no test
   holds, and no memory bound at all.
3. **A send passes as many arguments as its selector takes, and the
   decoder refuses one that does not** (`r[bytecode.verify.send-arity]`).
   Writing the image chapter showed that a decoded image could make the
   process panic. A crafted `==` with no argument reached `Object`'s
   identity leaf, which reads its argument through a checked access that
   panics. A crafted `printString` with one argument answered as if it
   had none. No lowering emits such a send, and both lowerings now assert
   that they never do, so the refusal costs a compiled program nothing.
   With it, a decoded image's code runs as compiled code would. The
   decision covers every message a run delivers by selector, so the
   decoder also refuses a method record whose argument count is not its
   selector's (`r[bytecode.verify.attachment]`), whose body every send of
   the selector would otherwise run over arguments it was not given. The
   alternatives weighed:
   - a run-time error in place of the leaves' assertion, which leaves a
     surplus argument a silent wrong answer and puts a check on the send
     path;
   - writing today's abort down as the rule, which would break
     `r[image.untrusted]`'s promise for the code a load runs.

## The third batch's decision

Decided with the user on 2026-11-24: **both encodings of an instruction
are normative.** The bytecode chapter gives each instruction's wire
encoding, the one an image carries (`image/encode.rs`, `image/opcodes.rs`),
and its eight-byte form, the one the run loop executes
(`bytecode/compact.rs`), each held to the code by a test over a
machine-readable table, so that a change to either changes the book.
The alternatives weighed: the wire encoding alone, as the JVM
specification gives the class file's instructions and leaves out the
fast bytecodes HotSpot rewrites them into
(`prior-art/jdk/src/hotspot/share/interpreter/bytecodes.hpp`, the codes
past `number_of_java_codes`), which would have left the eight-byte form
free to change for the interpreter's sake without the book; and the
eight-byte form as informative prose without rules, which no test would
have held to the code.

## The second batch's deviations

Each deviation the design documents recorded before the second batch
was decided with the user, and the batch carried each decision into the
book -- a rule of ours in the appendix, or Bracha's rule with
ns-next's behaviour marked a gap -- and into the design document it
belongs to. The decisions, taken on 2026-11-23 and 2026-11-24:

1. **Non-integral literals (Bracha §5.1.1).** `2.5` stays a binary
   `Float`: a rule of ours, in the appendix. An exact decimal is a class
   of its own, `Decimal`, reached through a protected accessor on
   `Object` as `Float` and `Fraction` are (Bracha §3.2), with a literal
   of its own: a decimal number, then `s` and an optional scale --
   `2.50s` (scale 2, from the digits written), `2.5s2`, `3s2` (`3.00`),
   `-0.1s` -- as ANSI Smalltalk's scaled decimal writes it; no radix. An
   `s` followed by anything but digits is not the literal's (`2.5sec` is
   `2.5` and the send `sec`). Class and literal are a gap until a batch
   builds them; the meaning of a scale below the digits written
   (`3.14159s2`) is decided in that batch's plan. Alternatives weighed:
   Bracha's `FixedPointNumber` for every non-integral literal, an exact
   `Fraction` as Primordial Soup and Bracha's parser make it
   (`NewspeakPredictiveParsing.ns`, `scanMaybeFraction:`), and the
   suffixes `m` (C#) and `M` (Clojure, which collides with a radix's
   digits).
2. **String literals and Unicode normal form C (Bracha §5.1.5).** A string
   literal holds the code points its source text holds: a rule of ours,
   in the appendix. No language normalizes its literals, nor do
   Bracha's implementations; normalizing only literals leaves every
   string built at run time as it was, which is where decomposed text
   comes from, and costs about 127 KB of tables
   (`unicode-normalization`, measured 2026-11-24). A normalization method
   of the library, if wanted, is a decision of its own.
3. **Tuple literals (Bracha §5.1.7).** `{e1. e2}` is an `ImmutableArray`,
   shallowly immutable, as Bracha's rule says: a gap until the
   collections below are built. With it the collections get read-only
   and value variants, in Kotlin's direction rather than Java's -- a
   class that cannot write has no writing method, rather than one that
   fails -- built from mixins:
   - **The mixins**, protocol without slots, so that they apply to
     `Object` and to `Value` alike: `Collection` (`do:`, `size`,
     `collect:`, `select:`, `inject:into:` …), `OrderedCollection` (a
     defined order: `first`, `last`, `reverseDo:`, `reversed`,
     `do:separatedBy:`), `IndexedCollection` (`at:`, `indexOf:`,
     `copyFrom:to:` …, reading only), `MutableIndexedCollection`
     (`at:put:`, `replaceFrom:to:with:startingAt:`, `sort:`, which leave
     `IndexedCollection`), `GrowableCollection` (`add:`, `addAll:`,
     `remove:` …), `KeyedCollection` (`at:`, `includesKey:`, `keysDo:` …)
     and `MutableKeyedCollection` (`at:put:`, `removeKey:` …).
     `addFirst:`, `addLast:`, `removeFirst` and `removeLast` stay
     `List`'s own.
   - **The classes**: `Array`, `ByteArray`, `WeakArray` and `TypedArray`
     are `Object <: Collection <: OrderedCollection <: IndexedCollection
     <: MutableIndexedCollection`; `List` adds `GrowableCollection`;
     `ImmutableArray` stops at `IndexedCollection`, and `ValueArray` is
     the same on `Value`, holding values only. `Map` is `Object <:
     Collection <: OrderedCollection <: KeyedCollection <:
     MutableKeyedCollection` (`IdentityMap` stays `Map`'s subclass),
     `ImmutableMap` stops at `KeyedCollection`, `ValueMap` is the same on
     `Value`. `Set` is `Object <: Collection <: OrderedCollection <:
     GrowableCollection`, `ImmutableSet` stops at `OrderedCollection`,
     `ValueSet` is the same on `Value`. The views `asReadOnly` answers,
     forwarding to their original and copying nothing, are
     `ReadOnlyArray` (over `Array`, `List`, `ByteArray` and a
     `TypedArray`), `ReadOnlyMap` and `ReadOnlySet`, each with only the
     reading mixins.
   - **The conversions**: `asArray` a mutable copy, as today;
     `asImmutable` a shallowly immutable copy; `asValueArray`,
     `asValueMap`, `asValueSet` a deeply immutable one, failing on an
     element that is not a value (not `asValue`, a `ValueHolder`'s
     selector in Smalltalk); `asReadOnly` a view.
   - **`String` and `Symbol` stay outside the hierarchy**: what a
     string's element is -- a code point, a one-character string, a
     grapheme -- is not one answer, and `indexOf:` finds a substring
     there. `codePoints` answers a `ValueArray` of `Integer`s.
   - **Where they live**: `ImmutableArray`, `ValueArray`, `ReadOnlyArray`,
     `Decimal` and the seven mixins in the kernel; `ImmutableArray` and
     `Decimal`, the classes of literals, get an accessor on `Object`
     (Bracha §3.2); the mixins are handed out by `platform collections`,
     as `Collection` is today; `List`, `Map`, `IdentityMap` and `Set`
     stay in `CollectionsFactory.ns` as they are, and their immutable,
     value and read-only variants are reached only as the answers of
     those conversions.
   The names `Array`, `List`, `Map` and `Set` stay mutable, as Primordial
   Soup's API has them. Alternatives weighed: a mutable `Array` as our
   rule, and the prefixes `ReadOnly` and `Frozen` and the mixin names
   `ExtensibleCollection` (ANSI Smalltalk) and `SequencedCollection`
   (Java 21's JEP 431).
4. **Asynchronous sends and actors (Bracha §5.6, §3.7).** Bracha's rules
   go into the book -- a send `<-:` answers a promise at once, the message
   is delivered in a later turn of its actor, even to the current one, in
   E-Order, and the promise is fulfilled or broken when the turn ends --
   and are a gap: until actors are built, an asynchronous send that runs
   signals an error naming the gap, rather than running synchronously and
   answering the value as it does today, which a program relying on the
   order gets wrong at exit status 0. It fails when it runs, not when it
   compiles, so that a module with `<-:` on a path never taken runs on.
   Nothing of the repository's own sends `<-:`; twelve corpus modules
   do, and only parse. How a turn waits for a promise is open for the
   batch that builds actors
   ([issue 196](../issues/0196-there-are-no-actors-asynchronous-send-signals-gap.md)):
   callbacks and promise
   pipelining as Bracha and E have it, `await` as Swift's actors have it
   (a reentrant actor whose state may change at each `await`), or a
   parked stack as Go's goroutines and Java's virtual threads have it (no
   colouring, but deadlocks if the actor waits, or invisible
   interleaving if it does not) -- each buildable on the activations
   ns-next already suspends into frame objects, which a running-world
   image could then carry.
5. **Values across actors (Bracha §3.1.1, §3.7).** The remote
   representation -- a value passed as itself, copied or shared, every
   other argument as a far reference -- goes into the book with the
   actors, part of the same gap; it is why a value must be deeply
   immutable, which ns-next enforces today.
6. **Pattern literals (Bracha §5.1.9).** Bracha's rule goes into the book
   -- `<_>` is `Pattern wildcard`, `<l>` `Pattern literal: l`, a keyword
   pattern `Pattern keywords: kws patterns: pats`, `Pattern` an
   implicit-receiver send -- and is a gap: until pattern matching is
   built, a pattern literal that is evaluated signals an error naming the
   gap, rather than answering `nil` as it does today. The grammar stays.
   The design of pattern matching itself -- how a variable pattern `?y`
   is bound in the block an application runs, `=>`, `case:otherwise:`,
   the combinators, a subject's `match:` deciding what it reveals, as
   Felix Geller's `NSPatternMatching.ns` in Bracha's canonical
   implementation has them -- is a topic of its own
   ([issue 141](../issues/0141-pattern-literal-signals-gap-pattern-matching-is-not.md)),
   weighed against Scala's extractors, Rust's
   `match` and Java's record patterns.
7. **Reflection (Bracha §8.2).** Bracha's three requirements become rules
   of the book: several reflective changes installed at once and
   atomically, the class of an individual object changed, and the
   current activation reached. What ns-next has -- mirrors that read, one
   `ClassDeclarationBuilder`'s edits installed atomically -- is written
   as it is; what it lacks is a gap naming the work that closes it: the
   complete install ([liveness-and-reflection.md](liveness-and-reflection.md),
   "The complete install") for several builders, superclasses,
   nested classes and classes declared from source, built since, the debugger's stage
   6 for `ActivationMirror`, and an issue of its own
   ([issue 227](../issues/0227-no-setclass-changes-an-object-to-another-shape.md))
   for changing an individual object's class, which no plan covers yet.
8. **A module root's clauses (Bracha §6.1).** The root rule
   ([object-model.md](object-model.md), "The root rule": the seven
   combinations of `Object` and `Value`, anything else a resolve error
   before anything runs) becomes a rule of ours, in the appendix: Bracha
   evaluates the clause "as if it was a top level expression" and leaves
   open what such an expression reaches with no globals and no enclosing
   object.

Open: [issue 139](../issues/0139-decimal-and-its-literal-are-not-built.md),
`Decimal` and its literal are not built;
[issue 140](../issues/0140-tuple-literal-is-mutable-array-and-read-only.md),
a tuple literal is a mutable `Array`, and the read-only and value
collections are not built;
[issue 141](../issues/0141-pattern-literal-signals-gap-pattern-matching-is-not.md),
a pattern literal signals the gap: pattern matching is not built;
[issue 196](../issues/0196-there-are-no-actors-asynchronous-send-signals-gap.md),
there are no actors: an asynchronous send signals the gap.

## Open

- Whether an executable oracle checks the specification later: decided
  with the user on 2026-12-08 for a mechanized model in Lean 4, the
  grammar first ([issue
  417](../issues/0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md),
  closed with it); its design -- the Lean grammar the
  book's one source, its blocks generated from it -- is
  [formal-model.md](formal-model.md)'s, and the project,
  `formal-model/`, has the grammar built, its first layer: the lexical
  structure and the grammar modelled, a lexer and a reference parser
  proved to compute exactly them, `ns-syntax`'s lexer and parser held
  to them by the differential runs of its gate, `cargo xtask gates
  lean`, and the book's grammar and lexical blocks printed from it,
  which the gate checks current. The first layer still leaves open the
  proof that every production is reachable and productive and the
  printer's round trip, issues 423 and 424; the semantics are the later
  layers, issues 425 and 426 (below).

Open: [issue
425](../issues/0425-the-static-semantics-are-checked-by-no-formal-model.md),
the static semantics are checked by no formal model; [issue
426](../issues/0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md),
the dynamic semantics have no executable reference interpreter;
[issue 5](../issues/0005-libtest-mimic-trial-cannot-name-rule-of-book.md),
a `libtest-mimic` trial cannot name a rule of the book;
[issue 7](../issues/0007-book-has-no-chapter-on-core-library.md), the
book has no chapter on the core library;
[issue 8](../issues/0008-many-vm-invariants-bundle-several-clauses-under-one.md),
many VM invariants bundle several clauses under one identifier.
