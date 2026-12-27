# Name resolution and dispatch

> **Status:** built, the inline caches included, with the dispatch id in the
> object header (3c), its low 22 bits since road step 3a ("The guard in the
> header word").
> **Code:** `crates/ns-runtime/src/resolver/`, `dispatch.rs`,
> `interpreter/resolve.rs` (every send's lookup, `doesNotUnderstand:`, and
> `act`, which runs what a lookup found), `interpreter/inline_cache.rs` (the
> caches, whose fill after a miss also raises the running body's
> optimization budget, and whose entries the optimizing compiler's
> snapshot reads as layout only, `InlineCaches::saw_only_receivers_of`;
> [execution.md](execution.md), "The optimizing tier's foundation"),
> `interpreter/mod.rs` (`decide_send`, the uncached explicit-receiver
> send), `interpreter/sends.rs` (the uncached lexical and super sends),
> `interpreter/instantiate.rs` (`decide_factory`, the action of a factory
> entry, and the factory body's allocation, which reads per instantiation
> what a cache key does not cover),
> `mixin.rs` (`DispatchId`, `MixinMethod.fast_path`), `heap.rs`
> (`Heap::dispatch_id`), `builtins/primitive.rs` (the enumerated primitive
> and the VM mirror's table, `MIRROR`), `interpreter/mirror.rs` (how a send
> to the mirror runs), `compiler/primitive_method.rs` (which kernel methods
> are primitive methods).

What a name means is settled in two halves: the resolver fixes the *shape* of
each reference statically, and dispatch resolves the *target* at run time. They
belong together, because a Newspeak name is neither a variable access nor a call
until both halves have run.

**Every send is a virtual call; there is no static dispatch to fall back on.**
§2.1: "A synchronous message send is like a virtual method call." §2.3 makes it a
hard rule: "Methods are always virtual (i.e., subject to override)" — the
opposite default from Java or C++. The one exception is `private`, and §5.9 is
precise about why: "the code could be predetermined — but the receiver could
not". A private method cannot be overridden, so its body is fixed, but which
object it runs on still depends on run-time enclosing-object navigation.

The consequence for performance is structural: with no static dispatch anywhere
outside the private case, inline caches are not an optional speedup but the
mechanism that makes dispatch affordable at all. They are built: "Inline
caches" below. The call-site identity they index by is emitted by the
compiler; see [compiler.md](compiler.md), "Safepoints and call-site
identity".

## Resolution

Input a `Module`, output a `ResolvedModule` — the same tree with each `Identifier`
annotated with a `Binding`, plus per-scope slot layout metadata.

The walk takes a chain of messages, `a b c + d …`, link by link
(`resolver/mod.rs`, `resolve_send`), recording the bindings in the order a
recursion into each receiver would, because the chain nests as deep as the
source is long and no depth guard bounds it ([frontend.md](frontend.md),
"Recovery", rule 7). The compiler still recurses along one
([issue 277](../issues/0277-valid-method-whose-body-is-one-long-chain.md)).

Newspeak's algorithm is two-phase, not a single linear scope walk:

1. **Local names are static, resolved purely lexically**, walking the activation
   chain outward: the current method or block's temporaries and parameters, then
   each enclosing block's, innermost first. No dispatch — a direct frame-slot
   read.
2. **Everything else is a send.** Method calls, slot reads, slot writes and bare
   references to nested or enclosing class names are all sends, per §2.2.1:
   "references to methods without arguments are not distinguished from references
   to slots... or to nested classes". §5.7 gives the search: "Let d be the
   innermost lexically enclosing construct in which a method, slot or class
   named s is declared". Walk the enclosing **class declarations** — not
   activations, which step 1 already covered — from innermost outward, and at
   each one count only what that declaration itself **declares**: its methods
   under their full selectors (`at:put:` declares `at:put:`, not `at`), each
   slot's getter, each *mutable* slot's setter `x:` (§6.3.2: an immutable slot
   has "no setter method"), and its nested classes. The first declaration that
   declares the selector is `N`, at depth `k`, and the send is `outer N m`
   (`r[runtime.implicit-receiver]`, `r[semantics.send.implicit-receiver]`).
   Nothing a declaration merely **inherits** counts: §2.3.1, "lookup proceeds up
   the lexical scope chain ... and only if no lexically visible matching method
   is found, do we proceed up the inheritance chain of self . After that, no
   further lookup is done." So a name that no enclosing declaration declares is
   `self m` (§5.7's "Otherwise"), and the receiver's inheritance chain decides
   at run time, ending in `doesNotUnderstand:` if nothing answers. §5.7's
   commentary on figure 4 says the same: "First, the surrounding lexical scope
   chain is traversed ... Only if this fails is the receiver's inheritance chain
   followed". It is the *receiver's* chain, so a member an *enclosing* class only
   inherits is never found implicitly; an explicit `outer N m` (§5.9) reaches it,
   since §5.9 runs `lookupProtected` on the class of the enclosing object.
   Primordial Soup does the same at run time (`ImplicitReceiverSendMiss` asks
   each lexical level's own methods through `HasMethod`), and the paper the
   specification cites for the rationale, [Bra07b]
   (`docs/references/dyla-final.pdf`), argues for exactly this rule. `k = 0` is
   what is colloquially a self send; §5.8 defines `self m` as literally
   `outer C m` where `C` is the immediately enclosing class.

   Two names in one declaration that would define the same member — a method
   and a slot getter, a mutable slot's setter and a method `x:`, a method and a
   nested class — are a resolve error. The specification states no such rule;
   the canonical compiler refuses them (`Newspeak2SqueakCompilation.ns`,
   `checkForDuplicateNames:`), and a method table cannot hold both. An
   immutable slot `x` beside a method `x:` is not a collision: §6.3.2,
   "defining a setter will not impact such an initialization".

   Inside one activation, a name is declared once among its parameters and
   locals -- a method's, a block's and a factory's alike -- or the resolver
   refuses it: §3.6, "It is a compile-time error to define a method or
   closure that has a parameter and a local with the same name", applied to
   every pair, since two parameters or two locals of one name leave the same
   ambiguity (`Resolver::check_activation_names`,
   `goldens/language/method/spec_3_6_a_parameter_and_a_local_of_the_same_name_is_an_error`).
   A block's own parameter may share a name with its method's: it is another
   activation's slot.

   A module root whose clauses break the root rule is a resolve error at the
   offending clause (`r[semantics.module.root-rule]`), for every module root,
   before anything runs (`classes::root_clause_defect`;
   [object-model.md](object-model.md), "The root rule"). The specification
   leaves such a clause to fail when it is evaluated; refusing it statically
   is a rule of the specification of ns-next,
   `r[semantics.module.root-rule]`, which its appendix lists.

   The member set also holds the declaration's **primary factory selector**
   (`r[semantics.instantiation.factory]`) — the one its own message pattern
   spells out, or `new` when it writes none. §6.3 makes the factory a member
   of the metaclass mixin the class side becomes, so §5.7's search must find
   it on the declaring class: without it an implicit `new` inside a
   class-side method bound to an *enclosing* class's member `new` and
   answered that member instead of an instance, silently and at exit status
   0. It is the same selector a class-side method may not redeclare
   (`classes::duplicate_member_names`), so the two agree on what the class
   side holds. Because the two sides share one member set, an implicit `new`
   in an *instance*-side method now binds at the declaring class too, and
   answers `doesNotUnderstand:` where it used to reach an enclosing member
   `new` — the same shape every other class-side member already has, and the
   direction the open question below would have to settle for all of them at
   once.

   **A member set belongs to its declaration, borrowed down the walk.**
   `resolve_class` computes `classes::own_member_names` for the declaration
   it is entering, keeps it in its own stack frame, and hands the chain down
   as `&[EnclosingClass]`, each level borrowing the set of *its own*
   declaration -- no set is copied, and none can be looked up by name, so two
   classes with the same simple name anywhere in one module can never meet.
   The superclass clause resolves against the same chain without the
   declaration's own level. `EnclosingClass.name` stays for `outer N` alone,
   where §5.9 does mean a name and the innermost enclosing class of that name
   is the one. The resolver used to map a class's simple name to its own
   members, under which two same-named classes shared one entry and the
   last one collected won -- a member
   declared by the loser was invisible to §5.7's search, which walked out to
   an enclosing declaration instead, or found nothing and raised
   `doesNotUnderstand:`, silently and at exit status 0. Renaming the
   unrelated class changed the answer, which was the signature of the
   defect. A textual count found eighteen of the 211 corpus modules declaring
   two classes under one simple name -- a lower bound, since it only scans
   source text -- and none of the six on `corpus/runnable.toml` was among
   them, so no gate saw it; the reference lowering agreed with the wrong
   answer too, since the mistake was made in the resolver, above both
   lowerings. In both goldens the trailing, same-named declaration is the one
   that would have won the shared map slot:
   `spec_5_7_a_member_set_is_per_declaration_not_per_name` pins the case
   where it is empty, so the search would have walked out to an enclosing
   member instead of finding the class's own;
   `spec_5_7_a_namesakes_members_are_not_in_reach` pins its mirror image,
   where the trailing declaration instead has the member being searched for,
   so the search would have stopped at the wrong class and answered
   `doesNotUnderstand:` -- together showing the answer depends on neither
   the name nor what an unrelated namesake happens to declare.

Open: [issue 223](../issues/0223-the-resolver-lives-in-ns-runtime.md),
the resolver lives in `ns-runtime`, not in a crate of its own;
[issue 224](../issues/0224-the-class-side-shares-one-member-set.md), the
class side shares one member set with the instance side.

### Binding variants

- `Local(u16)` — a slot in the current activation. Static.
- `OuterLocal { depth, index }` — a captured variable `depth` activations out.
  Static.
- `LexicalSend { depth }` — one mechanism covering implicit-receiver method
  calls, slot reads, slot writes and references to nested-class accessors. These
  are not three separate cases; per §5.7–§5.9 they are an outer-send at depth
  `k`.
  A bare predefined class name is one too: a name no local and no enclosing
  declaration declares binds `LexicalSend { depth: 0 }`, so `String` is
  `self String`, answered by an accessor on `Object` (§3.2;
  `r[semantics.builtin-names]`) through the receiver's inheritance chain
  ([core-library.md](core-library.md), "The predefined classes are accessors
  on `Object`").
- `SuperSend` — a `super m` send (§5.10). Not depth-based; resolved at run time
  from S, the superclass of the current activation's `current_class`, which need not be `self`'s
  own class -- a body-less declaration's own code included, whose current
  class is its class object (`interpreter::sends::super_start`;
  [object-model.md](object-model.md), "Mixin application").
- `EnclosingObject { depth }` — `outer N` with no message after it: the kth
  enclosing object itself, no send ("Shapes the resolver must recognize").

There is deliberately **no separate "class value" binding**. A nested or
enclosing class name is referenced through the ordinary `LexicalSend` mechanism
and dispatch happens to land on that class's implicit accessor (§6's
unnumbered introduction). This
includes the superclass clause's receiver part, which §6.1 evaluates "as if it
occurred inside an instance method" of the enclosing class — the same mechanism,
evaluated at a particular time rather than a distinct binding kind.

**A predefined class name is a send to `Object`'s accessor** (built
2026-09-24). §3.2 has `Object` provide "accessors for predefined classes and
objects, such as the classes of the built-in literals (5.1) e.g., String", so
a bare `String` that no enclosing declaration declares is, by §5.7,
`self String`: the resolver binds it `LexicalSend { depth: 0 }` in a method
body and in a nested class's superclass clause alike
(`resolver::resolve_identifier`, `resolve_superclass_clause`), and the
receiver's inheritance chain answers it. A class that declares or inherits a
member of that name therefore reaches its own, as §2.3.1 says
(`goldens/language/builtin-names/a_module_that_declares_string_uses_its_own.ns`,
`goldens/language/builtin-names/an_inherited_member_named_like_a_builtin_wins.ns`,
`goldens/language/builtin-names/an_enclosing_member_named_like_a_builtin_is_the_superclass.ns`),
and a class-side method reaches `Object`'s accessor through its class
object's ordinary lookup — class side, `Class`, `Behavior`, `Object`
(`goldens/language/class/class-side/a_class_side_method_names_a_builtin.ns`).
The accessors and `Object>>class` are protected, so these self and
implicit-receiver sends reach them and `other String` or `other class`
from outside reaches `doesNotUnderstand:`
(`goldens/language/send/an_outside_class_accessor_send_is_not_understood.ns`;
[core-library.md](core-library.md), "`class` and the class accessors are
protected"). `Object`
declares no accessor for `Top`, the VM mirror's class or `Platform`, so
`self Top`, like a bare `Top`, ends in `doesNotUnderstand:`
(`goldens/language/builtin-names/top_is_not_a_name.ns`,
`goldens/language/builtin-names/the_mirrors_class_is_not_a_name.ns`). Only a module root's
clause receivers stay unbound, which the root rule decides and which never
run; they lower to the deferred `UnresolvedIdentifier` literal, so compiling
stays total. A bare `super` is a syntax error (§5.10;
`r[syntax.super]`). The accessor itself runs without an activation
("Primitive methods" below).

**A `super`-prefixed clause receiver is a super send**
(`r[semantics.superclass.clause]`, `r[semantics.send.super]`). For
`class N = super Foo (...)` the resolver binds the receiver `Foo` as
`SuperSend` (`resolver::resolve_superclass_clause`), and both lowerings emit
it as `SendSuper` of `Foo`: §6.1 evaluates the clause "as if it occurred
inside an instance method" of the enclosing class, and the clause's
activation carries the declaring class as its `current_class`, so the lookup
starts above the class that declares the clause.
`goldens/language/class/nesting/a_super_prefixed_clause_starts_above_the_declaring_class.ns`
pins it, and `crates/ns-runtime/tests/nested_classes.rs`'s
`a_super_prefixed_clause_answers_a_class_object` pins `super Object`.

### Setter sends

`id:: e` (§5.4.3) desugars to sending the keyword message `id: e` and yielding
`e` as the expression's value — not the setter method's own return value, which
is `self` per §6.3.2. The resolver treats the target of an assignment exactly as
it would an implicit-receiver keyword send to `id:`: full depth search,
private-versus-virtual dispatch, everything. It is not a distinct slot-write
primitive.

The activation chain is searched first, and **built (2026-09-19): only a
local that declares a setter answers `id:`.** §3.6 makes every parameter
slot immutable, and makes a local slot what its declaration says (§6.3.2),
so a parameter -- of a method, a block or a class's primary factory -- and
an immutable local `| x = e. |` declare no setter; a mutable local (`| x |`,
`| x ::= e. |`) does. `ScopeStack::resolve_setter` walks the activations
innermost first, passes every declaration without a setter by, and answers
the first that has one; when none does, the class chain's depth search for
`id:` runs as it does now, and when nothing declares it either the send is
`self id:`, so the program sees `doesNotUnderstand:` at run time -- the
answer `spec_3_6_a_parameter_slot_is_immutable`,
`spec_3_6_a_block_parameter_is_immutable` and
`spec_3_6_a_factory_parameter_is_immutable` record, and
`spec_3_6_an_immutable_local_slot_has_no_setter` records for a declared
immutable local. The canonical compiler does exactly this: its scopes are
keyed by selector, a parameter enters only its getter and a temporary its
setter only when mutable, and `setterSendNode:` searches the scope chain
outward for the setter (`prior-art/newspeak/NewspeakCompilation.ns`,
`codeBodyNode:` and `setterSendNode:`; Primordial Soup's copy is the same).
SOMns instead rejects an assignment to an argument at compile time, checking
every enclosing activation before any local -- which its own `TODO` in
`MethodBuilder.getSetterSend` doubts -- and writes an immutable local
freely; neither is §5.4.3's send.

One consequence reads oddly and follows from §5.7 all the same: a block
parameter `v` shadowing a mutable temporary `v` of its method leaves `v:: e`
in the block writing the *method's* `v`, the innermost declaration of `v:`,
while `v` in the block still reads the parameter.
`spec_5_7_a_setter_send_passes_a_shadowing_parameter_by` pins it.

**Built (2026-11-25): the implicit-receiver keyword send `id: e` writes a
mutable local as `id:: e` does.** §3.6 makes a local a slot of its
activation and §5.7 sends an implicit-receiver message to the current
activation first, so `id: e` is the send of the local's setter that
`id:: e` is, and the canonical compiler compiles both to one local write
(`processImplicitReceiverSend:` and `processLocalWrite:` in
`prior-art/newspeak/NewspeakCompilation.ns`, `localWriteNode:` in
Primordial Soup's `Newspeak2PrimordialSoupCompilation.ns`). Its value is
`e`: §6.3.2's setter answers its receiver, which for a local is the
activation, and the canonical compilers make no object of it -- handing
a program its own activation is what §3.5 keeps for mirrors. The spec's
appendix records the difference ("A setter send to a local answers its
argument"). The two forms then differ in precedence alone: `id: a foo: b`
is the one send `id:foo:`.

The resolver decides it as it decides an assignment's target, by the same
`Resolver::resolve_local_setter` -- `ScopeStack::resolve_setter`, then in
an evaluated expression the stopped frame's variables -- for an
implicit-receiver send of one keyword (`resolver/local_writes.rs`'s
`target`, which names the target by the keyword without its colon and
binds it at that span), and records the send's span. Once the walk has
found no error, `local_writes::rewrite_module` (for an evaluated
expression `rewrite_body`) makes each recorded send the
`ExpressionKind::Assign` it is, before anything reads the resolved
module, so both lowerings, the capture analysis, the protective copies'
`a_send_can_write` and the debugger's metadata see an assignment and need
no case of their own. `resolve_for_editor` leaves the module as the
source wrote it: the language server colours the keyword as the local it
writes from the binding at its name (`semantic_tokens.rs`,
`local_setter_send`), and the hints count it as a write by name
(`hints/names.rs`, `implicit_setter_send`).
`spec_5_7_a_keyword_send_writes_a_mutable_local` pins it: a method's and a
block's write, the value, a parameter and an immutable local passed by,
and a mutable local that shadows the class's method of the selector --
the case the Are We Fast Yet `Som.ns` hash table met, which sends
`self hash: key` where its local `hash` would take the write.

### Shapes the resolver must recognize

The parser normalizes several forms, and the resolver keys off those shapes:

- **A bare unary implicit send** (`foo` with no message following) parses as a
  plain `ExpressionKind::Identifier`, not wrapped in a `Send`. Per §5.4.3 a bare identifier used
  as a primary *is* an implicit-receiver unary send, so every standalone `Identifier`
  gets the full Local → OuterLocal → §5.7 resolution, unless it is literally
  `self` or `super`.
- **An implicit-receiver keyword send** has its receiver synthesized by the
  parser as `Identifier{"self"}` with a zero-width span at the selector's start,
  its envelope marked `synthesized`.
  The flag is the discriminator, for the resolver as for the printer: a
  `synthesized` receiver means a true implicit send and the depth search
  runs; a written `self` is a genuine explicit `self` send, where §5.8
  fixes the depth at 0 with no search. The span is no key: a tree without
  positions has an empty span on every node. Binary sends are never implicit, so no
  equivalent synthesis exists for them.
- **Parentheses** change no shape. They are kept on the expression's envelope
  (`Expression::parentheses`), and the resolver and both lowerings match
  `expression.kind` and key every side table by the shape's own span (an
  identifier's, a send's, a block's; `ExpressionKind::span`), never by the
  envelope's `Expression::span`, which the parentheses widen: `(outer N) m`
  resolves as `outer N m`, and `true ifTrue: ([1])` inlines its literal block.
- **`outer N m`** parses as an ordinary two-hop unary chain with no dedicated AST
  shape. The resolver matches the whole shape as one `outer N s` send — a
  compile-time error if `N` does not name a lexically enclosing class — and never
  dispatches the inner "send `N` to `outer`" step as a real message. `N` is any
  identifier, lowercase or one of the words §4.1 leaves unreserved
  (`outer public s`); nothing about its spelling decides the shape.
- **`outer N`** with no message after it is the object `outer N m` would send
  to, as in canonical Newspeak; §5.9 defines `outer N` only as a receiver
  (decided with the user on 2026-09-27; the specification's
  `r[syntax.outer.alone]`, `r[semantics.outer.alone]`). The resolver records
  `Binding::EnclosingObject { depth }` on it, both lowerings emit
  `LoadEnclosingObject`, and the VM answers `dispatch::kth_enclosing_object`
  through `interpreter::sends::enclosing_object` -- a load, no send, so no
  code runs (`goldens/language/class/nesting/spec_5_9_outer_n_alone_is_the_enclosing_object`).
- **`super m`** always has a real span; the grammar has no implicit form.

## The three lookup algorithms

The specification defines three lookup shapes gated by access modifiers. This is
a behavioural difference, not an editorial nuance.

Each walks from a class up the superclass chain, and at every level that
declares the selector — a method, a slot accessor or a nested class, which are
members on the same footing — the declaration's accessibility decides one of
three things: the declaration is the answer, it is passed over and the walk
continues, or the walk stops with no answer (`dispatch::Verdict`). The chain
includes the levels a mixin application adds (§6.2): each `<:` clause puts
an ordinary class object between the declaration and its superclass, so the
walk meets the applied mixins' members after the declaration's own and before
the superclass's, with no case of its own ([object-model.md](object-model.md),
"Mixin application").

**`lookupPublic(selector, class)`** — ordinary sends with an explicit receiver
(§5.5; `r[runtime.lookup]`, `r[semantics.access.public]`): "m, if the mixin
of C defines a method m with selector n and public access. Undefined, if ...
protected access. lookupPublic(n, superclass(C)) otherwise." A `protected`
declaration **stops the search and fails** — it *shadows* a public
implementation further up the chain rather than merely hiding the name
locally. Primordial Soup's `OrdinarySendMiss` does exactly
this.

**`lookupProtected(selector, class)`** — the run-time half of a `LexicalSend`
(§5.9), and of a super send (`r[semantics.access.protected]`). `public` and
`protected` are the answer, and a `private` declaration is passed over.

**The "defined for" walk** (§3.5) — only for `doesNotUnderstand:`, below: every
declaration is the answer, whatever its accessibility.

**`SuperSend`** (§5.10) starts at `S`, the superclass of the *current
activation's* `current_class`, not of `self`'s class, and uses
`lookupProtected`: "If a public or protected method f named s is defined for S,
the value of the send is the result of invoking f" — a private method of `S` is
passed over (Primordial Soup's `SuperSendMiss` runs its `ProtectedSend`). If
nothing answers, "the #doesNotUnderstand: method defined for S is invoked": the
`doesNotUnderstand:` lookup starts at `S`, not at the receiver's own class. On
success the new activation's `current_class` becomes the defining class, which
is what makes a chain of `super` sends walk one level at a time instead of
looping.

**`doesNotUnderstand:` is exempt from every access check**
(`r[runtime.does-not-understand]`). `Object`'s own
implementation must be `protected` (§5.5), so resolving it through
`lookupPublic` would make it unreachable from an ordinary send. It is resolved
by the presence-only "defined for" relation instead: the first
`doesNotUnderstand:` found walking the receiver's class chain, whatever its
access modifier.

**A class side's own `doesNotUnderstand:` handles its class object's sends.**
§5.5's handler is "the `#doesNotUnderstand:` method defined for the class of
the receiver", and a class object's class is its metaclass (§3.2), so the walk
from `class_of(receiver)` meets a class side's `doesNotUnderstand:` before
`Object`'s, for an explicit-receiver send, an implicit-receiver send inside a
class-side method and a keyword send alike
(`goldens/language/class/class-side/a_class_side_does_not_understand_handles_its_class_objects_sends.ns`).

**The reified message is a `Message`.** §3.4 says a message "may be
*reified* by the implementation by means of a *message mirror*", "an object
obeying the protocol of class `MessageMirror` that provides access to *µ*'s
selector and arguments". `resolve.rs`'s `handler_message` hands every
`doesNotUnderstand:` handler an instance of the kernel's `Message`, as
Primordial Soup's `doesNotUnderstand: message <Message>` receives one: its
`selector` is the selector symbol and its `arguments` an `Array` of the
arguments, built by slot name once the handler is found, and `sendTo:
receiver` sends it again as an ordinary *public* send (§5.5;
`r[semantics.send.does-not-understand]`), through the
`message:sendTo:ifFail:` leaf's `decide_send` — a program can build a
message, so a send through one must reach no protected or private method
(`goldens/library/exception/send_to_is_a_public_send`). The leaf first
compares the arguments' count with the selector's arity and decides a
mismatch as not understood (`decide_not_understood_send`,
`r[runtime.message-send]`): a leaf or a slot accessor counts no
arguments, so only that check keeps one from reading an argument that is
not there
(`goldens/library/exception/send_to_with_the_wrong_number_of_arguments_is_not_understood`). A handler reads
`message selector` and `message arguments`, which
`goldens/runtime/cache/does_not_understand_site_with_three_kinds_of_handler.ns`
records.

**`Object`'s handler signals, and re-sends when resumed.** The kernel's
`Object>>doesNotUnderstand:` is Newspeak, not a forwarder: it signals a
`MessageNotUnderstood` holding the message and the receiver, with the text
"an object does not understand #…" the host has always received, and when
the default handler resumed it — the debugger, once it has created the
missing method — sends the message again with `message sendTo: self`;
otherwise it answers the value the exception was resumed with
([core-library.md](core-library.md), "Exceptions"). Because `sendTo:` is a
public send, the re-send reaches a method the debugger created only if it
is public. `act_handler_method` activates the handler whatever its fast
path, since no kernel handler forwards to a leaf any more, and takes the
depth limit's reserve for the kernel's own handler near the limit
([execution.md](execution.md), "The depth limit").

**Unmarked access defaults to `protected`** (§6.3.1;
`r[semantics.access.protected]`). This is binding rather than cosmetic: it
decides whether a member participates in
`lookupPublic` at all. A top-level class's own access is always public
regardless of what is written on it.

## Resolving a lexical send at run time

Compute `o`, the `k`th enclosing object of `self` with respect to the current
class (§3.3). Where the walk starts is decided in one place,
`interpreter::sends::lexical_origin`: at the activation's current class,
except for a body-less declaration's own code, which starts at the
declaration's scope its class object keeps
([object-model.md](object-model.md), "Mixin application";
`dispatch::LexicalOrigin`). Which code a site belongs to is static, so the
decision is read off the running body (`CompiledCode::is_declaration_code`),
never off the class object per send; a body-less declaration's own code
runs once per instantiation of its class, and its lexical sends run
uncached, so that a cached lexical send always starts at its current
class. Its `super` sends are no exception to §5.10 and are cached like any
other. Then §5.9: "If N declares a private method f named s then the
value of the send is the result of invoking f in response to (3.5) message µ on
o. Otherwise, Let f = lookupProtected(s, R) where R is the class of o".

**The private rule asks `N` alone**
(`r[semantics.access.private]`, `r[runtime.outer-send]`). `N` is the class
declaration at lexical depth `k` — the class that declares the running method
at `k = 0`, its declaring class one step out, and so on
(`dispatch::kth_lexical_class`). Only
`N`'s own mixin is asked whether it declares the selector private
(`dispatch::private_member`); a private declaration anywhere else — in a
subclass of `N` that `o` happens to be an instance of, or in a superclass of
`N` — is not `N`'s, and `lookupProtected` passes it over. A private member is
never overridden, so there is nothing to look up: the body is fixed, and only
the receiver `o` is computed at run time. Primordial Soup's `LexicalSend` is
the same two steps: `MethodAt` on `N`'s own application, then `ProtectedSend`
from the receiver's class. Otherwise `lookupProtected` runs against `o`'s
**actual run-time class** — which is what makes public and protected lexical
sends virtual while private ones are not.

**`outer` walks the lexical declaration chain, never the receiver's dynamic
class** (`r[semantics.outer.lexical]`, `r[runtime.outer]`). The activation's
current class seeds the walk and each class
object's declaring-class field (`Heap::class_declaring`) continues it
level by level. A method or nested-class accessor inherited across a
nesting boundary runs with the class that lexically declares it, not with the
receiver's own class. Using the receiver's class instead silently resolves
`outer` to the wrong enclosing object — the kind of defect that produces a
plausible answer rather than a crash. A method found at a level a `<:` clause
added runs with that level as its current class, and the level's enclosing
object and declaring class are the named class's (§6.2), so `outer` in an
applied mixin reaches the mixin's own enclosing objects, not those of the
declaration applying it. The one frame that starts elsewhere runs a
body-less declaration's own code -- its full initializer at its class
object, or a block created in it: that class object is the level its last
clause added, with the named class's enclosing object and declaring class,
and the code was written in the declaration, so the walk starts at the
declaration's own enclosing object and declaring class, which the class
object records (`r[vm.dispatch.lexical-origin-from-code]`;
`sends::lexical_origin`, `LexicalOrigin::Declaration`;
[object-model.md](object-model.md), "Mixin application").

## The send machinery

Send, `doesNotUnderstand:`, lexical, super and native dispatch, frame
construction and `instantiate` live in `interpreter/`, the send machinery the VM
calls: its instruction loop calls them and runs whatever body they choose
([execution.md](execution.md), "The VM"). A send the VM executes goes to
`interpreter/inline_cache.rs` (`send_public`, `send_lexical`, `send_super`),
which answers from the call site's cache or runs the lookup; every lookup is in
`interpreter/resolve.rs` (`resolve_public`, `resolve_lexical`,
`resolve_super`), and so is `act`, the one place that runs what a lookup
found. The uncached sends — `Mutator::decide_send`,
`sends::decide_lexical_send` and `sends::decide_super_send` — are `act` on a
fresh resolution, and are what the reference lowering's sends and a host's
`Interpreter::send` run.

Never copy dispatch logic, lookup logic or error text out of `interpreter/` into
`vm.rs` or `compiler/`. The reference lowering and, later, a JIT must reach the
same dispatch and raise the same errors, and a second copy is how they would
drift. Something needed there is widened to `pub(crate)`, not duplicated.

An arity check belongs here too: a method activation addresses its arguments and
temporaries as one run of registers, so a send whose argument count does not
match the declaration would silently shift every temporary rather than fail.
`Mutator::push_step` refuses the mismatch outright.

## Slot accessors

A slot is reached only through messages (§2.3: "accessed exclusively via
messages"; `r[semantics.slot.accessors]`). §6.3.2: "The getter method is
implicitly defined by the slot declaration, and returns the value of the
slot. The accessibility of the method is the same as the slot's"; a mutable
slot also has a setter, named by the slot name with `:` appended, which
"sets the value of the slot to be the incoming argument. It returns the
receiver of the message"; an immutable slot has "no setter method".

So a slot's accessors are **entries of its mixin's method table**, beside the
compiled methods (`mixin::MethodEntry::SlotAccessor`), with the slot's own
accessibility. Every send kind finds them by its ordinary lookup — an explicit
receiver through `lookupPublic` (§6.3.2 and §2.3's own `(g Inner: Array)
Nested`), a lexical send through §5.9, a super send through §5.10 — and they
are overridden like any method: §2.3, "Methods are always virtual", and §6.3.2's
"overriding a setter" presupposes it. That is how the canonical implementations
hold them: the Newspeak compilers generate synthetic accessor methods into the
mixin (`Newspeak2JSCompilation.ns`, `generateSlotSetterFor:`; setters only for
mutable slots), and SOMns puts `SlotDefinition` and `SlotMutator` dispatchables
in the same table as its methods (`MixinBuilder.java`).

An accessor runs no code: its entry names the slot by its position among its
mixin's own slots, resolved through the defining application's `own_slot_base`
exactly as `Instruction::InitializeSlot` is, and `Mutator::decide_slot_accessor`
answers the send without an activation — the interpreter's counterpart of Cog's
quick methods (`quickPrimitiveInstVarIndexFor`) and SOMns's `CachedSlotRead`.
Initialization never goes through an accessor ("The initialization itself is not
accomplished by the setter method"): the instance initializer writes the field
with `InitializeSlot`.

**A private or super accessor checks its receiver's chain**
(`r[vm.dispatch.slot-guard-checked]`). A public or protected accessor's
site is guarded on the receiver's own guard, so its field is decided by the
receiver; a private one's is guarded on N's application ("The private rule,
decided once per site" below) and a super one's on the running method's, so
the field is decided without looking at the receiver. Such an accessor's cache entry (`Target::Slot`) records the
level whose own slot the field is (`Lookup::SlotAccessor`'s application
index) and the receiver's guard when it was filled, if the receiver had
that level (`NONE` otherwise); a fresh lookup carries `VACANT` and always
walks, so the reference lowering stays the uncached oracle. `act`'s slot
arm, for `Chain::Private` and `Chain::Super`, calls
`Mutator::slot_level_holds` before `decide_slot_accessor`: the entry's
guard compared with the receiver's, then the caches' verified (guard,
level) pair, then the receiver's application's display
(`Heap::receiver_has_level`; object-model.md, "The display"), and a receiver whose chain lacks the level
raises `<receiver> no longer has the slots of <class>, which the slot
accessor <selector> addresses`. A slot accessor that is the handler of a
super send nothing understands is checked before `act`
(`Mutator::check_super_handler_slot`) and never cached. The check is out
of line because any heap read inlined into the slot arm slowed every
accessor, public ones included, by 7-11%
([object-model.md](object-model.md), "What a slot access checks", has the
mechanism, its measurements and the assumption the verified pair rests
on).

**A lazy slot's getter is a compiled method, not an accessor** (§6.3.3;
`r[semantics.slot.lazy]`). Its getter has to evaluate the initializer while
the slot holds `nil`, so `mixin::slot_accessors` gives a lazy slot no getter entry, and
`interpreter::instantiate::build_methods` compiles one
(`compiler::compile_lazy_slot_getter`, `MixinMethod::lazy_slot_getter`) whose
body opens with `Instruction::ReturnSlotIfFilled`, which returns the field
when it holds anything but `nil`, and otherwise evaluates the initializer,
stores it with `InitializeSlot` and returns it. Both instructions address the
field from the activation's slot base, the own `own_slot_base` of the
application the activation was entered at (`Heap::activation_slot_base`) --
the getter's defining class, as an initializer's is the level it initializes
-- after checking the activation's recorded guard
([object-model.md](object-model.md), "What a slot access checks"). The getter
has no fast path: every send of it, filled or not, activates it. A
`MethodFastPath::LazySlot` once answered a filled slot without an activation,
as an accessor does, but its arm sat in `act_with_base`, which is inlined into
every send site of the run loop, and cost every method send 2.6-4.6% on
`bench_send.ns` and `bench_block.ns` for a feature almost no send reaches;
moving its body out of line, and taking the slot base off the activation, did
not recover it, and dropping the arm did ([execution.md](execution.md), "What
the platform module cost"). A mutable lazy slot's setter is an ordinary
accessor entry.

## Primitives

A primitive is an entry of a method table (`MethodEntry::Primitive`,
`mixin.rs`), found by the ordinary lookups instead of matched by its
selector's text, and **only the VM mirror's method table holds any**: one
public entry per row of `builtins/primitive.rs`'s `MIRROR`, carrying
`Primitive::Mirror(row)` (`mirror_method_table`). The builtin classes'
behaviour is `Kernel.ns` — ordinary compiled methods that forward to the
mirror ([core-library.md](core-library.md), "The VM mirror is the whole Rust
boundary"). `enum Primitive` names every native operation, one variant each,
grouped by the builtin family whose module executes it —
`Primitive::Integer(IntegerPrimitive::Add)`,
`Primitive::Activation(ActivationPrimitive::Restart)`,
`Primitive::Collection(CollectionPrimitive::ElementAt)` for `at:`,
`Primitive::Platform(PlatformPrimitive::Show)` and the rest — and a `MIRROR`
row names the one it runs. One function,
`builtins::execute(mutator, primitive, receiver, selector, arguments)`,
matches on it — the selector only for the error texts that name the send —
and the bodies stay in `builtins/`'s modules. Its `Mirror` arm is a send to
the mirror object, which `interpreter::mirror::execute_sent` splits into the
subject, the leaf's arguments and the failure block before it runs the row's
leaf; every other arm is a leaf itself, which a mirror send reaches with the
row's **reported selector** — `+`, not `integer:add:ifFail:` — so an error
text names the kernel selector the program sent. An enumeration and not a
function pointer, because a later JIT tier must be able to recognize a
primitive and emit it inline: a function pointer can only be called, the
ceiling a Rust callback imposes ([core-library.md](core-library.md)). This is
the model of the Smalltalk and Newspeak systems above: in Cog and Primordial
Soup a primitive is a *method* whose primitive number indexes the
interpreter's table (`primitiveTable`, `Primitives::primitive_table_` in
`prior-art/primordialsoup/vm/primitives.cc`), and SOMns keeps its primitives
as dispatchables in the same table as its methods — on its VM mirror's class,
as here.

A lookup that reaches a primitive answers `Lookup::Primitive(primitive,
level)`, `level` being the class object whose method table holds it — the
same "defining class" a `Lookup::Method` reports — and `resolve` turns it
into `Resolved::Primitive` with the chain it was found on ("Resolve, then
act" below).

**The mirror's class and table are fixed at bootstrap**
(`r[vm.mirror.shipped-mixins-never-edited]`, `r[runtime.vm-mirror]`). The
bootstrap builds them once from `MIRROR`, and nothing can add to or override
them: no program can name the mirror's class to subclass it, the decoder
refuses its tag wherever a program names a class
([image-format.md](image-format.md), "Verification"), and the MirrorBuilder
refuses every edit of a shipped mixin. That is what lets the
compiler bind a mirror send to its row at compile time — `SendMirror` carries
the row and runs it with no lookup, checking only that its receiver register
holds the mirror ([compiler.md](compiler.md), "Mirror sends") — and what
lets a primitive method carry its row ("Primitive methods" below). **The
MirrorBuilder seals the mirror's class**: a method added to or replaced on
it would be found by a sent mirror send and bypassed by every `SendMirror`
and primitive method, and the two would then disagree. Road step 5b2a's
MirrorBuilder seals it by refusing every edit to a shipped mixin, in
`ClassDeclarationMirror>>asBuilder` and again in `Mutator::prepare_edit`
([liveness-and-reflection.md](liveness-and-reflection.md), "The VM
mirror's class must be sealed against it", "A MirrorBuilder and an atomic
install").

**A primitive can fail.** `builtins::execute` answers `None` when a leaf
declines: a receiver of the wrong variant or payload — an instance of a user
subclass of `Array`, which carries no array payload, or `Value>>=` on a
value one of whose slots holds a class with its own `=`, which a leaf may not
send. The answer goes back to the mirror code, which runs the send's
failure block, the `[^super …]` every kernel method writes:

- inline, for a `SendMirror`: the VM jumps to the failure target, where the
  optimized lowering placed the block's body ([compiler.md](compiler.md),
  "Mirror sends");
- activated, for a mirror send that was *sent* — the reference lowering's,
  and any the optimized lowering could not inline: `execute_sent` answers the
  block as a step to activate, marked as a control-flow block so the depth
  count treats it as it treats `ifTrue:`'s ([compiler.md](compiler.md), "How
  the limit counts"), or the failure argument itself if it is not a block;
- the method's own body, for a primitive method: `act` activates the method,
  whose mirror send declines again and runs the failure block
  ("Primitive methods" below).

**A leaf that declines or raises has changed nothing**
(`r[vm.dispatch.declining-leaf-changes-nothing]`). Each one checks its
operands before it writes anything — a register, a slot, an array element, the
transcript. The search for §6.3.2's futures rests on this: once a
program has made one, the three ways a leaf runs — `mirror::execute_sent`,
`send_inlined` and `execute_method` — look for a future among the operands on
the path where the leaf could not answer, it declined or raised
(`r[vm.dispatch.future-seen-through]`; `future::after_a_failed_leaf`), and run
the leaf again on the values, or force the future and run the sending
instruction again ([object-model.md](object-model.md), "Where Rust sees a
future"). Identity and
the equality leaves, which answer `false` to a stranger, decline instead when
that answer is `false` and an operand is a future, so the same path sees
through it. A leaf that answers pays nothing — but for those equality leaves,
which pay one flag test when they answer `false` — and a program that never
made a future pays one flag test on those paths ([execution.md](execution.md),
"What simultaneous slots cost"). A new leaf that writes before its last check
breaks this silently.

So a failure is Newspeak code, as in Cog, where a failing primitive falls
into its method's body — whose code often sends the message on to `super`,
as every kernel method's does. `execute_sent` never answers `None`, so a
primitive entry never passes its level over any more: there is no pass-over,
and `act`'s `Primitive` arm turns a `None` it can no longer receive into the
unhandled-send error rather than a panic. The one observable consequence —
a user subclass's own `doesNotUnderstand:` is passed by, per §5.10 — is
[core-library.md](core-library.md), "The one observable difference".

**Five rows serve `Value` rather than one builtin class**, and they are where
the rule that a leaf may not send shows most plainly:
`value:sameAs:ifFail:` (reported `=`) and `valueHash:ifFail:` (`hash`) derive
a value's equality and hash from its state,
`valueSlotCount:asking:of:ifFail:` (`slotCountAsking:of:`) and
`value:slotAt:asking:of:ifFail:` (`slotAt:asking:of:`) read that state for
the Newspeak fallback, refusing a subject under construction as the leaves
do, and `valueHashUnfolds:ifFail:` (`hashUnfolds`) tells the fallback which
nodes the hash leaf unfolds (`builtins/value.rs`). **The derivation
declines; it never sends.** Comparing
two values means comparing their slots, and a slot's class may bring its own
`=` — user Newspeak the leaf would have to run, which no native may do
([core-library.md](core-library.md), "The rule: a native that calls back into
Newspeak must not stay a Rust native"). So the leaf decides only the shapes
it can decide without sending — the immediates, the text payloads, and slots
whose classes it knows answer the derived `=` — and declines everything
else, including a pair of graphs the equality walk cannot finish within
its node budget -- the hash's budget is part of the hash's definition
(`r[runtime.value.hash]`) and declines nothing -- which is an
ordinary primitive failure taking the ordinary path above:
`Value`'s `ifFail:` block runs `valueEquals:` or `valueHashOfSlots`, which
walk the slots from Newspeak and send `=` or `hash` to each. The cost of the
decline is an activation and a Newspeak loop, paid only by the values that
need it; the common shapes never leave the leaf.

Bytecode and image are unaffected: the mirror's mixin is built by the
bootstrap and never serialized, so primitive numbers never reach the wire,
and neither does `Kernel.ns`, whose classes an image names only by their
declarations ([image-format.md](image-format.md), "Shipped names").

## Primitive methods

**A kernel method whose whole body is a mirror send forwarding `self` and its
own parameters is a primitive method** (decided with the user on
2026-09-22): a send of it runs the row's leaf on the send's own receiver and
arguments, without an activation, and activates the method only when the
leaf declines — Cog's primitive methods, with the primitive recognized from a
body that means exactly what it says rather than declared by a pragma that
replaces what the body says. Without it every leaf the arithmetic fast path
does not absorb would cost an activation, a lexical send of `vmMirror` and a
`SendMirror` more than it did as a native entry
([execution.md](execution.md), "What the core library's move cost").

**What a method does without an activation is one field,
`MixinMethod.fast_path: Option<MethodFastPath>`** (`mixin.rs`), with eight
variants:

- `Mirror(row)` — the method forwards to one mirror row: a send runs the
  row's leaf, and activates the method only when the leaf declines. This is
  the primitive method proper, described in the rest of this section.
- `BuiltinClass(kind)` — the method is one of §3.2's accessors for the
  predefined classes on `Object`, whose body is `^outer Kernel <Name>`: a
  send answers the builtin class and never activates the method
  ([core-library.md](core-library.md), "The predefined classes are accessors
  on `Object`").
- `Constant(constant)`, `Receiver`, `Parameter(position)`,
  `ValueOfParameter(position)` and `CullParameter(position)` — the method is
  a quick method, whose whole body is `^true`, `^false` or `^nil`, `^self`,
  `^<parameter>`, `^<parameter> value` or `^<parameter> cull: self`: a send
  answers the constant, the receiver or the argument, or, for the last two,
  a closure argument as the block to activate, and never activates the
  method except when that argument is no closure
  ([core-library.md](core-library.md), "`True` and `False` are quick
  methods", "The nil protocol").

Only a method of shipped core-library source carries one
(`r[vm.mirror.shipped-source-only-fast-paths]`) -- `Kernel.ns`'s, and
`PlatformFactory.ns`'s `Transcript` forwarders to the mirror. Every other
method -- a lazy slot's getter included ("Slot accessors" above) -- and every
method decoded from an image has `None`. Each variant is an arm inlined into
every send site of the run loop, so a new one is paid for by every method
send, whether or not it is ever reached: that is why a lazy slot's getter has
none.

**Recognition** (`compiler/primitive_method.rs`, `recognize`) runs as a
method is built onto its mixin, and stores the variant on the method. For
`Mirror` it accepts exactly
`^vmMirror <row>: self <the method's parameters, in order> ifFail: [...]`:

- the body is one statement, a `^` of the send, and declares no temporaries;
- the send is a recognized mirror send (`control_flow::recognize_mirror_send`):
  marked `Binding::MirrorSend`, a keyword selector naming a `MIRROR` row, its
  last argument a literal block with no parameters;
- the subject is an explicit `self`;
- the arguments between the subject and the block are the method's own
  parameters, each at its own position, by binding and not by name alone — the
  resolver's `Binding::Local` of that index, so nothing that shadows a
  parameter passes.

Anything else — a second statement, a temporary, another subject, a
parameter out of place, a row whose arity is not the method's — is an
ordinary method. Only `resolve_kernel` records `MirrorSend`, so only a
method of shipped core-library source (`Kernel.ns`, `PlatformFactory.ns`) can be
one; the same text in a user module is an ordinary
method sending to whatever its `vmMirror` holds. What the failure block
contains is not examined: it runs only when the method is activated. A method
decoded from an image never carries a kernel fast path, since no image carries a
kernel method.

For `BuiltinClass`, `recognize_builtin_class_accessor` accepts a unary method
whose body is one statement with no temporaries, `^outer Kernel <Name>`, the
send bound `LexicalSend` and `<Name>` a kernel class other than `Top`
(`interpreter::kernel::kernel_kind_named`, which never names the mirror's
class). It runs only when `ResolvedModule.kernel` is set, which
`resolver::resolve_kernel` alone sets, for shipped source; only `Kernel.ns`
can write `outer Kernel`, so only its methods match: in a user module `outer Kernel` names
whatever that module's own `Kernel` is, so the same text there is an ordinary
method. `NS_NEXT_NO_PRIMITIVE_METHODS` does not switch it off, since an
accessor runs no leaf.

For the quick methods, `recognize_quick_method` accepts a method whose body is
one statement with no temporaries, a `^` of `true`, `false`, `nil`, `self`, a
parameter, a unary `value` sent to a parameter, or `cull: self` sent to a
parameter -- the parameter by binding, as for `Mirror`. It runs only in the
kernel, like the accessor, and is not switched off either: a quick method runs
no leaf.

**The fast path is in `act`** (`interpreter/resolve.rs`), on a
`Resolved::Method` of any chain but the two handler chains. A
`BuiltinClass(kind)` method answers `kind`'s class object at once, a
`Constant` its constant, a `Receiver` the receiver and a `Parameter` its
argument. A `ValueOfParameter` method answers a closure argument as a
`Step::Block` -- with `StepArguments::ControlFlow`, the step a control-flow
leaf answers, for a Boolean receiver, the one the optimized lowering
inlines, and with no arguments otherwise -- and a `CullParameter` method
answers one with the receiver as its argument, or none when the block takes
none; either otherwise falls through to the ordinary `Step::Method`, whose
body sends `value` or `cull:` to the argument. For a
`Mirror(row)` method, `mirror::execute_method` runs the row's leaf with the
send's receiver, selector and arguments; `Some` is the send's answer, and
`None` falls through to the ordinary `Step::Method`, whose body then runs the leaf
again from its own mirror send and, declining, its failure block. A
`doesNotUnderstand:` handler never takes a fast path: `act_handler_method`
always activates it, because `Object`'s is Newspeak that signals a
`MessageNotUnderstood` and no kernel handler forwards to a leaf, an accessor
is unary and so is never a handler, and no kernel handler is a quick method.
The fast
path costs one field test on every method send;
the leaf's answer is delivered exactly as a native entry's was, a value or a
step.

**It applies under both lowerings** (`r[semantics.depth-limit]`), because it
is dispatch, not lowering: the reference lowering's sends reach `act` like
the optimized lowering's. It has
to. The depth count holds both lowerings to the same count of activations
([compiler.md](compiler.md), "How the limit counts"), and the reference
lowering's `SendInlinable` of `ifTrue:` reaches `True>>ifTrue:`: without
the fast path that is a counted activation of the kernel method, and the
literal block its `value` then activates fails the exemption's condition,
since that activation did not create it — two counted where the optimized
lowering, which inlines the whole send, counts none. With it, the quick
method answers the block straight to the `SendInlinable`'s sender, and the
exemption applies unchanged. A literal `whileTrue:` or `whileFalse:` needs
no fast path: the reference lowering sends `value` to its blocks itself
([compiler.md](compiler.md), "What it emits").
`goldens/runtime/depth-limit/recursion_through_the_core_library_counts_alike_under_both_lowerings`
and `goldens/runtime/depth-limit/recursion_through_and_or_counts_alike_under_both_lowerings`
pin it.

**`NS_NEXT_NO_PRIMITIVE_METHODS=1` compiles the kernel without the marks, for
measuring only.** It lets one binary run with and without the fast path, so a
measurement can report both what the move costs and what the fast path
recovers. It leaves the quick methods alone, and no gate runs with it. It
is read once per
process, and only once a mirror send in shipped source has been recognized,
so no user method consults the environment.

**A cache needs no change.** A site whose target is a primitive method records
a `Target::Method` like any other, and the mark is read off the method in
`act` on every send, hit or miss, never decided by the entry — so a hit runs
the leaf exactly when a miss would ("Every target is a function of its key
and its site" below). One cost follows: such a site reserves feedback-table
room for the method's family, though the fast path never activates it.

## Inline caches

Every send the optimized lowering compiles consults a cache at its own call
site before running a lookup, and a miss there consults a global cache before
the lookup runs. Designed on 2026-09-15, in three steps — 3a, 3b, 3c below — each
landing green and measured on its own, and all three are built. **3a** — a
native send binds an enumerated primitive found by the ordinary lookup,
"Primitives" above. **3b** — "3b — The caches" below. **3c** — the guard reads
the dispatch id from the receiver's object header, "3c — The dispatch id in
the object header" below.

**What bounds the gain.** A cache removes the lookup and nothing else: what an
activation costs to build is untouched. Profiled at 3a's head, before the
caches, the lookup a cache can remove — deciding a send, minus the primitive,
accessor, nested-class and instantiation work it reaches — was 13.5–22.4% of
the timed samples across the seven benchmark sources
([execution.md](execution.md), "3a's head, before the caches"). Measured
whole, the caches made every source 4.3–11.3% faster than 3a's head
([execution.md](execution.md), "What the inline caches moved").

### How other systems cache sends

The choices below were made against what these systems do, and each one names
the system it follows.

| System | At the call site | Behind it | Guard |
|---|---|---|---|
| Strongtalk, interpreter (`prior-art/strongtalk/vm/interpreter/interpretedIC.hpp`) | Cache words in the bytecode itself, the send opcode rewritten from monomorphic to a polymorphic cache of 2–5 entries, allocated when a site first turns polymorphic, to megamorphic | a global `lookupCache` (16K + 2K entries); the caches are the type feedback its optimizer reads | the klass |
| Cog (`prior-art/opensmalltalk-vm/src/spur64.cog/`) | Interpreter: nothing. JIT: a monomorphic cache in the machine code, then a closed PIC of up to 6 cases (`MaxCPICCases`), then an open PIC | the method cache, 1024 entries of 4 words (`MethodCacheEntries`) | a 22-bit class index in the object header |
| SOMns (`prior-art/somns/src/som/interpreter/nodes/dispatch/`) | A dispatch chain of up to 6 cached nodes (`INLINE_CACHE_SIZE`), `CachedDnuNode`, `CachedSlotRead` and `CachedSlotWrite` among them | a generic dispatch node | the object's `ClassFactory` or layout (`DispatchGuard`) — the counterpart of a mixin application |
| Primordial Soup (`prior-art/primordialsoup/vm/lookup_cache.h`) | Nothing | a global `LookupCache`, 512 entries, two probes; an implicit-receiver send keyed by (class id, selector, calling method, rule), caching the enclosing receiver too — which works only because its class id is per class *object* | a class id in the object header |
| V8 | Bytecodes carry a feedback-slot index into a `FeedbackVector` that hangs off the closure, per context, not off the shared, immutable bytecode, and is allocated lazily once a function has run about 1 KB of bytecode; up to 4 maps per site | a global stub cache, primary and secondary tables | the map, the first word of every object |
| HotSpot | Interpreter: none — `invokevirtual` resolves once to a vtable index in the constant-pool cache, since a Java hierarchy's vtable layout is fixed at link time; the interpreter frame carries a method-data pointer into the method's `MethodData`, which profiles `TypeProfileWidth` (2) receiver types per site. Compiled code: a monomorphic `CompiledIC` | vtable and itable stubs | the compressed klass pointer in the header |

For V8 and HotSpot: [A lighter V8](https://v8.dev/blog/v8-lite) (lazy feedback
allocation), [An Introduction to Speculative Optimization in
V8](https://benediktmeurer.de/2017/12/13/an-introduction-to-speculative-optimization-in-v8/),
[Overview of CompiledIC](https://wiki.openjdk.org/spaces/HotSpot/pages/11829292/Overview+of+CompiledIC+and+CompiledStaticCall),
[TypeProfile](https://wiki.openjdk.org/display/HotSpot/TypeProfile) and
[MethodData](https://wiki.openjdk.org/spaces/HotSpot/pages/13729947/MethodData)
on the OpenJDK wiki.

**A cache guards on the application, not on the class object**
(`r[vm.dispatch.guard-names-dependency]`). Two `Inner` instances from
different `Outer` instances have different class objects, as §6 requires,
but the same application, so a site that sees both stays monomorphic. This
is recorded because the obvious key — the class object — is
the wrong one, and a cache keyed by it would never hit on a nested class.
Primordial Soup's per-class-object id is that key, and the price is visible in
its implicit-receiver cache above.

### 3a is built

See "Primitives" above.

### 3b — The caches

Every send the optimized lowering compiles probes a cache at its own call
site; a miss probes a global cache; only a miss there runs the lookup
(`interpreter/inline_cache.rs`). Built on 2026-09-16 by its
[plan](../superpowers/plans/2026-09-16-0950-ns-next-inline-caches-3b.md), and
refined by the step before 3c ("Decisions" below). Two rules of the design as
built here still hold and are described where they apply: a private lexical
site is guarded on N's application ("The private rule, decided once per
site"), and a block's family size is its own subtree's ("Code families").
Three others the plan settled no longer exist, and a reader of that plan
should not look for them: a vacant lexical site *may* read the global cache,
since its `Lexical` key carries N's application ("The global cache"); a
`super` send's handler target re-checks no factory, since §6.3's factory
entry and §3.2's flat metaclass leave a factory reachable only on the
receiver's own metaclass, which the guard — that metaclass's instances id —
determines; and the
decoder requires no dense call-site numbering on the wire, because it assigns
a family's numbers itself ("Bytecode and image").

Open: [issue 353](../issues/0353-fresh-range-refusing-range-past-u32-and-decoded.md),
`fresh_range` refusing a range past `u32`, and a decoded closure's base
write-back, have no test.

#### The state lives per heap

The cache entries live in a table the step state owns (`Mutator.caches`, an
`InlineCaches`), not in the shared `CompiledCode`, which stays immutable. This
is V8's split — shared bytecode, feedback per context — reached the way
HotSpot's interpreter reaches its `MethodData`: the running activation carries
an index into the table, `feedback_base`, and a site's entry is
`sites[feedback_base + call_site.number]`. It follows from invariants this
repository already holds:

- A per-heap id in shared code would mean nothing in another heap, and would
  answer a *different, valid* application there — the failure `CLAUDE.md`
  describes for handles. Kept in the heap's own table, a cache cannot be
  reached from another heap at all.
- Code shared behind an `Rc` holds no handle ([memory.md](memory.md), "What the
  collector traces"), and needs no `Cell` or `RefCell`: every step already has
  `&mut Mutator`, so an entry holds an `Rc<MixinMethod>` and a hit pays no
  borrow check.
- Invalidation is resetting one table.
- `CompiledCode` stays immutable, which suits a later actor, running on a heap
  and a thread of its own, and an artifact, whose code is written without
  any feedback state and never needs rewriting.

The cost is bookkeeping: a stack frame and a closure (a fixed field) carry a
`feedback_base`, and so do `vm::run`, in a local beside the running code, and
the `Handoff` a switch writes. This repository has measured layout effects of 4–8% from
a single field on `Step`, so the field was measured on its own before
anything read it, and came out level with its parent on all seven sources in
two sittings ([execution.md](execution.md), "What the inline caches moved").
`Step::Method` carries a base too, in padding it already had:
`Result<Step, Signal>` stays 56 bytes in a release build.

#### The dispatch id

The id (`mixin::DispatchId`) is a dense number of 22 bits, minted per heap
by an allocator in the `Mutator` (`Mutator.dispatch_ids`, `heap/ids.rs`'s
`DispatchIdAllocator`) when `apply_mixin` creates an application —
one per application, for its instances (`MixinApplication.dispatch_ids`,
`DispatchIds.instances`). There is no second, class-side id: a class
object's class is its metaclass (§3.2), an application of its own, so a
class object's id is that metaclass's instances id like any other object's,
and its behaviour — its class side, the factory among its members, then
`Class`, `Behavior` and `Object` — is what that application's lookup finds.
A class object keeps no copy of it: allocation and restamping read it off
the application the class object's application field names
(`Heap::header_dispatch_id`), without cloning its `Rc`.

**The id a guard reads is in the object header**
(`r[vm.dispatch.header-guard-stamped]`), its bits 0-21
([object-model.md](object-model.md), "The object layout"), stamped
at allocation from the object's class's instances id — an instance's from its
class, a class object's from its metaclass — and restamped by
`Heap::object_set_class` when `Mutator::attach_metaclass` changes a header, so
`Heap::dispatch_id(value)` answers an object's from its header word -- read
from the object space at the handle's offset -- and a guard is that
read and one compare, for instances and class objects alike. It is where V8
(the map), HotSpot (the klass pointer), Cog (the class index) and Primordial
Soup (the class id) keep their answer. For an immediate -- `nil`, a boolean, a
`SmallInteger` or a `SmallFloat64` -- it is a table indexed by the word's tag,
and for the constant tag by the constant (the heap's `immediate_dispatch_ids`),
which the bootstrap fills from the builtin classes; a boxed `Float` or a
`LargeInteger` is an object and carries its own.

The header holds a copy, so every place a class's application changes must
restamp (`r[vm.dispatch.header-guard-stamped]`):
`Heap::class_set_application` walks the space and restamps every live
instance of the class along with the class object itself. The decoder
does not use that path, since a walk per class record would be quadratic in
a count the image controls: `rebuild_applications` installs each class
record's application without the walk (`Heap::class_install_application`),
and one pass afterwards stamps every decoded object (`Heap::stamp_dispatch_ids`).
A decoded record carries `DispatchId::NONE` from the moment it is filled
until that pass — its class may not have its application yet — and nothing
dispatches on it in between. A decoded image rebuilds its applications
through `apply_mixin` ([image-format.md](image-format.md), "What is *not*
serialized"), so an id never comes from its bytes. The id is not a handle,
so the tracer does not see it and a move carries it along. `become:` swaps
no ids: it is an eager bulk forward, so once it ends no reference names a
forwarder, every target keeps its own id, and every inline cache entry it
could make stale is vacated ("Invalidation" below;
[object-model.md](object-model.md), "`become:` is an eager bulk
forward"). In a debug build
`Heap::dispatch_id` recomputes the id from the class on every read and
asserts that the header agrees, so a missed restamp fails the first test
that dispatches on the stale object. Outside `heap.rs` nothing knows where
the id lives: every read goes through `Heap::dispatch_id` or
`Heap::class_dispatch_ids`. Three values are reserved, at the low end
(`r[vm.dispatch.reserved-guards]`):
`DispatchId::NONE`, 0, which a value whose class has no application answers
— only a crafted image makes one — and which is never cached;
`DispatchId::VACANT`, 1, which guards a site state and which no value
answers; and `DispatchId::FORWARDED`, 2, the guard the bulk forward stamps
on each forwarder, never minted, so that a cache could never hit on one --
and no send meets one, since the forward is eager
([object-model.md](object-model.md), "The reserved guard values sit at
the low end"). The allocator mints the smallest id a full collection freed,
else the next never minted, from 3 and below 2^22; once every one is in
use it hands out `NONE`, so that application runs uncached, and requests a
full collection, which gives back the ids of the applications nothing
names any more ([object-model.md](object-model.md), "An application has
two ids").

#### Resolve, then act

In `interpreter/resolve.rs`, a send's decision is split in two.
`resolve_public`, `resolve_lexical` and `resolve_super` are the lookups of "The
three lookup algorithms" and "Resolving a lexical send at run time", their order
and their rules unchanged, and each answers a `Resolved`: what it found, with
its defining class as a handle, and the `Chain` it was found on — `Public`,
`Protected`, `Private`, `Super`, or one of the handler chains,
`DoesNotUnderstand` and `SuperDoesNotUnderstand`. A class object needs no
chain of its own: its public and protected lookups start at its class, its
metaclass, like any object's. The
chain says which class object the defining class is counted from. A
`Resolved` is one of:

- `Method` — the method and its defining class; a primitive method's row is
  on the method ("Primitive methods" above);
- `Slot` — an accessor's kind and absolute field, fixed by the application
  the lookup walked;
- `NestedClass` — the mixin and its declaring class, and the hidden slot's
  absolute index when a cache hit brings one;
- `Primitive` — the primitive and its level: a mirror row, found only on the
  mirror's class;
- `Factory` — §6.3's primary factory, an entry of the receiver's metaclass
  mixin, with its body (`compiler::factory_body` of its arity, which the
  entry carries) and the class object §6.3 instantiates: the receiver. Honoured
  only when the lookup found it on the receiver's own class, its metaclass
  (`resolved_for`), on the `Public` or `Protected` chain; found anywhere
  else — which only a crafted image can arrange — it is `Unhandled`;
- `Unhandled` — nothing handles the send, not even `doesNotUnderstand:`.

A `doesNotUnderstand:` handler is a `Method` or `Slot` on a handler chain
rather than a variant of its own. It is never a `Primitive`: `Object`'s
handler is a kernel method, and the mirror answers no `doesNotUnderstand:` of
its own, so a `Primitive` on a handler chain, which only a crafted image could
arrange, is the unhandled send's error (`act`, `interpreter/resolve.rs`). `act` turns a `Resolved`
into the `Step`, value or signal. The uncached path is literally
`act(resolve(…))` (`Mutator::decide_send`, `sends::decide_lexical_send`,
`sends::decide_super_send`), the cached one `act` on a `Resolved` rebuilt
from an entry, so there is one place that executes a target, and a hit
cannot do anything a miss would not. **A cache records what the lookup
decided; it never decides** (`r[vm.dispatch.cache-records-lookup]`). Every
detour a lookup takes ends in a resolution
too: a lexical send whose `lookupProtected` finds nothing falls to
`resolve_public`, class side and `doesNotUnderstand:` included, and what it
ends in is what is recorded. That is what makes the uncached reference
lowering a valid oracle for the cached one ("Verification" below). A release
`Resolved` is 24 bytes, pinned. `act` is `#[inline(always)]` into its
callers, and its handler arms are out of line and `#[cold]`, so only the hot
half is duplicated into the sends.

#### An entry

An entry (`CacheEntry`) is a guard id and a `Target`, the `Resolved` it
records with every handle taken out:

- `Method` — the method, its family's `feedback_base`, its level and its
  chain;
- `Slot` — the absolute field index, the accessor's kind and its chain;
- `NestedClass` — the mixin, its level, its chain and the absolute index of
  the hidden slot its class is cached in, in the layout of the application
  the entry's guard names (`nested_field`): the receiver's for a public or
  protected site, N's for a private one, and S's for a `super` one, whose
  guard is S's application: a hidden slot's index is the same in every
  application over the one that declares it, since an application's
  `nested_slot` extends its superclass application's; and, for a private
  or `super` site, the guard a receiver must have for that slot to be its
  own -- N's application's, or the running class's instances' -- when the
  receiver the entry was filled for has it, `DispatchId::NONE` otherwise
  (`nested_guard`), which the cell carries above its chain start for the
  guarded nested-class stub, as a private or `super` slot entry's; the
  mixin and that guard lie behind one `Rc` (`NestedClassRecord`), so that
  a target stays 16 bytes (`an_entry_stays_the_size_the_caches_were_measured_at`);
- `Primitive` — the primitive, its level and its chain;
- `Factory` — its chain and the factory's body, which the lookup found
  on the receiver's own metaclass, so a hit pushes it without reading the
  method table: §6.3 instantiates the receiver, which the guard already
  names, so there is no level to count;

and three states a site can be in, each guarded by `VACANT`: `Vacant`,
`Polymorphic` (a block in the pool below) and `Megamorphic`. An entry holds
no handle (`r[vm.dispatch.caches-hold-no-handle]`). The defining class is a
class object per enclosing instance, so it
is not recorded but recomputed on a hit, `level` superclass steps from the
chain's start (`chain_start`): the receiver's class for `Public`, `Protected`
and `DoesNotUnderstand` — for a class object, its metaclass — N itself
for `Private`, and S (`sends::super_start`), for the two `super`
chains. `level` is 0 in the common case, and a target more than `u16::MAX`
levels up is not recorded; nor is `Unhandled`, nor a slot that answers as a
`super` send's `doesNotUnderstand:`, whose receiver is checked at every send
(`Mutator::check_super_handler_slot`). A release `Target` is 16 bytes
and a `CacheEntry` 24, both pinned: an `Rc` needs a pointer-sized payload
beside the 4-byte guard. A 16-byte entry that holds an index instead of an
`Rc` was measured and not adopted (below).

#### A site's states

A site's states (`InlineCaches::advance`) go vacant → monomorphic →
polymorphic, up to 4 entries in the order first seen → megamorphic, and a
megamorphic site stays so until an invalidation. A site's first entry is
inline in the table; the second receiver id it sees takes a block of 4
entries, 96 bytes, from a pool in the `Mutator` (a freed block first), moves
the first entry into it and leaves the site naming it; the fifth makes the
site megamorphic and returns its block to the free list. A miss whose guard a
monomorphic site or a block already holds — possible only when that entry
could not be rebuilt for this receiver, which only a crafted image causes —
replaces that entry rather than taking a second slot. That is Strongtalk's
and V8's shape, with V8's width. Beyond the speed of a polymorphic hit, a
site's entries are the receiver-type profile the optimizing JIT (road step 9)
will read, which is what Strongtalk's interpreter caches are for. Two kinds
of site go polymorphic only when a mixin is applied more than once: a `super`
send, whose target depends only on S's application (`sends::super_start`), and a
lexical send the private rule decides (below). And some are polymorphic by
nature: `true` and `false` are instances of two builtin classes, so every
site that is not inlined and sees both is bimorphic.

Every transition -- vacant to monomorphic, monomorphic to polymorphic,
polymorphic to megamorphic -- is traced in the category `caches`, with
its selector, its site and the receiver's class: `advance` answers the
transition it made, and its callers on the miss path record it, the hit
path untouched ([developer-tool.md](developer-tool.md), "Stage 1:
tracing").

#### The global cache

The global cache (`GlobalCache`) has 512 two-slot groups, 1024 entries in
all, keyed by (dispatch id, selector, rule) — the rule `Public`, `Lexical`,
`LexicalPrivate` or `Super` (`CacheRule`), since one id and selector resolve
differently under §5.5, §5.9 and §5.10. `Lexical` carries a payload, N's
application (its `instances` dispatch id) — `DispatchId::NONE` where it is
not yet known — so the key needs no separate component for it:
§5.9's private rule is a function of N and the selector alone, never of `o`,
so a `Lexical` entry recorded for one N is right to reuse only at a site
whose own N matches, and this is what lets a still-vacant lexical site read
the cache at all before it has resolved anything ("The private rule, decided
once per site" below). It is every site's miss path, probed before a lookup
runs, and the only cache a megamorphic site consults, as Cog's open PICs
probe the method cache and Strongtalk's miss handler its `lookupCache`. A hit
there moves the site's state on.

One hash picks a key's group — unlike 3b's two independent probes, at the
two halves of one hash, anywhere in the table — and the group's two
adjacent slots are one cache line's worth of probing. Strongtalk's
`lookupCache`, `lookup_probe`/`lookup`
(`prior-art/strongtalk/vm/lookup/lookupCache.cpp:188-205,231-242`): the read
keeps the group least recently used, not the insert. A hit at the first
slot answers in place; a hit at the second slot swaps the two before
answering, promoting the key just used. A miss (`insert`) writes a key
already at the first slot in place; otherwise the first slot's entry moves
to the second, discarding whatever the second held, and the key is written
into the first. That "otherwise" always means "not in this group at all":
every caller runs a `get` for the same key first, and a `get` that hit the
second slot promoted it, so `insert` can never find the key there. The arm
is written to handle it regardless — the displaced first entry overwrites
the second, so no group can come to hold one key twice — rather than
asserted against on the send path. The two together keep the more recently
*used*, not merely the more recently inserted, of two colliding keys — the
property 3b's insertion did not have: it evicted the first probe whatever
its use. Only a `get` promotes, the interpreter's and the miss leaf's:
machine code's megamorphic stub reads the cache's mirror and writes no
row, so a second-slot hit there leaves the group's order as it was, and a
key used only from machine code ages as though it were unused (below,
"The cells beside the entries"). Rejected: writing both probes, as Primordial Soup's
`InsertOrdinary` does (half the capacity); zapping the other probe on
insert, as Cog does (discards other keys for a reason particular to Cog).
`bench_megamorphic.ns` measures the probe this buys — one hash and one
cache line per send of a megamorphic site, instead of two hashes anywhere
in the table — not the eviction rule: the whole program fills 27 of 1024
entries, five of them its megamorphic `value` site's own, and 27 keys over
512 groups collide less than once on average while eviction needs three
keys in one group, so on the hot path almost certainly nothing is evicted.
An eviction-rule comparison needs cache pressure (a small
`NS_NEXT_GLOBAL_CACHE_ENTRIES`, or many more hot keys than this fixture
has), and no measurement has supplied it, so the rule rests on Strongtalk's
precedent rather than on numbers of this runtime's own
([execution.md](execution.md), "What the step before 3c moved"). An entry is
32 bytes, so the cache is about 32 KB whatever the program's size. Its
number of groups is a power of two, 512; a debug build takes a size in
entries from `NS_NEXT_GLOBAL_CACHE_ENTRIES`, which the suite uses to run
every fixture with a cache of one group, where every insertion contends for
the same two slots.

Open: [issue 267](../issues/0267-the-global-cache-replacement-rule-is-unmeasured.md),
the global cache's replacement rule is unmeasured.

#### The cells beside the entries

Machine code reads the caches as data, not as the entries themselves, which
lie in `Vec`s inside the mutator: every site's entry, every slot of a
polymorphic block and every global cache entry has a **cell**
(`inline_cache/cells.rs`), in a reservation of its own at a fixed address
([memory.md](memory.md), "The cells' reservation"), written in the same
function that writes its entry -- `advance`, `fill`, `invalidate`,
`forget_freed`, `forget_families`, the global cache's `get` (whose
promotion swaps the two rows with their entries), `insert`, `clear` and
`retain`. A site's or a block slot's cell is four words: the guard the
send compares -- the receiver's dispatch id, but for a `super` and a
private lexical site S's or N's *application word*, the word the class
object holds, which machine code reads without a table -- the entry
address machine code calls, the `level` the hit walks up and the chain's
start (`ChainStart`: the receiver's class, N or S, from the rule) in
the low two bits of its word, above them, for a private or `super`
slot accessor's entry, the guard the entry recorded for its receiver,
which the accessor's stub compares a receiver's guard with -- a copy of
the entry, as every word of the cell is; every reader masks the start
(`Cell::start`). A vacant, polymorphic or megamorphic site's cell guards nothing:
`VACANT_GUARD` is all ones, which no compared word is (a header's guard
has 22 bits, an application field a `SmallInteger` or `nil`), not
`DispatchId::VACANT`'s 1, which a class of application 0 holds; a
polymorphic site's cell names its block in `level`. The **global cache's
mirror** is one row of eight words per entry -- guard (the key's dispatch
id, for every rule, since that is what `GlobalCache::group` hashes),
selector, rule word (`rule_word`: the rule's two-bit tag, a `Lexical`
rule's N id above it), entry, level, chain start -- in the order of the
entries, so the megamorphic stub probes the group the cache would. A
cell's entry address is a function of its entry -- its guard and its
`Target` -- and the JIT's state alone ([execution.md](execution.md),
"Sends, returns and the exit that materializes"): the guard, since a
cell guarded by the receiver's dispatch id names the optimized copy
customized for that receiver's application at the target's level, and
a `super` or private lexical cell, whose guard says nothing of the
receiver, the body's dispatching entry once it has a copy
([execution.md](execution.md), "Speculation", "The key and the
copies", "The dispatching entry"). So a cell copies what the lookup
decided and decides nothing; when the JIT's state changes under an
entry -- its callee compiled since the cell was written, found never to
be compiled, a body abandoned or revived, a copy installed, retired or
invalidated -- the cells it
reached are written afresh from their entries (`refresh_cells`,
`refresh_cells_entering`, `refresh_all_cells`), and when its machine code
is freed or moved, the cells that named it: a compaction of the code zone
remaps every cell's entry address through its plan before any byte moves,
a freed body's to the miss stub (`InlineCaches::remap_cell_entries`;
[execution.md](execution.md), "The code zone"). A block's activation is
no entry's target: a `value` send's entry names `Closure`'s method, whose cell names a closure stub,
and the stub finds the block's machine code by the closure's code id in
the machine entry table ([execution.md](execution.md), "Stage 4:
closures, non-local return, allocation and the barrier"), never through
a cell. In a debug build every
`NS_NEXT_STRESS_COLLECT_NURSERY` scavenge first checks every cell against its
entry (`InlineCaches::verify_cells`) -- a vacant entry's cell whole, its
entry word 0 as well as its guard, since the polymorphic stub jumps to
the entry of a cell whose guard is vacant -- allowing only a miss stub's
address where the callee has been compiled since. Past 6,291,456 sites a
family runs uncached, and the mirror holds at most 2^20 entries.

#### Code families

A family is one root body — a method, an instance initializer, a superclass
clause or its message — with every block nested in it. Its sends are numbered
densely from 0 in emission order, blocks included, and the number is the send's
`CallSite` ([compiler.md](compiler.md), "Safepoints and call-site identity").
Each body records its `family_size`, one past the highest number among its own
sends and its nested blocks' sizes. A block's is therefore its own subtree's,
not the whole family's — a block is compiled, and its `CompiledCode` finished,
before the root that contains it — which bounds every site the block can run,
all the check below needs; the root's is the family's. A family gets a
contiguous range of the table the first time its root is activated
(`InlineCaches::base_for`, keyed by the root body's identity), so a table that
code never ran stays unallocated, as V8 allocates a feedback vector lazily, and
a body with no sends takes no room. `feedback_base` reaches an activation this
way:

- A method: a hit carries its target's base in the entry, which the miss that
  filled it asked the map for; an uncached decision leaves it `NOT_ASSIGNED`,
  and `push_step` asks the map.
- A block: `MakeClosure` copies the creating activation's base into the
  closure's feedback-base field, since both belong to one family, and the
  block's activation takes it from there — no probe per closure, which `bench_block.ns` would
  pay.
- A factory, an initializer, a superclass clause: the map, per push. The
  design let a `Factory` entry carry the bases of the bodies its
  instantiation runs, should the map show on the instantiation benchmarks.
  It is not built, and whether the map shows was not measured: no task
  isolated its cost (the whole step still made the three instantiation
  sources 4.3–7.8% faster than 3a's head).
- A closure decoded from an image carries `NOT_ASSIGNED`, since a base is
  never serialized, and is given a fresh range of its own `family_size`
  (`InlineCaches::fresh_loose_range`) when it is first activated, written
  back into its feedback-base field. Any range of that size is a correct
  one. The range is no family's, so it is recorded on its own
  (`InlineCaches.loose_ranges`), start to size; a block without sends
  takes base 0 and no room, as a body without sends does.

**A family's range is reclaimed** (`r[vm.dispatch.family-range-own]`). The
map holds each family's root body (`Family`), so that the body's address, its key, is never another body's
while the entry lives. A full collection drops every family whose root body
only the map holds and whose base no marked closure and no activation
names (`InlineCaches::forget_families`, from `Mutator::reclaim_ids`): such
a body can never be activated again, and a range freed under a live
closure or activation of the family would be filled by another family's
sends, whose hits would act on them. A decoded closure's range is freed by
the same rule, once no marked closure and no activation names its base.
The dropped family's sites and polymorphic blocks are vacated, so a family
given the range again starts with empty sites, and the range joins the
free ranges, kept by start and merged with their neighbours; `fresh_range`
takes the first free range that fits, its remainder staying free, else
appends to the table, and a free range at the table's end truncates it. A
family's root body can be held by a cache entry -- its own sites', for a
recursive method, or another family's -- and the family lives until the
entry is vacated: by the scrub of the application the entry names
("Invalidation" below), by an invalidation, or, for an entry of a family
the same collection dropped, by the next collection.

**The ranges slide at a full collection**
(`r[vm.dispatch.slide-rewrites-every-base]`), so that the site table's size
follows the live families, not the most it ever held.

- **When.** After `forget_families`, a full collection slides the live
  ranges down when the free ranges cover at least a quarter of the
  table, the code zone's fraction ([execution.md](execution.md), "The
  code zone"), so neither table compacts for a hole of a few entries. A
  debug build's stress mode `COLLECT_HEAP` (`NS_NEXT_STRESS_COLLECT_HEAP`)
  slides whenever any range is free, so that the stress gate runs every slide.
  The slide (`InlineCaches::plan_slide`, a `SiteSlide`) packs the live
  ranges -- every family's and every decoded closure's -- from 0 in
  ascending order; a base is moved by a binary search over them
  (`SiteSlide::remap`), and `NOT_ASSIGNED` and 0, a body without sends,
  keep their base.
- **Every holder of a base is rewritten**, within the same full
  collection (`World::collect`), between `reclaim_ids` and the end of the
  compaction: the moved ranges' entries and cells move down in ascending
  order (a polymorphic block is named by its number and stays), the
  table is truncated to the packed end, and no range is free any more;
  then every `Family.base`, every decoded closure's range and every
  method target's `feedback_base` in a site, a polymorphic block or the
  global cache (`InlineCaches::apply_slide`); then the heap's holders,
  in the compaction's own walk (`Heap::compact_with`) -- each closure's
  feedback-base field, and each frame header's on the activation stack.
  A suspended activation keeps no base, deriving it again when it
  resumes (`Mutator::resume_frame`), and a continuation holds none, so
  neither side table is written. The run loop carries the running
  frame's base across the safepoint in `FrameRegisters`, and reads it
  again from the frame after the safepoint (`vm::run`).
- **A moved family keeps its machine code**
  (`r[vm.machine.moved-base-rewrites-code]`). A compiled send addresses its
  cell from the base its body was compiled against, and a closure's
  template carries the base as an immediate, so, after the heap's holders
  took the new bases, every such place in every installed body is
  rewritten, from a list the body keeps, with the base in its machine
  entry row (`Mutator::rewrite_code_of_moved_bases`;
  [execution.md](execution.md), "The code of a moved range is
  rewritten"). No code is freed and no cell written: the bodies and
  their entries stay where they are, and a frame stopped in one goes on
  in it. Machine code never runs here: the collection runs at the
  safepoint or between runs. The other way, addressing the cells from a
  base register, would load the base for every send or keep it in a
  register of its own.
- **Code compiled against a freed range goes with the range**, in the
  same collection and also when nothing slides
  (`Mutator::free_code_of_freed_ranges`, over the starts
  `InlineCaches::forget_families` answers), or the next family in the
  range would share its sites with code compiled for another. A family's
  code dies with its root body; what is left is a block's body compiled
  against a decoded closure's range, which its method keeps alive. So
  every base a slide meets lies in a live range, which a debug build
  asserts.

`CacheStatistics` counts the slides (`site_slides`), the sites they moved
(`sites_moved`) and the decoded closures' ranges still recorded
(`loose_ranges`).

Open: [issue 113](../issues/0113-factory-and-initializer-push-probes-family-map-for.md),
a factory and initializer push probes the family map for its base.

#### `site_index`'s rule

A send whose number lies outside its code's family runs uncached
(`r[vm.dispatch.site-within-family]`). `CallSite::UNCACHED`, the number every
reference-lowering send carries, is `u32::MAX`, which no family size reaches,
so the same test makes all of those uncached; a table that cannot grow to a
family's range answers `NOT_ASSIGNED`. Every read of the table is a checked
`get`, so no crafted artifact can make it panic or index out of range.

#### A send, step by step

A send runs step by step in `interpreter/inline_cache.rs` (`send_public`,
`send_lexical`, `send_super`). `vm.rs` passes only the running activation's
`feedback_base`, its code's `family_size` and the instruction's `CallSite`,
so it gains no dispatch logic:

1. The site's index; none means the uncached send.
2. The key (`SendKey`). `SendPublic`: `dispatch_id(receiver)`; for a class
   object that is its metaclass's instances id, which covers the order of
   the whole lookup — class-side members and the factory, then `Class`,
   `Behavior` and `Object`. `SendLexical`:
   `o = kth_enclosing_object(...)`, then `dispatch_id(o)`, or N's instances
   id at a private site (below). `SendSuper`: the instances id of S's
   application, S being where the lookup starts (`sends::super_start`: the
   superclass of `current_class`, for every code); the receiver stays `self`,
   the key carries `current_class` beside S for a nested-class hit (below),
   and a send with no `current_class` or no superclass runs uncached, which
   is where its two errors are raised. The key is keyed on S because
   §5.10's resolution depends on S alone; for every cached send S is a
   function of the running class's application, so keying on either is
   equivalent. `SendInlinable` is emitted only by the reference
   lowering and runs uncached (`decide_send`). A non-private lexical send's
   rule carries a payload, N's instances id, `DispatchId::NONE` until it is
   filled -- computed lazily, only once a miss is certain (`miss`'s
   `lexical_of` closure), so a hit never pays for it.
3. The site's entry: if its guard matches, the target is rebuilt
   (`materialize`) and acted on. That is the monomorphic hit, inline in
   `vm::run`; everything after it is `miss`, out of line.
4. `Polymorphic`: the block's entries, in order.
5. The global cache; a hit there is acted on, and the site's state moves on.
   A still-vacant lexical site reaches this too (`send_lexical_first`), by
   probing the two rows N's decision could have filled, before it resolves
   anything ("The private rule, decided once per site" above).
6. `resolve`; its resolution is recorded in the global cache and at the site
   (`fill`), then acted on. A key whose id is `NONE` is never recorded.

A target that cannot be rebuilt for this receiver — a level past the top of
its chain, which only a crafted image makes — is a miss.

What `act` does, per resolution: `Method` runs a primitive method's leaf
first, read off the method ("Primitive methods" above), and otherwise answers
`Step::Method` with the target's `feedback_base`; `push_step` still checks
the arity. `Slot`
reads or writes the field without an activation (`decide_slot_accessor`).
`NestedClass` calls `nested::nested_class` with the declaring class and the
entry's index, which a hit brings only when the guard fixes the receiver's
application -- always on a public or protected site, on a private one only
for a receiver whose own id is the guard, and on a `super` one only for a
receiver of the running class's application, which the key carries as
`current_class` and whose chain contains S -- which `materialize` compares.
A filled slot at that index is the answer, one load
without the accessor's two hash lookups (`Heap::known_mixin_id`,
`MixinApplication::nested_slot`); an empty one, one whose creation is
underway, or a send without an index takes the accessor's own path, which
finds the index afresh. Creating a class still runs its clause as a step. `Primitive` calls `builtins::execute`,
which for a mirror row never answers `None` — a declining leaf runs the send's
failure block ("A primitive can fail" above). An entry whose primitive
method's leaf declined stays, as Cog keeps a method whose primitive
failed. `Factory` answers a factory activation of the entry's body on the
receiver (`Mutator::decide_factory`, `Step::Factory`), re-checking nothing
the lookup decided — §3.2's flat metaclass leaves the entry reachable only
on the receiver's own metaclass, which the guard determines. The body's
`AllocateInstance` reads the class object's builtin field
(`Heap::class_builtin`) off the receiver on every instantiation, because
`Array` needs an object of the indexable format, `String` one of the byte
format and `Symbol` a refusal, and no entry carries which kind of instance
to build ("Every target is a function of its key and its site" below;
[object-model.md](object-model.md), "Instantiation"). A
handler target builds the message array per send and calls the handler, and
nothing is checked ahead of it.

Open: [issue 252](../issues/0252-sendkey-word-for-current-class-is-not-isolated.md),
`SendKey`'s word for `current_class` is not isolated by a measurement.

#### Every target is a function of its key and its site

That is the property the entries rest on
(`r[vm.dispatch.key-covers-every-dependency]`), and a lookup that also reads
something the key does not cover re-checks it in `act`. The plan audited
every read `resolve` and its callees make: the only ones the key does not cover are
the class object's builtin field, which the factory body's allocation
(`instantiate::allocate_for_factory`) re-reads off the receiver on every
instantiation rather than trusting an entry, and a primitive's payload check,
which `builtins::execute` re-runs on every send. Whether a method is a
primitive method is not such a read: it is a property of the method the entry
records, and `act` reads it off that method on every send. A class object's factory
selector is no longer among them: §6.3 makes it the selector the entry is
filed under in the metaclass's method table, which the guard covers.

A nested-class entry's hidden-slot index is no such read either: it is a
function of the application the guard names, and a private hit uses it only
for a receiver of the guard's application, a `super` hit only for one of the
running class's, whose chain contains S -- which each compares first, and
machine code's guarded nested-class stub compares the receiver's guard
with the one the entry recorded, one of those two.
What the slot holds is read afresh on every send.

A class object's own `class` field is not such a read: it is the metaclass
the lookup starts from, and the guard is that metaclass's instances id, so
the key covers it as it covers an instance's class.

#### The private rule, decided once per site

Whether §5.9's private rule applies
(`r[vm.dispatch.privacy-decided-once-per-site]`) depends on N alone, the class
declaration `k` levels out from the running method's class, and it is not
known at a still-vacant site until N is. What a first resolution finds decides the site
for good: a `Private` resolution makes it a private site, anything else a
non-private one, and its transitions keep the decision. A non-private site is
guarded on `o`'s id, and a hit never computes N. A private site is guarded on
N's instances id, under the `LexicalPrivate` rule, and computes `o` and N
(`kth_lexical_class`) on every send. It is guarded rather than fixed because
one mixin applied under two superclasses gives N two applications with
different inherited slots, so a private slot accessor's absolute field
differs between them; such a site goes polymorphic on N's applications,
however many classes `o` has. The guard is also what makes a crafted image
safe: a site whose N changed simply misses, and `fill` refuses to record a
resolution whose privacy is not the site's, so a crafted site gets wrong but
safe behaviour, never a panic. `image::decode::verify_mixins` therefore needs
no check that code and N agree: nothing assumes a relation between them.

**A still-vacant lexical site may read the global cache**, and what makes that
safe is N's application, carried as the `Lexical` rule's payload
(`CacheRule::Lexical(DispatchId)`, `DispatchId::NONE` where it is not yet
known; every other rule needs none). Without it an entry keyed by `o`'s id
alone could have been left by a site whose N declares nothing private, and be
wrong for a site whose own N does. With it, a hit under
`(o, selector, Lexical(N))` is right regardless of which site left it, since
§5.9's private rule is a function of N and the selector alone, never of `o`.
So `send_lexical_first` probes two rows before resolving anything — N's own
`LexicalPrivate` row, keyed by N alone, then the `Lexical` row keyed by `(o,
N)` — and resolves independently only when both miss. A monomorphic *hit* at
an already-decided non-private site still never computes N: `cached` hands
`miss` a `lexical_of` closure that computes it lazily, called at most once,
only once a miss is certain.

#### No new error text

Every error comes from the same paths as before the caches, inside `resolve` or
`act`, word for word; a hit produces exactly the step, value or signal the
uncached path would (`r[vm.dispatch.cache-records-lookup]`).

#### The initializer cell

An initializer invocation -- `InitializeInstance`, `InitializeSuperclass`,
`InitializeAppliedLevel` -- decides which initializer body runs, on which
level, or that none does ([object-model.md](object-model.md),
"Instantiation"). Each takes a call site among its family's sends
(`r[bytecode.call-site]`; `Instruction::feedback_site`), so its decision has
a slot of the site table, the *initializer cell*, an entry whose target is
`Target::Initializer` and whose records (`inline_cache/initializers.rs`,
`InitializerSite`, an `InitializerRecord` each) lie beside the site table
at the site's index, stamped with the stamp the target carries -- a reference in the target
would make every write of any entry drop it, which grew `vm::run` by about
450 instructions past the codegen gate's budget -- each what a
decision answered: the instance -- the
chain runs no code -- or the body, how many superclasses above the start
its level is, whether it takes the invocation's arguments or none, the
family range it was entered with and whether machine code may call it. A
factory's body, one per arity, numbers its `InitializeInstance` 0 under
both lowerings; a host's instantiation runs the class's own factory body
where it takes that many arguments, and otherwise the one body of the arity
the mutator keeps (`Mutator::host_factory_bodies`), so that its cell is the
same at every instantiation. The reference lowering numbers no other, and
decides every time.

**The key is the application of the class object the decision starts at**
(decided with the user on 2026-12-03): the factory's receiver for
`InitializeInstance`, the class `steps` above the frame's current class for
the other two. `Mutator::apply_mixin` keys an application by its mixin and
its superclass's application, so the chain of applications above the start
is fixed by the start's, and every fact of a mixin the decision reads --
its facts, its bodies, its factory's arity -- with it. What two class
objects of one application can differ in is per class object: an applied
clause (a level a `<:` clause added, or a body-less declaration's class
object), a named class, a superclass of another application than the
application's own superclass, or none, and the primary factory its
metaclass gives it. Each application carries a regularity
(`mixin::ApplicationRegularity`): `Regular` while every class object made
for it conforms -- none of those differs from the application's -- and
carries the primary factory the first one did, `Irregular` for good once one
does not, or once a setter changed one of its class objects in place
(`Heap::class_changed_in_place`) -- but in an install's commit, which
re-applies every class object of a class alike: there the applications
whose class objects it changed, and those whose class objects' metaclass
it changed, are made `Unjudged` at the commit's end and judged afresh over
their class objects (`Heap::rejudge_changed_applications`), so that an
install leaves a class it did not make irregular `Regular`. Judging starts once the boot has given
every class object its metaclass (`Mutator::judge_every_class_object`), at
the end of `bootstrap` and of an image's decoding, which fills its class
objects in place with judging off; from then on `Mutator::new_class_object`
judges each class object it makes, and every place that makes or changes one
-- a level a `<:` clause adds, a body-less declaration's class object, an
install's commit -- vacates every initializer cell when an application
turned `Irregular` (`Mutator::vacate_for_irregular_applications`), or, at
a commit's end, when one that was `Regular` is judged otherwise or with
another factory, which
the interpreter's first use of a cell also does, since an application can
turn while a cell is warm; a host that changes a class object through one
of `Heap`'s public setters has the cells vacated at the end of its entry
(`Interpreter::enter`), since machine code compares a record inline
without reading whether an application turned.

**A record holds what its decision read, and no more** (decided with the
user on 2026-12-04). `InitializeInstance`'s and `InitializeSuperclass`'s
decision (`Mutator::enter_or_pass`) reads each level from the start up to
the first that runs code, whose own initializer it answers: of a level it
passes, its facts, the levels its own `<:` clauses added
(`applied_levels_run_nothing`), the classes they named
(`check_applied_clauses`) and the primary factory of the class above
them, every one below the level it enters; of the level it enters, its
facts, its body (`level_initializer_of`) and, where its facts would let
it pass, the levels its own `<:` clauses added, up to the first that
runs code, which decides that it is entered
(`Mutator::levels_read_above_entered`); nothing above those. One that
passes to the chain's top reads the whole chain.
`InitializeAppliedLevel`'s reads the start alone, the level its clause
added, by its mixin. So a record holds the class objects from the start
up to the level it enters and those of its clause levels its decision
read -- the whole chain for a pass, the start alone for an applied
level's (`initializers::DecisionReads`). A clause level is per class
object in whether it is an applied level, which may turn a pass into an
entry; the record reads it again rather than rely on entering and
passing running the same checks. A class with a slot or an initializer
expression is entered where its decision starts, its facts deciding it
alone, its record one compare however many `<:` clauses lie above it.

**The record verifies the entered body's clause checks** (decided with
the user on 2026-12-04). A full initializer opens with a run of
`CheckAppliedClause`, §6.1's check of each of its `<:` clauses against
the primary factory of the class it named, nearest level first, which
`r[runtime.instantiate]` puts in the instantiation and which machine
code ran as a call of the generic step leaf each -- one per clause per
`new`, about a third of an instantiation over eight or nine clauses. A
decision that enters such a body also runs the checks as a test that
never raises (`Mutator::clauses_verified`), and its record holds every
class object they read -- the levels the clauses added above the entered
one, each irregular by its applied clause -- which a hit reads again
with the rest of the walk. Where every check passed, the record says so,
and machine code's hit hands the callee `Heap::CLAUSES_VERIFIED` in the
kind word its prologue already records; the initializer leaf hands it
where it finds every check passing, deciding afresh at each invocation,
a record's hit included. The prologue strips the bit from the frame's
flags and, finding it, goes on past the run (`jit::sends::prologue`: at
the run's end in baseline code, and in optimized code where the entry
block opens with the run and the allocation neither moves a value nor
writes one back into the frame up to its end, `emit::clause_checks_end`). Every other way into the body -- a
push, a resumption, the interpreter and the reference lowering -- runs
the checks; a decision that found one failing records the clauses
unverified, so that the body raises the error itself while the
instantiation runs; and a breakpoint or step patched into the run
leaves no skip (`BodyFacts::clause_checks`;
`r[vm.dispatch.clause-checks-skipped-only-when-verified]`). Every system
of the prior art answers the check through the cached dispatch of the
initializer invocation itself -- Squeak's and Primordial Soup's
compilers make each `<:` clause a self send whose lookup is the check,
SOMns dispatches it through a class-keyed cache -- and this is that
shape here: no new holder, the walk already freed and remapped with its
record. A class with `<:` clauses enters its full initializer with a
walk of its clause levels where a one-compare record stood before, which
the step leaf calls it saves outweigh by far. `Step` does not carry the
bit, which would change its niche, as a field on `Step::Block` once did,
measured 4-8% slower: the record and the leaf ask the one predicate.

**A hit reads what the key does not cover.** A decision that read class
objects of `Regular` applications alone is recorded as one compare: its hit
compares the start's application word with the record's and takes the
record. Any other also records what the decision reads of each class object
it read whose application is not `Regular` -- its distance above the
level before it, its applied-clause word -- its application is not
recorded, being the start's or the superclass application the walked level
below it records, through `Regular` levels whose superclass applications
are fixed --, its metaclass's
and its named class's metaclass's application words, which decide its
primary factory and the factory of the class a `<:` clause named, and its
superclass's application word (`WalkedLevel`), never a handle -- and its hit
reads those levels again and takes the record only where all of them read
alike. A `Regular` level in between is implied: its class objects are alike,
so that the level above it is of its application's superclass application,
and an irregular level's own superclass application is one of the words read
again. That covers the case the key alone does not: `class E = Super y: 1`
whose `Super` is `C` in one enclosing object and the body-less `D = Object
<: C y: 7.` in another, `D`'s class object sharing `C`'s application but
answering `new` to §6.1's check, which raises (`vm_initializer.rs`,
`CHOSEN`). A decision that raised is never recorded, so the error is raised
again at every invocation; nor is one that computed its arguments (a passed
level's own) or one whose entered level is not above the start. The hit is the step the decision would
answer, built afresh -- the level found again its steps above the start --
so the interpreter, the initializer leaf and the cell's machine code all run
the same step (`r[vm.dispatch.cache-records-lookup]`).

**A site holds a record for each application its starts had** (decided
with the user on 2026-12-04), as a send's site holds a polymorphic block:
a record of the start's application is replaced in its place, one of
another is added after the others up to `POLYMORPHIC_WIDTH`, four, the
send caches' width, in the order first seen, and a fifth turns the site
megamorphic -- its records dropped, nothing recorded again and every
invocation decided, as a send past its block no longer fills its site --
until its entry is vacated. A nested class whose superclass is an
expression of its enclosing object, `class N = base new ()`, has an
application for each base, and so each of its invocations' starts as many;
a monomorphic cell overwritten at every other one took the leaf at half
the instantiations. A send's megamorphic site probes the global cache; no
such cache stands behind an initializer site, whose decision the leaf
makes there.

**Machine code takes every record inline, however many irregular levels it
holds** (decided with the user on 2026-12-04). The cell of a record machine
code may take holds the start's application word as its guard, the body's
machine entry -- or the stub answering the receiver for a pass -- a level
word and the kind word the callee's prologue records
(`initializers::initializer_cell_noting`, `initializers::site_cells`);
any other record's guard is vacant. The level word holds the entered
level's steps above the start, a bit for a decision that runs no code, and
the offset of the record's *walk*: a copy of the words of its irregular
levels, five a level, ended by `cells::WALK_END`, in a *room* of the
cells' initializer region (`cells::Room`, `Cells::take_room`). A site that
holds several records has a room of their four cells, which its own cell
names by the same offset, its guard vacant and its chain-start word
`initializers::SEVERAL_RECORDS`. Every initializer invocation -- an
`InitializeInstance` in a factory's body, an `InitializeSuperclass` and an
`InitializeAppliedLevel` -- finds the start, compares its application word
with the guard of the site's cell, else, for a site of several records,
with each of theirs in order (`MacroAssembler::select_initializer_cell`),
reads every walked level again, word by word, missing at the first that
differs, in one loop to the walk's end
(`MacroAssembler::compare_initializer_walk`), walks the steps and calls the
entry without the leaf, or, for a decision that runs no code, stores the
instance into its destination and calls nothing
(`jit::sends::initialize`). Nothing bounds a walk's length: a room is any
power of two words, eight at least -- size classes, chosen over chained
fixed chunks, keep a walk contiguous so that the loop reads one word after
another with no link to follow and a short walk takes one room of eight
words, at the price of at most twice the words a walk needs; the steps
field holds 2^30 levels, more than the object space's 64 GiB holds class
objects of a chain. A walk the region has no room left for -- 64 MiB of
them -- leaves its record to the leaf, as a site the table has no room for
runs uncached; so does a record one of whose levels has a metaclass that is
not one machine code compares by its application word: the initializer
leaf reads it again in Rust and takes it from the cell without deciding.
Reading only the irregular levels again was chosen over reading every
level of the chain: a `Regular` level costs nothing at a hit, where reading
it would cost five loads and compares. A cell's entry is 0 -- the leaf
decides -- where the body has no machine code compiled against the base it
was recorded with; the leaf writes the site's cells afresh once it finds
one (`InlineCaches::refresh_initializer_cell`), and freed code's
initializer cells name none rather than the miss stub
(`r[vm.machine.cells-follow-entries]`).

**Invalidation.** Every install vacates every initializer cell through the
scrub every install makes (`InlineCaches::forget_stale`), its target naming
every application (`inline_cache::target_names`); so do the vacating of
every cache, an application turning `Irregular`, a collection that frees an
id an entry names, and a slide, which vacates initializer entries rather
than rebasing their records' callee ranges. Wherever an entry is vacated
its records are dropped with it, their walks and its room of cells freed,
and the records past a
family the table forgets go with the table, so that no record keeps the
code of a body nothing else reaches alive (`interpreter/reclaim.rs`,
`a_body_an_initializer_cell_entered_dies_after_its_class_is_replaced`). The
debug check of the cells (`Interpreter::verify_cells`, the stress mode
`VERIFY_CACHES`) also verifies that no record outlives its entry, that every
cell and every walk reads as its record, and every `Regular` application's class
objects against it (`Heap::verify_regular_applications`).

Open: [issue 98](../issues/0098-initializer-leaf-copies-its-decided-step-through-memory.md),
the initializer leaf copies its decided `Step` through memory.

#### Invalidation

The entries are designed for invalidation
(`r[vm.dispatch.invalidation-after-change]`): they hold no handle, so
`InlineCaches::invalidate`
(`Interpreter::invalidate_caches`) vacates every site, clears the pool and its
free list, and vacates the global cache, keeping every family's range, since
running activations keep their bases — the next send through a vacated site
fills the same index again. Vacating writes only the entries that hold
something, a vacant entry's cell and row being vacant whole already: every
writer leaves them so, and `InlineCaches::verify_cells` checks it under the
stress modes that verify the cells, since reading each skipped cell back at
every vacate would cost more than the skip saves. A debug-build stress mode,
`NS_NEXT_STRESS_CLEAR_CACHES=1`, invalidates at every safepoint
(`interpreter/safepoint.rs`, ahead of `MOVE_OBJECTS`'s schedule, either
mode keeping the safepoint request set), so that filling, transitions and
invalidation run under the whole suite; `Interpreter::cache_invalidations`
counts them. The bulk forward's leaf invalidates every cache this way after
its walk ([object-model.md](object-model.md), "`become:` is an eager bulk
forward"), the private and super slot accessors' verified pair included
("Slot accessors" above), and so do a breakpoint's switch of a method's fast
path and the stress mode.

**An install vacates exactly what it makes stale**
(`r[vm.dispatch.invalidation-after-change]`). Every lookup an install changes
is one of an application it re-applies -- every class object whose chain
holds a replaced declaration, a subclass in another module, a `<:` level and
a metaclass among them -- so the commit (`Mutator::commit_install`) gathers
the guards and the indices of the applications it replaces, and the versions
of the declarations it replaces, before it replaces anything (`StaleIds`,
`Mutator::stale_after`), and vacates exactly the entries naming one, by the
collection's criterion below (`InlineCaches::forget_stale`): a site's or a
polymorphic slot's guard, a `Lexical` rule's N, a global entry's guard, a
slot target's level and the guard it recorded, the verified pair, a
nested-class target's recorded guard, and a
nested-class accessor's target naming a replaced version -- the one entry
whose guard, the enclosing object's application, the install leaves alone,
and which would otherwise create the class of the old version; each with its
cell. Its own bulk forward vacates the same and nothing more
(`heap::Invalidation::Stale`), since it forwards only instances of the
classes it re-applied, whose old guards no receiver carries once it ends.
Every other entry stays warm, an unrelated class's sends hitting their
entries and cells straight after the install. The vacating is traced as one
`vacated cause=edit` event (`inline_cache::vacate_stale`;
[developer-tool.md](developer-tool.md), "The events and their lines"). A
metaclass applies its own class side to `Class` (§3.2), so a subclass's
factory entry stays: its class side is not the one replaced. The dependency key is the one
of [liveness-and-reflection.md](liveness-and-reflection.md), "Caches and
their dependency keys": the application, never the class object.

The stress mode `VERIFY_CACHES`, `NS_NEXT_STRESS_VERIFY_CACHES=1` (debug builds,
`Interpreter::set_stress_verify_caches` for a test), checks the criterion after
every commit, the suite's installs all among them: every entry the
caches kept -- each site's, each polymorphic slot's, each global entry
and the verified pair -- is compared with what a fresh lookup decides for
its key, and every cell with its entry, and a difference panics, naming
the entry (`Mutator::verify_caches_against_lookups`,
`interpreter/inline_cache/verify.rs`). An entry's key names applications
by their dispatch ids, so the check finds one live object of each id in
one walk of the space and looks up from it with the lookups alone, never
`act`, so that it changes nothing it inspects; an entry whose guard no
live object has can never hit and is skipped, as is a site of a loose
range, whose body no family names. A lexical site's non-private entry
is keyed by its receiver alone, so its lookup is made without N's
private member, which the global entry of the same send, whose rule
names N, is checked with.

**A collection scrubs selectively**
(`r[vm.dispatch.freed-ids-scrubbed]`). A full collection that frees a guard id
or an application index ([object-model.md](object-model.md), "An
application has two ids") vacates exactly the entries that name one --
a site's or a polymorphic slot's guard, a `Lexical` rule's N, a global
cache entry's guard or key, a slot target's level -- and forgets the
verified pair if it names one (`InlineCaches::forget_freed`), so a guard or
an index minted again never meets an entry filled for the application it
named before; a polymorphic site stays polymorphic with its matching slots
vacant, and a megamorphic one holds no guard. Every other entry stays warm,
since nothing about the live applications changed; Spur instead flushes
its method cache and unlinks every send before each full collection
(`preGCAction`, `prior-art/opensmalltalk-vm/src/spur64.cog/cointerp.c:23004-23010`),
and Primordial Soup clears its lookup cache after every collection
(`prior-art/primordialsoup/vm/interpreter.cc:1891-1908`). A collection that
freed nothing scrubs nothing (decided with the user on 2026-10-20).

#### What stays uncached

A host's `Interpreter::send` and every send the reference lowering compiles run
the full lookup and record nothing; so does every initializer invocation the
reference lowering compiles but a factory body's `InitializeInstance`.

#### Bytecode and image

No instruction changed shape except in the width of its site:

- `CallSite` is the send's number within its family, a `u32`. It was the
  instruction's index as a `u16`, which the optimized lowering checked with a
  `debug_assert!` only, so a very large body could alias two sites in a
  release build; read by a cache, two sends would share one entry and the
  second would run the first's target. The compiler checks a family's count
  in every build.
- The four sends are 25–28 ([image-format.md](image-format.md), "The
  instruction encoding"); 7–10 and 21–24 are retired, 7–10 because a send's
  call site was a `u16` instruction index and 21–24 because the number was
  serialized as a `u32` at all. A stale artifact meets a retired tag and is
  refused.
- No call-site number is on the wire (`r[bytecode.wire.call-sites]`;
  "Call-site numbers are not serialized" below). The decoder assigns every
  family's numbers once the whole code table is read, in the compiler's own
  emission order, so a family's numbers
  are dense by construction rather than checked on decode; a code record
  carries a flag for a family the reference lowering compiled uncached, in
  place of the call-site list that used to guard a stale body. The family
  size is derived from the sends' numbers the same way on both sides
  (`CompiledCode::from_builder`, through which the compiler and the decoder
  both build a body, reads it off the encoding as
  `bytecode::family_size_of` reads the decoded view), never read from the
  artifact. That bounds the range a crafted
  family's first activation can allocate by the family's own bytes, and
  keeps two sends from sharing an entry.
- The reference lowering emits every send with `CallSite::UNCACHED`, so
  everything it compiles runs the full lookup on every send.
- The three initializer invocations take a call site among their family's
  sends ("The initializer cell" above), carried in their eight-byte forms --
  `InitializeSuperclass`'s superclass site, the `initializer_sites` table of
  `InitializeInstance` and `InitializeAppliedLevel` -- and, like a send's,
  never on the wire: their wire tags are unchanged.
- No cache state and no `feedback_base` is ever serialized; a loaded artifact
  starts with empty caches.

#### Verification

The oracle: the reference lowering runs uncached and the optimized lowering
cached, and both are held to every `goldens/**/*.ns` and the outcome
recorded beside it, and to `run-corpus` from source and
as a binary, so a cache defect shows as the two lowerings disagreeing. The seven
goldens under `goldens/runtime/cache/`, added before any
cache existed, pin the outcomes a cache could change.
`NS_NEXT_STRESS_CLEAR_CACHES=1` is a gate of its own beside
`NS_NEXT_STRESS_MOVE_OBJECTS`; the two are not combined, because an entry holds
no handle for a move to break, and emptied caches would leave the moves hardly
any hit to run under. The suite takes about 1 min 5 s under it, against about 3
min 9 s under the stress mode `MOVE_OBJECTS`. A test that observes cache states
turns the mode off for its own interpreter
(`Interpreter::set_stress_clear_caches(false)`), so that it still runs, and
asserts, under the gate. Targeted tests pin, through a test view of a site's
state (`Interpreter::call_site_states`), in
`crates/ns-runtime/tests/inline_caches.rs`, `stress.rs`, `image.rs` and
`opcode_tags.rs`, `inline_cache.rs`'s unit tests and
`crates/ns-cli/tests/run_goldens.rs`:

- two `Inner` instances from two `Outer` instances sharing one monomorphic
  entry — the requirement "How other systems cache sends" ends with;
- the transitions to polymorphic and megamorphic, and a bimorphic site on
  `true` and `false`;
- a slot accessor under two applications of one mixin with different
  inherited slots, each with its own field, as `vm_initializer.rs` pins
  `InitializeSlot`;
- `super` in a mixin applied under two superclasses;
- a private lexical site with a changing `o`;
- class objects: a factory send, a class-side method and `Class`'s and
  `Object`'s behaviour, at one site that also sees instances;
- `doesNotUnderstand:` with `Object`'s handler, a user handler, and the
  setter of a slot named `doesNotUnderstand`;
- a cached primitive that fails;
- a second site filled from the global cache, and, for a lexical send whose
  own site was still vacant, sharing one entry under N's application rather
  than each resolving independently;
- invalidation at every safepoint of a run, with the answer unchanged;
- a snapshot taken with the caches full loading with them empty, and a
  decoded closure getting its base;
- collisions in the global cache, and every fixture answering alike with a
  one-entry global cache;
- the new send tags, and a retired one refused.

`ns-next run` and `bench` take `--cache-statistics`, which prints the
table's sizes to stderr after the run (`Interpreter::cache_statistics`):
sites allocated and filled, polymorphic blocks, megamorphic sites, global
entries filled, and the two entry sizes.

#### Measurement

The figures are in [execution.md](execution.md), "What the inline caches
moved". `feedback_base` alone, the split into `resolve` and `act`, the
caches, and the whole step were each measured in two sittings, against 3a's
head and `d804eaf`. Whole, the step is 4.3–11.3% faster than 3a's head and
9.4–19.7% faster than `d804eaf` on all seven sources, every group entirely
below. After the benchmarks the table holds 12–16 sites and the global cache
9–13 entries; after each `run-corpus` module, at most 2 of each; no site went
polymorphic in any of them. That measurement closes the open finding that a
lexical send's decision is sensitive to codegen ([PROGRESS.md](../PROGRESS.md)).

The five refinements that followed ("Decisions" below) were measured the same
way, whole and one change at a time, in [execution.md](execution.md), "What
the step before 3c moved": the three instantiation sources 2.1–4.1% faster
than the step's base, the other five 0.2–3.6% slower, every source 6.7–18.2%
below `d804eaf`, and `vm::run` still one function with no `vm::run::closure`
out of line.

#### Considered, not adopted: a 16-byte entry

`Target::Method` and `Target::NestedClass` holding a `u32` index into side
tables of methods and mixins instead of an `Rc` make a `Target` 12 bytes and an
entry 16, so a polymorphic block fits one 64-byte cache line. Measured against
the 24-byte entry, no source was faster, `bench_send.ns` was entirely slower in
one of two sittings, and the side tables grow with every genuine miss rather
than with distinct methods, so a megamorphic site cycling through more shapes
than the global cache holds would grow them without bound until an invalidation.
The user decided on 2026-09-16 to keep the 24-byte entry; the experiment
was not merged.

#### A standing hazard

The run loop's stretch sits near LLVM's inlining limit.
Every cached send inlines its monomorphic hit into `vm::run`'s stretch
(`run_stretch`). When each instruction was one entry, the per-instruction
step outgrew the inliner's threshold on the design's own shape and became a
function of its own, so that every instruction paid a call and a `Flow`
returned through memory — the cliff splitting `resolve` from `act` first
hit, at 6.6–13.6% on every source. So `run_stretch` and the closure that
enters it are `#[inline(always)]`, and `decide_super_send`, which only an
uncached `super` send reaches, is `#[inline(never)]`. Forcing it buys no
speed of its own — on 3a's head it moved no source beyond noise — it keeps
the caches' gain. Anything later added to a send's hit path lands in
`vm::run`, and a change there checks that the stretch is still inline — no
`vm::run::closure` and no `run_stretch` of its own (`dumpbin /disasm`,
[execution.md](execution.md), "What the loop over locals moved") — before
timing anything. Since the loop over locals, an entry is one stretch
between two safepoints rather than one instruction
([execution.md](execution.md), "The loop over locals").

### 3c — The dispatch id in the object header

**Built** (2026-09-19, the user's decision), by its
[plan](../superpowers/plans/2026-09-18-2215-ns-next-dispatch-id-place-3c.md):
the id a guard reads is in the object header ("The dispatch id" above), since
road step 3a in the header word's low 22 bits ("The guard in the header
word" below). Only where `Heap::dispatch_id` reads the id changed; the
guards, the entries and the global cache did not.

Two variants were built and measured against `7928289`, the last commit
before 3c that changed a send's path, where the id lived on the class object
(in padding the class object's Rust struct already had) and an instance's
guard cost two arena loads, a class object's one load and an add:

- **C2, the id in the header.** The arena slot gains the id, and grows from
  56 to 64 bytes in a release build (96 to 104 in a debug one); the
  amplification a crafted image can reach at the graph section goes from
  about 16.9x to about 18.2x, and `bench_block.ns`'s peak working set
  rises 2.6%.
- **C2+, the id in the header and a class object's data boxed out of the
  slot.** The slot stays 56 bytes in a release build and falls to 80 in a
  debug one, the amplification stays about 16.9x in release and falls to
  about 22.2x in debug, and the working set is level. Cog's class table is
  the alternative to a box, and buys nothing here: this id is per
  application, not per class object.

These sizes and amplification figures are this measurement's record; the
current ones are in [memory.md](memory.md), "What an object costs" and
"The amplification bound of a rejected load".

**Neither variant is faster than `7928289` by the protocol's gate.** C2+'s
means moved −0.4% to −2.8% in 14 of its 16 source-and-sitting cells, and
`bench_block.ns` +0.1% / +0.2%, but no source is entirely below
`7928289` in both sittings for either variant — only single-sitting results,
which the protocol does not count. `vm::run`'s step stayed inline in both
([execution.md](execution.md), "What 3c moved", which has every number).

**The proposed rule would have kept the id on the class object**: the faster
wins; within noise, the smaller; if neither beats `7928289`, the id stays
where it is. **The user chose C2+ instead, on architectural grounds** the
interpreter's measurement cannot see:

- **A JIT tier's guard.** With the id in the header, a compiled guard is one
  compare against the receiver at a fixed offset. On the class object it is
  two dependent loads, a check that the class is a class object, and — as it
  was then — a branch for the class side's id. V8, HotSpot, Cog and Primordial Soup all keep
  it in the header. In the interpreter the difference is lost in the run
  loop's own overhead, which is why the protocol cannot show it.
- **Step 6 made the stamping uniform.** `Class`, `Behavior` and
  `Metaclass` are reified and a class object's class is its metaclass
  ([object-model.md](object-model.md), "Class sides and metaclasses"), so
  every header id comes from the object's class, and the class-side special
  case in the stamping is gone.
- **Between the two header variants, C2+ was the smaller for the same
  speed**: C2 cost 8 bytes an object, the amplification and the working set
  for nothing measured. Road step 3a's layout has no slot to pad: every
  object is a block of words whose header word holds the id beside the
  format and the hash, and a class object's fields are words of its own
  block, so neither the box nor its cost remains.

**The cost accepted.** A copy that must be restamped wherever a class's
application changes (`Heap::class_set_application`, the decoder's one
stamping pass). `become:` needs no restamp: it rewrites every reference to
an old object into its target, which keeps its own id
([object-model.md](object-model.md), "`become:` is an eager bulk
forward"). A debug build's check in `Heap::dispatch_id` catches a stale
copy in every test that dispatches on one.

### The guard in the header word

**Built** with road step 3a, the object representation, on the arena of the
time, and read in one load from the object space since road step 3b
(decided with the user on 2026-10-03; [object-model.md](object-model.md),
"The object layout"): the guard is read from the object's one header word,
bits 0-21, and nothing else about the caches changed. `DispatchId::NONE` is
0 and `DispatchId::VACANT` 1, with 2 reserved (`FORWARDED`), so a header
word left zero is never a minted guard. The
layout keeps the application id in the header and the class object in a
word of its own, precisely so that this guard stays a per-application id --
a class-index guard as in Spur and Primordial Soup would make every site
that sees nested-class instances from two enclosing objects polymorphic.

Two things follow for the caches. The application cache
(`Mutator.applications`; `r[vm.dispatch.application-cache-key]`,
`r[vm.dispatch.mixin-id-one-per-mixin]`) is keyed by the mixin's id and the
superclass application's full-width index rather than by two `Rc::as_ptr`
addresses,
since the mixins and `MixinApplication`s live in the heap's tables indexed by
their ids (`heap/tables.rs`), and a class object names its application by
that full-width index, separate from the 22-bit guard id; an id is minted
again only once nothing names it, and the full collection that frees it
drops the cache entries naming it, so the cache is weak
([memory.md](memory.md), "Weak references"; [object-model.md](object-model.md),
"An application has two ids"). And no cache ever meets a forwarder: `become:` is an eager
bulk forward ([object-model.md](object-model.md), "`become:` is an eager
bulk forward"), whose forwarders nothing names once it ends, rewritten out
of every root and every object before any send runs again, after which
every inline cache entry a forwarded receiver could meet is vacated
("Invalidation" below). So no send
entry unforwards its receiver, and a super send or a private lexical send,
which guards on the running method's or N's application rather than on the
receiver's header, needs no check of the receiver for the forwarded format
on a hit -- the read barriers Spur's lazy forwarders cost it on every send
and explicitly in super sends (`ensureReceiverUnforwarded`,
`prior-art/opensmalltalk-vm/src/spur64.cog/cointerp.c:6974-6980`). What a
super or private slot accessor's hit still checks after a forward
changed its receiver's shape is the recorded guard ("Slot accessors"
above; [object-model.md](object-model.md), "What a slot access checks").

An immediate's guard comes from a table indexed by its tag, and for the
constant tag by the constant, since `nil`, `true` and `false` share a tag but
have three guards. At 22 bits the guard ids can run out where a `u32` counter
practically could not; running out keeps the rule of "The dispatch id" above,
an application without a guard id running uncached (`NONE`). The guard id
serves only as a guard -- in object headers and inline- and global-cache
entries, and in recorded guards ([object-model.md](object-model.md), "What a
slot access checks") -- and every identity comparison of applications uses the
full-width index instead: the application cache's key and value,
`behavior:sharesApplicationWith:` (`Kernel.ns`), class-object equality
(`builtins/value.rs`), and the global cache's `Lexical` key, which never
records a `NONE` guard, as step 6 of the lookup order in "3b — The caches"
says. So an application without a guard id stays reachable and distinct. A
full collection reclaims both ids by their reuse rules
([object-model.md](object-model.md), "An application has two ids"). A
class's change of application restamps every instance's header by a heap
walk (`Heap::class_set_application`) before the old guard id can become
reclaimable.

### Considered and rejected

- **Cache state in the instruction stream** (Strongtalk). Every instruction
  would grow to the size of the largest variant, a send with its cache, and
  shared code would become mutable: `Instruction` holds `Vec`s, so safe Rust
  could rewrite one only behind a `RefCell`, and the encoder would have to write
  a neutral form back out.
- **Cache state in `CompiledCode`**, as HotSpot keeps `MethodData` on the
  method. The hot loop would stay as it is, but shared code would need `Cell`
  or `RefCell`, ids would have to be unique across the process to stay correct
  if code were ever shared between heaps, and invalidation would walk every
  body.
- **A global cache alone** (Primordial Soup, Cog's interpreter): every send pays
  a hash and two or three comparisons, sends that collide evict each other, and
  no site keeps a profile for the optimizing tiers.
- **Vtables, or a resolved table per application** (HotSpot's interpreter): the
  method sets are open, three access rules answer differently for one selector,
  and `doesNotUnderstand:` exists, so a vtable needs an index per selector
  across every application and a table per send kind; a memoized table per
  application still hashes on every send and keeps no profile.
- **Monomorphic only**, as HotSpot's compiled code: a site that alternates
  between two types misses every time, and HotSpot can afford that only because
  its megamorphic path is a vtable load, where this one is a hash. **Four
  entries inline at every site**: no indirection even for a polymorphic hit,
  but four times the memory for the monomorphic majority.
- **A side table (builtin class, selector) → primitive** in place of 3a: it
  replaces the string matching but keeps a second kind of member, the dispatch
  leaf, the hand-restored inheritance from `Object`, and natives with no
  access; none of the Smalltalk or Newspeak systems above does it that way.

## Decisions

- **Three lookup algorithms, not one.** A single "walk methods then superclass"
  routine is wrong for at least two of the three cases, and the difference is
  observable.
- **Only declared members are lexically visible** (§5.7, §2.3.1). Counting
  inherited ones is the "comb" semantics Newspeak was designed against.
- **Decided by the user (2026-09-19), planned with the other specification
  gaps:** a member set belongs to its declaration, not to a name (**built**;
  see "A member set belongs to its declaration, borrowed down the walk"
  above); and a setter send passes by every local that declares no setter --
  parameters and immutable locals -- as the canonical compiler does, rather
  than refusing at compile time as SOMns does (**built**; see "Setter sends"
  above).
- **A slot's accessors are methods** (§6.3.2), in the method table, answered
  without an activation.
- **`doesNotUnderstand:` bypasses access control**
  (`r[runtime.does-not-understand]`), because `Object`'s own implementation
  is protected and would otherwise be unreachable.
- **Unmarked members are protected**, per §6.3.1
  (`r[semantics.access.protected]`), which decides public reachability rather
  than only documenting intent.
- **Dispatch lives in `interpreter/`, once.** Duplicating it into the VM is the
  failure mode this rule exists to prevent.
- **Primitives are method-table entries** (3a, 2026-09-15), bound as an
  enumerated primitive, so natives are members found by the ordinary lookups,
  with an access modifier, as in Cog and Primordial Soup. Since step 6 they
  sit only on the VM mirror's class. Built; see "Primitives" above.
- **Primitive methods** (2026-09-22): a kernel method whose whole body
  forwards `self` and its parameters to one mirror row runs the leaf in
  `act` without an activation, under both lowerings, recognized from the
  body rather than declared, and only in `Kernel.ns`. Built; see "Primitive
  methods" above.
- **A predefined class name is a send to an accessor on `Object`**
  (2026-09-24, §3.2): a bare name no enclosing declaration declares binds
  `LexicalSend { depth: 0 }`, so a class that declares or inherits the name
  reaches its own, and the accessor answers the builtin class in `act`
  without an activation (`MethodFastPath::BuiltinClass`). It replaces the
  constant load `LoadBuiltinClass`, which ignored such a member. Built; see
  "Binding variants" and "Primitive methods" above.
- **Inline caches per heap** (3b, designed 2026-09-15, built 2026-09-16) —
  monomorphic, a polymorphic cache of 4, then megamorphic, with a global
  cache of 1024 entries behind every site — guarded on the mixin
  application, never on the class object. A cache records what the lookup
  decided and never decides: `resolve`, then `act`, and a hit is `act` on a
  rebuilt resolution. Built; see "3b — The caches" above.
- **Confirmed by the user (2026-09-17), as built in 3b:**
  - **A private lexical site is guarded on N's application**, not left
    unguarded as first designed: one mixin applied under two superclasses
    gives a private slot accessor two fields, and the guard keeps a crafted
    image from making the site do anything wrong. Rejected: an unguarded
    site with a mixin-relative slot index (nothing would check that N is
    still the recorded mixin, so a crafted image gets a foreign method or
    field); not caching private sends (a probe of N's method table on every
    private send, the common case). Kept open as a later option: guarding on
    N's *mixin* through a per-heap mixin id kept on the application, with a
    mixin-relative slot index — the site stays monomorphic when a mixin is
    applied under several superclasses, at a second load per private hit;
    worth measuring against the built guard once a program has that shape
    (none of the measured sources did). The per-mixin id it needs exists
    since road step 3a, which gave mixins and applications ids of their own
    in place of `Rc` addresses (`MixinId`, `ApplicationIndex`; "The guard in
    the header word" above).
  - **A block's `family_size` is its own subtree's**, which bounds every site
    a block can run, computed by one function in compiler and decoder.
    Rejected: the whole family's size on every body (a second pass, and a
    decoded closure's fresh range grows for nothing); the range's end carried
    at run time (larger closures and activations, and a decoded closure still
    needs a size); blocks pointing at their root (a reference cycle or a
    table, and a load per block send).
  - **A class object stores one dispatch id**, the instances id, and derives
    the class side's as the next. Rejected: both ids on the class object;
    the ids only on the application (a further load on every send). Since 3c
    a guard reads the id from the object header instead, and since step 6 a
    class object's class is its metaclass, so there is one id per
    application; allocation and restamping read it off the application the
    class object names.
  - **`vm::run`'s stretch is forced inline**, and `decide_super_send` kept
    out of it: the caches' hit path pushes it past LLVM's inlining
    threshold, where the per-instruction step it replaced made every
    instruction pay a call. Rejected: keeping it small enough without the
    attribute (fragile against any change and any LLVM version);
    profile-guided builds (the fragility moves into the profiles). Built
    since (2026-09-28, [execution.md](execution.md), "The loop over
    locals"): one `Interpreter::enter` per stretch between two safepoints
    instead of one per instruction, so that no per-instruction boundary
    exists at all.
- **Decided by the user (2026-09-17, extended 2026-09-18), built before 3c
  (2026-09-18):** the factory, the name conflict it can raise and the flat
  metaclasses came out of one piece of design work on 2026-09-18, which §3.2
  settled from a section the earlier reading had not reached. All five are
  built; what the step measured is in
  [execution.md](execution.md), "What the step before 3c moved", and
  summarized under each decision below.
  - **The global cache's lexical key includes N's application**:
    `(o's id, selector, lexical, N's application id)`; private entries stay
    keyed by N's application alone. Whether §5.9's private rule applies
    depends only on N and the selector, so every entry under such a key is
    right for any site, and a vacant lexical site may use it — Primordial
    Soup keys its implicit-receiver cache by the calling method for the same
    reason (`prior-art/primordialsoup/vm/lookup_cache.h`, `LookupNS`). It
    replaces 3b's rule that a vacant lexical site skips the global cache.
    Rejected: a compile-time private flag (adding or removing a private
    member live would need its senders recompiled); probing N's table on a
    global hit (about the cost of the lookup it saves). Built, and it costs
    the send benchmarks: `bench_loop.ns` and `bench_send.ns` came out
    2.1–3.3% slower than the commit before it, each entirely above in one of
    two sittings, and `bench_megamorphic.ns` 0.9–1.5%. A control binary — the
    commit with the two probes cut out and everything else kept, whose
    `vm::run` is instruction for instruction the commit's — puts the cost on
    **the widened key, not the probes**: the control alone reproduces it, and
    adding the probes on top moves no source beyond the noise, which confirms
    by measurement that a probe running once per still-vacant site cannot be
    it. The mechanism is the eighteen instructions the key's fourth component
    adds to the step every send runs, not work done per send; it is not entry
    size, which is unchanged ([execution.md](execution.md), "Which half of
    the lexical key costs the send benchmarks").
  - **The primary factory is a method of the class side**
    (`r[semantics.instantiation.factory]`; §6.3: "The class side, together
    with the primary factory method, defines the mixin for the metaclass"),
    an entry of the metaclass mixin's method table, found by
    the ordinary lookups — as both references build it (Primordial Soup's
    `astForPrimaryFactory:` in
    `prior-art/primordialsoup/newspeak/Newspeak2PrimordialSoupCompilation.ns`,
    SOMns's `MixinBuilder.assemblePrimaryFactoryMethod`). 3b's special cases
    go, and **nothing takes their place**: the factory check ahead of lookup,
    the `Factory` target and its re-check, and the factory re-check ahead of
    a `super` send's `doesNotUnderstand:` target. The re-checks are
    unnecessary once metaclasses are flat (the decision below, taken with
    this one): a factory entry is then reachable only on the receiver's own
    metaclass, which the guard — that metaclass's dispatch id —
    determines, and never on a `super` chain or through inheritance. The
    builtin branch of 3b's pre-lookup factory check goes into the entry's
    action, since `Array` needs an object of the indexable format rather
    than a generic instance. It does **not** leave the reads a key does not
    cover, as the decision expected it would: the factory reads the class
    object's builtin field off the receiver on every instantiation -- since
    `new` is compiled code, in its body's `AllocateInstance` -- which is
    what keeps
    the entry safe rather than the key covering it ("Every target is a
    function of its key and its site" above). What did leave that list is a
    class object's factory *selector*, which is now the selector the entry is
    filed under. `primary_factory_selector` stays only where §6.1 needs it, in
    the superclass clause's check, which does not change. Built; with the flat
    metaclasses it landed with, the three instantiation sources came out
    3.3–4.6% faster, entirely below in both sittings, since `X new` is now an
    ordinary cached send rather than a special case tested ahead of every
    lookup. The same commit cost `bench_do.ns` 2.8–3.3%, entirely above in
    both sittings, and that has no mechanism: it neither instantiates nor
    sends to a class object in its loop. It is this repository's recurring
    uniform shift on code a change does not execute, which the
    function-alignment pin does not remove
    ([execution.md](execution.md), "What the step before 3c moved").
  - **A class side may not declare the primary factory's selector**: the
    resolver refuses it, in the check that already reports a name declared
    twice on one side (`resolver::classes::duplicate_member_names`), since
    §6.3 makes the factory a member of that same metaclass mixin and a method
    table holds one entry per selector. Primordial Soup refuses it too
    (`Intermediates.ns`'s `checkNameConflictsForFactory:`, which is
    `checkForMethod:`). Rejected: SOMns's rule, where the declared class-side
    method wins and the factory is filed under an unreachable name
    (`MixinBuilder.addFactoryMethod`, the `isPrimary` branch, deliberately,
    so that `ValueArray` can delegate to a primitive) — the class then no
    longer instantiates and nothing says so. Built; a resolver check costs no
    send anything at run time.
  - **Metaclasses are flat**, so **a class side is not inherited**
    (`r[semantics.class-side]`). §3.2:
    "All metaclasses are instances of class Metaclass, and are direct
    subclasses of Class. Metaclasses may not be subclassed. […] The metaclass
    hierarchy in Newspeak is deliberately kept very flat"; §6: a class is an
    instance of "a metaclass that is the application of the metaclass mixin
    defined by the class' class side to the class Class". ns-next applied a
    class side to the *superclass's metaclass*, Smalltalk-style, until this
    step; that deviation is what made an inherited factory reachable at all,
    which is why this was decided together with the factory rather than after
    it. All three Newspeak
    implementations build it flat: Primordial Soup's `superclassOf:
    newMetaclass put: Class` (`KernelForPrimordialSoup.ns`, the rule spelled
    out at its `Mixin` comment), SOMns's class side over `new SClass[]
    {Classes.classClass}` (`MixinDefinition.createClassFactory`), and the
    canonical compiler applying "the runtime metamixin to […] the runtime
    class of `Class`" (`Newspeak2JSCompilation.ns`). ns-next reified no
    `Class` then, so a metaclass's superclass was `Object`'s behaviour until
    step 6's third plan made it `Class` itself
    ([object-model.md](object-model.md), "Class sides and metaclasses"):
    a class object's lookup finds a member on its own metaclass or on
    `Class`, `Behavior` and `Object`, never on an ancestor's class side, and
    §5.10 in a class-side method looks in `Class`. Built; the two recorded
    outcomes that
    pinned the inheritance were re-cut to pin the conforming rule instead.
    `goldens/language/class/class-side/class_side.ns` sent `SpecialWidget describe` for an
    inherited class-side method; its subclass now declares its own
    `describe`, since a class side that declares none answers nothing. A
    cache golden rested on
    a class-side `doesNotUnderstand:` declared by a superclass, which a flat
    metaclass makes unreachable; it is gone, replaced by a golden of
    class-side `super`, now `goldens/language/class/class-side/class_side_super_reaches_class.ns`,
    whose class-side `super printString` answers `Class`'s, the class's
    name: §5.10 makes S the superclass of the running activation's current
    class, which §3.2 makes `Class` for a metaclass.
  - **Call-site numbers are not serialized**: the decoder numbers each family
    in the compiler's order — a body's sends in order, a block's at its
    `MakeClosure` — so a number is a property of the code, never read from
    an artifact. The send tags 21–24 retire for new numbers; the density
    check and `CallSitesNotDense` go; a code record carries a flag for a
    family compiled uncached, so that an artifact built with the reference
    lowering still runs uncached. A block precedes its parent in the code
    table, but its numbers depend on its place in the parent, so the decoder
    numbers a family once its root is read, rebuilding the blocks' bodies; a
    test pins that decoded numbering equals the compiler's, the golden image
    round trip included. The code record's empty call-site list, whose only
    job was to refuse a stale body, can go, since the retired send tags do
    that; the plan settled it, and the list is gone. Rejected alternatives to
    the refusal 3b built: per-family hash tables (a hash per hit, and shared
    numbers stay unsafe); the selector in every entry (a compare per hit, and
    an oversized number still needs bounding). Built, and the one change of
    the five a run from source never touches: it moved no source beyond the
    noise, −1.2% to +1.0%, and left `vm::run` the same size to the
    instruction ([execution.md](execution.md), "What the step before 3c
    moved").
  - **The global cache is set-associative with two slots a group, least
    recently used out** (Strongtalk's `lookupCache`,
    `prior-art/strongtalk/vm/lookup/lookupCache.cpp`): 512 groups of two
    adjacent slots; a miss moves the first slot's entry to the second and
    writes the first; a hit in the second swaps them. It replaces 3b's
    insert, which evicts the first probe whatever its use. Rejected: writing
    both probes (Primordial Soup; half the capacity); zapping the other
    probes on insert (Cog; discards other keys for a reason particular to
    Cog). Built, and measured against 3b's insert with
    `benchmarks/micro/bench_megamorphic.ns`, added for it because none of the
    existing sources reaches a megamorphic site. **The replacement rule
    itself is unmeasured, and that benchmark cannot measure it.** It fills 27
    of the 1024 slots, five of them at the one megamorphic site it drives, so
    across 512 groups its hot keys almost certainly share no group: almost
    every hit lands in the first slot, the second is almost never read, and
    almost certainly nothing is evicted. What it measures is the probe path —
    one hash and one cache line against 3b's two hashes anywhere in the table
    — and on that the change moved no source beyond the noise:
    `bench_megamorphic.ns` +1.16% / +0.41%, every group
    overlapping in both sittings ([execution.md](execution.md), "What the
    step before 3c moved"). A benchmark that crowds one group — more live
    keys than 1024, or a deliberately colliding set — is what would decide
    the rule against 3b's insert on numbers rather than on Strongtalk's
    precedent.
- **An entry holds an `Rc` and is 24 bytes** (2026-09-16, the user's
  decision): the 16-byte variant with an index into side tables measured no
  faster and grows those tables with misses ("Considered, not adopted: a
  16-byte entry" above).
- **The dispatch id is in the object header** (3c,
  the user's decision, 2026-09-19): measured against the id on the class
  object and the id in the header alone, in two sittings, and **chosen
  against the rule proposed with the measurement**. That rule — the faster
  wins, within noise the smaller, and the id stays on the class object if
  neither beats `7928289` — would have kept the class object, since neither
  header variant cleared the gate in both sittings on any source. The user
  chose the header for what the interpreter cannot measure: a JIT tier's
  guard is one compare at a fixed offset instead of two dependent loads, a
  class check and a class-side branch, as in V8, HotSpot, Cog and Primordial
  Soup; and step 6's reified metaclasses would make the stamping uniform, as
  they since have. Accepted: restamping wherever a class's application
  changes ("3c — The dispatch id in the object header" above;
  [execution.md](execution.md), "What 3c moved"). Since road step 3a the id
  is 22 bits of the header word ("The guard in the header word" above).

Open: [issue 119](../issues/0119-private-lexical-site-is-guarded-on-n-application.md),
a private lexical site is guarded on N's application, not its mixin.
