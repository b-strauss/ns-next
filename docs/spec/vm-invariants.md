# VM invariants

The internal rules of ns-next's virtual machine that no program observes
as such, but whose breach would make a rule of the other parts false --
a slot that answers another object, a weak entry that outlives its key,
a send that runs the wrong method -- most often without an error and at
an exit status of 0. Each rule says which rules of the language, the
run-time semantics, the bytecode or the image format it protects, and
what finds its breach: the tests that name it, the detectors of the
last section, or, where nothing can, a line `Undetected:` saying why.
The rules are stated over the abstract machine the next section
defines and name no part of the code; the design documents say where
each rule is enforced and point at it by its identifier, and keep its
reasoning, its mechanism and the defects it has produced.

## The model

The **interpreter** runs bytecode: its **run loop** fetches each
instruction of the running activation's body and executes it. A **host**
is the program that embeds the virtual machine; it enters the run loop
only through the one **host entry**, and each entry is a **run**. A
send's **decision** -- the lookup and what it answers -- is made before
the callee is pushed. Where a routine of the virtual machine would have
to run a block or a method, it answers instead a **step** the run loop
schedules. The **bootstrap** builds the kernel's classes before anything
runs; the **shipped modules** are the core library the binary embeds,
the **kernel** first among them. The terms of the language and the
run-time semantics -- a factory, a lazy slot, an ephemeron and its
finalizer, the handler search, a module's version, a breakpoint, an
evaluation at a stop -- keep the meaning those parts give them.

The **object space** is the one region of memory every heap object lives
in. An **object** is a sequence of **words**: a header word, which holds
its format, its size in words, its dispatch id and the collector's bits;
its class word, which names its class object; and its fields. The
**format** decides which words are pointers the collector reads, which
are weak, and which are numbers or bytes it never reads as pointers. A
value is one tagged **word**: an immediate small integer, an immediate
float, one of the constants nil, false and true, or a pointer to an
object. Every region of the virtual machine -- the object space, the
activation stack, the cells, the tables of machine code, the code zone --
lies in a **reservation** of address space -- an interpreter's at fixed
offsets of one **cage** -- of which only a prefix is **committed**,
backed by memory; a region grows by committing more and
gives memory back by decommitting it. A **boxed float** is a float
outside the immediate range, held in an object of its own.

A **handle** names an object, or a frame on the activation stack, by its
offset from the start of the space it lies in. It means something only
against the heap that minted it, and only until the next move of what it
names. A **root** is a place outside the object space that the collector
enumerates and every move rewrites; a host keeps a value across a run
only in one. Every move advances the heap's **move epoch**. Inside an
entry a handle carries the **brand** of that entry, which keeps it from
leaving it; at rest, between entries, a value is held only in a root.

The **activation stack** is a region of its own holding one **frame**
per running **activation**: a header -- its body, its receiver, its
current class, its sender, its program counter -- and its registers. An
activation is named by its offset on that stack, counted in words from
the stack's outermost end, which a later push
reuses once it is popped. A **frame object** is an object of the object
space that stands for an activation: made on demand (*reified*) when a
closure, a frame reference or the debugger needs one, **married** to its
activation while that runs, **divorced** -- given what of its registers is
kept -- when the activation is popped, and **suspended** when the
activation is taken off the stack to be resumed later. The registers of an
activation that lie off the stack are in a **register array**, an object of
the format of an `Array` that no program reaches, or, of an activation known
to keep them when its frame object was made, in that object's own fields. A
**continuation** is what a step the run loop scheduled carries on with
when the activation below it is next resumed. The **depth reserve** is
the room past the depth limit kept for the handler that runs when the
limit is reached.

An activation's registers begin at its **register base**: its arguments
and the locals its body declares lie below the body's local count, the
**scratch registers** above it, and its **program counter** names the
instruction it stands at. A **side table** lies beside the activation
stack and holds rows its frames name: the continuations' rows, the
suspension table of suspended activations and of running ones whose
registers lie apart, and the rows that hold what a
frame's header does not. The **leftover analysis** computes, for each
program counter of a body, the registers the frame has not written since
its push, which may hold a word a callee or a popped frame left: those
registers are **tainted**. A register the frame **needs no more** is one
it reads on no way on before it writes it, or a tainted one. A block's
**home** is the activation of the method it was made in, which its
non-local return returns from; an **unwind marker** marks an activation
an unwind stops at -- an `on:do:`, `ensure:` or `ifCurtailed:`. The
**unwinder** is the one routine that carries out every unwind -- a
non-local return, an exception's return or retry, a debugger's restart
-- and the **depth count** is the number of activations the depth limit
is held to, from which a few block activations are **exempt**. The
**native stack** is the running thread's stack, on which the host, the
run loop and every call into Rust lie; compiled frames and their
**return addresses** lie on the activation stack.

The object space holds a **nursery** -- **eden**, where new objects are
allocated, and two **survivor** spaces -- below the **old space**. A
**scavenge** copies the nursery's live objects into a survivor space or,
by age, into the old space (*tenures* them), leaving a **forwarder** at
each place it vacated. A **full collection** marks every live object of
both generations, settles the weak objects and slides the survivors down
into the old space. A **move** is any rewrite of an object's offset: a
scavenge, a full collection, or `MOVE_OBJECTS`'s shift. The **remembered set**
lists the old objects that may name a young one, so that a scavenge, which reads
only the nursery and the remembered objects, finds every young object an old one
reaches. The **write barrier** is the decision every store into an existing
object makes to keep that set exact. The **bulk forward** is the one operation
that rewrites every reference to a group of objects to name others, behind
`become:` and every install of an edit. New objects are allocated by the
**bump cursor**, which moves eden's top up towards its **limit**;
machine code allocates inline only below the **fast limit**, which lies
below the **scavenge threshold**, the top past which an allocation
requests a scavenge. Each object's header carries a **mark bit**, set
while a full collection marks it, and a **remembered bit**, set while it
is in the remembered set. The **forwarding table** maps, chunk by chunk,
each survivor of a full collection to its new offset. An ephemeron whose
key nothing but ephemerons reaches is **mourned**: each of its fields is
set to nil, its finalizer never run. The
**canonical table** holds the one symbol object of each interned text,
and a **weak table** holds the symbols a program makes until the
canonical table adopts them; a **reified mixin** is the object that
stands for a mixin in reflection.

A **safepoint** is the point between two instructions of the run loop --
at a switch to another activation and at a backward jump -- where the
loop serves what was requested of it: a collection, a debugger's stop, a
compilation, a stress mode's action. Nothing else collects, moves
objects or stops the run.

A **mixin** is a class declaration's compiled behaviour; a **mixin
application** is a mixin applied to a superclass, shared by every class
object of that shape, and a **level** is one application in a class's
chain. A **guard**, or **dispatch id**, is the number of an application
that every instance's header carries and every cache compares. A
**body** is a compiled method, block or initializer; it belongs to a
**family**, the body and the blocks in it, whose sends are numbered and
whose caches lie at its **feedback base** in the heap's cache space. A
**code id** names a body in the per-heap table of compiled code. A
nested class's class object is cached in a **hidden slot** of its
enclosing object, which marks it while the class is being created. A
family's **family size** is the number of its send sites. An install of
an edit replaces a mixin by a new version under its id, the old one
**superseded**. The **code table** holds the heap's compiled bodies by
code id, and the **application id table** holds each application's row
for machine code.

The **compiler** lowers a resolved module's bodies into instructions, by
one of two **lowerings**: the **optimized lowering**, which inlines
control flow and caches its sends, and the **reference lowering**, which
emits every send uncached and is the oracle the optimized lowering is
held to. A body is stored and run in the instructions' **eight-byte
form**, with a **wide form** for an operand past its range. A body's
**debug tables** -- its statement table and its variables' metadata --
say where its statements begin and which register holds which variable.
An application's **slot base** is the index of its level's first own
slot in an instance; a mixin's instructions name its own slots relative
to it. Before it, the **resolver** binds each name of the module -- to a
slot, a lexical send, a send to the VM mirror -- and the compiler lowers
the bindings it recorded. An **own-slot instruction** reads or writes a
slot of the receiver by its index from the slot base. A block that
captures a local its home may write after the capture reaches it **by
reference**: in the reference lowering and in a **fallback closure** --
the closure an inlined conditional makes when its receiver is no boolean
-- through the home's registers, whose depth is the instruction's
**outer reach**; in **converted** code, a captured local is copied into
the closure or shared through a **vector**, an object holding it.

A **cache entry** records, for one send site and one key -- the
receiver's guard, and whatever else the lookup's answer depends on --
the answer the lookup gave; the **global cache** does the same for sends
that have no site of their own. The **mutator** is the state the run
loop steps -- the heap, the activation stack, the caches -- which one
party at a time holds exclusively: the run loop while it runs machine
code, a leaf while machine code calls it. A **cell** is the
machine-readable form of a site's entries that machine code calls
through. A **leaf** is a routine of the virtual machine that machine
code or the interpreter calls to do one thing a send or an instruction
asks -- an arithmetic operation, an allocation, a mirror operation --
and that runs no Newspeak code. A **stub** is a piece of shared machine
code that a cell or an instruction jumps to: a polymorphic or
megamorphic dispatch, an accessor, a closure's call, the entry and the
exit.

A **primitive method** begins with a leaf and runs its body only when
the leaf declines; a **quick method** answers a constant, a slot or the
receiver. Both carry a **fast path** a send takes without pushing an
activation. A **verified slot-level pair** records that a receiver's
application was verified to have a level, so its slot accesses there
need no further check.

Machine code lives in the **code zone**, one region mapped twice, an
executable view and a writable one. A body compiled by the baseline
compiler has a **lean** copy and, where it makes a closure, a **reifying
twin**, whose frames may be reified; a body optimized has **optimized
copies**, one per receiver application and level it was entered at -- one
that makes a block of the body's own scope reifies its frame itself --,
each with its **interrupt points**, where the frame it leaves matches the
interpreter's word for word. The **machine entry table** names, per code
id, the machine code a closure's call jumps to; a method body's
**dispatching rows** name, per receiver key, the optimized copy a
dispatching stub jumps to. The **entry block** holds the words that
every entry into machine code reads and that do not change between
entries; the **machine words** are the heap's further words machine code
reads and writes -- the safepoint request word, the depth limit -- some
of them set from another thread. An **exit** hands a frame running
machine code to the interpreter at the instruction it reached; an exit
at any depth **materializes** every compiled frame above it as the
interpreter's frames. Frames **stand** through a safepoint they are not
materialized for. The **cut** carries out a non-local return in
machine code without an exit.

The **baseline compiler** compiles a body's instructions one by one into
**baseline code**, which keeps every value in the frame. A **poll** is the check
of the safepoint request word machine code makes at a backward jump, leaving for
the safepoint when one is requested. A body's **data words** lie in the code
zone beside its code; among them its lean copy's **transfer words**, which name
its twin, and its **budget word**, which names the body's row of **optimization
budget**, the count its baseline code spends until it requests an optimized
copy. The optimizing compile reads a **snapshot** of the body and of its
callees, builds an **SSA graph** -- whose **frame nodes** may run other code
while the frame waits --, inlines callees as **inlined scopes** behind a
**type-case** on the receiver's application, and gives a value that lives across
a frame node one **slot** of the frame. Each point an observer may meet the
frame at, a guard that fails and **traps**, leaving the copy for the baseline
code, among them, has a **description**, which says where each value is. A
**stretch** is the run of compiled frames machine code pushed since it was
entered, at its **entry frame**. A body that keeps exiting is **abandoned** --
its code freed -- and **revived** later. A method body's **dispatching word**,
among its data words, names its block of dispatching rows. An optimized copy
records its **dependencies** -- what it inlined and what it assumed -- and is
**invalidated** when one changes, **retired** when it keeps trapping or exiting;
a cache's **executed** and **trapped** bits say whether its site ran and whether
a guard there failed. The code zone is **compacted** -- its live bodies slid
together -- when a compile finds no room.

The **VM mirror** is the one object through which the shipped core
library reaches the virtual machine's leaves. The **image loader**
decodes an image, which is untrusted input, into a heap; each record's
object is first allocated as a **placeholder** and filled in place. A
**stress mode** runs the suite with one action of the virtual machine --
a move, a collection, an exit -- forced at the safepoints it picks; a
**debug build** adds checks a release build leaves out. A value the
debugger **withholds** is never handed out for a client to act on. A
**trace event** or a **listing** of a body's code is queued where it is
recorded and delivered to the host's sink at a flush. A **mirror send**
is a send to the VM mirror, which only the shipped modules can make;
each selector the mirror understands is a **mirror row**, carried out by
its leaf. The image **encoder** writes an image and the **decoder**
reads one; a **module instance** is the object a module's root class
makes for a program. The **embedded code** is the shipped modules'
compiled code the binary carries, with a **fingerprint** of the sources
it was compiled from.

## The heap and the collector

r[vm.heap.collection-only-at-safepoint]
A scavenge, a full collection and every move of objects run only at the
run loop's safepoint -- polled at a switch to another activation and at
a backward jump -- or between entries; an allocation, a table's growth,
a leaf, a send's decision and a stretch of instructions at most request
one. A send's decision therefore reads its arguments in place in the
sender's registers, which nothing moves or pops before the push.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash),
[`runtime.send`](runtime.md#r-runtime.send),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order)

r[vm.heap.no-native-frame-below-safepoint]
The run loop is entered only from outside it, by the one host entry: no
decision, leaf, step or continuation re-enters it, the safepoint or a
host's send, so between two instructions the native stack holds the host
and the run loop and nothing between them, no native frame holds a value
across a safepoint, and the roots beyond the activation stack are the
host's values alone. A block a leaf would run is answered as a step the
run loop schedules.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search)

r[vm.heap.roots-complete]
Every place outside the object space that holds a handle or a stored
word is enumerated to the collector and rewritten by every move: the
bootstrap roots, the depth reserve's frame, every tagged word of the
activation stack below its top -- of compiled frames that stand, each their maps
name, with the machine registers their poll kept
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)) --, the side
tables of continuations and of activations with registers off the stack, the
host's root table, the frame class, the remembered set (for a scavenge), the
literal table's rows (for a scavenge, the rows naming a young object, recorded
as each is filled) and the weak tables (forwarded, not marked); marking,
forwarding and the scavenge reach the mutator's roots through one enumeration. A
continuation's row is freed only by the pop of its activation or moved into a
suspension's row and back, or into a wrapper its activation names instead and
back, and a suspended chain nothing else names stays alive while its rows
remain.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`semantics.exception.resumable`](language/semantics.md#r-semantics.exception.resumable),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.heap.format-decides-pointer-words]
An object's pointer words are named by one enumeration decided by the
format in its header: forwarding, every move and the remembered set's
verification read all of them, a weak word included, and marking and the
scavenge read them less only the weak words; no other enumeration of an
object's pointer words exists, so a word one collector reaches the other
reaches, and a weak word of a live object is rewritten wherever its
referent moves.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.shared-registers-traced-through-closures]
A register of a frame that the frame needs no more
([`vm.activation.dead-registers-nilled`](#r-vm.activation.dead-registers-nilled))
and a block of its body names by reference is the blocks', wherever it lies: on
the stack, in a register array of a suspended activation or of one with its
registers apart, or in what a returned one kept, whose every register is. A
marking takes no such register from the frame. It takes it from each closure it
marks that was made in the frame and whose body, or a block inside that body,
names it, whichever of frame and closure it meets first; a closure marked keeps
its frame's object, and that one the closure the frame runs, which names what
its own blocks name of the frames further out. A closure whose body the frame's
body does not make names every register of it. What no marked closure named
holds the word of a dropped register once the marking is over, unless it names
an object that is alive all the same.

Only a marking decides, and so only a full collection lets such a register's
object go. A scavenge cannot tell whether an old closure is still reachable: it,
every forward and every move take all these registers for the frame's, and
rewrite them. While every variable is kept for a debugger, while an expression
is evaluated, and from an evaluation that makes a block to the first marking
that finds no such block, the frame keeps them, since such a block names
registers that no block of the frame's body does. An image's writer decides as a
marking does.

Protects:
[`runtime.memory.variable-lifetime`](runtime.md#r-runtime.memory.variable-lifetime),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local)

r[vm.heap.non-pointer-words-untraced]
The collector never reads as a handle a word that is not one: an
arbitrary-size integer's digits, a boxed float's bits, a string's code
points, a byte array's bytes, the header word, and the numbers an object
carries (a closure's code id and feedback base, a class object's builtin
tag, applied clause and application, a frame's numbers).

Protects:
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`semantics.literal.float`](language/semantics.md#r-semantics.literal.float),
[`semantics.literal.string`](language/semantics.md#r-semantics.literal.string),
[`semantics.literal.integer`](language/semantics.md#r-semantics.literal.integer)

r[vm.heap.mark-bit-clear-outside-collection]
An object's mark bit is set only while a full collection runs and is
cleared, with its age, as the compaction moves each survivor; outside a
collection no object is marked.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.forwarding-table-exact]
At the start of every full collection every chunk of the forwarding
table outside the occupied ranges is clear, so a survivor's new offset
counts only this collection's live words; the slide moves the old
space's survivors down and the nursery's above them in address order, so
no copy overwrites a survivor not yet moved, and every forwarded handle
names a survivor.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash)

r[vm.heap.resolved-future-replaced-in-fields]
Once any future exists in a heap, a full collection, before it marks,
rewrites every object field holding a resolved future -- an instance's
or array's field, a weak word, an ephemeron's field, a closure's copied
value -- to the future's value, never a register, a frame object's
register or a host root; a resolved future's value is never itself a
future, and a future whose state words are no well-formed future's is
never seen through. A scavenge and a move replace nothing.

Protects:
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous),
[`semantics.value`](language/semantics.md#r-semantics.value),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.heap.resolved-future-judged-by-value]
In both collectors a resolved future held in a weak word or as an
ephemeron's key stands for its value: the entry lives exactly as long as
the value does, never as long as the proxy, an unresolved future is
judged as itself, and both collectors apply one test of what a resolved
future is.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron),
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous)

r[vm.heap.id-reclaimed-only-when-unnamed]
A full collection reclaims a per-heap id -- a guard, an application, a
module's tree of mixin ids, a superseded mixin version, a code id, a
cache range -- only between marking and compaction and only once nothing
names it: no marked object, header, cache entry or recorded guard, no
running or suspended activation (its entered level counted), no reified
mixin or host holder, no live customized optimized copy that
relied on the application while its key lives without it, no optimized
copy that inlined the body and no breakpoint that patched it; a superseded
version stays while a closure,
a frame or an activation runs its code, and a class's change of
application restamps every instance before its old guard can be freed.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.install`](runtime.md#r-runtime.install),
[`image.write.edited`](image-format.md#r-image.write.edited)

r[vm.heap.literal-rows-live-with-body]
A body's range of the literal table is given once per heap and lasts as
long as the body: the table holds the body weakly, by its address, and
frees the range -- its rows emptied -- only at a full collection that
finds the body dead, between marking and compaction. Machine code that
reads a row by an offset compiled into it therefore reads its own body's
row for as long as it can run: a body's code is entered by nothing once
the body died, an optimized copy keeps every body it inlined alive, and
machine code a frame may stand in after it was unlinked keeps its own
body alive until it is reclaimed; a row is filled once,
by the literal's first evaluation, never by a checked one.

Protects: [`bytecode.instruction.load-literal`](bytecode.md#r-bytecode.instruction.load-literal),
[`semantics.value.identity`](language/semantics.md#r-semantics.value.identity)

r[vm.heap.barrier]
Every store of a word into an existing object, by the interpreter or by
machine code, a store into a weak slot included, makes the barrier's
decision: an old holder that comes to name a young object is remembered.
Only an initializing store into an object just allocated skips it;
besides those only the collector's own rewrites, the bulk forward (which
remembers every old holder that names a young object after its rewrite)
and the replacement of resolved futures (right before a full collection)
write words without it.

Protects: [`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.frame-copies-remembered]
A divorce that copies registers into an old frame object, or makes it name
a young register array, remembers the frame object when a word it wrote
names a young object, and a suspension does for the sender it writes; a
write into a register that lies off the stack remembers the object that has
the register, a frame object or a register array, by the same rule. A
register array just made needs no barrier: it is young, or it was born
remembered. A register on the activation stack, a root, takes none either.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.heap.old-allocations-born-remembered]
Every object allocated in the old space outside the image decoder is in
the remembered set from its allocation, since its initializing stores
take no barrier and may store young values; the decoder's objects are
allocated only after everything they can name was tenured, and machine
code places an object old only through the interpreter's own cold
allocation.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.heap.remembered-set-exact]
The remembered set holds each old object that may name a young one
exactly once, an object carries the remembered bit exactly when it is an
entry and no young object carries it; a scavenge rebuilds the set,
keeping an old object only if a word of it, a weak word included, still
names a young object, a full collection empties it and clears every bit,
and a move relocates each entry through the shift it applies to the
objects.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.no-forwarder-reached]
A forwarder exists only while the scavenge or the bulk forward that made
it runs; once it ends nothing names one, so no send, accessor, leaf,
identity comparison, encoder or describer meets one and its reserved
guard is never compared, a scavenge copies a young object at most once
so every forwarder chain it follows is one link, and a forwarder keeps
its word count so the space stays walkable until it is reclaimed.

Protects:
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`semantics.send.ordinary`](language/semantics.md#r-semantics.send.ordinary),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.bulk-forward-atomic]
The bulk forward validates every pair before it writes anything and
changes nothing when it refuses; it then gives each replacement the old
object's identity hash, turns each old object into a forwarder, rewrites
every handle the heap and the run's roots hold in one walk, keeps the
remembered set for every old holder that now names a young object and
invalidates the caches -- every cache for the bulk forward's leaf, and
for an install's own forward exactly the entries naming an application
the install re-applies, whose instances are all it forwards -- all
inside one leaf with no safepoint and no instruction between; no live
object moves.

Protects:
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`runtime.install`](runtime.md#r-runtime.install),
[`semantics.reflection.atomic-install`](language/semantics.md#r-semantics.reflection.atomic-install),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash)

r[vm.heap.install-commit-runs-nothing]
The commit of an install replaces mixin versions, re-applies class
objects, migrates instances and invalidates caches without running
Newspeak code, sending to a user object or polling a safepoint between
the end of its preparation and its own end; every failure arises before
anything is replaced, and a failed install changes no version,
application or guard. The new superclass clauses an install evaluates
run before the commit, as program code in activations of their own
leaf's, and the commit only reads what they answered.

Protects:
[`semantics.reflection.atomic-install`](language/semantics.md#r-semantics.reflection.atomic-install),
[`runtime.install`](runtime.md#r-runtime.install),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.heap.install-prediction-matches-commit]
Before its commit begins, an install predicts every chain the commit
re-applies -- each level's mixin, the clause that added it, the
declaration of the class its clause names and its enclosing object, the
class object's declaration scope and the chain's value facts -- from
the same inputs the commit reads, and a refusal that depends on what
the commit builds is decided on that prediction, since the commit
cannot be undone once it starts; the commit builds exactly the
predicted chains.

Protects:
[`runtime.install`](runtime.md#r-runtime.install),
[`semantics.reflection.atomic-install`](language/semantics.md#r-semantics.reflection.atomic-install)

r[vm.heap.obsolete-mixin-out-of-tree]
A nested declaration an install removes is obsolete: its id leaves its
enclosing declaration's nested list, so no new application of the
enclosing class reserves it a hidden slot and no module's text holds it,
and it roots a tree of mixin ids of its own, its nested declarations and
class sides in it, in no module's tree. Its row and its last version
stay, its class objects, instances and subclasses running that version,
until a full collection finds nothing naming its tree, which it frees on
its own, whether or not the module it was removed from lives; a module
freed before it leaves the obsolete root naming no enclosing row. No
builder edits an obsolete declaration.

Protects: [`runtime.install`](runtime.md#r-runtime.install),
[`semantics.reflection.atomic-install`](language/semantics.md#r-semantics.reflection.atomic-install)

r[vm.heap.migration-by-declared-name]
An install migrates each instance whose layout changed by copying every
field by the name of the level that lays it down and, for a declared
slot, the slot's name, for a hidden nested-class slot the nested
declaration's id. A level is named by its owner -- the declaration whose
`<:` clause applies it, or whose own mixin it is -- that owner's
occurrence in the chain counted from the instance's class down, the
level's mixin and its place among the owner's levels, all read before
the commit changes any chain: while the install leaves the owner's own
clauses as they were, the index of the clause that applies the level, or
the owner's own level; where it changes them, the class the level's
clause names (the owner itself for its own level) and that class's
occurrence among the classes the owner's clauses name, in text order. So
no superclass change of one class shifts the name of a level another
declaration owns, a clause's level keeps its name when the class an
earlier clause names gains or loses a body, and where an owner's own
clauses change, its first remaining `<: M` takes the values of the first
former clause naming `M`, and a level whose clause names another class
than before starts nil. A slot the
edit adds or moves starts nil with no initializer run, shadowing slots of
one name stay apart, fields are written through the store accessors, and
only instances are forwarded.

Protects: [`runtime.install`](runtime.md#r-runtime.install),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`semantics.slot.accessors`](language/semantics.md#r-semantics.slot.accessors),
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application)

r[vm.heap.weak-settled-before-compaction]
In a full collection, marking is followed, in this order, by the
ephemeron fixpoint (a value and a finalizer reached only through a live
key, a chain of ephemerons collected whole), the mourning of every
unresolved ephemeron and the clearing of every weak word naming an
unmarked object, and only then may compaction run, since its forwarding
answers only marked objects.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron)

r[vm.heap.weak-words-hold-no-value]
A `WeakArray`'s slot and an ephemeron's key hold nil, an object that is
no value, or a resolved future standing for either: the leaves that store
one judge it right before the store, a load refuses an image holding any
other, and the commit of an install that makes an object a value clears
every such word naming it, in both generations, before anything runs. The
bulk forward, which rewrites such words too, forwards no object that is no
value to one that is.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron),
[`runtime.install`](runtime.md#r-runtime.install)

r[vm.heap.weak-settled-before-nursery-vacated]
A scavenge forwards every young weak word to its object's copy or sets
it to nil, and mourns each ephemeron whose key did not survive, before
the nursery is vacated; it remembers, once, an old weak object or
ephemeron that still names a young object afterwards.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron)

r[vm.heap.ephemeron-key-first]
An ephemeron's first field is its key and the collectors read it as
such: the kernel declares the ephemeron's slots in that order with no
initializer, so instantiation writes none of them, and the fields are
reached only through accessors of the ephemeron's own format, never the
instance-slot accessors.

Protects:
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron)

r[vm.heap.symbol-canonical]
A symbol object is made only through the two canonicalizing operations
-- the canonical table, or the weak table of program-made symbols whose
object the canonical table adopts once the text is interned, the prune
adopting every surviving one -- so a heap holds at most one symbol
object per text; a decoded symbol enters the canonical table at once and
a second one of a living text is refused, instantiating the symbol class
is refused, and both tables are weak, forwarded by every move and pruned
by every collection, their inverse maps rebuilt after every move.

Protects:
[`semantics.literal.symbol`](language/semantics.md#r-semantics.literal.symbol),
[`image.verify.symbols`](image-format.md#r-image.verify.symbols),
[`image.load.symbols`](image-format.md#r-image.load.symbols)

r[vm.heap.symbol-hash-from-text]
A symbol's hash is a function of its text alone, never of the canonical
table's number or of its address, so it does not change when the
canonical table adopts a program-made symbol and is the same in every
process and across an image.

Protects:
[`semantics.literal.symbol`](language/semantics.md#r-semantics.literal.symbol)

r[vm.heap.reified-mixin-canonical]
A mixin is reified as at most one object per mixin per heap, held in a
table indexed by the mixin's id that is weak in a full collection,
strong in a scavenge and forwarded by every move; an object stands for a
mixin only if the table holds it for the id its field names, a decoded
reified mixin enters the table at once and a second is refused, and a
marked entry keeps its mixin's id alive.

Protects:
[`semantics.reflection.mirrors`](language/semantics.md#r-semantics.reflection.mirrors),
[`image.verify.mixin-records`](image-format.md#r-image.verify.mixin-records)

r[vm.heap.every-mover-realigns]
A byte array's data begin at the first 32-byte address of its block, an
offset computed from the block's address and never stored, so the
object's size in words never changes; every operation that copies such
an object to another address -- the scavenger's copy, the compaction's
slide, `MOVE_OBJECTS`'s shift -- moves the data to the new block's
alignment, and the decoder places them at its placeholder's.

Protects:
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.heap.byte-array-own-format]
A byte array has a format of its own, never a string's, so that every
decision made by format alone -- is it a string, its shape, its
description, its encoding -- is right for it; no object of a string
format is a byte array and no byte-array body is accepted under another
class.

Protects:
[`semantics.literal.string`](language/semantics.md#r-semantics.literal.string),
[`image.verify.byte-arrays`](image-format.md#r-image.verify.byte-arrays)

r[vm.heap.objects-never-grow]
Every object keeps its size from its allocation to its reclamation; a
change of an object's size takes a new object and a bulk forward of the
old one's references.

Protects:
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`runtime.install`](runtime.md#r-runtime.install),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.access-within-object]
Every field, element and register access through an object indexes that
object's own block, which ends where its header says, so no access
through one object -- a crafted image's by-reference register write
included -- reaches another object's words; every view of a reservation
covers only committed accessible memory and none outlives a change of
what is accessible.

Protects: [`image.untrusted`](image-format.md#r-image.untrusted),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.field-access-total]
The heap's field read and write are total: an index past an object's
fields writes nothing and reads as an empty slot, so an own-slot
instruction's index, which the image decoder does not bound, never reads
or writes outside the object.

Protects: [`image.untrusted`](image-format.md#r-image.untrusted),
[`image.verify.not-checked`](image-format.md#r-image.verify.not-checked)

r[vm.heap.bump-limit-within-committed]
The bump cursor's limit never lies past committed read-write memory --
every change of the committed pages clamps it -- and machine code moves
the top only by a bump ending within the limit; the fast limit lies
below the scavenge threshold and short of eden's end by `MOVE_OBJECTS`'s slack,
is placed again by every change of eden's start, top or threshold, and refuses
every fast bump while the decoder allocates old.

Protects: [`image.bound.linear`](image-format.md#r-image.bound.linear),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.heap.fixed-layout]
Every region machine code reads or writes by address -- the object space,
the activation stack, the application id table, the cells, the literal
rows, the machine entry table, the optimization budgets, the optimized
copies' table, both views of the code zone and the words page of the
machine words, the entry block and eden's bump cursor -- lies at its
fixed offset of one cage whose base is a multiple of its size, unless it
is reserved apart: at another size than its region's, while its region
is claimed, or where no cage could be reserved. The words page stays
claimed and committed, and the cage reserved, while any of its words is
held. A region is claimed by one
reservation or zone at a time, no two regions overlap, and a region is
given back with its pages decommitted, so that a region claimed again
reads zeros as a fresh reservation does and a reservation in the cage
is to its user what one apart is; a region the system did not take back
whole stays claimed until the cage is released, which frees it. Which offsets is a performance
decision, not this rule's (`docs/design/memory.md`, "The cage").

Protects: [`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.heap.allocation-initialized-before-read]
An allocation writes its header and class word and fills or stores every
field before any safepoint and before any read of the object, in the
interpreter and in machine code alike; the header is written only by the
heap's allocation paths.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate)

r[vm.heap.precomputed-header-matches]
A header precomputed for an allocation -- an application's instance
header, the closure, frame and boxed float guards -- carries the guard a
lookup of the object's class would answer, and an application's instance
header carries the under-construction mark exactly when the application
inherits from `Value`; an application's dispatch id, slot count and
inheritance of `Value` never change after it is registered, and the
class word is read from the class object at every allocation.

Protects: [`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`runtime.send`](runtime.md#r-runtime.send),
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object)

r[vm.heap.under-construction-only-on-value-instances]
The under-construction mark is set only on an ordinary instance -- the
format of an object of fixed pointer fields -- of a class that inherits
from `Value`, by its factory's allocation or by what rebuilds a marked
instance and carries the mark over -- an image's load, an install's
migration -- and cleared only by its factory's completion or by an
install that re-parents its class off `Value`; no other allocation sets
it, every mover keeps it, and an object of any other format never reads
as marked. The mark shares its header bit with
a large integer's sign, so a mark set or cleared on another format would
change the integer's value, and a sign read as a mark would make a large
integer look unfinished.

Protects: [`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`bytecode.instruction.complete-instance`](bytecode.md#r-bytecode.instruction.complete-instance),
[`runtime.install`](runtime.md#r-runtime.install),
[`semantics.literal.integer`](language/semantics.md#r-semantics.literal.integer)

r[vm.heap.value-tags]
A value is one word whose low three bits say what it is -- a handle, a
small integer, a constant (nil, false, true) or an immediate float --
the other patterns never produced, so that one bit tells a small integer
and the collector reads a word as a handle only under the handle's tag.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`semantics.literal.integer`](language/semantics.md#r-semantics.literal.integer),
[`semantics.literal.float`](language/semantics.md#r-semantics.literal.float),
[`semantics.literal.boolean-and-nil`](language/semantics.md#r-semantics.literal.boolean-and-nil)

r[vm.heap.number-one-representation]
Each integer and float has exactly one representation: an integer in the
small-integer range is always immediate and never an arbitrary-size
integer object, which is canonical (no zero top digit, zero never
negative), a finite float in the immediate range is never boxed, and
every NaN a float object holds is the one canonical NaN, the quiet
positive NaN with no payload, whatever payload its computation left; one
function makes each kind of number from a computed one, and machine
code's box of a float writes what that function writes.

Protects:
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`semantics.literal.integer`](language/semantics.md#r-semantics.literal.integer),
[`semantics.literal.float`](language/semantics.md#r-semantics.literal.float),
[`image.verify.numbers`](image-format.md#r-image.verify.numbers)

r[vm.heap.fraction-normal-form]
A fraction object has exactly two integer fields, reduced, its
denominator above 1 and its sign on its numerator, so equal fractions
have equal parts and no fraction equals an integer; only the runtime
makes one, through one function, and an object is a fraction only by its
class's builtin together with exactly two fields.

Protects:
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`image.verify.numbers`](image-format.md#r-image.verify.numbers)

r[vm.heap.string-canonical-width]
A string or symbol is stored in the one-byte format exactly when every
code point fits one byte, units least significant first and the last
word's unused units zero, and in the 32-bit format otherwise, every
element a Unicode scalar value; so equal texts have equal words,
equality compares the words directly and the hash agrees with it.

Protects:
[`semantics.literal.string`](language/semantics.md#r-semantics.literal.string),
[`semantics.literal.symbol`](language/semantics.md#r-semantics.literal.symbol)

r[vm.heap.identity-hash-moves-with-object]
An object's identity hash is drawn from a counter the first time it is
asked for, never from its address or handle, is 0 only while unassigned,
and is carried unchanged in its header by every mover and, onto the
replacement, by the bulk forward; so allocation order and placement are
unobservable and the two lowerings, which allocate different objects,
answer the same hashes.

Protects:
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`image.load.hashes`](image-format.md#r-image.load.hashes)

r[vm.heap.shipped-world-draws-no-hash]
Building any part of the shipped world -- at boot, on a module's first
demand or by the loader -- runs no code that draws an identity hash, and
modules are compiled and rebuilt in one fixed order, so the hashes a
program draws are the same under a run and under a load.

Protects:
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash),
[`image.load.hashes`](image-format.md#r-image.load.hashes),
[`image.hashes`](image-format.md#r-image.hashes)

r[vm.heap.class-by-format]
Whether an object is a class object is read from its header's format
alone, never by following its class word, so the question can be asked
of an object a crafted image made; a format code no format uses reads as
a free gap.

Protects: [`image.untrusted`](image-format.md#r-image.untrusted),
[`image.verify.class-records`](image-format.md#r-image.verify.class-records)

r[vm.heap.class-word-never-nil]
An object's class word always names a class object: from the first
moment of the bootstrap a provisional class word names the builtin
`Object`, and every placeholder the decoder allocates names it until its
record is filled in place.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`image.untrusted`](image-format.md#r-image.untrusted)

r[vm.heap.class-word-is-metaclass]
After the bootstrap every class object's class word names its own
metaclass and every metaclass's names `Metaclass`; a metaclass is built
together with its class object, never later, and has no metaclass of its
own.

Protects:
[`semantics.class-side`](language/semantics.md#r-semantics.class-side)

r[vm.heap.instance-has-application-layout]
Every instance of a program class has exactly its class's application's
slot count of fields, as allocation makes it, as an install migrates it
and as the decoder holds every record to it; optimized code's unchecked
own-slot reads at fixed offsets rest on it.

Protects: [`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`image.verify.program-instances`](image-format.md#r-image.verify.program-instances),
[`image.verify.shipped-instances`](image-format.md#r-image.verify.shipped-instances)

r[vm.heap.no-recursion-over-input-depth]
No walk or teardown whose depth a program or an image chooses recurses
on the native stack: marking uses an explicit work list, the encoder an
explicit stack, an application chain tears down iteratively, and a
recursive walk of the mixin tree is bounded by a ceiling the front end's
limits imply.

Protects: [`image.untrusted`](image-format.md#r-image.untrusted),
[`syntax.nesting-limit`](language/grammar.md#r-syntax.nesting-limit)

r[vm.heap.stop-runs-no-code]
While a program stands at a debugger's stop and the stop serves a
command other than an evaluation, no Newspeak code runs, nothing is
pushed or popped, nothing collects and no handle is live across the
wait; values, fields, the stack and the object space are read through
the heap's accessors alone, nothing is allocated in the object space,
and a lazy slot not yet filled is shown as not computed, never computed
by the stop.

Protects:
[`semantics.slot.lazy`](language/semantics.md#r-semantics.slot.lazy),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron)

## Handles and the brand

r[vm.handle.space-relative]
A handle is a byte offset into the object space of the heap that minted
it and means nothing against another heap; an activation's handle is an
offset on its heap's activation stack, reused after a pop. A handle used
as a map key is keyed through its own heap, so two heaps' handles never
collide, and nothing does arithmetic on the key.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash)

r[vm.handle.activation-never-stored]
A running activation's handle, and its register base, are valid only
until its frame is popped, after which the next push at that depth
reuses the offset; everything that outlives the call -- a closure's
captured frame, a frame object's home and sender, an unwind's target, a
suspended sender, a side-table row, an image record -- holds the handle
of a frame object instead, a type of its own.

Protects:
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout)

r[vm.handle.nothing-carried-across-safepoint]
Every handle a collector can move, and every value or record containing
one, carries the brand of the entry it was minted or read in and cannot
leave it; at a safepoint every reference the run holds lies in a stack
frame's word, a side-table row, an object or a root, and the loop
carries across it only stack offsets, compiled code, a program counter
and a feedback base, read afresh from the frame after it. Only the heap
converts between a branded value and its at-rest form, no operation
rebrands, and the bare stored word is read and written only inside the
implementation.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.handle.host-holds-only-roots]
A host holds a value across a run only as a slot of the heap's root
table, which every collection, scavenge and move traces and rewrites;
outside every entry a host can build only an immediate, never hold an
object's handle, and a value read from a root is valid only within the
entry that read it.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.handle.stored-only-when-current]
Every move advances the heap's move epoch and rewrites every traced
handle into it; a value becomes a stored word only through the heap's
one store conversion, and only when its heap and epoch are current, and
a word read out is given the current ones, so a stale handle is never
laundered into a field.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write)

r[vm.handle.only-where-rewritable]
A handle is held only where the tracer can rewrite it in place -- an
object's pointer words, a stack frame's word, a continuation one
activation's side-table row owns, or the mutator's own roots -- never
behind shared ownership; a closure keeps its captured frame and copied
values in its object's words and names its body, which holds no handle,
by a code id.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.handle.never-zero]
No object starts at offset 0 of the space, so a handle is never 0 and an
all-zero word -- a missed initialization -- is never a live reference.

Protects: [`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.handle.debugger-holds-no-bare-handle]
Nothing that crosses from the VM's thread to the debugger agent's holds
a value, a handle or a root: a value is named by an id that only the
stop which handed it out resolves, ids running on across the stops of
one attachment, so an earlier stop's id names nothing rather than
another object; every object the debugger keeps beyond one heap access
-- the values a stop hands out, a suspended frame it reads, marked
objects, the last call's value, an exception's report, a restart's or
forced return's frame and value -- is a root, and a stop walks its
frames again after an evaluation.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.handle.trace-holds-no-handle]
A pending trace event or listing holds its bodies as owned references,
its selectors as symbols, a copy's key as a dispatch id named before a
full collection can reclaim the id and its receiver class as a computed
name, and the profile's table holds a site as a weak reference to its
body and an instruction index -- the body named and numbered at the
first flush after it is first counted at, so that one dying before
the delivery is delivered by that name -- and a receiver as a dispatch
id named before a full collection can reclaim the id; neither holds a
handle or keeps a program object alive, so a collection or a move
between recording and delivery changes nothing it names.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron)

r[vm.handle.mixin-registered-in-one-heap]
A mixin is registered in at most one heap, and registering a mixin
registers its whole declared tree, enclosing mixins first, so a mixin's
id always names a row of the one heap that minted it; registering takes
the tree's nested declarations into the heap, and a build with debug
assertions refuses a second heap's registration of a mixin another
already registered.

Protects:
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application),
[`runtime.install`](runtime.md#r-runtime.install)

## Activations and frames

r[vm.activation.frame-words-tagged]
Every word of every frame on the activation stack -- header and
registers alike -- but the header's first, the frame's return address, is
a valid tagged value, a number as a small integer and an absent reference
as nil, so the collector traces every other word below the stack's top,
and every row of the side tables beside it, with no stack map. The return
address is raw: every trace passes it over by its place, whatever it
holds, and neither a frame object nor an image record keeps it. Wherever
anything observes a frame whose caller is interpreted, the word is 0,
whether the frame was pushed, resumed or written by an exit.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.activation.dead-registers-nilled]
Before any trace of the activation stack reads a frame's words, every
register the frame needs no more is overwritten with a word that names no
object: one that no path on from the program counter its header stores reads
before writing it, one that holds what a callee or a popped frame left, and
one of an inlined block whose temporaries live in no stretch of the body's
inlined lifetimes there. Where the frame's callee delivers to it, the way on
starts at the next instruction, and the destination the answer overwrites is
needed no more; wherever else a frame stands it is asked before the
instruction it stands at, which it may run again. A callee's arguments are
its sender's slots, so such a word is dead only where neither needs it.

A register the frame needs no more that a block of its body names by reference
is not overwritten where the activation is marked to retain its registers: it is
the blocks'
([`vm.heap.shared-registers-traced-through-closures`](#r-vm.heap.shared-registers-traced-through-closures)).

Needed although no instruction reads them are the receiver and the header, what
the unwinder, the handler search and `retry` read of an activation with an
unwind marker, the factory's arguments until its instance is initialized, what
an overrun of the depth limit's reserve reads, and the values an eliminated
block copied while its frame waits at a poll. The analysis is answered only for
a body that passed the body check, since an answer for a malformed one would
drop live registers; past its bounds, from the moment a debugger is attached to
the end of the run in which it is detached, and while an evaluation runs, only a
leftover and an ended evaluation's temporary is dropped. Whoever reads another
frame's register without an instruction of that frame's asks first whether it
was dropped. Of a compiled frame that stands through a collection
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)) the same
registers of baseline code are overwritten, and of optimized code the arguments
neither it nor its sender needs; its other words that no map names are neither
read by the trace nor by anything after it.

Protects:
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`bytecode.register.inlined-lifetimes`](bytecode.md#r-bytecode.register.inlined-lifetimes),
[`bytecode.verify.leftovers`](bytecode.md#r-bytecode.verify.leftovers),
[`runtime.memory.variable-lifetime`](runtime.md#r-runtime.memory.variable-lifetime),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.activation.top-at-window-end]
Neither a push nor a pop writes a scratch register; a push laid on its sender's
argument slots never lowers the stack's top, a frame's caller word records the
top it was pushed at and its pop restores exactly that top without writing the
caller's registers above its slots, so the top is always some live frame's
window end and no word at or above it is traced. A frame whose caller runs
optimized code starts at the arguments its caller's frame ends with, past that
frame's slots ([`vm.machine.raw-area`](#r-vm.machine.raw-area)), above the top
it was pushed at; the words between are the caller's own, no part of either
frame's window.

Protects:
[`bytecode.register.argument-window`](bytecode.md#r-bytecode.register.argument-window),
[`bytecode.register.arguments`](bytecode.md#r-bytecode.register.arguments),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers)

r[vm.activation.only-senders-callee-on-slots]
Only an activation that takes the sending instruction's own arguments is laid on
the sender's argument slots, which optimized code has at the end of its frame
([`vm.machine.raw-area`](#r-vm.machine.raw-area)), but for three that machine
code's calls alone lay there: the initializer of the level an invocation reaches
past ones that run nothing, which takes none of the arguments and whose header
lies where the slots begin, every register from there on being dead after the
invocation
([`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers)); a
block a closure stub calls, laid just past the slots
([`vm.machine.block-frame-room`](#r-vm.machine.block-frame-room)); and, laid
there too, the method that handles a message not understood, which the
interpreter runs above the compiled sender
([`vm.machine.interpreted-callee`](#r-vm.machine.interpreted-callee)), no
register past a send's slots being live. Every other push -- a
does-not-understand handler above an interpreted sender, a reified message's
send, a forcing, an unwind block, a host's entry, a resumed frame, an
initializer a factory enters, a leaf's push -- copies its arguments above the
sender's whole window. So no live register of the sender is overwritten.

Protects:
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order),
[`bytecode.register.argument-window`](bytecode.md#r-bytecode.register.argument-window),
[`bytecode.register.arguments`](bytecode.md#r-bytecode.register.arguments)

r[vm.activation.refused-push-changes-nothing]
Every word of a new frame is computed before the frame is taken, so a
push the reservation or the depth limit refuses leaves the stack, its
top and every frame exactly as they were.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.activation.every-push-checks-depth]
Every activation the runtime pushes goes through one placement that
refuses a counted push at the depth limit; methods and every body an
instantiation or a nested-class accessor runs are counted by
construction, so no push site can skip the limit.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.activation.depth-count-exact]
The count of activations against the depth limit is one running total
kept on every push and pop; error paths pop through the one unwinder,
suspending and resuming leave it alone since a suspended activation
stays counted, a resume never checks the limit, and whether an
activation counts is recorded in its frame when it is pushed.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.activation.depth-exemption]
The depth count exempts exactly the block activations one lowering
inlines and the other activates -- a block activated for a control-flow
send the reference lowering marks, a declining mirror send's failure
block, a marked loop's `value`, a block a quick method's step answers --
and only when the block's captured frame is the sending activation's own
reified frame; the mark is built only by those steps, so both lowerings
reach the limit at the same point and crafted code cannot recurse
uncounted.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.activation.depth-reserve-held-by-frame]
The reserve of activations above the depth limit for signalling a VM
error is held by the frame object of the activation the error arose in,
never a stack offset, and only while that frame runs with the error's
signal or the kernel's does-not-understand directly above it; a later
signal at a reused offset never inherits it, and a host's run's end
releases it.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search)

r[vm.activation.stack-reservation-reserve]
The last sixteenth of the activation stack's reservation is refused to
an ordinary push and left to pushes made while the depth reserve is
held, so a refused push's signal, its handler search and a short handler
always find room.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit)

r[vm.activation.register-in-window]
Every register access an instruction makes through an activation lies
inside that activation's own window and names no header word; the stack
is bounds-checked only against its committed end, so an index past the
window would read or write another frame's word.

Protects:
[`bytecode.verify.registers`](bytecode.md#r-bytecode.verify.registers),
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout)

r[vm.activation.register-base-from-argument-count]
A frame's first register lies its argument count of positions before its
header, so the run loop's register base after a push or a return is read
from the frame's recorded argument count; every push takes exactly as
many arguments as its body declares, and a frame resumed from its object
or decoded from an image takes its body's count.

Protects:
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout),
[`image.verify.frames`](image-format.md#r-image.verify.frames)

r[vm.activation.offset-fixed]
A frame's offset on the activation stack is a position: how many words
lie between it and the stack's outermost end. The stack grows downwards
in memory -- the word at each position lies 8 bytes below the one before
it, register 0 of a frame at its highest address -- and the interpreter,
the collector and machine code turn a position into the same address.
The offset is fixed for the frame's whole life, so committing more of
the reservation moves nothing; a frame's start grows with its depth, so
positions compare as an order and a run's base has returned once the top
is back at its position.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.activation.run-balanced]
A run pops every activation it pushes, its base included, on every path
out -- a return, an error, a non-local return aimed below the base, a
termination -- and only the top frame is ever popped, so the stack is
exactly as deep after a run as before it.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.method.return`](language/semantics.md#r-semantics.method.return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return)

r[vm.activation.no-suspension-outlives-run]
Every path out of a run pops through the frames that return to suspended
senders, resuming each sender in turn, so the side table of suspensions
is empty when a run ends.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`image.write`](image-format.md#r-image.write)

r[vm.activation.reify-once]
Reifying an activation is idempotent: the first reification allocates
its frame object, marries it to the stack frame and records it in the
frame's header -- in the frame's record where the frame is compiled code's and
stands -- and every later one answers that same object, so one activation is one
frame object for its whole life.

Protects:
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.activation.marriage]
One word of a frame object says where its activation's registers are, and
with that what state it is in: a small integer of 0 or more while the
activation runs and they lie on the stack, whose low 32 bits are the
position of register 0, register *n* lying *n* words below it, and whose
bits above them are that position's distance from the physical frame's own
register 0, 0 for the frame's own body; a negative one naming a row of the
suspension table, while the activation is suspended or runs with registers
apart; and once it has returned a register array, true where the object's
own fields have the registers, or nil where none was kept. No word of the
stack frame is read to find a register. Every read or write of a register
through the frame object reaches the one place that has it; fields of its
own stay nil while the activation has not returned and are skipped by the
trace; the stack frame's word naming the object is traced and forwarded;
and only the heap, and machine code's own reading of the same word, reads or
writes the marriage.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local)

r[vm.activation.divorce-on-pop]
Popping a reified activation divorces its frame object: the object takes the
activation's last stored program counter, becomes uncontinuable, loses its
sender, and keeps, only when the frame asked to retain its registers, those the
blocks of its body name by reference, which are the blocks' from then on
([`vm.heap.shared-registers-traced-through-closures`](#r-vm.heap.shared-registers-traced-through-closures)),
every other register dropped; while a debugger keeps every variable it keeps all
below the body's named locals but an inlined block's. They are kept in the frame
object's own fields where it was made with them, and otherwise in a register
array made at the pop, which collects nothing; registers that lay apart are
written back into the frame first, and their row is freed. A divorced frame is
married to nothing afterwards.

Protects:
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.activation.outer-reach]
Every instruction that reads or writes another frame's registers by
reference declares its depth, in the instruction and in its eight-byte
form alike, and a frame keeps its registers past its return exactly when
a block it created may still reach them by reference -- a block of the
reference lowering or a fallback closure -- its reach folded one level
less through each nesting so the whole chain is marked. The closure's header
says that its body reaches so, whatever tier made it, so that a marking asks no
other closure what it names. A fallback
closure's body is no level: its frame is no step on the way out, a block's
reach passes through it whole, and making a block never marks it. The body
of an expression a debugger evaluates is one, and past it every frame a
closure was made in is. Converted code copies values or shares a vector
and keeps none.

Protects:
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local),
[`bytecode.instruction.make-closure`](bytecode.md#r-bytecode.instruction.make-closure),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.activation.frame-object-full-register-file]
Every activation is pushed with its body's whole register file, and what
holds registers off the stack -- a register array, or a frame object made
for an activation already asked to keep them, or filled from an image's
record -- has a place for every register its body numbers but the header's.
Every other frame object has ten fields, whatever its body. None of them
ever grows or shrinks, so a closure that reads its frame by reference never
reads past what the frame has; a register of an activation that kept none
reads as nil and is not written.

Protects:
[`image.verify.frames`](image-format.md#r-image.verify.frames),
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local)

r[vm.activation.suspension-copies-registers]
Suspending reifies every frame at or above the floor, writes the registers
one of them has apart back into the frame, and, from the top
down, copies every register into a register array -- a sender's only below
the header of the callee on its slots, none the frame needs no more, as the
collector's pre-pass decides it, those left to its blocks noted in the row --
writes its program counter and sender into
its frame object and
moves the rest of its header into a side-table row, which names the array; a
register array holds
a frame's registers without the header's numbers, so neither it nor an
image record holds a stale header word; resuming copies them back and
frees the row.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`image.verify.frames`](image-format.md#r-image.verify.frames)

r[vm.activation.registers-apart]
An activation may run while its registers lie apart from their positions on the
stack, in a register array a row of the suspension table names, together with
the word the frame object has when they do not. Such an activation runs as any
other: its frame object answers it as running, and no suspension counts it. All
its registers lie there, the dead word for each it needs no more and no block
names, one a block names being the blocks'
([`vm.heap.shared-registers-traced-through-closures`](#r-vm.heap.shared-registers-traced-through-closures)),
and what the stack holds at their positions is read for this activation by
nothing and followed for it by no collection; an argument's word there is still
its caller's. Every reader and writer of an activation's registers from outside
its own code -- an outer access in either tier, a walk of the stack, the
debugger -- asks the array first. A frame of optimized code that stands is set
apart whole: the registers of every scope it holds, each scope with a frame
object, and a block or a `Float64` its code made no object of made once for all
that hold it.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local)

r[vm.activation.register-array-unreachable]
A register array is named by a row of the suspension table or by the frame
object of a returned activation, and by nothing else. Its header marks it, a
walk of the object space hands it to nobody, so that no count, no list of
instances and no install meets it, what it names counts as named by the
frame object it belongs to, and it is withheld from every mirror and refused
as either side of a forward.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.activation.resume-derives-state]
A resumed activation's feedback base is decided again by the push's rule
for its kind and its recorded slot guard starts at none, so its first
own-slot access takes the full check, while its entered level is kept in
the suspension's row and restored, never derived from the receiver's
header; the side table holds no number a reclaim or a slide could
orphan.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.activation.sender-walks-reach-suspended]
Everything that walks from an activation to its sender -- the sender
answer, the handler search, the handler leaves, the unwinder, the depth
reserve's walks -- goes on into suspended frames, and every pop an
unwind makes first resumes the suspended sender of the frame it pops.

Protects:
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.exception.handler`](language/semantics.md#r-semantics.exception.handler),
[`semantics.exception.ensure`](language/semantics.md#r-semantics.exception.ensure)

r[vm.activation.program-counter-before-observation]
An activation's program counter is stored in its stack frame by every
instruction that can hand the activation to an observer before it does
so -- every send, a closure creation, a non-local return, a forcing, an
instruction that raises -- and when the loop leaves for a safepoint,
machine code's frames by the exit's walk; so a collection judges dead
registers, a divorce or suspension records, and a return resumes as of
the right instruction.

Protects:
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`image.verify.frames`](image-format.md#r-image.verify.frames)

r[vm.activation.unwind-target-is-frame]
Every unwind -- a non-local return, a handler's `return:`, `retry` and
`resume:`, a restart, a termination, the depth reserve -- is carried by
the one unwinder and names its target by the target's frame object,
asking it for its stack frame afresh before every pop, since `ensure:`
and `ifCurtailed:` blocks run meanwhile can reuse a popped target's
offset; a target found divorced is dead, never mistaken for its
successor.

Protects:
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return),
[`semantics.exception.handler`](language/semantics.md#r-semantics.exception.handler),
[`semantics.exception.ensure`](language/semantics.md#r-semantics.exception.ensure),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.activation.unwind-marker-from-code]
Whether an activation is an `on:do:`, `ensure:` or `ifCurtailed:` is a
property of its compiled code, read off each activation's code afresh by
the unwinder and the leaves, never from a cache; only kernel methods
carry a marker, it is never written to an image, and a decoded body has
none.

Protects:
[`semantics.exception.handler`](language/semantics.md#r-semantics.exception.handler),
[`semantics.exception.ensure`](language/semantics.md#r-semantics.exception.ensure),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.activation.factory-prefix-uninterruptible]
A factory body's allocation and instance-initializer instructions may be
carried out at the factory's push because nothing can run between the
push and them -- no program code, no collection; the frame is still
pushed, and an error leaves the factory unexecuted at its first
instruction, so the run loop raises it in the body's order.

Protects: [`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`semantics.instantiation.initializer-order`](language/semantics.md#r-semantics.instantiation.initializer-order),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit)

r[vm.activation.passed-levels-iterative]
Superclass levels whose initializer would run nothing are passed in a
loop, never by recursion or an activation each, so a chain of any length
an image chooses costs one activation and no native stack.

Protects: [`image.untrusted`](image-format.md#r-image.untrusted),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit)

r[vm.activation.abandoned-continuation-undone]
The unwinder hands every popped activation's continuation to the
abandoning counterpart of resumption, which undoes what the continuation
began -- above all a nested class's creation marker in its hidden cache
slot, reset only if it is still that creation's marker -- as the run
loop hands a returning one to resumption.

Protects: [`runtime.outer-send`](runtime.md#r-runtime.outer-send),
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object)

r[vm.activation.closure-home-derived]
A closure holds the reified frame of the activation that created it, and
its home is derived from that frame -- the frame itself for a method's,
initializer's or clause's, its home for a block's -- never stored apart;
a decoded frame without a home is a dead home, never asserted on. An
activation has one frame object, whatever runs it: the first closure made
over it makes the object -- in the interpreter, in a body's twin or in the
optimized copy that runs it -- and names it in the frame's reified word,
and every later one shares it.

Protects:
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return),
[`image.untrusted`](image-format.md#r-image.untrusted)

r[vm.activation.push-checks-arity]
A push refuses a method, an initializer or an applied level's own part
whose argument count is not what its send or factory passes, checked at
every level including decoded ones, because an activation addresses its
arguments and temporaries as one run of registers and a mismatch would
shift every temporary. A call machine code makes through a cell checks
no count, whether it enters the callee's machine code or has the callee
pushed straight from the cell's entry for the interpreter
([`vm.machine.interpreted-callee`](#r-vm.machine.interpreted-callee));
only a debug build checks that push. What stands in for the check is that
the call passes what its selector takes
([`bytecode.verify.send-arity`](bytecode.md#r-bytecode.verify.send-arity))
and that every entry of a method table takes that many: one from source
takes what its pattern or its slot's name says, and a heap refuses to
name a mixin with an entry of another count, a slot's accessor and a
primitive included. Only a host that builds a mixin by hand meets that:
the decoder asks the same of every row's mixin and answers an error
before a heap names any
([`image.verify.mixin-rows`](image-format.md#r-image.verify.mixin-rows)).

Protects:
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout),
[`bytecode.register.argument-window`](bytecode.md#r-bytecode.register.argument-window),
[`runtime.invoke`](runtime.md#r-runtime.invoke),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`image.untrusted`](image-format.md#r-image.untrusted)

r[vm.activation.reexecuted-instruction-wrote-nothing]
An instruction that runs again -- after a future it met was forced,
after a trap or a refused call, or after machine code handed it to the
interpreter -- wrote nothing in its first run: it forces before it
writes, and a leaf that declined or raised changed nothing but, for a
send, its own argument slots, which nothing reads after the send but the
send run again. A refused call wrote its return address over the word
past the slots as well: the refusal takes the address out, leaving nil
there, and gives back each argument the send's instruction names as a
source in that word, so that the send run again reads what it read. So
does a call a closure stub declines after it moved the address past the
arguments of a block it was about to call.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order),
[`semantics.slot.immutable`](language/semantics.md#r-semantics.slot.immutable),
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous)

r[vm.activation.header-one-size]
The header of an interpreted frame and of one of baseline code is the same
fourteen words in every build -- a debug build's generation rides in the flags
word --, and a frame of optimized code keeps those of them it uses at their
numbers
([`vm.machine.optimized-frame-is-interpreters`](#r-vm.machine.optimized-frame-is-interpreters)),
because the header's size is part of compiled code and of image records, so code
and images one build wrote run in another.

Protects:
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout),
[`image.verify.frames`](image-format.md#r-image.verify.frames),
[`image.load`](image-format.md#r-image.load)

r[vm.activation.debugger-reads-no-dead-register]
Every debugger read of a frame's register -- a variable at a stop, the
last call's value, a referrer from the stack -- reads only a register
the leftover analysis calls untainted at the frame's stored program
counter, and another frame's register only below its body's local count; a
tainted register, and one a collection before the attachment dropped, is
not available, never read, and a restart that would need a dropped one is
refused. From the attachment to the end of the run the debugger leaves in,
no variable is dropped, no optimized code compiled for the other rule is
left, and no set of registers kept for it is asked; a stress mode that
stops a run, or evaluates in it, attaches nothing.

Protects:
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`runtime.memory.variable-lifetime`](runtime.md#r-runtime.memory.variable-lifetime),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.activation.evaluation-above-every-window]
The activation of an expression the debugger evaluates is pushed above
every live frame's whole register window, whichever frame it evaluates
in, so it overwrites no register a frame below the top -- its callees'
windows, an enclosing expression's scratch -- still needs.

Protects:
[`bytecode.register.argument-window`](bytecode.md#r-bytecode.register.argument-window),
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order)

r[vm.activation.evaluation-returns-to-its-stop]
An evaluation's base activation returns through a continuation of its
own, never through the caller-resumption path, switching to the stopped
frame at the program counter it stopped at, delivering nothing and
taking the safepoint before that frame runs another instruction; an
evaluation's backward jumps are never counted against the stopped
frame's body, so its end never switches that frame into machine code
mid-body.

Protects:
[`bytecode.instruction.return`](bytecode.md#r-bytecode.instruction.return),
[`bytecode.instruction.implicit-return`](bytecode.md#r-bytecode.instruction.implicit-return),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.activation.evaluation-retains-reached-frames]
The debugger makes an expression's closure over the stopped frame as the
frame's own closure creation would: when the expression creates a block
that reaches the stopped frame or beyond, that frame and every frame
along its captured chain the block reaches are marked to keep their
registers on return, one that stands in compiled code in its record. Each
frame the expression itself reaches is set apart first where it stands in
optimized code
([`vm.activation.registers-apart`](#r-vm.activation.registers-apart)), whose
words need not hold what the expression reads by reference. An
expression that only reads or writes the frame's variables marks nothing.

Protects:
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.activation.evaluation-base-is-a-barrier]
An evaluation's base activation ends every handler search that reaches
it and every unwind from within it -- a non-local return to a home below
answers cannot-return from the base, `retry` and `pass` do not cross it,
an overrun's or an abort's termination ends there -- so no evaluation
unwinds, handles in or resumes the program's frames below; only the
debugger's own termination of the run goes past it.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`semantics.exception.handler`](language/semantics.md#r-semantics.exception.handler),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return)

r[vm.activation.evaluation-depth-bounded]
Evaluations never nest, since an evaluation goes past every breakpoint,
so the activation stack holds at most the depth limit, its reserve, one
evaluation's reserve and the reserve of an error signalled within it;
machine code within an evaluation nests at most that reserve above its
base, and whatever an evaluation overruns ends at its base, never the
run.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.activation.evaluation-checked]
A checked evaluation -- the editor's hover -- runs in the run loop's
checked instantiation, interpreted: no push, send, return, backward jump
or safepoint within it enters or resumes machine code, so that every
send it makes passes that instantiation's own copy of the send path --
a send `Message>>sendTo:` or a VM error's `signal` decides too; and
it writes no object made before it, the objects it made told apart by
the allocation marks taken as it was pushed: a store into an object,
by an instruction, a setter or a leaf, passes only for a target made
since the marks that no canonical table of the heap keeps -- a mixin the
evaluation reified first or a Symbol it made is the program's, since the
table hands the program that object at its next request -- never for
the object a lazy slot's first value or a nested class's object would
be stored into, whatever was made since -- and a store into another activation's registers only for one above the
evaluation's base, a program activation's frame object reified since
the marks not making the activation its own. A leaf runs only when its
effect class is `Pure`, `HeapRead`, `Control` or `Input`, or `HeapWrite`
writing only what it allocates or a subject made since the marks, a
mirror row judged by its leaf; an `Output`, `Reflective` or `Resource`
leaf is refused. An identity hash is read where its object has one;
drawing one is a write, passing only for an object the evaluation made
and no canonical table keeps, which draws from a counter of the
evaluations' own, so that the program draws afterwards the hashes it
draws without the evaluation. No object moves while it runs, since a
move carries objects across the marks both ways: a safepoint that would
collect or scavenge ends it refused instead and serves the collection
after its end, at the latest before the next checked evaluation takes
its marks, and runs it once more then, the refused run having changed
nothing; the stress modes that move objects leave its safepoints out. A
refused write ends the evaluation as an abort does, before anything is
written, its answer the error that names what it would change, alone,
whatever the unwind to its base meets. The program's instantiation pays nothing for it: the loop
chooses between the two only at a safepoint, where an evaluation begins
and ends, and a draw of an identity hash reads whether one runs only at
an object's first draw.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.activation.debugger-unwinds-through-the-unwinder]
A restart and a forced return name their target by its frame object and
are carried by the one unwinder, every `ensure:` and `ifCurtailed:`
block above it run and a pending unwind raised again as it was; the
unwinder tests whether an unwind is the debugger's only after the
program's own catches failed, so a program's non-local return and
`retry` arrive where they did, and an evaluation pushed inside an unwind
re-raises the unwind it interrupted unchanged.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.exception.ensure`](language/semantics.md#r-semantics.exception.ensure),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return)

r[vm.activation.rewound-push-ran-nothing]
The debugger takes back an activation's push -- the initializer a
factory pushed, met by a step's held request -- only before that
activation ran any instruction, and the instruction that pushed it
decides and pushes it again once the program goes on, so each
initializer runs exactly once.

Protects:
[`semantics.instantiation.initializer-order`](language/semantics.md#r-semantics.instantiation.initializer-order),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate)

## The compiler

r[vm.compiler.total]
Compiling a resolved module is total and deterministic: it never raises
a program error, a compiler-invariant violation aborts the compile, and
every program error is deferred into a literal that raises when, and
only if, it runs -- an unbound name, a body past a limit, an unbuilt
construct -- so loading a module evaluates nothing and a method never
run never fails.

Protects:
[`bytecode.limit.too-large`](bytecode.md#r-bytecode.limit.too-large),
[`semantics.module.root-rule`](language/semantics.md#r-semantics.module.root-rule),
[`semantics.gap.actors`](language/semantics.md#r-semantics.gap.actors),
[`semantics.gap.pattern`](language/semantics.md#r-semantics.gap.pattern)

r[vm.compiler.only-error-free-source]
A source with any error-severity diagnostic is never resolved or
compiled: the parser entry everything that compiles uses answers an
error for it, and the recovered module the editor's entry answers, which
declares nothing the source does not contain, reaches the editor only.

Protects: [`syntax.peg`](language/grammar.md#r-syntax.peg),
[`syntax.compilation-unit`](language/grammar.md#r-syntax.compilation-unit)

r[vm.compiler.register-count-checked]
Every register count and register number a lowering computes is checked
arithmetic in every build, and a body past a limit compiles to the one
body that raises the limit, nothing else it emitted kept; a call-site
number never wraps either.

Protects:
[`bytecode.limit.registers`](bytecode.md#r-bytecode.limit.registers),
[`bytecode.limit.too-large`](bytecode.md#r-bytecode.limit.too-large),
[`bytecode.call-site`](bytecode.md#r-bytecode.call-site)

r[vm.compiler.value-register]
An expression's value register still holds that value when its consumer
executes: a named local's register is live storage, so a lowering copies
it whenever something lowered after it can write that register -- only
an assignment in the same body, inlined blocks included, or, for a local
an inlinable branch assigns, a fallback closure any send may run -- and
in a by-reference body every writable register counts as writable.

Protects:
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order),
[`semantics.send.local-setter`](language/semantics.md#r-semantics.send.local-setter)

r[vm.compiler.read-only-locals]
A parameter's, an immutable local's, a copied value's and the
indirection vector's registers are written only by their initialization;
no assignment binds to them in the frame or through a closure, so they
are never protectively copied.

Protects:
[`semantics.slot.immutable`](language/semantics.md#r-semantics.slot.immutable),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.register.arguments`](bytecode.md#r-bytecode.register.arguments)

r[vm.compiler.simultaneous-temporary-writable]
A simultaneous temporary is written twice whatever its declaration says,
so it is never read-only: a sibling's block shares it through the
indirection vector rather than copying its first value.

Protects:
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous)

r[vm.compiler.capture-agrees-with-lowering]
The capture analysis and the lowering decide alike which block literals
are closures and which inlined scopes -- control-flow, arithmetic and
mirror-send recognition asked at the same places -- key a block the same
way and enter blocks in the resolver's order; a mutable local goes into
its scope's indirection vector whenever anything could write it after a
real block captured it, an inlined loop's or an inlinable branch's write
counting as after every capture, and every other captured variable is
copied and never written in the block.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.send.local-setter`](language/semantics.md#r-semantics.send.local-setter),
[`bytecode.instruction.make-closure`](bytecode.md#r-bytecode.instruction.make-closure)

r[vm.compiler.fallback-closure-by-reference]
A fallback closure of an inlined conditional reads and writes the frame
it stands in for by reference, one step out however many fallback closures
lie between: its closure names the frame that made it and, beside it, that
frame, its variables frame. Its writes count as after every capture. It
lowers its block as that frame lowers it, inline, and a block nested in it
is converted, handed the same values by whichever of the two makes it. So
each block literal is compiled to one body, which every body that makes it
shares, and a compile's work is at most its source times the depth its
blocks nest to. Only the temporaries of the inlined blocks around it in
the same frame it is handed when it is made, as a converted block would be
(`vm.compiler.inlined-temporaries-fresh`).

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.value.conditions`](language/semantics.md#r-semantics.value.conditions)

r[vm.compiler.inlined-temporaries-fresh]
A literal block a control-flow send inlines may declare temporaries; they live
in registers of every frame that lowers the block -- the frame, and the fallback
closure of each inlined conditional between it and the block -- and start afresh
at each evaluation of the block: a new indirection vector when one of them lives
in one, every other set to nil, then each initializer in declaration order. A
block made in one evaluation, the fallback closure of a conditional inside the
block among them, holds that evaluation's temporaries -- a copy, or that
evaluation's vector -- and never the next one's; a temporary written inside such
a conditional, or written after such a closure was made, lives in the vector
wherever such a closure is made (`vm.compiler.inlined-temporaries-split`). The
frame keeps nothing an ended evaluation held, as a block's activation keeps
nothing once it returned (`runtime.memory.weak`), and no instruction sets the
registers to nil for it: the body records, for each lowering of the block, the
stretch of instructions from the writes that start the evaluation afresh to the
instruction that last reads its value -- a conditional's arm and a mirror send's
failure block to the move of the value into their result, a loop's condition to
the branch that tests it, a loop's body to its back edge, each turn an
evaluation of its own -- and, on the path that signals `NonBooleanReceiver` for
a condition's value that is no Boolean, the move of that value out of the
condition's registers
([`bytecode.register.inlined-lifetimes`](bytecode.md#r-bytecode.register.inlined-lifetimes)).
Wherever a frame stands outside every stretch of a block's registers -- at the
instruction it runs next, or at the send or signal it stopped at -- they are
dead, and every reader of the frame's registers treats them so: the collector's
pre-pass drops them before it traces the frame, a suspension's copy and a
debugger's evaluation take nothing from them, so that between a loop's turns, in
its condition and in the handlers of that signal no earlier evaluation's
temporaries are kept. A frame that returns keeping its registers, since a block
reads one of its locals by reference, keeps none of an inlined block's
registers, wherever it returned: every block made inside an inlined block holds
a copy of its temporaries or the evaluation's vector, so nothing reads them by
reference once the frame returned. Optimized code may hold such a register's
last value in its frame word at an interrupt point, since its allocation leaves
the stretches out, which the pre-pass drops all the same; a frame entering
optimized code at a loop's head reads none of them back. The leftover analysis
holds every body to the stretches, a debug build's compiled ones and every
decoded one: no instruction reads such a block's register where the pre-pass may
have dropped it -- outside every stretch of the block, or past a loop's head
whose loop a stretch of it ends inside
([`bytecode.verify.inlined-lifetimes`](bytecode.md#r-bytecode.verify.inlined-lifetimes)).
The debugger names each temporary over its block's instructions only, and in a
block made inside it where that block, or a frame between it and the frame that
lowers the inlined block, was handed the temporary, or else, read in the
lowering frame's own register or vector, only for an inlined block that frame
evaluates at most once per activation -- in none of its inlined loops, and as no
loop's condition or body -- and only while that frame runs and stands in the
block and no debugger restarted it: a block made in one evaluation never shows,
evaluates in or assigns another's. Wherever a block made inside the inlined
block does not name the temporary so, the name stays the temporary's, shown as
not available and refused to an evaluation, and to an assignment where the
temporary is mutable -- an assignment passes an immutable one by, as the
program's own does -- so that no variable further out of the same name, which
the temporary shadows, stands in for it.

Protects:
[`semantics.literal.block`](language/semantics.md#r-semantics.literal.block),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous)

r[vm.compiler.inlined-temporaries-split]
An inlined block whose temporaries need the indirection vector only for
the fallback closures of the conditionals inside it -- no real block
reaches one of them -- is split, while the code its lowering emits stays
within a fixed size, and is otherwise given its vector at every
evaluation (`vm.compiler.inlined-temporaries-fresh`). The fallback
closure's body made of a split block lowers that block unsplit, its
vector made by the body's first instruction, and splits the blocks inside
it as the frame does: such a body runs only once its conditional's
receiver was no Boolean, so it has no path without a closure for a split
to save, and a frame that runs it, restarted, keeps the vector the blocks
of its first run hold. The closures made in the block are handed the
vector either way, so every maker of a literal makes the same body
(`vm.compiler.fallback-closure-by-reference`). The split code, counted
from above, is both copies, each with every block inside it -- a block
split inside it twice -- and in a second copy every inlined loop around a
conditional whose fallback path may jump there once more, as the
fragment the jump lands in, so that the code inside `d` such nested
loops counts `d + 2` times. Its first copy keeps
the temporaries in their registers and makes no vector; a conditional's
fallback path in it makes the evaluation's vector, stores every split
temporary's register into it and goes on in the second copy, at the same
conditional's fallback path, where the temporaries live in the vector
until the evaluation ends. The two copies allocate every register alike,
so the jump finds every value where the first copy left it: the second
copy's read of a split temporary loads it into the temporary's own
register, and in both copies such a read counts as a write of that
register, so that both take the same protective copies of it
(`vm.compiler.value-register`). A loop
around such a conditional in the second copy is lowered once more before
it, as the rest of the turn the jump left, so that the jump enters no
loop past its head. Each conditional's fallback path jumps at most once,
into the copy of the outermost block whose vector it makes, and lands at
the fallback path lowered in that very copy -- in the fragment of every
loop between, and so in the copies of the blocks between that the
fragment lowers, never in those the loop itself lowers -- whatever the
blocks between lower again; the copies
join where the evaluation ends, one stretch of the block's registers
covering both, so that the vector is dead wherever the frame stands
past it. A body that grows past the instruction limit with
its blocks split is compiled again with none split. A statement lowered
in both copies keeps its source position in each, so a breakpoint patches
both and a step stops in whichever runs, and the debugger names each
split temporary at its register in the first copy and at its vector slot
in the second.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.value.conditions`](language/semantics.md#r-semantics.value.conditions),
[`bytecode.limit.instructions`](bytecode.md#r-bytecode.limit.instructions)

r[vm.compiler.copied-values-order]
A block's copied values are in first-reference order, transitively
including what nested blocks need, and that order is the block's
register layout: the creating instruction's copied list and the block's
copied count agree, and an activation fills exactly that many registers
after the parameters, never past its own window.

Protects:
[`bytecode.instruction.make-closure`](bytecode.md#r-bytecode.instruction.make-closure),
[`bytecode.verify.blocks`](bytecode.md#r-bytecode.verify.blocks),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.compiler.vector-never-a-value]
An indirection vector is touched only by the vector instructions and
never handed to program code as a value; a vector variable's own
register stays nil.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.compiler.hop-count-counts-frames]
An outer-local reference's run-time depth is the number of frame scopes
among the innermost scopes the resolver counted, since an inlined block
has a scope and no frame; a real block made inside an inlined region
captures the enclosing frame.

Protects:
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.compiler.argument-slots-top-live-registers]
A send's argument slots are allocated after its receiver at the top of
the sender's live registers, scratch registers never stay live across a
statement, and every register numbered above a send's slots is dead when
the send executes, since the callee's header and window go over them. An
initializer invocation's slots are dead too once it executed. The one
value kept across a send is a setter assignment's, in its slot or a named
local below it.

Protects:
[`bytecode.register.argument-window`](bytecode.md#r-bytecode.register.argument-window),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers)

r[vm.compiler.register-effects-declared]
Every instruction's register effects -- what it reads, what it writes, where it
jumps, whether it falls through, its successors, a send's argument slots and the
message it delivers -- are declared in exhaustive matches that the leftover
analysis, both lowerings' checks and the decoder share; at entry every scratch
register is tainted, a send taints its slot end and above, but a mirror send
whose row lays nothing there, and writes none of its slots for certain, an
initializer's invocation taints its slots too, and a join is tainted where
either path is.

Protects:
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`bytecode.verify.leftovers`](bytecode.md#r-bytecode.verify.leftovers),
[`bytecode.register-effects`](bytecode.md#r-bytecode.register-effects),
[`bytecode.verify.send-arity`](bytecode.md#r-bytecode.verify.send-arity)

r[vm.compiler.reach-derived-never-read]
A body's outer reach and family size are derived from its instructions
and from whether it is a fallback closure's body, which is written, by
the compiler, the image decoder and the embedded code's decoder alike
through one constructor, never read from an image or the artifact; the
embedded code's encoder destructures every type and matches every
instruction without a wildcard.

Protects:
[`bytecode.instruction.make-closure`](bytecode.md#r-bytecode.instruction.make-closure),
[`bytecode.compact.round-trip`](bytecode.md#r-bytecode.compact.round-trip),
[`bytecode.wire.call-sites`](bytecode.md#r-bytecode.wire.call-sites),
[`image.untrusted`](image-format.md#r-image.untrusted)

r[vm.compiler.mirror-literal-block-last]
Shipped code passes a literal block to a mirror send only as its final
failure argument, and a block a leaf itself activates as a parameter,
because the optimized lowering exempts the failure block's activation
from the depth count and the reference lowering, which sends, does not;
a cascade to the mirror is no mirror send.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.compiler.factory-body-synthesized]
A factory's body is synthesized from its arity alone by one function,
attached to every factory entry whoever builds it -- the compiler, the
image decoder, the embedded code's decoder -- and never carried by an
image; each level's initializer is a body on its mixin outside every
method table, reached only by the initializing instructions.

Protects: [`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`semantics.instantiation.factory`](language/semantics.md#r-semantics.instantiation.factory),
[`image.verify.initializers`](image-format.md#r-image.verify.initializers)

r[vm.compiler.mixin-relative-slot-index]
Compiled code lives on its mixin and is shared by every application of
it, so an own-slot or lazy-slot instruction's index is relative to the
mixin's own slots and is resolved at run time against the slot base of
the application the activation was entered at, never the class object's
current one; no shared body holds an absolute field index.

Protects: [`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`bytecode.instruction.initialize-slot`](bytecode.md#r-bytecode.instruction.initialize-slot),
[`bytecode.instruction.return-slot-if-filled`](bytecode.md#r-bytecode.instruction.return-slot-if-filled),
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application)

r[vm.compiler.code-holds-no-handle]
A body's instructions and side tables hold no handle: a constant is an
immediate word and every other literal's object is made by the heap that
runs the body -- kept in the body's row of that heap's literal table, or
made afresh -- so compiled code is independent of every heap and needs
no tracing. What a body caches of a heap, its code id and its first
literal row, is keyed by that heap's identity and never written into an
image.

Protects: [`image.load.caches`](image-format.md#r-image.load.caches),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.compiler.code-id-cache-current]
A body's one-entry cache of its code id answers only an id the same heap
answered under its current code-table epoch; every heap's epoch is
unique in the process and renewed whenever a full collection frees a
code row, and a copy of a body starts with an empty cache, so an id from
another heap or a freed one is never answered.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.invoke`](runtime.md#r-runtime.invoke)

r[vm.compiler.symbol-numbers-permanent]
Every symbol number the implementation holds -- in compiled code, a
cache key, a return site, a frame header, an image record, a leaf's or
stub's selector -- is permanent and never recycled; a program-made
symbol has no number until its text is interned, and nothing that stores
a number holds one.

Protects:
[`semantics.literal.symbol`](language/semantics.md#r-semantics.literal.symbol),
[`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup)

r[vm.compiler.embedded-code-current]
The embedded compiled code of the shipped modules is decoded only when
its header carries the magic, the format version and the fingerprint of
the sources the binary was built with; a stale or missing artifact makes
the boot compile the source instead, and code compiled without primitive
methods is never embedded.

Protects:
[`image.header.fingerprint`](image-format.md#r-image.header.fingerprint),
[`image.load.shipped-world`](image-format.md#r-image.load.shipped-world),
[`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror)

r[vm.compiler.boot-path-invisible]
A boot that decodes the embedded code and one that compiles the shipped
source leave a program the same world and the same run, whatever ran on
the thread before: the same heap, identity-hash and class-stamp counters
and tables, every stress mode's schedule started afresh at the boot's end
and paced by nothing a thread's interning order decides, and its code
listed and named in the same order. The one exception is the global cache's
group placement, a hash of the guard, the selector's number and the rule, and
with it its evictions and the miss leaf's count: a megamorphic program may miss
at other sends after another history, never with another result, since a miss
looks up what a hit would have answered, and a placement by a
history-independent hash would add a load to the megamorphic stub's hot path.

Protects:
[`image.load.shipped-world`](image-format.md#r-image.load.shipped-world),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash)

r[vm.compiler.edit-recompiles-from-current-text]
An edit that adds or removes a method or slot compiles the edited
declaration and everything nested in it again from the module's current
text, parsed and resolved whole by the program resolver, never reusing a
body compiled against the old member sets, because implicit-receiver
bindings take their depth from the member names of every class on the
lexical chain; a member text must be exactly one member of its kind
before it is spliced.

Protects:
[`runtime.implicit-receiver`](runtime.md#r-runtime.implicit-receiver),
[`semantics.send.implicit-receiver`](language/semantics.md#r-semantics.send.implicit-receiver),
[`runtime.install`](runtime.md#r-runtime.install)

r[vm.compiler.patched-slot-runs-original-once]
The run loop's arm for a slot a breakpoint patched runs no Newspeak
code, collects nothing and decides only; going on, it executes the
slot's original instruction through that instruction's ordinary arm once
per reach, a stop or a condition leaving for the safepoint rather than
running in the arm, and an instruction run again after a future resolves
goes past its patch as an unpatched one would; instruction indices never
move, so no statement table, leftover analysis or stored program counter
changes.

Protects:
[`bytecode.compact.breakpoint`](bytecode.md#r-bytecode.compact.breakpoint),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order),
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous)

r[vm.compiler.patch-kept-with-its-body]
A patch is held with the body itself, keyed by the body and the index,
never by a reclaimable code id; a full collection treats every patched
body's code id as named, and restoring a slot writes the original back
only into the body it was taken from.

Protects:
[`bytecode.compact.breakpoint`](bytecode.md#r-bytecode.compact.breakpoint),
[`bytecode.compact.round-trip`](bytecode.md#r-bytecode.compact.round-trip)

r[vm.compiler.slot-readers-see-original]
Every reader of a body's slots but the run loop's fetch reads the slot a
patch replaced; a reader that matches a body's slots without the decoded
view runs only before a body can be patched or at an index machine code
reaches by a call, which a patched index never is.

Protects:
[`bytecode.compact.breakpoint`](bytecode.md#r-bytecode.compact.breakpoint)

r[vm.compiler.debug-tables-describe-their-body]
A body's debugger tables -- statement starts, sends, variable places --
are used only when the body compiled again from its module's current
text compiles alike to it, a patched slot compared by its original; a
block family gets tables only when its root does, the cache is keyed by
a body kept allocated so no other body takes its address, and every
install clears the cache.

Protects:
[`bytecode.register.layout`](bytecode.md#r-bytecode.register.layout),
[`bytecode.register.arguments`](bytecode.md#r-bytecode.register.arguments),
[`bytecode.body.statement-map`](bytecode.md#r-bytecode.body.statement-map)

r[vm.compiler.compiling-again-changes-nothing]
Compiling a declaration's level again for the debugger registers nothing
-- no mixin, code id, module or class -- runs nothing and installs
nothing, its result only compared; a program's text is resolved by the
ordinary resolver, never the kernel's, a lowering given a debugger
collector emits exactly the code it emits without one, and a text that
does not parse, resolve or hold the declaration answers no tables and
never aborts.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`image.untrusted`](image-format.md#r-image.untrusted),
[`bytecode.body.statement-map`](bytecode.md#r-bytecode.body.statement-map)

r[vm.compiler.debugger-assignment-never-splits-copy]
An assignment the debugger makes to a frame's variable is refused
wherever a closure creation that copies the variable may have run before
the frame's stored program counter, a loop's back edge included, always
in a frame holding such a copy, for a vector variable before its vector
is made, and for a variable that lives nowhere; so no assignment writes
one copy and leaves others stale.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

## Dispatch and the caches

r[vm.dispatch.cache-records-lookup]
A cache entry records exactly the resolution the lookup answered for its
key, with every handle taken out, and a hit runs the one action a miss
runs on that resolution rebuilt from the entry; nothing about a send's
target is decided at a hit that the lookup did not decide, a resolution
that answers nothing is never recorded, and neither is a key whose guard
is none. An initializer invocation's cell likewise records the step its
decision answered, keyed by the application of the class object the
decision starts at, never a decision that raised. A record holds the
class objects its decision read and nothing above them: the chain from
the start up to the level it enters, the first that runs code -- a
passed level's own `<:` levels, the classes they named and the factory
of the class above them all lying below it -- and, where the entered
level's own facts would let it pass, the levels its own `<:` clauses
added up to the first that runs code, and, where the level it enters
runs a full initializer that opens with `<:` clause checks, every level
those checks read; the whole chain for a decision that passes to the
top, and the start alone for an applied level's own part. It is taken
by one compare only where every class
object it holds belongs to an application all of whose class objects
read alike, and otherwise only where every one of them that does not
reads again as recorded, however many there are. A site holds a record
for each application its starts had, at most as many as a send's
polymorphic block holds, each taken only for its own application, and
past that records nothing until its entry is vacated, every invocation
decided.

Protects: [`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.send`](runtime.md#r-runtime.send),
[`runtime.implicit-receiver`](runtime.md#r-runtime.implicit-receiver),
[`runtime.outer-send`](runtime.md#r-runtime.outer-send),
[`runtime.does-not-understand`](runtime.md#r-runtime.does-not-understand),
[`semantics.send.super`](language/semantics.md#r-semantics.send.super)

r[vm.dispatch.clause-checks-skipped-only-when-verified]
A full initializer's opening run of `<:` clause checks is skipped only
by its machine code entered at its prologue with the clauses-verified
bit, which an initializer cell hands over only from a record whose
decision found every check of the run passing and which holds every
class object those checks read, read again at the hit, and which the
initializer leaf hands over only where it found every check passing,
decided afresh at each of its invocations, a record's hit included. Every other entry -- a push, a
resumption, the interpreter, the reference lowering -- runs the checks;
a decision that found one failing hands over no bit, so that the check
raises its error from the initializer's frame while the instantiation
runs, as it does without a record; and a breakpoint or a step patched
into the run leaves the body's machine code no skip.

Protects: [`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`semantics.mixin.clause-order`](language/semantics.md#r-semantics.mixin.clause-order)

r[vm.dispatch.key-covers-every-dependency]
Everything a send's target depends on is covered by its entry's key --
guard, selector, rule and, for a lexical send, the application of the
class the send is written in -- and its site; every read the lookup
makes that the key does not cover is made afresh on every send, hit or
miss, by the interpreter and machine code alike: the class object's
format, builtin field and value refusal at an instantiation, a
primitive's payload check, and a method's fast path read off the method.
An initializer cell's record covers what its key does not -- the applied
clause, named class, superclass and primary factory of each class object
its decision read -- by the regularity of their applications and by
reading again, at every hit, every one of them whose application does
not hold its class objects alike.

Protects: [`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.access.private`](language/semantics.md#r-semantics.access.private),
[`semantics.instantiation.factory`](language/semantics.md#r-semantics.instantiation.factory),
[`semantics.value.conditions`](language/semantics.md#r-semantics.value.conditions)

r[vm.dispatch.guard-names-dependency]
A site's guard is the dispatch id of the application its target depends
on -- the receiver's application for a public, protected or non-private
lexical site (a class object's metaclass's), N's for a private lexical
site, S's for a super site -- per mixin application, never per class
object, and a hit at a private or super site uses a nested-class or slot
index only for a receiver it compared against the guard's application.

Protects:
[`semantics.access.private`](language/semantics.md#r-semantics.access.private),
[`semantics.send.super`](language/semantics.md#r-semantics.send.super),
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.outer-send`](runtime.md#r-runtime.outer-send)

r[vm.dispatch.privacy-decided-once-per-site]
Whether the private rule applies at a lexical site is fixed by its first
resolution and kept by every transition; a resolution whose privacy is
not the site's is never recorded there, and a non-private lexical entry
of the global cache is keyed by N's application as well as the
receiver's id, so it is reused only at a site with the same N.

Protects:
[`semantics.access.private`](language/semantics.md#r-semantics.access.private),
[`runtime.outer-send`](runtime.md#r-runtime.outer-send)

r[vm.dispatch.caches-hold-no-handle]
No cache entry, polymorphic block, global cache row, cell or family map
holds a handle: an entry holds a dispatch id and a target, the defining
class a hit needs is recomputed from the chain's start and the recorded
level, and the caches live in their own heap's table reached through an
activation's feedback base, never in shared code; no cache state,
feedback base or dispatch id is ever written into an image.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`image.load.caches`](image-format.md#r-image.load.caches),
[`image.write.not-written`](image-format.md#r-image.write.not-written)

r[vm.dispatch.header-guard-stamped]
Every object's header holds the dispatch id of its class's application
(a class object's, its metaclass's), stamped at allocation; wherever a
class's application changes, every live instance and the class object
are restamped, by a walk of the space or, for the instances an install
keeps, one pass, before the old id can become reclaimable, a forwarded
object keeping its new object's id; the decoder stamps every decoded
object in one pass before anything dispatches on it, and an id never
comes from an image's bytes.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`image.load.applications`](image-format.md#r-image.load.applications)

r[vm.dispatch.reserved-guards]
Three guard values are never minted for an application: none, which a
value whose class has no application answers and which is never cached;
vacant, which guards an empty site state and which no value answers; and
forwarded, stamped only on a bulk forward's forwarders. A header left
zero matches no entry, and a cell that guards nothing holds a guard word
no compared word can equal.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.dispatch.invalidation-after-change]
Whatever changes a class object's application or chain, a method table
or a layout invalidates, before any code runs again, every cache entry,
cell and verified slot-level pair whose lookup it may change. An
install, even one that migrates nothing, vacates exactly those naming
an application it re-applies -- as an entry's guard, a lexical rule's
enclosing application, a slot target's level or the guard it recorded,
or the verified pair -- and the nested-class accessor entries naming a
declaration version it replaces, and keeps every other entry; the bulk
forward's leaf, a breakpoint's switch of a method's fast path and the
stress mode `CLEAR_CACHES` vacate every site and the global cache. Every install
and every application that stops being one whose class objects all read
alike vacates every initializer cell. Invalidation
keeps every family's range, since running activations keep their
bases, and every cache carries the mixin application, never a class
object or a method body, as its dependency key.

Protects: [`runtime.install`](runtime.md#r-runtime.install),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`semantics.reflection.atomic-install`](language/semantics.md#r-semantics.reflection.atomic-install),
[`runtime.send`](runtime.md#r-runtime.send),
[`runtime.slot.guard`](runtime.md#r-runtime.slot.guard)

r[vm.dispatch.freed-ids-scrubbed]
A full collection that frees a guard id, an application index or a code
id vacates exactly the cache entries, cells, application-cache entries,
machine entry rows and verified pairs that name it before it can be
minted again, so no entry filled for one application or body is met by
another that took its id.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object)

r[vm.dispatch.application-cache-key]
The application cache is keyed by the mixin's id and the superclass
application's full-width index, never by a class object, an address or
the 22-bit guard, so every class object of one declaration over one
superclass application, and every metaclass of one class side, shares
one application; every identity comparison of applications uses the
full-width index, so an application without a guard stays distinct and
runs uncached.

Protects:
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application),
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object),
[`runtime.apply-mixin`](runtime.md#r-runtime.apply-mixin),
[`semantics.value.identity`](language/semantics.md#r-semantics.value.identity)

r[vm.dispatch.mixin-id-one-per-mixin]
Every version of a mixin answers the one id it was first registered
under: an edit installs a fresh immutable mixin as the id's current
version, never mutating one, the application cache applies the id's
current version on a miss, applications and class objects already built
keep the version they were built from until the install re-applies them,
and a replacement that already has an id, replaces a shipped version or
swaps an instance side with a class side is refused.

Protects:
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application),
[`runtime.install`](runtime.md#r-runtime.install),
[`runtime.apply-mixin`](runtime.md#r-runtime.apply-mixin)

r[vm.dispatch.family-range-own]
A code family's range of the site table belongs to it alone for as long
as its root body, a live closure or an activation names its base; a
range is freed only when no marked closure and no activation names the
base, its sites and polymorphic blocks vacated when it is, a decoded
closure's range following the same rule, and two sends of one family
never share an entry.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`bytecode.call-site`](bytecode.md#r-bytecode.call-site)

r[vm.dispatch.site-within-family]
A send runs uncached when its number is at or past its running body's
family size or its activation's base is unassigned, and every read of
the site table is a checked one, so no site addresses an entry outside
its family's range; the reference lowering's sends are all uncached.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`image.untrusted`](image-format.md#r-image.untrusted),
[`bytecode.call-site`](bytecode.md#r-bytecode.call-site)

r[vm.dispatch.slide-rewrites-every-base]
When a full collection slides the families' ranges down, every holder of
a base -- the family map, decoded closures' ranges, every method target
in a site, a polymorphic block or the global cache, every closure's
feedback-base field, every frame header on the activation stack, a
suspended frame's row, and the running frame's base carried across the
safepoint -- is rewritten within that same collection.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup)

r[vm.dispatch.class-chain-is-application-chain]
A class object's superclass is a class object of its application's
superclass application, and a class object whose application has no
superclass has none, wherever a class object is made or its superclass
or application changes -- by an instantiation of a declaration, a `<:`
clause's level, a metaclass, the bootstrap, an install's re-application
and re-parenting and a load -- once the change is whole; so that the
chain of a class object's superclasses and the chain of its
application's superclass applications name the same applications in the
same order, and each application's display -- its depth, its ancestors
at the first thirty-two depths, no more than its own chain has, and a
jump pointer to an ancestor, at most a constant number of words, so that
what a load derives stays linear in the image -- answers whether a receiver has a level as a walk of the
receiver's class objects would. A display names only applications its
own application keeps alive, so that no entry names an index freed and
given to another application.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write)

r[vm.dispatch.slot-guard-checked]
Every slot access whose index was decided without looking at the
receiver -- the own-slot instructions, a private or super slot accessor,
a super send's slot handler, the store into an enclosing object's hidden
class slot, a nested class's hidden slot read by a private or `super`
chain's stub -- first checks a guard recorded only for a receiver verified
to have the level, against the level the activation was entered at by
full-width index or that level's recorded successor, then the verified
pair, then the receiver's application's display at the level's depth;
the slot base comes from that
same entered level, and a failed check raises an ordinary error rather
than writing another layout. The nested-class stub's check is the one
compare of the receiver's guard with the guard its entry recorded, and a
receiver that fails it is decided by the lookup the interpreter's send
makes, which reads the receiver's own hidden slot, never by an error.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.dispatch.entered-level-successor]
An activation entered before an install keeps the code it ran and
finishes with it, and its own-slot checks accept the entered level's
successor only when the successor's level keeps the slot base and its
own slots by name and in order, recorded by following successors to the
newest; when the slots changed the slot-guard error is raised.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.install`](runtime.md#r-runtime.install)

r[vm.dispatch.nested-cache-slot-relooked]
After a nested class's superclass clause ran, which may have forwarded
the enclosing object, the hidden cache slot is looked up again in the
enclosing object's current layout before the class is stored, and the
in-progress marker is reset only while that slot is still the current
layout's and holds its own creation's serial.

Protects:
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.dispatch.hidden-slot-by-declaration]
A nested declaration's hidden class slot is keyed by the declaration's
mixin, never by its name, and is part of the absolute layout of every
application over the declaring level, at the same index in each.

Protects:
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object)

r[vm.dispatch.lexical-origin-from-code]
Whether a body is declaration code -- a body-less declaration's full
initializer and every block created in it -- is derived where the
mixin's bodies are attached, by the compiler and both decoders, never
read from the wire; where a frame's lexical walk starts is read off that
code, never off the class object per send: declaration code starts at
the declaration's enclosing object and declaring class and runs its
lexical sends uncached, every other code at its activation's current
class, and the walk goes on through each class object's declaring class,
never the receiver's dynamic class.

Protects:
[`semantics.outer.lexical`](language/semantics.md#r-semantics.outer.lexical),
[`semantics.send.implicit-receiver`](language/semantics.md#r-semantics.send.implicit-receiver),
[`runtime.outer`](runtime.md#r-runtime.outer),
[`runtime.outer-send`](runtime.md#r-runtime.outer-send),
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application)

r[vm.dispatch.level-facts-agree]
The facts an application copies from its mixin for passing levels
without code, and every other per-application fact, agree with its
mixin, and are computed again for every application an install rebuilds.

Protects:
[`semantics.instantiation.initializer-order`](language/semantics.md#r-semantics.instantiation.initializer-order),
[`semantics.mixin.clause-order`](language/semantics.md#r-semantics.mixin.clause-order)

r[vm.dispatch.declining-leaf-changes-nothing]
A leaf that declines or raises has written nothing -- no register, slot,
element or output -- because it checks every operand before its first
write, so running it again, falling to its failure path or re-running
the instruction that sent it is running it once; a primitive method's
fast path relies on it, since a declining leaf runs again in the
activated body before its failure block.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`runtime.send`](runtime.md#r-runtime.send),
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous)

r[vm.dispatch.future-seen-through]
Once any future exists, every leaf that would answer no, or keep or
render an operand, declines for a future operand, and every failure path
replaces a resolved future operand with its value and runs again, or
forces an unresolved one and runs again, so no program tells a future
from its value; the reflection leaves alone see the future itself.

Protects:
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous),
[`semantics.value.identity`](language/semantics.md#r-semantics.value.identity)

r[vm.dispatch.method-never-changed-in-place]
A method object is never changed in place, so the stub chosen from a
cache entry's target when it is filled is the one a fresh read would
choose; the one exception, a method's fast path the debugger switches
off while a breakpoint stands, invalidates every cache and optimized
copy when it switches.

Protects: [`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.install`](runtime.md#r-runtime.install),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.dispatch.unguarded-sends-receiver-independent]
A lexical, self, outer or private send in machine code skips the
receiver guard only where its resolution does not depend on the
receiver's class.

Protects: [`runtime.lookup`](runtime.md#r-runtime.lookup),
[`semantics.send.implicit-receiver`](language/semantics.md#r-semantics.send.implicit-receiver),
[`semantics.access.private`](language/semantics.md#r-semantics.access.private)

r[vm.dispatch.exception-reports-change-nothing]
The two rows the handler search reports through decide nothing the
search decides: without a debugger the unhandled row answers what its
failure would and the caught row answers the handler and records
nothing, with one the caught row answers the same handler; neither runs
Newspeak code nor collects, and the caught row, which reads another
activation, is no leaf: machine code calls it with its frames standing
([`vm.machine.leaf-contract`](#r-vm.machine.leaf-contract)), and with a
debugger attached leaves it to the interpreter, whose next safepoint stops.

Protects:
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`semantics.exception.handler`](language/semantics.md#r-semantics.exception.handler),
[`semantics.exception.unhandled`](language/semantics.md#r-semantics.exception.unhandled)

## Machine code

r[vm.machine.observers-after-exit]
Every observer of an activation but a collection and a move of the objects,
which read the frames that stand through them
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)) -- a suspension,
the unwinder, the leaves that read activations, a deoptimization, an interpreted
callee, a debugger's stop, an image writer -- runs only after machine code has
exited to the run loop, or, a leaf that reads activations, while the code that
called it waits at that call and every frame of the stretch stands
([`vm.machine.leaf-contract`](#r-vm.machine.leaf-contract)). From that exit on
the topmost physical frame reads as interpreted frames word for word, but where
it called a callee without machine code, and so stands with the others
([`vm.machine.interpreted-callee`](#r-vm.machine.interpreted-callee)), one for
each scope it stands for, its program counter written by the exit; the frames
that called it stand below the interpreter
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)), and an observer
reads one of them where it stands, its scopes and their registers from where the
description of its code says. No word of a frame of optimized code is changed
for it, and of one of baseline code only its header is completed. Where a
scope's receiver, the block it runs or a register is no object yet -- a
`Float64` held raw or a block that was not made -- an observer that needs one
has the frame set apart
([`vm.activation.registers-apart`](#r-vm.activation.registers-apart)), as one
that stores an object in it does. What was read holds only until the next
collection, move of the objects, compaction or change of a word a frame returns
by, before each of which it is forgotten. An observer that needs a frame in the
interpreter's layout has it written so, stopped at its call: a switch into
optimized code, which takes in a frame of baseline code with those above it, and
a suspension, which writes each once those above it are suspended. A frame of
optimized code is written so only with nothing above it. A debugger's stop, a
step, a breakpoint's decision, an evaluation, an install and a bulk forward
leave them standing. An exit makes each block its frame's code never made and
that is live there, at a poll as anywhere else, before anything reads or
rebuilds the stack, and an image carries no machine state.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`image.load.caches`](image-format.md#r-image.load.caches)

r[vm.machine.written-frame-goes-on-interpreted]
A frame the debugger may write -- one an expression is evaluated in, a variable
set in, restarted or forced to return, or the caller a forced return resumes --
has its compiled mark cleared and goes on interpreted, one that stands in
compiled code from its callee's return on; it enters a copy again only by the
switch at a loop's head, which checks every word the copy takes for a constant,
a kind or another word's against the frame first
([`vm.machine.switch-into-optimized-code`](#r-vm.machine.switch-into-optimized-code)).

Protects:
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.machine.baseline-frame-current]
Baseline machine code keeps no value in a machine register across
instructions: every template loads the frame registers it reads and
stores the one it writes, never keeping a frame register only in a
machine register past the point the frame word would hold it, so a
baseline frame holds every value an observer can need at every
instruction and an exit flushes nothing.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.optimized-frame-is-interpreters]
A frame of optimized code holds what its code uses and nothing for a reader: its
arguments, its return address and its receiver; the values' slots
([`vm.machine.raw-area`](#r-vm.machine.raw-area)); and those words the code, a
leaf or a block's code finds by the interpreter's number, where the interpreter
has them and in the copies alone whose code uses them -- the current class, a
block's closure, the frame object, the flags, the program counter, the guard and
the entered level, and each register blocks share. At every interrupt point the
frame can be made the interpreter's, each inlined scope where the interpreter
would push its activation -- by the exit, or for a frame an exit left standing
by whoever has it written -- and nothing but a collection, a move of the
objects, a compaction, the divorce of a frame that ends and a reader that asks
the description looks into it before. The code itself writes none of them for
that: the point's description names, for every register the frame still needs,
the place that holds its value -- the slot the value has, the word its caller
left an argument in, a constant, the register's own word where blocks share it
(`vm.machine.registers-held-between-frame-nodes`), an eliminated block, or,
where nothing ran since that may change a machine register, at a poll, a trap
and a frame node whose instruction runs again, the machine or float register
that holds it -- from which an exit writes the frame word. Where the body has
made a block that names registers by reference, the description lists beside
them each such register the frame needs no more, whose word may be a block's
([`vm.heap.shared-registers-traced-through-closures`](#r-vm.heap.shared-registers-traced-through-closures)).
An eliminated block that is live has its home need what it names as well as what
it copied. A register the description does not name is one the frame needs no
more, in which the code may have stored nothing: whatever writes a frame at a
point it describes drops every such register of the frame and its inlined
scopes, but the arguments the body's own sender stored, so that no reader of a
frame meets a word that is no value of it. At the code's entry the description
names no register past the header, and an exit there fills them as a push does.
Where the frame waits for a callee, the description names none from the callee's
header on, not even while a debugger keeps every variable: in the interpreter's
frame they are the callee's. It names an argument the frame reads again once the
callee has returned, whose value is the word the callee has as that argument. A
frame that is written is marked to retain its registers exactly where a block
that names them exists or is made as the frame is written: the point says so, in
the code past such a block's making, or by the block it describes. A block the
code eliminated and needs no more marks nothing. The flags word of a frame whose
own body may give it an object says it too, for the divorce. Whatever writes the
header of a frame, or takes its registers as it ends, keeps the mark. Where the
frame has no word of its own body's current class, which no instruction of its
code reads then, that class is the receiver of a factory's frame, the class of
the frame a block's closure captured, and else so many superclasses above its
receiver's as the copy was compiled for; an install and a bulk forward have it
kept in the frame's record before they change what it is found from.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers)

r[vm.machine.registers-held-between-frame-nodes]
In optimized code a value is held in a machine register only between two frame
nodes, since a frame node may run code that keeps no machine register, moves
every object or reifies the frame. A value read after one lies across it in the
one slot it has for its life (`vm.machine.raw-area`), stored there once, before
the first frame node it lives past; in the word its caller left it in, for an
argument, the receiver and the class of the body's own scope, which nothing
writes while the frame lives; or nowhere, a constant, which is made again. Which
of the interpreter's registers are bound to it changes none of that: it says
only what a description names, so that a value lives as long as the code reads
it or a description names it. Every tagged word the code goes on with after the
node is named to the collection, which rewrites it. The one exception is a
register blocks share
([`vm.machine.shared-variable-in-its-slot`](#r-vm.machine.shared-variable-in-its-slot)):
every register of the body's own scope that any block of the body names -- while
every variable is kept (`runtime.memory.variable-lifetime`), every variable,
since a block a debugger's evaluation makes names those of a body that makes
none too --, in the code past the making of one that names registers or that a
frame a block shares its registers with comes in at, and in all the code of a
body that is not split and may make a block or take in such a frame. A frame
node may run such a block, so the register lives in its own frame word: it is
stored there where that code begins, every assignment stores it there at once, a
`Float` for a `Float64`, a description names the word, and past a frame node or
a merge the register is read from it again. Where the register holds a block
that was eliminated, the word says nothing: the register is that block to the
code and to the descriptions, until an instruction writes it or nothing needs it
any more.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.machine.call-writes-receiver-and-class]
A compiled call writes its callee's receiver and current class into the
callee's header, the current class computed as the interpreter's
materialization computes it, from the chain's start and the entry's
level; every other header word may be derived later from return
addresses, but the current class cannot, since a mixin may be applied
twice in one chain.

Protects:
[`semantics.outer.lexical`](language/semantics.md#r-semantics.outer.lexical),
[`semantics.send.super`](language/semantics.md#r-semantics.send.super),
[`runtime.outer-send`](runtime.md#r-runtime.outer-send),
[`runtime.slot.guard`](runtime.md#r-runtime.slot.guard)

r[vm.machine.inlined-scope-current-class]
An inlined scope's receiver and current class are values of the graph, handed to
the frame nodes of the scope that need them, and the code writes neither into
the scope's header. An exit's walk computes the class before it writes the
header, whose write records that class's guard and entered level; a scope whose
code addresses its own slots, which only an image holds, has two words among the
slots, its entered level written and its own-slot guard reset at its entry, as a
push records none; and one that notes what it made has a word for its flags
there. Scopes that never stand at once share such words.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`semantics.outer.lexical`](language/semantics.md#r-semantics.outer.lexical),
[`semantics.send.super`](language/semantics.md#r-semantics.send.super)

r[vm.machine.inlined-callee-ends-sender-bindings]
Where an inlined callee is laid over its sender's registers in the interpreter's
numbering, by which a description names them, the sender's bindings of those
registers end there, so that no description names a value of the sender's for
the callee's frame nor for the sender's after its return. The frame register
stands at the frame's own register 0 throughout: a scope's registers are
numbered from where the interpreter would lay the scope.

Protects:
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`bytecode.register.arguments`](bytecode.md#r-bytecode.register.arguments)

r[vm.machine.exit-writes-every-scope]
A frame of optimized code is rebuilt from the description of the address it
stopped at, or that its callee returns to, kept by offset within the body so a
compaction moves it with the code: the topmost by the exit that leaves it, with
every scope it inlined, and each one below it where its callee's return or an
observer needs it so, always the topmost of those that stand
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)). What lies above
it keeps its words, since a frame that waits for its callee is written nowhere
past the slots of its call. Every place the description names -- a frame word, a
raw slot, or in the innermost frame a machine register, which the exit stub
saves every one of before anything else runs -- is read before any word of the
frame is written, since the interpreter's words and the slots lie over one
another; a register, an object and a class the frame's record holds
([`vm.machine.leaving-frames`](#r-vm.machine.leaving-frames)) stand in their
place. Then the header of the body's own scope and every inlined scope's is
written in place, outermost first -- its code, program counter, caller and top,
flags, feedback base, continuation, guard and entered level, register count and
an empty reified word -- and every register the description names, and the depth
count then holds every scope. A scope's current class is computed from its
receiver, or from a scope further out: a receiver that is a value held raw is a
`Float`. The frames written may reach further than the frame did, and the stack
has the room: the prologue, and every other way into the code, checked for the
larger of the two with every inlined scope counted that can stand at once, a
full collection that gives the stack's pages back keeps those that far past
every frame that waits, and nothing lies above the frame by then. Nothing on the
way collects or runs Newspeak code, since the values read are in no root.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.handler-search`](runtime.md#r-runtime.handler-search)

r[vm.machine.eliminated-block-made-once]
An optimized body may eliminate a block whose only escape is a trap or an exit:
the block is held, on every way, by registers that hold nothing else, is read by
no frame node, return, operand or type-case, and is made by whatever writes the
frame as the interpreter's while it is live, or sets it apart, the exit that
finds it or an observer that asks for it in a frame below -- one closure per
block, the frame's from then on, its home reified and married in place, every
register that holds it in every scope given the same object. A value the block
captured is what the variable held where the block was made, in the block's own
code and in the closure, whatever is written into the register it was copied
from while the block lives. A closure creation of an inlined scope exits, and
one of the body's own scope, made while an eliminated block is live, neither
copies it nor names a register that holds it, wherever in the body the two
stand: a loop may lead from the creation back to where the register holds the
block. A send through which the block may be eliminated, one whose every way
inlines its callee, is a send the graph lays out inline: a site the graph sends
-- a lexical send past depth 0, whose receiver it does not test, among them --
has no inlined scope in the plan, and neither has a send that only ways past a
trap of its own body lead to, or past a callee inlined that traps on its every
way, whatever its cache recorded. A compile that lays code out more than once by
what a scope has made (`vm.machine.shared-variable-in-its-slot`) eliminates the
same block in every copy of its making.

Protects:
[`semantics.literal.block`](language/semantics.md#r-semantics.literal.block),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash)

r[vm.machine.exited-frame-returns-through-loop]
A compiled frame an exit made the interpreter's returns only through the run
loop, the exit having written 0 over its return address, that of a frame a
return into the return stub threw out among them; a frame that machine code
pushed and that no one made the interpreter's, one an exit or a call of a callee
without machine code left standing among them, returns to the address its own
frame holds, is counted against the depth limit and is reified only by its own
code, so only code with an instruction that reifies its own frame tests for a
divorce. A divorce leaves the address as it is, since the frame still returns to
it.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.method.return`](language/semantics.md#r-semantics.method.return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return)

r[vm.machine.fallback-closure-as-interpreter]
An inlined conditional whose receiver is not a Boolean sends the message
with the closures of its blocks that the interpreter would send, whichever
code runs it:

- Optimized code that speculates traps where the feedback says the
  fallback path never ran: its frame goes on in baseline code or the
  interpreter at that instruction, which runs again.
- A block that does not escape the compile is made by nobody there. Only
  an exit that finds it live makes it, over its home's activation.
- A block of the running body's own that is made is made over its frame,
  reified: by the baseline twin, into which lean baseline code transfers the
  frame, or by the optimized copy itself, every register the block copies or
  names in its frame word before it
  ([`vm.machine.reify-only-in-twin`](#r-vm.machine.reify-only-in-twin)).
- A block of an inlined scope that is made is the interpreter's: optimized
  code leaves at the instruction that makes it, and the exit writes the
  scope as an activation, over which it is made.

Where such a block is made and reads its home's registers by reference, the
home's frame retains them from there on -- marked so, or in optimized code by
the point it stands at, from which whatever writes the frame marks it --, and as
machine code pops a reified frame so marked, its divorce keeps them for the
frame object. A block nobody made has its home retain nothing.

Protects:
[`semantics.value.conditions`](language/semantics.md#r-semantics.value.conditions),
[`semantics.send.ordinary`](language/semantics.md#r-semantics.send.ordinary),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.machine.depth-count-agrees]
The running count of counted activations agrees with the interpreter's
at every check: a compiled push counts and its return uncounts, an
inlined scope is counted by its call's constant adjustment and by the
exit's walk, a copy's prologue compares against the limit less its
deepest inlined chain and leaves for baseline code where that refuses,
an activation an exempting send pushes records its exemption, and the
depth limit word is a bound at or past which the interpreter decides.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.machine.native-stack-room]
Every entry into machine code checks the room of both stacks, and a
thread or an activation stack with less runs the body interpreted:

- The thread's native stack has room for the entry's own frame and the
  deepest leaf. Compiled frames take none of it, so what an entry finds
  there every leaf has, at whatever depth it is called.
- The activation stack is committed for the *fault room* past its top, in
  which the operating system may write below the stack pointer when it
  delivers a signal or a fault to code that stands there: 64 KiB, on
  Linux on x86_64 more where the processor's saved state asks for it. A
  compiled frame's push past the ordinary end, which leaves that room, is
  refused, so it is there at every depth.

So machine code reaches the depth limit before either stack ends.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit)

r[vm.machine.no-strict-shadow-stack]
No machine code runs in a process under a shadow stack that is strictly
in force -- any active one on Linux, the strict mode on Windows --: the
JIT asks once per process and makes no code zone there, and every body
runs interpreted. Machine code leaves frames otherwise than by their
returns, the exit and the cut among them, and such a stack ends the
process at the first return it did not expect.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.raw-area]
Optimized code whose values live across a frame node, or that has more of them
at once than machine registers, has slots in its frame on the activation stack:
every word past the receiver that the code finds by no number of the
interpreter's
([`vm.machine.optimized-frame-is-interpreters`](#r-vm.machine.optimized-frame-is-interpreters)),
the free ones between two of those among them. Past them the frame ends with room
for the arguments of any call the code makes: a call stores each of its
arguments once, into the last words of the frame, from which its callee's frame
goes on, so that no callee's words are over a word of the frame's and the
callee's caller word may name a top before the callee's start. The prologue's
check of the stack's end counts both, or the frames an exit writes in this one's
place where those reach further. A slot holds tagged words or the raw bits of
`Float64`s, for the whole code either the one or the other, so that no word of
it is ever taken for the wrong kind. A value has at most one slot for its whole
life. Nothing but the frame's own code, the exit's walk and the collection reads
a slot: the walk reads the value for the word of each register the description
names it for, a `Float64` as the word of a `Float`, boxed where it is no
`SmallFloat64`, all of them before it writes any word, and lays the frame's top
where the interpreter's ends. No trace of the stack reads a `Float64`'s slot.
While a frame stands
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)), what is
recorded of the poll or the allocation it stopped at, or the description of the
call it waits in, names every slot of a tagged word the code goes on to read,
bound to a register of the interpreter's or not, and the collection reads and
rewrites it; a slot nothing names is not read, one the code has not written yet
among them, and one that is named holds such a word there, which the
allocation's replay (`metadata::verify_allocation`) checks. The moves on a way
into a merge are one parallel move: each reads what its place -- a register or a
slot -- held before any of them wrote, so that a loop's phis that take one
another's values on its back edge each take the value of the turn before.

Protects: [`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.entered-only-at-entries]
Optimized code is entered only at its prologue, just past it at a push, at the
entry of a loop's head, by a frame that switches into it at a backward jump
(`vm.machine.switch-into-optimized-code`), or, by a stretch that stood through a
collection, with every register as it left them, past the poll, at the
allocation or at the prologue it stopped at, or, where the interpreter ran above
it, at the address its topmost frame's callee returns to, with that callee's
answer (`vm.machine.standing-frames`); a frame that goes on mid-body anywhere
else goes on in its baseline code, which has an entry at every instruction, and
installing optimized code writes afresh every cell that called the baseline code
and clears the body's machine entry row.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.back-into-optimized-code]
A frame of optimized code that is made the interpreter's goes back into a copy
only by the switch at a loop's head
([`vm.machine.switch-into-optimized-code`](#r-vm.machine.switch-into-optimized-code)),
whatever it left its code for: no exit leaves a block unmade or a scope's header
unwritten in the expectation that the frame returns to the place it left. Where
the exit says nothing against the copy -- one at a poll or with a safepoint
requested, by an allocation that found eden full or at the return into code
given up, a trap never among them --, or where an observer asked for the frame,
each scope goes on interpreted that the copy the frame's key names then holds a
loop's head of which takes frames, so that its next backward jump tries the
switch before any budget has run out. Every other scope goes on in its baseline
code where it has any, and so does every scope of a reified frame which that
copy cannot take: a loop there leaves its baseline code for a copy only at a
run-out of its body's budget.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit)

r[vm.machine.switch-into-optimized-code]
A frame interpreted at the backward jump to a loop's head, its own or that of a
body the copy of a caller within ten frames inlined, enters the copy at that
head only if every fact the code from the head on assumes holds of it, read off
the graph and allocation the code was emitted from rather than listed by hand:
each activation between is the scope the head stands in -- its body, the copy's
own being the one the copy was found through, instruction, register position,
feedback base and delivering continuation -- none of the activations inlined is
reified, one an inlined scope takes is not marked to retain its registers, and
the copy's own is marked exactly where the head entered lies on the way past the
making of a block naming them, or its code has one way alone; one that is marked
enters code that finds those registers in their words, where no register a block
of the body names holds a block the compile eliminated or a value one copies, so
that a block made elsewhere writes no register the copy describes by a value
instead of its word; each scope's receiver, entered application and current
class are those the copy was compiled for, the copy is the one the outermost
frame's key names, or the uncustomized one where the body has no customized copy
installed for any key, of the frame words bound to a value live at the head
every one bound to a value the copy took for a `SmallInteger`, a Boolean or a
constant holds one, every one bound to a `Float64` holds a `Float` -- a
`SmallFloat64` by its tag or a boxed `Float` by its class word, checked without
running Newspeak -- which the entry decodes into the value unchecked, and every
two bound to one value hold the same word, or two `Float`s of the same bits, and
the room the copy's frame needs is there. A word only a block naming the frame's
registers by reference may still read is held to nothing, since the frame may
have dropped it, or a collection that found no such block. The code takes it at
the head for no more than a word, a value of the register's own, and so leaves a
dropped one dropped. What the code assumes is what every way into the head
brings, never what a back edge knows of its own values. The copy's frame is laid
out otherwise than the interpreter's and lies in its place, so the frame and
those above it that the copy inlines are copied first, past the larger of the
copy's frame and the one an exit writes, and the entry reads the copy alone: it
brings each phi from its own register's word, in the kind the phi has, every
other value live at the head from a word the frame kept or a constant, each
stored into the slot the head takes it in -- a `Float64` decoded there --, and
the words the code finds by the interpreter's number each to its place, and goes
to the head itself. The words copied are read by nothing afterwards, and nothing
collects before. A head where a value the code reads on lies in no such word has
no entry. A head whose scopes hold a block the compile eliminated, or run one,
takes no such frame; a poll at a loop's head describes the looping scope at the
head's own instruction, its first included -- which neither lowering makes a
loop's head, but a body an image carries may -- since a backward jump to a
scope's first instruction stands past the inlined scope's entry, which a poll
describes at the sender's send. A frame that goes on interpreted tries the
switch at its next backward jump into machine code, and one that leaves baseline
code for a safepoint at a backward jump's poll at that jump. Any other frame
going on in baseline code tries once its body's budget has run out, which the
install of a copy has it do at once. An arming that a held-out frame took and
that is made again (below) keeps the wait it replaced: its run-out, a frame
switched or not, puts back what was left of it, less what was spent, and
requests no optimization unless that wait ran out as well, so that it puts off
the copy of no other key. Until that run-out nothing else that arms or parks the
body's budget ends the arming, but changes the kept wait alone, unless a copy of
the body is freed and none that runs it is left, or the body's machine code is
freed, or a trap holds a frame of the body out of its copy, which ends an
install's arming too, the budget back at the wait the arming replaced. But a
frame a trap threw out of a copy, the one that trapped or a caller that ran the
same copy, enters that copy at no loop's head, a loop of a body the copy inlined
among them, before its own body's budget has run out of its own wait, whichever
activation runs it out: until then it is as if the frame had no such copy, while
another copy, one installed in that one's place included, takes it as it takes
any frame. A body past the last budget row has no wait, and none of its frames
is held out. The run-out of an arming is not that of the wait: such a frame that
takes one at a backward jump neither switches on it nor leaves its code for it,
and the arming stands again whenever the frame does not run the body's baseline
code -- whichever way that stretch of machine code ended, by an exit or by the
frame's return --, the wait beside it less what the frame spent, unless what
ends any arming ended it. That a frame is held out is its activation's alone: it
goes with it into a suspension and back, ends at its pop, holds for no
activation pushed at its offset later, and is written into no image. A refused
frame goes on in baseline code. Where there was no room, it tries again when its
body's budget runs out. Where its own copy took a word for a kind, a constant or
another word's value the frame does not hold there, or has no poll at the head,
or none on a way of frames that share their registers as this one does, the
refusal leads to a copy in that one's place
([`vm.machine.refusal-is-feedback`](#r-vm.machine.refusal-is-feedback)). But a
frame reified among the activations a copy would inline, which none takes while
it lives, is not sent to try, nor a reified frame no copy of its body's plan can
take -- a marked one where an eliminated block lies where its block may write,
or one of whose own scope no poll takes frames --, nor a frame at its body's
entry, which stands at no loop's head, nor a frame whose facts the poll fails
for a reason that lasts as long as the frames live -- another scope chain,
receiver class or feedback base, a reified frame, a frame marked to retain its
registers where no way of a caller's copy takes one, or whose block may write
where its own copy holds an eliminated one, an eliminated block, or, in the copy
of a caller, no poll or a word that holds something else than the copy takes it
for: such a frame asks for the recompile walk instead, and where the walk ends
at the frame itself its budget waits the plain wait; the activations the copy
inlined are taken out of the stack's bookkeeping, as its pushes never counted
them.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.machine.way-into-merge-has-room]
In optimized code a block that several ways enter, or whose top takes a value
from the one that does, is entered only from a block with no other way on, whose
code has a place past its last test that this way alone runs: there stands what
brings each value to where the entered block has it. A branch has no such place,
though both its ways lead to one block; a block of its own stands on each of
its ways into such a block.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.machine.shared-variable-in-its-slot]
While a block that names a variable of a running scope by reference exists, that
variable lies in one place every reader finds from the scope's frame object: its
fixed slot, or the array of a frame that leaves its code. Optimized code holds
its value in a register from one call to the next at most. Before the scope
makes such a block, and past the place of one the compile eliminated, the
variable is a value like any other. Where the code past the making is another
copy of the same steps, no way leads from it back into the code before the
making while the scope's activation runs, a loop's next turn included, and every
such variable is in its slot where that code begins. An exit past the making of
a block, for a `Float64` boxed on the way out among them, is described as past
it: the register the making wrote holds the block. A body whose steps past its
makings are more than a compile may lay out once more, or whose code with them
would be larger than can be installed, has one copy, in which the variables a
block it may make could name lie in their slots from the entry on.
Only the body a copy is of makes such a block in its code: at an inlined scope's
making the frame leaves the copy.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.memory.variable-lifetime`](runtime.md#r-runtime.memory.variable-lifetime)

r[vm.machine.refusal-is-feedback]
A frame its body's own copy refuses at a loop's head because a register does not
hold the kind, the constant or the other register's value the code takes it for,
or because the copy has no poll at the head, or none for a frame that shares its
registers as this one does, is recorded for the copy's key and the head: each
register that failed with what it held, one the code holds to the word of
another that failed among them, that the head was reached, and whether the frame
retains its registers for a block. A record only climbs: from nothing to a
`SmallInteger`, a Boolean or a `Float`, where every refused frame brought one,
and from there to any value; and from a frame that retains nothing to one that
does. The compiles for that key read it, and no other compile, and read it as
layout alone: at the head and at every loop around it each recorded register is
a value of its own, of the kind recorded at most, or is read from the frame's
word, no site on the way to a head that was reached is taken for one that never
ran, and a head that a frame retaining its registers came to has a way for it,
though no block the code makes leads there. The compile that reads it takes the
place of the copy that refused, once the body has run four times as long as the
copy waited for, and a loop's head asks for at most two a key, the second after
four times the first one's wait; a head no compile has helped, or whose compile
was refused, asks for none. None raises the copy's version, and a key that
refused no frame is compiled as if nothing were recorded. The old copy serves
every frame until the new one is installed, and every way into it then enters
the new one; a frame that stands in the old copy goes on there, and its code is
kept as long as one does. A refusal by the copy of a caller that inlines the
loop is not recorded and compiles that caller no second time: the frame's body
gets a copy of its own.

Protects:
[`semantics.send.ordinary`](language/semantics.md#r-semantics.send.ordinary),
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.on-stack-replacement-at-loops]
An interpreted frame switches into its body's baseline code only at a
backward jump, entering at the loop's head where baseline code holds
every value in its slot, only when the frame's feedback base is the
body's, into the twin for a reified frame, and with room on the native
stack; nothing of the frame is rewritten.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.machine.scope-resumes-at-boundary]
A scope leaving machine code resumes in one of two ways only: the value
of the send at its stored program counter is delivered to that send's
destination, or the instruction at it runs again, after a failed guard,
a trap, an optimized allocation that found eden full or a non-Boolean
conditional; nothing resumes inside an instruction, and a trap and an
allocation's exit for a full eden are exits whose description says where
every value of the interpreter's frame is before the instruction.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order)

r[vm.machine.feedback-decides-layout]
The feedback an optimizing compile reads -- cached receivers, executed, trapped
and declined bits, the receivers a fallback saw, what frames refused at a loop's
head brought there, a block they share their registers with included --, the
most steps a compile lays out once more and the loop-head rule decide only what
optimized code loads, stores and how it lays out its ways, never what it
computes, so every tier answers what the interpreter answers. A site's declined
bit is set by the cold path that decides its `Array new:` -- the interpreter's
send and the row stub's fallback to the mirror method leaf -- for a case the
inlined allocation does not take, never for a full eden, and a site whose bit is
set is sent `new:` rather than allocated inline.

Protects:
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`semantics.send.ordinary`](language/semantics.md#r-semantics.send.ordinary),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.snapshot-holds-no-handle]
The optimizing compile reads only a snapshot that holds no handle, taken
and compiled at the same safepoint, and its install only appends to the
code zone, so neither collects nor moves code.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`semantics.object`](language/semantics.md#r-semantics.object)

Undetected: a snapshot is taken and compiled in one call at one
safepoint, between which nothing collects or moves, so a handle a
snapshot held would still name its object wherever the compile reads it,
and neither a stress mode nor a check of a debug build could tell it
from a snapshot that holds none.

r[vm.machine.reify-only-in-twin]
Whether a frame reifies is decided by the code it runs, and only code that tests
for the object ends a frame that may have one, or the run loop, past the return
of the frame it entered. A frame that stands below the interpreter may be given
an object there, and leaves its code when its callee returns
([`vm.machine.leaving-frames`](#r-vm.machine.leaving-frames)). A lean body's
frame is never reified while its baseline code runs: its closure creation
transfers the frame into the body's reifying twin, and so does a mirror send
that answers the running activation, whose body is not optimized. An optimized
copy whose code
reaches a closure creation of the body's own scope makes the closure over its
frame itself, the first one the frame's object, once the values the block copies
are in their frame words; one of an inlined scope has its callee sent instead
or, on the fallback path of an inlined conditional, is left to the interpreter.
A copy that reaches such a creation is compiled as one with it, and so may be a
copy whose creations all lie past a trap that every run reaching it takes; any
other is a copy without one. A copy without such a creation reifies nothing and
tests for nothing. It takes in a reified frame that keeps no registers for a
block, always as the frame the run loop entered: the loop notes the frame's
object and its program counter before the entry, takes the note afresh from the
frame once a safepoint it stood through is served, and where the frame returns
out of machine code the loop ends the object from the note, without reading the
frame. In a copy with one the frame's reified word holds no object from the
prologue on and its flags word the mark of a frame that retains no registers,
until a creation writes them; every register a block of the body names by
reference is in its frame word once the code has made one that does, and from
every assignment on where the body's scope is not split; the returns of the
body's own scope -- its own, an inlined block's `^` to it -- divorce a frame
that has its object; and the code stores its program counter at every
instruction of its own scope at which the interpreter stores it on every path --
each send and initializer invocation, inlined or not, each closure creation, its
block made or eliminated, and each non-local return -- whatever lowers the
instruction. No leaf reifies a frame, and a frame the interpreter reified runs
only the baseline twin or an optimized copy, which it enters at a loop's head.
No return machine code makes leaves its frame reified but that of the noted
frame, a lazy slot's return from a reified frame being left to the interpreter.
No cell, no dispatching row and no machine entry row names a twin, a twin is
freed whenever its lean body is and never alone, and the lean body's transfer
words are written afresh wherever the twin moves.

Protects:
[`semantics.literal.block`](language/semantics.md#r-semantics.literal.block),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return)

r[vm.machine.copy-per-receiver-and-level]
A method body's optimized copy is compiled for the pair of the
receiver's application and the application the body was entered at, and
entered only for a receiver of that pair -- a cell's guard, the
dispatching entry's rows, the full lookup past them -- since it reads
own slots at fixed offsets; a copy's request is made for the spending
frame's own key, and a block's, an initializer's, a factory's and a
clause's body have one copy, whose slot accesses keep their guards.

Protects: [`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`semantics.mixin.application`](language/semantics.md#r-semantics.mixin.application),
[`semantics.class.per-enclosing-object`](language/semantics.md#r-semantics.class.per-enclosing-object)

r[vm.machine.unguarded-slot-reads-verified]
A customized copy's own-slot reads, and an inlined callee's field
accesses at the application its arm or known receiver vouched for, are
made without a guard only because the receiver's application was
verified at entry, any forward of the receiver runs in a mirror leaf
machine code exits for, after which the frame goes on in baseline code,
and every instance of a program class holds its application's slot
count.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`image.verify.program-instances`](image-format.md#r-image.verify.program-instances)

r[vm.machine.dispatching-rows]
A body's block of dispatching rows is written only from the copies of
the body whose dispatching word names it, afresh at every install,
retirement, invalidation and move of a copy, and made vacant once the
body is freed, its code dies or its code id is freed; a vacant row holds
a receiver word no dispatch id is, and a compaction remaps every row's
entry.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read)

r[vm.machine.stale-copies-freed]
Whatever changes something an optimized copy relied on frees it at once, its
cells, dispatching rows and machine entry row written afresh to enter baseline
code: an install frees every copy whose key or recorded dependencies name an
application it rebuilt, found through a list per application of the copies
depending on it that holds every installed copy and no freed one, the bulk
forward every copy, a full collection that reclaims an application id every key
row and copy naming it, and a breakpoint set or removed every copy naming the
body, with the body's own machine code; each runs at a safepoint or between
entries. A frame that stands in code freed so, or in code that names the same
and was unlinked before, goes on in it nowhere
([`vm.machine.leaving-frames`](#r-vm.machine.leaving-frames)).

Protects: [`runtime.install`](runtime.md#r-runtime.install),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`semantics.reflection.atomic-install`](language/semantics.md#r-semantics.reflection.atomic-install),
[`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.slot.guard`](runtime.md#r-runtime.slot.guard)

r[vm.machine.code-ids-kept-with-code]
Machine code that is freed is first unlinked, after which nothing enters it --
no cell, row, push, switch or transfer --, and reclaimed only once no frame
stands in it, a twin with its lean body. A body with machine code keeps a code
id -- and its rows in the machine entry table, the optimization budgets and the
dispatching rows -- for as long as its code can be entered, a body a live
optimized copy inlined included even when no activation runs it; a full
collection that frees the id of a body nothing runs mints one again for each
body whose code lives. Unlinked code keeps, through every full collection until
it is reclaimed, what the frames that stand in it need, whatever else the
program still holds: its body and its method, its code id and those of the
bodies it inlined, the applications it relied on and its key names, its
literals, its return sites and its descriptions, by which an exit makes a block
that the frame's code never made. Reclaiming it drops all of these with its
dependencies and the entries of its loops' heads and fills its bytes with stops
at once, before any compaction.

Protects: [`runtime.invoke`](runtime.md#r-runtime.invoke),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.observed-never-inlined]
A body with an unwind marker and every kernel method whose activation a
leaf reads or marks are never inlined, so every activation the exception
machinery reads is a whole frame; the handler search reifies only the
handler activation it answers and the unwinder reifies nothing.

Protects:
[`runtime.handler-search`](runtime.md#r-runtime.handler-search),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.exception.handler`](language/semantics.md#r-semantics.exception.handler),
[`semantics.exception.ensure`](language/semantics.md#r-semantics.exception.ensure)

r[vm.machine.budget-words-name-own-row]
Machine code never names an optimization budget row by code id: each
copy's budget word holds its body's row address, pointed before the code
first runs and afresh after every full collection at the id the body
then has, an unpointed word naming a word that is always negative, every
such word written only through the code zone's writer.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.machine.decline-before-write]
Every template, stub and prologue of machine code declines or exits
before it has written anything the interpreter's run of the instruction
would see -- an integer fast path on a non-small-integer operand, an
overflow or a zero divisor; an indexed access the interpreter would
refuse; an own-slot access whose receiver lacks the level; a prologue's
depth, room or safepoint refusal; a stub's every decline; a closure stub
whose argument copies would pass the ordinary end -- a float operation
having written only its own result and spare registers. A template that is
handed the places of its operands writes no operand it reads, in a frame
word or in a machine register, and its result's place only past its last
decline or exit, so that the exit's description finds every value. A call its
callee refuses is run again from those places too: nothing between the call and
the refusal, no stub it goes through and no check of the callee's prologue,
writes a register an operand may lie in.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order)

r[vm.machine.interpreted-callee]
A call machine code makes of a method, a block, a factory, an initializer or a
future's computation without machine code leaves the caller's frame, and every
compiled frame below it, standing as they are
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)). The callee is
the one the interpreter's own send would push, with the arguments the call
placed: a call that went through a cell may take it from the entry beside that
cell, and then reads afresh what the entry's key does not cover
([`vm.dispatch.key-covers-every-dependency`](#r-vm.dispatch.key-covers-every-dependency)).
It lies where a compiled one would: on the call's slots, or just past them if it
takes other arguments than the call placed, as a block does and the handler of a
message not understood. The one run loop runs it, after the code has returned to
it, so that no native frame is held for it and callers and callees may alternate
to the depth limit. Its return enters the caller's code where the call returns
to, with the value where a compiled callee's return leaves it. The depth counts
the caller's scopes and the callee as it would interpreted, the limit is asked
before the push, and a call refused there, or for want of room, changes nothing
and is run by the interpreter from its start, as one is that pushes no
activation or not one alone. The return address the call wrote lies in no
register afterwards. Whatever keeps the callee from machine code, the call
counts against no exit budget of its caller's. The activation a mirror send's
row answers, of a block or of what a message decides, is pushed in the same way,
whether its body has machine code or not. A callee that gets machine code while
it runs returns the same way, and its next call goes where its cell then says
([`vm.machine.cells-follow-entries`](#r-vm.machine.cells-follow-entries)).

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.method.return`](language/semantics.md#r-semantics.method.return)

r[vm.machine.leaf-contract]
An instruction is lowered as a leaf only if its step runs no Newspeak code,
cannot collect, reads no other activation's frame -- but for an outer local,
below -- and pushes nothing: a leaf that pushes is the exit stub's, for a callee
without machine code, or the mirror sends' whose rows answer an activation, and
the code is left with it
([`vm.machine.interpreted-callee`](#r-vm.machine.interpreted-callee)); a leaf
that allocates places as the interpreter's cold path does, its scavenge left to
the next poll's exit, only the miss, initializer, forcing and twin leaves
compile and install code, and a leaf answers "run again" only before it changed
anything but a send's argument slots, so a mirror row that ends the run or whose
effect must not repeat is none. A leaf is handed the values of its instruction's
operands and answers the result, so that the operands may lie anywhere: it
writes no word of the frame, and reads none but the arguments a call has placed
in its callee's slots, or that a mirror send's lie in, one after another, or
were placed in its argument slots, and, for a lexical or a `super` send no cell
decided, what the current class of the sending code is found from -- the header
of the frame whose code it is, or the receiver of a scope optimized code
inlined. One leaf reads other activations, and belongs to the mirror sends whose
rows do and to the sends of a method that only makes one: it is called as a
callee is, from the instruction's slots, so that the frame that calls it stands
and is described at the address the call returns to, as every frame below it is
at its own. It reads each only where it stands
([`vm.machine.observers-after-exit`](#r-vm.machine.observers-after-exit)), and
one it gives an object or writes a register of leaves its code at its callee's
return ([`vm.machine.leaving-frames`](#r-vm.machine.leaving-frames)). What a
search for a handler answered it may answer again while the activation the
search began at runs, until a register of a waiting activation is written from
outside, machine code is left or objects move. Where the row ends in an unwind,
to an activation or out of the run, it says which, the stretch is left as at a
call of a callee without machine code, and the run loop carries the unwind on.
The send is not run again, whatever the row did before. The one leaf that takes
a frame is the divorce of a reified frame that retains its registers, at its
return: it keeps them for the frame object. No other leaf has a handle of the
running frame, so that none can reify one. The outer-local leaf alone reaches a
register of another activation, one a row of the suspension table names, and is
handed that activation's frame object. It reads or writes the register where the
row has it: in the register array, and so touches no frame, and the leaf neither
pushes, pops nor moves one.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`runtime.send`](runtime.md#r-runtime.send),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`semantics.send.evaluation-order`](language/semantics.md#r-semantics.send.evaluation-order)

r[vm.machine.leaf-call-survivors]
A value optimized code holds live across a leaf call -- a store's barrier -- is
held, during the call, in a register the call preserves, a `Float64` in a float
register of that kind, or in its slot, which the code stores it into before the
call, or is a constant. The allocation finds one of these for every value, so
that none is read after the call from a register the call clobbered, and its
replay refuses one that is.

Protects: [`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write)

r[vm.machine.internal-failure-refuses]
An optimizing compile that finds a check of its own failed stops a build with
debug assertions where the check fails; such a build makes every check, the
graph's verification after each pass and the allocation's replay
(`metadata::verify_allocation`) among them. A build without them makes every
check that is no debug assertion -- every panic of the pipeline's own code: the
allocator finding no register and no value to put aside, and every other
`assert!`, `expect`, `unwrap`, `unreachable!`, `panic!` and index or slice out
of bounds -- but not the graph's verification, and the allocation's replay only
where `NS_NEXT_INTERNAL_FAILURES_PANIC` is set, read once; where one of its
checks fails it refuses the copy as any other refusal does: no code of the
compile is installed, the body runs on in its baseline code, its budget parked,
and the refusal is counted (`JitStatistics::internal_refusals`) and traced in
the `optimize` category with the reason `internal` and the check's source file
and line. The compile writes nothing but what it owns until its code is
installed, so that a refusal leaves nothing half changed. The release checks run
their suite with `NS_NEXT_INTERNAL_FAILURES_PANIC` set, under which a build
without debug assertions also replays every allocation and stops at a failed
check as a debug build does, so that no refusal hides a fault and no allocation
the replay would refuse passes them.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.invoke`](runtime.md#r-runtime.invoke)

r[vm.machine.float-shadow]
The tagged word optimized code has of a `Float64` it holds raw -- the word the
value was decoded from, or the one a tagging answered -- is a cache of the value
and never its identity: no program tells two `Float` objects of one double apart
([`semantics.value.identity`](language/semantics.md#r-semantics.value.identity)),
so making another, dropping one and taking one for the other change nothing. A
later tagging of the value takes the cached word where there is one, so that a
loop that needs the word of an unchanged `Float` at every turn makes one object
and not one a turn; where the ways into a merge bring the word on some alone, it
is `nil` there, and the tagging makes one. An absent word is never wrong; a
present one always is a `Float` of exactly the value's bits. It is a tagged
value of the graph like any other, which lives across a frame node in a slot of
its own ([`vm.machine.raw-area`](#r-vm.machine.raw-area)), whatever registers of
the interpreter's frame it is the value of besides. A frame that switches in at
a loop's head may bring a `Float` no way of the graph does, so what the ways
bring is not the word past the head: the entry brings the frame's own, or `nil`
where the ways bring none. An exit knows nothing of it: it boxes a double that
lies raw, once for all the registers that name its one place, and a register
whose own value is a tagged word keeps that word, so that one double may come
back to the interpreter in two objects; what asks afterwards whether two
registers hold one value, the entry at a loop's head, compares two `Float`s by
their bits. The graph's verifier refuses a cached word that is another value's,
a frame's that enters at a head on the way among them, or is called present
where it may be `nil`, and the allocation's replay
(`metadata::verify_allocation`) one that is live past an interrupt point in a
slot nothing names there.

Protects: [`semantics.number.exact`](language/semantics.md#r-semantics.number.exact),
[`semantics.value.identity`](language/semantics.md#r-semantics.value.identity)

r[vm.machine.relied-on-float-stays]
A phi of optimized code's graph that is a `Float64` stays one once a type-case
on one was folded to its `Float` arm without a test, whatever a later fold takes
away of what brought it its value: the fold is not undone. A conversion into a
`Float64` whose input a later choice made one is removed.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.machine.own-slot-access-guarded]
Machine code's own-slot access compares the receiver's guard with the
one its frame recorded, calls the cold check otherwise, whose guard it
records before it compares again, and accesses a
field only if it is one of the receiver's counted fields. The entered
level those read is written with the guard before the first access: by
the push or the prologue of a frame's own body, and for an inlined scope
by its entry, which writes the application the compile enters the scope
at, one the copy depends on, or, where the compile knows none, that of
the scope's current class. The exit's walk, and the divorce of a
frame machine code pops, leave a recorded guard and entered level alone
in a frame that was pushed or called; an inlined scope's, which only the
walk writes, it writes from the scope's current class; and an
initializing store reads the flags of the receiver's class's application,
not the entered level's.

Protects: [`runtime.slot.guard`](runtime.md#r-runtime.slot.guard),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`semantics.value.conditions`](language/semantics.md#r-semantics.value.conditions)

r[vm.machine.cells-follow-entries]
Every site entry, polymorphic slot and global cache entry has a cell
machine code reads, written in the same operation as its entry; a cell's
every word is a copy of its entry and its entry address a function of
the entry's guard and target and of the JIT's state alone, never of the
send or the receiver, written afresh whenever that state changes under
it -- an install, a retirement, an abandonment, a revival, a freeing, a
compaction's remap -- freed code's cells naming the miss stub, and the
megamorphic stub probing exactly as the global cache does through rows
written and swapped with its entries. An initializer cell's entry may name
none, so that the initializer leaf decides, where its body has no machine
code or was freed, and until the leaf finds the body compiled and writes
the cell afresh. An initializer site holding several records has a cell
for each, in their order, written with them in a room its own cell
names, and each record's irregular levels a walk written with the record;
a room is freed only with the records that name it.

Protects: [`runtime.lookup`](runtime.md#r-runtime.lookup),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.cell-addresses-fixed]
A cell's address is fixed for the life of its reservation, every cell a
table grows by is written vacant before machine code can read it, and
machine code reads a site's cell only for a live range, a block's only
for one a site names, and an initializer room only for one a site's
cell or one of its records' cells names.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup)

r[vm.machine.stub-acts-as-interpreter]
A stub a cell names does for its target what the interpreter's act does and
nothing more and stores into no frame, but that the stub of a method which only
makes a mirror send has the leaf of that send run its row, above the frames that
stand ([`vm.machine.leaf-contract`](#r-vm.machine.leaf-contract)); a compiled
send enters its callee with its own site's cell named, and a stub acts from the
site's entry only when the send hit that cell, a miss clearing the naming and
entering the callee with no cell, since the site's entry need not be the
decision for this receiver.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.slot.guard`](runtime.md#r-runtime.slot.guard)

r[vm.machine.switch-is-safepoint]
A push or a return the run loop switches into machine code at first takes a real
safepoint request made meanwhile, as the interpreter would before its next
instruction, since machine code polls only at its loops and pushes; and so does
the frame that machine code the run loop came into returns to, and a callee it
pushes for the interpreter before that one's first instruction, whether or not
its entry is counted, wherever the loop came in: at a push, a return, a backward
jump or past a safepoint the frames stood through. A frame a safepoint stopped
at a loop's head goes back into machine code there only once nothing the
debugger asked for still needs the interpreter's frames: a step into's request
outlives its safepoints until the next push, and optimized code enters a callee
it inlined without one. A mirror row whose effect relies on its return being a
safepoint is run by the run loop, once machine code has left.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.ephemeron`](runtime.md#r-runtime.memory.ephemeron)

r[vm.machine.frame-records-kind]
A frame machine code pushes records its kind and operand -- a method's
selector, a factory's or an initializer's tag and current class -- in
its flags word from what its call handed it, since one code can be two
of its mixin's bodies, and the exit's walk keeps the recorded tag.

Protects: [`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`image.verify.frames`](image-format.md#r-image.verify.frames)

r[vm.machine.entry-returns-to-its-caller]
Every entry into machine code returns to the native frame that made it:
no native frame lies between an entry and its compiled frames but a leaf
call that returned before any exit, every leaf runs on the thread's
native stack at the one place below the entry's frame that the entry
fixed, aligned as the host convention asks, the exit resets the stack
pointer to the one the entry saved, no entry is made while another is in
progress, and a failure of an internal check in a leaf aborts the process
before it unwinds through machine code.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

Undetected: a native frame skipped without returning through it is
undefined behaviour no processor reports, and no sanitizer runs machine
code.

r[vm.machine.host-float-registers-preserved]
Every entry into machine code -- the entry stub, the call stub and the
closure call stub -- saves every float register the host convention has
its callee preserve, Win64's `xmm6` to `xmm15` whole and AAPCS64's `d8`
to `d15`, before it calls a body, and restores each on every way out:
the body's return, a non-local return the cut carries to the entry's
body, and the exit stub, through which every exit leaves. So machine
code may clobber every float register, and the Rust frames below an
entry find their floats as they left them.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.literal.float`](language/semantics.md#r-semantics.literal.float),
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact)

r[vm.machine.entry-block-current]
The entry block's lasting words -- the object space's, activation
stack's, machine words' and bump cursor's addresses, the exit stub, the
site cells, the polymorphic stub and blocks, the global cache's rows and
mask -- are written only when what they name changes, every such change
marking the block stale so the next entry writes them all; they name
only stubs at the zone's base, which never move, and no handle. The
words the exit stub saves the machine's registers in are the last exit's
alone: the exit reads them before anything can collect, and nothing
reads them after. The words the entry writes and the leaf shim dereferences --
the context, the shim, the leaf table and its length -- are written by the
entry alone, every other writer refused; the place on the thread's native
stack every leaf call runs at is written by the entry stub and nothing after
it.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.invoke`](runtime.md#r-runtime.invoke)

r[vm.machine.machine-words-outside-mutator]
Every word machine code reads or writes between two leaf calls lies
outside the mutator: the machine words, in place in the cage's words
page or apart, accessed with relaxed order but for the request word's atomic changes, the entry
block, eden's cursor, the cells, the id and entry tables, the budget
rows and the reservations of the object space and the activation stack,
whose addresses come from each reservation's own base, no view of a
reservation alive while machine code runs.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.object`](language/semantics.md#r-semantics.object)

Undetected: machine code's access to a word inside the mutator, which
the run loop holds exclusively while it runs, is undefined behaviour
invisible to every processor, and no sanitizer runs machine code.

r[vm.machine.class-words-rewritten]
The class objects machine code writes into new objects, answers for a
builtin class's accessor and compares against -- the immediates'
classes, every builtin class, and the closure, frame and future classes,
held among the machine words as stored words the collector does not
trace -- are rewritten after every scavenge,
compaction, move and bulk forward, and the words handed between machine
code and a leaf are read only right after they are written, with no
collection between.

Protects:
[`semantics.object`](language/semantics.md#r-semantics.object),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.safepoint-request-bits]
The safepoint request word is a set of independent bits, each set by an
atomic or and cleared by an atomic and only by the party that served it,
so no writer erases another's; the safepoint clears only its own request
and the stress hold, which it sets again while a stress mode that holds
it is on, the depth limit word machine code's prologue
compares with is zero exactly while a bit that lowers it is set and
otherwise the limit in force -- an evaluation's reserve added only while
it runs -- every write of the request or the limit followed by a
sequentially consistent fence and a second read, and a backward jump in
machine code compares the whole request word with zero.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`semantics.depth-limit`](language/semantics.md#r-semantics.depth-limit),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.machine.install-appends]
Code is installed by appending through the zone's writable view only, so
machine code holds no address an install moves and a leaf may install
code while machine code runs; on AArch64 the instruction cache is
flushed over every installed range.

Protects: [`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.body-entered-in-its-zone]
Every code zone has an identity of its own, never 0, which a body
records; a body compiled by another interpreter is compiled again into
this zone rather than entered at an offset that means nothing here.

Protects: [`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.zone-keeps-no-body-alive]
The code zone holds its bodies weakly -- but for one unlinked and not yet
reclaimed, in which a frame may stand -- and records no code id of a body's own,
asking the heap for a body's id afresh, since a full collection may free an id
and mint it again for another body; what the code of a frame that stands was
read to say of it holds the bodies it names until the next collection, scavenge
or reclaim, which drops it; an optimized copy's facts at a loop's head name the
bodies it inlined by their ids, which stay theirs, and its own by none, so that
a copy still takes a frame of its body that has another id since; a body with a
compiled frame is one that runs, and a cache entry holds its method and so its
code, so no cell names a dead body.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.machine.no-return-address-at-safepoint]
At a safepoint -- a debugger's stop among them -- no frame of the
activation stack holds a return address into the code zone, in its header or in
a register, but the compiled frames that stand through it, those of the stretch
that stopped and those below a frame of the interpreter's
([`vm.machine.standing-frames`](#r-vm.machine.standing-frames)), whose addresses
a compaction of the zone rewrites, so a body's code may be freed wherever none
stands, and no trace, move, suspension or image reads one: a trace passes the
return word of a standing frame over. Each address ends where its frame leaves
machine code: a return, a non-local return's cut and an unwind pop the frame,
and what is left of it lies in registers its caller's code never reads and every
trace drops, 0 written over the address where the caller goes on in the
interpreter; an exit, and whoever has a standing frame written, writes 0 over
the address of every frame it leaves to the interpreter, the address by which a
rebuilt frame returns into one that stands kept beside the stack; and a refused call's is taken out of its caller's window before
anything reads it. A build with debug assertions refuses, in every trace of the
stack, a frame of the interpreter's whose return address word is not 0, and in
every word the trace reads as a value one inside the code zone's range, unless
its low bits are the tag of a number, which a program may have computed.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.standing-frames]
A stretch of compiled frames whose poll finds a safepoint requested, whose
allocation finds eden full, or whose push is refused for the request, stands
through the safepoint where it does no more than collect, compile, compact the
code zone, give code up or serve what a debugger asked for that stops nothing: a
scavenge, a full collection with its slide of the site ranges and its reclaiming
of ids, an optimizing compile, a compaction, an invalidation or a retirement, a
breakpoint set or removed, step filters or a mark, or a stress mode's. No frame
of it is materialized while the safepoint runs, no exit is counted, and it goes
on where it stopped in the same machine code, wherever that lies then, but for a
frame whose code was given up
([`vm.machine.leaving-frames`](#r-vm.machine.leaving-frames)). It takes the exit
instead, its topmost frame materialized before anything reads it, where a
debugger's stop or a run's end is asked for or anything of a debugger's while an
expression is evaluated, under a stress mode that suspends or patches or,
`DISCARD_OPTIMIZED`'s apart, that forced the stop, where a stub
refused the push or the prologue of the body the run loop called, and where eden
is empty and still too small. Whether it stands is decided once before anything
is changed, and asked again before it goes on: a request of the other kind made
meanwhile, or a stack without room, sends it from where it stands into the exit.
A debugger's request that comes meanwhile while an expression is evaluated is
not served under the frames either, but at the safepoint after that exit.

The collection reads and rewrites, of each frame, exactly the words that the
code at its return address, or at the stop, needs: those the description of
optimized code names, for all but a marking those it lists for the blocks
besides, and in baseline code every register the frame needs at its program
counter, its receiver, its class and the object and closure its code reads, in
optimized code the word every tagged value lies in that its code goes on with
([`vm.machine.raw-area`](#r-vm.machine.raw-area)), and at the stop itself every
machine register that holds such a value; while every variable is kept for a
debugger, in baseline code every register but one a callee left something in. A
word no frame of the stretch needs names no object that anything reads
afterwards: a build with debug assertions writes a word there that names none.
The word of a register that stands for a block the code never made is such a
word: the description names the block. Every body a frame stands in, the stopped
one and unlinked ones included, is kept through the safepoint, and what its
frames name by number -- code ids, bases of feedback, guards and levels -- is
not reclaimed. Below the stretch's entry frame the trace goes on with the
interpreter's frames, and where others stand below one of those, with them.

Where a frame has a record ([`vm.machine.leaving-frames`](#r-vm.machine.leaving-frames)),
its scopes' objects and the classes kept for them, which the record names, are
the collection's too. Of a frame set apart those objects are all it follows. A
bulk forward rewrites the same words.

An exit leaves the frames that called its topmost one standing in the same way,
a stretch of its own, while the interpreter runs above them, and a call of a
callee without machine code leaves all of them, as does a mirror send whose row
pushes an activation, which lies above them as that callee does, or ends in an
unwind, above which there is no frame then. The continuation of the frame above
-- the rebuilt one, or the callee's -- says so, and its return enters the frame
that called it again, in the code its call returns to, with the value where the
callee's own return would have left it. That frame is made the interpreter's
instead, whose send takes the value, where a stack has no room for the entry and
where a collection, a scavenge, a compaction of the code zone or a debugger's
stop, pause or held step waits, or anything of a debugger's while an expression
is evaluated; a compile or a debugger's command waits for the frame's next poll
or push. Such stretches lie above one another, and every collection, move and
compaction reads each as it does the one that stopped, but that all their frames
wait for a callee, the interpreter's frame above lying on the slots of the
topmost. An unwind takes a frame of one off the stack as its return would have,
every object of its scopes divorced
([`vm.activation.divorce-on-pop`](#r-vm.activation.divorce-on-pop)), the frame
whose own body the unwind ends in with a value among them: that value goes to
what called it, as the value of its own return. Made the interpreter's instead
is a frame on the way that marks an `ensure:` or an `ifCurtailed:`, the one the
run loop pushed, one with registers to keep that its words do not hold or its
code does not know are kept, and every one while a debugger's step, method
breakpoint or evaluation follows the unwind; and of the frames an unwind ends
in, one it runs again or has return for a debugger, one whose code inlined the
scope it ends in, one whose body catches no return, and one a debugger opened to
write it. A frame of one is made the interpreter's only as the topmost of its
stretch. It counts in the depth as before, its inlined scopes too, and what an
exit costs does not grow with the frames it leaves standing.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.variable-lifetime`](runtime.md#r-runtime.memory.variable-lifetime),
[`runtime.send`](runtime.md#r-runtime.send),
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact)

r[vm.machine.leaving-frames]
A frame that stands in code given up -- an optimized copy retired for its traps,
or one something it relied on changed under, and any code of a body a slot of
which a breakpoint patched or restored, or that inlined such a body -- runs none
of its instructions again, whether that code was unlinked for this or for
another reason before. The stopped frame takes the exit from where it stands
before the code goes on. For every other, the word its callee returns by is made
the return stub's address and what it held is recorded, the record and the word
written together, at the safepoint for a frame of the stretch that stopped, and
for one below a frame of the interpreter before control can come back to it: a
return into such a stretch, and a non-local return that goes on in it, looks at
as many of its frames as may run on before control returns to the run loop,
which a record of the next one, whether its code was given up or not, makes sure
of. The frame, its code and its description stay as they are until then. A
return into the stub, the callee's result in the result register, makes an exit
that writes the frame as the interpreter's, read by the description at its
recorded address, and leaves those below it standing, and the run loop hands the
frame's send the result. A frame of baseline code given up goes on interpreted
from there, and enters the machine code its body has by then only by the switch at
a loop's head
([`vm.machine.on-stack-replacement-at-loops`](#r-vm.machine.on-stack-replacement-at-loops)),
which has the patch as an exit.

A frame that stands leaves its code in the same way where an observer changed
what the code knows nothing of, and its record says what, by the scopes' numbers
in the copy: an object made of one of its scopes; a register written, whose
value the record holds where it names no object, since the code may keep no word
for it; that the frame was set apart
([`vm.activation.registers-apart`](#r-vm.activation.registers-apart)), whose
scopes' objects then have all of it; that a scope keeps its registers past its
return, or goes on interpreted, for a debugger's sake; and, before an install or
a bulk forward gives an object another class or a class another superclass, the
current class of each scope it inlined, and of its own body's where no word of
the frame holds it, since the code would find another from its receiver
afterwards. A collection follows what the record names. No word of a frame of
optimized code is written for any of it, nor for a reader. Whoever writes the
frame as the interpreter's writes those in place of what the description says,
and one set apart from its objects alone.

The records are kept by where their frames begin, and every walk of a stretch
reads the recorded address in place of the stub's: the exit's, the collection's,
the compaction's and the cut's. A record lives exactly as long as its word: the
cut drops those of the frames it pops, whoever has a frame made the
interpreter's that frame's, and the frames an exit leaves standing keep theirs,
which are the stretch's again once it is returned into, so that every other
entry into machine code finds none. What it says is written into its own frame
and no other: whoever writes the frame takes the record out of the stretch's
with that write, since another frame may begin at the same place once it is
gone. The body of a frame that has a record is unlinked and not reclaimed before
the frame is gone.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.install`](runtime.md#r-runtime.install),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return)

r[vm.machine.taken-over-header]
Before optimized code runs on a frame the run loop pushed, at its push or at a
loop's head, the run loop takes the frame's header, and from there on the frame
holds of it only the words its code uses, each where it was. The others wait
beside the stack under the frame's place, until the code returns from the frame
or the frame is made the interpreter's, whichever comes first. Whoever reads or
writes a header word of a frame that may stand, or of one below it, reads it
there: the collection, which traces and rewrites the values among them, the
slide of the site ranges, the walks of senders and of stretches, a leaf that
asks for the entry's registers, and the stop that names where the run loop had
the frame. Machine code's leaves name the frame below them by its place, and an
activation read by its header in the stack is only ever one no optimized code
runs on. An exit writes the words back into the frame before it writes any
other of its header; a return ends the object of a frame whose code tests for
none, from the words that waited, and forgets them. No header waits for a frame
that machine code does not stand in.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak)

r[vm.machine.standing-registers-traced]
Every machine register that holds a tagged value the code goes on with past the
stop of a stretch that stands -- a value live past the poll or the allocation,
what a refused call handed its callee -- is saved before the collection, read
and rewritten by it as a root, and loaded again before the code goes on, as
is every other register, a `Float64`'s with its bits unread.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact)

r[vm.machine.zone-compacted-at-safepoint]
The code zone is compacted only at the run loop's safepoint or between entries,
where no machine code runs and every return address into the zone is that of a
frame that stands; it keeps every body a frame stands in, moved like any other.
A body is freed there or by a collection, where no frame stands in it; a compile
from inside a leaf only requests the compaction.

Protects: [`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.compaction-remaps-every-holder]
A compaction remaps every address outside the bodies -- every cell,
machine entry row and dispatching row -- through its plan before any
byte moves, a freed body's entry becoming the miss stub's and its row
empty, also where the body, unlinked, is kept and moved for the frames
that stand in it; it fills every byte the survivors no longer cover with stops,
so an address a holder failed to remap traps, and it rewrites the JIT's own
records, the lean bodies' transfer words among them. Where frames stand, it
rewrites each one's return address, or the address its record keeps in place of
the return stub's, the address the stretch stopped at, that of the send whose
callee's push was refused, and the places the walk of the stretch noted, so that
the frames go on where their code lies now. The stubs never move.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup)

r[vm.machine.frame-names-body-by-code]
A compiled frame names its body by its code and program counter, never
by an address, so a frame stopped in code a compaction or an abandonment
freed resumes interpreted; a leaf that finds
its calling body by an address answers the body whose code occupies that
address now, a remembered answer taken only when its body still holds
the address and is not reclaimed.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.moved-base-rewrites-code]
A full collection that slides the site ranges rewrites every place in
the zone's code that holds a cell's address or a feedback base -- in
every body not reclaimed, unlinked ones a frame stands in included, for
its own sends and closures and those of every body it inlined -- and
every base kept beside the code and in the machine entry rows, before
machine code runs again; it frees no code. The code compiled against a
range a full collection frees is freed with it, so every base a slide
meets lies in a live range.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.lookup`](runtime.md#r-runtime.lookup)

r[vm.machine.code-ids-read-from-sites]
A closure creation's and an outer local's code ids, and an outer local's
argument count, are read from a site among the body's data words stamped
with the code table's epoch they were asked in, never compiled into the
code, and asked again where the site's epoch differs from the heap's, no
heap's epoch being 0; a site is written only through the zone's writer
and moves and is freed with its body.

Protects:
[`semantics.literal.block`](language/semantics.md#r-semantics.literal.block),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local)

r[vm.machine.machine-entry-rows]
A row of the machine entry table is written only from the body its code
id names, when the interpreter pushes a block whose body has machine
code, with the feedback base the body was compiled against, and cleared
wherever that stops naming the body's code -- the id freed, the body
abandoned or freed, the zone replaced, the JIT switched on or off; the
bit beside each row is set and cleared with it, and a closure call
compares the closure's feedback base with the row's.

Protects:
[`semantics.literal.block`](language/semantics.md#r-semantics.literal.block),
[`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.block-frame-room]
A block frame a closure stub lays past the send's slots may reach
further than the interpreter's push of the same block, so its prologue
checks the stack's room where the frame lies; the stub writes the block's
arguments, the send's or the receiver `cull:` hands it, only where they end
within the ordinary end and declines otherwise with none written. Where a call pushes its return address, the
stub has moved it past the block's arguments by then and left nil where
it lay, which the exit makes good
([`vm.activation.reexecuted-instruction-wrote-nothing`](#r-vm.activation.reexecuted-instruction-wrote-nothing)).
A call the prologue refuses has written, besides that, only registers
dead after any send.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`bytecode.register.leftovers`](bytecode.md#r-bytecode.register.leftovers),
[`bytecode.register.arguments`](bytecode.md#r-bytecode.register.arguments)

r[vm.machine.outer-local-at-its-frame]
Machine code reads and writes an outer local where the interpreter's walk finds
it, by the frame object's married word alone: of 0 or more, the register on the
activation stack, its number of words below the position the word names, which
in a frame of optimized code is the register's fixed place
([`vm.machine.registers-held-between-frame-nodes`](#r-vm.machine.registers-held-between-frame-nodes)),
no word of that frame read and a store needing no barrier; negative, wherever
the row it names has the register, through one leaf; an object, the register
array's element, and otherwise the frame object's own field, a store into either
through the write barrier of the object stored into.

Protects:
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure),
[`bytecode.instruction.load-outer-local`](bytecode.md#r-bytecode.instruction.load-outer-local),
[`bytecode.instruction.store-outer-local`](bytecode.md#r-bytecode.instruction.store-outer-local)

r[vm.machine.allocation-as-interpreter]
Machine code allocates by bumping eden's cursor inline against the limit
the interpreter's fast path bumps against, writing header and class word
as the interpreter does; past the limit an optimized node allocates again
once a scavenge its frame stood through emptied eden, and otherwise a leaf --
or, for such a node, the interpreter running the send again after the node's
exit for a full eden -- makes the interpreter's cold-path decision -- request a
scavenge, allocate old and born remembered once eden is spent -- and
machine code never collects; a store into an object machine code has
just allocated takes no barrier.

Protects: [`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.memory.identity-hash`](runtime.md#r-runtime.memory.identity-hash),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.machine.float-rows-as-leaf]
A float operation machine code computes, in a row stub or an optimized
node, answers bit for bit what its row's leaf answers, or declines to
the leaf -- an optimized node by a trap, or, for a result to box with
eden full, by its exit for a full eden, both running the send again; a
double lives only in a float register or a raw slot
(`vm.machine.raw-area`), never in a frame word or an object's field.

Protects:
[`semantics.literal.float`](language/semantics.md#r-semantics.literal.float),
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact)

r[vm.machine.float-free-graph]
An optimized compile whose representation choice finds no `Float64`
marks its graph float-free and leaves it as it was built -- without
looking, where the builder recorded that it made no node that may
define one, a `Float` constant or a float operation answering a
`Float` -- and the
liveness and the allocation of such a graph know no float register, no
raw slot and no raw area, holding every value as a tagged word; so no
pass marks a graph float-free that holds a `Float64`, nor gives one a
`Float64` after, or its raw bits are read as a tagged word. A debug
build's verifier refuses a `Float64` in a float-free graph, its
representation choice asserts that a graph the builder recorded without
such a node holds none, and its allocation asserts that a graph it
allocates without the float register class holds none.

Protects:
[`semantics.number.exact`](language/semantics.md#r-semantics.number.exact)

r[vm.machine.row-stub-as-leaf]
A row's stub, and an optimized node that expresses the row, answers,
for each case it takes, what the row's leaf answers, and goes on to the
row's leaf for every other case before it writes anything but registers
the leaf's call does not read -- the node by a trap that runs the send
again, or, for an eden with no room under its limit, by its exit for a
full eden, which runs the send again as the trap does: an operand that is a future, for which the leaf declines so
that the future is seen through, is always the leaf's, and so is every
case the leaf decides by more than the words the stub or the node
reads -- `value:sameAs:ifFail:`'s stub and node answer only for a
`nil`, `true` or `false` receiver and an argument that is no future and
no object of the receiver's application, whose dispatch id is the
receiver's, as `UndefinedObject new`'s is `nil`'s; `object:identicalTo:ifFail:`'s
stub and the optimized identity compare that expresses it answer only
for two words neither of which names a future, the same word identical
and two different ones not, which holds because no boxed `Float`
reaches the row as its receiver -- every number's `==` is `Value>>==`,
which sends `=`, so the leaf's one identity of two different words, two
boxed floats of the same bits, never arises there;
`symbol:equals:ifFail:`'s only for a receiver that is a Symbol, a
string's format and the class whose builtin is `Symbol`'s, and an
argument that is no future, a String of the receiver's text answered
unequal as the leaf answers it; `collectionSize:ifFail:`'s stub and the
inlined `size` that expresses it only for a receiver of an Array's
format, and `stringSize:ifFail:`'s and `string:at:ifFail:`'s stubs and
the inlined `size` and `at:` that express them only for one of a byte
string's or a wide
string's format, which is all those leaves ask of the receiver -- its
class unread -- and `string:at:ifFail:`'s only for a `SmallInteger`
index from 1 to the size, answering the code point as the leaf does, a
`SmallInteger`, so that every index out of range, every other index
and a future index are the leaf's, which raises or sees the future
through; and the stubs of a `SmallInteger`'s rows, and the inlined
integer operations that express them, `integer:bitAnd:ifFail:`,
`integer:bitOr:ifFail:`, `integer:bitXor:ifFail:`,
`integer:shiftLeft:ifFail:`, `integer:shiftRight:ifFail:`,
`integer:modulo:ifFail:` and `integerAbsolute:ifFail:` only for a
`SmallInteger` receiver and a `SmallInteger` argument -- `abs` for its
receiver alone -- answering the `SmallInteger` the leaf answers: every
bit operation; `\\` by a divisor that is not zero, the remainder taking
the divisor's sign; `<<` by a count from 0 to 63 whose result is a
`SmallInteger`; `>>` by a count of 0 or more, every count past 63
shifting as 63 does, every bit but the sign out; `abs` of every receiver
but the smallest `SmallInteger` -- so that a `LargeInteger` operand or
result, a negative count, a zero divisor, every other argument and a
future argument are the leaf's, which answers, raises or sees the future
through; and `arrayClass:new:ifFail:`'s stub, and the inlined
allocation that expresses it, only for a receiver that is
the kernel's `Array` class object itself -- the one class object whose
builtin is `Array`'s, so that comparing the word is the leaf's test of
the builtin -- and a `SmallInteger` size from 0 to 253, an Array whose
header holds its count, answering a new Array of that many `nil`s,
allocated in eden as
[`vm.machine.allocation-as-interpreter`](#r-vm.machine.allocation-as-interpreter)
says, so that every other class object -- none reaches the row today,
since a class side is not inherited
([`semantics.class-side`](language/semantics.md#r-semantics.class-side))
--, every larger or negative size, every size that is no
`SmallInteger`, a future size and an eden with no room under its limit
are the leaf's, which allocates, raises, declines or sees the future
through, the inlined allocation standing only at a site where no such
case but a full eden was seen
([`vm.machine.feedback-decides-layout`](#r-vm.machine.feedback-decides-layout));
and `string:concatenate:ifFail:`'s stub only for a receiver
and an argument of a byte string's or a wide string's format, which is
all the leaf asks of them -- their classes unread -- and a result of at
most 253 words, 2,024 byte code points or 506 wide ones, answering a new
`String` of the receiver's code points followed by the argument's, wide
exactly when either operand is, every unit past the last zero, its
class `String` for a Symbol operand too, allocated in eden as
[`vm.machine.allocation-as-interpreter`](#r-vm.machine.allocation-as-interpreter)
says, so that every argument of another format, a future among them, a
receiver of a program's subclass of `String`, a longer result and an
eden with no room under its limit are the leaf's, which allocates,
raises, declines or sees the future through.

Protects:
[`semantics.literal.integer`](language/semantics.md#r-semantics.literal.integer),
[`semantics.value.identity`](language/semantics.md#r-semantics.value.identity),
[`semantics.literal.string`](language/semantics.md#r-semantics.literal.string),
[`semantics.literal.symbol`](language/semantics.md#r-semantics.literal.symbol),
[`semantics.slot.simultaneous`](language/semantics.md#r-semantics.slot.simultaneous),
[`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror)

r[vm.machine.return-address-slot]
A compiled frame's return address lies in the first word of its header, right
past its last argument, on every architecture: on x86_64 the stack pointer
stands at the last argument at a call, whose `call` writes the word, and on
AArch64, whose call leaves the address in a register, the address a call reaches
begins by storing it there. A frame pushed or entered in its middle is given its
address there by the entry, a passed level's initializer and a block a closure
stub calls have it moved to their own word, and a return goes to what the word
holds. On x86_64 the stack pointer stands at the frame's *extent*, the last word
of its registers, its slots and the arguments of its calls, wherever the frame's
code runs but between a call and its return -- but in a frame the run loop
pushed, at the activation stack's top until its first call -- so that nothing
the operating system writes below it reaches a word of the frame. A return on
x86_64 first puts the stack pointer at the frame's word and then executes `ret`,
so from there until the entry's code stands on the thread's stack again, or the
caller's at its own extent, the frame lies past the stack pointer but for its
arguments, and the operating system may write over it: whatever the return needs
of the frame, the divorce of a reified one among it, comes before
([`vm.machine.returned-frame-never-read`](#r-vm.machine.returned-frame-never-read)).
So the exit's walk, the cut and the lookup by return address read one word per
compiled frame, at a place its register 0 and its argument count give.

Protects: [`runtime.unwind`](runtime.md#r-runtime.unwind),
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return)

r[vm.machine.no-frame-below-stack-pointer]
On x86_64, where machine code stands on the activation stack, no word of a
frame that is read again lies below the stack pointer while an instruction of
machine code runs, since an exception, an asynchronous procedure call or a
signal may write there at any of them. That holds of frames Rust writes for the
code too, from the moment the leaf that writes them answers until the thread's
own stack is loaded:

- The exit stub loads the thread's stack before its first leaf and stays on it,
  so that the callee a leaf there pushes for the interpreter, and the frames an
  exit rebuilds, which may end past the extent of the frame they come from, lie
  below no stack pointer of the code's.
- A leaf that pushes an activation while a call of the code's is under way, as
  for a row that runs a block or sends a message, has the code go on past that
  activation: the stack pointer stands in the first word past the stack's top,
  which holds the call's return address until the exit stub has taken it.

What lies below is never read: the words of a caller past the slots of its call,
which its callee's frame takes, and those of a frame that returned
([`vm.machine.returned-frame-never-read`](#r-vm.machine.returned-frame-never-read)).
On AArch64 the stack pointer never leaves the thread's stack.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.message-send`](runtime.md#r-runtime.message-send),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.returned-frame-never-read]
Nothing reads a word of a frame's header, registers or raw area once machine
code has returned from the frame. Its caller's code takes the value from a
register and reads only its own frame, whose live words all lie before the
returned one's; and the run loop, which pops a frame it entered machine code at,
takes the frame's caller, its continuation, the count of its arguments and
whether it counts from what it noted before the entry. While machine code runs,
only one of these changes, the continuation, which the budget's leaf wraps to
withhold an arming, and that leaf writes the note with it. A reified frame is
divorced before its return, but for one the run loop entered in a copy that
tests for no object, whose object it ends from the header it took
([`vm.machine.taken-over-header`](#r-vm.machine.taken-over-header)). An
exception, an asynchronous procedure call or a signal that arrives between the
return and the entry's end may so write over the frame, past the arguments.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.unwind`](runtime.md#r-runtime.unwind)

r[vm.machine.zero-words-above-outermost-frame]
Eight committed words lie between the activation stack's position 0 and
the end of its reservation. No position names them, nothing writes them,
and they stay 0 from the first frame's push on, however far the stack
grows and is given back. A sampling profiler that finds no unwind data
for machine code and takes one word of the stack after another for a
return address, none of them an address of code with unwind data, ends
there, at an address of 0, rather than read past the reservation and end
the process.

Protects: [`runtime.send`](runtime.md#r-runtime.send)

r[vm.machine.cut-pops-as-returns-pop]
Machine code's non-local return changes nothing before it has found the
home among the compiled frames of the current stretch; it declines,
leaving the return to the one unwinder, while a step is in progress, an
expression is evaluated or a method breakpoint is set, each of which hears of
every frame an unwind pops, and for a body that is no block's, a
block that is the entry frame, a home not running, suspended or below
the entry frame, an unwind marker's activation between, a return address into a
stub before the home but the return stub, whose record names the caller, a
frame, the home included, whose record names an object made while it stood or
registers kept past its return, and a home that catches no return; found, it
pops each frame as its return pops it, divorcing a reified one where its own
body stands, taking its count off with that of every inlined scope it stands for
and dropping its record where it was to leave its code, and runs no Newspeak
code, never collects and never pushes.

Protects:
[`semantics.block.non-local-return`](language/semantics.md#r-semantics.block.non-local-return),
[`semantics.block.cannot-return`](language/semantics.md#r-semantics.block.cannot-return),
[`semantics.exception.ensure`](language/semantics.md#r-semantics.exception.ensure),
[`runtime.unwind`](runtime.md#r-runtime.unwind),
[`runtime.depth-limit`](runtime.md#r-runtime.depth-limit)

r[vm.machine.application-id-table]
A row of the application id table, by which machine code reads an
application's slot base and instance header, is written when its
application is registered, set to the id that names no application when
a full collection reclaims it, and never otherwise changes -- an edit
makes a new application -- its header word 0 wherever the allocation
would make no ordinary instance, and its display's entries past its
application's own depth 0, as every word of a vacant row is, so that the
level check's one load at a level's depth never matches a shallower
receiver; an index past the rows recorded or a
word that is no small integer names no application and goes to a leaf
that decides.

Protects: [`runtime.slot.read`](runtime.md#r-runtime.slot.read),
[`runtime.slot.write`](runtime.md#r-runtime.slot.write),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate),
[`semantics.value.conditions`](language/semantics.md#r-semantics.value.conditions)

r[vm.machine.bounds-lowered-before-decommit]
Before any page of a reservation beside the object space is given back,
every bound machine code compares against there -- the activation
stack's ordinary end, the machine entry rows, the application id rows --
is lowered, so machine code reads only committed memory; a page
committed again is written before it is read, the stack shrinks only
between entries, and no code runs from a code-zone page given back
before an install writes it again.

Protects: [`runtime.depth-limit`](runtime.md#r-runtime.depth-limit),
[`runtime.send`](runtime.md#r-runtime.send),
[`semantics.block.closure`](language/semantics.md#r-semantics.block.closure)

r[vm.machine.code-holds-no-handle]
Machine code holds no handle -- a literal object is loaded through the
heap's tables -- and no absolute address of its own: stubs and leaves
are reached through the entry block, callees through cells, a body's
data words relative to its own instructions; so no collection patches
code and a compaction moves a body unchanged.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`semantics.object`](language/semantics.md#r-semantics.object)

r[vm.machine.tracing-changes-nothing]
Recording a trace event or a listing inside a leaf only queues it, and
counting the profile inside a leaf, at an exit or in the interpreter's
counting run loop only adds to a table Rust alone writes, reading the
run's state without changing it; none of them requests a safepoint,
polls, compiles, writes a cache or calls host code; delivery to the
host's sink happens only outside machine code, and annotating a compile
for a listing emits no byte, so machine code and the run are the same
with and without tracing, the profile and printing. The counting
leaves are a second table of leaves an entry hands machine code while
the profile counts, each counting around a call of the plain leaf --
the miss leaf a copy of its own -- so that no plain leaf holds anything
of the profile; the counting run
loop is the program's own loop instantiated a second time, chosen once
a host run; an expression the debugger evaluates, checked or not, counts
nothing, a checked one running in the checked loop.

Protects: [`runtime.send`](runtime.md#r-runtime.send),
[`runtime.memory.weak`](runtime.md#r-runtime.memory.weak),
[`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror)

## The VM mirror

r[vm.mirror.binding-only-in-shipped-resolution]
Only the resolution made for the shipped core library's source records
the binding that marks a send to the VM mirror, and only such a send
compiles to the mirror-send instruction; a program's module, the project
manifest, every edit an install compiles and every resolution for an
editor are resolved the ordinary way, so copying shipped text yields an
ordinary send to whatever that module's own slot holds.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.reflection.mirrors`](language/semantics.md#r-semantics.reflection.mirrors),
[`image.verify.mirror`](image-format.md#r-image.verify.mirror)

r[vm.mirror.shipped-text-by-exact-copy]
Text is compiled with the shipped resolution only when it is byte for
byte one of the binary's own shipped texts, and then the binary's own
text is what compiles; no text a user writes, even one byte away from a
shipped text, is resolved as shipped code.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`image.verify.mirror`](image-format.md#r-image.verify.mirror)

r[vm.mirror.shipped-mixins-never-edited]
The VM mirror's class and method table are built once at bootstrap and
never change, and every edit of a shipped mixin is refused, in the
reflective builder and again in the runtime, an edit being resolved
without the mirror-send binding; so a mirror send bound to its row, a
primitive method's row and a sent mirror send always run the same leaf,
and no edit records a binding that grants the mirror's leaves.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.reflection.mirrors`](language/semantics.md#r-semantics.reflection.mirrors),
[`runtime.install`](runtime.md#r-runtime.install)

r[vm.mirror.forward-refuses-shipped]
The bulk forward refuses, on either side, anything but an ordinary
fixed-pointer instance of a class that is no builtin and whose mixin is
not shipped, and every value the mirrors withhold -- the VM mirror and
the shipped module instances among them -- so a forward never puts the
mirror where a program reaches it nor changes an object whose layout the
runtime reads natively.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`runtime.forward-identity`](runtime.md#r-runtime.forward-identity)

r[vm.mirror.slot-checked-before-recording]
The mirror slot of the kernel root and of every shipped module given the
mirror is checked -- immutable, eager, holding the mirror -- before the
module's instance is recorded, at boot, on first demand or by the
loader, so an instance that fails the check is never recorded and every
object whose code sends to the mirror is one whose slot was checked.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror)

r[vm.mirror.one-instance-per-shipped-module]
Each shipped module has exactly one recorded instance in the shipped
world, the same object on every request; nothing is recorded before its
factory answered -- a demand interrupted by the depth limit records
nothing and the next demand instantiates the pending class again -- and
only an instance of the pending root class is recorded.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.program.platform`](language/semantics.md#r-semantics.program.platform),
[`image.load.shipped-world`](image-format.md#r-image.load.shipped-world)

r[vm.mirror.root-instance-unreachable]
No program reaches a shipped module's root instance or root class, nor
the mirror: the facets' class accessors answer nested classes only, no
code whose receiver is a root instance sends it a message it may not
understand, and neither the mirror nor the kernel instance is ever the
argument of a send to a receiver that may not understand it, because the
resulting does-not-understand hands its receiver and arguments to
whoever catches it.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.program.platform`](language/semantics.md#r-semantics.program.platform),
[`semantics.send.does-not-understand`](language/semantics.md#r-semantics.send.does-not-understand)

r[vm.mirror.facet-classes-private]
A shipped module that programs receive only as a restricted facet keeps
every nested class carrying the module's full authority private: no lazy
slot, class accessor or class of any object it hands out makes such a
class reachable, since a class object carries its enclosing object's
authority.

Protects:
[`semantics.program.platform`](language/semantics.md#r-semantics.program.platform),
[`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror)

r[vm.mirror.class-unnameable]
No program can name the VM mirror's class or `Top`: `Object` declares no
accessor for either, and the mirror's class has no declaration and so no
shipped name an image could carry.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.builtin-names`](language/semantics.md#r-semantics.builtin-names)

r[vm.mirror.not-instantiable]
The allocation of a factory body, which a program's send and a host's
instantiation both run, refuses the VM mirror's class, so there is
exactly one mirror; the refusal carries nil rather than the class, and
machine code's inline instantiation sends every builtin's own instances
through that allocation.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`runtime.instantiate`](runtime.md#r-runtime.instantiate)

r[vm.mirror.no-wire-tag]
The instruction that runs a leaf with no lookup has no wire tag, so no
image decodes into one; the embedded shipped code carries it in a codec
of its own that only the boot reaches with the binary's own bytes.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`bytecode.verify.tags`](bytecode.md#r-bytecode.verify.tags),
[`bytecode.wire.tags`](bytecode.md#r-bytecode.wire.tags)

r[vm.mirror.shipped-source-only-fast-paths]
Only a method of the shipped core library's source carries a fast path
-- a mirror row, a builtin class accessor, a quick method -- because
recognition runs only under the shipped resolution and the accessor form
can be written only by the kernel; every other method, and every method
decoded from an image, carries none, so a program never gains a method
that runs a leaf without an activation.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`image.untrusted`](image-format.md#r-image.untrusted)

r[vm.mirror.debugger-acts-in-program-frames]
Evaluating, setting a variable, restarting and forcing a return are
refused in a frame whose body belongs to a shipped module, decided from
its declaration's module before anything is compiled or begun; an
evaluated expression obeys access control as the frame's method does.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.access.private`](language/semantics.md#r-semantics.access.private),
[`semantics.access.protected`](language/semantics.md#r-semantics.access.protected)

r[vm.mirror.debugger-withholds-shipped-values]
A value whose way to the debugger passed through a shipped activation or
a field a shipped mixin declares, every value the shipped world
withholds (the mirror, its class and metaclass, every recorded shipped
module instance), every frame object and a closure of a shipped body are
withheld, a child inheriting it, and a withheld value is never marked,
named in an expression nor forced as a frame's return.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.gap.reflection.activation`](language/semantics.md#r-semantics.gap.reflection.activation)

r[vm.mirror.mirrors-withhold-shipped-values]
No mirror hands out a value it reached through a shipped level: a mirror
reads a value only through a level whose mixin is not shipped, a class
mirror reached by navigation holds the way to its class and never the
class, and the leaves that answer a slot's value or an enclosing object
refuse the mirror and every recorded shipped module instance whatever
the level.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.reflection.mirrors`](language/semantics.md#r-semantics.reflection.mirrors)

r[vm.mirror.shipped-decided-by-root]
Whether a module, a body or a value is shipped -- for withholding,
refusals and filters -- is decided by its module's root mixin's shipped
flag, never by its id or name, and a program's module declaring an id
under the reserved namespace, or given one, is refused before anything
runs.

Protects: [`runtime.vm-mirror`](runtime.md#r-runtime.vm-mirror),
[`semantics.module.identity`](language/semantics.md#r-semantics.module.identity),
[`image.verify.module-identity`](image-format.md#r-image.verify.module-identity)

r[vm.mirror.effect-classified]
Every mirror row has one effect class -- pure, heap read, heap write,
control, reflective, input, output or resource -- which says the most
its leaf may do, and a heap-write row says whether it writes only the
objects it allocates, its subject or an identity hash; a send to the
mirror object that names a row has that row's class. Only an input row
answers a value taken from outside the virtual machine -- the host's
clock, whether the operating system grants memory; every other row
answers a function of the program's state or, for the two rows through
which the handler search reports to an attached debugger, what that
debugger decides. Only an output row sends a value out of the virtual
machine.

Protects: [`vm.machine.stub-acts-as-interpreter`](#r-vm.machine.stub-acts-as-interpreter)

## The image loader

r[vm.image.nothing-collects-while-placeholders]
A load allocates nothing in the object space while it reads up to the
graph, builds every shipped object the image names before one tenure
between two entries, allocates nothing between that tenure and the graph
pass, and the graph pass allocates every placeholder old and never polls
a safepoint; so nothing collects or moves while placeholders exist, and
every word a fill stores names an old object and needs no barrier.

Protects: [`image.bound.sizing`](image-format.md#r-image.bound.sizing),
[`image.bound.linear`](image-format.md#r-image.bound.linear),
[`image.untrusted`](image-format.md#r-image.untrusted),
[`image.load.shipped-world`](image-format.md#r-image.load.shipped-world)

r[vm.image.code-runs-after-stamping]
A frame record's body is filled only after the applications are rebuilt
and every decoded object's header is stamped, and decoded code runs only
after every structural pass -- the code table, the mixins, the graph,
the program instances -- has verified it.

Protects: [`image.load`](image-format.md#r-image.load),
[`image.run`](image-format.md#r-image.run),
[`image.verify.frames`](image-format.md#r-image.verify.frames),
[`runtime.send`](runtime.md#r-runtime.send)

## Detectors

What finds the breach of a rule beside its tests: each stress mode, each
stress run -- several modes the stress gate runs the suite under at once
-- that finds what none of its modes finds alone, each check a debug
build makes, and each check the compiler of the implementation's
language makes, with the rules whose breach it finds.

A paced stress mode acts at the safepoints its schedule picks. MOVE_OBJECTS,
COLLECT_HEAP and COLLECT_NURSERY share one schedule where two or three
of them are on, and at each of its firings one of them acts, drawn, so
that no collection empties the nursery at the safepoint a scavenge is
there to check. The waits between a schedule's firings are its
pacing's. With a seed, each wait above the pacing's floor is drawn
between half and one and a half times as long; under thin pacing, each
past the first 2,000 firings is drawn 1 to 31 times as long; under both,
the two multiply. Every draw repeats with the seed it is made from. A mode
a test switches on for one interpreter is timed by its pacing alone.

```spec-table vm-detectors
| Detector | Kind | What it checks | Rules |
|---|---|---|---|
| MOVE_OBJECTS | stress | At the safepoints its schedule picks, shifts every object of the space by a varied offset and advances the move epoch, so a handle or stored word not rewritten names the old place and a debug build's epoch check refuses it where it is next used. | `vm.heap.collection-only-at-safepoint`, `vm.heap.roots-complete`, `vm.heap.format-decides-pointer-words`, `vm.heap.non-pointer-words-untraced`, `vm.heap.remembered-set-exact`, `vm.heap.symbol-canonical`, `vm.heap.reified-mixin-canonical`, `vm.heap.every-mover-realigns`, `vm.heap.bump-limit-within-committed`, `vm.heap.identity-hash-moves-with-object`, `vm.handle.nothing-carried-across-safepoint`, `vm.handle.host-holds-only-roots`, `vm.handle.stored-only-when-current`, `vm.handle.only-where-rewritable`, `vm.activation.frame-words-tagged`, `vm.activation.marriage`, `vm.compiler.code-holds-no-handle`, `vm.dispatch.caches-hold-no-handle`, `vm.machine.registers-held-between-frame-nodes`, `vm.machine.class-words-rewritten`, `vm.machine.code-holds-no-handle`, `vm.machine.standing-frames`, `vm.machine.standing-registers-traced` |
| CLEAR_CACHES | stress | Vacates every inline cache, cell and verified slot-level pair at every safepoint, so every send fills afresh and a fill, transition or hit that departs from the lookup's answer changes an outcome the suite pins. | `vm.activation.unwind-marker-from-code`, `vm.dispatch.cache-records-lookup`, `vm.dispatch.key-covers-every-dependency`, `vm.dispatch.guard-names-dependency`, `vm.dispatch.privacy-decided-once-per-site`, `vm.dispatch.slot-guard-checked`, `vm.machine.cells-follow-entries`, `vm.machine.stub-acts-as-interpreter` |
| COLLECT_HEAP | stress | Runs a full collection -- marking, weak settling, id reclaim, compaction, site-range slide -- at the safepoints its schedule picks, so a root, id or base a collection misses is lost, minted again or left stale under a pinned outcome. | `vm.heap.collection-only-at-safepoint`, `vm.heap.roots-complete`, `vm.heap.mark-bit-clear-outside-collection`, `vm.heap.forwarding-table-exact`, `vm.heap.resolved-future-replaced-in-fields`, `vm.heap.resolved-future-judged-by-value`, `vm.heap.id-reclaimed-only-when-unnamed`, `vm.heap.weak-settled-before-compaction`, `vm.heap.symbol-canonical`, `vm.heap.reified-mixin-canonical`, `vm.heap.identity-hash-moves-with-object`, `vm.handle.nothing-carried-across-safepoint`, `vm.handle.stored-only-when-current`, `vm.activation.frame-words-tagged`, `vm.activation.dead-registers-nilled`, `vm.activation.top-at-window-end`, `vm.activation.marriage`, `vm.compiler.code-id-cache-current`, `vm.compiler.patch-kept-with-its-body`, `vm.dispatch.freed-ids-scrubbed`, `vm.dispatch.application-cache-key`, `vm.dispatch.family-range-own`, `vm.dispatch.slide-rewrites-every-base`, `vm.machine.back-into-optimized-code`, `vm.machine.code-ids-kept-with-code`, `vm.machine.budget-words-name-own-row`, `vm.machine.cell-addresses-fixed`, `vm.machine.class-words-rewritten`, `vm.machine.zone-keeps-no-body-alive`, `vm.machine.moved-base-rewrites-code`, `vm.machine.code-ids-read-from-sites`, `vm.machine.machine-entry-rows`, `vm.machine.application-id-table`, `vm.machine.bounds-lowered-before-decommit`, `vm.machine.standing-frames`, `vm.machine.standing-registers-traced`, `vm.heap.shared-registers-traced-through-closures` |
| COLLECT_NURSERY | stress | Verifies the remembered set against every old object, then scavenges, at the safepoints its schedule picks, so a store that bypassed the barrier is reported and a young object reached only through it is lost. | `vm.heap.collection-only-at-safepoint`, `vm.heap.roots-complete`, `vm.heap.format-decides-pointer-words`, `vm.heap.resolved-future-judged-by-value`, `vm.heap.barrier`, `vm.heap.frame-copies-remembered`, `vm.heap.old-allocations-born-remembered`, `vm.heap.remembered-set-exact`, `vm.heap.no-forwarder-reached`, `vm.heap.bulk-forward-atomic`, `vm.heap.weak-settled-before-nursery-vacated`, `vm.heap.symbol-canonical`, `vm.heap.identity-hash-moves-with-object`, `vm.handle.nothing-carried-across-safepoint`, `vm.handle.stored-only-when-current`, `vm.activation.frame-words-tagged`, `vm.activation.dead-registers-nilled`, `vm.activation.top-at-window-end`, `vm.machine.baseline-frame-current`, `vm.machine.class-words-rewritten`, `vm.machine.outer-local-at-its-frame`, `vm.machine.allocation-as-interpreter`, `vm.machine.standing-frames`, `vm.machine.standing-registers-traced` |
| WIDEN_INSTRUCTIONS | stress | Builds every instruction in its wide form, so the whole suite runs the wide arm, the four wide send forms and the reach derived for them. | `vm.activation.outer-reach` |
| SUSPEND_FRAMES | stress | Suspends every activation of the run at the safepoints its schedule picks and resumes the top one, so every program runs on from suspended frames as a deoptimized one will. | `vm.heap.roots-complete`, `vm.heap.id-reclaimed-only-when-unnamed`, `vm.heap.frame-copies-remembered`, `vm.activation.depth-count-exact`, `vm.activation.no-suspension-outlives-run`, `vm.activation.marriage`, `vm.activation.frame-object-full-register-file`, `vm.activation.suspension-copies-registers`, `vm.activation.resume-derives-state`, `vm.activation.sender-walks-reach-suspended`, `vm.activation.program-counter-before-observation`, `vm.machine.back-into-optimized-code` |
| COMPILE_EARLY | stress | Compiles every body at its first entry and enters its machine code at every push, even code that exits at once, so the entry, the stubs, the exit and the resumption run under every golden. | `vm.dispatch.key-covers-every-dependency`, `vm.dispatch.unguarded-sends-receiver-independent`, `vm.dispatch.exception-reports-change-nothing`, `vm.machine.observers-after-exit`, `vm.machine.call-writes-receiver-and-class`, `vm.machine.fallback-closure-as-interpreter`, `vm.machine.depth-count-agrees`, `vm.machine.on-stack-replacement-at-loops`, `vm.machine.decline-before-write`, `vm.machine.leaf-contract`, `vm.machine.own-slot-access-guarded`, `vm.machine.cells-follow-entries`, `vm.machine.stub-acts-as-interpreter`, `vm.machine.block-frame-room`, `vm.machine.outer-local-at-its-frame`, `vm.machine.cut-pops-as-returns-pop`, `vm.machine.application-id-table`, `vm.machine.row-stub-as-leaf` |
| EXIT_LOOPS | stress | Makes every poll in machine code -- every backward jump it takes -- take its exit as if a safepoint that takes one were requested, so machine code hands its frames to the interpreter far more often than a run does. | `vm.activation.program-counter-before-observation`, `vm.activation.reexecuted-instruction-wrote-nothing`, `vm.dispatch.declining-leaf-changes-nothing`, `vm.machine.observers-after-exit`, `vm.machine.baseline-frame-current`, `vm.machine.exited-frame-returns-through-loop`, `vm.machine.decline-before-write`, `vm.machine.switch-is-safepoint`, `vm.machine.frame-records-kind`, `vm.machine.safepoint-request-bits` |
| COMPACT_CODE | stress | Compacts the code zone at the safepoints its schedule picks, freeing every body no activation runs, so every program runs with its bodies freed, compiled again and moved, those its frames stand in among them. | `vm.machine.back-into-optimized-code`, `vm.machine.reify-only-in-twin`, `vm.machine.dispatching-rows`, `vm.machine.code-ids-kept-with-code`, `vm.machine.cells-follow-entries`, `vm.machine.zone-keeps-no-body-alive`, `vm.machine.no-return-address-at-safepoint`, `vm.machine.zone-compacted-at-safepoint`, `vm.machine.compaction-remaps-every-holder`, `vm.machine.frame-names-body-by-code`, `vm.machine.code-ids-read-from-sites`, `vm.machine.machine-entry-rows`, `vm.machine.bounds-lowered-before-decommit`, `vm.machine.code-holds-no-handle`, `vm.machine.standing-frames` |
| OPTIMIZE_EARLY | stress | Arms every body's optimization budget at 0, so its first spend requests an optimized copy the next safepoint compiles and installs. | `vm.compiler.mixin-relative-slot-index`, `vm.machine.depth-count-agrees`, `vm.machine.entered-only-at-entries`, `vm.machine.feedback-decides-layout`, `vm.machine.copy-per-receiver-and-level`, `vm.machine.code-ids-kept-with-code`, `vm.machine.observed-never-inlined`, `vm.machine.fallback-closure-as-interpreter`, `vm.machine.budget-words-name-own-row`, `vm.machine.float-rows-as-leaf`, `vm.machine.row-stub-as-leaf` |
| FORCE_DEOPTS | stress | Implies OPTIMIZE_EARLY; optimized code leaves at every n-th interrupt point it passes, n drawn afresh at every safepoint from a fixed rotation, so every interrupt point's description is used. | `vm.activation.reexecuted-instruction-wrote-nothing`, `vm.machine.observers-after-exit`, `vm.machine.optimized-frame-is-interpreters`, `vm.machine.inlined-scope-current-class`, `vm.machine.inlined-callee-ends-sender-bindings`, `vm.machine.exit-writes-every-scope`, `vm.machine.eliminated-block-made-once`, `vm.machine.entered-only-at-entries`, `vm.machine.scope-resumes-at-boundary`, `vm.machine.feedback-decides-layout`, `vm.machine.raw-area` |
| DISCARD_OPTIMIZED | stress | Implies OPTIMIZE_EARLY; after a fixed number of interrupt points optimized code leaves for a safepoint that frees every copy, so copies are freed while frames stand in them and bodies are optimized afresh. | `vm.compiler.mixin-relative-slot-index`, `vm.machine.copy-per-receiver-and-level`, `vm.machine.unguarded-slot-reads-verified`, `vm.machine.stale-copies-freed`, `vm.machine.own-slot-access-guarded`, `vm.machine.code-ids-kept-with-code`, `vm.machine.leaving-frames` |
| PAUSE_DEBUGGER | stress | Stops the run as for a debugger's pause at the safepoints its schedule picks, reads the whole stack and every value one level deep, evaluates in the top frame, and continues. | `vm.heap.stop-runs-no-code`, `vm.handle.debugger-holds-no-bare-handle`, `vm.activation.debugger-reads-no-dead-register`, `vm.activation.evaluation-above-every-window`, `vm.compiler.debug-tables-describe-their-body`, `vm.machine.observers-after-exit`, `vm.machine.written-frame-goes-on-interpreted`, `vm.machine.safepoint-request-bits`, `vm.machine.no-return-address-at-safepoint` |
| PATCH_STATEMENTS | stress | At every safepoint patches every statement start of each running body not yet patched with a breakpoint that never stops, so every golden runs through the breakpoint arm and patched bodies. | `vm.compiler.patched-slot-runs-original-once`, `vm.compiler.patch-kept-with-its-body`, `vm.compiler.slot-readers-see-original`, `vm.dispatch.method-never-changed-in-place` |
| STEP_DEBUGGER | stress | At the safepoints its schedule picks, stops the run and takes a burst of steps into, over and out, reading the stack at every stop. | `vm.heap.stop-runs-no-code`, `vm.handle.debugger-holds-no-bare-handle`, `vm.activation.debugger-reads-no-dead-register`, `vm.activation.rewound-push-ran-nothing`, `vm.compiler.patched-slot-runs-original-once`, `vm.machine.safepoint-request-bits` |
| REENTER_LOOPS | stress | Implies OPTIMIZE_EARLY; keeps the budget of every body with an optimized copy installed armed at 0, and every run-out leaves for the interpreter, so that every backward jump a frame of such a body or of a body a caller's copy inlined makes tries the switch into the copy at the poll of its loop's head, its facts checked against the frames. | `vm.machine.switch-into-optimized-code`, `vm.machine.entered-only-at-entries`, `vm.machine.registers-held-between-frame-nodes` |
| LEAVE_CALLERS | stress | Implies OPTIMIZE_EARLY; at the safepoints its schedule picks, every frame of optimized code that stands, but the innermost, is recorded to leave its code once its callee returns, as one of a copy given up is, so every program returns into the return stub. | `vm.machine.leaving-frames`, `vm.machine.standing-frames`, `vm.machine.cut-pops-as-returns-pop`, `vm.machine.exited-frame-returns-through-loop`, `vm.machine.optimized-frame-is-interpreters` |
| INTERPRET_CALLEES | stress | Implies OPTIMIZE_EARLY; every method, block, factory, initializer and future's computation that optimized code calls runs in the interpreter, even one with machine code, so every caller in optimized code stands below an interpreted callee and is returned into; about half the cells hand their callee over, for callers in baseline code too, and the sends of the others are decided. | `vm.machine.interpreted-callee`, `vm.machine.standing-frames`, `vm.machine.exited-frame-returns-through-loop`, `vm.machine.observers-after-exit`, `vm.machine.depth-count-agrees` |
| VERIFY_CACHES | stress | After every install's commit, checks that every cache entry, polymorphic slot, global entry and verified pair equals a fresh lookup for its key, and that every cell copies its entry, and panics on a difference. A lexical site's non-private entry, whose key does not name N, is looked up without N's private member, which the global entry of the same send is checked with; megamorphic sites, sites of loose ranges and entries whose key no live object has are skipped. | `vm.dispatch.cache-records-lookup`, `vm.dispatch.invalidation-after-change`, `vm.machine.cells-follow-entries` |
| moving-code | stress | Objects, code and optimized copies moved and given up under one another: compactions move the code of frames whose copies are given up at the same safepoint or stand given up already, so an address a compaction or a leaving frame keeps in a second place is used stale. | `vm.machine.compaction-remaps-every-holder`, `vm.machine.standing-frames`, `vm.machine.leaving-frames` |
| dead-register poison | debug | A push hands out and a pop gives back dead registers holding the word a trace writes into a register the frame needs no more, one no value can be, and an instruction's read of that word, a block's of a frame object's register included, aborts. | `vm.activation.dead-registers-nilled`, `vm.activation.top-at-window-end`, `vm.activation.program-counter-before-observation`, `vm.activation.debugger-reads-no-dead-register`, `vm.compiler.register-effects-declared`, `vm.heap.shared-registers-traced-through-closures` |
| leftover check of both lowerings | debug | Both lowerings assert on every body they emit that no instruction reads a register the leftover analysis taints and that every register above a send's slots is dead. | `vm.activation.dead-registers-nilled`, `vm.compiler.argument-slots-top-live-registers`, `vm.compiler.register-effects-declared` |
| activation generation | debug | An activation handle and a register base carry the generation of the frame they were minted for, in its flags word; every access checks it, and checks the index against the top, the frame's window and its header. | `vm.handle.space-relative`, `vm.handle.activation-never-stored`, `vm.activation.register-in-window`, `vm.activation.unwind-target-is-frame` |
| origin guard and move epoch | debug | Every handle carries the heap that minted it and the move epoch it was minted in; storing, comparing or reading one of another heap or an older epoch aborts. | `vm.heap.collection-only-at-safepoint`, `vm.handle.nothing-carried-across-safepoint`, `vm.handle.space-relative`, `vm.handle.stored-only-when-current`, `vm.handle.only-where-rewritable`, `vm.handle.debugger-holds-no-bare-handle` |
| vacated nursery poison | debug | A scavenge fills the nursery space it vacated with poison, so a word left naming it reads poison where it is next used. | `vm.heap.barrier`, `vm.heap.no-forwarder-reached`, `vm.heap.weak-settled-before-compaction`, `vm.heap.weak-settled-before-nursery-vacated`, `vm.machine.allocation-as-interpreter` |
| host entry checks | debug | The host entry asserts that the run loop is not already running, that the activation stack is as deep as it found it, that no suspension row is left and that no nested class's creation mark is outstanding. | `vm.heap.no-native-frame-below-safepoint`, `vm.activation.run-balanced`, `vm.activation.no-suspension-outlives-run`, `vm.activation.abandoned-continuation-undone` |
| class chain check | debug | Every class object an allocator makes, the kernel phase fills, an install re-applies or re-parents or the decoder fills, and every class object a host sets an application on, is checked to have its superclass among the class objects of its application's superclass, and none where the application has no superclass; a host's superclass setter alone is not checked, since the kernel phase and an install check the pair once they applied over it. | `vm.dispatch.class-chain-is-application-chain` |
| mark bit check | debug | Every marking begins by checking that no object carries the mark bit. | `vm.heap.mark-bit-clear-outside-collection` |
| forwarded survivor check | debug | Every handle a compaction forwards is checked to name a survivor. | `vm.heap.forwarding-table-exact` |
| occupied-range check of marking | debug | Marking refuses every word it follows, and the clearing of weak slots every word it keeps, that names an offset outside the space's occupied ranges, so a stale or stray word is reported where it is first followed, not where it is next used. | `vm.heap.barrier`, `vm.heap.forwarding-table-exact`, `vm.handle.stored-only-when-current` |
| block bound check | debug | Every object access through a handle checks the header -- refusing a forwarded or free format -- and that the index ends where the header's word count says. | `vm.heap.no-forwarder-reached`, `vm.heap.objects-never-grow`, `vm.heap.access-within-object` |
| old fill check | debug | The image decoder checks at every placeholder fill that the stored word names an old object. | `vm.heap.old-allocations-born-remembered`, `vm.image.nothing-collects-while-placeholders` |
| weak store check | debug | Every store of a `WeakArray`'s element and of an ephemeron's key asserts that what it stores is nil or no value, a resolved future judged by its value, and the bulk forward asserts of each pair that the new object is no value where the old one is none. | `vm.heap.weak-words-hold-no-value` |
| new object poison check | debug | No word of a newly allocated closure, frame or boxed float may still be the nursery's poison when it is first read. | `vm.heap.allocation-initialized-before-read` |
| precomputed guard check | debug | Each precomputed allocation header's guard is compared with the one a lookup of the object's class answers, and an instance header's under-construction mark with whether its class inherits from `Value`; setting the mark asserts the object is an ordinary instance. | `vm.heap.precomputed-header-matches`, `vm.heap.under-construction-only-on-value-instances` |
| dispatch id recomputation | debug | Every read of an object's dispatch id recomputes it from the object's class and asserts that the header agrees. | `vm.dispatch.header-guard-stamped`, `vm.dispatch.reserved-guards`, `vm.image.code-runs-after-stamping` |
| install prediction check | debug | After every install's commit has re-applied its class objects, each one's chain -- every level's key, mixin and enclosing object -- its declaration scope and its application's value facts are compared with the prediction made before the commit, and the value predicate's view of the prediction with the heap's. | `vm.heap.install-prediction-matches-commit` |
| level facts check | debug | Registering an application checks its level facts and application row against its mixin. | `vm.dispatch.level-facts-agree`, `vm.machine.application-id-table` |
| byte array alignment check | debug | Every reader of a byte array's data asserts the data begin at the block's 32-byte alignment. | `vm.heap.every-mover-realigns` |
| immediate integer range check | debug | Making an immediate integer asserts that the integer fits the small-integer range. | `vm.heap.number-one-representation` |
| metaclass check | debug | Attaching a metaclass asserts that a metaclass itself gets none. | `vm.heap.class-word-is-metaclass` |
| declaration code check | debug | Every lexical send asserts that its code's declaration-code mark agrees with the frame's captured chain. | `vm.dispatch.lexical-origin-from-code` |
| read-only local assertions | debug | The lowering of an assignment asserts that its target is not one of the read-only locals, and the reference lowering's shape check holds the oracle's form. | `vm.compiler.value-register`, `vm.compiler.read-only-locals`, `vm.compiler.simultaneous-temporary-writable` |
| code id cache check | debug | A hit of a body's code id cache asserts that it names the body's own row. | `vm.compiler.code-id-cache-current` |
| dependency index check | debug | Every install's invalidation of optimized copies checks that the list per application of the copies depending on it holds exactly the installed copies, each under exactly the applications its key and its recorded dependencies name. | `vm.machine.stale-copies-freed` |
| cell verification | debug | Every cell is compared with its entry, whole, after every compaction of the code zone and at every COLLECT_NURSERY scavenge. | `vm.dispatch.reserved-guards`, `vm.machine.cells-follow-entries`, `vm.machine.cell-addresses-fixed`, `vm.machine.compaction-remaps-every-holder` |
| machine entry row check | debug | A machine entry row whose bit is set must be current when recorded, and every row is checked after a compaction. | `vm.machine.compaction-remaps-every-holder`, `vm.machine.machine-entry-rows` |
| dispatching row check | debug | Every dispatching row is checked against the copies of its body after every compaction and slide, and after every full collection that a dispatching word names each block that holds rows. | `vm.machine.dispatching-rows` |
| dispatching word check | debug | Before rows are given back, every dispatching word is checked to name a block of an id the table holds. | `vm.machine.code-ids-kept-with-code` |
| copy body check | debug | The search for a frame's optimized copy that the switch at a loop's head, the marks a trap leaves on frames and the arming after an exit make asserts that the copy found was compiled from the frame's body. | `vm.machine.switch-into-optimized-code` |
| poll body check | debug | The install of an optimized copy checks that every body its polls' facts name by a code id is among those the copy keeps the ids of. | `vm.machine.code-ids-kept-with-code`, `vm.machine.zone-keeps-no-body-alive` |
| unlinked body check | debug | Every entry into machine code, collection and compaction checks that the frames were asked about every body unlinked before it, and every collection, compaction and slide that a frame stands in each body it leaves unlinked. | `vm.machine.code-ids-kept-with-code` |
| feedback place check | debug | After every slide, every body's code is searched, where the assembler placed an operation, for the instructions that name a feedback site, which must be exactly the places the body lists, and each is compared with the base and the site number it stands for. | `vm.machine.moved-base-rewrites-code` |
| twin pair check | debug | After every compaction and slide, every lean body and twin pair, every transfer word, and that no cell or row names a twin, are checked. | `vm.machine.reify-only-in-twin` |
| lean transfer check | debug | As lean code transfers its frame into the body's twin, it traps on a frame that is reified already. | `vm.machine.reify-only-in-twin` |
| machine return check | debug | Machine code traps before it returns from a frame that is still reified, whatever it returns into, but the stretch's entry frame in a copy that tests for no object, and the divorce of every frame the cut pops, the stretch's entry frame among them, asserts that the frame is unreified after it. | `vm.machine.reify-only-in-twin`, `vm.activation.divorce-on-pop` |
| returned frame overwriting | debug | After every return of machine code to Rust, before anything else is read, every word from the returned frame's return address on is written over with one that is no value, as far as the fault room reaches, on every architecture. | `vm.machine.returned-frame-never-read` |
| overwriting below the stack pointer | debug | Before every entry into machine code and after every leaf it calls, on an architecture whose calls push, the 512 words below the stack pointer the code goes on with are written over with one that is no value, where that stack pointer stands on the activation stack. | `vm.machine.no-frame-below-stack-pointer` |
| entered frame check | debug | At every exit from machine code, the caller, the continuation, the argument count and the counted mark noted of the entered frame before the entry are compared with its header's. | `vm.machine.returned-frame-never-read` |
| zero word check | debug | Every trace of the activation stack asserts that the words above the outermost frame are 0. | `vm.machine.zero-words-above-outermost-frame` |
| standing frame check | debug | Before a collection a stretch stands through, every word of an optimized frame that holds a tagged word at times and that no map names is written over with one that names no object. | `vm.machine.standing-frames` |
| standing name check | debug | After every full collection freed the ids nothing names, every code id, feedback base, guard and level the frames of a stretch that stands name is checked to name what it did when the frames were read. | `vm.machine.standing-frames`, `vm.machine.code-ids-kept-with-code`, `vm.heap.id-reclaimed-only-when-unnamed` |
| unread register overwriting | debug | Before a collection or a compaction a stretch stands through, every machine register the exit saved of which nothing says that the code goes on with it is written over with a word that is neither an address nor a tagged value, the float registers but where optimized code stopped in its middle. | `vm.machine.standing-registers-traced`, `vm.machine.compaction-remaps-every-holder` |
| held stretch check | debug | After every compaction, every frame an exit left standing is stepped through from its stretch's topmost: each address must be a call's in an installed body, and no record of a leaving frame may be left over. | `vm.machine.standing-frames`, `vm.machine.compaction-remaps-every-holder`, `vm.machine.leaving-frames` |
| taken header check | debug | At every take of a frame's header each word the code does not keep is written over with a word that is no number and no value, every read or write of a header in the stack from Rust is refused where the frame's was taken, whichever word it means, and so is every new handle of such a frame, no header may be left waiting once its frame's code has left it, and at every trace each header that waits must be a standing frame's. | `vm.machine.taken-over-header` |
| return address word check | debug | Every trace of the activation stack asserts that the word for its return address of each of the interpreter's frames is 0. | `vm.machine.no-return-address-at-safepoint` |
| entry block check | debug | At every return of a stretch to the run loop, no record of a leaving frame is left, and at every entry into machine code, every lasting word of the entry block is compared with what it names. | `vm.machine.entry-block-current`, `vm.machine.leaving-frames` |
| code address check | debug | Every trace of the activation stack refuses a word it reads as a value that names an address inside the code zone's range, unless its low bits are the tag of a number, which a program may have computed. | `vm.activation.frame-words-tagged`, `vm.machine.no-return-address-at-safepoint`, `vm.machine.return-address-slot` |
| frame extent check | debug | At every exit from machine code but a refused push's, on an architecture whose calls push, the stack pointer the code left with is compared with the extent its frame's layout gives. | `vm.machine.return-address-slot` |
| optimized code replay | debug | Every optimized body's allocation, its interrupt points' descriptions and every loop head's entry are replayed: each value is where the allocation, the code past a frame node and a description take it from, and each register's is the interpreter's. | `vm.machine.optimized-frame-is-interpreters`, `vm.machine.inlined-callee-ends-sender-bindings`, `vm.machine.back-into-optimized-code`, `vm.machine.scope-resumes-at-boundary`, `vm.machine.raw-area`, `vm.machine.float-shadow` |
| held register check | debug | Every temporary register optimized code uses is checked against the registers holding values, a leaf call against every general and float register holding a value across it, and the SSA graph is verified: every register a description may name is bound to the value each way in brings, no `Float64` stands in a graph said to hold none, no node that may define one in a graph built without one, and every cached word is its `Float64`'s; the replay finds nothing left in a machine register past a frame node, and the word of a register blocks share current at every point. | `vm.machine.float-shadow`, `vm.machine.registers-held-between-frame-nodes`, `vm.machine.float-free-graph`, `vm.machine.relied-on-float-stays` |
| eliminated block check | debug | A graph that reads an eliminated block from a frame node, return, operand or type-case is refused, and so is a site the graph builder sends at which the plan inlined a scope, and a graph whose reachable code makes other blocks of its own scope than it says. | `vm.machine.eliminated-block-made-once`, `vm.machine.reify-only-in-twin` |
| scope order check | debug | The exit's walk asserts that each scope's current class is computed before its header is written. | `vm.machine.inlined-scope-current-class` |
| zone entry check | debug | A compaction of the code zone asserts that no entry into machine code is in progress, and, where a stretch stands, that each of its return addresses and records names a call of a body of the zone. | `vm.machine.zone-compacted-at-safepoint` |
| kept evaluation check | debug | At a run's end it is asserted that no debugger evaluation kept with its raised depth limit outlives the run. | `vm.activation.evaluation-depth-bounded`, `vm.machine.safepoint-request-bits` |
| the brand's tests that must fail to compile | compiler | Three tests that must fail to compile, on entering the interpreter: a handle cannot leave its entry, be stored in a host's field, or be used by a host's send from inside an entry. | `vm.heap.collection-only-at-safepoint`, `vm.heap.no-native-frame-below-safepoint`, `vm.handle.nothing-carried-across-safepoint`, `vm.handle.host-holds-only-roots` |
| two handle types | compiler | The handle of a running activation and the handle of a frame object are distinct types, so storing the first where the second is taken does not compile. | `vm.handle.activation-never-stored`, `vm.activation.unwind-target-is-frame` |
| the exhaustive tracing declarations | compiler | Every implementation of tracing names every field and matches every variant without a wildcard, so a new field holding a handle must be decided. | `vm.heap.roots-complete` |
| exhaustive format match | compiler | The enumeration of an object's pointer words matches every format exhaustively, so a new format must declare its words. | `vm.heap.format-decides-pointer-words`, `vm.heap.non-pointer-words-untraced` |
| exhaustive reach matches | compiler | The outer reach of an instruction and of its eight-byte form are exhaustive matches, so a new instruction must answer its depth. | `vm.activation.outer-reach`, `vm.compiler.reach-derived-never-read` |
| exhaustive effect matches | compiler | An instruction's reads, write, jump target, fall-through, successors, argument slots and delivered message are exhaustive matches. | `vm.compiler.register-effects-declared` |
| non-zero handle type | compiler | A handle's offset is a non-zero integer type, so no handle can be 0. | `vm.handle.never-zero` |
| private value word | compiler | A value's word is private to its module and its kinds are matched exhaustively. | `vm.heap.value-tags` |
| exhaustive comparison of a body compiled again | compiler | The comparison of a body compiled again destructures every field of the body, so a new field must be compared. | `vm.compiler.debug-tables-describe-their-body` |
| exhaustive encoding of the embedded code | compiler | The embedded code's encoder destructures every type and matches every enumeration without a wildcard. | `vm.compiler.reach-derived-never-read` |
| breakpoint only a compact form | compiler | A breakpoint is a form of the eight-byte slot only, never an instruction, so the exhaustive matches over instructions never see one. | `vm.compiler.slot-readers-see-original` |
| leaf decisions on a future | compiler | Whether a leaf declines for a future is a match over every leaf by name. | `vm.dispatch.future-seen-through` |
| borrow-checked views | compiler | The object space and every reservation are lent as bounds-checked, borrow-checked slices, none outliving a change of what is accessible. | `vm.heap.access-within-object` |
```
