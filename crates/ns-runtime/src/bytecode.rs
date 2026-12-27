//! The bytecode instruction set and compiled-code data shapes. Pure data -- see
//! `docs/design/compiler.md`'s "The instruction set" section. `Instruction` is
//! a plain Rust enum, `match`-dispatched by `vm.rs`; "architecture-neutral,
//! versioned" describes `image::encode`'s wire format for a `CompiledCode`, not
//! this in-memory type.

use std::ops::Range;
use std::rc::Rc;

use ns_syntax::Span;

use crate::Symbol;

mod compact;
pub(crate) mod leftovers;
#[cfg(test)]
mod register_effects_tests;

pub use compact::{
    BlockSite, CodeBuilder, CompactInstruction, Emitted, EncodedBody, MirrorSite, SendSite,
    SuperclassSite, WideSend,
};
pub(crate) use compact::{CachedSend, CachedSendKind, CreatedBlock};

/// A compiled instruction-set literal -- a lowered form of `ast::Literal` that
/// keeps only what execution needs. Int/float text is parsed once at compile
/// time; a `String`, `Symbol`, `LargeInteger` and boxed `Float` literal is made
/// once, at its first evaluation, into its body's row of the literal table
/// (`heap/literal_rows.rs`; `r[vm.heap.literal-rows-live-with-body]`), so
/// every evaluation answers the same object. An array is no `Literal` but
/// `Instruction::MakeArray`, which builds a fresh one each time.
///
/// `LargeInteger` is an integer literal beyond a `SmallInteger`'s 61 bits
/// (§5.1.1 bounds none), and never holds one that fits: that is a
/// `SmallInteger`. Its digits live in the code, which holds no handle and so
/// survives every move and every heap;
/// `LoadLiteral` makes the `LargeInteger` object once, into the body's row of
/// the literal table.
///
/// `UnresolvedIdentifier` is the one unbound name a *resolved* module can
/// still carry: an identifier with no binding -- a module root's clause
/// receiver, which the root rule decides and which never runs (see
/// `interpreter::literals::unresolved_identifier_error`). Compilation cannot
/// raise a `NewspeakError`, so it is deferred: it is no lowered
/// `ast::Literal` but the payload of a `LoadLiteral` that raises instead of
/// producing a value.
///
/// `BodyTooLarge` is the other deferral: a body past one of the compiler's
/// limits -- more registers than a `u16` names, more than `ARGUMENT_LIMIT`
/// arguments taken or sent, more than `INSTRUCTION_LIMIT` instructions --
/// compiles to a body that loads it first and raises
/// `interpreter::literals::body_too_large_error`, which names the limit
/// (`docs/design/compiler.md`, "Compilation cannot fail", "Limits"), so a
/// body never run never fails.
///
/// `Unbuilt` is the third: a construct the language has and ns-next does
/// not build yet -- an asynchronous send, a pattern literal -- loaded where
/// its value would be made, raising an error that names the gap.
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Nil,
    Boolean(bool),
    SmallInteger(i64),
    Float(f64),
    String(String),
    Symbol(Symbol),
    LargeInteger(crate::ArbitraryInteger),
    UnresolvedIdentifier(String),
    BodyTooLarge(BodyLimit),
    Unbuilt(Unbuilt),
}

/// A construct the language has and ns-next does not build yet, which
/// compiled to `Literal::Unbuilt`: loaded where its value would be made, it
/// raises `interpreter::literals::unbuilt_error`, which names the gap
/// (`docs/spec/language/semantics.md`, its gaps), so a body that never
/// evaluates one never fails.
#[derive(Debug, Clone, PartialEq)]
pub enum Unbuilt {
    /// An asynchronous send, `receiver <-: message` (§5.6), loaded after
    /// its receiver and arguments are evaluated; the symbol is its
    /// message's selector.
    AsynchronousSend(Symbol),
    /// A pattern literal, `<x: 1>` (§5.1.9).
    PatternLiteral,
}

/// The limit a body that compiled to `Literal::BodyTooLarge` passed, which
/// its error names (`docs/design/compiler.md`, "Limits"). When a body
/// passes several, it is the first its lowering met; a body whose named
/// locals do not fit the registers is judged before anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyLimit {
    /// It needs more registers than a `u16` numbers.
    Registers,
    /// It takes, or one of its sends or clause messages passes, more than
    /// `ARGUMENT_LIMIT` arguments.
    Arguments,
    /// It holds more than `INSTRUCTION_LIMIT` instructions.
    Instructions,
}

/// The most instructions one body holds (`docs/design/compiler.md`,
/// "Limits"). Past it a body compiles to `Literal::BodyTooLarge`, and an
/// image's body is refused where its count is read. It keeps every
/// instruction index, jump target and table index within 20 bits, and
/// bounds the work any pass over one body does.
pub(crate) const INSTRUCTION_LIMIT: u32 = 1 << 20;

/// The most parameters a method, block or factory takes, and the most
/// arguments a send or a clause message passes (`docs/design/compiler.md`,
/// "Limits"). Past it a body compiles to `Literal::BodyTooLarge`; the image
/// encoder refuses to write such a body and the decoder refuses to read
/// one, so that every program that runs from source can be packaged. An
/// argument count fits a byte.
pub(crate) const ARGUMENT_LIMIT: u16 = 255;

/// One send's identity within its code family (`docs/design/dispatch.md`,
/// "Code families"): its number among every send of one root body and the
/// blocks nested in it, dense from 0. `UNCACHED` is what the reference
/// lowering emits, so every send it compiles runs the full lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallSite {
    pub number: u32,
}

impl CallSite {
    pub const UNCACHED: CallSite = CallSite { number: u32::MAX };
}

/// The integer leaves the compiler emits inline, guarded, with the ordinary
/// send as the fallback: every binary member of `IntegerPrimitive`. Each one
/// is computed with a `checked_*` operation and a range test, so the cases
/// that have no `SmallInteger` result -- one that does not fit 61 bits, a
/// zero divisor -- answer `None` and take the fallback, leaving the
/// `LargeInteger` promotion and every error and its text to
/// `builtins/numbers/integer.rs` and `builtins/numbers/tower.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerOperation {
    Add,
    Subtract,
    Multiply,
    FloorDivide,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
}

/// Every register operand is a `u16` index into the frame's unified
/// arguments-then-temporaries register file; every jump target is an instruction
/// index into the owning `CompiledCode`'s instructions.
///
/// **A send's arguments are contiguous slots.** Every send and every
/// initializer invocation but `InitializeInstance` names its arguments by
/// `argument_base` and `argument_sources`: the arguments are the registers
/// `argument_base .. argument_base + argument_sources.len()`, and before it
/// decides, the instruction copies `argument_sources[index]` into
/// `argument_base + index` wherever the two differ -- a named local passed
/// as an argument is copied by the send itself
/// (`docs/design/execution.md`, "Overlapping register windows").
/// `InitializeInstance` names `0 .. argument_count`, its body's own
/// arguments.
#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    LoadLiteral {
        destination: u16,
        literal: Literal,
    },
    LoadSelf {
        destination: u16,
    },
    /// `Binding::EnclosingObject`: `outer N` with no message after it, the
    /// kth enclosing object (`dispatch::kth_enclosing_object`), `depth` out
    /// from the running method's defining class.
    LoadEnclosingObject {
        destination: u16,
        depth: u16,
    },
    Move {
        destination: u16,
        source: u16,
    },
    /// `Binding::Local` write. A read needs no instruction -- the local's
    /// register *is* its value.
    StoreLocal {
        source: u16,
        slot: u16,
    },
    /// `Binding::OuterLocal` read/write through the `captured_frame` chain.
    LoadOuterLocal {
        destination: u16,
        depth: u16,
        index: u16,
    },
    StoreOuterLocal {
        source: u16,
        depth: u16,
        index: u16,
    },
    /// `Binding::LexicalSend`: kth-enclosing-object + private/`lookupProtected`.
    /// No receiver register -- the receiver is `self` by construction.
    SendLexical {
        depth: u16,
        selector: Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    /// An ordinary, explicit-receiver send (`lookupPublic`).
    SendPublic {
        selector: Symbol,
        receiver_register: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    /// An ordinary explicit-receiver send, exactly `SendPublic`, emitted only
    /// by the reference lowering and only for the sends the optimized lowering
    /// inlines (`control_flow::recognize`). The mark is for the depth count: a
    /// control-flow step's block activated for it is not counted,
    /// because the optimized lowering never activates that block at all
    /// (`docs/design/compiler.md`, "How the limit counts").
    SendInlinable {
        selector: Symbol,
        receiver_register: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    /// `Binding::SuperSend`: receiver is `self`, lookup starts at the
    /// current activation's `current_class`'s superclass.
    SendSuper {
        selector: Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    /// A send to the VM mirror whose failure block was lowered inline, at
    /// `failure` (`docs/design/compiler.md`, "Mirror sends"). Emitted only
    /// by the optimized lowering, only for a `Binding::MirrorSend`, so only
    /// into `Kernel.ns`, which no image carries -- it has no wire tag.
    ///
    /// `primitive` is the row the selector names, bound at compile time:
    /// the mirror's class and method table are built once from the same
    /// table, and nothing can add to or override them. The run-time check
    /// that `mirror_register` holds the mirror is what stands for the
    /// lookup (`interpreter::mirror::send_inlined`). `subject_register` is
    /// the kernel method's `self`, the slots at `argument_base` the leaf's
    /// own arguments; the failure block is not an argument, because it is
    /// code here, not a value.
    ///
    /// Reads and writes only registers of the activation executing it, so
    /// its `outer_reach_of` reach is 0.
    SendMirror {
        primitive: crate::builtins::primitive::MirrorPrimitive,
        mirror_register: u16,
        subject_register: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        failure: u32,
    },
    /// Builds a closure over the *compiled* block body. `captured_frame` is
    /// a runtime value the VM supplies from its current activation when the
    /// instruction executes.
    MakeClosure {
        destination: u16,
        parameters: Rc<Vec<Symbol>>,
        code: Rc<CompiledCode>,
        /// The registers whose values the closure is handed, in the order
        /// the block's own registers take them
        /// (`docs/design/execution.md`, "Converted representation"). Always
        /// empty under the reference lowering, and under the optimized one
        /// for a fallback closure, both of which reach every variable by
        /// reference.
        copied: Vec<u16>,
    },
    MakeArray {
        destination: u16,
        element_registers: Vec<u16>,
    },
    /// Builds this body's indirection vector: the `Array` its own
    /// captured-and-written locals live in, and which every block that needs
    /// one of them is handed a reference to
    /// (`docs/design/execution.md`, "Converted representation"). Emitted
    /// once, before the body's first statement, because a local slot's own
    /// initializer already writes through it.
    MakeVector {
        destination: u16,
        size: u16,
    },
    /// Reads one slot of an indirection vector built by `MakeVector`.
    /// `vector` must hold the `Array` the compiler built it as -- checked at
    /// run time, since a vector's size is a run-time value
    /// (`interpreter::locals::load_vector`).
    LoadVector {
        destination: u16,
        vector: u16,
        index: u16,
    },
    /// Writes one slot of an indirection vector; the mirror of `LoadVector`
    /// (`interpreter::locals::store_vector`).
    StoreVector {
        vector: u16,
        index: u16,
        source: u16,
    },
    /// Writes `self`'s instance field at the activation's slot base plus
    /// `own_index` -- emitted by instance-initializer compilation for a
    /// slot's own initializer expression, and by a lazy slot's getter
    /// (§6.3.3). `own_index` is the slot's position among the
    /// *mixin's own* slots (declaration order), never an absolute field
    /// index: the compiled initializer is shared by every application of
    /// its mixin (it lives on the mixin, not on a class object -- §6.2),
    /// and different applications legitimately have
    /// different absolute offsets for the same mixin's own slots depending
    /// on how many slots their own superclass contributes. The VM
    /// resolves the absolute index at run time via the activation's slot
    /// base (`Heap::activation_slot_base`): the own
    /// `MixinApplication.own_slot_base` of the application it was entered
    /// at, which is the level an initializer activation initializes -- one activation per
    /// level, so a base never describes a level other than its own -- and a
    /// lazy slot's getter's defining class. With `ReturnSlotIfFilled`, one of
    /// the two layout-dependent instructions (a class-shape-change flush must
    /// invalidate compiled initializers: `docs/design/liveness-and-reflection.md`,
    /// "Caches and their dependency keys") -- layout-dependent on the
    /// mixin's own slot order, not on the whole hierarchy's.
    InitializeSlot {
        source: u16,
        own_index: u32,
    },
    /// A lazy slot's getter's first instruction (§6.3.3): reads `self`'s
    /// field at the activation's slot base plus `own_index`, as
    /// `InitializeSlot` addresses it, and returns it from the method when it
    /// holds anything but `nil`; falls through to the initializer when it
    /// holds `nil`, which §6.3.3 reads as "not yet computed". A filled read
    /// therefore costs an activation. It was a `MethodFastPath` answered
    /// without one, but that arm, inlined into every send site of the run
    /// loop, taxed every method send for a rare feature
    /// (`docs/design/execution.md`, "What the platform module cost"); an
    /// instruction costs nothing to a send that never runs it.
    ReturnSlotIfFilled {
        own_index: u32,
    },
    /// §6.3.2: a new unresolved future of the closure in `closure`, one per
    /// initializer of a simultaneous slot clause
    /// (`docs/design/object-model.md`, "Simultaneous slots").
    MakeFuture {
        destination: u16,
        closure: u16,
    },
    /// The value `source` holds, seen through a future: itself when it is
    /// none, a resolved future's value, and for any other future what its
    /// `resolve` answers, which the instruction calls above its frame's
    /// window and takes into `destination` as a send takes its callee's
    /// value (`vm::resolve_future`). A simultaneous clause's end.
    ResolveFuture {
        destination: u16,
        source: u16,
    },
    /// `self`'s field at the activation's slot base plus `own_index`, as
    /// `InitializeSlot` addresses it: a simultaneous clause's end reads each
    /// slot back without a getter send, which a subclass could override.
    LoadOwnSlot {
        destination: u16,
        own_index: u32,
    },
    /// `InitializeSlot` without §3.1.1's check of a value's slot: the future
    /// a simultaneous clause stores first, which its end replaces with the
    /// value through an ordinary, checked `InitializeSlot`.
    InitializeSlotProvisionally {
        source: u16,
        own_index: u32,
    },
    /// A method or initializer body's `^`.
    Return {
        register: u16,
    },
    /// A body that fell off its end: a method returns `self`, a block its
    /// last expression's value. Treated by the VM exactly like `Return`;
    /// kept distinct so `disasm` output stays legible.
    ImplicitReturn {
        register: u16,
    },
    /// A `^` inside a block body -- unwinds to the activation's `home` via
    /// the shared `Mutator::raise_return`.
    NonLocalReturn {
        register: u16,
    },
    /// The guard-failure path of an inlined `whileTrue:`/`whileFalse:`:
    /// signals `NonBooleanReceiver` for the value in `register`, which the
    /// condition answered. Ends its path: nothing after it runs.
    SignalNonBoolean {
        register: u16,
    },
    /// Unconditional jump. Emitted only by control-flow inlining.
    Jump {
        target: u32,
    },
    /// Control-flow inlining's runtime guard: jumps if `register` does not hold
    /// a boolean at all.
    JumpIfNotBoolean {
        register: u16,
        target: u32,
    },
    /// Jumps if `register` holds exactly `false`; falls through
    /// for anything else (a `JumpIfNotBoolean` on the same register always
    /// precedes it in inlined code).
    BranchIfFalse {
        register: u16,
        target: u32,
    },
    /// Symmetric to `BranchIfFalse`; used for `whileFalse:`'s exit.
    BranchIfTrue {
        register: u16,
        target: u32,
    },
    /// An integer leaf's inlined fast path. Performs `operation` on `left` and
    /// `right` into `destination` when both hold a `SmallInteger` and the
    /// result fits a `SmallInteger`; otherwise jumps to `target`, where the
    /// ordinary send stands. That send's primitive promotes a result that
    /// does not fit to a `LargeInteger` and raises every error -- a
    /// non-integer operand, a zero divisor, a user subclass -- never this
    /// instruction, so there is one source for each of them.
    ///
    /// Reads and writes only registers of the activation executing it -- never
    /// another frame's by reference -- so its `outer_reach_of` reach is 0.
    IntegerBinary {
        operation: IntegerOperation,
        destination: u16,
        left: u16,
        right: u16,
        target: u32,
    },
    /// A factory body's allocation: a new instance of `self`, the class
    /// object the factory was sent to, into `destination`, after every
    /// check that refuses such an instance.
    ///
    /// Reads and writes only registers of the activation executing it, so
    /// its `outer_reach_of` reach is 0.
    AllocateInstance {
        destination: u16,
    },
    /// A factory body's initialization: runs the initializer of `self`'s
    /// level, the class object the factory was sent to, on the instance in
    /// `instance`, with the factory's arguments -- the executing
    /// activation's own argument registers, `0..argument_count` of its
    /// body, which it names by no list, so that a factory body's size does
    /// not grow with its arity; `destination` takes what it answers.
    ///
    /// Reads and writes only registers of the activation executing it, so
    /// its `outer_reach_of` reach is 0.
    InitializeInstance {
        instance: u16,
        destination: u16,
        call_site: CallSite,
    },
    /// A factory body's completion: clears the under-construction mark the
    /// allocation set on the instance in `instance`, once its initializer
    /// has returned normally, so that an instance of a value class becomes
    /// a value only then. On a value that carries no mark it does nothing,
    /// so that a crafted body can at most complete an instance early, never
    /// mark one.
    ///
    /// Reads only a register of the activation executing it and writes
    /// none, so its `outer_reach_of` reach is 0.
    CompleteInstance {
        instance: u16,
    },
    /// §6.1's check for a `<:` clause: the level the clause adds, `steps`
    /// above the activation's class, has a primary factory of `selector`.
    /// Writes no register.
    CheckAppliedClause {
        steps: u16,
        selector: Symbol,
    },
    /// An initializer's superclass initialization (§6.3): §6.1's check that
    /// the class `steps` above the activation's class has a primary
    /// factory of `selector`, then that class's initializer on `self`, with
    /// the clause's arguments in the slots at `argument_base`;
    /// `destination` takes what it answers.
    ///
    /// Reads and writes only registers of the activation executing it, so
    /// its `outer_reach_of` reach is 0.
    InitializeSuperclass {
        steps: u16,
        selector: Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    /// An initializer's initialization of a level a `<:` clause adds
    /// (§6.2): the own part of the level `steps` above the activation's
    /// class, on `self`, with the arguments in the slots at
    /// `argument_base`; `destination` takes what it answers.
    ///
    /// Reads and writes only registers of the activation executing it, so
    /// its `outer_reach_of` reach is 0.
    InitializeAppliedLevel {
        steps: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeKind {
    Method,
    Block,
    Initializer,
    /// A class declaration's superclass clause: the expression
    /// `newspeak-spec.pdf` §6.1 calls `ec`, compiled as a zero-argument body
    /// that evaluates it and returns the class object it produced. It is a
    /// code kind of its own rather than a `Method` with no declaration
    /// because the frame it runs in belongs to the *enclosing* class and
    /// carries no factory arguments -- `image::decode` reconciles a decoded
    /// body against what it is attached to by kind, so the two must not be
    /// confusable there.
    SuperclassClause,
}

impl CodeKind {
    /// The word a listing names the kind by -- `disassemble`'s line above a
    /// body's instructions, the trace's structured listing and the
    /// decoder's refusal of a body of another kind -- so that every reader
    /// of one finds the word the others write.
    pub fn word(self) -> &'static str {
        match self {
            CodeKind::Method => "method",
            CodeKind::Block => "block",
            CodeKind::Initializer => "initializer",
            CodeKind::SuperclassClause => "superclass clause",
        }
    }
}

/// How many register numbers a frame's header takes, between its arguments
/// and the rest of its registers: registers `0 .. argument_count` are the
/// arguments, `argument_count .. argument_count + HEADER_REGISTERS` are
/// never named by an instruction, and the copied values, the temporaries,
/// the vector register and scratch start at `argument_count +
/// HEADER_REGISTERS` (`docs/design/compiler.md`, "Registers"). So a send's
/// slots, at the top of its sender's live registers, are its callee's
/// arguments, the callee's header laid where they end, and every register
/// is still one addition from the frame's start. The frame header's word
/// count (`heap::frames::frame_header::COUNT`), which a compile-time
/// assertion holds it to.
pub const HEADER_REGISTERS: u16 = 14;

/// What a body is to an expression the debugger evaluates at a stop
/// (`docs/design/debugger.md`, "Evaluation").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum EvaluationPart {
    /// Nothing: a body of the program.
    #[default]
    None,
    /// The expression's own body, whose closure's maker is the stopped
    /// frame. Its steps outward go from maker to maker, the frames of
    /// fallback closures counted, since an expression names a variable in
    /// whichever of them the debugger found it.
    Expression,
    /// A block the expression creates, at any depth.
    Block,
}

#[derive(Clone)]
pub struct CompiledCode {
    pub kind: CodeKind,
    /// The instructions, stored only in their eight-byte encoding
    /// (`docs/design/execution.md`, "The compact instruction encoding"):
    /// the loop runs the slots, and every tool reads the decoded
    /// view (`instruction`, `instructions`).
    body: EncodedBody,
    pub argument_count: u16,
    /// One past the highest register number, in the order the registers
    /// are laid out: `argument_count`, then the `HEADER_REGISTERS` numbers
    /// of the frame's header, then `copied_count`, then the named
    /// temporaries, then one hidden register for the indirection vector
    /// when the body has vector variables, then the compiler-allocated
    /// scratch registers (`docs/design/compiler.md`, "Registers"). Both
    /// lowerings make it at least `argument_count + HEADER_REGISTERS`, but
    /// for a body past the register ceiling with too many arguments for
    /// that, whose registers are its arguments alone. An activation is
    /// pushed with `registers_above_header` registers above its header.
    pub register_count: u16,
    /// Maps a statement index to the half-open instruction range it compiled
    /// to -- the safepoint boundary, and how an activation's instruction
    /// `program_counter` maps back to the statement it is in. For a method or
    /// a block, the index runs through its local initializers (§3.6, in
    /// declaration order) first, then its `CodeBody.statements`; for an
    /// initializer, each slot initializer then each `initExpr`, in that
    /// order.
    pub statement_program_counter: Vec<(usize, Range<usize>)>,
    /// One past the highest call-site number among this body's own sends
    /// and its nested blocks' `family_size`s; 0 when there is none.
    pub family_size: u32,
    /// How many copied values a block's activation is handed, between its
    /// parameters and its temporaries. Zero for every other kind of body.
    pub copied_count: u16,
    /// The first scratch register: one past the arguments, the header's
    /// numbers, the copied values, the named temporaries and the
    /// indirection vector's register. Every send's argument slots start at
    /// or above it, so a callee laid on them has its header here or
    /// higher, and a block reaching this body's registers by reference
    /// reads and writes only those below it (`image::decode`'s
    /// verification holds an image to both). At most `register_count`.
    pub local_count: u16,
    /// Whether this is a fallback closure's body: a block of an inlined
    /// conditional, compiled for the real send the conditional falls back
    /// to (`CompiledCode::stands_in`; a code kind of its own on both
    /// wires).
    stands_in: bool,
    /// How many frames out the deepest by-reference read or write this body
    /// or a block it creates can reach, no frame that runs a fallback
    /// closure's body counted: `0` for converted code, `1` for a fallback
    /// closure that reads the registers of the frame whose variables it
    /// uses, more only under the reference lowering and in an evaluated
    /// expression. `MakeClosure` marks the creating activation when
    /// this is non-zero, unless that activation itself runs a fallback
    /// closure's body, whose own registers nothing reaches: the frame the
    /// closure names was marked when it made the outermost fallback
    /// closure. The mark is what makes a returning frame keep its
    /// registers (`docs/design/execution.md`, "Converted representation").
    /// Derived from the encoding by `from_builder`, never on the wire.
    ///
    /// **Every instruction that reads or writes another frame's registers by
    /// reference has to be named in `outer_reach_of`, and its eight-byte
    /// form in `compact::narrow_outer_reach`, answering its depth, never
    /// 0.** One that is not leaves the creating activation unmarked, its
    /// frame drops its registers when it returns, and the reads answer `nil`
    /// -- silent wrong output at exit status 0, not a crash. The round-trip
    /// tests' `assert_derived_as_decoded` holds the two lists to each other.
    pub outer_reach: u16,
    /// Whether the body itself -- not a block it creates, which has its own
    /// -- contains an instruction that addresses a slot of the level it was
    /// entered at (`addresses_own_slots_of` lists them). An activation of
    /// such a body records its receiver's guard when it is pushed, and only
    /// when the receiver's chain contains the level it is entered at, so
    /// that a receiver replaced before or during it is never written in the
    /// old layout
    /// (`docs/design/object-model.md`, "what a slot access checks"). Derived
    /// from the encoding by `from_builder`, never on the wire.
    ///
    /// **Every instruction that addresses a slot by `own_index` has to be
    /// named in `addresses_own_slots_of`, and its eight-byte form in
    /// `compact::narrow_addresses_own_slots`**: one that is not runs in an
    /// activation that recorded neither a guard nor an entered level, so
    /// its own-slot check (`interpreter::locals::check_own_slots`) refuses
    /// every object receiver and the instruction always raises. Both
    /// matches are exhaustive.
    pub addresses_own_slots: bool,
    /// Whether this is the body of `Closure>>on:do:`, `ensure:` or
    /// `ifCurtailed:`, and where its parameters and locals live: recognized
    /// only when the kernel is compiled (`compiler::unwind_marker`), so no
    /// other body carries one. The unwinder reads it off each activation's
    /// code as it pops (`interpreter::unwind`). Not on an image's wire, so a
    /// body an image decodes carries none; the embedded shipped code stores
    /// it, so a kernel body decoded from there carries its marker.
    pub unwind_marker: Option<UnwindMarker>,
    /// Whether this is the body of the kernel's `Object>>doesNotUnderstand:`,
    /// whose activation's argument, the `Message`, an overrun of the depth
    /// limit's reserve reads (`Mutator::overrun_of_the_reserve`) whether or
    /// not the body still does. Decided where the unwind marker is, when
    /// the kernel is compiled, and written where it is: by the embedded
    /// shipped code, never on an image's wire.
    pub(crate) is_kernel_does_not_understand: bool,
    /// The instructions over which the temporaries of each inlined block
    /// with temporaries this body lowers -- and its indirection vector's
    /// register -- are live, in canonical order
    /// (`InlinedLifetime`): outside every range of its registers a frame
    /// running this body holds nothing there that it reads again, and the
    /// collector's pre-pass drops them as it drops a callee's leftovers
    /// (`Heap::tainted_before`; `r[vm.compiler.inlined-temporaries-fresh]`).
    /// Empty for a body without such a block. Written by both wires.
    pub inlined_lifetimes: Box<[InlinedLifetime]>,
    pub source: Span,
    /// This body's id in the heap that last asked (`Heap::code_id`), so a
    /// closure or frame made of it finds its id without the heap's map.
    /// Never on any wire; a copy starts empty.
    pub(crate) code_id_cache: crate::heap::CodeIdCache,
    /// Where this body's rows start in the literal table of the heap that
    /// last asked (`Heap::literal_base`), so that a `LoadLiteral` finds its
    /// literal's one object without the table's map. Never on any wire; a
    /// copy starts empty.
    pub(crate) literal_base_cache: crate::heap::LiteralBaseCache,
    /// The registers the collector's pre-pass drops in a frame running this
    /// body, by program counter, filled the first time a frame stands
    /// there (`leftovers::RegisterSets`). Never on any wire; a copy starts
    /// empty.
    register_sets: leftovers::RegisterSets,
    /// Whether this body is a body-less declaration's own code: its full
    /// initializer (`Mixin::has_body`), or a block created in it at any
    /// depth. Such code runs only at the declaration's class object, and
    /// its lexical sends and `outer` start from the declaration's scope
    /// instead of the class object's (`interpreter::sends::lexical_origin`),
    /// so where they start is decided here, once, from the code -- never
    /// per send from the class object. Derived from the mixin the body is
    /// attached to (`Mixin::mark_declaration_code`) whenever a body-less
    /// mixin is built -- compiled, decoded from an image or from the
    /// embedded shipped code -- and never on any wire. A `Cell` because the
    /// decoders attach a body after it was shared.
    declaration_code: std::cell::Cell<bool>,
    /// Whether this body belongs to an expression the debugger evaluates,
    /// and is its own body or a block of it (`EvaluationPart`), marked when
    /// it is compiled (`compiler::evaluation`). Never on any wire: an
    /// evaluation's closure has no maker, so no image holds one.
    evaluation: std::cell::Cell<EvaluationPart>,
    /// Whether this body is compiled to machine code, and where, or how
    /// often it has been entered until it is (`jit::JitSlot`). Never on
    /// any wire: machine code lives in one interpreter's code zone, and a
    /// copy starts counting afresh.
    pub(crate) jit: crate::jit::JitSlot,
}

/// Every field of a `CompiledCode`, borrowed (`CompiledCode::fields`).
/// The ones a writer may leave out -- its one, the shipped code's encoder,
/// does -- are here all the same, so that leaving one out is a decision
/// written where it is made.
pub(crate) struct CompiledCodeFields<'code> {
    pub(crate) kind: &'code CodeKind,
    pub(crate) stands_in: &'code bool,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) body: &'code EncodedBody,
    pub(crate) argument_count: &'code u16,
    pub(crate) register_count: &'code u16,
    pub(crate) statement_program_counter: &'code [(usize, Range<usize>)],
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) family_size: &'code u32,
    pub(crate) copied_count: &'code u16,
    pub(crate) local_count: &'code u16,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) outer_reach: &'code u16,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) addresses_own_slots: &'code bool,
    pub(crate) unwind_marker: &'code Option<UnwindMarker>,
    pub(crate) is_kernel_does_not_understand: &'code bool,
    pub(crate) inlined_lifetimes: &'code [InlinedLifetime],
    pub(crate) source: &'code Span,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) code_id_cache: &'code crate::heap::CodeIdCache,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) literal_base_cache: &'code crate::heap::LiteralBaseCache,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) register_sets: &'code leftovers::RegisterSets,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) declaration_code: &'code std::cell::Cell<bool>,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) evaluation: &'code std::cell::Cell<EvaluationPart>,
    #[expect(dead_code, reason = "named so that a writer decides to leave it out")]
    pub(crate) jit: &'code crate::jit::JitSlot,
}

impl CompiledCode {
    /// How many registers an activation of this body has above its header:
    /// `register_count` less the arguments and the header's numbers, none
    /// for a body whose registers are its arguments alone.
    #[inline(always)]
    pub fn registers_above_header(&self) -> usize {
        usize::from(self.register_count)
            .saturating_sub(usize::from(self.argument_count) + usize::from(HEADER_REGISTERS))
    }

    /// How many registers whatever holds an activation of this body's off
    /// the stack has a place for -- an `Array` of registers, a frame object
    /// with fields for them, an image's record: its arguments
    /// and its registers above the header, the header's numbers left out
    /// (`Heap::frame_field_of_register`). Its arguments alone for a body
    /// whose registers are its arguments alone.
    #[inline]
    pub fn frame_register_count(&self) -> usize {
        usize::from(self.argument_count) + self.registers_above_header()
    }

    /// A body from its instructions, encoded at once; `family_size` and
    /// `outer_reach` and `addresses_own_slots` are derived from them, as the
    /// compiler derives them.
    /// It carries no unwind marker: only the kernel's compilation
    /// recognizes one. Its `local_count` is that of a body with no named
    /// temporaries and no indirection vector -- its arguments, the header's
    /// numbers and its copied values, at most `register_count` -- which a
    /// body built by hand with named temporaries sets itself.
    pub fn new(
        kind: CodeKind,
        instructions: Vec<Instruction>,
        argument_count: u16,
        register_count: u16,
        copied_count: u16,
        statement_program_counter: Vec<(usize, Range<usize>)>,
        source: Span,
    ) -> CompiledCode {
        let mut builder = CodeBuilder::new();
        for instruction in instructions {
            builder.emit(instruction);
        }
        let named =
            u32::from(argument_count) + u32::from(HEADER_REGISTERS) + u32::from(copied_count);
        let local_count = u16::try_from(named).unwrap_or(u16::MAX).min(register_count);
        CompiledCode::from_builder(
            kind,
            builder,
            argument_count,
            register_count,
            copied_count,
            local_count,
            statement_program_counter,
            source,
        )
    }

    /// A body from the builder a lowering or the image decoder emitted it
    /// into; `family_size`, `outer_reach` and `addresses_own_slots` are
    /// derived from it, read off its tables as `family_size_of`,
    /// `outer_reach_of` and `addresses_own_slots_of` read the decoded view,
    /// so that building a body decodes none of it.
    // Every field a body is built with but its derived ones, each a
    // different quantity, so a struct of them would only rename the list.
    #[expect(
        clippy::too_many_arguments,
        reason = "each field a body is built with is a different quantity; a struct of them would only rename the list"
    )]
    pub(crate) fn from_builder(
        kind: CodeKind,
        builder: CodeBuilder,
        argument_count: u16,
        register_count: u16,
        copied_count: u16,
        local_count: u16,
        statement_program_counter: Vec<(usize, Range<usize>)>,
        source: Span,
    ) -> CompiledCode {
        CompiledCode {
            kind,
            stands_in: false,
            family_size: builder.family_size(),
            outer_reach: builder.outer_reach(false),
            addresses_own_slots: builder.addresses_own_slots(),
            body: builder.finish(),
            argument_count,
            register_count,
            copied_count,
            local_count,
            statement_program_counter,
            unwind_marker: None,
            is_kernel_does_not_understand: false,
            inlined_lifetimes: Box::default(),
            source,
            code_id_cache: crate::heap::CodeIdCache::default(),
            literal_base_cache: crate::heap::LiteralBaseCache::default(),
            register_sets: leftovers::RegisterSets::default(),
            declaration_code: std::cell::Cell::new(false),
            evaluation: std::cell::Cell::default(),
            jit: crate::jit::JitSlot::default(),
        }
    }

    /// This body as a fallback closure's (`stands_in`), its `outer_reach`
    /// derived afresh as such a body's is (`outer_reach_of`).
    pub fn standing_in(mut self) -> CompiledCode {
        debug_assert_eq!(self.kind, CodeKind::Block);
        self.stands_in = true;
        self.outer_reach = self.body.outer_reach(true);
        self
    }

    /// Whether this is a fallback closure's body: that of a block of an
    /// inlined conditional, which runs only when the conditional's
    /// receiver is no Boolean and stands in for the code the conditional's
    /// frame holds inline. It declares no variable that another body
    /// reaches in its registers, so a step outward counts no frame that
    /// runs one (`Heap::frame_outward`), and its closure names, beside the
    /// frame that made it, the frame whose variables it uses
    /// (`Heap::closure_variables_frame`; `docs/design/execution.md`,
    /// "Fallback blocks").
    #[inline(always)]
    pub fn stands_in(&self) -> bool {
        self.stands_in
    }

    /// Whether a frame running this body keeps its registers past its
    /// return for `block`, a block it makes: where that block, or one
    /// inside it, reads them by reference. A fallback closure's body holds
    /// no register another body reads (`stands_in`).
    #[inline(always)]
    pub(crate) fn retains_for(&self, block: &CompiledCode) -> bool {
        block.outer_reach > 0 && !self.stands_in
    }

    /// What this body is to an evaluated expression (`EvaluationPart`).
    pub(crate) fn evaluation_part(&self) -> EvaluationPart {
        self.evaluation.get()
    }

    /// Marks this body as an evaluated expression's own and every block
    /// created in it as one of its blocks, each visited once.
    pub(crate) fn mark_evaluation(&self) {
        self.evaluation.set(EvaluationPart::Expression);
        let mut pending: Vec<&CompiledCode> = vec![self];
        while let Some(code) = pending.pop() {
            for block in code.body.created_blocks() {
                if block.code.evaluation.replace(EvaluationPart::Block) == EvaluationPart::None {
                    pending.push(block.code);
                }
            }
        }
    }

    /// Every field, borrowed, for a writer that decides each one's
    /// treatment by destructuring the answer without `..`: `CompiledCode`
    /// itself cannot be destructured so outside this module, since its
    /// `body` is private to keep every body built through `from_builder`.
    pub(crate) fn fields(&self) -> CompiledCodeFields<'_> {
        let CompiledCode {
            kind,
            stands_in,
            body,
            argument_count,
            register_count,
            statement_program_counter,
            family_size,
            copied_count,
            local_count,
            outer_reach,
            addresses_own_slots,
            unwind_marker,
            is_kernel_does_not_understand,
            inlined_lifetimes,
            source,
            code_id_cache,
            literal_base_cache,
            register_sets,
            declaration_code,
            evaluation,
            jit,
        } = self;
        CompiledCodeFields {
            kind,
            stands_in,
            body,
            argument_count,
            register_count,
            statement_program_counter,
            family_size,
            copied_count,
            local_count,
            outer_reach,
            addresses_own_slots,
            unwind_marker,
            is_kernel_does_not_understand,
            inlined_lifetimes,
            source,
            code_id_cache,
            literal_base_cache,
            register_sets,
            declaration_code,
            evaluation,
            jit,
        }
    }

    /// Whether this body is a body-less declaration's own code
    /// (`declaration_code`): what a lexical send and `outer` in it read to
    /// decide where they start.
    #[inline(always)]
    pub(crate) fn is_declaration_code(&self) -> bool {
        self.declaration_code.get()
    }

    /// Marks this body and every block created in it, at any depth, as a
    /// body-less declaration's own code (`declaration_code`). Walks with a
    /// worklist, so a deep nest of blocks recurses nowhere, and passes over
    /// a body already marked, so a block an image names twice is walked
    /// once.
    pub(crate) fn mark_declaration_code(&self) {
        let mut pending: Vec<&CompiledCode> = vec![self];
        while let Some(code) = pending.pop() {
            if code.declaration_code.replace(true) {
                continue;
            }
            pending.extend(code.body.created_blocks().map(|block| &**block.code));
        }
    }

    /// What `asked` answers at `program_counter` if it is kept already
    /// (`leftovers::KeptSets::registers_at`); `None` otherwise.
    pub(crate) fn kept_registers_at(
        &self,
        program_counter: u32,
        asked: leftovers::Asked,
    ) -> Option<std::cell::Ref<'_, [Range<u16>]>> {
        self.register_sets.kept(program_counter, asked)
    }

    /// The answers to `asks`, ascending, keeping none, `instructions` being
    /// the body's, which the caller has decoded; `None` for a crafted
    /// body whose answers are too many, on their own or for the `left`
    /// ranges (`leftovers::RegisterSets::answer`).
    pub(crate) fn answer_registers_at(
        &self,
        instructions: &[Instruction],
        asks: &[(u32, leftovers::Asked)],
        left: u64,
    ) -> Option<Vec<Vec<Range<u16>>>> {
        self.register_sets.answer(self, instructions, asks, left)
    }

    /// The instruction at `index`, decoded: what was emitted there.
    pub fn instruction(&self, index: usize) -> Instruction {
        self.body.instruction(index)
    }

    /// Every instruction, decoded -- for tools and tests; the loop reads
    /// `slot`.
    pub fn instructions(&self) -> Vec<Instruction> {
        self.body.instructions()
    }

    pub fn instruction_count(&self) -> usize {
        self.body.len()
    }

    /// Whether this is the body a body past the register ceiling compiled
    /// to (`compiler::body_too_large`), with its arity saturated at
    /// `u16::MAX` because it stands for `given` arguments, more than a `u16`
    /// counts. Such a body raises before it reads a register, so it may be
    /// handed all of them.
    pub fn stands_for_too_many_arguments(&self, given: usize) -> bool {
        self.argument_count == u16::MAX
            && given > usize::from(u16::MAX)
            && self.instruction_count() > 0
            && matches!(
                self.instruction(0),
                Instruction::LoadLiteral {
                    literal: Literal::BodyTooLarge(_),
                    ..
                }
            )
    }

    /// The slot the run loop fetches, `Breakpoint` where one is set
    /// (`compact::EncodedBody::slot`).
    pub(crate) fn slot(&self, index: usize) -> CompactInstruction {
        self.body.slot(index)
    }

    /// The instruction slot `index` holds without its breakpoint
    /// (`compact::EncodedBody::original`).
    pub(crate) fn original(&self, index: usize) -> CompactInstruction {
        self.body.original(index)
    }

    /// Sets a breakpoint at instruction `index`, as `patch_all` does.
    #[cfg(test)]
    pub(crate) fn patch(&self, index: usize) {
        self.body.patch(index);
    }

    /// Sets a breakpoint at each instruction of `indices`: the run loop's
    /// fetch answers `Breakpoint` there, and every other reader the
    /// instruction it replaced (`docs/design/debugger.md`, "Where the
    /// original lives"). Patching a patched index changes nothing; the
    /// originals are rebuilt once for the whole set
    /// (`compact::EncodedBody::patch_all`).
    pub(crate) fn patch_all(&self, indices: &[usize]) {
        self.body.patch_all(indices);
    }

    /// Removes the breakpoint at instruction `index`, as `restore_all`
    /// does.
    #[cfg(test)]
    pub(crate) fn restore(&self, index: usize) {
        self.body.restore(index);
    }

    /// Removes the breakpoint at each instruction of `indices` that holds
    /// one, the originals rebuilt once for the whole set
    /// (`compact::EncodedBody::restore_all`).
    pub(crate) fn restore_all(&self, indices: &[usize]) {
        self.body.restore_all(indices);
    }

    /// Whether a breakpoint is set at instruction `index`.
    pub(crate) fn is_patched(&self, index: usize) -> bool {
        self.body.is_patched(index)
    }

    /// Whether a breakpoint is set anywhere in this body, its blocks' own
    /// bodies not included.
    pub(crate) fn has_patches(&self) -> bool {
        self.body.has_patches()
    }

    /// The cached send at `index`, read without decoding it
    /// (`compact::EncodedBody::cached_send`).
    pub(crate) fn cached_send(&self, index: usize) -> Option<CachedSend> {
        self.body.cached_send(index)
    }

    /// Whether the instruction at `index` is a send of any kind, read
    /// without decoding it (`compact::EncodedBody::is_send`).
    pub(crate) fn is_send(&self, index: usize) -> bool {
        self.body.is_send(index)
    }

    /// Whether the instruction at `index` is stored in a wide form -- a
    /// `Wide` slot, or a send's wide form -- rather than in eight bytes.
    /// For tests that a body past a table's sixteen-bit index really took
    /// the wide form; nothing else needs to tell the forms apart.
    #[doc(hidden)]
    pub fn is_wide(&self, index: usize) -> bool {
        matches!(
            self.body.original(index),
            CompactInstruction::Wide { .. }
                | CompactInstruction::SendPublicWide { .. }
                | CompactInstruction::SendInlinableWide { .. }
                | CompactInstruction::SendLexicalWide { .. }
                | CompactInstruction::SendSuperWide { .. }
        )
    }

    /// Whether the `NS_NEXT_STRESS_WIDEN_INSTRUCTIONS` stress mode is on, which
    /// makes every instruction of a body built by the compiler take a wide
    /// form. The one reading of that variable, for the tests whose expectation
    /// of a form depends on it.
    #[doc(hidden)]
    pub fn every_instruction_is_wide() -> bool {
        crate::interpreter::safepoint::stress_widen_instructions_from_env()
    }

    pub(crate) fn body(&self) -> &EncodedBody {
        &self.body
    }

    pub(crate) fn body_mut(&mut self) -> &mut EncodedBody {
        &mut self.body
    }
}

thread_local! {
    /// The bodies the print under way on this thread has printed, by their
    /// addresses, which its borrow of the outermost keeps; `None` while
    /// none is under way.
    static PRINTED: std::cell::RefCell<Option<std::collections::HashSet<usize>>> =
        const { std::cell::RefCell::new(None) };
}

/// The print of the outermost body: once it ends, however it ends, the next
/// one prints every body again.
struct OutermostPrint;

impl Drop for OutermostPrint {
    fn drop(&mut self) {
        PRINTED.set(None);
    }
}

/// Every field, a body made in several others printed where the first makes
/// it and named by its source at the rest (`disassemble` does the same): the
/// ways from a body to one inside it may be exponentially many, and a failed
/// assertion prints both its sides.
impl std::fmt::Debug for CompiledCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let address = std::ptr::from_ref(self).addr();
        let (outermost, first) = PRINTED.with_borrow_mut(|printed| {
            let outermost = printed.is_none();
            (
                outermost.then(|| OutermostPrint),
                printed.get_or_insert_default().insert(address),
            )
        });
        if !first {
            return write!(formatter, "CompiledCode printed above ({:?})", self.source);
        }
        let CompiledCode {
            kind,
            stands_in,
            body,
            argument_count,
            register_count,
            statement_program_counter,
            family_size,
            copied_count,
            local_count,
            outer_reach,
            addresses_own_slots,
            unwind_marker,
            is_kernel_does_not_understand,
            inlined_lifetimes,
            source,
            code_id_cache,
            literal_base_cache,
            register_sets,
            declaration_code,
            evaluation,
            jit,
        } = self;
        let written = formatter
            .debug_struct("CompiledCode")
            .field("kind", kind)
            .field("stands_in", stands_in)
            .field("body", body)
            .field("argument_count", argument_count)
            .field("register_count", register_count)
            .field("statement_program_counter", statement_program_counter)
            .field("family_size", family_size)
            .field("copied_count", copied_count)
            .field("local_count", local_count)
            .field("outer_reach", outer_reach)
            .field("addresses_own_slots", addresses_own_slots)
            .field("unwind_marker", unwind_marker)
            .field(
                "is_kernel_does_not_understand",
                is_kernel_does_not_understand,
            )
            .field("inlined_lifetimes", inlined_lifetimes)
            .field("source", source)
            .field("code_id_cache", code_id_cache)
            .field("literal_base_cache", literal_base_cache)
            .field("register_sets", register_sets)
            .field("declaration_code", declaration_code)
            .field("evaluation", evaluation)
            .field("jit", jit)
            .finish();
        drop(outermost);
        written
    }
}

/// Two bodies are equal when they mean the same: every field but the
/// encoding, and the instructions the encoding decodes to, so a body built
/// narrow equals the same body built by `CodeBuilder::always_wide`. A
/// `Float` literal compares by its bits: the question is whether two bodies
/// are the same, not whether their floats are numerically equal, so a NaN
/// equals the NaN of the same payload and no other, and `0.0` differs from
/// `-0.0` -- what the encoding keeps, and what a program can observe.
impl PartialEq for CompiledCode {
    fn eq(&self, other: &CompiledCode) -> bool {
        self.equals(other, &mut ComparedBodies::default())
    }
}

/// The pairs of bodies a comparison has met, by their addresses: a block's
/// body with several makers is compared once for each pair it stands in,
/// not once for each path of makers to it, of which there may be
/// exponentially many. A pair met again while its comparison still runs
/// cannot be, since no body holds itself; one that differed ends the
/// comparison with `false`.
#[derive(Default)]
struct ComparedBodies {
    met: std::collections::HashSet<(usize, usize)>,
}

impl ComparedBodies {
    /// Whether the bodies `left` and `right` are alike by `compare`,
    /// asked only where they have not been compared before.
    fn alike(
        &mut self,
        left: &CompiledCode,
        right: &CompiledCode,
        compare: impl FnOnce(&CompiledCode, &CompiledCode, &mut ComparedBodies) -> bool,
    ) -> bool {
        let address = |code: &CompiledCode| std::ptr::from_ref(code).addr();
        !self.met.insert((address(left), address(right))) || compare(left, right, self)
    }
}

impl CompiledCode {
    /// `==`, the blocks' bodies compared once a pair (`ComparedBodies`).
    fn equals(&self, other: &CompiledCode, compared: &mut ComparedBodies) -> bool {
        // Destructured, so that a field added to `CompiledCode` must be
        // decided here.
        let CompiledCode {
            kind,
            stands_in,
            body: _,
            argument_count,
            register_count,
            statement_program_counter,
            family_size,
            copied_count,
            local_count,
            outer_reach,
            addresses_own_slots,
            unwind_marker,
            is_kernel_does_not_understand,
            inlined_lifetimes,
            source,
            code_id_cache: _,
            literal_base_cache: _,
            // What the collector asked of the body, not the body.
            register_sets: _,
            // Derived from the mixin the body is attached to, not from the
            // body: a body compiled alone and the same body attached to a
            // body-less mixin mean the same instructions.
            declaration_code: _,
            // Who runs the body, not the body.
            evaluation: _,
            // Whether this interpreter has compiled the body, not the body.
            jit: _,
        } = self;
        *kind == other.kind
            && *stands_in == other.stands_in
            && *argument_count == other.argument_count
            && *register_count == other.register_count
            && *statement_program_counter == other.statement_program_counter
            && *family_size == other.family_size
            && *copied_count == other.copied_count
            && *local_count == other.local_count
            && *outer_reach == other.outer_reach
            && *addresses_own_slots == other.addresses_own_slots
            && *unwind_marker == other.unwind_marker
            && *is_kernel_does_not_understand == other.is_kernel_does_not_understand
            && *inlined_lifetimes == other.inlined_lifetimes
            && *source == other.source
            && self.instruction_count() == other.instruction_count()
            && (0..self.instruction_count()).all(|index| {
                instructions_alike(
                    &self.instruction(index),
                    &other.instruction(index),
                    &mut |own, others| {
                        compared.alike(own, others, |own, others, compared| {
                            own.equals(others, compared)
                        })
                    },
                )
            })
    }
}

/// Whether `again`, a body compiled again, is the running body `running`
/// (`docs/design/debugger.md`, decision 11): equal kind, counts,
/// `local_count`, `family_size`, `statement_program_counter` and
/// instructions (`Instruction::is_identical_to`), a `MakeClosure`'s block
/// compared by this same function -- never by `==`, which compares
/// `source` -- and `source`, `unwind_marker` and the caches ignored. A
/// span is ignored so that a body an edit elsewhere in its module moved is
/// still the body its text now compiles to; the unwind marker, because an
/// image's body carries none (`CompiledCode::unwind_marker`), and where it
/// is is decided by the instructions compared anyway.
///
/// Recursive along the blocks' nesting, no deeper than `again`'s, which
/// the parser bounds: `again` is always compiled from parsed text. A body
/// with several makers is compared once for each body of the other side it
/// stands beside (`ComparedBodies`).
pub(crate) fn compiles_alike(running: &CompiledCode, again: &CompiledCode) -> bool {
    bodies_compile_alike(running, again, &mut ComparedBodies::default())
}

fn bodies_compile_alike(
    running: &CompiledCode,
    again: &CompiledCode,
    compared: &mut ComparedBodies,
) -> bool {
    // Destructured, so that a field added to `CompiledCode` must be
    // decided here.
    let CompiledCode {
        kind,
        stands_in,
        body: _,
        argument_count,
        register_count,
        statement_program_counter,
        family_size,
        copied_count,
        local_count,
        outer_reach,
        addresses_own_slots,
        unwind_marker: _,
        // Ignored as the unwind marker is.
        is_kernel_does_not_understand: _,
        inlined_lifetimes,
        source: _,
        code_id_cache: _,
        literal_base_cache: _,
        register_sets: _,
        declaration_code: _,
        evaluation: _,
        jit: _,
    } = running;
    *kind == again.kind
        && *stands_in == again.stands_in
        && *argument_count == again.argument_count
        && *register_count == again.register_count
        && *statement_program_counter == again.statement_program_counter
        && *family_size == again.family_size
        && *copied_count == again.copied_count
        && *local_count == again.local_count
        && *outer_reach == again.outer_reach
        && *addresses_own_slots == again.addresses_own_slots
        // The metadata names an inlined block's temporaries where the body
        // compiled again keeps them live; a running body that drops them
        // elsewhere would show a value the pre-pass may have taken.
        && *inlined_lifetimes == again.inlined_lifetimes
        && running.instruction_count() == again.instruction_count()
        && (0..running.instruction_count())
            .all(|index| {
                instructions_alike(
                    &running.instruction(index),
                    &again.instruction(index),
                    &mut |running, again| compared.alike(running, again, bodies_compile_alike),
                )
            })
}

/// Whether two instructions are the same: a `MakeClosure` by its fields and
/// its block's bodies as `bodies_alike` compares them, every other
/// instruction identical.
fn instructions_alike(
    running: &Instruction,
    again: &Instruction,
    bodies_alike: &mut impl FnMut(&CompiledCode, &CompiledCode) -> bool,
) -> bool {
    match (running, again) {
        (
            Instruction::MakeClosure {
                destination: running_destination,
                parameters: running_parameters,
                code: running_code,
                copied: running_copied,
            },
            Instruction::MakeClosure {
                destination: again_destination,
                parameters: again_parameters,
                code: again_code,
                copied: again_copied,
            },
        ) => {
            running_destination == again_destination
                && running_parameters == again_parameters
                && running_copied == again_copied
                && bodies_alike(running_code, again_code)
        }
        _ => running.is_identical_to(again),
    }
}

/// One stretch of instructions over which the temporaries of an inlined
/// block with temporaries live in the frame that lowers the block: its
/// `registers` -- every register of the block's temporaries and its
/// vector's register, contiguous below the body's local count -- and the
/// `instructions` of one evaluation's part, from the writes that start it
/// afresh to the instruction that last reads its value (`compiler::lower`'s
/// `close_inlined_evaluations`). A block lowered more than once -- a split
/// block's two copies, a loop's fragment and the loop, a condition and the
/// move of its value on the path that signals -- has a stretch for each
/// part, with the same registers.
///
/// A frame whose program counter stands in no stretch of a block's
/// registers holds nothing there that it reads again: each evaluation
/// writes them afresh before it reads them, which the leftover analysis
/// checks (`bytecode::leftovers::check`). So the collector's pre-pass
/// drops them there (`bytecode::leftovers::with_ended_temporaries`), and a
/// loop keeps no turn's temporaries into the next, as a real block's
/// activation keeps nothing once it returned
/// (`r[vm.compiler.inlined-temporaries-fresh]`).
///
/// A body's stretches are in canonical order, which the image decoder
/// holds an image to (`r[bytecode.verify.inlined-lifetimes]`): by their
/// registers' start, then their instructions' start; two blocks' registers
/// apart, one block's stretches apart -- not touching -- and in order of
/// their instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlinedLifetime {
    pub registers: Range<u16>,
    pub instructions: Range<u32>,
}

/// What makes an activation matter to the unwinder
/// (`docs/design/core-library.md`, "Exceptions"): each variant
/// names the registers of the kernel method's parameters and locals, in the
/// layout `docs/design/compiler.md`, "Registers" gives a method -- its
/// parameters, then its named temporaries in declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnwindMarker {
    /// `on:do:`: the registers holding the exception class, the handler
    /// block and the `handlerActive` local.
    Handler {
        class_register: u16,
        block_register: u16,
        active_register: u16,
    },
    /// `ensure:`: the block to run and the `complete` local that says it ran.
    Ensure {
        block_register: u16,
        complete_register: u16,
    },
    /// `ifCurtailed:`: the block, run only on an unwind, and its `complete`
    /// local.
    IfCurtailed {
        block_register: u16,
        complete_register: u16,
    },
}

/// The OR-pattern naming every instruction variant that carries a call
/// site, parameterized on the binding name so it expands identically inside
/// a `&self` match (binding a `&CallSite`) and a `&mut self` one (binding a
/// `&mut CallSite`) -- Rust's default binding modes pick the right one from
/// the match subject's own mutability. Declared once so `call_site` and
/// `call_site_mut` cannot enumerate the four send variants differently from
/// each other: before this existed, `image::decode`'s numbering pass
/// hand-listed the same four variants a second time, independently of
/// `call_site`'s list, and a fifth call-site-carrying variant added to one
/// list and not the other would decode silently wrong -- `family_size_of`
/// (which reads through `call_site`) would count its sends, but the
/// numbering pass would never assign them a number, so two such sends could
/// share a cache entry and run each other's targets at exit status 0.
macro_rules! call_site_variants {
    ($binding:ident) => {
        Instruction::SendLexical {
            call_site: $binding,
            ..
        } | Instruction::SendPublic {
            call_site: $binding,
            ..
        } | Instruction::SendInlinable {
            call_site: $binding,
            ..
        } | Instruction::SendSuper {
            call_site: $binding,
            ..
        }
    };
}

/// `call_site_variants!` and the three initializer invocations, whose
/// initializer cells are numbered among the sends: every variant that
/// takes a slot in its family's range, which `feedback_site` and
/// `feedback_site_mut` enumerate alike for the reason `call_site_variants!`
/// exists.
macro_rules! feedback_site_variants {
    ($binding:ident) => {
        call_site_variants!($binding)
            | Instruction::InitializeInstance {
                call_site: $binding,
                ..
            }
            | Instruction::InitializeSuperclass {
                call_site: $binding,
                ..
            }
            | Instruction::InitializeAppliedLevel {
                call_site: $binding,
                ..
            }
    };
}

impl Instruction {
    /// A send's call site; `None` for every other instruction.
    pub fn call_site(&self) -> Option<CallSite> {
        match self {
            call_site_variants!(site) => Some(*site),
            _ => None,
        }
    }

    /// The feedback slot an instruction takes in its family's range: a
    /// send's call site, or the initializer cell of `InitializeInstance`,
    /// `InitializeSuperclass` and `InitializeAppliedLevel`, numbered among
    /// the family's sends (`docs/design/dispatch.md`, "The initializer
    /// cell"); `None` for every other instruction. What a family's size
    /// counts and the image decoder numbers.
    pub fn feedback_site(&self) -> Option<CallSite> {
        match self {
            feedback_site_variants!(site) => Some(*site),
            _ => None,
        }
    }

    /// `feedback_site`'s mutable twin, for the one place that assigns a
    /// feedback slot rather than reads one (`EncodedBody::for_each_emitted_mut`,
    /// through which the image decoder numbers them). Shares
    /// `feedback_site_variants!` with `feedback_site` above.
    pub fn feedback_site_mut(&mut self) -> Option<&mut CallSite> {
        match self {
            feedback_site_variants!(site) => Some(site),
            _ => None,
        }
    }

    /// The selector and the argument sources of a send whose selector
    /// decides how many arguments it passes -- a lexical, public, inlinable
    /// or super send -- which the decoder and both lowerings hold to the
    /// selector's arity (`bytecode.verify.send-arity`); `None` for every
    /// other instruction. No `_` arm, so that a new instruction must
    /// decide.
    pub(crate) fn sent_message(&self) -> Option<(Symbol, &[u16])> {
        match self {
            Instruction::SendLexical {
                selector,
                argument_sources,
                ..
            }
            | Instruction::SendPublic {
                selector,
                argument_sources,
                ..
            }
            | Instruction::SendInlinable {
                selector,
                argument_sources,
                ..
            }
            | Instruction::SendSuper {
                selector,
                argument_sources,
                ..
            } => Some((*selector, argument_sources)),
            // Sends that name no selector the count is held to:
            // `SendMirror` names a row of the VM mirror's table and has no
            // wire tag, so only the kernel's own code holds one;
            // `InitializeSuperclass`'s arguments are checked when it runs,
            // against the factory of the class it initializes, before
            // anything is entered (`instantiate::check_arity`);
            // `InitializeAppliedLevel` passes the applying declaration's
            // factory arguments to a level's initializer, checked as it
            // runs against that body; and `CheckAppliedClause` passes no
            // argument at all.
            Instruction::SendMirror { .. }
            | Instruction::InitializeSuperclass { .. }
            | Instruction::InitializeAppliedLevel { .. }
            | Instruction::CheckAppliedClause { .. } => None,
            // Every other instruction delivers no message. `IntegerBinary`
            // computes its operation inline and jumps to the ordinary send
            // that follows it, which is checked as a send.
            Instruction::LoadLiteral { .. }
            | Instruction::LoadSelf { .. }
            | Instruction::LoadEnclosingObject { .. }
            | Instruction::Move { .. }
            | Instruction::StoreLocal { .. }
            | Instruction::LoadOuterLocal { .. }
            | Instruction::StoreOuterLocal { .. }
            | Instruction::MakeClosure { .. }
            | Instruction::MakeArray { .. }
            | Instruction::MakeVector { .. }
            | Instruction::LoadVector { .. }
            | Instruction::StoreVector { .. }
            | Instruction::InitializeSlot { .. }
            | Instruction::ReturnSlotIfFilled { .. }
            | Instruction::MakeFuture { .. }
            | Instruction::ResolveFuture { .. }
            | Instruction::LoadOwnSlot { .. }
            | Instruction::InitializeSlotProvisionally { .. }
            | Instruction::Return { .. }
            | Instruction::ImplicitReturn { .. }
            | Instruction::NonLocalReturn { .. }
            | Instruction::SignalNonBoolean { .. }
            | Instruction::Jump { .. }
            | Instruction::JumpIfNotBoolean { .. }
            | Instruction::BranchIfFalse { .. }
            | Instruction::BranchIfTrue { .. }
            | Instruction::IntegerBinary { .. }
            | Instruction::AllocateInstance { .. }
            | Instruction::CompleteInstance { .. }
            | Instruction::InitializeInstance { .. } => None,
        }
    }

    /// Whether the interpreter stores the instruction's program counter
    /// into its activation's header on every path through it (`vm::run`'s
    /// doc comment): every send and initializer invocation, whose callee
    /// runs above the frame and whose return resumes it there (`vm::invoke`,
    /// `vm::send_mirror`), a `MakeClosure` (`vm::make_closure_into`) and a
    /// `NonLocalReturn` (`vm::non_local_return`). A machine body whose
    /// frame is reified stores it at each of them too, so that the frame's
    /// divorce records what the interpreter's records
    /// (`r[vm.machine.reify-only-in-twin]`). Every other instruction stores
    /// it, if at all, only on a path that raises an error or forces a
    /// future, which machine code leaves to the interpreter by an exit, and
    /// the interpreter, running the instruction again, stores it. No `_`
    /// arm, so that a new instruction must decide.
    pub(crate) fn stores_program_counter(&self) -> bool {
        match self {
            Instruction::SendLexical { .. }
            | Instruction::SendPublic { .. }
            | Instruction::SendInlinable { .. }
            | Instruction::SendSuper { .. }
            | Instruction::SendMirror { .. }
            | Instruction::InitializeInstance { .. }
            | Instruction::InitializeSuperclass { .. }
            | Instruction::InitializeAppliedLevel { .. }
            | Instruction::MakeClosure { .. }
            | Instruction::NonLocalReturn { .. } => true,
            // Stored only where the instruction raises an error
            // (`vm::raise`) or meets a future it forces
            // (`vm::resolve_future`, `vm::force_and_reexecute`), or never.
            Instruction::LoadLiteral { .. }
            | Instruction::LoadSelf { .. }
            | Instruction::LoadEnclosingObject { .. }
            | Instruction::Move { .. }
            | Instruction::StoreLocal { .. }
            | Instruction::LoadOuterLocal { .. }
            | Instruction::StoreOuterLocal { .. }
            | Instruction::MakeArray { .. }
            | Instruction::MakeVector { .. }
            | Instruction::LoadVector { .. }
            | Instruction::StoreVector { .. }
            | Instruction::InitializeSlot { .. }
            | Instruction::ReturnSlotIfFilled { .. }
            | Instruction::MakeFuture { .. }
            | Instruction::ResolveFuture { .. }
            | Instruction::LoadOwnSlot { .. }
            | Instruction::InitializeSlotProvisionally { .. }
            | Instruction::Return { .. }
            | Instruction::ImplicitReturn { .. }
            | Instruction::SignalNonBoolean { .. }
            | Instruction::Jump { .. }
            | Instruction::JumpIfNotBoolean { .. }
            | Instruction::BranchIfFalse { .. }
            | Instruction::BranchIfTrue { .. }
            | Instruction::IntegerBinary { .. }
            | Instruction::AllocateInstance { .. }
            | Instruction::CompleteInstance { .. }
            | Instruction::CheckAppliedClause { .. } => false,
        }
    }

    /// The argument base and the argument sources of a send or an
    /// initializer invocation that names its argument slots; `None` for
    /// every other instruction, `InitializeInstance` among them, whose
    /// arguments are its body's own. No `_` arm, so that a new instruction
    /// must decide.
    pub fn argument_slots(&self) -> Option<(u16, &[u16])> {
        match self {
            Instruction::SendLexical {
                argument_base,
                argument_sources,
                ..
            }
            | Instruction::SendPublic {
                argument_base,
                argument_sources,
                ..
            }
            | Instruction::SendInlinable {
                argument_base,
                argument_sources,
                ..
            }
            | Instruction::SendSuper {
                argument_base,
                argument_sources,
                ..
            }
            | Instruction::SendMirror {
                argument_base,
                argument_sources,
                ..
            }
            | Instruction::InitializeSuperclass {
                argument_base,
                argument_sources,
                ..
            }
            | Instruction::InitializeAppliedLevel {
                argument_base,
                argument_sources,
                ..
            } => Some((*argument_base, argument_sources)),
            Instruction::LoadLiteral { .. }
            | Instruction::LoadSelf { .. }
            | Instruction::LoadEnclosingObject { .. }
            | Instruction::Move { .. }
            | Instruction::StoreLocal { .. }
            | Instruction::LoadOuterLocal { .. }
            | Instruction::StoreOuterLocal { .. }
            | Instruction::MakeClosure { .. }
            | Instruction::MakeArray { .. }
            | Instruction::MakeVector { .. }
            | Instruction::LoadVector { .. }
            | Instruction::StoreVector { .. }
            | Instruction::InitializeSlot { .. }
            | Instruction::ReturnSlotIfFilled { .. }
            | Instruction::MakeFuture { .. }
            | Instruction::ResolveFuture { .. }
            | Instruction::LoadOwnSlot { .. }
            | Instruction::InitializeSlotProvisionally { .. }
            | Instruction::Return { .. }
            | Instruction::ImplicitReturn { .. }
            | Instruction::NonLocalReturn { .. }
            | Instruction::SignalNonBoolean { .. }
            | Instruction::Jump { .. }
            | Instruction::JumpIfNotBoolean { .. }
            | Instruction::BranchIfFalse { .. }
            | Instruction::BranchIfTrue { .. }
            | Instruction::IntegerBinary { .. }
            | Instruction::AllocateInstance { .. }
            | Instruction::CompleteInstance { .. }
            | Instruction::InitializeInstance { .. }
            | Instruction::CheckAppliedClause { .. } => None,
        }
    }

    /// Whether `self` and `other` are the same instruction: `==`, except
    /// that a `Float` literal compares by its bits, so that a NaN's payload
    /// and a zero's sign count (`CompiledCode`'s `PartialEq`).
    pub(crate) fn is_identical_to(&self, other: &Instruction) -> bool {
        match (self, other) {
            (
                Instruction::LoadLiteral {
                    destination: own_destination,
                    literal: Literal::Float(own_value),
                },
                Instruction::LoadLiteral {
                    destination: other_destination,
                    literal: Literal::Float(other_value),
                },
            ) => {
                own_destination == other_destination && own_value.to_bits() == other_value.to_bits()
            }
            _ => self == other,
        }
    }

    /// Sets the target of a jump, of an inlined integer operation's
    /// fallback, or of a mirror send's failure block -- the instructions a
    /// lowering emits before it knows where they go.
    pub(crate) fn set_target(&mut self, target: u32) {
        match self {
            Instruction::Jump {
                target: jump_target,
            }
            | Instruction::JumpIfNotBoolean {
                target: jump_target,
                ..
            }
            | Instruction::BranchIfFalse {
                target: jump_target,
                ..
            }
            | Instruction::BranchIfTrue {
                target: jump_target,
                ..
            }
            // The fast path's own guard: its `target` is where the fallback
            // send stands, patched exactly like a jump's.
            | Instruction::IntegerBinary {
                target: jump_target,
                ..
            }
            // A mirror send's `failure` is where its inlined block stands.
            | Instruction::SendMirror {
                failure: jump_target,
                ..
            } => *jump_target = target,
            other => unreachable!("internal: set_target on a non-jump instruction {other:?}"),
        }
    }
}

/// One past the highest call-site number among `instructions`' sends and
/// the `family_size` of every block they create; 0 when there is none.
/// `UNCACHED` sends are not numbered. The compiler and the decoder both
/// derive a body's through `CompiledCode::from_builder`, off the encoding
/// (`compact`'s `Tables::family_size`, which calls this for the wide
/// table), so the two cannot disagree about a body; the round-trip tests'
/// `assert_derived_as_decoded` hold that derivation to this function over
/// the decoded view.
pub(crate) fn family_size_of(instructions: &[Instruction]) -> u32 {
    instructions
        .iter()
        .map(|instruction| match instruction {
            Instruction::MakeClosure { code, .. } => code.family_size,
            other => match other.feedback_site() {
                Some(site) if site != CallSite::UNCACHED => site.number + 1,
                _ => 0,
            },
        })
        .max()
        .unwrap_or(0)
}

/// How far `block` reaches out of the frame of the body that makes it, a
/// body that `stands_in` or not (`outer_reach_of`).
pub(crate) fn reach_through(block: &CompiledCode, stands_in: bool) -> u16 {
    if stands_in {
        block.outer_reach
    } else {
        block.outer_reach.saturating_sub(1)
    }
}

/// A body's `outer_reach`. A nested block's reach counts one level less from
/// here: the frame it reaches through is the one this body creates -- unless
/// the body `stands_in`, a fallback closure's, whose frame no step outward
/// counts, so that a block it makes reaches as far from it as from the
/// block itself (`CompiledCode::stands_in`). The
/// compiler and the decoder both derive a body's through
/// `CompiledCode::from_builder`, off the encoding: `compact`'s
/// `narrow_outer_reach` for an eight-byte slot, this function for the wide
/// table. The round-trip tests' `assert_derived_as_decoded` hold that
/// derivation to this function over the decoded view.
///
/// **The match below answers every instruction's reach, with no `_` arm, and
/// so does `narrow_outer_reach` for the eight-byte forms**, so that a new
/// instruction must decide. One that reached another frame's registers by
/// reference but answered `0` would leave `MakeClosure` unable to mark the
/// creating activation: the frame would lose its registers when it returns,
/// and every read through it would answer `nil` without a word
/// (`docs/design/execution.md`, "The divorce").
pub(crate) fn outer_reach_of(instructions: &[Instruction], stands_in: bool) -> u16 {
    instructions
        .iter()
        .map(|instruction| match instruction {
            Instruction::LoadOuterLocal { depth, .. }
            | Instruction::StoreOuterLocal { depth, .. } => *depth,
            Instruction::MakeClosure { code, .. } => reach_through(code, stands_in),
            Instruction::LoadLiteral { .. }
            | Instruction::LoadSelf { .. }
            | Instruction::LoadEnclosingObject { .. }
            | Instruction::Move { .. }
            | Instruction::StoreLocal { .. }
            | Instruction::SendLexical { .. }
            | Instruction::SendPublic { .. }
            | Instruction::SendInlinable { .. }
            | Instruction::SendSuper { .. }
            | Instruction::SendMirror { .. }
            | Instruction::MakeArray { .. }
            | Instruction::MakeVector { .. }
            | Instruction::LoadVector { .. }
            | Instruction::StoreVector { .. }
            | Instruction::InitializeSlot { .. }
            | Instruction::ReturnSlotIfFilled { .. }
            | Instruction::MakeFuture { .. }
            | Instruction::ResolveFuture { .. }
            | Instruction::LoadOwnSlot { .. }
            | Instruction::InitializeSlotProvisionally { .. }
            | Instruction::Return { .. }
            | Instruction::ImplicitReturn { .. }
            | Instruction::NonLocalReturn { .. }
            | Instruction::SignalNonBoolean { .. }
            | Instruction::Jump { .. }
            | Instruction::JumpIfNotBoolean { .. }
            | Instruction::BranchIfFalse { .. }
            | Instruction::BranchIfTrue { .. }
            | Instruction::IntegerBinary { .. }
            | Instruction::AllocateInstance { .. }
            | Instruction::CompleteInstance { .. }
            | Instruction::InitializeInstance { .. }
            | Instruction::CheckAppliedClause { .. }
            | Instruction::InitializeSuperclass { .. }
            | Instruction::InitializeAppliedLevel { .. } => 0,
        })
        .max()
        .unwrap_or(0)
}

/// The registers of the executing frame that `instruction` reads. The
/// `index` of an outer-local access names a register of another frame, so
/// it is not one of them; neither are the factory arguments
/// `InitializeInstance` hands on, which are its body's named arguments and
/// which it names by no operand, nor the argument slots a send copies its
/// sources into, which its callee reads, not the send.
///
/// **The match answers every instruction, with no `_` arm**, as
/// `register_written` and `outer_reach_of` do, so that a new instruction
/// must decide what it reads. One that read a register but answered none of
/// it would be read past every check that holds a body to what its
/// callees may have left (`docs/design/compiler.md`, "What a callee
/// leaves").
pub(crate) fn registers_read(instruction: &Instruction) -> impl Iterator<Item = u16> {
    let (fixed, listed): ([Option<u16>; 2], &[u16]) = match instruction {
        Instruction::Move { source, .. }
        | Instruction::StoreLocal { source, .. }
        | Instruction::StoreOuterLocal { source, .. }
        | Instruction::InitializeSlot { source, .. }
        | Instruction::InitializeSlotProvisionally { source, .. }
        | Instruction::ResolveFuture { source, .. } => ([Some(*source), None], &[]),
        Instruction::MakeFuture { closure, .. } => ([Some(*closure), None], &[]),
        Instruction::Return { register }
        | Instruction::ImplicitReturn { register }
        | Instruction::NonLocalReturn { register }
        | Instruction::SignalNonBoolean { register }
        | Instruction::JumpIfNotBoolean { register, .. }
        | Instruction::BranchIfFalse { register, .. }
        | Instruction::BranchIfTrue { register, .. } => ([Some(*register), None], &[]),
        Instruction::SendPublic {
            receiver_register,
            argument_sources,
            ..
        }
        | Instruction::SendInlinable {
            receiver_register,
            argument_sources,
            ..
        } => ([Some(*receiver_register), None], argument_sources),
        Instruction::SendMirror {
            mirror_register,
            subject_register,
            argument_sources,
            ..
        } => (
            [Some(*mirror_register), Some(*subject_register)],
            argument_sources,
        ),
        Instruction::SendLexical {
            argument_sources, ..
        }
        | Instruction::SendSuper {
            argument_sources, ..
        }
        | Instruction::InitializeSuperclass {
            argument_sources, ..
        }
        | Instruction::InitializeAppliedLevel {
            argument_sources, ..
        } => ([None, None], argument_sources),
        Instruction::MakeArray {
            element_registers, ..
        } => ([None, None], element_registers),
        // The values a converted closure is handed are read out of this
        // frame when the closure is made.
        Instruction::MakeClosure { copied, .. } => ([None, None], copied),
        Instruction::InitializeInstance { instance, .. }
        | Instruction::CompleteInstance { instance } => ([Some(*instance), None], &[]),
        Instruction::LoadVector { vector, .. } => ([Some(*vector), None], &[]),
        Instruction::StoreVector { vector, source, .. } => ([Some(*vector), Some(*source)], &[]),
        Instruction::IntegerBinary { left, right, .. } => ([Some(*left), Some(*right)], &[]),
        Instruction::LoadLiteral { .. }
        | Instruction::LoadSelf { .. }
        | Instruction::LoadEnclosingObject { .. }
        | Instruction::LoadOuterLocal { .. }
        | Instruction::MakeVector { .. }
        | Instruction::ReturnSlotIfFilled { .. }
        | Instruction::LoadOwnSlot { .. }
        | Instruction::Jump { .. }
        | Instruction::AllocateInstance { .. }
        | Instruction::CheckAppliedClause { .. } => ([None, None], &[]),
    };
    fixed.into_iter().flatten().chain(listed.iter().copied())
}

/// The register of the executing frame `instruction` writes, if any: its
/// destination, or a `StoreLocal`'s slot. A send's argument slots are not
/// answered (`Instruction::argument_slots` names them), and neither is the
/// destination of a load of `Literal::BodyTooLarge`, which raises before it
/// writes: the body a body past the register ceiling compiles to
/// (`compiler::body_too_large`) names its last argument so when its
/// arguments leave no register above the header.
///
/// **The match answers every instruction, with no `_` arm**, so that a new
/// instruction must decide whether it writes a register.
pub(crate) fn register_written(instruction: &Instruction) -> Option<u16> {
    match instruction {
        Instruction::LoadLiteral {
            literal: Literal::BodyTooLarge(_),
            ..
        } => None,
        Instruction::LoadLiteral { destination, .. }
        | Instruction::LoadSelf { destination }
        | Instruction::LoadEnclosingObject { destination, .. }
        | Instruction::Move { destination, .. }
        | Instruction::LoadOuterLocal { destination, .. }
        | Instruction::SendLexical { destination, .. }
        | Instruction::SendPublic { destination, .. }
        | Instruction::SendInlinable { destination, .. }
        | Instruction::SendSuper { destination, .. }
        | Instruction::SendMirror { destination, .. }
        | Instruction::MakeClosure { destination, .. }
        | Instruction::MakeArray { destination, .. }
        | Instruction::MakeVector { destination, .. }
        | Instruction::LoadVector { destination, .. }
        | Instruction::IntegerBinary { destination, .. }
        | Instruction::MakeFuture { destination, .. }
        | Instruction::ResolveFuture { destination, .. }
        | Instruction::LoadOwnSlot { destination, .. }
        | Instruction::AllocateInstance { destination }
        | Instruction::InitializeInstance { destination, .. }
        | Instruction::InitializeSuperclass { destination, .. }
        | Instruction::InitializeAppliedLevel { destination, .. } => Some(*destination),
        Instruction::StoreLocal { slot, .. } => Some(*slot),
        Instruction::StoreOuterLocal { .. }
        | Instruction::StoreVector { .. }
        | Instruction::InitializeSlot { .. }
        | Instruction::InitializeSlotProvisionally { .. }
        | Instruction::ReturnSlotIfFilled { .. }
        | Instruction::CheckAppliedClause { .. }
        | Instruction::CompleteInstance { .. }
        | Instruction::Return { .. }
        | Instruction::ImplicitReturn { .. }
        | Instruction::NonLocalReturn { .. }
        | Instruction::SignalNonBoolean { .. }
        | Instruction::Jump { .. }
        | Instruction::JumpIfNotBoolean { .. }
        | Instruction::BranchIfFalse { .. }
        | Instruction::BranchIfTrue { .. } => None,
    }
}

/// Where `instruction` may go other than to the next instruction: a jump's
/// or a branch's target, the fallback of an inlined integer operation, a
/// mirror send's failure block. `None` for every other instruction.
///
/// **The match answers every instruction, with no `_` arm**, so that a new
/// jump-carrying instruction must say where it goes rather than reach the
/// VM's `program_counter` unchecked by the decoder.
pub(crate) fn jump_target(instruction: &Instruction) -> Option<u32> {
    match instruction {
        Instruction::Jump { target }
        | Instruction::JumpIfNotBoolean { target, .. }
        | Instruction::BranchIfFalse { target, .. }
        | Instruction::BranchIfTrue { target, .. }
        | Instruction::IntegerBinary { target, .. } => Some(*target),
        // Never decoded (it has no wire tag); its target is still one.
        Instruction::SendMirror { failure, .. } => Some(*failure),
        Instruction::LoadLiteral { .. }
        | Instruction::LoadSelf { .. }
        | Instruction::LoadEnclosingObject { .. }
        | Instruction::Move { .. }
        | Instruction::StoreLocal { .. }
        | Instruction::LoadOuterLocal { .. }
        | Instruction::StoreOuterLocal { .. }
        | Instruction::SendLexical { .. }
        | Instruction::SendPublic { .. }
        | Instruction::SendInlinable { .. }
        | Instruction::SendSuper { .. }
        | Instruction::MakeClosure { .. }
        | Instruction::MakeArray { .. }
        | Instruction::MakeVector { .. }
        | Instruction::LoadVector { .. }
        | Instruction::StoreVector { .. }
        | Instruction::InitializeSlot { .. }
        | Instruction::ReturnSlotIfFilled { .. }
        | Instruction::MakeFuture { .. }
        | Instruction::ResolveFuture { .. }
        | Instruction::LoadOwnSlot { .. }
        | Instruction::InitializeSlotProvisionally { .. }
        | Instruction::Return { .. }
        | Instruction::ImplicitReturn { .. }
        | Instruction::NonLocalReturn { .. }
        | Instruction::SignalNonBoolean { .. }
        | Instruction::AllocateInstance { .. }
        | Instruction::CompleteInstance { .. }
        | Instruction::InitializeInstance { .. }
        | Instruction::CheckAppliedClause { .. }
        | Instruction::InitializeSuperclass { .. }
        | Instruction::InitializeAppliedLevel { .. } => None,
    }
}

/// Whether control can pass from `instruction` to the instruction after
/// it: every instruction but a return, the signal that ends an inlined
/// loop's guard-failure path, a load of `Literal::BodyTooLarge`, which
/// always raises, and an unconditional jump. An `Error` is not resumable,
/// so nothing continues after the two that raise (`vm::run`). It is not
/// the decoder's list of the instructions a body may end with
/// (`image::decode`'s `verify_body`), on purpose: a body cannot end with a
/// load, which the run loop would step past.
pub(crate) fn falls_through(instruction: &Instruction) -> bool {
    !matches!(
        instruction,
        Instruction::Return { .. }
            | Instruction::ImplicitReturn { .. }
            | Instruction::NonLocalReturn { .. }
            | Instruction::SignalNonBoolean { .. }
            | Instruction::LoadLiteral {
                literal: Literal::BodyTooLarge(_),
                ..
            }
            | Instruction::Jump { .. }
    )
}

/// The instructions control can reach next from `instruction`, which
/// stands at `index`: the next one when it falls through, then its jump
/// target (`jump_target`). A send resumes at the next instruction however
/// its callee returns, and an instruction that forces a future runs again
/// from where it stands, so neither adds an edge.
pub(crate) fn successors(
    index: u32,
    instruction: &Instruction,
) -> impl Iterator<Item = u32> + use<> {
    let next = if falls_through(instruction) {
        index.checked_add(1)
    } else {
        None
    };
    [next, jump_target(instruction)].into_iter().flatten()
}

/// Whether a path from `code`'s entry to `program_counter` passes one of
/// the instructions at `indices` -- whether one of them may have run
/// before a frame of the body stands at `program_counter`. A path that
/// reaches `program_counter` again through a loop's back edge counts, so
/// a closure made later in a loop's body may have run in an earlier
/// iteration; the instruction at `program_counter` itself has not run
/// there. `false` for an empty `indices`. What the debugger asks before
/// it assigns a variable a `MakeClosure` copies
/// (`docs/design/debugger.md`, "Assigning a captured variable").
///
/// It reads the instructions as emitted (`CompiledCode::instruction`),
/// which a breakpoint's patch leaves as they were, and runs only at a
/// stop, so it is a worklist over the decoded body rather than a pass over
/// the eight-byte encoding the run loop fetches.
pub(crate) fn may_have_run(code: &CompiledCode, indices: &[u32], program_counter: u32) -> bool {
    let length = code.instruction_count();
    // A counter outside the body is reached by no path, and would answer
    // that nothing ran -- an assignment allowed -- without a word.
    debug_assert!(
        (program_counter as usize) < length,
        "internal: program counter {program_counter} outside a body of {length} instructions"
    );
    if indices.is_empty() {
        return false;
    }
    // Each instruction is visited at most twice: before any of `indices`
    // has run on the path, and after.
    let mut visited = vec![[false; 2]; length];
    let mut pending: Vec<(u32, bool)> = vec![(0, false)];
    while let Some((index, ran)) = pending.pop() {
        let Some(seen) = visited.get_mut(index as usize) else {
            continue;
        };
        if seen[usize::from(ran)] {
            continue;
        }
        seen[usize::from(ran)] = true;
        if ran && index == program_counter {
            return true;
        }
        let instruction = code.instruction(index as usize);
        let ran_after = ran || indices.contains(&index);
        pending.extend(successors(index, &instruction).map(|next| (next, ran_after)));
    }
    false
}

/// Whether a body itself addresses a slot of the level it was entered at: it
/// contains an instruction that reads or writes the receiver's field at the
/// activation's slot base plus an `own_index`. A block a body creates is a
/// body of its own and does not count.
///
/// **The match below answers every instruction, with no `_` arm, and so does
/// `compact::narrow_addresses_own_slots` for the eight-byte forms**, so that a
/// new instruction must decide. One that addressed a slot by `own_index` but
/// answered `false` would run in an activation that recorded neither a guard
/// nor an entered level, and its own-slot check would refuse every object
/// receiver: the instruction would always raise
/// (`docs/design/object-model.md`, "what a slot access checks").
pub(crate) fn addresses_own_slots_of(instructions: &[Instruction]) -> bool {
    instructions.iter().any(|instruction| match instruction {
        Instruction::InitializeSlot { .. }
        | Instruction::InitializeSlotProvisionally { .. }
        | Instruction::LoadOwnSlot { .. }
        | Instruction::ReturnSlotIfFilled { .. } => true,
        Instruction::LoadLiteral { .. }
        | Instruction::LoadSelf { .. }
        | Instruction::LoadEnclosingObject { .. }
        | Instruction::Move { .. }
        | Instruction::LoadOuterLocal { .. }
        | Instruction::StoreOuterLocal { .. }
        | Instruction::StoreLocal { .. }
        | Instruction::SendLexical { .. }
        | Instruction::SendPublic { .. }
        | Instruction::SendInlinable { .. }
        | Instruction::SendSuper { .. }
        | Instruction::SendMirror { .. }
        | Instruction::MakeClosure { .. }
        | Instruction::MakeArray { .. }
        | Instruction::MakeVector { .. }
        | Instruction::LoadVector { .. }
        | Instruction::StoreVector { .. }
        | Instruction::MakeFuture { .. }
        | Instruction::ResolveFuture { .. }
        | Instruction::Return { .. }
        | Instruction::ImplicitReturn { .. }
        | Instruction::NonLocalReturn { .. }
        | Instruction::SignalNonBoolean { .. }
        | Instruction::Jump { .. }
        | Instruction::JumpIfNotBoolean { .. }
        | Instruction::BranchIfFalse { .. }
        | Instruction::BranchIfTrue { .. }
        | Instruction::IntegerBinary { .. }
        | Instruction::AllocateInstance { .. }
        | Instruction::CompleteInstance { .. }
        | Instruction::InitializeInstance { .. }
        | Instruction::CheckAppliedClause { .. }
        | Instruction::InitializeSuperclass { .. }
        | Instruction::InitializeAppliedLevel { .. } => false,
    })
}

/// A human-readable listing of `code` for `ns-next-analyzer disasm`. Nested block
/// code is printed indented under its `MakeClosure`. Pure formatting.
pub fn disassemble(code: &CompiledCode, name: &str) -> String {
    disassemble_marked(code, name, None)
}

/// `disassemble`'s listing with the instruction of the root body at the
/// index `mark` -- a stopped frame's -- marked as wide as it was: `->` in
/// place of the two spaces after its four-column index (`   7->`,
/// ` 100->`), at every index; every other line as `disassemble` writes
/// it. A block's
/// instruction is never marked: a mark names the body it was taken in.
pub fn disassemble_marked(code: &CompiledCode, name: &str, mark: Option<u32>) -> String {
    let mut out = String::new();
    let mut listed = std::collections::HashSet::new();
    write_code(&mut out, code, name, 0, mark, &mut listed);
    out
}

/// The line a listing writes under a `MakeClosure` in place of a block's
/// body it lists already, under an earlier one -- a block of a
/// conditional's arm, which the conditional's frame and its fallback
/// closure both make: each body once, since the ways from the root to one
/// may be exponentially many. It is the line above the body's instructions
/// (`body_line`), saying so.
pub fn listed_already_line(
    kind: &str,
    name: &str,
    argument_count: u16,
    register_count: u16,
) -> String {
    let line = body_line(kind, name, argument_count, register_count);
    format!("{line} listed above")
}

/// How many columns deeper than its maker's lines a block's lines stand
/// in a listing, under the `MakeClosure` that makes it.
pub const BLOCK_INDENT: usize = 8;

/// The name a listing gives every block, on the line above its
/// instructions.
pub const BLOCK_NAME: &str = "block";

fn write_code(
    out: &mut String,
    code: &CompiledCode,
    name: &str,
    indent: usize,
    mark: Option<u32>,
    listed_bodies: &mut std::collections::HashSet<usize>,
) {
    use std::fmt::Write;
    let pad = " ".repeat(indent);
    let head = body_line(
        code.kind.word(),
        name,
        code.argument_count,
        code.register_count,
    );
    writeln!(out, "{pad}{head}").expect("writing to a String cannot fail");
    let listed = listed_instructions(code);
    for (instruction, (index, statement, text)) in code.instructions().iter().zip(listed) {
        let line = listed_line(index, statement, &text, mark == Some(index));
        writeln!(out, "{pad}{line}").expect("writing to a String cannot fail");
        if let Instruction::MakeClosure { code: block, .. } = instruction {
            let indent = indent + BLOCK_INDENT;
            if listed_bodies.insert(Rc::as_ptr(block).addr()) {
                write_code(out, block, BLOCK_NAME, indent, None, listed_bodies);
            } else {
                let pad = " ".repeat(indent);
                let line = listed_already_line(
                    block.kind.word(),
                    BLOCK_NAME,
                    block.argument_count,
                    block.register_count,
                );
                writeln!(out, "{pad}{line}").expect("writing to a String cannot fail");
            }
        }
    }
}

/// The line a listing writes above a body's instructions: its kind's
/// word, its name and its counts of arguments and registers. A host that
/// writes a listing from its parts writes it through this, so that one
/// layout stands wherever a body's bytecode is read.
pub fn body_line(kind: &str, name: &str, argument_count: u16, register_count: u16) -> String {
    format!("{kind} {name} (args {argument_count}, registers {register_count})")
}

/// `code`'s instructions, one line per program counter, each as
/// `disassemble` writes it -- its index, its statement, the instruction --
/// without the head and without the blocks it makes: the lines a
/// machine-code listing names an instruction by.
pub fn instruction_lines(code: &CompiledCode) -> Vec<String> {
    listed_instructions(code)
        .into_iter()
        .map(|(index, statement, text)| listed_line(index, statement, &text, false))
        .collect()
}

/// `code`'s instructions as `instruction_lines` formats them, kept apart:
/// each program counter, the statement it belongs to and the instruction's
/// text alone: the one walk that both the lines and the structured listing
/// a trace file records are made from, so that the two never differ.
pub fn listed_instructions(code: &CompiledCode) -> Vec<(u32, Option<u32>, String)> {
    code.instructions()
        .iter()
        .enumerate()
        .map(|(index, instruction)| {
            let index_word = u32::try_from(index).expect("a body has at most 2^32 instructions");
            let statement = statement_of(code, index)
                .map(|statement| u32::try_from(statement).expect("a statement index fits u32"));
            (index_word, statement, format_instruction(instruction))
        })
        .collect()
}

/// The statement whose instructions include `index`, if any.
fn statement_of(code: &CompiledCode, index: usize) -> Option<usize> {
    code.statement_program_counter
        .iter()
        .find(|(_, range)| range.contains(&index))
        .map(|(statement_index, _)| *statement_index)
}

/// The line of the instruction at `index`, of `statement` and written
/// `text`, as `listed_instructions` answers them, marked when `marked`:
/// `->` in place of the two spaces after the index. A host that writes a
/// listing from its parts writes each instruction through this.
pub fn listed_line(index: u32, statement: Option<u32>, text: &str, marked: bool) -> String {
    let statement = statement
        .map(|statement_index| format!("stmt {statement_index}"))
        .unwrap_or_else(|| "-".to_string());
    // The arrow takes the two spaces that always follow the index, so
    // that a marked line keeps every column at every index.
    let gap = if marked { "->" } else { "  " };
    let label = format!("{index:4}{gap}");
    format!("{label}{statement:>7}  {text}")
}

fn registers(registers: &[u16]) -> String {
    registers
        .iter()
        .map(|register| format!("r{register}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A send's argument slots as `disasm` prints them: each slot, and where
/// its source differs, the register the send copies into it.
fn argument_slots(argument_base: u16, argument_sources: &[u16]) -> String {
    argument_sources
        .iter()
        .enumerate()
        .map(|(offset, source)| {
            let slot = usize::from(argument_base) + offset;
            if usize::from(*source) == slot {
                format!("r{slot}")
            } else {
                format!("r{slot} <- r{source}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_instruction(instruction: &Instruction) -> String {
    match instruction {
        Instruction::LoadLiteral {
            destination,
            literal,
        } => {
            format!("LoadLiteral r{destination}, {}", format_literal(literal))
        }
        Instruction::LoadSelf { destination } => format!("LoadSelf r{destination}"),
        Instruction::LoadEnclosingObject { destination, depth } => {
            format!("LoadEnclosingObject r{destination}, depth {depth}")
        }
        Instruction::Move {
            destination,
            source,
        } => format!("Move r{destination}, r{source}"),
        Instruction::StoreLocal { source, slot } => format!("StoreLocal r{slot} <- r{source}"),
        Instruction::LoadOuterLocal {
            destination,
            depth,
            index,
        } => {
            format!("LoadOuterLocal r{destination}, depth {depth} index {index}")
        }
        Instruction::StoreOuterLocal {
            source,
            depth,
            index,
        } => {
            format!("StoreOuterLocal depth {depth} index {index} <- r{source}")
        }
        Instruction::SendLexical {
            depth,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => format!(
            "SendLexical r{destination} <- depth {depth} #{selector} ({}) {}",
            argument_slots(*argument_base, argument_sources),
            format_call_site(*call_site)
        ),
        Instruction::SendPublic {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => format!(
            "SendPublic r{destination} <- r{receiver_register} #{selector} ({}) {}",
            argument_slots(*argument_base, argument_sources),
            format_call_site(*call_site)
        ),
        Instruction::SendInlinable {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => format!(
            "SendInlinable r{destination} <- r{receiver_register} #{selector} ({}) {}",
            argument_slots(*argument_base, argument_sources),
            format_call_site(*call_site)
        ),
        Instruction::SendSuper {
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => format!(
            "SendSuper r{destination} <- #{selector} ({}) {}",
            argument_slots(*argument_base, argument_sources),
            format_call_site(*call_site)
        ),
        Instruction::SendMirror {
            primitive,
            mirror_register,
            subject_register,
            argument_base,
            argument_sources,
            destination,
            failure,
        } => {
            // The subject leads the list, as it leads the mirror selector's
            // arguments; the failure block is the target, not an operand.
            let slots = argument_slots(*argument_base, argument_sources);
            let operands = if slots.is_empty() {
                format!("r{subject_register}")
            } else {
                format!("r{subject_register}, {slots}")
            };
            format!(
                "SendMirror r{destination} <- r{mirror_register} #{} ({operands}) else -> {failure}",
                crate::builtins::primitive::mirror_entry(*primitive).selector,
            )
        }
        Instruction::MakeClosure {
            destination,
            parameters,
            copied,
            ..
        } => {
            let names = parameters
                .iter()
                .map(|parameter| format!(":{parameter}"))
                .collect::<Vec<_>>()
                .join(" ");
            // The copied list is appended only when there is one, so a
            // listing of by-reference code reads exactly as it did before
            // closure conversion existed.
            if copied.is_empty() {
                format!("MakeClosure r{destination}, [{names}] ->")
            } else {
                let copied = copied
                    .iter()
                    .map(|register| format!("r{register}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("MakeClosure r{destination}, [{names}] -> copying {copied}")
            }
        }
        Instruction::MakeArray {
            destination,
            element_registers,
        } => format!(
            "MakeArray r{destination}, ({})",
            registers(element_registers)
        ),
        Instruction::MakeVector { destination, size } => {
            format!("MakeVector r{destination}, size {size}")
        }
        Instruction::LoadVector {
            destination,
            vector,
            index,
        } => format!("LoadVector r{destination} <- r{vector}[{index}]"),
        Instruction::StoreVector {
            vector,
            index,
            source,
        } => format!("StoreVector r{vector}[{index}] <- r{source}"),
        Instruction::InitializeSlot { source, own_index } => {
            format!("InitSlot own {own_index} <- r{source}")
        }
        Instruction::ReturnSlotIfFilled { own_index } => {
            format!("ReturnSlotIfFilled own {own_index}")
        }
        Instruction::MakeFuture {
            destination,
            closure,
        } => {
            format!("MakeFuture r{destination} <- future of r{closure}")
        }
        Instruction::ResolveFuture {
            destination,
            source,
        } => {
            format!("ResolveFuture r{destination} <- r{source}")
        }
        Instruction::LoadOwnSlot {
            destination,
            own_index,
        } => {
            format!("LoadOwnSlot r{destination} <- own {own_index}")
        }
        Instruction::InitializeSlotProvisionally { source, own_index } => {
            format!("InitSlotProvisionally own {own_index} <- r{source}")
        }
        Instruction::Return { register } => format!("Return r{register}"),
        Instruction::ImplicitReturn { register } => format!("ImplicitReturn r{register}"),
        Instruction::NonLocalReturn { register } => format!("NonLocalReturn r{register}"),
        Instruction::SignalNonBoolean { register } => format!("SignalNonBoolean r{register}"),
        Instruction::Jump { target } => format!("Jump -> {target}"),
        Instruction::JumpIfNotBoolean { register, target } => {
            format!("JumpIfNotBoolean r{register} -> {target}")
        }
        Instruction::BranchIfFalse { register, target } => {
            format!("BranchIfFalse r{register} -> {target}")
        }
        Instruction::BranchIfTrue { register, target } => {
            format!("BranchIfTrue r{register} -> {target}")
        }
        Instruction::IntegerBinary {
            operation,
            destination,
            left,
            right,
            target,
        } => format!(
            "IntegerBinary {operation:?} r{destination} <- r{left}, r{right} else -> {target}"
        ),
        Instruction::AllocateInstance { destination } => {
            format!("AllocateInstance r{destination}")
        }
        Instruction::InitializeInstance {
            instance,
            destination,
            call_site,
        } => format!(
            "InitializeInstance r{destination} <- r{instance} (arguments) {}",
            format_call_site(*call_site)
        ),
        Instruction::CompleteInstance { instance } => format!("CompleteInstance r{instance}"),
        Instruction::CheckAppliedClause { steps, selector } => {
            format!("CheckAppliedClause steps {steps} #{selector}")
        }
        Instruction::InitializeSuperclass {
            steps,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => format!(
            "InitializeSuperclass r{destination} <- steps {steps} #{selector} ({}) {}",
            argument_slots(*argument_base, argument_sources),
            format_call_site(*call_site)
        ),
        Instruction::InitializeAppliedLevel {
            steps,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => format!(
            "InitializeAppliedLevel r{destination} <- steps {steps} ({}) {}",
            argument_slots(*argument_base, argument_sources),
            format_call_site(*call_site)
        ),
    }
}

/// A send's call site as `disasm` prints it: its family number, or `@-` for
/// `UNCACHED` -- the reference lowering's bodies carry no numbering at all.
fn format_call_site(call_site: CallSite) -> String {
    if call_site == CallSite::UNCACHED {
        "@-".to_string()
    } else {
        format!("@{}", call_site.number)
    }
}

fn format_literal(literal: &Literal) -> String {
    match literal {
        Literal::Nil => "nil".to_string(),
        Literal::Boolean(boolean) => boolean.to_string(),
        Literal::SmallInteger(integer) => integer.to_string(),
        Literal::Float(float) => crate::numeric::float_text::shortest(*float),
        Literal::String(string) => format!("'{string}'"),
        Literal::Symbol(symbol) => format!("#{symbol}"),
        Literal::LargeInteger(integer) => format!("large-int {}", integer.to_bounded_text()),
        Literal::UnresolvedIdentifier(name) => format!("unresolved-ident '{name}'"),
        Literal::BodyTooLarge(BodyLimit::Registers) => "body-too-large".to_string(),
        Literal::BodyTooLarge(BodyLimit::Arguments) => "body-too-large arguments".to_string(),
        Literal::BodyTooLarge(BodyLimit::Instructions) => "body-too-large instructions".to_string(),
        Literal::Unbuilt(Unbuilt::AsynchronousSend(selector)) => {
            format!("unbuilt asynchronous-send '{selector}'")
        }
        Literal::Unbuilt(Unbuilt::PatternLiteral) => "unbuilt pattern-literal".to_string(),
    }
}

#[cfg(test)]
mod tests {
    // The bodies here are encoded, compared and listed and never run, so
    // their registers are numbers alone, the header's among them.
    use super::*;

    #[test]
    fn compiled_code_construction_smoke_test() {
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![
                Instruction::LoadLiteral {
                    destination: 1,
                    literal: Literal::SmallInteger(42),
                },
                Instruction::Return { register: 1 },
            ],
            1,
            2,
            0,
            vec![(0, 0..2)],
            Span::new(0, 10),
        );
        assert_eq!(code.instruction_count(), 2);
        assert_eq!(code.register_count - code.argument_count, 1);
        assert_eq!(code, code.clone());
    }

    /// `may_have_run` follows every edge from the entry, a loop's back
    /// edge included, and never counts the instruction it stands at, nor
    /// one no path reaches.
    #[test]
    fn may_have_run_walks_the_control_flow_from_the_entry() {
        let load = |value| Instruction::LoadLiteral {
            destination: 0,
            literal: Literal::SmallInteger(value),
        };
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![
                load(1),
                // The loop's head.
                Instruction::BranchIfFalse {
                    register: 0,
                    target: 4,
                },
                load(2),
                Instruction::Jump { target: 1 },
                Instruction::Return { register: 0 },
                // Reached by no path.
                load(3),
                Instruction::Return { register: 0 },
            ],
            0,
            1,
            0,
            vec![],
            Span::new(0, 0),
        );
        assert!(!may_have_run(&code, &[2], 0));
        assert!(may_have_run(&code, &[2], 1), "through the back edge");
        assert!(may_have_run(&code, &[2], 2), "in an earlier iteration");
        assert!(may_have_run(&code, &[2], 4));
        assert!(!may_have_run(&code, &[0], 0), "not yet run where it stands");
        assert!(!may_have_run(&code, &[5], 6), "never reached");
        assert!(!may_have_run(&code, &[], 4));
    }

    /// A counter past the body would answer that nothing ran there.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "outside a body")]
    fn may_have_run_refuses_a_counter_outside_the_body() {
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![Instruction::Return { register: 0 }],
            1,
            1,
            0,
            vec![],
            Span::new(0, 0),
        );
        may_have_run(&code, &[0], 1);
    }

    /// A body's reach is the deepest frame anything in it addresses: its own
    /// outer-local depths, and one level less for each block it creates,
    /// since the frame a nested block reaches through is the one this body
    /// creates. Non-zero is what makes `MakeClosure` mark its activation.
    // spec: vm.activation.outer-reach
    #[test]
    fn outer_reach_counts_a_nested_blocks_reach_one_level_less() {
        let make = |outer_reach, instructions| {
            let code = CompiledCode::new(
                CodeKind::Block,
                instructions,
                0,
                1,
                0,
                vec![],
                Span::new(0, 0),
            );
            assert_eq!(code.outer_reach, outer_reach);
            Rc::new(code)
        };
        let inner = make(
            2,
            vec![
                Instruction::LoadOuterLocal {
                    destination: 0,
                    depth: 2,
                    index: 0,
                },
                Instruction::ImplicitReturn { register: 0 },
            ],
        );
        let creating = vec![
            Instruction::MakeClosure {
                destination: 0,
                parameters: Rc::new(vec![]),
                code: inner,
                copied: Vec::new(),
            },
            Instruction::ImplicitReturn { register: 0 },
        ];
        assert_eq!(outer_reach_of(&creating, false), 1);

        let converted = make(0, vec![Instruction::ImplicitReturn { register: 0 }]);
        assert_eq!(
            outer_reach_of(
                &[
                    Instruction::MakeClosure {
                        destination: 0,
                        parameters: Rc::new(vec![]),
                        code: converted,
                        copied: Vec::new(),
                    },
                    Instruction::ImplicitReturn { register: 0 },
                ],
                false
            ),
            0,
            "a block that reaches nothing outer leaves its creator unmarked"
        );

        assert_eq!(
            outer_reach_of(
                &[
                    Instruction::StoreOuterLocal {
                        source: 0,
                        depth: 1,
                        index: 0,
                    },
                    Instruction::ImplicitReturn { register: 0 },
                ],
                false
            ),
            1
        );
    }

    /// A fallback closure's body hands a block's reach on undiminished: no
    /// step outward counts its own frame.
    // spec: vm.activation.outer-reach
    #[test]
    fn a_fallback_body_passes_a_blocks_reach_on() {
        let reading = |depth| {
            CompiledCode::new(
                CodeKind::Block,
                vec![
                    Instruction::LoadOuterLocal {
                        destination: 14,
                        depth,
                        index: 0,
                    },
                    Instruction::ImplicitReturn { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                Span::new(0, 0),
            )
        };
        let making = |code| {
            CompiledCode::new(
                CodeKind::Block,
                vec![
                    Instruction::MakeClosure {
                        destination: 14,
                        parameters: Rc::new(Vec::new()),
                        code: Rc::new(code),
                        copied: Vec::new(),
                    },
                    Instruction::ImplicitReturn { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                Span::new(0, 0),
            )
        };
        let nested = making(reading(1).standing_in());
        assert_eq!(nested.outer_reach, 0);
        assert_eq!(nested.standing_in().outer_reach, 1);
    }

    fn code_of(instructions: Vec<Instruction>) -> CompiledCode {
        CompiledCode::new(
            CodeKind::Method,
            instructions,
            0,
            2,
            0,
            vec![],
            Span::new(0, 0),
        )
    }

    // spec: bytecode.instruction.initialize-slot
    #[test]
    fn a_body_with_an_own_slot_instruction_addresses_its_own_slots() {
        let instructions = [
            Instruction::InitializeSlot {
                source: 0,
                own_index: 0,
            },
            Instruction::InitializeSlotProvisionally {
                source: 0,
                own_index: 0,
            },
            Instruction::LoadOwnSlot {
                destination: 0,
                own_index: 0,
            },
            Instruction::ReturnSlotIfFilled { own_index: 0 },
        ];
        for instruction in instructions {
            let body = vec![
                Instruction::LoadSelf { destination: 0 },
                instruction.clone(),
                Instruction::Return { register: 0 },
            ];
            assert!(addresses_own_slots_of(&body), "{instruction:?}");
            assert!(code_of(body).addresses_own_slots, "{instruction:?}");
        }
    }

    #[test]
    fn a_body_without_one_does_not() {
        let body = vec![
            Instruction::LoadSelf { destination: 0 },
            Instruction::Return { register: 0 },
        ];
        assert!(!addresses_own_slots_of(&body));
        assert!(!code_of(body).addresses_own_slots);
        // A block it creates is another body, with its own flag.
        let block = Rc::new(code_of(vec![Instruction::ReturnSlotIfFilled {
            own_index: 0,
        }]));
        assert!(block.addresses_own_slots);
        let creating = code_of(vec![
            Instruction::MakeClosure {
                destination: 0,
                parameters: Rc::new(vec![]),
                code: block,
                copied: Vec::new(),
            },
            Instruction::Return { register: 0 },
        ]);
        assert!(!creating.addresses_own_slots);
    }

    /// A mirror send lists its mirror selector with the subject leading its
    /// operands, and names where its inlined failure block stands; it has
    /// no call site to print, and reaches no other frame.
    #[test]
    fn a_mirror_send_disassembles_with_its_selector_operands_and_failure_target() {
        let primitive =
            crate::builtins::primitive::mirror_primitive_named("string:concatenate:ifFail:")
                .expect("the mirror has string:concatenate:ifFail:");
        let instruction = Instruction::SendMirror {
            primitive,
            mirror_register: 1,
            subject_register: 2,
            argument_base: 4,
            argument_sources: vec![0],
            destination: 3,
            failure: 4,
        };
        assert_eq!(
            format_instruction(&instruction),
            "SendMirror r3 <- r1 #string:concatenate:ifFail: (r2, r4 <- r0) else -> 4"
        );
        assert_eq!(instruction.call_site(), None);
        assert_eq!(outer_reach_of(&[instruction], false), 0);
    }

    /// The instructions of a compiled `new` disassemble as their names and
    /// operands, the initializers' feedback slots among them, and carry no
    /// send's call site.
    #[test]
    fn the_instantiation_instructions_disassemble_with_their_operands() {
        let cases = [
            (
                Instruction::AllocateInstance { destination: 2 },
                "AllocateInstance r2",
            ),
            (
                Instruction::InitializeInstance {
                    instance: 2,
                    destination: 3,
                    call_site: CallSite { number: 0 },
                },
                "InitializeInstance r3 <- r2 (arguments) @0",
            ),
            (
                Instruction::CompleteInstance { instance: 2 },
                "CompleteInstance r2",
            ),
            (
                Instruction::CheckAppliedClause {
                    steps: 1,
                    selector: Symbol::intern("x:"),
                },
                "CheckAppliedClause steps 1 #x:",
            ),
            (
                Instruction::InitializeSuperclass {
                    steps: 2,
                    selector: Symbol::intern("with:"),
                    argument_base: 4,
                    argument_sources: vec![4],
                    destination: 5,
                    call_site: CallSite { number: 0 },
                },
                "InitializeSuperclass r5 <- steps 2 #with: (r4) @0",
            ),
            (
                Instruction::InitializeAppliedLevel {
                    steps: 3,
                    argument_base: 6,
                    argument_sources: vec![],
                    destination: 6,
                    call_site: CallSite { number: 0 },
                },
                "InitializeAppliedLevel r6 <- steps 3 () @0",
            ),
        ];
        for (instruction, text) in cases {
            assert_eq!(format_instruction(&instruction), text);
            // A feedback slot, not a send's call site.
            assert_eq!(instruction.call_site(), None);
            let initializes = text.starts_with("Initialize");
            assert_eq!(
                instruction.feedback_site(),
                initializes.then_some(CallSite { number: 0 })
            );
        }
    }

    #[test]
    fn call_site_number_is_copy_and_comparable() {
        let original = CallSite { number: 3 };
        let copy = original;
        assert_eq!(original, copy);
    }

    #[test]
    fn send_instruction_variants_carry_a_call_site() {
        let send = Instruction::SendPublic {
            selector: Symbol::intern("foo:"),
            receiver_register: 0,
            argument_base: 1,
            argument_sources: vec![1],
            destination: 2,
            call_site: CallSite { number: 0 },
        };
        assert!(matches!(
            send,
            Instruction::SendPublic {
                call_site: CallSite { number: 0 },
                ..
            }
        ));
    }

    #[test]
    fn make_closure_carries_compiled_block_code() {
        let block = Rc::new(CompiledCode::new(
            CodeKind::Block,
            vec![Instruction::ImplicitReturn { register: 0 }],
            1,
            1,
            0,
            vec![(0, 0..1)],
            Span::new(0, 5),
        ));
        let make = Instruction::MakeClosure {
            destination: 0,
            parameters: Rc::new(vec![Symbol::intern("x")]),
            code: block,
            copied: Vec::new(),
        };
        let Instruction::MakeClosure { code, .. } = &make else {
            panic!()
        };
        assert_eq!(code.kind, CodeKind::Block);
    }

    #[test]
    fn disassemble_lists_instructions_with_statement_labels_and_nested_blocks() {
        let block = Rc::new(CompiledCode::new(
            CodeKind::Block,
            vec![
                Instruction::LoadOuterLocal {
                    destination: 0,
                    depth: 1,
                    index: 0,
                },
                Instruction::NonLocalReturn { register: 0 },
            ],
            0,
            1,
            0,
            vec![(0, 0..2)],
            Span::new(0, 5),
        ));
        assert_eq!(block.outer_reach, 1);
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![
                Instruction::MakeClosure {
                    destination: 1,
                    parameters: Rc::new(vec![]),
                    code: block,
                    copied: Vec::new(),
                },
                Instruction::SendPublic {
                    selector: Symbol::intern("value"),
                    receiver_register: 1,
                    argument_base: 2,
                    argument_sources: vec![],
                    destination: 2,
                    call_site: CallSite { number: 1 },
                },
                Instruction::LoadSelf { destination: 3 },
                Instruction::ImplicitReturn { register: 3 },
            ],
            1,
            4,
            0,
            vec![(0, 0..2)],
            Span::new(0, 10),
        );
        assert_eq!(code.family_size, 2);
        assert_eq!(code.outer_reach, 0);
        let text = disassemble(&code, "foo:");
        let expected = "\
method foo: (args 1, registers 4)
   0   stmt 0  MakeClosure r1, [] ->
        block block (args 0, registers 1)
           0   stmt 0  LoadOuterLocal r0, depth 1 index 0
           1   stmt 0  NonLocalReturn r0
   1   stmt 0  SendPublic r2 <- r1 #value () @1
   2        -  LoadSelf r3
   3        -  ImplicitReturn r3
";
        assert_eq!(text, expected);
        let marked = disassemble_marked(&code, "foo:", Some(3));
        let expected_marked = "\
method foo: (args 1, registers 4)
   0   stmt 0  MakeClosure r1, [] ->
        block block (args 0, registers 1)
           0   stmt 0  LoadOuterLocal r0, depth 1 index 0
           1   stmt 0  NonLocalReturn r0
   1   stmt 0  SendPublic r2 <- r1 #value () @1
   2        -  LoadSelf r3
   3->      -  ImplicitReturn r3
";
        assert_eq!(marked, expected_marked);
    }

    /// The mark names an instruction of the root body: a block's
    /// instruction at the same index keeps its two spaces.
    #[test]
    fn a_mark_names_an_instruction_of_the_root_body() {
        let block = Rc::new(CompiledCode::new(
            CodeKind::Block,
            vec![
                Instruction::LoadSelf { destination: 0 },
                Instruction::ImplicitReturn { register: 0 },
            ],
            0,
            1,
            0,
            vec![(0, 0..2)],
            Span::new(0, 5),
        ));
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![
                Instruction::LoadSelf { destination: 0 },
                Instruction::MakeClosure {
                    destination: 1,
                    parameters: Rc::new(vec![]),
                    code: block,
                    copied: Vec::new(),
                },
                Instruction::ImplicitReturn { register: 1 },
            ],
            0,
            2,
            0,
            vec![(0, 0..3)],
            Span::new(0, 10),
        );
        let plain = disassemble(&code, "bar");
        let marked = disassemble_marked(&code, "bar", Some(1));
        let plain_lines: Vec<&str> = plain.lines().collect();
        let marked_lines: Vec<&str> = marked.lines().collect();
        assert_eq!(plain_lines.len(), marked_lines.len());
        for (index, (plain_line, marked_line)) in plain_lines.iter().zip(&marked_lines).enumerate()
        {
            if index == 2 {
                assert_eq!(*marked_line, "   1-> stmt 0  MakeClosure r1, [] ->");
                assert_eq!(plain_line.get(..4), marked_line.get(..4));
                assert_eq!(plain_line.get(6..), marked_line.get(6..));
            } else {
                assert_eq!(plain_line, marked_line, "line {index}");
            }
        }
        assert_eq!(disassemble_marked(&code, "bar", None), plain);
    }

    /// A marked line is as wide as the line it replaces at every index:
    /// the arrow takes the two spaces after the four-column index.
    #[test]
    fn a_marked_line_keeps_its_columns_at_every_index() {
        let mut instructions = vec![Instruction::LoadSelf { destination: 0 }; 1000];
        instructions.push(Instruction::ImplicitReturn { register: 0 });
        let code = CompiledCode::new(
            CodeKind::Method,
            instructions,
            0,
            1,
            0,
            vec![(0, 0..1001)],
            Span::new(0, 10),
        );
        let plain = disassemble(&code, "wide");
        let plain_lines: Vec<&str> = plain.lines().collect();
        for (mark, expected) in [
            (7, "   7-> stmt 0  LoadSelf r0"),
            (99, "  99-> stmt 0  LoadSelf r0"),
            (100, " 100-> stmt 0  LoadSelf r0"),
            (1000, "1000-> stmt 0  ImplicitReturn r0"),
        ] {
            let marked = disassemble_marked(&code, "wide", Some(mark));
            let marked_lines: Vec<&str> = marked.lines().collect();
            let line = mark as usize + 1;
            assert_eq!(marked_lines[line], expected);
            assert_eq!(
                marked_lines[line].len(),
                plain_lines[line].len(),
                "the line at {mark} keeps its width"
            );
            assert_eq!(
                marked_lines
                    .iter()
                    .filter(|candidate| candidate.get(4..6) == Some("->"))
                    .count(),
                1,
                "only the line at {mark} is marked"
            );
        }
    }

    /// A `MakeClosure` with copied registers names them; one without reads
    /// exactly as it did before closure conversion, which is what keeps
    /// every recorded disassembly of by-reference code where it is.
    #[test]
    fn disassembly_names_a_closures_copied_registers_only_when_it_has_some() {
        let block = Rc::new(CompiledCode::new(
            CodeKind::Block,
            vec![Instruction::ImplicitReturn { register: 0 }],
            0,
            3,
            2,
            vec![(0, 0..1)],
            Span::new(0, 5),
        ));
        let copying = format_instruction(&Instruction::MakeClosure {
            destination: 1,
            parameters: Rc::new(vec![Symbol::intern("x")]),
            code: block.clone(),
            copied: vec![0, 3],
        });
        assert_eq!(copying, "MakeClosure r1, [:x] -> copying r0 r3");
        let plain = format_instruction(&Instruction::MakeClosure {
            destination: 1,
            parameters: Rc::new(vec![Symbol::intern("x")]),
            code: block,
            copied: Vec::new(),
        });
        assert_eq!(plain, "MakeClosure r1, [:x] ->");
    }

    #[test]
    fn format_literal_covers_every_variant() {
        let literals = [
            Literal::Nil,
            Literal::Boolean(true),
            Literal::SmallInteger(-3),
            Literal::Float(2.5),
            Literal::String("s".to_string()),
            Literal::Symbol(Symbol::intern("sym")),
            Literal::LargeInteger(
                crate::ArbitraryInteger::parse("99999999999999999999", 10).unwrap(),
            ),
        ];
        let rendered: Vec<String> = literals.iter().map(format_literal).collect();
        assert_eq!(
            rendered,
            vec![
                "nil",
                "true",
                "-3",
                "2.5",
                "'s'",
                "#sym",
                "large-int 99999999999999999999"
            ]
        );
    }

    /// `disasm` shows a literal a binary names, and a binary is untrusted:
    /// a literal of 100,000 digits would take the quadratic decimal
    /// conversion hours, so it is rendered elided instead.
    #[test]
    fn a_huge_large_integer_literal_renders_elided() {
        let digits = (1..=100_000).collect();
        let literal = Literal::LargeInteger(crate::ArbitraryInteger::from_parts(false, digits));
        assert_eq!(
            format_literal(&literal),
            "large-int <100000 words> 0x186a0000000000001869f...00000000000000020000000000000001"
        );
    }

    /// A body from `instructions`, emitted into `builder`.
    fn built(builder: CodeBuilder, instructions: &[Instruction]) -> CompiledCode {
        let mut builder = builder;
        for instruction in instructions {
            builder.emit(instruction.clone());
        }
        CompiledCode::from_builder(
            CodeKind::Method,
            builder,
            1,
            300,
            0,
            300,
            vec![(0, 0..instructions.len())],
            Span::new(0, 10),
        )
    }

    fn load_float(value: f64) -> Instruction {
        Instruction::LoadLiteral {
            destination: 1,
            literal: Literal::Float(value),
        }
    }

    /// Equality is about what a body means, so the encoding a builder chose
    /// does not enter it -- a NaN literal, sends, a block and a register
    /// past a byte included.
    #[test]
    fn a_body_built_narrow_equals_the_same_body_built_wide() {
        let block = Rc::new(CompiledCode::new(
            CodeKind::Block,
            vec![Instruction::ImplicitReturn { register: 0 }],
            0,
            1,
            0,
            vec![(0, 0..1)],
            Span::new(0, 1),
        ));
        let instructions = [
            load_float(f64::from_bits(0x7ff8_0000_0000_0001)),
            load_float(1.5),
            Instruction::SendPublic {
                selector: Symbol::intern("at:put:"),
                receiver_register: 1,
                argument_base: 2,
                argument_sources: vec![2, 3],
                destination: 4,
                call_site: CallSite { number: 0 },
            },
            Instruction::MakeClosure {
                destination: 5,
                parameters: Rc::new(vec![]),
                code: block,
                copied: vec![],
            },
            Instruction::Move {
                destination: 299,
                source: 1,
            },
            Instruction::Return { register: 1 },
        ];
        let narrow = built(CodeBuilder::never_widened_by_stress(), &instructions);
        let wide = built(CodeBuilder::always_wide(), &instructions);
        assert!(!narrow.is_wide(0) && wide.is_wide(0));
        assert_eq!(narrow, wide);
        assert_eq!(wide, narrow);
    }

    /// A `Float` literal compares by its bits: the same NaN is the same
    /// body, a NaN of another payload or a zero of the other sign is not.
    #[test]
    fn a_float_literal_compares_by_its_bits() {
        let body = |value: f64| {
            built(
                CodeBuilder::never_widened_by_stress(),
                &[load_float(value), Instruction::Return { register: 1 }],
            )
        };
        let payload = f64::from_bits(0x7ff8_0000_0000_0001);
        assert_eq!(body(payload), body(payload));
        assert_ne!(body(payload), body(f64::NAN));
        assert_ne!(body(0.0), body(-0.0));
        assert_ne!(body(1.5), body(2.5));
    }

    /// The first method of a module whose only one sends `print:` to its
    /// argument, compiled under the optimized lowering, and the index of
    /// that send.
    fn method_with_a_send() -> (CompiledCode, usize) {
        let source = indoc::indoc! {"
            class Patched = (
            ) (
              run: other = (
                other print: 3.
                ^other
              )
            )
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = match crate::resolve(
            module,
            Rc::from(source),
            crate::SourceOrigin::File(std::path::PathBuf::from("patched.ns")),
        ) {
            Ok(resolved) => resolved,
            Err(_) => panic!("does not resolve"),
        };
        let method = resolved
            .module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("a method");
        let code = crate::compiler::compile_method(
            method,
            &resolved.bindings,
            crate::compiler::Lowering::Optimized,
            None,
        );
        let send = (0..code.instruction_count())
            .find(|index| code.cached_send(*index).is_some())
            .expect("the method's send");
        (code, send)
    }

    /// Only the run loop's fetch sees a breakpoint: the decoded view and
    /// the readers that match a slot without decoding it answer the
    /// original.
    // spec: bytecode.compact.breakpoint
    #[test]
    fn a_patched_slot_is_a_breakpoint_only_to_the_fetch() {
        let (code, send) = method_with_a_send();
        let slot = code.slot(send);
        let instruction = code.instruction(send);
        let instructions = code.instructions();
        let cached_send = code.cached_send(send);
        assert!(!code.is_patched(send) && !code.has_patches());

        code.patch(send);

        assert_eq!(code.slot(send), CompactInstruction::Breakpoint);
        assert_eq!(code.original(send), slot);
        assert!(code.instruction(send).is_identical_to(&instruction));
        let after = code.instructions();
        assert_eq!(after.len(), instructions.len());
        assert!(
            after
                .iter()
                .zip(&instructions)
                .all(|(after, before)| after.is_identical_to(before))
        );
        assert_eq!(code.cached_send(send), cached_send);
        assert!(code.is_send(send));
        assert!(code.is_patched(send) && code.has_patches());
        assert!(!code.is_patched(send + 1));
        assert_eq!(code.original(send + 1), code.slot(send + 1));
    }

    #[test]
    fn restoring_a_slot_gives_back_its_instruction() {
        let (code, send) = method_with_a_send();
        let slot = code.slot(send);

        code.patch(send);
        code.patch(send);
        assert_eq!(
            code.original(send),
            slot,
            "a second patch of the same index keeps the first original"
        );

        code.restore(send);
        assert_eq!(code.slot(send), slot);
        assert!(!code.is_patched(send) && !code.has_patches());

        code.restore(send);
        assert_eq!(
            code.slot(send),
            slot,
            "restoring an unpatched slot is a no-op"
        );
    }

    /// Every slot patched, in an order other than the slots', answers its
    /// own original, and every one restored in yet another gives the body
    /// back: the originals stay sorted by slot through both.
    // spec: bytecode.compact.breakpoint
    #[test]
    fn every_slot_patched_in_any_order_keeps_its_original() {
        let (code, _) = method_with_a_send();
        let count = code.instruction_count();
        let slots: Vec<CompactInstruction> = Vec::from_fn(count, |index| code.slot(index));
        let interleaved = |index: usize| (index * 7 + 3) % count;
        let order: Vec<usize> = if count % 7 == 0 {
            (0..count).rev().collect()
        } else {
            (0..count).map(interleaved).collect()
        };
        for &index in &order {
            code.patch(index);
        }
        for (index, slot) in slots.iter().enumerate() {
            assert!(code.is_patched(index));
            assert_eq!(code.original(index), *slot);
        }
        let odd = order.iter().skip(1).step_by(2);
        for &index in odd.chain(order.iter().step_by(2).rev()) {
            code.restore(index);
        }
        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(code.slot(index), *slot);
        }
        assert!(!code.has_patches());
    }

    #[test]
    fn a_patched_body_compiles_alike_its_unpatched_twin() {
        let (code, send) = method_with_a_send();
        let (again, _) = method_with_a_send();
        code.patch(send);
        assert!(compiles_alike(&code, &again));
        assert!(compiles_alike(&again, &code));
        assert_eq!(code, again);
    }

    #[test]
    fn patching_keeps_the_body_s_identity() {
        let (code, send) = method_with_a_send();
        let identity = code.body().identity();
        code.patch(send);
        assert_eq!(code.body().identity(), identity);
        code.restore(send);
        assert_eq!(code.body().identity(), identity);
    }

    /// A copy of a body is another body, which no breakpoint was set in.
    #[test]
    fn a_copy_of_a_patched_body_is_unpatched() {
        let (code, send) = method_with_a_send();
        let slot = code.slot(send);
        code.patch(send);
        let copy = code.clone();
        assert_eq!(copy.slot(send), slot);
        assert!(!copy.has_patches());
        assert!(code.is_patched(send));
    }

    /// Overlapping sets patched and restored at once, each slot named
    /// more than once and some already patched, leave the body exactly
    /// as patching and restoring them one by one does, and as the sets
    /// say: a slot patched while some set holds it, every slot's
    /// original the instruction it held before any patch.
    // spec: bytecode.compact.breakpoint
    #[test]
    fn slots_patched_and_restored_at_once_are_as_one_by_one() {
        let (batched, _) = method_with_a_send();
        let (single, _) = method_with_a_send();
        let count = batched.instruction_count();
        assert!(count >= 3, "the body has slots enough");
        let last = count - 1;
        let first_set = [last, 0, 1, 0];
        let second_set = [1, 2, last, 2, 0];
        let first_restored = [2, 0, 2, last];
        let second_restored = [last, 1, 0, 1];
        let emitted: Vec<CompactInstruction> = Vec::from_fn(count, |index| batched.slot(index));
        let mut patched = std::collections::BTreeSet::new();
        let alike = |patched: &std::collections::BTreeSet<usize>, step: &str| {
            for (index, original) in emitted.iter().enumerate() {
                let expected = if patched.contains(&index) {
                    CompactInstruction::Breakpoint
                } else {
                    *original
                };
                assert_eq!(batched.slot(index), expected, "{step}: slot {index}");
                assert_eq!(
                    batched.original(index),
                    *original,
                    "{step}: original {index}"
                );
                assert_eq!(
                    batched.slot(index),
                    single.slot(index),
                    "{step}: slot {index}"
                );
                assert_eq!(
                    batched.original(index),
                    single.original(index),
                    "{step}: original {index}"
                );
            }
            assert_eq!(batched.has_patches(), !patched.is_empty(), "{step}");
            assert_eq!(batched.has_patches(), single.has_patches(), "{step}");
        };
        batched.patch_all(&first_set);
        first_set.iter().for_each(|index| single.patch(*index));
        patched.extend(first_set);
        alike(&patched, "the first set patched");
        batched.patch_all(&second_set);
        second_set.iter().for_each(|index| single.patch(*index));
        patched.extend(second_set);
        alike(&patched, "the second set patched");
        batched.restore_all(&first_restored);
        first_restored
            .iter()
            .for_each(|index| single.restore(*index));
        first_restored.iter().for_each(|index| {
            patched.remove(index);
        });
        alike(&patched, "the first set restored");
        batched.restore_all(&second_restored);
        second_restored
            .iter()
            .for_each(|index| single.restore(*index));
        second_restored.iter().for_each(|index| {
            patched.remove(index);
        });
        alike(&patched, "the second set restored");
        assert!(!batched.has_patches());
    }
}
