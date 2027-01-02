//! The enumerated primitives: every native operation of the builtin classes,
//! named rather than selected by its selector's text, so that a lookup can
//! bind one and a later JIT tier can recognize it and emit it inline
//! (`docs/design/dispatch.md`, "Primitives").

use ns_syntax::ast;

use crate::Symbol;
use crate::hash::IdentityMap;
use crate::mixin::{MethodEntry, PrimitiveMethod};

/// One native operation. Grouped by the builtin family whose module executes
/// it, so each module matches its own group exhaustively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive {
    Object(ObjectPrimitive),
    Value(ValuePrimitive),
    Behavior(BehaviorPrimitive),
    Integer(IntegerPrimitive),
    LargeInteger(LargeIntegerPrimitive),
    AnyInteger(AnyIntegerPrimitive),
    Float(FloatPrimitive),
    /// `Fraction`'s leaves: its two parts, and its making in normal form
    /// (`builtins::numbers::fraction`).
    Fraction(FractionPrimitive),
    /// `Number`'s own leaves, over every representation: the tower
    /// (`builtins::numbers::tower`).
    Number(NumberPrimitive),
    String(StringPrimitive),
    Symbol(SymbolPrimitive),
    Collection(CollectionPrimitive),
    /// `ByteArray`'s leaves (`builtins::bytes`).
    Bytes(BytePrimitive),
    /// An element of a kind read or written on a `ByteArray`: the typed
    /// arrays' and `DataView`'s accessors (`builtins::elements`).
    Element(ElementAccess),
    Block(BlockPrimitive),
    Platform(PlatformPrimitive),
    Activation(ActivationPrimitive),
    Message(MessagePrimitive),
    /// `moduleInstanceNamed:`, `shippedModuleClassNamed:` and
    /// `recordShippedModule:`: a shipped module's one instance, and its
    /// build on first demand (`builtins::module`).
    Module(ModulePrimitive),
    /// §6.3.2's pull future, made by `Future computing:` and forced by its
    /// `doesNotUnderstand:` (`builtins::future`).
    Future(FuturePrimitive),
    /// `WeakArray`'s leaves and `garbageCollect` (`builtins::weak`).
    Weak(WeakPrimitive),
    /// What the shipped mirrors module reads of classes, mixins, methods
    /// and objects (`builtins::reflection`).
    Reflection(ReflectionPrimitive),
    /// A leaf reached as a send to the VM mirror: a row of `MIRROR`.
    Mirror(MirrorPrimitive),
}

impl Primitive {
    /// Whether this leaf answers `false` for an operand of the wrong kind
    /// instead of declining: identity and the equality leaves. Each of them
    /// declines instead when that answer is `false` and an operand is a
    /// future (`interpreter::future::declines_for_a_future`, which checks
    /// in a debug build that its caller is one of these), so its caller's
    /// failure path sees through it, since a future answers here for its
    /// value (`docs/design/object-model.md`, "Where Rust sees a future").
    /// Every variant is named, so a new leaf does not compile until someone
    /// decides.
    ///
    /// Every leaf marked `false` either declines or raises on an operand of
    /// the wrong kind -- which the failure path covers -- or never needs to
    /// see through one: it has no operand but its own subject, or it stores,
    /// forwards or ignores the operand (`ElementAtPut`'s element, `Closure`'s
    /// `Value` arguments, `Message`'s `SendTo` receiver, `ReturnValue`'s
    /// value). `Terminate`, which renders its arguments as a text and would
    /// otherwise answer as though a future were a value of its own,
    /// declines for a future instead.
    pub(crate) fn answers_false_to_a_stranger(self) -> bool {
        match self {
            Primitive::Object(ObjectPrimitive::Identical | ObjectPrimitive::Equal) => true,
            Primitive::Object(
                ObjectPrimitive::Class | ObjectPrimitive::Hash | ObjectPrimitive::PrintString,
            ) => false,
            Primitive::Value(ValuePrimitive::SameAs) => true,
            Primitive::Value(
                ValuePrimitive::Hash
                | ValuePrimitive::SlotCount
                | ValuePrimitive::SlotAt
                | ValuePrimitive::HashUnfolds,
            ) => false,
            Primitive::Behavior(
                // Declines, rather than answering `false`, for an argument
                // that is no class object -- a future among them -- and for
                // a receiver that is none, so the failure path already sees
                // through a future and it needs no `declines_for_a_future`.
                BehaviorPrimitive::SharesApplication
                | BehaviorPrimitive::Name
                | BehaviorPrimitive::ThisClass
                | BehaviorPrimitive::Enclosing
                | BehaviorPrimitive::LevelEnclosing
                | BehaviorPrimitive::Superclass,
            ) => false,
            Primitive::Integer(IntegerPrimitive::Equal) => true,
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
                | IntegerPrimitive::Negated
                | IntegerPrimitive::Absolute
                | IntegerPrimitive::AsFloat
                | IntegerPrimitive::PrintString,
            ) => false,
            Primitive::AnyInteger(
                AnyIntegerPrimitive::Gcd
                | AnyIntegerPrimitive::ShiftRight
                | AnyIntegerPrimitive::DigitAt
                | AnyIntegerPrimitive::DigitLength
                | AnyIntegerPrimitive::AsStringRadix
                | AnyIntegerPrimitive::Parse,
            ) => false,
            Primitive::LargeInteger(LargeIntegerPrimitive::Equal) => true,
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
                | LargeIntegerPrimitive::Hash
                | LargeIntegerPrimitive::Negated
                | LargeIntegerPrimitive::Absolute
                | LargeIntegerPrimitive::AsFloat
                | LargeIntegerPrimitive::PrintString,
            ) => false,
            Primitive::Float(FloatPrimitive::Equal) => true,
            Primitive::Float(
                FloatPrimitive::Add
                | FloatPrimitive::Subtract
                | FloatPrimitive::Multiply
                | FloatPrimitive::Divide
                | FloatPrimitive::Less
                | FloatPrimitive::Greater
                | FloatPrimitive::LessOrEqual
                | FloatPrimitive::GreaterOrEqual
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
            ) => false,
            Primitive::Fraction(
                FractionPrimitive::Numerator
                | FractionPrimitive::Denominator
                | FractionPrimitive::Make
                | FractionPrimitive::MakeReduced,
            ) => false,
            Primitive::Number(NumberPrimitive::Equal) => true,
            Primitive::Number(
                NumberPrimitive::Less
                | NumberPrimitive::Greater
                | NumberPrimitive::LessOrEqual
                | NumberPrimitive::GreaterOrEqual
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
            ) => false,
            Primitive::String(StringPrimitive::Equal) => true,
            Primitive::String(
                StringPrimitive::Size
                | StringPrimitive::Concatenate
                | StringPrimitive::Hash
                | StringPrimitive::AsSymbol
                | StringPrimitive::ElementAt
                | StringPrimitive::CopyRange
                | StringPrimitive::FromCodePoint
                | StringPrimitive::IndexOf
                | StringPrimitive::LastIndexOf
                | StringPrimitive::FromCodePoints
                | StringPrimitive::PrintString
                | StringPrimitive::AsUtf8
                | StringPrimitive::FromUtf8
                | StringPrimitive::Utf8Size,
            ) => false,
            Primitive::Symbol(SymbolPrimitive::Equal) => true,
            Primitive::Symbol(
                SymbolPrimitive::AsString | SymbolPrimitive::Hash | SymbolPrimitive::PrintString,
            ) => false,
            Primitive::Collection(
                CollectionPrimitive::Size
                | CollectionPrimitive::ElementAt
                | CollectionPrimitive::ElementAtPut
                | CollectionPrimitive::Allocate
                | CollectionPrimitive::CopyRange
                | CollectionPrimitive::Replace,
            ) => false,
            Primitive::Bytes(
                BytePrimitive::Allocate
                | BytePrimitive::Fits
                | BytePrimitive::Size
                | BytePrimitive::ElementAt
                | BytePrimitive::ElementAtPut
                | BytePrimitive::CopyRange
                | BytePrimitive::Replace
                | BytePrimitive::Concatenate
                | BytePrimitive::IndexOf
                | BytePrimitive::LastIndexOf
                | BytePrimitive::StartsWith
                | BytePrimitive::EndsWith
                | BytePrimitive::WriteCodePoint,
            ) => false,
            // A write stores its element, and a value of the wrong kind is
            // an error rather than `false`.
            Primitive::Element(_) => false,
            Primitive::Block(
                BlockPrimitive::Value
                | BlockPrimitive::ArgumentCount
                | BlockPrimitive::ValueWithArguments,
            ) => false,
            Primitive::Platform(
                PlatformPrimitive::Show
                | PlatformPrimitive::NewLine
                | PlatformPrimitive::MonotonicNanoseconds,
            ) => false,
            Primitive::Activation(ActivationPrimitive::InheritsMixinOf) => true,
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
            ) => false,
            Primitive::Message(MessagePrimitive::SendTo) => false,
            Primitive::Module(
                ModulePrimitive::InstanceNamed
                | ModulePrimitive::ClassNamed
                | ModulePrimitive::Record,
            ) => false,
            // Each asks about, or writes, the future itself, never its
            // value: `IsFuture` answers `false` exactly when its operand
            // is no future.
            Primitive::Future(
                FuturePrimitive::Made
                | FuturePrimitive::IsFuture
                | FuturePrimitive::State
                | FuturePrimitive::Computation
                | FuturePrimitive::TakeOver
                | FuturePrimitive::ResolveTo
                | FuturePrimitive::Abandon,
            ) => false,
            Primitive::Weak(
                WeakPrimitive::Allocate
                | WeakPrimitive::Size
                | WeakPrimitive::ElementAt
                | WeakPrimitive::ElementAtPut
                | WeakPrimitive::Collect
                | WeakPrimitive::EphemeronKey
                | WeakPrimitive::EphemeronSetKey
                | WeakPrimitive::EphemeronValue
                | WeakPrimitive::EphemeronSetValue
                | WeakPrimitive::EphemeronFinalizer
                | WeakPrimitive::EphemeronSetFinalizer,
            ) => false,
            // A future is no value, but it may stand for one, which a weak
            // structure must refuse as a key (§6.3.2: a future is
            // transparent).
            Primitive::Weak(WeakPrimitive::IsValue) => true,
            // Declines, rather than answering `false`, for a subject or an
            // argument of the wrong kind -- a future among them -- as
            // `Behavior`'s leaves do. `SlotNamesOf` never declines: it
            // reads a future as the object it is, whose levels are all the
            // kernel's, and answers no slot. None needs to see through a
            // future, and none does (`interpreter::future::after_a_failed_leaf`):
            // a mirror reflects the future itself, so `Identical` answers
            // `false` for a future and another object without declining.
            Primitive::Reflection(
                ReflectionPrimitive::MixinOf
                | ReflectionPrimitive::IsMetaclass
                | ReflectionPrimitive::EnclosingObjectOf
                | ReflectionPrimitive::SlotNamesOf
                | ReflectionPrimitive::SlotNamed
                | ReflectionPrimitive::MixinName
                | ReflectionPrimitive::MixinIsMeta
                | ReflectionPrimitive::MixinEnclosing
                | ReflectionPrimitive::MixinInstanceSide
                | ReflectionPrimitive::MixinClassSide
                | ReflectionPrimitive::MixinSlots
                | ReflectionPrimitive::MixinMethods
                | ReflectionPrimitive::MixinNested
                | ReflectionPrimitive::MixinAccess
                | ReflectionPrimitive::MethodSource
                | ReflectionPrimitive::MixinSource
                | ReflectionPrimitive::MixinIsShipped
                | ReflectionPrimitive::Identical
                | ReflectionPrimitive::SymbolText
                | ReflectionPrimitive::ForwardIdentity
                | ReflectionPrimitive::CheckEdit
                | ReflectionPrimitive::PrepareInstall
                | ReflectionPrimitive::EvaluateClause
                | ReflectionPrimitive::CommitInstall,
            ) => false,
            // It reaches its own primitive's row through `execute_sent`,
            // whose failure path looks for a future among that row's
            // operands.
            Primitive::Mirror(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectPrimitive {
    Class,
    Identical,
    Equal,
    Hash,
    PrintString,
}

/// §3.1.1's value objects: the equality and hash `Value` derives from an
/// instance's state, and the two reflective leaves that read that state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValuePrimitive {
    SameAs,
    Hash,
    SlotCount,
    SlotAt,
    /// Whether the hash walk unfolds a node, which `Value>>valueHashOfSlots`
    /// asks of each node its queue reaches, so that it unfolds exactly the
    /// nodes the leaf does.
    HashUnfolds,
}

/// §3.2's `Class` and `Metaclass` forward to these; nothing else about a
/// class object is answered at the base level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BehaviorPrimitive {
    /// A class's name, its mixin's, as a `String`; declines for a metaclass.
    Name,
    /// A metaclass's class; declines for anything else.
    ThisClass,
    /// Whether two class objects apply one mixin application; declines
    /// when either is no class object. The first of the four leaves the
    /// Newspeak side of a value class object's `=` reads its state through.
    SharesApplication,
    /// A class object's enclosing object, `nil` for a module definition.
    Enclosing,
    /// A class object's own enclosing object, the one its level's code
    /// walks out from: a body-less declaration's class object's, and its
    /// metaclass's, is its
    /// level's, the named class's, where `Enclosing` answers its
    /// declaration's; the same as `Enclosing` for every other class object.
    LevelEnclosing,
    /// A class object's superclass class object, `nil` for `Top`.
    Superclass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerPrimitive {
    Add,
    Subtract,
    Multiply,
    FloorDivide,
    Modulo,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
    Negated,
    Absolute,
    AsFloat,
    PrintString,
}

/// The leaves that take an integer of either representation (`Gcd`,
/// `ShiftRight`, `DigitAt`, `DigitLength`, `AsStringRadix`), or the `Integer`
/// class itself (`Parse`). A family of its own so that `IntegerPrimitive`
/// keeps meaning "the receiver is a `SmallInteger`", which a JIT tier emits
/// inline, and `LargeInteger` inherits these methods from `Integer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnyIntegerPrimitive {
    Gcd,
    ShiftRight,
    DigitAt,
    DigitLength,
    AsStringRadix,
    Parse,
}

/// `LargeInteger`'s leaves: `Integer`'s protocol for a receiver whose
/// shape is `ObjectShape::LargeInteger`. A family of its own rather than
/// `Integer`'s leaves widened, so `IntegerPrimitive` keeps meaning "the
/// receiver is a `SmallInteger`", which is what a JIT tier emits inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LargeIntegerPrimitive {
    Add,
    Subtract,
    Multiply,
    FloorDivide,
    Modulo,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
    Hash,
    Negated,
    Absolute,
    AsFloat,
    PrintString,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FractionPrimitive {
    /// `numerator`: a `Fraction`'s numerator.
    Numerator,
    /// `denominator`: a `Fraction`'s denominator.
    Denominator,
    /// `Fraction class>>numerator:denominator:`: any two integers, the
    /// denominator not zero, made normal.
    Make,
    /// `Fraction class>>reducedNumerator:denominator:`: a pair already in
    /// normal form, checked.
    MakeReduced,
}

/// `Number`'s comparisons, `=` and `hash`, by exact value across every
/// representation, its arithmetic -- exact unless a `Float` takes part --
/// and `asFloat`; `Fraction` inherits them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberPrimitive {
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
    Hash,
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Modulo,
    Quotient,
    Remainder,
    AsFloat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatPrimitive {
    Add,
    Subtract,
    Multiply,
    Divide,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
    Hash,
    AsStringFixed,
    AsStringExponential,
    AsStringPrecision,
    Parse,
    SquareRoot,
    Sine,
    Cosine,
    Tangent,
    ArcSine,
    ArcCosine,
    ArcTangent,
    ArcTangentOf,
    Exponential,
    NaturalLogarithm,
    Logarithm,
    RaisedTo,
    Floor,
    Ceiling,
    Rounded,
    Truncated,
    Negated,
    Absolute,
    IsNaN,
    IsFinite,
    IsInfinite,
    AsInteger,
    PrintString,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringPrimitive {
    Size,
    Concatenate,
    Equal,
    Hash,
    AsSymbol,
    ElementAt,
    CopyRange,
    /// `String with: code`, on `String`'s class side: its subject is the
    /// class.
    FromCodePoint,
    /// `indexOf:startingAt:`: the code-point index of the first occurrence
    /// at or after a start, or 0.
    IndexOf,
    /// `lastIndexOf:startingAt:`: the code-point index of the last
    /// occurrence at or before a start, or 0.
    LastIndexOf,
    /// `String withAll: codePoints`, on `String`'s class side: its subject
    /// is the class.
    FromCodePoints,
    PrintString,
    /// `asUtf8`: a new ByteArray of the UTF-8 bytes.
    AsUtf8,
    /// `String fromUtf8: bytes from: start to: stop`, on `String`'s class
    /// side: its subject is the class.
    FromUtf8,
    /// `utf8Size`: the number of UTF-8 bytes.
    Utf8Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolPrimitive {
    AsString,
    Equal,
    Hash,
    PrintString,
}

/// `Array`'s primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionPrimitive {
    Size,
    ElementAt,
    ElementAtPut,
    /// `Array new: size`, on `Array`'s class side.
    Allocate,
    /// `copyFrom:to:`: a new Array of a range.
    CopyRange,
    /// `replaceFrom:to:with:startingAt:` from another Array, or the same.
    Replace,
}

/// `ByteArray`'s primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BytePrimitive {
    /// `ByteArray new: size`, on `ByteArray`'s class side.
    Allocate,
    /// Whether `ByteArray new: size` would allocate: what a shipped
    /// module that sizes a ByteArray for a message of its own asks before
    /// it allocates, so that it refuses a size too large under the
    /// selector the program sent.
    Fits,
    Size,
    ElementAt,
    ElementAtPut,
    /// `copyFrom:to:`: a new ByteArray of a range.
    CopyRange,
    /// `replaceFrom:to:with:startingAt:` from a ByteArray, the same one
    /// included, or a String's UTF-8 bytes.
    Replace,
    /// `,` with a ByteArray or a String's UTF-8 bytes.
    Concatenate,
    /// `indexOf:startingAt:` of a byte or a subsequence.
    IndexOf,
    /// `lastIndexOf:startingAt:` of a byte or a subsequence.
    LastIndexOf,
    StartsWith,
    EndsWith,
    /// `at:putCodePoint:`: one code point's UTF-8 bytes, stored from an
    /// index.
    WriteCodePoint,
}

/// `WeakArray`'s primitives, the full collection a program asks for,
/// `Ephemeron`'s fields, and the question a weak structure asks of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeakPrimitive {
    /// `WeakArray new: size`, on `WeakArray`'s class side.
    Allocate,
    Size,
    ElementAt,
    ElementAtPut,
    /// `garbageCollect`: a full collection, served at the next safepoint.
    Collect,
    /// Whether an object is a value (§3.1.1), which `Ephemeron>>key:`
    /// refuses as a key.
    IsValue,
    /// `Ephemeron>>key`: the key, its first field.
    EphemeronKey,
    /// `Ephemeron>>key:`: stores the key, whose refusal of a value is
    /// `Kernel.ns`'s.
    EphemeronSetKey,
    /// `Ephemeron>>value`: the value, its second field.
    EphemeronValue,
    /// `Ephemeron>>value:`: stores the value.
    EphemeronSetValue,
    /// `Ephemeron>>finalizer`: the finalizer, its third field.
    EphemeronFinalizer,
    /// `Ephemeron>>finalizer:`: stores the finalizer.
    EphemeronSetFinalizer,
}

/// The ten element kinds of the typed arrays and `DataView`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum ElementKind {
    Int8,
    Uint8,
    Int16,
    Uint16,
    Int32,
    Uint32,
    Int64,
    Uint64,
    Float32,
    Float64,
}

impl ElementKind {
    /// The number of bytes an element of the kind takes.
    pub const fn width(self) -> usize {
        match self {
            ElementKind::Int8 | ElementKind::Uint8 => 1,
            ElementKind::Int16 | ElementKind::Uint16 => 2,
            ElementKind::Int32 | ElementKind::Uint32 | ElementKind::Float32 => 4,
            ElementKind::Int64 | ElementKind::Uint64 | ElementKind::Float64 => 8,
        }
    }

    /// The least and the greatest Integer an element of an integer kind
    /// holds; `None` for a float kind.
    pub const fn integer_range(self) -> Option<(i128, i128)> {
        match self {
            ElementKind::Int8 => Some((i8::MIN as i128, i8::MAX as i128)),
            ElementKind::Uint8 => Some((0, u8::MAX as i128)),
            ElementKind::Int16 => Some((i16::MIN as i128, i16::MAX as i128)),
            ElementKind::Uint16 => Some((0, u16::MAX as i128)),
            ElementKind::Int32 => Some((i32::MIN as i128, i32::MAX as i128)),
            ElementKind::Uint32 => Some((0, u32::MAX as i128)),
            ElementKind::Int64 => Some((i64::MIN as i128, i64::MAX as i128)),
            ElementKind::Uint64 => Some((0, u64::MAX as i128)),
            ElementKind::Float32 | ElementKind::Float64 => None,
        }
    }

    /// The kind whose discriminant is `discriminant`; `None` past the ten.
    const fn from_discriminant(discriminant: u8) -> Option<ElementKind> {
        Some(match discriminant {
            0 => ElementKind::Int8,
            1 => ElementKind::Uint8,
            2 => ElementKind::Int16,
            3 => ElementKind::Uint16,
            4 => ElementKind::Int32,
            5 => ElementKind::Uint32,
            6 => ElementKind::Int64,
            7 => ElementKind::Uint64,
            8 => ElementKind::Float32,
            9 => ElementKind::Float64,
            _ => return None,
        })
    }
}

/// One access to a `ByteArray` at a width: bits 0-3 the kind, bit 4
/// big-endian, bit 5 a 1-based byte position (else a 1-based element
/// index), bit 6 a write. One byte, so that `Primitive` stays two
/// (`resolve.rs`): the typed arrays' and `DataView`'s 54 rows are one leaf
/// over these four choices rather than a variant each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ElementAccess(u8);

impl ElementAccess {
    const KIND: u8 = 0b1111;
    const BIG_ENDIAN: u8 = 1 << 4;
    const BYTE_POSITION: u8 = 1 << 5;
    const WRITE: u8 = 1 << 6;

    pub const fn new(
        kind: ElementKind,
        big_endian: bool,
        byte_position: bool,
        write: bool,
    ) -> ElementAccess {
        let mut bits = kind as u8;
        if big_endian {
            bits |= ElementAccess::BIG_ENDIAN;
        }
        if byte_position {
            bits |= ElementAccess::BYTE_POSITION;
        }
        if write {
            bits |= ElementAccess::WRITE;
        }
        ElementAccess(bits)
    }

    pub fn kind(self) -> ElementKind {
        match ElementKind::from_discriminant(self.0 & ElementAccess::KIND) {
            Some(kind) => kind,
            // `new` is the only way to make one, and it stores a kind.
            None => unreachable!("an ElementAccess holds one of the ten kinds"),
        }
    }

    pub fn big_endian(self) -> bool {
        self.0 & ElementAccess::BIG_ENDIAN != 0
    }

    pub fn byte_position(self) -> bool {
        self.0 & ElementAccess::BYTE_POSITION != 0
    }

    pub fn write(self) -> bool {
        self.0 & ElementAccess::WRITE != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockPrimitive {
    Value,
    ArgumentCount,
    /// `valueWithArguments:`: the block activated with an Array's
    /// elements as its arguments, in order.
    ValueWithArguments,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformPrimitive {
    Show,
    NewLine,
    MonotonicNanoseconds,
}

/// The activation leaves `Kernel.ns`'s `Exception` is built on
/// (`docs/design/core-library.md`, "Exceptions"): reading the
/// stack, the `on:do:` activations' marked registers, and the three ways an
/// exception leaves -- a return from, or a restart of, an activation, and
/// the termination an unhandled one ends in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationPrimitive {
    Current,
    Sender,
    /// The name `Object>>subclassResponsibility` reports: the class that
    /// declares the activation's method and its selector, `nil` for an
    /// activation running no method.
    MethodName,
    /// The next activation outward whose `on:do:` handler is active,
    /// reifying none it passes.
    NextHandler,
    HandlerClass,
    SetHandlerActive,
    ReturnValue,
    Restart,
    InheritsMixinOf,
    Terminate,
    /// The handler search found no handler: an attached debugger's
    /// exception breakpoints decide whether the next poll stops, and the
    /// leaf answers whether that stop resumes a `Halt` with nil.
    ExceptionUnhandled,
    /// The handler search found an `on:do:` whose handler is about to
    /// run: the row answers that handler, the block the marker's register
    /// holds, and the catch is reported to a step in progress and to the
    /// caught-exception breakpoint.
    ExceptionCaught,
}

/// `Message>>sendTo:`'s leaf: the message sent to a receiver as an
/// ordinary public send (§5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessagePrimitive {
    SendTo,
}

/// The module table's leaves (`docs/design/core-library.md`, "The module
/// table and the boot").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModulePrimitive {
    /// A recorded shipped module's one instance.
    InstanceNamed,
    /// The root class of a lazy shipped module not yet recorded, built
    /// once and kept pending until its instance is recorded.
    ClassNamed,
    /// Records an instance of a pending root class as its module's one
    /// instance.
    Record,
}

/// The leaves of the futures (`docs/design/object-model.md`,
/// "Simultaneous slots"), all `FutureImplementation`'s (`builtins::future`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuturePrimitive {
    /// Notes that `FutureImplementation`'s factory made a future, which
    /// turns on the runtime's looking for one (`Mutator::futures_made`).
    Made,
    /// Whether the operand is a future, answered without forcing it.
    IsFuture,
    /// A future's state, normalized: 0 unresolved, 1 resolving, 2
    /// resolved, 3 for fields no forcing wrote.
    State,
    /// A future's computation field: its computation, or its value once
    /// it is resolved.
    Computation,
    /// Marks an unresolved future resolving and answers its computation,
    /// which a forcing of another future then runs in its stead.
    TakeOver,
    /// Records a value in a future and marks it resolved.
    ResolveTo,
    /// Marks a future still resolving unresolved again.
    Abandon,
}

/// The leaves the shipped mirrors module reads structure and state
/// through (`builtins::reflection`). A class leaf's subject is a class or
/// a metaclass, a mixin leaf's a reified mixin (`Mutator::reified_mixin`);
/// each declines for any other. A value is answered only through a level
/// whose mixin is not shipped, and never when it is withheld
/// (`Mutator::is_withheld`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflectionPrimitive {
    /// The reified mixin a class object's application applies.
    MixinOf,
    /// Whether a class object is a metaclass.
    IsMetaclass,
    /// A class object's enclosing object, `nil` for a module's class;
    /// declined for a shipped level and a withheld value.
    EnclosingObjectOf,
    /// The names of an object's visible slots, each once, superclass level
    /// first: under each name the slot the nearest level declaring it
    /// declares, the name left out when that declaration is lazy or on a
    /// shipped level; never declines.
    SlotNamesOf,
    /// The value of an object's visible slot of a name, as `SlotNamesOf`
    /// decides it; declined when the nearest declaration is lazy or on a
    /// shipped level -- never reading a farther slot it shadows -- and for
    /// a withheld value.
    SlotNamed,
    /// A mixin's name, a class side's `<instance side's name> class`.
    MixinName,
    /// Whether a mixin is a class side.
    MixinIsMeta,
    /// The mixin a mixin is declared in, a class side's that of its
    /// instance side; `nil` at a module's root.
    MixinEnclosing,
    /// A mixin's instance side, itself for an instance side.
    MixinInstanceSide,
    /// A mixin's class side, declared or synthesized, itself for a class
    /// side.
    MixinClassSide,
    /// A mixin's own slot declarations.
    MixinSlots,
    /// A mixin's own declared methods.
    MixinMethods,
    /// A mixin's nested mixins.
    MixinNested,
    /// The access of a mixin's accessor, a class side's that of its
    /// instance side.
    MixinAccess,
    /// A declared method's source text.
    MethodSource,
    /// A class declaration's source text.
    MixinSource,
    /// Whether a mixin is shipped, a class side's whether its instance
    /// side is.
    MixinIsShipped,
    /// Whether two objects are one, by identity, a future the future
    /// itself: never declined, so no future is forced for it.
    Identical,
    /// A Symbol's text, a new String; declined for anything else, a
    /// future included, which it never forces.
    SymbolText,
    /// `become:` as an eager bulk forward: every object of one `Array`
    /// forwarded to the object of another at the same index, answering
    /// `nil` (`heap::world::forward_identity`). Declined, nothing changed,
    /// unless both are `Array`s every element of which the leaf's lock
    /// admits (`builtins/reflection.rs`'s `may_be_forwarded`: a
    /// `FixedPointers` instance of a class that is no builtin and whose
    /// mixin is not shipped, no reified mixin, no withheld value), and on
    /// every `ForwardRefusal`.
    ForwardIdentity,
    /// Whether an edit of a reified mixin's declaration, the argument an
    /// edit on the wire (`interpreter::edit::Edit::from_value`), would
    /// install: `{true. declarationText. headerText}` with the edit
    /// spliced in, the header up to the members' parenthesis, or `{false.
    /// diagnostic}`; nothing changes either way. A class side
    /// stands for its instance side's declaration. Declined for any other
    /// subject and a malformed edit.
    CheckEdit,
    /// Prepares an install of several builders as one
    /// (`Mutator::prepare_install`), the subject an `Array` of entries
    /// (`interpreter::edit::entries_from_value`): `{true. epoch. clauses}`,
    /// the install epoch and the `{classObject. enclosingObject}` pairs whose
    /// superclass clauses are to be evaluated, or `{false. diagnostic}`;
    /// nothing changes either way. Declined for a subject it cannot read.
    PrepareInstall,
    /// Evaluates one superclass clause an install's preparation answered,
    /// by its 1-based index, at the epoch the preparation answered.
    /// Declined for a stale epoch and an index out of range, which every
    /// index is while an edit keeps every clause.
    EvaluateClause,
    /// Commits an install of several builders atomically
    /// (`Mutator::commit_install`), given the epoch its preparation answered
    /// and the clauses' answers by index: `{true. results}`, per entry its
    /// `{declarationText. headerText}`, or `{false. diagnostic}` with nothing
    /// changed, a moved epoch among the refusals. Declined for entries,
    /// an epoch or answers it cannot read.
    CommitInstall,
}

/// A row of `MIRROR`. A `u16`, so the table may hold 65,536 rows: two bytes
/// more than a `u8` makes `Primitive` four bytes, which fit in the padding
/// every structure holding one already had, so none grows (`Target`,
/// `CacheEntry`, `GlobalEntry`, `Resolved` and `MirrorEntry`; the size of
/// `Resolved` is pinned by `interpreter::resolve`'s
/// `a_resolution_stays_the_size_the_hot_path_was_measured_at`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MirrorPrimitive(u16);

impl MirrorPrimitive {
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// The row at `index` of `MIRROR`, for the embedded shipped code, whose
    /// bytes are the binary's own.
    pub(crate) fn from_index(index: u16) -> MirrorPrimitive {
        assert!(
            usize::from(index) < MIRROR.len(),
            "internal: no mirror row {index}"
        );
        MirrorPrimitive(index)
    }
}

/// One leaf, as the VM mirror answers it. The mirror selector's arguments
/// are the subject (the kernel method's `self`), the leaf's own arguments,
/// and the failure block, so it takes two more than `reported` does.
#[derive(Debug, Clone, Copy)]
pub struct MirrorEntry {
    /// What `Kernel.ns` sends to the mirror.
    pub selector: &'static str,
    /// The kernel selector the leaf's error texts name -- the one the
    /// program sent, so no text a program sees changes by moving behind the
    /// mirror.
    pub reported: &'static str,
    /// The leaf itself; never a `Primitive::Mirror`.
    pub primitive: Primitive,
    /// How many arguments `reported` takes, counted once when the table is
    /// built rather than on every mirror send that checks its arguments.
    leaf_arity: usize,
    /// How machine code runs the row, said for each by the constructor its row
    /// stands in (`Row`).
    pub machine_call: MachineCall,
}

/// How machine code runs a mirror row -- a `SendMirror` of it, a kernel
/// method forwarding to it (`MethodFastPath::Mirror`), a send to the
/// mirror object (`Primitive::Mirror`) -- (`docs/design/execution.md`,
/// "Sends in machine code").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineCall {
    /// Through the leaf shim: the row's leaf answers a value, or declines
    /// or raises before it changed anything, runs no Newspeak code, pushes
    /// nothing and reads no other activation. Its answer, a value, is the
    /// send's; anything else -- a decline, an error, a future seen
    /// through -- leaves machine code, and the interpreter runs the send
    /// again from the start, the leaf included, as though machine code had
    /// never tried it. Allocating is allowed: nothing collects outside a
    /// safepoint.
    Leaf,
    /// Through the leaf shim, as `Leaf`, and, for a method whose fast
    /// path the row is, through a stub of its own (`RowStub`), which does
    /// what the row's leaf does for the case it answers most -- an index
    /// in range -- in machine code and calls the row's leaf for every
    /// other, so that the row's failures stay the leaf's.
    Stub(RowStub),
    /// By a call the sender waits for as it waits for any callee, with every
    /// compiled frame standing (`jit::operations`): a row that reads frames,
    /// writes a register of one or gives one an object, and answers a value,
    /// or declines before it changed anything. It runs no Newspeak code,
    /// pushes nothing and collects nothing, as a leaf-safe row; but where
    /// that one may read no frame, this one has the frames it reads made
    /// readable first (`jit::held`), which takes a sender that is described
    /// at its call.
    Standing,
    /// As `Standing`, for a row that may end in an unwind, to an activation or
    /// out of the run: the run loop carries the unwind on, the compiled frames
    /// still standing, so that those it passes are popped where they lie
    /// (`jit::operations::leaves_for_the_unwind`). The row has run by then and
    /// is not run again, so that it may have an effect before it ends so, as a
    /// write has that finds the output closed.
    Unwinding,
    /// In the code itself: `currentActivation`, which gives the frame that
    /// asks for it its object and so runs only in code that divorces the
    /// frame, as a `MakeClosure` does (`jit::closures::own_activation`).
    OwnActivation,
    /// As `Standing`, for a row that runs a block or sends a message: where its
    /// leaf answers an activation to push, that is pushed above the compiled
    /// frames as a callee without machine code is, and returns into the code
    /// that called the row (`jit::interpreted_calls::push_for_a_row`). Nothing
    /// is changed before the push, and a value, which a message may answer
    /// alone, is the call's.
    Pushing,
    /// Once machine code has left, its topmost frame made the interpreter's and
    /// those below it standing: the run loop runs the row and goes on in the
    /// frame's machine code behind it (`Resumption::AtARow`). For a row that
    /// reads or writes every frame, changes the program, and so frees code that
    /// frames stand in, compiles a module, which takes more of the native stack
    /// than machine code leaves free, or asks for a collection, which is due
    /// before its value goes on.
    ByTheLoop,
}

impl MachineCall {
    /// Whether machine code runs the row through the leaf shim: a row
    /// whose leaf was read and found leaf-safe, with a stub of its own
    /// or without.
    pub fn is_leaf_safe(self) -> bool {
        matches!(self, MachineCall::Leaf | MachineCall::Stub(_))
    }

    /// Whether a `SendMirror` of the row is a call whose callee would lie on
    /// its argument slots (`MachineCall::Standing`, `Unwinding`, `Pushing`): the
    /// return
    /// address lies where that callee's header would begin, so that a body
    /// keeps nothing there across it (`leftovers::taint_start`).
    pub(crate) fn lies_on_the_slots(self) -> bool {
        match self {
            MachineCall::Standing | MachineCall::Unwinding | MachineCall::Pushing => true,
            MachineCall::Leaf
            | MachineCall::Stub(_)
            | MachineCall::OwnActivation
            | MachineCall::ByTheLoop => false,
        }
    }
}

/// The stub machine code runs a method whose fast path is a leaf-safe
/// row through (`MachineCall::Stub`): the row's leaf for the case it
/// answers most -- a receiver of its format and a `SmallInteger` index
/// in range, and for `at:put:` on a ByteArray a byte to store; `Array
/// new:` of a few `nil`s; a `Float`
/// operation's operands it takes; a `nil`, `true` or `false` receiver
/// of `=` and an argument that is no future and no object of the
/// receiver's application (its dispatch id); `Object>>==` and a Symbol's
/// `=` with an argument that is no future; an Array's size, a String's or
/// a Symbol's, and a String's code point at an index in range; a
/// String's `,` with a String or a Symbol of a short enough result; a
/// `SmallInteger`'s bit operations, `\\` and `abs` of `SmallInteger`s
/// whose result is one -- in machine code (`jit::targets::assemble_accessor_stubs`). Each row marked
/// with one has a stub of its own (`row_stub_index`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStub {
    /// An Array's `at:` (`collections::element_at`).
    ArrayAt,
    /// An Array's `at:put:`, through the write barrier
    /// (`collections::element_at_put`).
    ArrayAtPut,
    /// `Array new:` sent to the kernel's `Array` itself with a
    /// `SmallInteger` size from 0 to `MAX_INLINE_ARRAY_ELEMENTS`, an Array
    /// whose header holds its count (`collections::allocate`): that many
    /// `nil`s bumped in eden (`MacroAssembler::allocate_nil_array`); every
    /// other receiver and size, and an eden with no room under its limit,
    /// are the leaf's, which allocates, raises or declines.
    ArrayNew,
    /// A ByteArray's `at:` (`bytes::element_at`).
    ByteArrayAt,
    /// An Array's `size` (`collections::size`): its element count, read
    /// from the header (`MacroAssembler::load_array_size`).
    CollectionSize,
    /// A String's or a Symbol's `size`, a byte string's or a wide one's
    /// (`builtins::text`'s `Size` arm): its code points, counted from the
    /// header (`MacroAssembler::load_string_size`).
    StringSize,
    /// A String's or a Symbol's `at:` (`builtins::text`'s `ElementAt`
    /// arm): the code point a `SmallInteger` index from 1 to its size
    /// names, as the `SmallInteger` the leaf answers, which allocates
    /// nothing (`MacroAssembler::load_code_point`); every other index is
    /// the leaf's, which raises.
    StringAt,
    /// A String's or a Symbol's `,` (`builtins::text`'s `Concatenate`
    /// arm) with an argument of a string's format, whose result -- a
    /// `String`, wide exactly when either operand is -- needs at most
    /// `MAX_INLINE_STRING_WORDS` words: bumped in eden and filled with
    /// the receiver's code points and then the argument's
    /// (`MacroAssembler::concatenate_strings`); a receiver or an argument
    /// of any other format, a longer result and an eden with no room under
    /// its limit are the leaf's, which allocates, raises or declines.
    StringConcatenate,
    /// A ByteArray's `at:put:` (`bytes::element_at_put`).
    ByteArrayAtPut,
    /// The `Float` operation the row's primitive is
    /// (`jit::float_operations::FloatOperation::of_primitive`), its result boxed inline
    /// (`builtins::numbers`' `float`, `integer` and `tower`).
    Float,
    /// The `SmallInteger` operation the row's primitive is
    /// (`jit::integer_operations::IntegerRowOperation::of_primitive`): a
    /// bit operation, `\\` or `abs` of `SmallInteger` operands whose
    /// result is a `SmallInteger`, as `builtins::numbers::integer` computes
    /// it (`MacroAssembler::small_integer_operation`); a `LargeInteger`, any
    /// other operand, a future, a shift count below 0 or past 63 for `<<`,
    /// below 0 for `>>`, a shift out of the range, a zero divisor and the
    /// smallest `SmallInteger`'s `abs` are the leaf's.
    Integer,
    /// `Value>>=` with a `nil`, `true` or `false` receiver, decided as
    /// `builtins::value`'s `constant_identity` decides it before the walk
    /// (`MacroAssembler::constant_identity`); a future and an object of
    /// the receiver's application -- its header guard the receiver's
    /// dispatch id, as `UndefinedObject new`'s is -- are the leaf's.
    ConstantIdentity,
    /// `Object>>==`, decided as `builtins::object_class`'s `identical`
    /// decides it (`MacroAssembler::object_identity`): the same word is
    /// identical, two different words are not; a future on either side is
    /// the leaf's.
    Identical,
    /// `Symbol>>=` with a Symbol receiver, decided as `builtins::text`'s
    /// `Equal` arm decides it (`MacroAssembler::symbol_equality`): the same
    /// word is equal, every other word -- a String of the same text
    /// included -- is not, a Symbol being canonical; a receiver that is
    /// no Symbol and a future argument are the leaf's.
    SymbolEquals,
}

/// How many rows have a stub of their own (`MachineCall::Stub`).
pub const ROW_STUB_COUNT: usize = {
    let mut count = 0;
    let mut row = 0;
    while row < MIRROR.len() {
        if matches!(MIRROR[row].machine_call, MachineCall::Stub(_)) {
            count += 1;
        }
        row += 1;
    }
    count
};

/// Each row's stub's position among the rows' stubs, numbered in row
/// order (`row_stub_index`), and `NO_ROW_STUB` for a row without one.
const ROW_STUB_INDICES: [u16; MIRROR.len()] = {
    let mut indices = [NO_ROW_STUB; MIRROR.len()];
    let mut next = 0;
    let mut row = 0;
    while row < MIRROR.len() {
        if matches!(MIRROR[row].machine_call, MachineCall::Stub(_)) {
            indices[row] = next;
            next += 1;
        }
        row += 1;
    }
    indices
};

/// `ROW_STUB_INDICES`' word for a row without a stub of its own.
const NO_ROW_STUB: u16 = u16::MAX;

const _: () = assert!(ROW_STUB_COUNT < NO_ROW_STUB as usize);

/// The position of mirror row `row`'s stub among the rows' stubs, which
/// are numbered densely in row order, from 0 to `ROW_STUB_COUNT`; `None`
/// for a row without one.
pub fn row_stub_index(row: usize) -> Option<usize> {
    ROW_STUB_INDICES
        .get(row)
        .filter(|index| **index != NO_ROW_STUB)
        .map(|index| usize::from(*index))
}

impl MirrorEntry {
    /// How many arguments the reported selector takes: one for a binary
    /// selector, one per colon for a keyword selector, none for a unary one.
    pub fn leaf_arity(&self) -> usize {
        self.leaf_arity
    }
}

/// A row whose way out of machine code is yet to be said, which one of the
/// constructors below does: the table takes no row without it, so that none has
/// one by default.
#[derive(Clone, Copy)]
struct Row {
    selector: &'static str,
    reported: &'static str,
    primitive: Primitive,
}

impl Row {
    const fn called(self, machine_call: MachineCall) -> MirrorEntry {
        MirrorEntry {
            selector: self.selector,
            reported: self.reported,
            primitive: self.primitive,
            leaf_arity: crate::symbol::selector_arity(self.reported),
            machine_call,
        }
    }
}

const fn mirror(selector: &'static str, reported: &'static str, primitive: Primitive) -> Row {
    Row {
        selector,
        reported,
        primitive,
    }
}

/// `row`, run by the run loop once machine code has left
/// (`MachineCall::ByTheLoop`).
const fn by_the_loop(row: Row) -> MirrorEntry {
    row.called(MachineCall::ByTheLoop)
}

/// `row`, run by machine code through the leaf shim
/// (`MachineCall::Leaf`): only for a row whose leaf was read and found
/// leaf-safe; the comment above each use says why it is.
const fn leaf(row: Row) -> MirrorEntry {
    row.called(MachineCall::Leaf)
}

/// `row`, called by machine code with its frames standing
/// (`MachineCall::Standing`): only for a row whose leaf was read and found to
/// answer a value or to decline before it changed anything, and to read no
/// frame before it is readable.
const fn standing(row: Row) -> MirrorEntry {
    row.called(MachineCall::Standing)
}

/// `row`, called as `standing` has it, which may end in an unwind the run loop
/// carries on (`MachineCall::Unwinding`).
const fn unwinding(row: Row) -> MirrorEntry {
    row.called(MachineCall::Unwinding)
}

/// `row`, called as `standing` has it, which may push an activation above the
/// compiled frames (`MachineCall::Pushing`).
const fn pushing(row: Row) -> MirrorEntry {
    row.called(MachineCall::Pushing)
}

/// `row`, which has code of its own (`MachineCall::OwnActivation`).
const fn in_its_own_code(row: Row) -> MirrorEntry {
    row.called(MachineCall::OwnActivation)
}

/// `row`, leaf-safe as `leaf` makes it, and run through `stub` where it
/// is a method's fast path (`MachineCall::Stub`).
const fn stubbed(row: Row, stub: RowStub) -> MirrorEntry {
    row.called(MachineCall::Stub(stub))
}

/// The complete leaf table the VM mirror answers (`docs/design/core-library.md`,
/// "The VM mirror is the whole Rust boundary"); a row's index is its
/// position here, which `MirrorPrimitive` carries. The rows here are
/// `Array`'s.
pub const MIRROR: &[MirrorEntry] = &[
    // Leaf: answers the receiver's class, an identity, the identity hash --
    // drawn once and kept -- or a new String, or declines for a future, having
    // written nothing (`builtins::object_class`).
    leaf(mirror(
        "objectClass:ifFail:",
        "class",
        Primitive::Object(ObjectPrimitive::Class),
    )),
    // Leaf: answers the receiver's class, an identity, the identity hash --
    // drawn once and kept -- or a new String, or declines for a future, having
    // written nothing (`builtins::object_class`). Its stub answers every
    // identity but a future's, `Object>>==`'s.
    stubbed(
        mirror(
            "object:identicalTo:ifFail:",
            "==",
            Primitive::Object(ObjectPrimitive::Identical),
        ),
        RowStub::Identical,
    ),
    // Leaf: answers the receiver's class, an identity, the identity hash --
    // drawn once and kept -- or a new String, or declines for a future, having
    // written nothing (`builtins::object_class`).
    leaf(mirror(
        "object:equals:ifFail:",
        "=",
        Primitive::Object(ObjectPrimitive::Equal),
    )),
    // Leaf: answers the receiver's class, an identity, the identity hash --
    // drawn once and kept -- or a new String, or declines for a future, having
    // written nothing (`builtins::object_class`).
    leaf(mirror(
        "objectHash:ifFail:",
        "hash",
        Primitive::Object(ObjectPrimitive::Hash),
    )),
    // Leaf: answers the receiver's class, an identity, the identity hash --
    // drawn once and kept -- or a new String, or declines for a future, having
    // written nothing (`builtins::object_class`).
    leaf(mirror(
        "objectPrintString:ifFail:",
        "printString",
        Primitive::Object(ObjectPrimitive::PrintString),
    )),
    // Leaf: the derived equality and hash only read the two values' states,
    // on a work stack of their own, bounded, allocate no object, send
    // nothing, and decline -- for a shape they do not serve, or a future --
    // or refuse an instance under construction, having written nothing
    // (`builtins::value`). Its stub answers a `nil`, `true` or `false`
    // receiver's comparison, `Value>>==`'s commonest.
    stubbed(
        mirror(
            "value:sameAs:ifFail:",
            "=",
            Primitive::Value(ValuePrimitive::SameAs),
        ),
        RowStub::ConstantIdentity,
    ),
    // Leaf: as `value:sameAs:ifFail:`.
    leaf(mirror(
        "valueHash:ifFail:",
        "hash",
        Primitive::Value(ValuePrimitive::Hash),
    )),
    // Leaf: looks the asked method up along the class chain and counts its
    // slots, raises for a slot no initializer reached, or declines; allocates
    // and writes nothing (`builtins::value`).
    leaf(mirror(
        "valueSlotCount:asking:of:ifFail:",
        "slotCountAsking:of:",
        Primitive::Value(ValuePrimitive::SlotCount),
    )),
    // Leaf: as `valueSlotCount:asking:of:ifFail:`, and reads one slot; an
    // index outside the range raises before anything is read.
    leaf(mirror(
        "value:slotAt:asking:of:ifFail:",
        "slotAt:asking:of:",
        Primitive::Value(ValuePrimitive::SlotAt),
    )),
    // Leaf: decides what `valueHash:ifFail:` does with one value and draws no
    // identity hash. Not constant: a String's hash reads the String.
    leaf(mirror(
        "valueHashUnfolds:ifFail:",
        "hashUnfolds",
        Primitive::Value(ValuePrimitive::HashUnfolds),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:add:ifFail:",
            "+",
            Primitive::Integer(IntegerPrimitive::Add),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:subtract:ifFail:",
            "-",
            Primitive::Integer(IntegerPrimitive::Subtract),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:multiply:ifFail:",
            "*",
            Primitive::Integer(IntegerPrimitive::Multiply),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integer:floorDivide:ifFail:",
        "//",
        Primitive::Integer(IntegerPrimitive::FloorDivide),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:lessThan:ifFail:",
            "<",
            Primitive::Integer(IntegerPrimitive::Less),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:greaterThan:ifFail:",
            ">",
            Primitive::Integer(IntegerPrimitive::Greater),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:lessOrEqual:ifFail:",
            "<=",
            Primitive::Integer(IntegerPrimitive::LessOrEqual),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:greaterOrEqual:ifFail:",
            ">=",
            Primitive::Integer(IntegerPrimitive::GreaterOrEqual),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integer:equals:ifFail:",
            "=",
            Primitive::Integer(IntegerPrimitive::Equal),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integerNegated:ifFail:",
        "negated",
        Primitive::Integer(IntegerPrimitive::Negated),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers every `SmallInteger` but the
    // smallest.
    stubbed(
        mirror(
            "integerAbsolute:ifFail:",
            "abs",
            Primitive::Integer(IntegerPrimitive::Absolute),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integerPrintString:ifFail:",
        "printString",
        Primitive::Integer(IntegerPrimitive::PrintString),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integerAsString:ifFail:",
        "asString",
        Primitive::Integer(IntegerPrimitive::PrintString),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:add:ifFail:",
        "+",
        Primitive::LargeInteger(LargeIntegerPrimitive::Add),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:subtract:ifFail:",
        "-",
        Primitive::LargeInteger(LargeIntegerPrimitive::Subtract),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:multiply:ifFail:",
        "*",
        Primitive::LargeInteger(LargeIntegerPrimitive::Multiply),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:floorDivide:ifFail:",
        "//",
        Primitive::LargeInteger(LargeIntegerPrimitive::FloorDivide),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:lessThan:ifFail:",
        "<",
        Primitive::LargeInteger(LargeIntegerPrimitive::Less),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:greaterThan:ifFail:",
        ">",
        Primitive::LargeInteger(LargeIntegerPrimitive::Greater),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:lessOrEqual:ifFail:",
        "<=",
        Primitive::LargeInteger(LargeIntegerPrimitive::LessOrEqual),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:greaterOrEqual:ifFail:",
        ">=",
        Primitive::LargeInteger(LargeIntegerPrimitive::GreaterOrEqual),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:equals:ifFail:",
        "=",
        Primitive::LargeInteger(LargeIntegerPrimitive::Equal),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeIntegerHash:ifFail:",
        "hash",
        Primitive::LargeInteger(LargeIntegerPrimitive::Hash),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeIntegerNegated:ifFail:",
        "negated",
        Primitive::LargeInteger(LargeIntegerPrimitive::Negated),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeIntegerAbsolute:ifFail:",
        "abs",
        Primitive::LargeInteger(LargeIntegerPrimitive::Absolute),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeIntegerPrintString:ifFail:",
        "printString",
        Primitive::LargeInteger(LargeIntegerPrimitive::PrintString),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeIntegerAsString:ifFail:",
        "asString",
        Primitive::LargeInteger(LargeIntegerPrimitive::PrintString),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:add:ifFail:",
            "+",
            Primitive::Float(FloatPrimitive::Add),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:subtract:ifFail:",
            "-",
            Primitive::Float(FloatPrimitive::Subtract),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:multiply:ifFail:",
            "*",
            Primitive::Float(FloatPrimitive::Multiply),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:divide:ifFail:",
            "/",
            Primitive::Float(FloatPrimitive::Divide),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:lessThan:ifFail:",
            "<",
            Primitive::Float(FloatPrimitive::Less),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:greaterThan:ifFail:",
            ">",
            Primitive::Float(FloatPrimitive::Greater),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:equals:ifFail:",
            "=",
            Primitive::Float(FloatPrimitive::Equal),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatHash:ifFail:",
        "hash",
        Primitive::Float(FloatPrimitive::Hash),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatPrintString:ifFail:",
        "printString",
        Primitive::Float(FloatPrimitive::PrintString),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatAsString:ifFail:",
        "asString",
        Primitive::Float(FloatPrimitive::PrintString),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`). Its stub answers a
    // String's and a Symbol's size, `String>>size`'s.
    stubbed(
        mirror(
            "stringSize:ifFail:",
            "size",
            Primitive::String(StringPrimitive::Size),
        ),
        RowStub::StringSize,
    ),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`). Its stub concatenates a
    // String short enough in eden.
    stubbed(
        mirror(
            "string:concatenate:ifFail:",
            ",",
            Primitive::String(StringPrimitive::Concatenate),
        ),
        RowStub::StringConcatenate,
    ),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "string:equals:ifFail:",
        "=",
        Primitive::String(StringPrimitive::Equal),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringHash:ifFail:",
        "hash",
        Primitive::String(StringPrimitive::Hash),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringAsSymbol:ifFail:",
        "asSymbol",
        Primitive::String(StringPrimitive::AsSymbol),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringPrintString:ifFail:",
        "printString",
        Primitive::String(StringPrimitive::PrintString),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "symbolAsString:ifFail:",
        "asString",
        Primitive::Symbol(SymbolPrimitive::AsString),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`). Its stub answers a
    // Symbol's comparison with every argument but a future, `Symbol>>=`'s.
    stubbed(
        mirror(
            "symbol:equals:ifFail:",
            "=",
            Primitive::Symbol(SymbolPrimitive::Equal),
        ),
        RowStub::SymbolEquals,
    ),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "symbolHash:ifFail:",
        "hash",
        Primitive::Symbol(SymbolPrimitive::Hash),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "symbolPrintString:ifFail:",
        "printString",
        Primitive::Symbol(SymbolPrimitive::PrintString),
    )),
    // Leaf: reads or allocates an Array, and stores into one, through the
    // write barrier, only once the index or the range is checked, so that a
    // decline and every error write nothing (`builtins::collections`). Its
    // stub answers an Array's size, `Array>>size`'s.
    stubbed(
        mirror(
            "collectionSize:ifFail:",
            "size",
            Primitive::Collection(CollectionPrimitive::Size),
        ),
        RowStub::CollectionSize,
    ),
    // Leaf: reads or allocates an Array, and stores into one, through the
    // write barrier, only once the index or the range is checked, so that a
    // decline and every error write nothing (`builtins::collections`).
    stubbed(
        mirror(
            "collection:at:ifFail:",
            "at:",
            Primitive::Collection(CollectionPrimitive::ElementAt),
        ),
        RowStub::ArrayAt,
    ),
    // Leaf: reads or allocates an Array, and stores into one, through the
    // write barrier, only once the index or the range is checked, so that a
    // decline and every error write nothing (`builtins::collections`).
    stubbed(
        mirror(
            "collection:at:put:ifFail:",
            "at:put:",
            Primitive::Collection(CollectionPrimitive::ElementAtPut),
        ),
        RowStub::ArrayAtPut,
    ),
    // Leaf: reads or allocates an Array, and stores into one, through the
    // write barrier, only once the index or the range is checked, so that a
    // decline and every error write nothing (`builtins::collections`).
    leaf(mirror(
        "collection:copyFrom:to:ifFail:",
        "copyFrom:to:",
        Primitive::Collection(CollectionPrimitive::CopyRange),
    )),
    // Leaf: reads or allocates an Array, and stores into one, through the
    // write barrier, only once the index or the range is checked, so that a
    // decline and every error write nothing (`builtins::collections`).
    leaf(mirror(
        "collection:replaceFrom:to:with:startingAt:ifFail:",
        "replaceFrom:to:with:startingAt:",
        Primitive::Collection(CollectionPrimitive::Replace),
    )),
    // Pushing, as the three below: it answers the block to activate, or
    // declines for what is none, changing nothing (`builtins::block`).
    pushing(mirror(
        "blockValue:ifFail:",
        "value",
        Primitive::Block(BlockPrimitive::Value),
    )),
    pushing(mirror(
        "block:value:ifFail:",
        "value:",
        Primitive::Block(BlockPrimitive::Value),
    )),
    pushing(mirror(
        "block:value:value:ifFail:",
        "value:value:",
        Primitive::Block(BlockPrimitive::Value),
    )),
    pushing(mirror(
        "block:value:value:value:ifFail:",
        "value:value:value:",
        Primitive::Block(BlockPrimitive::Value),
    )),
    // Leaf: reads a closure's parameter count (`builtins::block`).
    leaf(mirror(
        "blockNumArgs:ifFail:",
        "numArgs",
        Primitive::Block(BlockPrimitive::ArgumentCount),
    )),
    // Never leaves: `platform.rs`'s `write_standard_output` says why;
    // `the_transcript_rows_hand_over_how_they_ended` pins it.
    unwinding(mirror(
        "transcript:show:ifFail:",
        "show:",
        Primitive::Platform(PlatformPrimitive::Show),
    )),
    unwinding(mirror(
        "transcriptNewLine:ifFail:",
        "newLine",
        Primitive::Platform(PlatformPrimitive::NewLine),
    )),
    // A row's index never reaches an artifact -- `SendMirror` has no wire tag
    // and a decoded method carries no fast path -- so a row may be removed;
    // new rows are appended all the same, so a diff shows what was added.
    // Leaf: reads a class object's name, application, enclosing object or
    // superclass, allocating at most the name's String (`builtins::behavior`).
    leaf(mirror(
        "className:ifFail:",
        "name",
        Primitive::Behavior(BehaviorPrimitive::Name),
    )),
    // Leaf: reads a class object's name, application, enclosing object or
    // superclass, allocating at most the name's String (`builtins::behavior`).
    leaf(mirror(
        "metaclassThisClass:ifFail:",
        "thisClass",
        Primitive::Behavior(BehaviorPrimitive::ThisClass),
    )),
    // Leaf: reads a class object's name, application, enclosing object or
    // superclass, allocating at most the name's String (`builtins::behavior`).
    leaf(mirror(
        "behavior:sharesApplicationWith:ifFail:",
        "sharesApplicationWith:",
        Primitive::Behavior(BehaviorPrimitive::SharesApplication),
    )),
    // Leaf: reads a class object's name, application, enclosing object or
    // superclass, allocating at most the name's String (`builtins::behavior`).
    leaf(mirror(
        "behaviorEnclosing:ifFail:",
        "enclosingObject",
        Primitive::Behavior(BehaviorPrimitive::Enclosing),
    )),
    // Leaf: reads a class object's name, application, enclosing object or
    // superclass, allocating at most the name's String (`builtins::behavior`).
    leaf(mirror(
        "behaviorSuperclass:ifFail:",
        "superclass",
        Primitive::Behavior(BehaviorPrimitive::Superclass),
    )),
    in_its_own_code(mirror(
        "currentActivation:ifFail:",
        "currentActivation",
        Primitive::Activation(ActivationPrimitive::Current),
    )),
    // Standing, as the five after it: each has the frame its subject names
    // made readable before it reads it, and the handler search each it passes
    // (`builtins::activation`).
    standing(mirror(
        "activationSender:ifFail:",
        "sender",
        Primitive::Activation(ActivationPrimitive::Sender),
    )),
    standing(mirror(
        "activationMethodName:ifFail:",
        "methodName",
        Primitive::Activation(ActivationPrimitive::MethodName),
    )),
    standing(mirror(
        "activationNextHandler:ifFail:",
        "nextHandler",
        Primitive::Activation(ActivationPrimitive::NextHandler),
    )),
    standing(mirror(
        "activationHandlerClass:ifFail:",
        "handlerClass",
        Primitive::Activation(ActivationPrimitive::HandlerClass),
    )),
    standing(mirror(
        "activation:handlerActive:ifFail:",
        "handlerActive:",
        Primitive::Activation(ActivationPrimitive::SetHandlerActive),
    )),
    unwinding(mirror(
        "activation:returnValue:ifFail:",
        "returnValue:",
        Primitive::Activation(ActivationPrimitive::ReturnValue),
    )),
    unwinding(mirror(
        "activationRestart:ifFail:",
        "restart",
        Primitive::Activation(ActivationPrimitive::Restart),
    )),
    // Leaf: walks the subject's class chain and compares mixins, and answers a
    // Boolean, or declines for an argument that is no class and for a future,
    // writing nothing and reading no activation (`builtins::activation`).
    leaf(mirror(
        "object:inheritsMixinOf:ifFail:",
        "inheritsMixinOf:",
        Primitive::Activation(ActivationPrimitive::InheritsMixinOf),
    )),
    unwinding(mirror(
        "terminate:selector:receiver:description:ifFail:",
        // Named with its three arguments, since a row's arity is counted
        // from its reported selector; it raises no error text of its own.
        "terminateSelector:receiver:description:",
        Primitive::Activation(ActivationPrimitive::Terminate),
    )),
    // Pushing: it decides the message's send, which may push a method's, a
    // block's or a factory's activation or answer a value. A send that would do
    // anything else is left to the interpreter before it is decided
    // (`builtins::message::decide_for_machine_code`).
    pushing(mirror(
        "message:sendTo:ifFail:",
        "sendTo:",
        Primitive::Message(MessagePrimitive::SendTo),
    )),
    // Leaf: reads or allocates an Array, and stores into one, through the
    // write barrier, only once the index or the range is checked, so that a
    // decline and every error write nothing (`builtins::collections`). Its
    // stub allocates `Array new:`'s Array of a few `nil`s in eden.
    stubbed(
        mirror(
            "arrayClass:new:ifFail:",
            "new:",
            Primitive::Collection(CollectionPrimitive::Allocate),
        ),
        RowStub::ArrayNew,
    ),
    // Leaf: looks a name up among the instances recorded, or declines.
    leaf(mirror(
        "moduleInstanceNamed:ifFail:",
        // Unary: the module's name is the row's subject.
        "moduleInstanceNamed",
        Primitive::Module(ModulePrimitive::InstanceNamed),
    )),
    // By the loop: it decodes or compiles a whole module and resolves a
    // pending breakpoint in it, which frees machine code (`builtins::module`).
    by_the_loop(mirror(
        "shippedModuleClassNamed:ifFail:",
        // Unary: the module's name is the row's subject.
        "shippedModuleClassNamed",
        Primitive::Module(ModulePrimitive::ClassNamed),
    )),
    // Leaf: declines before it records, then names the module and the classes
    // it has built in the shipped world's tables, which no machine code reads;
    // once a module, its cost the module's classes.
    leaf(mirror(
        "recordShippedModule:ifFail:",
        // Unary: the instance the module's factory answered is the row's
        // subject.
        "recordShippedModule",
        Primitive::Module(ModulePrimitive::Record),
    )),
    // Leaf: each of the five reads or writes only its future's two fields,
    // through the write barrier, allocates nothing and pushes nothing, and
    // declines -- for a non-future, or `TakeOver` for a future that is not
    // unresolved -- having written nothing (`builtins::future`).
    leaf(mirror(
        "futureState:ifFail:",
        // Unary: the future is the row's subject.
        "state",
        Primitive::Future(FuturePrimitive::State),
    )),
    leaf(mirror(
        "futureComputation:ifFail:",
        "computation",
        Primitive::Future(FuturePrimitive::Computation),
    )),
    leaf(mirror(
        "futureTakeOver:ifFail:",
        "takeOver",
        Primitive::Future(FuturePrimitive::TakeOver),
    )),
    leaf(mirror(
        "future:resolveTo:ifFail:",
        "resolveTo:",
        Primitive::Future(FuturePrimitive::ResolveTo),
    )),
    leaf(mirror(
        "futureAbandon:ifFail:",
        "abandon",
        Primitive::Future(FuturePrimitive::Abandon),
    )),
    // Leaf: reads its operand's class word and answers a Boolean; it never
    // declines and writes nothing (`builtins::future`).
    leaf(mirror(
        "objectIsFuture:ifFail:",
        // Unary: the object is the row's subject.
        "isFuture",
        Primitive::Future(FuturePrimitive::IsFuture),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:lessOrEqual:ifFail:",
            "<=",
            Primitive::Float(FloatPrimitive::LessOrEqual),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "float:greaterOrEqual:ifFail:",
            ">=",
            Primitive::Float(FloatPrimitive::GreaterOrEqual),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers two `SmallInteger`s whose
    // result is one.
    stubbed(
        mirror(
            "integer:modulo:ifFail:",
            "\\\\",
            Primitive::Integer(IntegerPrimitive::Modulo),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:modulo:ifFail:",
        "\\\\",
        Primitive::LargeInteger(LargeIntegerPrimitive::Modulo),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers two `SmallInteger`s whose
    // result is one.
    stubbed(
        mirror(
            "integer:bitAnd:ifFail:",
            "bitAnd:",
            Primitive::Integer(IntegerPrimitive::BitAnd),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:bitAnd:ifFail:",
        "bitAnd:",
        Primitive::LargeInteger(LargeIntegerPrimitive::BitAnd),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "integerAsFloat:ifFail:",
            "asFloat",
            Primitive::Integer(IntegerPrimitive::AsFloat),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeIntegerAsFloat:ifFail:",
        "asFloat",
        Primitive::LargeInteger(LargeIntegerPrimitive::AsFloat),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "float:asStringFixed:ifFail:",
        "asStringFixed:",
        Primitive::Float(FloatPrimitive::AsStringFixed),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "float:asStringExponential:ifFail:",
        "asStringExponential:",
        Primitive::Float(FloatPrimitive::AsStringExponential),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "float:asStringPrecision:ifFail:",
        "asStringPrecision:",
        Primitive::Float(FloatPrimitive::AsStringPrecision),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatClass:parse:ifFail:",
        "parse:",
        Primitive::Float(FloatPrimitive::Parse),
    )),
    // Leaf: reads the host's clock.
    leaf(mirror(
        "clockMonotonicNanoseconds:ifFail:",
        "currentMonotonicNanoseconds",
        Primitive::Platform(PlatformPrimitive::MonotonicNanoseconds),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers two `SmallInteger`s whose
    // result is one.
    stubbed(
        mirror(
            "integer:bitOr:ifFail:",
            "bitOr:",
            Primitive::Integer(IntegerPrimitive::BitOr),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:bitOr:ifFail:",
        "bitOr:",
        Primitive::LargeInteger(LargeIntegerPrimitive::BitOr),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers two `SmallInteger`s whose
    // result is one.
    stubbed(
        mirror(
            "integer:bitXor:ifFail:",
            "bitXor:",
            Primitive::Integer(IntegerPrimitive::BitXor),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:bitXor:ifFail:",
        "bitXor:",
        Primitive::LargeInteger(LargeIntegerPrimitive::BitXor),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers two `SmallInteger`s whose
    // result is one.
    stubbed(
        mirror(
            "integer:shiftLeft:ifFail:",
            "<<",
            Primitive::Integer(IntegerPrimitive::ShiftLeft),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "largeInteger:shiftLeft:ifFail:",
        "<<",
        Primitive::LargeInteger(LargeIntegerPrimitive::ShiftLeft),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integer:gcd:ifFail:",
        "gcd:",
        Primitive::AnyInteger(AnyIntegerPrimitive::Gcd),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`). Its stub answers two `SmallInteger`s whose
    // result is one.
    stubbed(
        mirror(
            "integer:shiftRight:ifFail:",
            ">>",
            Primitive::AnyInteger(AnyIntegerPrimitive::ShiftRight),
        ),
        RowStub::Integer,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integer:digitAt:ifFail:",
        "digitAt:",
        Primitive::AnyInteger(AnyIntegerPrimitive::DigitAt),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integerDigitLength:ifFail:",
        "digitLength",
        Primitive::AnyInteger(AnyIntegerPrimitive::DigitLength),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integer:asStringRadix:ifFail:",
        "asStringRadix:",
        Primitive::AnyInteger(AnyIntegerPrimitive::AsStringRadix),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "integerClass:parse:radix:ifFail:",
        "parse:radix:",
        Primitive::AnyInteger(AnyIntegerPrimitive::Parse),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatSquareRoot:ifFail:",
            "sqrt",
            Primitive::Float(FloatPrimitive::SquareRoot),
        ),
        RowStub::Float,
    ),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`). Its stub answers the
    // code point an index in range names, `String>>at:`'s.
    stubbed(
        mirror(
            "string:at:ifFail:",
            "at:",
            Primitive::String(StringPrimitive::ElementAt),
        ),
        RowStub::StringAt,
    ),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "string:copyFrom:to:ifFail:",
        "copyFrom:to:",
        Primitive::String(StringPrimitive::CopyRange),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "string:indexOf:startingAt:ifFail:",
        "indexOf:startingAt:",
        Primitive::String(StringPrimitive::IndexOf),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "string:lastIndexOf:startingAt:ifFail:",
        "lastIndexOf:startingAt:",
        Primitive::String(StringPrimitive::LastIndexOf),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringClass:withAll:ifFail:",
        "withAll:",
        Primitive::String(StringPrimitive::FromCodePoints),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringClass:with:ifFail:",
        "with:",
        Primitive::String(StringPrimitive::FromCodePoint),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatSine:ifFail:",
        "sin",
        Primitive::Float(FloatPrimitive::Sine),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatCosine:ifFail:",
        "cos",
        Primitive::Float(FloatPrimitive::Cosine),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatTangent:ifFail:",
        "tan",
        Primitive::Float(FloatPrimitive::Tangent),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatArcSine:ifFail:",
        "asin",
        Primitive::Float(FloatPrimitive::ArcSine),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatArcCosine:ifFail:",
        "acos",
        Primitive::Float(FloatPrimitive::ArcCosine),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatArcTangent:ifFail:",
        "atan",
        Primitive::Float(FloatPrimitive::ArcTangent),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "float:arcTangent:ifFail:",
        "atan:",
        Primitive::Float(FloatPrimitive::ArcTangentOf),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatExponential:ifFail:",
        "exp",
        Primitive::Float(FloatPrimitive::Exponential),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatNaturalLogarithm:ifFail:",
        "ln",
        Primitive::Float(FloatPrimitive::NaturalLogarithm),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "floatLogarithm:ifFail:",
        "log",
        Primitive::Float(FloatPrimitive::Logarithm),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "float:raisedTo:ifFail:",
        "raisedTo:",
        Primitive::Float(FloatPrimitive::RaisedTo),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatFloor:ifFail:",
            "floor",
            Primitive::Float(FloatPrimitive::Floor),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatCeiling:ifFail:",
            "ceiling",
            Primitive::Float(FloatPrimitive::Ceiling),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatRounded:ifFail:",
            "rounded",
            Primitive::Float(FloatPrimitive::Rounded),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatTruncated:ifFail:",
            "truncated",
            Primitive::Float(FloatPrimitive::Truncated),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatNegated:ifFail:",
            "negated",
            Primitive::Float(FloatPrimitive::Negated),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatAbsolute:ifFail:",
            "abs",
            Primitive::Float(FloatPrimitive::Absolute),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatIsNaN:ifFail:",
            "isNaN",
            Primitive::Float(FloatPrimitive::IsNaN),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatIsFinite:ifFail:",
            "isFinite",
            Primitive::Float(FloatPrimitive::IsFinite),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatIsInfinite:ifFail:",
            "isInfinite",
            Primitive::Float(FloatPrimitive::IsInfinite),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "floatAsInteger:ifFail:",
            "asInteger",
            Primitive::Float(FloatPrimitive::AsInteger),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "fractionNumerator:ifFail:",
        "numerator",
        Primitive::Fraction(FractionPrimitive::Numerator),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "fractionDenominator:ifFail:",
        "denominator",
        Primitive::Fraction(FractionPrimitive::Denominator),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "fractionClass:numerator:denominator:ifFail:",
        "numerator:denominator:",
        Primitive::Fraction(FractionPrimitive::Make),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "fractionClass:reducedNumerator:denominator:ifFail:",
        "reducedNumerator:denominator:",
        Primitive::Fraction(FractionPrimitive::MakeReduced),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:lessThan:ifFail:",
        "<",
        Primitive::Number(NumberPrimitive::Less),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:greaterThan:ifFail:",
        ">",
        Primitive::Number(NumberPrimitive::Greater),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:lessOrEqual:ifFail:",
        "<=",
        Primitive::Number(NumberPrimitive::LessOrEqual),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:greaterOrEqual:ifFail:",
        ">=",
        Primitive::Number(NumberPrimitive::GreaterOrEqual),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:equals:ifFail:",
        "=",
        Primitive::Number(NumberPrimitive::Equal),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "numberHash:ifFail:",
        "hash",
        Primitive::Number(NumberPrimitive::Hash),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:add:ifFail:",
        "+",
        Primitive::Number(NumberPrimitive::Add),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:subtract:ifFail:",
        "-",
        Primitive::Number(NumberPrimitive::Subtract),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:multiply:ifFail:",
        "*",
        Primitive::Number(NumberPrimitive::Multiply),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    stubbed(
        mirror(
            "number:divide:ifFail:",
            "/",
            Primitive::Number(NumberPrimitive::Divide),
        ),
        RowStub::Float,
    ),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:floorDivide:ifFail:",
        "//",
        Primitive::Number(NumberPrimitive::FloorDivide),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:modulo:ifFail:",
        "\\\\",
        Primitive::Number(NumberPrimitive::Modulo),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:quotient:ifFail:",
        "quo:",
        Primitive::Number(NumberPrimitive::Quotient),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "number:remainder:ifFail:",
        "rem:",
        Primitive::Number(NumberPrimitive::Remainder),
    )),
    // Leaf: reads its operands and allocates at most the number or the String
    // it answers; a decline and every error write nothing
    // (`builtins::numbers`).
    leaf(mirror(
        "numberAsFloat:ifFail:",
        "asFloat",
        Primitive::Number(NumberPrimitive::AsFloat),
    )),
    // Leaf: notes that the program has made a future, in the word machine code
    // reads at each test for one, and declines nothing.
    leaf(mirror(
        "futureMade:ifFail:",
        // Unary: the new future is the row's subject, as the future is
        // `futureState:ifFail:`'s. It never fails, so the selector names
        // what the program sent.
        "computing",
        Primitive::Future(FuturePrimitive::Made),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArrayClass:new:ifFail:",
        "new:",
        Primitive::Bytes(BytePrimitive::Allocate),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArrayClass:fits:ifFail:",
        // It never fails -- it answers a Boolean or declines -- so the
        // selector names the message whose allocation it answers for.
        "new:",
        Primitive::Bytes(BytePrimitive::Fits),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArraySize:ifFail:",
        "size",
        Primitive::Bytes(BytePrimitive::Size),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    stubbed(
        mirror(
            "byteArray:at:ifFail:",
            "at:",
            Primitive::Bytes(BytePrimitive::ElementAt),
        ),
        RowStub::ByteArrayAt,
    ),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    stubbed(
        mirror(
            "byteArray:at:put:ifFail:",
            "at:put:",
            Primitive::Bytes(BytePrimitive::ElementAtPut),
        ),
        RowStub::ByteArrayAtPut,
    ),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:copyFrom:to:ifFail:",
        "copyFrom:to:",
        Primitive::Bytes(BytePrimitive::CopyRange),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:replaceFrom:to:with:startingAt:ifFail:",
        "replaceFrom:to:with:startingAt:",
        Primitive::Bytes(BytePrimitive::Replace),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:concatenate:ifFail:",
        ",",
        Primitive::Bytes(BytePrimitive::Concatenate),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:indexOf:startingAt:ifFail:",
        "indexOf:startingAt:",
        Primitive::Bytes(BytePrimitive::IndexOf),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:lastIndexOf:startingAt:ifFail:",
        "lastIndexOf:startingAt:",
        Primitive::Bytes(BytePrimitive::LastIndexOf),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:startsWith:ifFail:",
        "startsWith:",
        Primitive::Bytes(BytePrimitive::StartsWith),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:endsWith:ifFail:",
        "endsWith:",
        Primitive::Bytes(BytePrimitive::EndsWith),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringAsUtf8:ifFail:",
        "asUtf8",
        Primitive::String(StringPrimitive::AsUtf8),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringClass:fromUtf8:from:to:ifFail:",
        "fromUtf8:from:to:",
        Primitive::String(StringPrimitive::FromUtf8),
    )),
    // Leaf: reads the text and allocates at most what it answers -- a String,
    // an interned Symbol, a ByteArray -- writing no object; a decline and
    // every error write nothing (`builtins::text`).
    leaf(mirror(
        "stringUtf8Size:ifFail:",
        "utf8Size",
        Primitive::String(StringPrimitive::Utf8Size),
    )),
    // Leaf: reads or allocates a ByteArray, and writes its bytes only once
    // every index, range and value is checked, so that a decline and every
    // error write nothing (`builtins::bytes`).
    leaf(mirror(
        "byteArray:at:putCodePoint:ifFail:",
        "at:putCodePoint:",
        Primitive::Bytes(BytePrimitive::WriteCodePoint),
    )),
    // The typed arrays' elements, little-endian at a 1-based element
    // index; `Uint8Array` uses `ByteArray`'s own `at:` and `at:put:`.
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int8ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Int8, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int8ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int8, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int16ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Int16, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int16ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int16, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint16ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint16, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint16ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint16, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int32ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Int32, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int32ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int32, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint32ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint32, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint32ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint32, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int64ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Int64, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int64ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int64, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint64ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint64, false, false, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint64ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint64, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:float32ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(
            ElementKind::Float32,
            false,
            false,
            false,
        )),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:float32ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Float32, false, false, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:float64ElementAt:ifFail:",
        "at:",
        Primitive::Element(ElementAccess::new(
            ElementKind::Float64,
            false,
            false,
            false,
        )),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:float64ElementAt:put:ifFail:",
        "at:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Float64, false, false, true)),
    )),
    // `DataView`'s accessors at a 1-based byte position: a single byte
    // has no order, every wider kind a row for each.
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int8At:ifFail:",
        "int8At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int8, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:int8At:put:ifFail:",
        "int8At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int8, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint8At:ifFail:",
        "uint8At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint8, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:uint8At:put:ifFail:",
        "uint8At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint8, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianInt16At:ifFail:",
        "int16At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int16, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianInt16At:put:ifFail:",
        "int16At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int16, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianUint16At:ifFail:",
        "uint16At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint16, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianUint16At:put:ifFail:",
        "uint16At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint16, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianInt32At:ifFail:",
        "int32At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int32, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianInt32At:put:ifFail:",
        "int32At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int32, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianUint32At:ifFail:",
        "uint32At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint32, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianUint32At:put:ifFail:",
        "uint32At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint32, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianInt64At:ifFail:",
        "int64At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int64, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianInt64At:put:ifFail:",
        "int64At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int64, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianUint64At:ifFail:",
        "uint64At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint64, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianUint64At:put:ifFail:",
        "uint64At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint64, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianFloat32At:ifFail:",
        "float32At:",
        Primitive::Element(ElementAccess::new(ElementKind::Float32, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianFloat32At:put:ifFail:",
        "float32At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Float32, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianFloat64At:ifFail:",
        "float64At:",
        Primitive::Element(ElementAccess::new(ElementKind::Float64, false, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:littleEndianFloat64At:put:ifFail:",
        "float64At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Float64, false, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianInt16At:ifFail:",
        "int16At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int16, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianInt16At:put:ifFail:",
        "int16At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int16, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianUint16At:ifFail:",
        "uint16At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint16, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianUint16At:put:ifFail:",
        "uint16At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint16, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianInt32At:ifFail:",
        "int32At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int32, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianInt32At:put:ifFail:",
        "int32At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int32, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianUint32At:ifFail:",
        "uint32At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint32, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianUint32At:put:ifFail:",
        "uint32At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint32, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianInt64At:ifFail:",
        "int64At:",
        Primitive::Element(ElementAccess::new(ElementKind::Int64, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianInt64At:put:ifFail:",
        "int64At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Int64, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianUint64At:ifFail:",
        "uint64At:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint64, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianUint64At:put:ifFail:",
        "uint64At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Uint64, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianFloat32At:ifFail:",
        "float32At:",
        Primitive::Element(ElementAccess::new(ElementKind::Float32, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianFloat32At:put:ifFail:",
        "float32At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Float32, true, true, true)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianFloat64At:ifFail:",
        "float64At:",
        Primitive::Element(ElementAccess::new(ElementKind::Float64, true, true, false)),
    )),
    // Leaf: reads or writes one element of a ByteArray's bytes once the offset
    // and the element are checked, allocating at most the number it answers
    // (`builtins::elements`).
    leaf(mirror(
        "byteArray:bigEndianFloat64At:put:ifFail:",
        "float64At:put:",
        Primitive::Element(ElementAccess::new(ElementKind::Float64, true, true, true)),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "weakArrayClass:new:ifFail:",
        "new:",
        Primitive::Weak(WeakPrimitive::Allocate),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "weakArraySize:ifFail:",
        "size",
        Primitive::Weak(WeakPrimitive::Size),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "weakArray:at:ifFail:",
        "at:",
        Primitive::Weak(WeakPrimitive::ElementAt),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "weakArray:at:put:ifFail:",
        "at:put:",
        Primitive::Weak(WeakPrimitive::ElementAtPut),
    )),
    // By the loop: the collection it asks for has run before its value goes on
    // (`builtins::weak`'s `collect`).
    by_the_loop(mirror(
        "garbageCollect:ifFail:",
        "garbageCollect",
        Primitive::Weak(WeakPrimitive::Collect),
    )),
    // Reported `isValue`, no kernel selector: a row's arity is its
    // reported selector's and this leaf takes its subject alone. Its one
    // error, the refusal of an instance under construction, names the
    // class and not the selector.
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "objectIsValue:ifFail:",
        "isValue",
        Primitive::Weak(WeakPrimitive::IsValue),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "ephemeronKey:ifFail:",
        "key",
        Primitive::Weak(WeakPrimitive::EphemeronKey),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "ephemeron:key:ifFail:",
        "key:",
        Primitive::Weak(WeakPrimitive::EphemeronSetKey),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "ephemeronValue:ifFail:",
        "value",
        Primitive::Weak(WeakPrimitive::EphemeronValue),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "ephemeron:value:ifFail:",
        "value:",
        Primitive::Weak(WeakPrimitive::EphemeronSetValue),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "ephemeronFinalizer:ifFail:",
        "finalizer",
        Primitive::Weak(WeakPrimitive::EphemeronFinalizer),
    )),
    // Leaf: reads, allocates or stores into a WeakArray or an Ephemeron, a
    // store only once the index or the field is checked, through the write
    // barrier (`builtins::weak`).
    leaf(mirror(
        "ephemeron:finalizer:ifFail:",
        "finalizer:",
        Primitive::Weak(WeakPrimitive::EphemeronSetFinalizer),
    )),
    // Leaves, the reads of classes, mixins and objects down to
    // `reflectionSymbolText:ifFail:`: each declines for a subject of another
    // shape before it allocates, and allocates at most its answer and the one
    // reified mixin there is of a mixin, which runs nothing. Those that answer
    // a list, a name or a source cost what that is long
    // (`builtins::reflection`).
    leaf(mirror(
        "reflectionMixinOf:ifFail:",
        "mixin",
        Primitive::Reflection(ReflectionPrimitive::MixinOf),
    )),
    leaf(mirror(
        "reflectionIsMetaclass:ifFail:",
        "isMeta",
        Primitive::Reflection(ReflectionPrimitive::IsMetaclass),
    )),
    leaf(mirror(
        "reflectionEnclosingObjectOf:ifFail:",
        "enclosingObject",
        Primitive::Reflection(ReflectionPrimitive::EnclosingObjectOf),
    )),
    leaf(mirror(
        "reflectionSlotNamesOf:ifFail:",
        "slots",
        Primitive::Reflection(ReflectionPrimitive::SlotNamesOf),
    )),
    leaf(mirror(
        "reflectionSlotOf:named:ifFail:",
        "getSlot:",
        Primitive::Reflection(ReflectionPrimitive::SlotNamed),
    )),
    leaf(mirror(
        "reflectionMixinName:ifFail:",
        "name",
        Primitive::Reflection(ReflectionPrimitive::MixinName),
    )),
    leaf(mirror(
        "reflectionMixinIsMeta:ifFail:",
        "isMeta",
        Primitive::Reflection(ReflectionPrimitive::MixinIsMeta),
    )),
    leaf(mirror(
        "reflectionMixinEnclosing:ifFail:",
        "enclosingMixin",
        Primitive::Reflection(ReflectionPrimitive::MixinEnclosing),
    )),
    leaf(mirror(
        "reflectionMixinInstanceSide:ifFail:",
        "instanceMixin",
        Primitive::Reflection(ReflectionPrimitive::MixinInstanceSide),
    )),
    leaf(mirror(
        "reflectionMixinClassSide:ifFail:",
        "classMixin",
        Primitive::Reflection(ReflectionPrimitive::MixinClassSide),
    )),
    leaf(mirror(
        "reflectionMixinSlots:ifFail:",
        "slots",
        Primitive::Reflection(ReflectionPrimitive::MixinSlots),
    )),
    leaf(mirror(
        "reflectionMixinMethods:ifFail:",
        "methods",
        Primitive::Reflection(ReflectionPrimitive::MixinMethods),
    )),
    leaf(mirror(
        "reflectionMixinNested:ifFail:",
        "nestedClasses",
        Primitive::Reflection(ReflectionPrimitive::MixinNested),
    )),
    leaf(mirror(
        "reflectionMixinAccess:ifFail:",
        "accessModifier",
        Primitive::Reflection(ReflectionPrimitive::MixinAccess),
    )),
    leaf(mirror(
        "reflectionMixin:methodSource:ifFail:",
        "methodSource:",
        Primitive::Reflection(ReflectionPrimitive::MethodSource),
    )),
    leaf(mirror(
        "reflectionMixinSource:ifFail:",
        "source",
        Primitive::Reflection(ReflectionPrimitive::MixinSource),
    )),
    leaf(mirror(
        "reflectionMixinIsShipped:ifFail:",
        "isShipped",
        Primitive::Reflection(ReflectionPrimitive::MixinIsShipped),
    )),
    leaf(mirror(
        "reflectionObject:identicalTo:ifFail:",
        "==",
        Primitive::Reflection(ReflectionPrimitive::Identical),
    )),
    leaf(mirror(
        "reflectionSymbolText:ifFail:",
        "asString",
        Primitive::Reflection(ReflectionPrimitive::SymbolText),
    )),
    // Reported `forwardIdentityTo:`, no kernel selector: a row's arity is
    // its reported selector's, this leaf takes the subject and one
    // argument, and it raises nothing whose text the selector would name.
    //
    // By the loop: it rewrites every frame's words and ends all optimized code.
    by_the_loop(mirror(
        "elementsOf:forwardIdentityToElementsOf:ifFail:",
        "forwardIdentityTo:",
        Primitive::Reflection(ReflectionPrimitive::ForwardIdentity),
    )),
    // Reported `checkEdit:`, no kernel selector, for the forward's
    // reason: the subject and one argument, and no error raised whose
    // text names it.
    //
    // By the loop: it parses and compiles a module.
    by_the_loop(mirror(
        "reflectionMixin:checkEdit:ifFail:",
        "checkEdit:",
        Primitive::Reflection(ReflectionPrimitive::CheckEdit),
    )),
    // Leaf: reads a class object's name, application, enclosing object or
    // superclass, allocating at most the name's String (`builtins::behavior`).
    leaf(mirror(
        "behaviorLevelEnclosing:ifFail:",
        "levelEnclosingObject",
        Primitive::Behavior(BehaviorPrimitive::LevelEnclosing),
    )),
    // Leaf: unary, the exception the row's subject. With no debugger
    // attached it answers false at once; with one, it reads the
    // exception's class chain and slot, records the stop for the next
    // poll and sets the request bit under the arming lock -- no Newspeak
    // code, no collection, no other activation read, no push
    // (`debugger::exceptions`), so a program pays no exit for it.
    leaf(mirror(
        "exceptionUnhandled:ifFail:",
        "exceptionUnhandled",
        Primitive::Activation(ActivationPrimitive::ExceptionUnhandled),
    )),
    // Standing: it answers the handler of the `on:do:` activation, its
    // argument, which it reads off that activation. The search reads the
    // handler through it, so that reporting the catch costs no send of its
    // own. With a debugger attached the interpreter runs it, whose next
    // safepoint the stop is taken at (`jit::operations`).
    standing(mirror(
        "exceptionCaught:at:ifFail:",
        "exceptionCaughtAt:",
        Primitive::Activation(ActivationPrimitive::ExceptionCaught),
    )),
    // Pushing, as `value`'s rows: it activates the block, with the
    // elements of an Array as its arguments (`builtins::block`).
    pushing(mirror(
        "block:valueWithArguments:ifFail:",
        "valueWithArguments:",
        Primitive::Block(BlockPrimitive::ValueWithArguments),
    )),
    // The install's three rows, reported by no kernel selector, for the
    // forward's reason: the subject, the entries, and the arguments of
    // each, and no error raised whose text names them. By the loop: the first
    // two parse and compile modules, the clause's row then activates a clause
    // body, and the commit changes classes, frees code and forwards the
    // instances it migrated.
    by_the_loop(mirror(
        "reflectionPrepareInstall:ifFail:",
        "prepareInstall",
        Primitive::Reflection(ReflectionPrimitive::PrepareInstall),
    )),
    by_the_loop(mirror(
        "reflectionInstall:evaluateClause:epoch:ifFail:",
        "evaluateClause:epoch:",
        Primitive::Reflection(ReflectionPrimitive::EvaluateClause),
    )),
    by_the_loop(mirror(
        "reflectionInstall:commitEpoch:superclasses:ifFail:",
        "commitEpoch:superclasses:",
        Primitive::Reflection(ReflectionPrimitive::CommitInstall),
    )),
];

const _: () = assert!(MIRROR.len() <= u16::MAX as usize + 1);

/// The primitive of `MIRROR`'s row at `index`. The table holds at most
/// `u16::MAX + 1` rows, which the assertion above keeps.
fn mirror_row(index: usize) -> MirrorPrimitive {
    MirrorPrimitive(
        u16::try_from(index)
            .expect("internal: MIRROR holds at most u16::MAX + 1 rows, as its assertion keeps"),
    )
}

/// The selector and the leaf of every row of `MIRROR`, in the table's
/// order: what a test holds the rows' classes to (`Primitive::effect`).
pub fn mirror_rows() -> impl Iterator<Item = (&'static str, Primitive)> {
    MIRROR.iter().map(|entry| (entry.selector, entry.primitive))
}

/// The row `primitive` names.
pub fn mirror_entry(primitive: MirrorPrimitive) -> &'static MirrorEntry {
    &MIRROR[primitive.index()]
}

/// The row whose mirror selector is `selector`, for the compiler, which
/// binds a recognized mirror send to its row once, at compile time.
pub fn mirror_primitive_named(selector: &str) -> Option<MirrorPrimitive> {
    MIRROR
        .iter()
        .position(|entry| entry.selector == selector)
        .map(mirror_row)
}

/// The VM mirror's method table: one public `MethodEntry::Primitive` per
/// row of `MIRROR`. It is the only method table the bootstrap builds in
/// Rust -- every other builtin's methods are `Kernel.ns`'s.
pub fn mirror_method_table() -> IdentityMap<Symbol, MethodEntry> {
    MIRROR
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            (
                Symbol::intern(entry.selector),
                MethodEntry::Primitive(PrimitiveMethod {
                    primitive: Primitive::Mirror(mirror_row(index)),
                    access: ast::AccessModifier::Public,
                }),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row index past 255 is representable, so the table can grow past
    /// 256 rows.
    #[test]
    fn the_mirror_table_may_pass_256_rows() {
        let row: MirrorPrimitive = MirrorPrimitive(300);
        assert_eq!(row.index(), 300);
    }

    /// `Integer`'s `+` is a `Kernel.ns` method: the leaf it forwards
    /// to is the mirror row named `integer:add:ifFail:`, still the same
    /// `IntegerPrimitive::Add` the family's module executes.
    #[test]
    fn integer_addition_is_its_own_mirror_primitive() {
        let primitive = mirror_primitive_named("integer:add:ifFail:").expect("row exists");
        let entry = mirror_entry(primitive);
        assert_eq!(entry.primitive, Primitive::Integer(IntegerPrimitive::Add));
        assert_eq!(entry.reported, "+");
    }

    /// A transcript write that finds the standard output closed answers a
    /// termination once and drops every later write, so machine code must
    /// hand that termination over: a leaf's would make the interpreter run the
    /// send again, which would be dropped, and the run would go on writing to
    /// nobody.
    #[test]
    fn the_transcript_rows_hand_over_how_they_ended() {
        for selector in ["transcript:show:ifFail:", "transcriptNewLine:ifFail:"] {
            let primitive = mirror_primitive_named(selector).expect("row exists");
            assert_eq!(
                mirror_entry(primitive).machine_call,
                MachineCall::Unwinding,
                "{selector}"
            );
        }
    }
}
