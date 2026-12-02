//! The effect class of every leaf: what running it may do to the program's
//! state and to the world outside the VM, decided from the leaf's code
//! (`r[vm.mirror.effect-classified]`; `docs/design/core-library.md`, "The
//! VM mirror is the whole Rust boundary"). A checked evaluation, which
//! must change nothing, asks it of a row before it runs one
//! (`interpreter::checked`), and an optimizer may ask it before it folds,
//! commons or moves a send of one; `tests/mirror_effects.rs` pins it for
//! every row of `MIRROR`.
//!
//! A class covers what the leaf itself does to the program's state and
//! to the world outside, on any of its paths. It does not cover what its
//! caller does after a decline or an error: a failure path that looks for
//! a future among the operands may force one and run its computation
//! (`interpreter::future::after_a_failed_leaf`), which is the sends of
//! that computation's own, each classified where it runs.

use crate::builtins::primitive::{
    ActivationPrimitive, AnyIntegerPrimitive, BehaviorPrimitive, BlockPrimitive, BytePrimitive,
    CollectionPrimitive, FloatPrimitive, FractionPrimitive, FuturePrimitive, IntegerPrimitive,
    LargeIntegerPrimitive, MessagePrimitive, ModulePrimitive, NumberPrimitive, ObjectPrimitive,
    PlatformPrimitive, Primitive, ReflectionPrimitive, StringPrimitive, SymbolPrimitive,
    ValuePrimitive, WeakPrimitive, mirror_entry,
};

/// What a leaf may do, from the least to the most a caller must assume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// A function of its arguments' values: it reads only immediates and
    /// objects no program can change -- numbers, Strings, Symbols, a
    /// `Fraction` -- writes nothing, and allocates nothing but an answer
    /// of that kind. Running it again on the same arguments answers an
    /// equal value.
    Pure,
    /// Reads state a program can change -- an element, a slot, a size of a
    /// mutable object, a class, a mixin -- and writes nothing; it may
    /// allocate an answer no program can change, such as a String.
    HeapRead,
    /// Allocates a mutable object or writes an existing one; `written`
    /// says which.
    HeapWrite,
    /// Creates or transfers control: activates a block or a method,
    /// unwinds, restarts or ends the run, reads the running activations,
    /// or reports to an attached debugger. A control leaf may write the
    /// activations it names -- an `on:do:` activation's handler register
    /// -- and the run's own bookkeeping -- the stack an unhandled error
    /// ends the run with, the switch that lets machine code make futures
    /// -- so a caller never takes it as writing nothing.
    Control,
    /// Changes the program, or reaches an object outside the program's
    /// lexical reach: a bulk forward, an install's steps, a shipped
    /// module's instance by name.
    Reflective,
    /// Answers a value taken from outside the VM -- the host's clock, the
    /// operating system's answer whether it grants memory -- no function
    /// of the program's state: what a replay answers from its log.
    Input,
    /// Sends a value out of the VM: what a replay compares.
    Output,
    /// Changes the VM's resources without the program asking for any state
    /// of its own: a full collection, which clears weak slots and mourns
    /// ephemerons whatever the program holds.
    Resource,
}

/// What a `HeapWrite` leaf writes besides the objects it allocates, by
/// which a caller decides whether the write can be seen outside the leaf's
/// answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// Nothing but the objects it allocates, a canonical object recorded
    /// in its table on first demand among them -- a Symbol, a reified
    /// mixin, a synthesized class side -- which every later request
    /// answers again.
    NewObjects,
    /// Its subject, the mirror send's first argument: an element, a range,
    /// a field or a future's state.
    Subject,
    /// May draw an identity hash and store it in the object's header.
    IdentityHash,
}

/// The effect and the written of one leaf, decided by one match so that
/// the two never disagree.
#[derive(Clone, Copy)]
enum Class {
    Pure,
    HeapRead,
    NewObjects,
    Subject,
    IdentityHash,
    Control,
    Reflective,
    Input,
    Output,
    Resource,
}

impl Primitive {
    /// The leaf's effect class (`Effect`).
    pub fn effect(self) -> Effect {
        match self.class() {
            Class::Pure => Effect::Pure,
            Class::HeapRead => Effect::HeapRead,
            Class::NewObjects | Class::Subject | Class::IdentityHash => Effect::HeapWrite,
            Class::Control => Effect::Control,
            Class::Reflective => Effect::Reflective,
            Class::Input => Effect::Input,
            Class::Output => Effect::Output,
            Class::Resource => Effect::Resource,
        }
    }

    /// What the leaf writes besides the objects it allocates: `Some`
    /// exactly for a `HeapWrite` leaf.
    pub fn written(self) -> Option<Written> {
        match self.class() {
            Class::NewObjects => Some(Written::NewObjects),
            Class::Subject => Some(Written::Subject),
            Class::IdentityHash => Some(Written::IdentityHash),
            Class::Pure
            | Class::HeapRead
            | Class::Control
            | Class::Reflective
            | Class::Input
            | Class::Output
            | Class::Resource => None,
        }
    }

    /// Every variant is named, as `answers_false_to_a_stranger` names
    /// them, so a new leaf does not compile until someone reads it and
    /// decides.
    fn class(self) -> Class {
        match self {
            Primitive::Object(
                ObjectPrimitive::Identical | ObjectPrimitive::Equal | ObjectPrimitive::PrintString,
            ) => Class::Pure,
            Primitive::Object(ObjectPrimitive::Class) => Class::HeapRead,
            // Drawn on the first request and kept in the header, so every
            // later request answers the same hash: idempotent per object,
            // which an optimizer may rely on to common two of them.
            Primitive::Object(ObjectPrimitive::Hash) => Class::IdentityHash,
            // A value's equality and hash walk its slots and ask the
            // dispatch for each node's `=` and `hash`, which an install
            // changes; the hash declines for a node hashed by identity
            // rather than draw one.
            Primitive::Value(
                ValuePrimitive::SameAs
                | ValuePrimitive::Hash
                | ValuePrimitive::SlotCount
                | ValuePrimitive::SlotAt
                | ValuePrimitive::HashUnfolds,
            ) => Class::HeapRead,
            Primitive::Behavior(
                BehaviorPrimitive::Name
                | BehaviorPrimitive::ThisClass
                | BehaviorPrimitive::SharesApplication
                | BehaviorPrimitive::Enclosing
                | BehaviorPrimitive::LevelEnclosing
                | BehaviorPrimitive::Superclass,
            ) => Class::HeapRead,
            Primitive::Integer(
                IntegerPrimitive::Add
                | IntegerPrimitive::Subtract
                | IntegerPrimitive::Multiply
                | IntegerPrimitive::FloorDivide
                | IntegerPrimitive::Modulo
                | IntegerPrimitive::BitAnd
                | IntegerPrimitive::BitOr
                | IntegerPrimitive::BitXor
                | IntegerPrimitive::ShiftLeft
                | IntegerPrimitive::Less
                | IntegerPrimitive::Greater
                | IntegerPrimitive::LessOrEqual
                | IntegerPrimitive::GreaterOrEqual
                | IntegerPrimitive::Equal
                | IntegerPrimitive::Negated
                | IntegerPrimitive::Absolute
                | IntegerPrimitive::AsFloat
                | IntegerPrimitive::PrintString,
            ) => Class::Pure,
            Primitive::LargeInteger(
                LargeIntegerPrimitive::Add
                | LargeIntegerPrimitive::Subtract
                | LargeIntegerPrimitive::Multiply
                | LargeIntegerPrimitive::FloorDivide
                | LargeIntegerPrimitive::Modulo
                | LargeIntegerPrimitive::BitAnd
                | LargeIntegerPrimitive::BitOr
                | LargeIntegerPrimitive::BitXor
                | LargeIntegerPrimitive::ShiftLeft
                | LargeIntegerPrimitive::Less
                | LargeIntegerPrimitive::Greater
                | LargeIntegerPrimitive::LessOrEqual
                | LargeIntegerPrimitive::GreaterOrEqual
                | LargeIntegerPrimitive::Equal
                | LargeIntegerPrimitive::Hash
                | LargeIntegerPrimitive::Negated
                | LargeIntegerPrimitive::Absolute
                | LargeIntegerPrimitive::AsFloat
                | LargeIntegerPrimitive::PrintString,
            ) => Class::Pure,
            Primitive::AnyInteger(
                AnyIntegerPrimitive::Gcd
                | AnyIntegerPrimitive::ShiftRight
                | AnyIntegerPrimitive::DigitAt
                | AnyIntegerPrimitive::DigitLength
                | AnyIntegerPrimitive::AsStringRadix
                | AnyIntegerPrimitive::Parse,
            ) => Class::Pure,
            Primitive::Float(
                FloatPrimitive::Add
                | FloatPrimitive::Subtract
                | FloatPrimitive::Multiply
                | FloatPrimitive::Divide
                | FloatPrimitive::Less
                | FloatPrimitive::Greater
                | FloatPrimitive::LessOrEqual
                | FloatPrimitive::GreaterOrEqual
                | FloatPrimitive::Equal
                | FloatPrimitive::Hash
                | FloatPrimitive::AsStringFixed
                | FloatPrimitive::AsStringExponential
                | FloatPrimitive::AsStringPrecision
                | FloatPrimitive::Parse
                | FloatPrimitive::SquareRoot
                | FloatPrimitive::Sine
                | FloatPrimitive::Cosine
                | FloatPrimitive::Tangent
                | FloatPrimitive::ArcSine
                | FloatPrimitive::ArcCosine
                | FloatPrimitive::ArcTangent
                | FloatPrimitive::ArcTangentOf
                | FloatPrimitive::Exponential
                | FloatPrimitive::NaturalLogarithm
                | FloatPrimitive::Logarithm
                | FloatPrimitive::RaisedTo
                | FloatPrimitive::Floor
                | FloatPrimitive::Ceiling
                | FloatPrimitive::Rounded
                | FloatPrimitive::Truncated
                | FloatPrimitive::Negated
                | FloatPrimitive::Absolute
                | FloatPrimitive::IsNaN
                | FloatPrimitive::IsFinite
                | FloatPrimitive::IsInfinite
                | FloatPrimitive::AsInteger
                | FloatPrimitive::PrintString,
            ) => Class::Pure,
            // A `Fraction` is a value whose parts never change, and its
            // making allocates only the value it answers.
            Primitive::Fraction(
                FractionPrimitive::Numerator
                | FractionPrimitive::Denominator
                | FractionPrimitive::Make
                | FractionPrimitive::MakeReduced,
            ) => Class::Pure,
            Primitive::Number(
                NumberPrimitive::Less
                | NumberPrimitive::Greater
                | NumberPrimitive::LessOrEqual
                | NumberPrimitive::GreaterOrEqual
                | NumberPrimitive::Equal
                | NumberPrimitive::Hash
                | NumberPrimitive::Add
                | NumberPrimitive::Subtract
                | NumberPrimitive::Multiply
                | NumberPrimitive::Divide
                | NumberPrimitive::FloorDivide
                | NumberPrimitive::Modulo
                | NumberPrimitive::Quotient
                | NumberPrimitive::Remainder
                | NumberPrimitive::AsFloat,
            ) => Class::Pure,
            // A String is a value no program changes, so reading one is a
            // function of it, and a leaf that answers a new String
            // allocates only a value as a number's arithmetic does.
            Primitive::String(
                StringPrimitive::Size
                | StringPrimitive::Concatenate
                | StringPrimitive::Equal
                | StringPrimitive::Hash
                | StringPrimitive::ElementAt
                | StringPrimitive::CopyRange
                | StringPrimitive::FromCodePoint
                | StringPrimitive::IndexOf
                | StringPrimitive::LastIndexOf
                | StringPrimitive::PrintString
                | StringPrimitive::Utf8Size,
            ) => Class::Pure,
            // Read from an `Array` or a `ByteArray`, which a program can
            // change.
            Primitive::String(StringPrimitive::FromCodePoints | StringPrimitive::FromUtf8) => {
                Class::HeapRead
            }
            // A new `ByteArray`, and a Symbol recorded in the heap's table
            // of program symbols on first demand.
            Primitive::String(StringPrimitive::AsUtf8 | StringPrimitive::AsSymbol) => {
                Class::NewObjects
            }
            Primitive::Symbol(
                SymbolPrimitive::AsString
                | SymbolPrimitive::Equal
                | SymbolPrimitive::Hash
                | SymbolPrimitive::PrintString,
            ) => Class::Pure,
            Primitive::Collection(CollectionPrimitive::Size | CollectionPrimitive::ElementAt) => {
                Class::HeapRead
            }
            Primitive::Collection(
                CollectionPrimitive::Allocate | CollectionPrimitive::CopyRange,
            ) => Class::NewObjects,
            Primitive::Collection(
                CollectionPrimitive::ElementAtPut | CollectionPrimitive::Replace,
            ) => Class::Subject,
            Primitive::Bytes(
                BytePrimitive::Size
                | BytePrimitive::ElementAt
                | BytePrimitive::IndexOf
                | BytePrimitive::LastIndexOf
                | BytePrimitive::StartsWith
                | BytePrimitive::EndsWith,
            ) => Class::HeapRead,
            Primitive::Bytes(
                BytePrimitive::Allocate | BytePrimitive::CopyRange | BytePrimitive::Concatenate,
            ) => Class::NewObjects,
            Primitive::Bytes(
                BytePrimitive::ElementAtPut
                | BytePrimitive::Replace
                | BytePrimitive::WriteCodePoint,
            ) => Class::Subject,
            // Asks the reservation and the operating system whether they
            // grant memory of the size, so the answer is taken from outside
            // the program's state; it writes nothing, and allocates
            // nothing, so an evaluation that must change nothing may still
            // ask it before it makes a `ByteArray`.
            Primitive::Bytes(BytePrimitive::Fits) => Class::Input,
            Primitive::Element(access) => {
                if access.write() {
                    Class::Subject
                } else {
                    Class::HeapRead
                }
            }
            Primitive::Block(BlockPrimitive::Value | BlockPrimitive::ValueWithArguments) => {
                Class::Control
            }
            // Answers a value read off the closure, and activates nothing.
            Primitive::Block(BlockPrimitive::ArgumentCount) => Class::HeapRead,
            // The only leaves that reach the host (`platform.rs`).
            Primitive::Platform(PlatformPrimitive::Show | PlatformPrimitive::NewLine) => {
                Class::Output
            }
            Primitive::Platform(PlatformPrimitive::MonotonicNanoseconds) => Class::Input,
            // Each reads the running activations or reifies one, unwinds,
            // restarts or ends the run, or reports to the debugger.
            // `SetHandlerActive` writes its subject's handler register,
            // `Terminate` records the stack the run ends with, and
            // `ExceptionUnhandled` answers what an attached debugger's
            // exception breakpoints decide.
            Primitive::Activation(
                ActivationPrimitive::Current
                | ActivationPrimitive::Sender
                | ActivationPrimitive::MethodName
                | ActivationPrimitive::NextHandler
                | ActivationPrimitive::HandlerClass
                | ActivationPrimitive::SetHandlerActive
                | ActivationPrimitive::ReturnValue
                | ActivationPrimitive::Restart
                | ActivationPrimitive::Terminate
                | ActivationPrimitive::ExceptionUnhandled
                | ActivationPrimitive::ExceptionCaught,
            ) => Class::Control,
            // Walks the subject's class chain and touches no activation.
            Primitive::Activation(ActivationPrimitive::InheritsMixinOf) => Class::HeapRead,
            Primitive::Message(MessagePrimitive::SendTo) => Class::Control,
            // A shipped module's instance or root class by its name, built
            // and recorded on first demand: an object no lexical scope of
            // the program reaches.
            Primitive::Module(
                ModulePrimitive::InstanceNamed
                | ModulePrimitive::ClassNamed
                | ModulePrimitive::Record,
            ) => Class::Reflective,
            // Notes once that the heap has made a future: from then on
            // machine code's `MakeFuture` makes futures itself, the
            // collectors replace resolved ones, and a failed leaf's caller
            // looks for one among the operands (`Mutator::note_futures_made`,
            // `interpreter::future`). No answer of a program changes by it.
            Primitive::Future(FuturePrimitive::Made) => Class::Control,
            Primitive::Future(
                FuturePrimitive::IsFuture | FuturePrimitive::State | FuturePrimitive::Computation,
            ) => Class::HeapRead,
            Primitive::Future(
                FuturePrimitive::TakeOver | FuturePrimitive::ResolveTo | FuturePrimitive::Abandon,
            ) => Class::Subject,
            Primitive::Weak(
                WeakPrimitive::Size
                | WeakPrimitive::ElementAt
                | WeakPrimitive::IsValue
                | WeakPrimitive::EphemeronKey
                | WeakPrimitive::EphemeronValue
                | WeakPrimitive::EphemeronFinalizer,
            ) => Class::HeapRead,
            Primitive::Weak(WeakPrimitive::Allocate) => Class::NewObjects,
            Primitive::Weak(
                WeakPrimitive::ElementAtPut
                | WeakPrimitive::EphemeronSetKey
                | WeakPrimitive::EphemeronSetValue
                | WeakPrimitive::EphemeronSetFinalizer,
            ) => Class::Subject,
            // A full collection at the next safepoint: it clears weak
            // slots and mourns ephemerons whatever the program's state.
            Primitive::Weak(WeakPrimitive::Collect) => Class::Resource,
            Primitive::Reflection(
                ReflectionPrimitive::IsMetaclass
                | ReflectionPrimitive::EnclosingObjectOf
                | ReflectionPrimitive::SlotNamed
                | ReflectionPrimitive::MixinName
                | ReflectionPrimitive::MixinIsMeta
                | ReflectionPrimitive::MethodSource
                | ReflectionPrimitive::MixinSource
                | ReflectionPrimitive::MixinIsShipped,
            ) => Class::HeapRead,
            // A new `Array`, or a reified mixin, a synthesized class side
            // or a Symbol recorded on first demand.
            Primitive::Reflection(
                ReflectionPrimitive::MixinOf
                | ReflectionPrimitive::SlotNamesOf
                | ReflectionPrimitive::MixinEnclosing
                | ReflectionPrimitive::MixinInstanceSide
                | ReflectionPrimitive::MixinClassSide
                | ReflectionPrimitive::MixinSlots
                | ReflectionPrimitive::MixinMethods
                | ReflectionPrimitive::MixinNested
                | ReflectionPrimitive::MixinAccess,
            ) => Class::NewObjects,
            // Identity, as `Object`'s, and a Symbol's text.
            Primitive::Reflection(
                ReflectionPrimitive::Identical | ReflectionPrimitive::SymbolText,
            ) => Class::Pure,
            // The bulk forward and the install's steps: the check and the
            // preparation commit nothing but compile the edited
            // declarations and keep the prepared install, the clause
            // evaluation runs a superclass clause, and the commit changes
            // the program.
            Primitive::Reflection(
                ReflectionPrimitive::ForwardIdentity
                | ReflectionPrimitive::CheckEdit
                | ReflectionPrimitive::PrepareInstall
                | ReflectionPrimitive::EvaluateClause
                | ReflectionPrimitive::CommitInstall,
            ) => Class::Reflective,
            // A mirror send the reference lowering, or a dynamic send to
            // the mirror object, decides as this variant runs the row it
            // names (`interpreter::mirror::execute_sent`), so it does what
            // that row's leaf does. A row's leaf is never a `Mirror`
            // (`MirrorEntry::primitive`), so this recurses once at most.
            Primitive::Mirror(row) => mirror_entry(row).primitive.class(),
        }
    }
}
