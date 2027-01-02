//! `Expression`/`Statement` -> `Instruction` lowering, register allocation, and
//! the scope stack that maps resolver depths onto runtime frame hops. See
//! `docs/design/compiler.md`'s "Registers" and "Control-flow inlining"
//! sections.
//!
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::rc::Rc;

use ns_syntax::Span;
use ns_syntax::ast::{self, Expression, ExpressionKind, Statement, StatementKind};

use super::capture::{BodyKey, Captured, Captures, Place};
use super::control_flow::{self, InlineForm};
use super::simultaneous;
use crate::builtins::primitive::MirrorPrimitive;
use crate::bytecode::{
    BodyLimit, CallSite, CodeBuilder, CodeKind, CompiledCode, HEADER_REGISTERS, InlinedLifetime,
    Instruction, IntegerOperation, Literal as BytecodeLiteral, Unbuilt,
};
use crate::debugger::metadata::{
    BlockPlace, BlockSendEntry, BodyMetadata, DeclaredVariable, EnclosingVariables, ItemRange,
    MetadataCollector, SendEntry, StatementEntry, TakenBlock, VariableEntry, VariablePlace,
    VectorHolder, declared_variables,
};
use crate::interpreter::literals::{IntegerLiteral, integer_literal};
use crate::number_literal::{NumberLiteral, read_number_literal};
use crate::types::Binding;

/// One entry of the compile-time scope stack. The resolver counts every
/// block literal as one scope; at run time only `Frame` scopes cost a
/// `captured_frame` hop -- an `Inlined` scope (control-flow inlining) has
/// no frame.
///
/// A fallback closure's body adds no scope of its own: it lowers its arm as
/// the `Inlined` block it stands in for, below the scopes the method's own
/// path lowers that arm in, so that whatever body makes a block literal,
/// the literal is lowered in one context
/// (`docs/design/execution.md`, "Fallback blocks").
///
/// An `Inlined` scope names its block by its span: the temporaries such a
/// block declares live in registers of every frame that lowers it inline,
/// set afresh at each evaluation (`r[vm.compiler.inlined-temporaries-fresh]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScopeKind {
    Frame { key: BodyKey },
    Inlined { span: Span },
}

/// Where a body keeps what it can reach: its own locals, the values it was
/// handed when it was created, and its indirection vector
/// (`docs/design/execution.md`, "Converted representation").
pub(crate) struct Layout {
    key: BodyKey,
    argument_count: u16,
    /// What a block of this body's key is handed when it is created, and
    /// where each stands in the order its own registers take them
    /// (`BodyCaptures::copied`). Empty for a root body.
    copied_positions: HashMap<Captured, u16>,
    /// One entry per local, by resolver index; none for a fallback
    /// closure's body, which declares none itself.
    places: Vec<Place>,
    /// The hidden register holding this body's indirection vector, present
    /// only when it has vector variables.
    vector_register: Option<u16>,
    vector_size: u16,
    /// `copied.len()`, which fits a `u16` because `base` does.
    copied_count: u16,
    /// The inlined blocks with temporaries this body lowers, each with a
    /// run of registers of its own after the vector register, in the order
    /// `Captures::inlined_scopes` gives them.
    inlined: Vec<InlinedScope>,
    /// Where each inlined block stands in `inlined`, by its span.
    inlined_positions: HashMap<Span, usize>,
    /// One past this body's last named register: the parameters, the
    /// header's numbers, the copied values, the temporaries, the vector
    /// register and every inlined block's temporaries and vector register.
    /// Everything above is scratch. A layout exists only when this fits a
    /// `u16`, which is what keeps every named register's index below from
    /// overflowing.
    base: u16,
}

/// Where a body keeps the temporaries of an inlined block it lowers: one
/// register per temporary, by its resolver index within the block, and a
/// hidden register for the block's own indirection vector when one of them
/// lives there -- a vector `MakeVector` makes afresh at each evaluation of
/// the block, so that a block made in one evaluation shares nothing with
/// the next (`r[vm.compiler.inlined-temporaries-fresh]`).
#[derive(Debug, Clone)]
struct InlinedScope {
    span: Span,
    first_register: u16,
    places: Vec<Place>,
    vector_register: Option<u16>,
    vector_size: u16,
    /// Whether the block's temporaries are split (`Place::Split`): no
    /// vector at the start of an evaluation, one made where a fallback
    /// path needs it.
    split: bool,
}

/// Where one frame keeps a variable, in that frame's own registers -- the
/// answer before the reading body's own distance from that frame is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Location {
    Register(u16),
    Vector { vector_register: u16, slot: u16 },
}

/// How the body being lowered reaches one variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    Register(u16),
    OuterRegister {
        hops: u16,
        index: u16,
    },
    Vector {
        vector: VectorAccess,
        slot: u16,
    },
    /// A split temporary in the copy of its block's code past a split
    /// (`r[vm.compiler.inlined-temporaries-split]`): it lives in `slot` of
    /// the vector in `vector_register`, and a read loads it into
    /// `register`, its register on the Boolean paths, so that both copies
    /// leave a read's value in the same register and allocate alike.
    Split {
        register: u16,
        vector_register: u16,
        slot: u16,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VectorAccess {
    Register(u16),
    Outer { hops: u16, index: u16 },
}

/// What a nested `Lowerer` inherits from the one that creates it: the scope
/// stack and the frames around it.
#[derive(Default)]
pub(crate) struct Enclosing {
    pub(crate) scopes: Vec<ScopeKind>,
    /// The nearest enclosing frame that runs no fallback closure's body: the
    /// one a real block's copied values come from, and whose registers a
    /// fallback closure reaches by reference.
    pub(crate) frame: Option<Rc<EnclosingFrame>>,
    /// Where the stopped frame keeps each variable an evaluated expression
    /// names (`Binding::FrameVariable`), by the binding's index; `None`
    /// outside an evaluation (`super::evaluation`).
    pub(crate) frame_variables: Option<Rc<[VariablePlace]>>,
}

/// A frame around a block being lowered, each naming the next one out: what
/// its body keeps where, shared by every block literal lowered in it, so
/// that a literal costs one of these and copies no table. At most as many as
/// blocks nest, which the parser bounds.
pub(crate) struct EnclosingFrame {
    layout: Rc<Layout>,
    /// The frame's body's table of the registers nothing but their
    /// initialization writes (`Lowerer::read_only_locals`), which a write
    /// through a frame hop is checked against.
    read_only_locals: Rc<[bool]>,
    /// The frame's variables by resolver index, which the debugger's
    /// metadata lists for the blocks in it; empty when none is collected.
    names: Rc<[DeclaredVariable]>,
    /// The inlined blocks with temporaries around the block literal in this
    /// frame, innermost first; empty when no metadata is collected.
    around: Option<Rc<InlinedAround>>,
    outer: Option<Rc<EnclosingFrame>>,
}

impl EnclosingFrame {
    /// This frame and those around it, innermost first.
    fn outward(&self) -> impl Iterator<Item = &EnclosingFrame> {
        std::iter::successors(Some(self), |frame| frame.outer.as_deref())
    }
}

/// An inlined block with temporaries around a place in a frame, each naming
/// the next one out.
struct InlinedAround {
    block: InlinedNames,
    outer: Option<Rc<InlinedAround>>,
}

/// One code family being lowered: what every body of it shares.
pub(crate) struct Family {
    /// The capture analysis (`compiler/capture.rs`).
    pub(crate) captures: Rc<Captures>,
    literals: RefCell<LoweredLiterals>,
}

/// The bodies of the block literals of a family lowered so far, by the
/// literal's span: one a literal, however many bodies make it. A
/// conditional nested in the arm of another is lowered by the frame that
/// inlines both and by the fallback closure of the outer one, and each of
/// them makes the blocks in it; both hand a block the same values and reach
/// the same frame, so one body serves them, and its call sites are numbered
/// once (`docs/design/execution.md`, "Fallback blocks").
#[derive(Default)]
struct LoweredLiterals {
    by_span: HashMap<Span, Rc<CompiledCode>>,
    /// Per fallback closure's body that copies any, the registers of the
    /// frame it stands in for whose values the blocks made in it are handed
    /// (`Lowerer::copied_through`).
    copied_through: HashMap<Span, Rc<[u16]>>,
    /// The literals in the order they were finished: what a body past a
    /// compiler limit lowered is dropped with it, since the family's
    /// numbering goes back to where that body began
    /// (`Lowerer::finish`).
    order: Vec<Span>,
}

impl Family {
    pub(crate) fn new(captures: Captures) -> Family {
        Family {
            captures: Rc::new(captures),
            literals: RefCell::default(),
        }
    }

    /// The body of the literal `span`, if a body of the family made it
    /// already.
    fn lowered(&self, span: Span) -> Option<Rc<CompiledCode>> {
        self.literals.borrow().by_span.get(&span).cloned()
    }

    fn keep(&self, span: Span, code: &Rc<CompiledCode>) {
        let mut literals = self.literals.borrow_mut();
        let earlier = literals.by_span.insert(span, Rc::clone(code));
        debug_assert!(
            earlier.is_none(),
            "internal: a block literal lowered twice in its family"
        );
        literals.order.push(span);
    }

    /// The registers of the frame the fallback closure's body of `span`
    /// stands in for whose values blocks made in it are handed; `None` for
    /// none.
    fn copied_through(&self, span: Span) -> Option<Rc<[u16]>> {
        self.literals.borrow().copied_through.get(&span).cloned()
    }

    fn keep_copied_through(&self, span: Span, registers: &BTreeSet<u16>) {
        if !registers.is_empty() {
            let registers = registers.iter().copied().collect();
            self.literals
                .borrow_mut()
                .copied_through
                .insert(span, registers);
        }
    }

    /// How many literals are lowered: what `forget_since` takes.
    fn lowered_count(&self) -> usize {
        self.literals.borrow().order.len()
    }

    /// Drops every literal lowered since there were `count`, with the
    /// tables `collector` recorded for it.
    fn forget_since(&self, count: usize, collector: Option<&MetadataCollector>) {
        let mut literals = self.literals.borrow_mut();
        let dropped = literals.order.split_off(count);
        for span in dropped {
            literals.copied_through.remove(&span);
            if let (Some(code), Some(collector)) = (literals.by_span.remove(&span), collector) {
                collector.forget(&code);
            }
        }
    }
}

/// How much work the lowering did, for the tests that hold it to growing
/// with the source and no faster: an expression lowered, a value handed to
/// a block, an entry of a body's layout made, a name listed. Counted in a
/// test build only.
#[cfg(test)]
pub(crate) mod steps {
    use std::cell::Cell;

    thread_local! {
        static TAKEN: Cell<u64> = const { Cell::new(0) };
    }

    pub(crate) fn take(count: usize) {
        TAKEN.set(TAKEN.get() + count as u64);
    }

    /// The steps `run` takes, and what it answers.
    pub(crate) fn during<T>(run: impl FnOnce() -> T) -> (u64, T) {
        let before = TAKEN.get();
        let answer = run();
        (TAKEN.get() - before, answer)
    }
}

/// Counts `count` steps of the lowering in a test build (`steps`).
#[inline(always)]
pub(super) fn take_steps(count: usize) {
    #[cfg(test)]
    steps::take(count);
    #[cfg(not(test))]
    let _ = count;
}

/// What a `Lowerer` that collects the debugger's metadata is handed: the
/// collector its body's tables go to, and the names of the body's
/// parameters, which its temporaries' names follow in its variable table
/// (`docs/design/debugger.md`, decision 13).
pub(crate) struct Collecting<'a> {
    pub(crate) collector: &'a MetadataCollector,
    pub(crate) parameters: Vec<crate::Symbol>,
}

/// The temporaries an inlined block declares, as the debugger's metadata
/// names them, by the block's span, and whether its frame evaluates it at
/// most once per activation: in none of the frame's inlined loops, and as
/// no loop's condition or body (`VariableEntry::once`).
#[derive(Clone)]
pub(crate) struct InlinedNames {
    span: Span,
    names: Rc<[DeclaredVariable]>,
    once: bool,
}

/// The tables a collecting `Lowerer` builds as it lowers its body.
struct Collected {
    /// The body's own variables by resolver index: its parameters, then
    /// its temporaries.
    names: Rc<[DeclaredVariable]>,
    statements: Vec<StatementEntry>,
    sends: Vec<SendEntry>,
    block_sends: Vec<BlockSendEntry>,
    /// The index of the `MakeClosure` each block literal the body made a
    /// closure of was made by, by the literal's span.
    closures: Vec<(Span, u32)>,
    /// The `MakeClosure`s of fallback closures in whose bodies blocks are
    /// handed values of this frame's registers, with those registers
    /// (`Lowerer::copied_through`).
    copied_through: Vec<(u32, Rc<[u16]>)>,
    /// Each inlined block with temporaries the body lowered, the
    /// instructions over which its temporaries are in scope, and whether
    /// those are a split block's second copy, where its split temporaries
    /// live in its vector.
    inlined: Vec<(InlinedNames, Range<u32>, bool)>,
    /// The inlined blocks with temporaries around what is being lowered
    /// right now, innermost first: what a block made here sees around it.
    /// In a fallback closure's body those around its arm in the frame it
    /// stands in for are among them, though that body lowers none of them.
    open_inlined: Option<Rc<InlinedAround>>,
}

impl Layout {
    /// The layout of a converted body: the parameters, then the header's
    /// numbers (`HEADER_REGISTERS`), then the copied values, then the
    /// temporaries, and one hidden register after them holds the
    /// indirection vector when the body has one. `None` when its named
    /// registers do not fit a `u16`: the body is past the register
    /// ceiling.
    fn converted(
        key: BodyKey,
        argument_count: u16,
        temporary_count: u16,
        captures: &Captures,
    ) -> Option<Self> {
        let body = captures.body(key);
        let copied_count = u16::try_from(body.copied.len()).ok()?;
        take_steps(body.copied.len() + body.places.len());
        let below_vector = argument_count
            .checked_add(HEADER_REGISTERS)?
            .checked_add(copied_count)?
            .checked_add(temporary_count)?;
        let (vector_register, below_inlined) = if body.vector_size > 0 {
            (Some(below_vector), below_vector.checked_add(1)?)
        } else {
            (None, below_vector)
        };
        let (inlined, base) = Self::inlined_scopes(key, below_inlined, captures)?;
        Some(Layout {
            key,
            argument_count,
            copied_positions: body.copied.iter().copied().zip(0..).collect(),
            places: body.places.clone(),
            vector_register,
            vector_size: body.vector_size,
            copied_count,
            inlined_positions: inlined
                .iter()
                .enumerate()
                .map(|(position, scope)| (scope.span, position))
                .collect(),
            inlined,
            base,
        })
    }

    /// The registers of the inlined blocks with temporaries `key` lowers,
    /// from `first` on, and the base past them; `None` when they do not fit
    /// a `u16`.
    ///
    /// A fallback closure's body lowers its own arm unsplit, the arm's
    /// split temporaries in a vector it makes with its first instruction:
    /// the body runs only once the conditional's receiver was no Boolean,
    /// so there is no path without a closure for the split to save, and a
    /// frame that is restarted finds the vector the blocks of its first run
    /// hold, as a real block's does (`unwind::restart_frame`). What the
    /// closures in the arm are handed is the vector either way.
    fn inlined_scopes(
        key: BodyKey,
        first: u16,
        captures: &Captures,
    ) -> Option<(Vec<InlinedScope>, u16)> {
        let mut next = first;
        let mut scopes = Vec::new();
        for span in captures.inlined_scopes(key) {
            let body = captures.body(BodyKey::Inlined(*span));
            take_steps(1 + body.places.len());
            let first_register = next;
            next = next.checked_add(u16::try_from(body.places.len()).ok()?)?;
            let vector_register = if body.vector_size > 0 {
                let register = next;
                next = next.checked_add(1)?;
                Some(register)
            } else {
                None
            };
            let mut places = body.places.clone();
            if key == BodyKey::Block(*span) {
                for place in &mut places {
                    if let Place::Split(slot) = *place {
                        *place = Place::Vector(slot);
                    }
                }
            }
            scopes.push(InlinedScope {
                span: *span,
                first_register,
                split: places.iter().any(|place| matches!(place, Place::Split(_))),
                places,
                vector_register,
                vector_size: body.vector_size,
            });
        }
        Some((scopes, next))
    }

    /// The registers this body keeps the temporaries of the inlined block
    /// `span` in, when it lowers that block.
    fn inlined_scope(&self, span: Span) -> Option<&InlinedScope> {
        self.inlined_positions
            .get(&span)
            .map(|position| &self.inlined[*position])
    }

    /// Where a frame with this layout keeps the temporary at `index` of the
    /// inlined block `span`, if it holds it at all: in its own registers
    /// when it lowers the block, or in the copy or the vector it was handed
    /// when it was made.
    fn inlined_location(&self, span: Span, index: u16, captures: &Captures) -> Option<Location> {
        if let Some(scope) = self.inlined_scope(span) {
            return Some(scope.location(index));
        }
        let body = BodyKey::Inlined(span);
        match captures.body(body).places[usize::from(index)].slot() {
            None => {
                let entry = Captured::Variable { body, index };
                self.copied_positions
                    .contains_key(&entry)
                    .then(|| Location::Register(self.register_holding(entry)))
            }
            // A split temporary is handed only as its vector.
            Some(slot) => {
                let entry = Captured::Vector { body };
                self.copied_positions
                    .contains_key(&entry)
                    .then(|| Location::Vector {
                        vector_register: self.register_holding(entry),
                        slot,
                    })
            }
        }
    }

    /// Whether a frame with this layout holds `entry`: a variable or a
    /// vector of its own, one of an inlined block it lowers, or one it was
    /// handed.
    fn holds(&self, entry: Captured) -> bool {
        let own = match entry.declaring() {
            BodyKey::Inlined(span) => self.inlined_scope(span).is_some(),
            body => body == self.key,
        };
        own || self.copied_positions.contains_key(&entry)
    }

    /// The layout a body past the register ceiling is given, since it is
    /// never laid out: no register at all. Nothing is lowered against it
    /// (`Lowerer::too_large`).
    fn past_the_ceiling(key: BodyKey) -> Self {
        Layout {
            key,
            argument_count: 0,
            copied_positions: HashMap::new(),
            places: Vec::new(),
            vector_register: None,
            vector_size: 0,
            copied_count: 0,
            inlined: Vec::new(),
            inlined_positions: HashMap::new(),
            base: 0,
        }
    }

    /// The register a local of *this* body sits in: the header's numbers
    /// and the copied values sit between the parameters and the
    /// temporaries, so every temporary is pushed up by their count. Below
    /// `base`, so it fits.
    fn local_register(&self, index: u16) -> u16 {
        if index < self.argument_count {
            index
        } else {
            index
                .checked_add(HEADER_REGISTERS)
                .and_then(|register| register.checked_add(self.copied_count))
                .expect("internal: a local's register past the body's base")
        }
    }

    /// The register of a frame with this layout that holds `entry` -- its own
    /// local or vector when `entry` names this body, and otherwise the copied
    /// register it was handed when it was created.
    fn register_holding(&self, entry: Captured) -> u16 {
        let lowered = |body: BodyKey| match body {
            BodyKey::Inlined(span) => self.inlined_scope(span),
            BodyKey::Root | BodyKey::Block(_) => None,
        };
        match entry {
            Captured::Variable { body, index } if body == self.key => self.local_register(index),
            Captured::Vector { body } if body == self.key => self
                .vector_register
                .expect("internal: a vector variable in a body with no vector"),
            Captured::Variable { body, index } if lowered(body).is_some() => {
                match lowered(body).map(|scope| scope.location(index)) {
                    Some(Location::Register(register)) => register,
                    _ => panic!("internal: a copied temporary that lives in a vector"),
                }
            }
            Captured::Vector { body } if lowered(body).is_some() => lowered(body)
                .and_then(|scope| scope.vector_register)
                .expect("internal: a vector variable in an inlined block with no vector"),
            _ => {
                let position = self
                    .copied_positions
                    .get(&entry)
                    .expect("internal: a variable the capture analysis did not hand this block");
                super::local_index(
                    usize::from(self.argument_count)
                        + usize::from(HEADER_REGISTERS)
                        + usize::from(*position),
                )
            }
        }
    }

    /// Where a frame with this layout keeps the variable it declares
    /// itself at `index`.
    fn own_location(&self, index: u16) -> Location {
        match self.places[usize::from(index)] {
            Place::Register => Location::Register(self.local_register(index)),
            Place::Split(_) => unreachable!("internal: a frame's own local split"),
            Place::Vector(slot) => Location::Vector {
                vector_register: self
                    .vector_register
                    .expect("internal: a vector variable in a body with no vector"),
                slot,
            },
        }
    }

    /// What a block of this body is handed for its variable at `index`
    /// when it is handed it: the value itself, or the vector it lives in.
    fn captured_entry(&self, index: u16) -> Captured {
        match self.places[usize::from(index)] {
            Place::Register => Captured::Variable {
                body: self.key,
                index,
            },
            Place::Vector(_) => Captured::Vector { body: self.key },
            Place::Split(_) => unreachable!("internal: a frame's own local split"),
        }
    }

    /// Where a frame with this layout keeps the variable `body` declares at
    /// `index`.
    fn locate(&self, body: BodyKey, index: u16, captures: &Captures) -> Location {
        match captures.body(body).places[index as usize] {
            Place::Register => {
                Location::Register(self.register_holding(Captured::Variable { body, index }))
            }
            Place::Split(_) => unreachable!("internal: a frame's own local split"),
            Place::Vector(slot) => Location::Vector {
                vector_register: self.register_holding(Captured::Vector { body }),
                slot,
            },
        }
    }
}

impl InlinedScope {
    /// Where the temporary at `index` lives: its register, or its slot of
    /// the block's vector. A split temporary's register, which holds it
    /// on the Boolean paths (`vectorized_location` says where it lives
    /// past a split).
    fn location(&self, index: u16) -> Location {
        match self.places[usize::from(index)] {
            Place::Register | Place::Split(_) => Location::Register(
                self.first_register
                    .checked_add(index)
                    .expect("internal: an inlined temporary's register past the body's base"),
            ),
            Place::Vector(slot) => Location::Vector {
                vector_register: self
                    .vector_register
                    .expect("internal: a vector variable in an inlined block with no vector"),
                slot,
            },
        }
    }

    /// Where the temporary at `index` lives in the copy of the block's
    /// code a fallback path goes on in, which makes the block's vector:
    /// a split temporary in its slot, every other where `location` says.
    fn vectorized_location(&self, index: u16) -> Location {
        match self.places[usize::from(index)] {
            Place::Split(slot) => Location::Vector {
                vector_register: self
                    .vector_register
                    .expect("internal: a split temporary in an inlined block with no vector"),
                slot,
            },
            Place::Register | Place::Vector(_) => self.location(index),
        }
    }

    /// Each split temporary's register and slot.
    fn split_temporaries(&self) -> Vec<(u16, u16)> {
        (0..self.places.len())
            .filter_map(|index| {
                let index = super::local_index(index);
                match (self.location(index), self.vectorized_location(index)) {
                    (Location::Register(register), Location::Vector { slot, .. })
                        if matches!(self.places[usize::from(index)], Place::Split(_)) =>
                    {
                        Some((register, slot))
                    }
                    _ => None,
                }
            })
            .collect()
    }
}

/// `location`, read from a body `hops` frames below the one that holds it.
fn access_through(hops: u16, location: Location) -> Access {
    match location {
        Location::Register(register) if hops == 0 => Access::Register(register),
        Location::Register(register) => Access::OuterRegister {
            hops,
            index: register,
        },
        Location::Vector {
            vector_register,
            slot,
        } if hops == 0 => Access::Vector {
            vector: VectorAccess::Register(vector_register),
            slot,
        },
        Location::Vector {
            vector_register,
            slot,
        } => Access::Vector {
            vector: VectorAccess::Outer {
                hops,
                index: vector_register,
            },
            slot,
        },
    }
}

/// The runtime `captured_frame` hop count from the innermost scope up to the
/// scope at `position`: the number of `Frame` scopes above it.
fn hops_above(scopes: &[ScopeKind], position: usize) -> u16 {
    let hops = scopes[position + 1..]
        .iter()
        .filter(|scope| matches!(scope, ScopeKind::Frame { .. }))
        .count();
    // One scope per block literal, and the parser refuses nesting past its
    // `MAX_DEPTH` of 128, so a hop count never nears `u16::MAX`.
    u16::try_from(hops).expect("internal: more block nesting than the parser admits")
}

/// Whether anything reads an expression's value once it is computed. A position
/// states it, never infers it; `Lowerer::lower_expression_for` is the one place
/// that acts on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueUse {
    /// An instruction reads the value: a return, `InitializeSlot`, a body's
    /// `ImplicitReturn`, an inlined block's result.
    Read,
    /// Nothing reads the value: every statement but a block's last, every
    /// statement of a method or an initializer (both fall off their end
    /// answering `self`), an inlined loop body's statements, and the last
    /// statement of a block inlined where the inlined form's own value is
    /// discarded.
    Discarded,
}

/// The position in `scopes` (innermost last) of the scope a resolver depth
/// of `depth` names.
fn declaring_scope(scopes: &[ScopeKind], depth: u16) -> (usize, ScopeKind) {
    let position = scopes.len() - 1 - depth as usize;
    (position, scopes[position])
}

pub(crate) struct Lowerer<'a> {
    bindings: &'a Rc<HashMap<Span, Binding>>,
    kind: CodeKind,
    /// Saturated at `u16::MAX`: only a body that is `too_large` meets a
    /// count past it.
    argument_count: u16,
    /// The limit this body passed, if any (`docs/design/compiler.md`,
    /// "Limits"): more registers than a `u16` numbers -- its named
    /// registers do not fit (it is never laid out, and lowers nothing), or
    /// its scratch registers ran past `u16::MAX` (`allocate_scratch`) --,
    /// more than `ARGUMENT_LIMIT` parameters, or an instruction that would
    /// pass `INSTRUCTION_LIMIT` or send more than `ARGUMENT_LIMIT`
    /// arguments (`emit`). The first one met is kept, and from then on
    /// nothing is emitted: `finish` answers `super::body_too_large`, never
    /// a body whose register indices wrapped or that grew past a limit.
    too_large: Option<BodyLimit>,
    /// What every body of the code family shares.
    family: Rc<Family>,
    /// How many literals of the family were lowered when this body was
    /// begun: those past them are dropped with a body past a limit
    /// (`finish`).
    literals_before: usize,
    /// This body's own layout.
    layout: Rc<Layout>,
    /// The nearest enclosing frame that runs no fallback closure's body
    /// (`Enclosing::frame`).
    enclosing: Option<Rc<EnclosingFrame>>,
    /// Whether this body is a fallback closure's: that of an arm of an
    /// inlined conditional, compiled for the real send the conditional falls
    /// back to. It lowers the arm inline as the conditional's frame does,
    /// and reaches the variables of `enclosing` by reference, one frame out
    /// however conditionals nest (`docs/design/execution.md`, "Fallback
    /// blocks").
    stands_in: bool,
    /// Whether the block literals lowered right now become fallback closures:
    /// set while `lower_fallback_send` lowers an inlined form's guard-failure
    /// arm out of the very block literals the common path inlined, which are
    /// the send's arguments.
    blocks_stand_in: bool,
    /// The registers of the frame this body stands in for whose values the
    /// blocks made here, or in a fallback closure made here, are handed:
    /// copies that frame's own `MakeClosure`s do not name, which an
    /// assignment made at a stop would leave stale as it would theirs
    /// (`VariableEntry::copied_by`). Empty for every other body.
    copied_through: BTreeSet<u16>,
    /// The arm a fallback closure's body lowers inline, whose items are the
    /// body's statements (`measure_item`); `None` for every other body.
    arm: Option<Span>,
    /// Innermost last. The last entry is this body's own `Frame` scope --
    /// that of `enclosing` for a fallback closure's body --
    /// with `Inlined` entries pushed above it while an inlined block body
    /// is being lowered.
    scopes: Vec<ScopeKind>,
    code: CodeBuilder,
    base: u16,
    next_scratch: u16,
    max_register: u16,
    statement_index: usize,
    statement_program_counter: Vec<(usize, Range<usize>)>,
    /// Where each item of each inline block was lowered, in every copy,
    /// measured around the item's lowering as `statement_program_counter`
    /// is around a statement's: the metadata oracle's ground truth for an
    /// inline statement's record, handed to the collector that keeps it
    /// (`MetadataCollector::record_item_ranges`). Measured only when
    /// `measuring`.
    item_ranges: Vec<ItemRange>,
    /// Whether this body's collector keeps the inline items' ranges -- the
    /// oracle's alone (`MetadataCollector::keeping_item_ranges`) --, so
    /// that every other compile measures nothing. Decided once here, from
    /// the collector, never from what the lowering collects.
    measuring: bool,
    /// The next send's number within this family (`take_call_site`).
    next_call_site: u32,
    /// The most recent top-level `Statement::Expression`'s value register, for
    /// `finish_body`'s block case and for reading an inlined
    /// block's result.
    last_expression_register: Option<u16>,
    /// For each named local's register (`< base`), whether nothing but its
    /// initialization can write it: every parameter, and every immutable
    /// local slot (§3.6). The resolver binds no assignment to one
    /// (`docs/design/dispatch.md`, "Setter sends"), so an operand read from
    /// one survives anything lowered after it. Shared with the blocks
    /// lowered in this body, whose writes through a frame hop are checked
    /// against it (`EnclosingFrame::read_only_locals`): the
    /// write-through-a-closure case `materialize`'s copy exists to protect
    /// against (`CLAUDE.md`, "An expression's value register must still hold
    /// that value").
    read_only_locals: Rc<[bool]>,
    /// For each named local's register (`< base`), whether a fallback closure
    /// can write it at any later time -- the one way user code a send runs
    /// reaches a register of this activation after closure conversion
    /// (`docs/design/execution.md`, "Fewer protective copies"). That is
    /// exactly the locals an inlinable conditional of
    /// this body assigns (`BodyCaptures::branch_assigned`), because the
    /// fallback closure that conditional builds out of the same block literal
    /// writes them by reference. In a fallback closure's body it is none:
    /// the closures it makes reach the frame it stands in for, never its
    /// own.
    reachable_by_a_fallback_closure: Vec<bool>,
    /// Where this body's debugger metadata goes, when it is collected
    /// (`docs/design/debugger.md`, "Compiling the metadata again"). Every
    /// table is collected on the side: no instruction depends on it.
    collector: Option<&'a MetadataCollector>,
    /// The tables collected so far; `Some` exactly when `collector` is.
    collected: Option<Collected>,
    /// The stopped frame's variable places, for an evaluated expression
    /// and every block in it (`Enclosing::frame_variables`).
    frame_variables: Option<Rc<[VariablePlace]>>,
    /// The inlined blocks with temporaries whose evaluation was lowered but
    /// whose stretch of instructions is not closed yet, innermost last:
    /// the inlined form that lowered each closes it where the evaluation's
    /// value was read (`close_inlined_evaluations`).
    ended_inlined: Vec<OpenEvaluation>,
    /// Each stretch of instructions over which an inlined block's
    /// temporaries live, by the block's span, in the order closed: the
    /// body's `InlinedLifetime`s once `finish` gives them their registers --
    /// its vector register's too, but for a split block's.
    lifetimes: Vec<(Span, Range<u32>)>,
    /// Each stretch over which a split block's vector register lives, by
    /// the block's span: from each fallback path's `MakeVector` to its
    /// jump into the second copy, and the second copy. Nowhere else does
    /// an evaluation hold a vector -- the first copy keeps its
    /// temporaries in registers -- so that one evaluation's vector is dead
    /// all through the next one's first copy, a loop's later turns
    /// included (`r[vm.compiler.inlined-temporaries-split]`).
    vector_lifetimes: Vec<(Span, Range<u32>)>,
    /// The split blocks whose copy past a split is being lowered right
    /// now, outermost first: their split temporaries live in their
    /// vectors here (`r[vm.compiler.inlined-temporaries-split]`).
    vectorized: Vec<Span>,
    /// The split blocks whose first copy is being lowered right now,
    /// innermost last, each with the fallback paths that make its vector
    /// and jump into its second copy.
    split_blocks: Vec<SplitBlock>,
    /// The split blocks whose second copy is being lowered right now and
    /// whose jumps can still land here, outermost first: inside a loop
    /// lowered whole none can, since every jump into a second copy comes
    /// from outside it (`lower_while`).
    resuming: Vec<ResumedCopy>,
    /// The inlined loops of this frame being lowered right now -- a
    /// fragment counted too: a block lowered while any is evaluates more
    /// than once per activation.
    loops_lowered: usize,
}

/// A split block's second copy being lowered (`Lowerer::resuming`): the
/// conditionals its first copy's fallback paths jump in at, and where
/// each one's fallback path starts in this copy, by the conditional's
/// send's span and the split blocks vectorized there, in source order.
/// The labels are this copy's alone, so that the copies of a nested
/// block -- lowered again inside every fragment and loop of this one --
/// can neither drop nor replace a label this copy's jumps land at.
struct ResumedCopy {
    conditionals: Vec<Span>,
    labels: HashMap<(Span, Vec<Span>), u32>,
}

/// A loop `Lowerer::lower_loop` lowered: the register it answers, its
/// head, its back edge, its exit branch and where that lands in its own
/// code, and the blocks it lowered inline.
struct LoweredLoop {
    destination: u16,
    loop_start: u32,
    back_edge: usize,
    exit_jump: Option<usize>,
    exit_label: Option<u32>,
    blocks: Vec<TakenBlock>,
}

/// What `Lowerer::lower_inline_block` lowered: the register of the block's
/// value, `None` where it has none, and whether its last statement returns.
struct InlinedBlock {
    value: Option<u16>,
    returned: bool,
}

/// An evaluation of an inlined block with temporaries whose stretch of
/// instructions is still open (`Lowerer::ended_inlined`): the block's
/// span, and where the evaluation begins to write its temporaries afresh,
/// which its stretch starts at.
struct OpenEvaluation {
    span: Span,
    fresh: u32,
}

/// A split block whose first copy is being lowered
/// (`Lowerer::split_blocks`).
struct SplitBlock {
    span: Span,
    /// The item of the block -- an initializer, a simultaneous
    /// temporary's resolution or a statement, numbered as
    /// `Lowerer::lower_inline_items` numbers them -- being lowered.
    item: usize,
    jumps: Vec<SplitJump>,
}

/// A fallback path's jump into a split block's second copy, patched once
/// that copy is lowered.
struct SplitJump {
    jump: usize,
    /// The conditional's send's span and the split blocks vectorized at
    /// the conditional it lands at: those at this one, and the block.
    conditional: Span,
    mode: Vec<Span>,
    /// The block's item it jumps from, at which the second copy starts at
    /// the latest.
    item: usize,
}

impl<'a> Lowerer<'a> {
    /// The ten parameters are the body's identity (`kind`, `key`), its own
    /// shape (`argument_count`, `temporaries`, none of either for a fallback
    /// closure's body), what every body
    /// of the family shares (`bindings`, `family`), whether it is a
    /// fallback closure's (`stands_in`), what it inherits from its creator
    /// (`enclosing`), where its sends' numbering resumes, and whether it
    /// collects the debugger's metadata (`collecting`).
    #[expect(
        clippy::too_many_arguments,
        reason = "each parameter is a distinct part of a body's identity, shape or inheritance, documented above"
    )]
    pub(crate) fn new(
        kind: CodeKind,
        key: BodyKey,
        argument_count: usize,
        temporaries: &[ast::SlotDeclaration],
        bindings: &'a Rc<HashMap<Span, Binding>>,
        family: Rc<Family>,
        stands_in: bool,
        enclosing: Enclosing,
        first_call_site: u32,
        collecting: Option<Collecting<'a>>,
    ) -> Self {
        let Enclosing {
            mut scopes,
            frame: enclosing,
            frame_variables,
        } = enclosing;
        debug_assert!(
            !stands_in || (argument_count == 0 && temporaries.is_empty() && enclosing.is_some()),
            "internal: a fallback closure's body declares nothing and stands in for a frame"
        );
        let (collector, collected) = match collecting {
            Some(Collecting {
                collector,
                parameters,
            }) => {
                let names = declared_variables(parameters, temporaries);
                let collected = Collected {
                    names,
                    statements: Vec::new(),
                    sends: Vec::new(),
                    block_sends: Vec::new(),
                    closures: Vec::new(),
                    copied_through: Vec::new(),
                    inlined: Vec::new(),
                    open_inlined: enclosing
                        .as_ref()
                        .filter(|_| stands_in)
                        .and_then(|frame| frame.around.clone()),
                };
                (Some(collector), Some(collected))
            }
            None => (None, None),
        };
        if !stands_in {
            scopes.push(ScopeKind::Frame { key });
        }
        let captures = &family.captures;
        // Judged before the capture analysis is asked for the body: it
        // declares no body whose named locals do not fit, and the resolver's
        // indices for its locals past `u16::MAX` name nothing.
        let layout = if super::named_locals_fit(argument_count, temporaries.len()) {
            let argument_count = super::local_index(argument_count);
            let temporary_count = super::local_index(temporaries.len());
            Layout::converted(key, argument_count, temporary_count, captures)
        } else {
            None
        };
        let too_large = match layout {
            None => Some(BodyLimit::Registers),
            Some(_) => super::parameter_limit_passed(argument_count),
        };
        let argument_count = super::saturated_count(argument_count);
        let layout = layout.unwrap_or_else(|| Layout::past_the_ceiling(key));
        // A body past the ceiling has no register table to fill.
        let named_temporaries = if too_large == Some(BodyLimit::Registers) {
            &[][..]
        } else {
            temporaries
        };
        let base = layout.base;
        // Indexed by *register*, not by resolver index. A parameter and an
        // immutable local slot are read-only because nothing but their
        // initialization writes them (§3.6); a copied register because the
        // analysis puts every variable anything writes after capture into a
        // vector; the vector register because only `MakeVector` writes it;
        // and a vector variable's own register because it stays nil. A
        // simultaneous temporary (§6.3.2) is written twice whatever its
        // declaration says: its future, then its value at the clause's end.
        let mut read_only_locals = vec![true; usize::from(base)];
        for (offset, temporary) in named_temporaries.iter().enumerate() {
            let index = super::temporary_index(argument_count, offset);
            let writable = (temporary.mutability != ast::SlotMutability::Immutable
                || temporary.simultaneous)
                && layout.places[index as usize] == Place::Register;
            read_only_locals[layout.local_register(index) as usize] = !writable;
        }
        // An inlined block's temporary likewise, by the mutability the
        // capture analysis recorded for it: its register is written at each
        // evaluation of the block by its initialization, a statement of its
        // own no operand outlives, since nothing outside the block names it.
        for scope in &layout.inlined {
            let mutable = captures.mutable(BodyKey::Inlined(scope.span));
            for (index, place) in scope.places.iter().enumerate() {
                if matches!(place, Place::Register | Place::Split(_)) && mutable[index] {
                    let Location::Register(register) = scope.location(super::local_index(index))
                    else {
                        unreachable!("internal: a register temporary that is no register");
                    };
                    read_only_locals[usize::from(register)] = false;
                }
            }
        }
        // Also indexed by register.
        let mut reachable_by_a_fallback_closure = vec![false; usize::from(base)];
        if too_large != Some(BodyLimit::Registers) {
            // A body past the ceiling was never analysed, and has no
            // register to mark.
            let body = captures.body(key);
            for (index, assigned) in body.branch_assigned.iter().enumerate() {
                // A vector variable's own register stays nil: the fallback
                // closure writes the vector slot instead.
                if *assigned && body.places[index] == Place::Register {
                    let register = layout.local_register(super::local_index(index));
                    reachable_by_a_fallback_closure[register as usize] = true;
                }
            }
        }
        let mut code = CodeBuilder::new();
        // Before the local initializers, which already write through it:
        // `| x ::= 3. |` on a vector variable is a `StoreVector`.
        if let Some(destination) = layout.vector_register {
            code.emit(Instruction::MakeVector {
                destination,
                size: layout.vector_size,
            });
        }
        Lowerer {
            bindings,
            kind,
            argument_count,
            too_large,
            literals_before: family.lowered_count(),
            family,
            layout: Rc::new(layout),
            enclosing,
            stands_in,
            blocks_stand_in: false,
            copied_through: BTreeSet::new(),
            arm: None,
            scopes,
            code,
            base,
            next_scratch: base,
            max_register: base,
            statement_index: 0,
            statement_program_counter: Vec::new(),
            item_ranges: Vec::new(),
            measuring: collector.is_some_and(MetadataCollector::keeps_item_ranges),
            next_call_site: first_call_site,
            last_expression_register: None,
            read_only_locals: read_only_locals.into(),
            reachable_by_a_fallback_closure,
            collector,
            collected,
            frame_variables,
            ended_inlined: Vec::new(),
            lifetimes: Vec::new(),
            vector_lifetimes: Vec::new(),
            vectorized: Vec::new(),
            split_blocks: Vec::new(),
            resuming: Vec::new(),
            loops_lowered: 0,
        }
    }

    /// A scratch register. Checked in every build: past `u16::MAX` it
    /// marks the body too large and answers the last register again, which
    /// `finish` never keeps -- a wrapped index would be silently wrong code.
    fn allocate_scratch(&mut self) -> u16 {
        let register = self.next_scratch;
        match register.checked_add(1) {
            Some(next) => {
                self.next_scratch = next;
                self.max_register = self.max_register.max(next);
            }
            None => self.pass_a_limit(BodyLimit::Registers),
        }
        register
    }

    /// Records that the body passed `limit`, unless it passed one before.
    fn pass_a_limit(&mut self, limit: BodyLimit) {
        if matches!(limit, BodyLimit::Instructions) {
            self.family.captures.note_instruction_limit_passed();
        }
        self.too_large.get_or_insert(limit);
    }

    /// Emits `instruction` and answers its index, unless the body is too
    /// large already or the instruction would make it so
    /// (`super::emitting_passes_a_limit`): then nothing is emitted, and
    /// the index answered names no instruction, which `patch_target`
    /// leaves alone and `finish` never keeps.
    fn emit(&mut self, instruction: Instruction) -> usize {
        super::debug_assert_send_arity(&instruction);
        if self.too_large.is_none() {
            match super::emitting_passes_a_limit(self.code.len(), &instruction) {
                Some(limit) => self.pass_a_limit(limit),
                None => return self.code.emit(instruction),
            }
        }
        self.code.len()
    }

    /// Lowers a body's own statements, then its end (`finish_body`). The
    /// last statement's value is read only when falling off the end answers
    /// it; every other statement's value is discarded.
    pub(crate) fn lower_body(&mut self, statements: &[Statement]) {
        if self.too_large.is_some() {
            return;
        }
        let last_use = if self.answers_last_value() {
            ValueUse::Read
        } else {
            ValueUse::Discarded
        };
        for (index, statement) in statements.iter().enumerate() {
            if self.too_large.is_some() {
                // Nothing more is kept (`finish`): stop lowering.
                return;
            }
            let use_ = if index + 1 == statements.len() {
                last_use
            } else {
                ValueUse::Discarded
            };
            self.lower_statement(statement, use_);
        }
        self.finish_body(statements);
    }

    /// Lowers one of the body's own statements, recording its safepoint range
    /// in `statement_program_counter` and resetting the scratch allocator first
    /// (statements are the safepoint/scratch-liveness boundary).
    fn lower_statement(&mut self, statement: &Statement, use_: ValueUse) {
        self.next_scratch = self.base;
        let start = self.code.len();
        let opened = self.open_statement(statement.span);
        self.lower_statement_inner(statement, use_);
        let end = self.code.len();
        self.statement_program_counter
            .push((self.statement_index, start..end));
        self.statement_index += 1;
        self.close_statement(opened);
    }

    /// Records a statement start of the debugger's metadata at the next
    /// instruction, when it is collected, and answers its position for
    /// `close_statement`. Opened before the statement is lowered, so that
    /// a statement comes before the inlined statements within it.
    fn open_statement(&mut self, span: Span) -> Option<usize> {
        let start = self.here();
        let collected = self.collected.as_mut()?;
        collected.statements.push(StatementEntry {
            instructions: start..start,
            span,
        });
        Some(collected.statements.len() - 1)
    }

    /// Ends the statement start `open_statement` recorded at the next
    /// instruction.
    fn close_statement(&mut self, opened: Option<usize>) {
        let end = self.here();
        if let (Some(position), Some(collected)) = (opened, self.collected.as_mut()) {
            collected.statements[position].instructions.end = end;
        }
    }

    /// An initializer's clauses (`docs/design/object-model.md`,
    /// "Instantiation"), each run on `self` at the level the initializer was
    /// entered at, as the levels between it and the superclass clause's
    /// class stand above it: first §6.1's check of every `<:` clause against
    /// the class it names, the nearest level first (the last clause, one
    /// step up) and the topmost last, before anything runs; then
    /// the superclass clause's message's arguments and the superclass's
    /// initializer with them (§6.3); then, from the lowest level up, each
    /// `<:` clause's message's arguments and its level's own part with them
    /// (§6.2). Every argument is evaluated in the factory's scope, where the
    /// resolver bound the factory's parameters for it.
    ///
    /// `has_body` says whether the declaration adds a level of its own
    /// above the levels its `<:` clauses add, which the levels are then
    /// counted from: the level `<:` clause `k` of `n` adds is `n - k + 1`
    /// steps up, the superclass clause's class `n + 1`. A body-less
    /// declaration's class is the level its last clause adds, one step
    /// lower. The step counts fit a `u16` (`super::superclass_steps`).
    ///
    /// One statement for the checks, one for the superclass and one for
    /// each applied level, each with its own scratch registers: nothing is
    /// live across them.
    ///
    /// Each statement's span in the debugger's metadata is its clause's:
    /// the checks' that of every `<:` clause, and the superclass's, where
    /// the declaration writes no clause, the declaration's name.
    pub(crate) fn lower_instance_initialization_prologue(&mut self, prologue: super::Prologue<'_>) {
        if self.too_large.is_some() {
            return;
        }
        let super::Prologue {
            superclass,
            applied,
            has_body,
            declaration_name,
        } = prologue;
        let own_level = usize::from(has_body);
        let superclass_steps = super::superclass_steps(applied.len(), own_level);
        // The level clause `position` (from 0) adds; below the superclass
        // clause's, so it fits a `u16` too.
        let steps_of = |position: usize| {
            superclass_steps
                - 1
                - u16::try_from(position).expect(
                    "internal: more `<:` clauses than CLAUSE_INDEX_LIMIT reached the compiler",
                )
        };
        if let (Some(first), Some(last)) = (applied.first(), applied.last()) {
            let start = self.code.len();
            let opened = self.open_statement(first.span.merge(last.span));
            for (position, clause) in applied.iter().enumerate().rev() {
                self.emit(Instruction::CheckAppliedClause {
                    steps: steps_of(position),
                    selector: super::clause_selector(Some(clause)),
                });
            }
            self.record_statement(start);
            self.close_statement(opened);
        }
        self.next_scratch = self.base;
        let start = self.code.len();
        let opened = self.open_statement(superclass.map_or(declaration_name, |clause| clause.span));
        let (argument_base, argument_sources) =
            self.lower_arguments(&[], super::clause_arguments(superclass));
        let destination = self.allocate_scratch();
        let call_site = self.take_call_site();
        self.emit(Instruction::InitializeSuperclass {
            steps: superclass_steps,
            selector: super::clause_selector(superclass),
            argument_base,
            argument_sources,
            destination,
            call_site,
        });
        self.record_statement(start);
        self.close_statement(opened);
        for (position, clause) in applied.iter().enumerate() {
            if self.too_large.is_some() {
                // Nothing more is kept (`finish`): stop lowering.
                return;
            }
            self.next_scratch = self.base;
            let start = self.code.len();
            let opened = self.open_statement(clause.span);
            let (argument_base, argument_sources) =
                self.lower_arguments(&[], super::clause_arguments(Some(clause)));
            let destination = self.allocate_scratch();
            let call_site = self.take_call_site();
            self.emit(Instruction::InitializeAppliedLevel {
                steps: steps_of(position),
                argument_base,
                argument_sources,
                destination,
                call_site,
            });
            self.record_statement(start);
            self.close_statement(opened);
        }
    }

    /// The initializer's per-slot statement: the slot's initializer expression,
    /// then `InitializeSlot`, which writes the field directly, never through a
    /// setter send. One `statement_program_counter` entry. `own_index` is the
    /// slot's position among the mixin's own slots (declaration order) -- the
    /// VM turns it into an absolute field index at run time via the executing
    /// activation's slot base (`Heap::activation_slot_base`).
    /// `span` is the slot declaration's, the statement's in the debugger's
    /// metadata.
    pub(crate) fn lower_slot_initializer(
        &mut self,
        initializer: &Expression,
        own_index: u32,
        span: Span,
    ) {
        if self.too_large.is_some() {
            return;
        }
        self.next_scratch = self.base;
        let start = self.code.len();
        let opened = self.open_statement(span);
        let source = self.lower_expression_for(initializer, ValueUse::Read);
        self.emit(Instruction::InitializeSlot { source, own_index });
        self.record_statement(start);
        self.close_statement(opened);
    }

    /// A simultaneous slot's first write (§6.3.2): `block`, its initializer's
    /// future block (`simultaneous::future_block`), made into a closure and
    /// then a future, stored with `InitializeSlotProvisionally`, which skips
    /// a value's slot check -- the clause's end stores the checked value
    /// (`lower_simultaneous_slot_end`). One statement, whose span in the
    /// debugger's metadata is the slot declaration's, `span`.
    pub(crate) fn lower_simultaneous_slot_initializer(
        &mut self,
        block: &Expression,
        own_index: u32,
        span: Span,
    ) {
        if self.too_large.is_some() {
            return;
        }
        self.next_scratch = self.base;
        let start = self.code.len();
        let opened = self.open_statement(span);
        let closure = self.lower_expression_for(block, ValueUse::Read);
        let future = self.allocate_scratch();
        self.emit(Instruction::MakeFuture {
            destination: future,
            closure,
        });
        self.emit(Instruction::InitializeSlotProvisionally {
            source: future,
            own_index,
        });
        self.record_statement(start);
        self.close_statement(opened);
    }

    /// A simultaneous slot's second write, at its clause's end (§6.3.2):
    /// the slot read back without a getter send, which a subclass could
    /// override, resolved, and stored with an ordinary `InitializeSlot`.
    /// `ResolveFuture` runs user code -- the future's `resolve` and its
    /// block -- as a send does, so it counts as one for the value-register
    /// invariant; the only register live across it is this statement's own
    /// scratch register, which no send can write. One statement, whose
    /// span in the debugger's metadata is the slot declaration's, `span`.
    pub(crate) fn lower_simultaneous_slot_end(&mut self, own_index: u32, span: Span) {
        if self.too_large.is_some() {
            return;
        }
        self.next_scratch = self.base;
        let start = self.code.len();
        let opened = self.open_statement(span);
        let register = self.allocate_scratch();
        self.emit(Instruction::LoadOwnSlot {
            destination: register,
            own_index,
        });
        self.emit(Instruction::ResolveFuture {
            destination: register,
            source: register,
        });
        self.emit(Instruction::InitializeSlot {
            source: register,
            own_index,
        });
        self.record_statement(start);
        self.close_statement(opened);
    }

    /// Records the statement that began at instruction `start` and ends
    /// here, and moves on to the next statement index.
    fn record_statement(&mut self, start: usize) {
        let end = self.code.len();
        self.statement_program_counter
            .push((self.statement_index, start..end));
        self.statement_index += 1;
    }

    /// A lazy slot's getter (§6.3.3): `ReturnSlotIfFilled`, which answers
    /// the slot once it holds anything but `nil`, then the initializer, then
    /// `InitializeSlot` -- "the slot's value is set to o (but not by means of
    /// a setter method)" -- then `Return` of the same register, "and o is
    /// returned as the result of the send". Nothing runs between the two
    /// reads of the register, so it needs no protective copy. The
    /// activation's slot base is that of the application it was entered at
    /// (`Heap::activation_slot_base`), the class whose slot this is. The
    /// test precedes the one statement, as a prologue. The statement's span
    /// in the debugger's metadata is the slot declaration's, `span`.
    pub(crate) fn lower_lazy_slot_getter(
        &mut self,
        initializer: &Expression,
        own_index: u32,
        span: Span,
    ) {
        if self.too_large.is_some() {
            return;
        }
        self.next_scratch = self.base;
        self.emit(Instruction::ReturnSlotIfFilled { own_index });
        let start = self.code.len();
        let opened = self.open_statement(span);
        let source = self.lower_expression_for(initializer, ValueUse::Read);
        self.emit(Instruction::InitializeSlot { source, own_index });
        self.emit(Instruction::Return { register: source });
        let end = self.code.len();
        self.statement_program_counter
            .push((self.statement_index, start..end));
        self.statement_index += 1;
        self.close_statement(opened);
    }

    /// Each local slot with an initializer, in declaration order, as one
    /// statement: its expression, then a `StoreLocal` into the slot's own
    /// register, which follows the parameters (§3.6). These are the body's
    /// first statements, so an activation's statement indices run through
    /// its local initializers before its statements, the way an instance
    /// initializer's run through its slot initializers before its
    /// `initExprs`. They leave `last_expression_register` alone: a body's
    /// value is its last *statement's*, and a body with none answers nil.
    ///
    /// A simultaneous clause (§6.3.2) stores each initializer's future
    /// instead -- `MakeFuture` of its future block
    /// (`simultaneous::future_block`) -- and then, at the clause's end, reads
    /// each of those temporaries back and stores it resolved, one statement
    /// apiece, in declaration order.
    pub(crate) fn lower_local_initializers(&mut self, temporaries: &[ast::SlotDeclaration]) {
        if self.too_large.is_some() {
            return;
        }
        for (position, temporary) in temporaries.iter().enumerate() {
            if self.too_large.is_some() {
                // Nothing more is kept (`finish`): stop lowering.
                return;
            }
            let Some(initializer) = &temporary.initializer else {
                continue;
            };
            self.next_scratch = self.base;
            let start = self.code.len();
            let opened = self.open_statement(temporary.span);
            let source = match simultaneous::future_block(temporary) {
                Some(block) => {
                    let closure = self.lower_expression_for(&block, ValueUse::Read);
                    let future = self.allocate_scratch();
                    self.emit(Instruction::MakeFuture {
                        destination: future,
                        closure,
                    });
                    future
                }
                None => self.lower_expression_for(initializer, ValueUse::Read),
            };
            // Through the same `Access` as an assignment: a captured-and-
            // written local's initializer writes its scope's vector, not a
            // register (`docs/design/execution.md`, "Converted representation").
            let access =
                self.resolve_variable(0, super::temporary_index(self.argument_count, position));
            self.emit_store(access, source);
            self.record_statement(start);
            self.close_statement(opened);
        }
        for (position, temporary) in temporaries.iter().enumerate() {
            if self.too_large.is_some() {
                // Nothing more is kept (`finish`): stop lowering.
                return;
            }
            if !temporary.simultaneous || temporary.initializer.is_none() {
                continue;
            }
            self.next_scratch = self.base;
            let start = self.code.len();
            let opened = self.open_statement(temporary.span);
            let access =
                self.resolve_variable(0, super::temporary_index(self.argument_count, position));
            let read = self.emit_read(access, None);
            // `ResolveFuture` runs user code -- the future's `resolve` and
            // its block -- as a send does, but reads its source once, before
            // any of it runs, and takes the answer into a scratch register
            // of its own, as a send takes its callee's: so its source is no
            // operand read after user code, and needs no protective copy,
            // even of a named local a send can write.
            let source = read;
            let resolved = self.allocate_scratch();
            self.emit(Instruction::ResolveFuture {
                destination: resolved,
                source,
            });
            self.check_writable(access);
            self.emit_store(access, resolved);
            self.record_statement(start);
            self.close_statement(opened);
        }
    }

    /// Lowers a statement without touching the allocator or the PC table --
    /// shared by `lower_statement` and `lower_inline_block_body`. `use_` is
    /// what reads an expression statement's value; a `^` that returns reads
    /// its own. Returns the value register for a `Statement::Expression` (or a
    /// discarded initializer `^`), `None` when a return instruction was
    /// emitted.
    fn lower_statement_inner(&mut self, statement: &Statement, use_: ValueUse) -> Option<u16> {
        match &statement.kind {
            StatementKind::Expression(expression) => {
                let register = self.lower_expression_for(expression, use_);
                self.last_expression_register = Some(register);
                Some(register)
            }
            StatementKind::Return(expression) => {
                let make_return = self.return_instruction();
                let use_ = if make_return.is_some() {
                    ValueUse::Read
                } else {
                    use_
                };
                let register = self.lower_expression_for(expression, use_);
                match make_return {
                    Some(make_return) => {
                        self.emit(make_return(register));
                        self.last_expression_register = None;
                        None
                    }
                    None => {
                        self.last_expression_register = Some(register);
                        Some(register)
                    }
                }
            }
        }
    }

    /// What a `^` means here, per code kind: the instruction that returns a
    /// value register. `None` is "evaluate and discard" (a top-level `^` in
    /// `initExprs`, which has no method to return from). Inside an inlined
    /// block (`scopes.last() == Inlined`) an initializer's `^` must instead
    /// raise the same `Signal::Return` a real block would, so it becomes
    /// `NonLocalReturn`.
    fn return_instruction(&self) -> Option<fn(u16) -> Instruction> {
        let inside_inlined = matches!(self.scopes.last(), Some(ScopeKind::Inlined { .. }));
        match (self.kind, inside_inlined) {
            (CodeKind::Method, _) => Some(|register| Instruction::Return { register }),
            (CodeKind::Block, _) => Some(|register| Instruction::NonLocalReturn { register }),
            (CodeKind::Initializer, false) => None,
            (CodeKind::Initializer, true) => {
                Some(|register| Instruction::NonLocalReturn { register })
            }
            // The clause body is a single synthetic `^expression` (the
            // receiver), so its top-level `^` is what hands that value
            // back; a `^` written inside a block of the receiver returns
            // from the clause's own activation, which catches it
            // (`Mutator::catches_return`), exactly as a method's activation
            // would.
            (CodeKind::SuperclassClause, false) => {
                Some(|register| Instruction::Return { register })
            }
            (CodeKind::SuperclassClause, true) => {
                Some(|register| Instruction::NonLocalReturn { register })
            }
        }
    }

    /// Whether a body that falls off its end answers its last statement's
    /// value -- a block, a superclass clause -- rather than `self` -- a
    /// method, an initializer. `finish_body` emits that end, and
    /// `lower_body` reads it to know whether the last statement's value is
    /// read, so the two cannot disagree.
    fn answers_last_value(&self) -> bool {
        match self.kind {
            CodeKind::Block | CodeKind::SuperclassClause => true,
            CodeKind::Method | CodeKind::Initializer => false,
        }
    }

    fn emit_nil(&mut self) -> u16 {
        let destination = self.allocate_scratch();
        self.emit(Instruction::LoadLiteral {
            destination,
            literal: BytecodeLiteral::Nil,
        });
        destination
    }

    /// Appends the body's terminating instruction if `statements` (the body
    /// just lowered) did not already end in one, so `vm::run` never has to
    /// handle "fell off the end". A method returns `self`; an initializer
    /// always returns `self` (its top-level `^` never emits a return); a block
    /// returns its last statement's value, `nil` if it has none; a superclass
    /// clause returns the value of the one expression it is.
    fn finish_body(&mut self, statements: &[Statement]) {
        let ends_in_return = matches!(
            statements.last().map(|statement| &statement.kind),
            Some(StatementKind::Return(_))
        ) && self.kind != CodeKind::Initializer;
        if ends_in_return {
            return;
        }
        let register = if self.answers_last_value() {
            match self.last_expression_register {
                Some(last_register) => last_register,
                None => self.emit_nil(),
            }
        } else {
            let destination = self.allocate_scratch();
            self.emit(Instruction::LoadSelf { destination });
            destination
        };
        self.emit(Instruction::ImplicitReturn { register });
    }

    /// Emits the `MakeClosure` of a block literal, whose body is lowered at
    /// the first maker the family meets and shared by the others
    /// (`LoweredLiterals`). `captured_frame`/`home`/`bindings` are supplied
    /// by the VM at run time (`docs/design/execution.md`, "Activations").
    ///
    /// Never inlined: the nested `Lowerer` it leads to would otherwise widen
    /// `lower_expression_to`'s stack frame, one of the frames the compiler
    /// recurses through along a chain of messages (`CLAUDE.md`, "A chain of
    /// messages is walked link by link"), by its whole size at every link.
    #[inline(never)]
    fn lower_block_literal(&mut self, block: &ast::BlockExpression, into: Option<u16>) -> u16 {
        let code = match self.family.lowered(block.span) {
            Some(code) => {
                #[cfg(test)]
                self.compare_with_a_maker_before(block, &code);
                code
            }
            None => {
                let (code, next_call_site) = self.lower_literal_body(block, self.collector);
                self.next_call_site = next_call_site;
                let code = Rc::new(code);
                self.family.keep(block.span, &code);
                code
            }
        };
        let destination = self.target_register(into);
        let mark = self.next_scratch;
        // A block past a limit is `super::body_too_large`, which takes no
        // copied values, so its creator hands it none -- the capture analysis
        // may not even hold an entry for it.
        let copied: Vec<u16> = if code.copied_count == 0 {
            Vec::new()
        } else {
            let family = Rc::clone(&self.family);
            let entries = &family.captures.body(BodyKey::Block(block.span)).copied;
            take_steps(entries.len());
            entries.iter().map(|entry| self.hand_over(*entry)).collect()
        };
        self.next_scratch = mark;
        let parameters = block
            .parameters
            .iter()
            .map(|parameter| crate::Symbol::intern(&parameter.name.name))
            .collect();
        let parameters = super::parameters_of(parameters, &code);
        let index = self.emit(Instruction::MakeClosure {
            destination,
            parameters: Rc::new(parameters),
            code,
            copied,
        });
        let through = self.family.copied_through(block.span);
        if let (true, Some(through)) = (self.stands_in, &through) {
            self.copied_through.extend(through.iter());
        }
        if let (Some(collected), Ok(index)) = (&mut self.collected, u32::try_from(index)) {
            collected.closures.push((block.span, index));
            if let Some(through) = through.filter(|_| !self.stands_in) {
                collected.copied_through.push((index, through));
            }
        }
        destination
    }

    /// Lowers the literal `block` afresh in this body, a further maker of
    /// `code`, and holds what comes out to `code`, where a test asked for it
    /// (`shared_literals::comparing_makers`): only bodies alike in all but
    /// their call sites' numbers may share one. The literals inside are the
    /// family's, each compared with its own makers where it is made.
    #[cfg(test)]
    fn compare_with_a_maker_before(&self, block: &ast::BlockExpression, code: &CompiledCode) {
        super::shared_literals::compare_once(|| {
            let collector = MetadataCollector::new();
            let collecting = self.collector.map(|_| &collector);
            let (again, _) = self.lower_literal_body(block, collecting);
            super::shared_literals::assert_alike(code, &again);
            if let Some(earlier) = self.collector {
                super::shared_literals::assert_tables_alike(
                    earlier.tables_of(code).as_ref(),
                    collector.take(&again).as_ref(),
                );
            }
        });
    }

    /// The register a block made here is handed `entry` from: this body's
    /// own, or, in a fallback closure's body, which holds only the
    /// temporaries of inlined blocks around it, a scratch register the
    /// value is loaded into from the frame it stands in for. Reading it
    /// there and now is what that frame does where it makes the block
    /// itself: a variable anything writes once a block holds it, or a
    /// conditional's arm writes, is in a vector
    /// (`capture::needs_vector`), so any other has its last value.
    fn hand_over(&mut self, entry: Captured) -> u16 {
        if self.layout.holds(entry) {
            return self.layout.register_holding(entry);
        }
        let index = self
            .stood_in_for()
            .expect("internal: a variable the capture analysis did not hand this block")
            .layout
            .register_holding(entry);
        self.copied_through.insert(index);
        let destination = self.allocate_scratch();
        self.emit(Instruction::LoadOuterLocal {
            destination,
            depth: 1,
            index,
        });
        destination
    }

    /// The frame a fallback closure's body stands in for; `None` for every
    /// other body.
    fn stood_in_for(&self) -> Option<&Rc<EnclosingFrame>> {
        self.enclosing.as_ref().filter(|_| self.stands_in)
    }

    /// Lowers the body of the literal `block` with a nested `Lowerer` that
    /// inherits this one's whole scope stack, its tables recorded with
    /// `collector`, and answers it with the number the family's next call
    /// site takes: the block's sends share the enclosing family's one
    /// counter, so the root and every nested block number densely across the
    /// whole family, never restarting at each `MakeClosure`
    /// (`docs/design/dispatch.md`, "Code families").
    ///
    /// A fallback closure's body lowers `block` as an inlined block of
    /// itself, exactly as the conditional's frame does on its Boolean paths,
    /// in the scopes that frame lowers it in. So a literal nested in it is
    /// handed the same values, and reaches the same frame, whichever of the
    /// two makes it, and has one body. A literal is lowered again, within its
    /// body's own, by the fallback closure of each conditional around it: a
    /// compile's work is at most its source times the depth blocks nest to,
    /// which the parser bounds.
    fn lower_literal_body(
        &self,
        block: &ast::BlockExpression,
        collector: Option<&'a MetadataCollector>,
    ) -> (CompiledCode, u32) {
        let stands_in = self.blocks_stand_in;
        let first_call_site = self.next_call_site;
        // A fallback closure's body is no frame a block in it reaches: such a
        // block has the frame that body stands in for around it, and in that
        // frame the inlined blocks of both.
        let frame = match self.stood_in_for() {
            Some(frame) => EnclosingFrame {
                layout: Rc::clone(&frame.layout),
                read_only_locals: Rc::clone(&frame.read_only_locals),
                names: Rc::clone(&frame.names),
                around: self.open_inlined(),
                outer: frame.outer.clone(),
            },
            None => EnclosingFrame {
                layout: Rc::clone(&self.layout),
                read_only_locals: Rc::clone(&self.read_only_locals),
                names: self
                    .collected
                    .as_ref()
                    .map_or_else(|| Rc::from([]), |collected| Rc::clone(&collected.names)),
                around: self.open_inlined(),
                outer: self.enclosing.clone(),
            },
        };
        let (parameters, temporaries) = if stands_in {
            (&[][..], &[][..])
        } else {
            (&block.parameters[..], &block.body.temporaries[..])
        };
        let collecting = collector.map(|collector| Collecting {
            collector,
            parameters: parameters
                .iter()
                .map(|parameter| crate::Symbol::intern(&parameter.name.name))
                .collect(),
        });
        let mut inner = Lowerer::new(
            CodeKind::Block,
            BodyKey::Block(block.span),
            parameters.len(),
            temporaries,
            self.bindings,
            Rc::clone(&self.family),
            stands_in,
            Enclosing {
                scopes: self.scopes.clone(),
                frame: Some(Rc::new(frame)),
                frame_variables: self.frame_variables.clone(),
            },
            first_call_site,
            collecting,
        );
        if stands_in {
            inner.lower_arm(block);
        } else {
            inner.lower_local_initializers(temporaries);
            inner.lower_body(&block.body.statements);
        }
        // A block past a limit makes no send, and what it lowered is
        // forgotten (`finish`), so the family's numbering resumes where it
        // stood.
        let next_call_site = if inner.too_large.is_some() {
            first_call_site
        } else {
            inner.next_call_site
        };
        self.family
            .keep_copied_through(block.span, &inner.copied_through);
        (inner.finish(block.span), next_call_site)
    }

    /// The inlined blocks with temporaries around what is being lowered, in
    /// the frame a block made here has around it.
    fn open_inlined(&self) -> Option<Rc<InlinedAround>> {
        self.collected
            .as_ref()
            .and_then(|collected| collected.open_inlined.clone())
    }

    /// Lowers a fallback closure's body: its arm as an inlined block, and
    /// the arm's value as what the body answers. Each of the arm's items is
    /// a statement of the body, as a real block's are
    /// (`statement_program_counter`).
    fn lower_arm(&mut self, arm: &ast::BlockExpression) {
        self.arm = Some(arm.span);
        let ended = self.ended_inlined.len();
        let lowered = self.lower_inline_block(arm, ValueUse::Read, None);
        // Where the arm returned, the body ends with that return: the arm is
        // never split here (`Layout::inlined_scopes`), so nothing jumps to
        // its end.
        if lowered.value.is_none() && lowered.returned {
            self.close_inlined_evaluations(ended);
            return;
        }
        let register = match lowered.value {
            Some(register) => register,
            None => self.emit_nil(),
        };
        self.emit(Instruction::ImplicitReturn { register });
        self.close_inlined_evaluations(ended);
    }

    /// Copies `register` into a fresh scratch register when it is one of this
    /// frame's *named*, writable locals and `clobbered` says something lowered
    /// between here and the consuming instruction can write it.
    ///
    /// `lower_expression`'s contract is that the register it returns still
    /// holds that value when its consumer executes -- every consumer defers the
    /// read to instruction-execution time. A named local's register (`< base`)
    /// is live storage, so an operand that has to survive a write to it is
    /// copied out first. A register `>= base` needs no copy: no `Binding` can
    /// name it, so only this body's own instructions ever write it, and the
    /// scratch allocator never reuses a live one. Nor does a read-only local's
    /// (`read_only_locals`): a parameter or an immutable local, which nothing
    /// lowered afterwards can write, because the resolver binds no assignment
    /// to one (§3.6).
    fn materialize(&mut self, register: u16, clobbered: bool) -> u16 {
        if !self.needs_copy(register, clobbered) {
            return register;
        }
        let destination = self.allocate_scratch();
        self.emit(Instruction::Move {
            destination,
            source: register,
        });
        destination
    }

    /// `materialize`, the copy going into `slot`, a send's argument slot,
    /// rather than into a fresh scratch register: the slot is then the
    /// argument's source, and the send copies nothing.
    fn materialize_into(&mut self, register: u16, clobbered: bool, slot: u16) -> u16 {
        if !self.needs_copy(register, clobbered) {
            return register;
        }
        self.emit(Instruction::Move {
            destination: slot,
            source: register,
        });
        slot
    }

    /// Whether `materialize` copies `register`: a writable named local
    /// something lowered before its consumer can write.
    fn needs_copy(&self, register: u16, clobbered: bool) -> bool {
        clobbered && register < self.base && !self.read_only_locals[register as usize]
    }

    /// Lowers one operand of a multi-operand instruction. `rest` is
    /// everything lowered after this operand but before that instruction
    /// executes -- the arguments still to come, for instance.
    fn lower_operand(&mut self, expression: &Expression, rest: &[Expression]) -> u16 {
        let register = self.lower_expression(expression);
        let clobbered = self.clobbered_by(register, rest);
        self.materialize(register, clobbered)
    }

    /// Whether anything in `rest` can write `register`. Only a writable
    /// named local can be clobbered (`materialize`), so nothing else walks
    /// `rest`: a long argument list or tuple of one parameter would
    /// otherwise cost a walk per operand, quadratic.
    fn clobbered_by(&self, register: u16, rest: &[Expression]) -> bool {
        let writable_local = register < self.base && !self.read_only_locals[usize::from(register)];
        writable_local
            && rest
                .iter()
                .any(|later| self.writes_register(later, register, 0))
    }

    /// Lowers `expression` in a position whose caller states whether anything
    /// reads its value.
    ///
    /// This is the other half of `lower_operand`'s rule, and the one place
    /// a copy is skipped because a value is discarded. An assignment through
    /// a setter would otherwise copy a named local's register before handing
    /// it on as its value: the setter send runs user code, which can write
    /// that local through a closure that captured this frame, and it runs
    /// before any consumer reads the value -- even a consumer that is the
    /// very next instruction (`^x:: y`, with a setter that assigns `y`).
    /// Only when nothing reads the value at all is the copy pure overhead.
    ///
    /// Every position that knows its use routes through here and states it:
    /// a body's statements (`lower_body`), a `^`, a slot initializer, an
    /// inlined block's statements, and the inlined forms that pass their own
    /// use on to their blocks. None of them infers it, so a new position
    /// cannot silently be given the cheap form without the property holding.
    fn lower_expression_for(&mut self, expression: &Expression, use_: ValueUse) -> u16 {
        match (use_, &expression.kind) {
            (ValueUse::Discarded, ExpressionKind::Assign { target, value, .. }) => {
                self.lower_assign(target, value, ValueUse::Discarded)
            }
            (ValueUse::Discarded, ExpressionKind::Send(send)) => {
                self.lower_send(send, ValueUse::Discarded, None)
            }
            _ => self.lower_expression(expression),
        }
    }

    /// Whether the user code a send runs can write `register`.
    ///
    /// After closure conversion a converted closure writes no register of
    /// another activation: a captured written variable lives in its scope's
    /// indirection vector, a vector read lands in a scratch register as a
    /// snapshot, and a copied register is read-only. The one exception is a
    /// fallback closure, which writes by reference exactly the locals its
    /// inlinable branch assigns -- and such a closure can be kept and run at
    /// any later time, so any send may be the one that runs it
    /// (`docs/design/execution.md`, "Fewer protective copies").
    ///
    /// A register above `base` is unreachable by name from anywhere, so no
    /// send can write it whatever the body's shape.
    fn a_send_can_write(&self, register: u16) -> bool {
        register < self.base && self.reachable_by_a_fallback_closure[register as usize]
    }

    /// Whether reading `identifier` dispatches -- an implicit-receiver send,
    /// or a `super`-prefixed clause receiver's super send -- rather than
    /// loading a register. Mirrors `lower_identifier_read`, whose `self` case
    /// answers before the binding is consulted; the deferred
    /// unresolved-identifier case is a single register load.
    fn identifier_sends(&self, identifier: &ast::Identifier) -> bool {
        identifier.name != "self"
            && matches!(
                self.bindings.get(&identifier.span),
                Some(Binding::LexicalSend { .. } | Binding::SuperSend)
            )
    }

    /// The register of *this* body a write to `target` lands in, if any.
    ///
    /// `inlined_depth` is how many inlined-block scopes stand between this
    /// body's scope stack and `target`'s own scope: the resolver counts every
    /// block literal as a scope, and `lower_inline_block_body` pushes the
    /// matching `ScopeKind::Inlined` only while it lowers the block, which is
    /// after this question is asked.
    fn assignment_target_register(
        &self,
        target: &ast::Identifier,
        inlined_depth: u16,
    ) -> Option<u16> {
        let (depth, index) = match self.bindings.get(&target.span)? {
            Binding::Local(index) => (0, *index),
            Binding::OuterLocal { depth, index } => (*depth, *index),
            // A frame variable is a register of the stopped frame, never
            // of this body.
            Binding::LexicalSend { .. }
            | Binding::EnclosingObject { .. }
            | Binding::SuperSend
            | Binding::MirrorSend
            | Binding::FrameVariable(_) => return None,
        };
        // A binding to the temporary of an inlined block inside `target`'s
        // expression names that block's own registers, which nothing outside
        // the block reads: no operand lowered before the block is one.
        let depth = depth.checked_sub(inlined_depth)?;
        match self.resolve_variable(depth, index) {
            // A split temporary's register, which a read of it writes past
            // a split, as the first copy writes it: both copies take the
            // same protective copies.
            Access::Register(register) | Access::Split { register, .. } => Some(register),
            // Another frame's register, or a vector slot: neither is a
            // register of this body.
            Access::OuterRegister { .. } | Access::Vector { .. } => None,
        }
    }

    /// The register of a split temporary `identifier` reads, which a read
    /// past a split loads it into (`Access::Split`): asked of both copies
    /// alike, so that they take the same protective copies.
    fn split_register_read(&self, identifier: &ast::Identifier, inlined_depth: u16) -> Option<u16> {
        let (depth, index) = match self.bindings.get(&identifier.span)? {
            Binding::Local(index) => (0, *index),
            Binding::OuterLocal { depth, index } => (*depth, *index),
            _ => return None,
        };
        let depth = depth.checked_sub(inlined_depth)?;
        let ScopeKind::Inlined { span } = declaring_scope(&self.scopes, depth).1 else {
            return None;
        };
        let scope = self.layout.inlined_scope(span)?;
        match (scope.places[usize::from(index)], scope.location(index)) {
            (Place::Split(_), Location::Register(register)) => Some(register),
            _ => None,
        }
    }

    /// Whether lowering `expression` here can emit an instruction that writes
    /// `register`, a register of the body being lowered, before the
    /// instruction that consumes `register` executes.
    ///
    /// Conservative in one direction only: answering `true` costs one `Move`,
    /// answering `false` when a write can happen breaks the value-register
    /// invariant (`CLAUDE.md`, "An expression's value register must still hold
    /// that value when its consumer executes") -- silent wrong output, not a
    /// crash.
    fn writes_register(&self, expression: &Expression, register: u16, inlined_depth: u16) -> bool {
        match &expression.kind {
            // `LoadLiteral` and `MakeClosure` write only their own scratch
            // destination. A block literal that is not inlined runs nothing
            // here, and the body it compiles to writes its own registers.
            ExpressionKind::Literal(_)
            | ExpressionKind::Block(_)
            | ExpressionKind::ObjectLiteral(_) => false,
            // Its `asString` and `,` sends run user code, as its
            // expressions can.
            ExpressionKind::Interpolation(interpolation) => {
                self.a_send_can_write(register)
                    || interpolation
                        .expressions()
                        .any(|inner| self.writes_register(inner, register, inlined_depth))
            }
            ExpressionKind::Identifier(identifier) => {
                (self.identifier_sends(identifier) && self.a_send_can_write(register))
                    || self.split_register_read(identifier, inlined_depth) == Some(register)
            }
            ExpressionKind::Assign { target, value, .. } => {
                self.writes_register(value, register, inlined_depth)
                    || self.assignment_target_register(target, inlined_depth) == Some(register)
                    // A setter send runs user code like any other send.
                    || (self.identifier_sends(target) && self.a_send_can_write(register))
            }
            ExpressionKind::Send(send) => self.send_writes_register(send, register, inlined_depth),
            ExpressionKind::Cascade(cascade) => {
                self.a_send_can_write(register)
                    || self.writes_register(&cascade.receiver, register, inlined_depth)
                    || std::iter::once(&cascade.first)
                        .chain(cascade.rest.iter())
                        .flat_map(|message| message.arguments.iter())
                        .any(|argument| self.writes_register(argument, register, inlined_depth))
            }
            // `MakeArray` itself writes nothing but its destination; its
            // elements can.
            ExpressionKind::DynamicArray { elements, .. } => elements
                .iter()
                .any(|element| self.writes_register(element, register, inlined_depth)),
        }
    }

    /// Mirrors `lower_send` through the shared gate: only an ordinary
    /// explicit-receiver send is offered to `recognize`, and a lexical or
    /// `super` send has no receiver expression to walk. Every send runs user
    /// code, and so does every recognized inlinable form -- through the real
    /// send its guard-failure path makes (`lower_fallback_send`), or, for a
    /// loop, through the handlers the `NonBooleanReceiver` it signals runs
    /// (`emit_signal_non_boolean`).
    ///
    /// An inlined integer leaf is deliberately not named here: its fallback
    /// *is* the ordinary send, over the same registers, so it falls through
    /// to the ordinary-send answer below. Giving it a case of its own would
    /// be a second, weaker answer to the same question.
    fn send_writes_register(&self, send: &ast::Send, register: u16, inlined_depth: u16) -> bool {
        if self.a_send_can_write(register) {
            return true;
        }
        if control_flow::is_ordinary_send(self.bindings, send) {
            // The mirror's failure block is lowered into this body, like an
            // inlined conditional's blocks; its receiver and leaf arguments
            // are lowered as any send's are.
            if let Some((_, block)) = control_flow::recognize_mirror_send(self.bindings, send) {
                let arguments = &send.message.arguments;
                return self.writes_register(&send.receiver, register, inlined_depth)
                    || arguments[..arguments.len() - 1]
                        .iter()
                        .any(|argument| self.writes_register(argument, register, inlined_depth))
                    || self.inlined_blocks_write_register([block], register, inlined_depth);
            }
            if let Some(form) = control_flow::recognize(send) {
                return self.inlined_form_writes_register(send, form, register, inlined_depth);
            }
            if self.writes_register(&send.receiver, register, inlined_depth) {
                return true;
            }
        }
        send.message
            .arguments
            .iter()
            .any(|argument| self.writes_register(argument, register, inlined_depth))
    }

    /// A recognized inlinable form lowers its blocks into this same body, so
    /// an assignment in one of them writes this body's registers directly --
    /// one resolver scope deeper than the form itself.
    fn inlined_form_writes_register(
        &self,
        send: &ast::Send,
        form: InlineForm<'_>,
        register: u16,
        inlined_depth: u16,
    ) -> bool {
        let (receiver, first, second) = match form {
            InlineForm::IfTrueIfFalse(true_block, false_block) => {
                (Some(&send.receiver), Some(true_block), Some(false_block))
            }
            InlineForm::IfTrue(block)
            | InlineForm::IfFalse(block)
            | InlineForm::And(block)
            | InlineForm::Or(block) => (Some(&send.receiver), Some(block), None),
            // The receiver *is* the condition block: `lower_while` lowers no
            // receiver expression of its own.
            InlineForm::WhileTrue { condition, body }
            | InlineForm::WhileFalse { condition, body } => (None, Some(condition), body),
            InlineForm::Repeat { body } => (None, Some(body), None),
        };
        if let Some(receiver) = receiver
            && self.writes_register(receiver, register, inlined_depth)
        {
            return true;
        }
        self.inlined_blocks_write_register(
            [first, second].into_iter().flatten(),
            register,
            inlined_depth,
        )
    }

    /// Whether anything of one of `blocks` lowered inline into this body can
    /// write `register`: asked one resolver scope deeper than the send that
    /// inlines them. That is every item `lower_inline_items` lowers -- the
    /// initializers of the block's temporaries as well as its statements,
    /// since an initializer can assign an enclosing local or read a split
    /// temporary into its register as a statement can. A simultaneous
    /// initializer is lowered as its future's block, a real block that
    /// writes none of this body's registers (`simultaneous::future_block`).
    fn inlined_blocks_write_register<'b>(
        &self,
        blocks: impl IntoIterator<Item = &'b ast::BlockExpression>,
        register: u16,
        inlined_depth: u16,
    ) -> bool {
        blocks.into_iter().any(|block| {
            let initializers = block
                .body
                .temporaries
                .iter()
                .filter(|temporary| !temporary.simultaneous)
                .filter_map(|temporary| temporary.initializer.as_ref());
            let statements = block
                .body
                .statements
                .iter()
                .map(|statement| match &statement.kind {
                    StatementKind::Expression(expression) | StatementKind::Return(expression) => {
                        expression
                    }
                });
            initializers
                .chain(statements)
                .any(|expression| self.writes_register(expression, register, inlined_depth + 1))
        })
    }

    /// Returns the register holding `expression`'s value.
    pub(crate) fn lower_expression(&mut self, expression: &Expression) -> u16 {
        self.lower_expression_to(expression, None)
    }

    /// Lowers a send's argument into `slot`, its argument slot, and answers
    /// the argument's source: `slot` itself when the value was produced
    /// there. A send that is not inlined and an inlined integer leaf write
    /// their `destination` into the slot, an inlined conditional's and an
    /// `and:`/`or:`'s arms each move their value into it, and a literal, `self`, a read of
    /// another frame's local or of a vector, a closure and an array are
    /// loaded into it, so the send copies none of them. A named local
    /// answers its own register, which the send reads in place when the
    /// send's sources are consecutive and otherwise copies into the slot --
    /// or, when an argument after it can write that local, the protective
    /// `Move` into the slot, which the send then reads there. Every other
    /// expression answers the register its value is in -- the result
    /// register of an inlined loop or mirror send, an assignment's value,
    /// a cascade's last send -- which the send
    /// likewise reads in place, or copies into the slot when it cannot.
    ///
    /// Writing the slot this early is sound because the slots were
    /// allocated before any argument was lowered (`lower_arguments`):
    /// whatever the arguments after this one emit lands above all of them,
    /// and nothing but the send reads a slot.
    fn lower_expression_into(
        &mut self,
        expression: &Expression,
        rest: &[Expression],
        slot: u16,
    ) -> u16 {
        let register = self.lower_expression_to(expression, Some(slot));
        let clobbered = self.clobbered_by(register, rest);
        self.materialize_into(register, clobbered, slot)
    }

    /// The register an instruction that produces a value writes: `into`,
    /// the argument slot `lower_expression_into` lowers into, or else a
    /// fresh scratch register.
    fn target_register(&mut self, into: Option<u16>) -> u16 {
        match into {
            Some(slot) => slot,
            None => self.allocate_scratch(),
        }
    }

    /// `lower_expression`, the value produced in `into` where its last
    /// instruction is one that writes a register of its choosing
    /// (`lower_expression_into`); answers the register holding the value.
    fn lower_expression_to(&mut self, expression: &Expression, into: Option<u16>) -> u16 {
        take_steps(1);
        match &expression.kind {
            ExpressionKind::Literal(literal) => {
                let destination = self.target_register(into);
                self.emit(Instruction::LoadLiteral {
                    destination,
                    literal: lower_literal(literal),
                });
                destination
            }
            ExpressionKind::Interpolation(interpolation) => {
                self.lower_interpolation(interpolation, into)
            }
            ExpressionKind::ObjectLiteral(_) => {
                panic!(
                    "internal: `parse` refuses an object literal (`r[syntax.gap.object-literal]`)"
                )
            }
            ExpressionKind::Identifier(id) => self.lower_identifier_read(id, into),
            ExpressionKind::Assign { target, value, .. } => {
                self.lower_assign(target, value, ValueUse::Read)
            }
            ExpressionKind::Send(send) => self.lower_send(send, ValueUse::Read, into),
            ExpressionKind::Cascade(cascade) => self.lower_cascade(cascade),
            ExpressionKind::Block(block) => self.lower_block_literal(block, into),
            ExpressionKind::DynamicArray { elements, .. } => {
                let element_registers: Vec<u16> = (0..elements.len())
                    .map(|index| self.lower_operand(&elements[index], &elements[index + 1..]))
                    .collect();
                let destination = self.target_register(into);
                self.emit(Instruction::MakeArray {
                    destination,
                    element_registers,
                });
                destination
            }
        }
    }

    /// Maps a resolver `Binding::Local`/`OuterLocal` onto the runtime
    /// register file. The one place a binding becomes an access: a variable
    /// a frame declares is reached through this body's layout -- its own
    /// register, the register it was copied into, or its vector register and
    /// a slot -- and from a fallback closure's body through the layout of the
    /// frame it stands in for, one frame out.
    fn resolve_variable(&self, depth: u16, index: u16) -> Access {
        match declaring_scope(&self.scopes, depth).1 {
            ScopeKind::Frame { key } => {
                let (layout, hops) = match self.stood_in_for() {
                    Some(frame) => (&frame.layout, 1),
                    None => (&self.layout, 0),
                };
                access_through(hops, layout.locate(key, index, &self.family.captures))
            }
            ScopeKind::Inlined { span } => self
                .inlined_variable_access(span, index)
                .unwrap_or_else(|| {
                    panic!("internal: no frame holds a temporary of an inlined block")
                }),
        }
    }

    /// How the body being lowered reaches the temporary at `index` of the
    /// inlined block `span`, when it can: in this body's own registers when
    /// it lowers the block, or else in the copy or the vector it was handed
    /// when it was made, as every body between the block and here is
    /// (`capture::Walker::blocks_between`) but a conditional's fallback
    /// closure past a real block, which reaches it through that block, the
    /// frame it stands in for. `None` for a temporary nothing here names.
    fn inlined_variable_access(&self, span: Span, index: u16) -> Option<Access> {
        if self.vectorized.contains(&span)
            && let Some(scope) = self.layout.inlined_scope(span)
            && let (
                Location::Register(register),
                Location::Vector {
                    vector_register,
                    slot,
                },
            ) = (scope.location(index), scope.vectorized_location(index))
        {
            return Some(Access::Split {
                register,
                vector_register,
                slot,
            });
        }
        let captures = &self.family.captures;
        let own = self.layout.inlined_location(span, index, captures);
        if let Some(location) = own {
            return Some(access_through(0, location));
        }
        // Never one of the blocks that frame lowers itself: its register
        // holds whichever evaluation runs now.
        let frame = self.stood_in_for()?;
        if frame.layout.inlined_scope(span).is_some() {
            return None;
        }
        frame
            .layout
            .inlined_location(span, index, captures)
            .map(|location| access_through(1, location))
    }

    /// How the body being lowered reaches the stopped frame's variable at
    /// `index` of an evaluated expression (`Binding::FrameVariable`): the
    /// stopped frame is the evaluation's outer frame, the outermost scope,
    /// so it lies one hop past every frame scope of the evaluation -- and
    /// past the frame a fallback closure's body stands in for, which that
    /// body's own scopes hold no entry above --, and the
    /// variable where the stopped frame reads it lies as many hops further
    /// as that frame's place says (`docs/design/debugger.md`, decision 8).
    fn frame_variable_access(&self, index: u16) -> Access {
        let places = self
            .frame_variables
            .as_ref()
            .expect("internal: a frame variable outside an evaluation");
        let to_stopped = hops_above(&self.scopes, 0) + u16::from(self.stands_in);
        let further = |hops: u16| {
            to_stopped
                .checked_add(hops)
                .expect("internal: a frame variable past u16::MAX hops")
        };
        match places[usize::from(index)] {
            VariablePlace::Register(register) => Access::OuterRegister {
                hops: to_stopped,
                index: register,
            },
            VariablePlace::Outer { hops, register } => Access::OuterRegister {
                hops: further(hops),
                index: register,
            },
            VariablePlace::Vector { vector, slot } => {
                let (hops, register) = match vector {
                    VectorHolder::Register(register) => (to_stopped, register),
                    VectorHolder::Outer { hops, register } => (further(hops), register),
                };
                Access::Vector {
                    vector: VectorAccess::Outer {
                        hops,
                        index: register,
                    },
                    slot,
                }
            }
            VariablePlace::Maker | VariablePlace::Nowhere => {
                unreachable!("internal: an evaluation never reads a variable not available")
            }
        }
    }

    /// Emits whatever `access` needs to leave the variable's value in a
    /// register, and answers that register.
    fn emit_read(&mut self, access: Access, into: Option<u16>) -> u16 {
        match access {
            Access::Register(register) => register,
            Access::OuterRegister { hops, index } => {
                let destination = self.target_register(into);
                self.emit(Instruction::LoadOuterLocal {
                    destination,
                    depth: hops,
                    index,
                });
                destination
            }
            Access::Vector { vector, slot } => {
                let vector = self.emit_vector_register(vector);
                let destination = self.target_register(into);
                self.emit(Instruction::LoadVector {
                    destination,
                    vector,
                    index: slot,
                });
                destination
            }
            // Into the temporary's own register, which the first copy
            // answers: the two copies allocate alike, and a read is what
            // writes the register here, which `writes_register` counts.
            Access::Split {
                register,
                vector_register,
                slot,
            } => {
                self.emit(Instruction::LoadVector {
                    destination: register,
                    vector: vector_register,
                    index: slot,
                });
                register
            }
        }
    }

    /// Emits whatever `access` needs to write `source` into the variable.
    /// The caller checks that a register write is allowed; a vector slot is
    /// writable by construction, since only a variable something writes ever
    /// goes into a vector.
    fn emit_store(&mut self, access: Access, source: u16) {
        match access {
            Access::Register(register) => {
                self.emit(Instruction::StoreLocal {
                    source,
                    slot: register,
                });
            }
            Access::OuterRegister { hops, index } => {
                self.emit(Instruction::StoreOuterLocal {
                    source,
                    depth: hops,
                    index,
                });
            }
            Access::Vector { vector, slot } => {
                let vector = self.emit_vector_register(vector);
                self.emit(Instruction::StoreVector {
                    vector,
                    index: slot,
                    source,
                });
            }
            Access::Split {
                vector_register,
                slot,
                ..
            } => {
                self.emit(Instruction::StoreVector {
                    vector: vector_register,
                    index: slot,
                    source,
                });
            }
        }
    }

    /// The register holding the indirection vector itself: this frame's own
    /// vector register, or -- inside a fallback closure -- a scratch register
    /// the hop to the frame that owns it lands in.
    fn emit_vector_register(&mut self, vector: VectorAccess) -> u16 {
        match vector {
            VectorAccess::Register(register) => register,
            VectorAccess::Outer { hops, index } => {
                let destination = self.allocate_scratch();
                self.emit(Instruction::LoadOuterLocal {
                    destination,
                    depth: hops,
                    index,
                });
                destination
            }
        }
    }

    fn lower_identifier_read(&mut self, id: &ast::Identifier, into: Option<u16>) -> u16 {
        if id.name == "self" {
            let destination = self.target_register(into);
            self.emit(Instruction::LoadSelf { destination });
            return destination;
        }
        match self.bindings.get(&id.span) {
            Some(Binding::Local(slot)) => {
                let access = self.resolve_variable(0, *slot);
                self.emit_read(access, into)
            }
            Some(Binding::OuterLocal { depth, index }) => {
                let access = self.resolve_variable(*depth, *index);
                self.emit_read(access, into)
            }
            Some(Binding::FrameVariable(index)) => {
                let access = self.frame_variable_access(*index);
                self.emit_read(access, into)
            }
            Some(Binding::LexicalSend { depth }) => {
                let depth = *depth;
                let (argument_base, argument_sources) = self.lower_arguments(&[], &[]);
                self.emit_lexical_send(
                    depth,
                    crate::Symbol::intern(&id.name),
                    argument_base,
                    argument_sources,
                    into,
                    SendSpans::identifier(&id.span),
                )
            }
            // The resolver attaches `SuperSend` to a bare identifier in one
            // place: a `super`-prefixed inheritance-clause receiver, `super
            // Foo`. §6.1 evaluates it "as if it occurred inside an instance
            // method" of the enclosing class, so it is the super send of
            // `Foo`, whose lookup starts above the clause activation's
            // `current_class` -- the class that declares the clause.
            Some(Binding::SuperSend) => {
                let (argument_base, argument_sources) = self.lower_arguments(&[], &[]);
                let spans = SendSpans::identifier(&id.span);
                self.emit_send(into, spans, |destination, call_site| {
                    Instruction::SendSuper {
                        selector: crate::Symbol::intern(&id.name),
                        argument_base,
                        argument_sources,
                        destination,
                        call_site,
                    }
                })
            }
            // `MirrorSend` and `EnclosingObject` mark a send, never an
            // identifier.
            //
            // Not a compiler-invariant violation: `resolve_identifier`
            // deliberately records no binding for `super`, and the lexer
            // deliberately does not reserve it, so `^super` is a program the
            // language accepts and rejects at *evaluation* time. A module
            // root's clause receivers, which the resolver leaves unbound for
            // the root rule, land here too and are never run. Compilation
            // cannot raise a `NewspeakError`, so the error is deferred as
            // `UnresolvedIdentifier`: the VM raises `literals`' own error when
            // the instruction executes.
            Some(Binding::MirrorSend | Binding::EnclosingObject { .. }) | None => {
                let destination = self.target_register(into);
                self.emit(Instruction::LoadLiteral {
                    destination,
                    literal: BytecodeLiteral::UnresolvedIdentifier(id.name.clone()),
                });
                destination
            }
        }
    }

    /// Every write into a named local, checked against the table of the
    /// frame that owns the register: this frame's own for a `StoreLocal`,
    /// and the target frame's for a `StoreOuterLocal` -- the
    /// write-through-a-closure case `materialize`'s copy exists to protect
    /// against (`CLAUDE.md`, "An expression's value register must still hold
    /// that value"). A vector slot needs no check: only a variable something
    /// writes is ever put in a vector.
    fn check_writable(&self, access: Access) {
        let read_only = match access {
            Access::Register(register) => self.read_only_locals[register as usize],
            Access::OuterRegister { hops, index } => {
                debug_assert_eq!(hops, 1, "internal: a variable more than one frame out");
                self.stood_in_for()
                    .is_none_or(|frame| frame.read_only_locals[usize::from(index)])
            }
            Access::Vector { .. } | Access::Split { .. } => false,
        };
        debug_assert!(
            !read_only,
            "internal: an assignment bound to a parameter or an immutable local \
             (the resolver passes a setter send by them)"
        );
    }

    /// `use_` is `Discarded` only where nothing reads this assignment's
    /// value -- see `lower_expression_for`, the only caller that passes it.
    fn lower_assign(
        &mut self,
        target: &ast::Identifier,
        value: &Expression,
        use_: ValueUse,
    ) -> u16 {
        if let Some(Binding::LexicalSend { depth }) = self.bindings.get(&target.span) {
            return self.lower_setter_assign(*depth, target, value, use_);
        }
        let value_register = self.lower_expression(value);
        match self.bindings.get(&target.span) {
            Some(Binding::Local(slot)) => {
                let access = self.resolve_variable(0, *slot);
                self.check_writable(access);
                self.emit_store(access, value_register);
            }
            Some(Binding::OuterLocal { depth, index }) => {
                let access = self.resolve_variable(*depth, *index);
                self.check_writable(access);
                self.emit_store(access, value_register);
            }
            // The resolver binds an assignment only to a frame variable
            // that is assignable (`resolver::resolve_evaluation`).
            Some(Binding::FrameVariable(index)) => {
                let access = self.frame_variable_access(*index);
                self.emit_store(access, value_register);
            }
            Some(
                Binding::LexicalSend { .. }
                | Binding::SuperSend
                | Binding::MirrorSend
                | Binding::EnclosingObject { .. },
            )
            | None => panic!(
                "internal: unresolved setter target `{}` (the resolver should have rejected this)",
                target.name
            ),
        }
        // An assignment's own value is `value`'s value
        // (`docs/design/dispatch.md`, "Setter sends") -- already sitting in
        // register `value_register`.
        value_register
    }

    /// An assignment through a setter send: its one argument slot allocated
    /// first and the value lowered into it, as a send's arguments are
    /// (`lower_arguments`), so that a value produced there is not copied.
    /// The register the value is in -- the slot, or the register a named
    /// local or an inlined form left it in -- is the setter's argument and
    /// the assignment's value (`docs/design/dispatch.md`, "Setter sends").
    fn lower_setter_assign(
        &mut self,
        depth: u16,
        target: &ast::Identifier,
        value: &Expression,
        use_: ValueUse,
    ) -> u16 {
        let setter = crate::Symbol::intern(&format!("{}:", target.name));
        let argument_base = self.allocate_argument_slots(&[], 1);
        let value_register = self.lower_expression_to(value, Some(argument_base));
        // A setter send runs user code before anything reads this
        // expression's own value, so a named local's register may no longer
        // hold what was assigned by then -- but only where that code can
        // reach the register at all, which after conversion is a fallback
        // closure's locals alone (`a_send_can_write`). The copy goes into
        // the slot, which is then the setter's argument and the
        // assignment's value. (The `StoreLocal`/`StoreOuterLocal` cases of
        // `lower_assign` need no copy: the only named local a `StoreLocal`
        // can write while `value_register` is live is `value_register`
        // itself -- `t:: t` -- which leaves it unchanged, and a
        // `StoreOuterLocal` writes a different frame.)
        //
        // A value left in a scratch register above the slot -- an inner
        // assignment's (`a:: b:: 4`) -- is read
        // in place by the send, but is dead once it executes: its callee's
        // header goes over every register above the slot
        // (`docs/design/compiler.md`, "Sends"). So it is copied into the
        // slot, which the callee never writes, and the assignment's value
        // is the slot: an inlined form whose arm this is moves its arm's
        // value out after the send, read or not.
        let value_register = if value_register > argument_base {
            self.emit(Instruction::Move {
                destination: argument_base,
                source: value_register,
            });
            argument_base
        } else {
            let clobbered = use_ == ValueUse::Read && self.a_send_can_write(value_register);
            self.materialize_into(value_register, clobbered, argument_base)
        };
        self.emit_lexical_send(
            depth,
            setter,
            argument_base,
            vec![value_register],
            None,
            SendSpans::setter(&target.span, value),
        );
        self.record_taken_blocks(None, std::slice::from_ref(value), false);
        value_register
    }

    /// The next send's number within this family -- or an initializer
    /// invocation's, whose initializer cell is numbered among the sends.
    /// Numbers are handed out in emission order across the root and every
    /// block nested in it, so a family's sends are dense from 0 and none
    /// shares a cache entry (`docs/design/dispatch.md`, "Code families").
    fn take_call_site(&mut self) -> CallSite {
        let number = self.next_call_site;
        self.next_call_site = number
            .checked_add(1)
            .filter(|next| *next < CallSite::UNCACHED.number)
            .expect("internal: more than u32::MAX - 1 sends in one code family");
        CallSite { number }
    }

    /// Emits a send whose value lands in `into`, or else in a fresh
    /// scratch register. `spans` are its receiver's and its selector's in
    /// the debugger's metadata (`record_send`).
    fn emit_send(
        &mut self,
        into: Option<u16>,
        spans: SendSpans<'_>,
        build: impl FnOnce(u16, CallSite) -> Instruction,
    ) -> u16 {
        let destination = self.target_register(into);
        let call_site = self.take_call_site();
        let index = self.emit(build(destination, call_site));
        self.record_send(index, Some(call_site), spans);
        destination
    }

    /// Records the send at instruction `index` in the debugger's metadata,
    /// when it is collected and the send was emitted: `call_site` is
    /// `None` for a `SendMirror`, and `spans` its receiver's -- `None`
    /// where nothing in the source spells one -- and its selector's.
    fn record_send(&mut self, index: usize, call_site: Option<CallSite>, spans: SendSpans<'_>) {
        if index >= self.code.len() {
            // Not emitted: the body is too large, and `finish` keeps none
            // of it.
            return;
        }
        let Some(collected) = self.collected.as_mut() else {
            return;
        };
        collected.sends.push(SendEntry {
            index: u32::try_from(index)
                .expect("internal: a body holds at most INSTRUCTION_LIMIT instructions"),
            call_site,
            receiver: spans.receiver,
            selector: spans.selector.into(),
            call: spans.call,
            parenthesize_receiver: spans.parenthesize_receiver,
            setter: spans.setter,
        });
    }

    /// Records the send just emitted, the last instruction, as one that
    /// takes the block literals among `receiver` and `arguments`, when the
    /// metadata is collected and it takes any: the send runs them as
    /// closures, and the body goes on at the next instruction once it has
    /// answered.
    fn record_taken_blocks(
        &mut self,
        receiver: Option<&Expression>,
        arguments: &[Expression],
        inlined: bool,
    ) {
        if self.collected.is_none() {
            return;
        }
        let spans = taken_block_spans(receiver, arguments);
        let Some(index) = self.here().checked_sub(1) else {
            return;
        };
        let blocks = spans
            .into_iter()
            .filter_map(|span| self.called_block(span, index))
            .collect();
        self.record_block_send(blocks, index + 1, inlined);
    }

    /// The block literal of `span`, run as a closure by the send at
    /// `send`, when the body made a closure of it.
    fn called_block(&self, span: Span, send: u32) -> Option<TakenBlock> {
        let collected = self.collected.as_ref()?;
        let (_, closure) = collected
            .closures
            .iter()
            .rev()
            .find(|(made, _)| *made == span)?;
        Some(TakenBlock {
            span,
            place: BlockPlace::Called {
                send,
                closure: *closure,
            },
        })
    }

    /// Records a send that takes `blocks`, which the body goes on from at
    /// `after` once the send has answered, when the metadata is collected.
    fn record_block_send(&mut self, blocks: Vec<TakenBlock>, after: u32, inlined: bool) {
        if let Some(collected) = self.collected.as_mut()
            && !blocks.is_empty()
        {
            collected.block_sends.push(BlockSendEntry {
                blocks: blocks.into(),
                inlined,
                after,
            });
        }
    }

    fn emit_lexical_send(
        &mut self,
        depth: u16,
        selector: crate::Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        into: Option<u16>,
        spans: SendSpans<'_>,
    ) -> u16 {
        self.emit_send(into, spans, |destination, call_site| {
            Instruction::SendLexical {
                depth,
                selector,
                argument_base,
                argument_sources,
                destination,
                call_site,
            }
        })
    }

    /// An asynchronous send, which ns-next does not build yet, in place of
    /// its send instruction: its receiver and arguments are evaluated, and
    /// then the load of `Unbuilt::AsynchronousSend` raises the error that
    /// names the gap (`docs/spec/language/semantics.md`,
    /// `semantics.gap.actors`). It records no send for the debugger, since
    /// none is made.
    fn load_unbuilt_send(&mut self, selector: crate::Symbol, into: Option<u16>) -> u16 {
        let destination = self.target_register(into);
        self.emit(Instruction::LoadLiteral {
            destination,
            literal: BytecodeLiteral::Unbuilt(Unbuilt::AsynchronousSend(selector)),
        });
        destination
    }

    /// `receiver` is the receiver expression the send's value was lowered
    /// from, whose span the debugger's metadata names.
    pub(crate) fn emit_ordinary_send_with_receiver(
        &mut self,
        receiver_register: u16,
        receiver: &Expression,
        message: &ast::MessageSend,
        into: Option<u16>,
    ) -> u16 {
        let selector = selector_of(message);
        let (argument_base, argument_sources) =
            self.lower_arguments(&[receiver_register], &message.arguments);
        if message.eventual {
            return self.load_unbuilt_send(selector, into);
        }
        let spans = SendSpans::of_send(receiver, message);
        let result = self.emit_send(into, spans, |destination, call_site| {
            Instruction::SendPublic {
                selector,
                receiver_register,
                argument_base,
                argument_sources,
                destination,
                call_site,
            }
        });
        // An inlined form's fallback send is recorded with the form, whose
        // whole lowering a step out of its block leaves.
        if !self.blocks_stand_in {
            self.record_taken_blocks(Some(receiver), &message.arguments, false);
        }
        result
    }

    /// The real send an inlined conditional falls back to when its receiver
    /// is not a Boolean. The closures it builds out of the same block
    /// literals reach this frame's variables by reference: such a closure
    /// can be kept and run long after this statement
    /// (`docs/design/execution.md`, "Fallback blocks").
    fn lower_fallback_send(
        &mut self,
        receiver_register: u16,
        receiver: &Expression,
        message: &ast::MessageSend,
    ) -> u16 {
        let saved = std::mem::replace(&mut self.blocks_stand_in, true);
        let result =
            self.emit_ordinary_send_with_receiver(receiver_register, receiver, message, None);
        self.blocks_stand_in = saved;
        result
    }

    /// A send's `count` contiguous argument slots, allocated at once, after
    /// every scratch register in `receivers` the send also reads -- a
    /// receiver, a mirror send's subject, an inlined operation's operands --
    /// and before any of its arguments is lowered. Answers the first slot;
    /// for no argument, where the first would be.
    ///
    /// The slots are not always the top of what is live at the send:
    /// whatever an argument is evaluated with lands above them, and an
    /// argument the send may copy (`lower_expression_into`) -- the result
    /// register of an inlined loop or mirror send, an assignment's value
    /// or a cascade's last send, unless that is
    /// a named local below the slots -- is read by the send from a register
    /// above them. Every other register above the slots is dead by the time
    /// the send executes (`docs/design/compiler.md`, "Sends").
    fn allocate_argument_slots(&mut self, receivers: &[u16], count: usize) -> u16 {
        let argument_base = self.next_scratch;
        for _ in 0..count {
            self.allocate_scratch();
        }
        debug_assert!(
            argument_base >= self.base,
            "internal: argument slots from r{argument_base} below the first scratch register r{}",
            self.base
        );
        debug_assert!(
            self.too_large.is_some()
                || receivers
                    .iter()
                    .all(|receiver| *receiver < self.base || *receiver < argument_base),
            "internal: argument slots from r{argument_base} not above the send's scratch operands {receivers:?}"
        );
        argument_base
    }

    /// A send's arguments: their slots allocated first
    /// (`allocate_argument_slots`), then each argument lowered into its
    /// slot (`lower_expression_into`), the register it answers recorded as
    /// its source -- every argument is live until the send reads it, so
    /// each has to survive whatever the arguments after it emit, which is
    /// why a named local a later argument can write is copied, into its
    /// slot, as `lower_operand` copies an operand. The send reads its
    /// sources in place when they are consecutive and otherwise copies each
    /// one that is not its slot into it. Answers the first slot and the
    /// sources.
    fn lower_arguments(&mut self, receivers: &[u16], arguments: &[Expression]) -> (u16, Vec<u16>) {
        let argument_base = self.allocate_argument_slots(receivers, arguments.len());
        let argument_sources = (0..arguments.len())
            .map(|index| {
                // Past `u16::MAX` the body is too large and nothing emitted
                // is kept (`finish`), so a saturated slot is never run.
                let offset = u16::try_from(index).unwrap_or(u16::MAX);
                let slot = argument_base.saturating_add(offset);
                self.lower_expression_into(&arguments[index], &arguments[index + 1..], slot)
            })
            .collect();
        (argument_base, argument_sources)
    }

    /// `use_` is what reads the send's value. Only an inlined form passes it
    /// on, to the blocks whose values become its own.
    fn lower_send(&mut self, send: &ast::Send, use_: ValueUse, into: Option<u16>) -> u16 {
        // The inlining gate: only an ordinary explicit-receiver send is ever
        // offered to `recognize` (`docs/design/compiler.md`, "Control-flow
        // inlining"), through the one predicate the capture analysis and the
        // protective-copy walk ask too. Every recognized form still keeps a
        // runtime guard whose failure path is a real virtual send, so
        // inlining stays a pure optimization.
        if !control_flow::is_ordinary_send(self.bindings, send) {
            return self.lower_super_or_lexical_send(send, into);
        }
        if let Some((primitive, block)) = control_flow::recognize_mirror_send(self.bindings, send) {
            return self.lower_mirror_send(send, primitive, block, use_);
        }
        if let Some(form) = control_flow::recognize(send) {
            return match form {
                InlineForm::IfTrueIfFalse(true_block, false_block) => {
                    self.lower_if(send, Some(true_block), Some(false_block), use_, into)
                }
                InlineForm::IfTrue(true_block) => {
                    self.lower_if(send, Some(true_block), None, use_, into)
                }
                InlineForm::IfFalse(false_block) => {
                    self.lower_if(send, None, Some(false_block), use_, into)
                }
                InlineForm::And(block) => self.lower_and_or(send, block, true, use_, into),
                InlineForm::Or(block) => self.lower_and_or(send, block, false, use_, into),
                InlineForm::WhileTrue { condition, body } => {
                    self.lower_while(send.span, Some((condition, true)), body)
                }
                InlineForm::WhileFalse { condition, body } => {
                    self.lower_while(send.span, Some((condition, false)), body)
                }
                InlineForm::Repeat { body } => self.lower_while(send.span, None, Some(body)),
            };
        }
        if let Some(operation) = control_flow::recognize_integer_binary(send) {
            return self.lower_integer_binary(send, operation, into);
        }
        // The receiver is read by the send instruction, so it has to
        // survive its own arguments' lowering.
        let receiver_register = self.lower_operand(&send.receiver, &send.message.arguments);
        self.emit_ordinary_send_with_receiver(
            receiver_register,
            &send.receiver,
            &send.message,
            into,
        )
    }

    /// The sends `is_ordinary_send` rejects: none has a receiver expression,
    /// and none is ever inlined. `outer N` alone is no send at all but the
    /// object `outer N m` would send to, loaded without running any code.
    fn lower_super_or_lexical_send(&mut self, send: &ast::Send, into: Option<u16>) -> u16 {
        let selector = selector_of(&send.message);
        let spans = SendSpans::of_send(&send.receiver, &send.message);
        match self.bindings.get(&send.span) {
            Some(Binding::EnclosingObject { depth }) => {
                let destination = self.target_register(into);
                self.emit(Instruction::LoadEnclosingObject {
                    destination,
                    depth: *depth,
                });
                destination
            }
            Some(Binding::LexicalSend { depth }) => {
                let depth = *depth;
                let (argument_base, argument_sources) =
                    self.lower_arguments(&[], &send.message.arguments);
                if send.message.eventual {
                    return self.load_unbuilt_send(selector, into);
                }
                let result = self.emit_lexical_send(
                    depth,
                    selector,
                    argument_base,
                    argument_sources,
                    into,
                    spans,
                );
                self.record_taken_blocks(None, &send.message.arguments, false);
                result
            }
            binding => {
                debug_assert!(
                    matches!(binding, Some(Binding::SuperSend)),
                    "internal: is_ordinary_send rejected a send that is neither super nor lexical"
                );
                let (argument_base, argument_sources) =
                    self.lower_arguments(&[], &send.message.arguments);
                if send.message.eventual {
                    return self.load_unbuilt_send(selector, into);
                }
                let result = self.emit_send(into, spans, |destination, call_site| {
                    Instruction::SendSuper {
                        selector,
                        argument_base,
                        argument_sources,
                        destination,
                        call_site,
                    }
                });
                self.record_taken_blocks(None, &send.message.arguments, false);
                result
            }
        }
    }

    /// An interpolated string as the sends `r[semantics.interpolation]`
    /// makes it (`plan_interpolation`), lowered as `lower_send` lowers
    /// `'h' , e asString , 't'` written out: the head's String in a scratch
    /// register, then for each part a `,` sent to the String so far, its
    /// one argument slot holding the part -- a text's String, or the
    /// expression's value sent `asString`, its value produced in the slot.
    /// The String so far is a scratch register below the slot, which no
    /// send writes, so it needs no copy; the last `,` answers into `into`.
    fn lower_interpolation(
        &mut self,
        interpolation: &ast::Interpolation,
        into: Option<u16>,
    ) -> u16 {
        let plan = plan_interpolation(interpolation, self.bindings);
        let mut accumulated = self.allocate_scratch();
        self.emit(Instruction::LoadLiteral {
            destination: accumulated,
            literal: BytecodeLiteral::String(plan.head.to_string()),
        });
        let last = plan.parts.len().saturating_sub(1);
        for (index, step) in plan.parts.iter().enumerate() {
            let argument_base = self.allocate_argument_slots(&[accumulated], 1);
            let argument = match step.argument {
                InterpolationArgument::Text(text) => {
                    self.emit(Instruction::LoadLiteral {
                        destination: argument_base,
                        literal: BytecodeLiteral::String(text.to_string()),
                    });
                    argument_base
                }
                InterpolationArgument::Expression {
                    expression,
                    as_string,
                } => {
                    let value = match as_string {
                        AsStringSend::Public => {
                            let receiver_register = self.lower_operand(expression, &[]);
                            let (as_string_base, as_string_sources) =
                                self.lower_arguments(&[receiver_register], &[]);
                            self.emit_send(
                                Some(argument_base),
                                step.as_string_spans(expression),
                                |destination, call_site| Instruction::SendPublic {
                                    selector: as_string_selector(),
                                    receiver_register,
                                    argument_base: as_string_base,
                                    argument_sources: as_string_sources,
                                    destination,
                                    call_site,
                                },
                            )
                        }
                        // `self asString` and `outer N asString` written
                        // out: the receiver is the binding's, and nothing
                        // is evaluated for it.
                        AsStringSend::Lexical { depth } => {
                            let (as_string_base, as_string_sources) =
                                self.lower_arguments(&[], &[]);
                            self.emit_lexical_send(
                                depth,
                                as_string_selector(),
                                as_string_base,
                                as_string_sources,
                                Some(argument_base),
                                step.as_string_spans(expression),
                            )
                        }
                    };
                    // A block literal sent `asString` is taken by the send,
                    // as `[…] asString` written out would be.
                    if !self.blocks_stand_in {
                        self.record_taken_blocks(Some(expression), &[], false);
                    }
                    value
                }
            };
            let destination = if index == last { into } else { None };
            let receiver_register = accumulated;
            accumulated = self.emit_send(
                destination,
                step.concatenation_spans(),
                |destination, call_site| Instruction::SendPublic {
                    selector: concatenation_selector(),
                    receiver_register,
                    argument_base,
                    argument_sources: vec![argument],
                    destination,
                    call_site,
                },
            );
        }
        accumulated
    }

    fn lower_cascade(&mut self, cascade: &ast::Cascade) -> u16 {
        let receiver_register = self.lower_expression(&cascade.receiver);
        // The one receiver register is read again by every message of the
        // cascade, so it has to survive the earlier *sends* too -- the last
        // one reads it as it executes -- and the arguments of every message,
        // not only the first's.
        let clobbered = (!cascade.rest.is_empty() && self.a_send_can_write(receiver_register))
            || std::iter::once(&cascade.first)
                .chain(cascade.rest.iter())
                .flat_map(|message| message.arguments.iter())
                .any(|argument| self.writes_register(argument, receiver_register, 0));
        let receiver_register = self.materialize(receiver_register, clobbered);
        let mut result = self.emit_ordinary_send_with_receiver(
            receiver_register,
            &cascade.receiver,
            &cascade.first,
            None,
        );
        for message in &cascade.rest {
            result = self.emit_ordinary_send_with_receiver(
                receiver_register,
                &cascade.receiver,
                message,
                None,
            );
        }
        result
    }

    /// The index the next emitted instruction will get -- a forward label.
    /// At most `INSTRUCTION_LIMIT`, since `emit` emits nothing past it.
    fn here(&self) -> u32 {
        u32::try_from(self.code.len())
            .expect("internal: a body holds at most INSTRUCTION_LIMIT instructions")
    }

    /// Patches the jump at `instruction_index`. A body too large emits
    /// nothing more, so a jump it did not emit is not patched; its code is
    /// never kept.
    fn patch_target(&mut self, instruction_index: usize, target: u32) {
        if instruction_index < self.code.len() {
            self.code.patch_target(instruction_index, target);
        }
    }

    /// Lowers `block`'s statements directly into the current instruction stream
    /// -- no `MakeClosure`, no new activation. The block's statements are
    /// sub-expressions of the enclosing statement: no
    /// `statement_program_counter` entries, and the scratch allocator resets
    /// only to the watermark at the block's start (never to `base`, which would
    /// clobber the enclosing statement's live registers). Pushes
    /// `ScopeKind::Inlined` so local references inside (and in nested real
    /// blocks) drop one frame hop. Returns the register holding the block's
    /// value (`nil` if it has no statements); `use_` is what reads it, and so
    /// what reads the last statement's value.
    ///
    /// A block's temporaries start afresh at each evaluation
    /// (`begin_inlined_temporaries`). The value answered may be one of them,
    /// which every inlined form reads before anything evaluates the block
    /// again: a conditional and a mirror send move it into their result, a
    /// loop's guard tests it.
    ///
    /// A split block's code is lowered twice when a fallback path inside it
    /// makes its vector: once with its split temporaries in their
    /// registers, which every evaluation starts in, and once more, from
    /// the first of its items such a path jumps from, with them in the
    /// vector, which those paths jump into at their own conditional's
    /// fallback path. Both copies allocate alike, so that every register
    /// holds there what it holds at the jump, and they join where the
    /// evaluation ends -- at `continue_at` for the first copy where the
    /// caller goes on with a jump, a loop body's back edge
    /// (`r[vm.compiler.inlined-temporaries-split]`).
    fn lower_inline_block_body(
        &mut self,
        block: &ast::BlockExpression,
        use_: ValueUse,
        continue_at: Option<u32>,
    ) -> u16 {
        match self.lower_inline_block(block, use_, continue_at).value {
            Some(register) => register,
            None => self.emit_nil(),
        }
    }

    /// `lower_inline_block_body`, answering `None` where the block has no
    /// value instead of a nil.
    fn lower_inline_block(
        &mut self,
        block: &ast::BlockExpression,
        use_: ValueUse,
        continue_at: Option<u32>,
    ) -> InlinedBlock {
        debug_assert!(
            block.parameters.is_empty(),
            "internal: the inlining gate admits only parameterless blocks"
        );
        self.scopes.push(ScopeKind::Inlined { span: block.span });
        let mark = self.next_scratch;
        let scope = (!block.body.temporaries.is_empty()).then(|| {
            self.layout
                .inlined_scope(block.span)
                .cloned()
                .expect("internal: an inlined block with temporaries the layout did not lay out")
        });
        let fresh = self.here();
        let start = scope
            .as_ref()
            .map(|scope| self.begin_inlined_temporaries(block, scope));
        let split = scope.as_ref().is_some_and(|scope| scope.split);
        if split {
            self.split_blocks.push(SplitBlock {
                span: block.span,
                item: 0,
                jumps: Vec::new(),
            });
        }
        let result = self.lower_inline_items(block, use_, mark, 0);
        let mut ranges = Vec::new();
        if let Some(start) = start {
            ranges.push((start..self.here(), false));
        }
        if split {
            let split_block = self
                .split_blocks
                .pop()
                .expect("internal: a split block's first copy was not opened");
            if let Some(from) = split_block.jumps.iter().map(|jump| jump.item).min() {
                let over = self.emit(Instruction::Jump { target: 0 });
                let second_start = self.here();
                self.vectorized.push(block.span);
                self.resuming.push(ResumedCopy {
                    conditionals: split_block
                        .jumps
                        .iter()
                        .map(|jump| jump.conditional)
                        .collect(),
                    labels: HashMap::new(),
                });
                let second = self.lower_inline_items(block, use_, mark, from);
                let labels = self
                    .resuming
                    .pop()
                    .expect("internal: a split block's second copy was not opened")
                    .labels;
                debug_assert!(
                    self.too_large.is_some() || second == result,
                    "internal: the two copies of a split block answer different registers"
                );
                // The evaluation's vector is the copy's alone, and dead
                // past the evaluation's stretch: a later evaluation starts
                // in the first copy, which never reads it, and the
                // collector's pre-pass drops it wherever a frame stands
                // outside every stretch.
                self.vectorized.pop();
                let join = self.here();
                self.patch_target(over, continue_at.unwrap_or(join));
                for jump in split_block.jumps {
                    match labels.get(&(jump.conditional, jump.mode)) {
                        Some(target) => {
                            let target = *target;
                            self.patch_target(jump.jump, target);
                        }
                        None => debug_assert!(
                            self.too_large.is_some(),
                            "internal: a split jump lands at no fallback path of the second copy"
                        ),
                    }
                }
                self.vector_lifetimes.push((block.span, second_start..join));
                ranges.push((second_start..join, true));
            }
        }
        if start.is_some() {
            self.ended_inlined.push(OpenEvaluation {
                span: block.span,
                fresh,
            });
        }
        if let (Some(_), Some(collected)) = (start, self.collected.as_mut()) {
            let opened = collected
                .open_inlined
                .take()
                .expect("internal: an inlined block's names were not opened");
            collected.open_inlined = opened.outer.clone();
            for (range, vectorized) in ranges {
                collected
                    .inlined
                    .push((opened.block.clone(), range, vectorized));
            }
        }
        self.scopes.pop();
        InlinedBlock {
            value: result,
            returned: matches!(
                block.body.statements.last().map(|last| &last.kind),
                Some(StatementKind::Return(_))
            ),
        }
    }

    /// The start of an evaluation of an inlined block with temporaries,
    /// whose `ScopeKind::Inlined` was just pushed: a new indirection vector
    /// when one of its temporaries lives in one, and each temporary in a
    /// register set to nil -- a split block's vector is made only where a
    /// fallback path needs it. Its initializers follow as its first items
    /// (`lower_inline_items`). So no evaluation sees a temporary of
    /// another, nor does a block made in one
    /// (`r[vm.compiler.inlined-temporaries-fresh]`). Answers the first
    /// instruction at which the temporaries are in scope.
    fn begin_inlined_temporaries(
        &mut self,
        block: &ast::BlockExpression,
        scope: &InlinedScope,
    ) -> u32 {
        if let (Some(destination), false) = (scope.vector_register, scope.split) {
            self.emit(Instruction::MakeVector {
                destination,
                size: scope.vector_size,
            });
        }
        for index in 0..scope.places.len() {
            // A vector variable needs nothing: the vector is new, every slot
            // nil.
            if let Location::Register(destination) = scope.location(super::local_index(index)) {
                self.emit(Instruction::LoadLiteral {
                    destination,
                    literal: BytecodeLiteral::Nil,
                });
            }
        }
        let start = self.here();
        if let Some(collected) = self.collected.as_mut() {
            collected.open_inlined = Some(Rc::new(InlinedAround {
                block: InlinedNames {
                    span: block.span,
                    names: declared_variables(Vec::new(), &block.body.temporaries),
                    once: self.loops_lowered == 0,
                },
                outer: collected.open_inlined.take(),
            }));
        }
        start
    }

    /// An inlined block's items from the item `from` on: its initializers
    /// in declaration order -- a simultaneous clause's futures and their
    /// resolution at its end -- as a real block's activation starts
    /// (`lower_local_initializers`), each a statement start of the
    /// debugger's metadata but no statement of the body, and then its
    /// statements. Item `position` is the initializer of the temporary at
    /// `position`, `count + position` its resolution, for `count`
    /// temporaries, and `2 * count + index` the statement at `index`.
    /// `mark` is the scratch watermark every item resets to. Answers the
    /// last statement's value register, `None` where there is none or it
    /// returned.
    fn lower_inline_items(
        &mut self,
        block: &ast::BlockExpression,
        use_: ValueUse,
        mark: u16,
        from: usize,
    ) -> Option<u16> {
        let temporaries = &block.body.temporaries;
        let count = temporaries.len();
        // Each item's number among the items there are.
        let mut numbers = 0..;
        for (position, temporary) in temporaries.iter().enumerate() {
            let Some(initializer) = &temporary.initializer else {
                continue;
            };
            let number = numbers.next().unwrap_or(usize::MAX);
            if position < from {
                continue;
            }
            self.enter_item(block.span, position);
            self.next_scratch = mark;
            let item_start = self.here();
            let opened = self.open_statement(temporary.span);
            let source = match simultaneous::future_block(temporary) {
                Some(future_block) => {
                    let closure = self.lower_expression_for(&future_block, ValueUse::Read);
                    let future = self.allocate_scratch();
                    self.emit(Instruction::MakeFuture {
                        destination: future,
                        closure,
                    });
                    future
                }
                None => self.lower_expression_for(initializer, ValueUse::Read),
            };
            let access = self.resolve_variable(0, super::local_index(position));
            self.emit_store(access, source);
            self.close_statement(opened);
            self.measure_item(block.span, number, temporary.span, item_start);
        }
        for (position, temporary) in temporaries.iter().enumerate() {
            if !temporary.simultaneous || temporary.initializer.is_none() {
                continue;
            }
            let number = numbers.next().unwrap_or(usize::MAX);
            if count + position < from {
                continue;
            }
            self.enter_item(block.span, count + position);
            self.next_scratch = mark;
            let item_start = self.here();
            let opened = self.open_statement(temporary.span);
            let access = self.resolve_variable(0, super::local_index(position));
            // As in `lower_local_initializers`: `ResolveFuture` reads its
            // source once, before any user code runs.
            let source = self.emit_read(access, None);
            let resolved = self.allocate_scratch();
            self.emit(Instruction::ResolveFuture {
                destination: resolved,
                source,
            });
            self.check_writable(access);
            self.emit_store(access, resolved);
            self.close_statement(opened);
            self.measure_item(block.span, number, temporary.span, item_start);
        }
        let mut result = None;
        for (index, statement) in block.body.statements.iter().enumerate() {
            let number = numbers.next().unwrap_or(usize::MAX);
            if 2 * count + index < from {
                continue;
            }
            self.enter_item(block.span, 2 * count + index);
            self.next_scratch = mark;
            let statement_use = if index + 1 == block.body.statements.len() {
                use_
            } else {
                ValueUse::Discarded
            };
            // A statement start of the debugger's metadata, though no
            // `statement_program_counter` range: a step stops inside an
            // inlined block too (`docs/design/debugger.md`, decision 4).
            let item_start = self.here();
            let opened = self.open_statement(statement.span);
            result = self.lower_statement_inner(statement, statement_use);
            self.close_statement(opened);
            self.measure_item(block.span, number, statement.span, item_start);
        }
        result
    }

    /// Notes that the item `span` of the inline block `block`, its `number`th, was
    /// lowered from instruction `start` to here (`item_ranges`): where the
    /// block is the arm a fallback closure's body stands in for, a statement
    /// of that body.
    fn measure_item(&mut self, block: Span, number: usize, span: Span, start: u32) {
        if self.arm == Some(block) {
            self.statement_program_counter
                .push((number, start as usize..self.code.len()));
        }
        if !self.measuring {
            return;
        }
        let instructions = start..self.here();
        self.item_ranges.push(ItemRange {
            block,
            span,
            instructions,
        });
    }

    /// Notes that the item `item` of the inlined block `span` is being
    /// lowered, when that block's first copy is: where a fallback path's
    /// jump into its second copy comes from.
    fn enter_item(&mut self, span: Span, item: usize) {
        if let Some(split_block) = self.split_blocks.last_mut()
            && split_block.span == span
        {
            split_block.item = item;
        }
    }

    /// The fallback path of the conditional `send`, whose arms are
    /// `arms`, at `guard_register`: the real send with closures made of
    /// the arms (`lower_fallback_send`), or, where an arm reaches a split
    /// temporary whose block's vector is not made here, the vector of the
    /// outermost such block made and filled from the temporaries'
    /// registers and a jump into that block's second copy, at this
    /// conditional's fallback path there, which goes on as this one would
    /// (`r[vm.compiler.inlined-temporaries-split]`). Answers the send's
    /// value register and whether the path jumped instead.
    fn lower_fallback_or_split(
        &mut self,
        guard_register: u16,
        send: &ast::Send,
        arms: &[&ast::BlockExpression],
    ) -> (u16, bool) {
        let mode = self.vectorized_mode();
        let here = self.here();
        // Every second copy being lowered whose jumps come in at this
        // conditional lands here -- an enclosing block's too, whose jump
        // carries the vectors of the blocks between.
        for copy in &mut self.resuming {
            if copy.conditionals.contains(&send.span) {
                let earlier = copy.labels.insert((send.span, mode.clone()), here);
                debug_assert!(
                    earlier.is_none(),
                    "internal: a conditional's fallback path lowered twice where a second copy's jumps can land"
                );
            }
        }
        let needed: Vec<Span> = arms
            .iter()
            .flat_map(|arm| {
                let arm = BodyKey::Block(arm.span);
                self.family.captures.body(arm).copied.iter()
            })
            .filter_map(|entry| match entry {
                Captured::Vector {
                    body: BodyKey::Inlined(span),
                } => Some(*span),
                _ => None,
            })
            .filter(|span| {
                !self.vectorized.contains(span)
                    && self
                        .layout
                        .inlined_scope(*span)
                        .is_some_and(|scope| scope.split)
            })
            .collect();
        let outermost = self.scopes.iter().find_map(|scope| match scope {
            ScopeKind::Inlined { span } if needed.contains(span) => Some(*span),
            _ => None,
        });
        let Some(outermost) = outermost else {
            let result = self.lower_fallback_send(guard_register, &send.receiver, &send.message);
            return (result, false);
        };
        let mut target = mode;
        let mut made = Vec::new();
        for span in &needed {
            if target.contains(span) {
                continue;
            }
            target.push(*span);
            made.push((*span, self.here()));
            let scope = self
                .layout
                .inlined_scope(*span)
                .cloned()
                .expect("internal: a split block the layout did not lay out");
            let vector = scope
                .vector_register
                .expect("internal: a split block with no vector register");
            self.emit(Instruction::MakeVector {
                destination: vector,
                size: scope.vector_size,
            });
            for (register, slot) in scope.split_temporaries() {
                self.emit(Instruction::StoreVector {
                    vector,
                    index: slot,
                    source: register,
                });
            }
        }
        target.sort_by_key(|span| (span.start, span.end));
        let jump = self.emit(Instruction::Jump { target: 0 });
        for (span, made_at) in made {
            self.vector_lifetimes.push((span, made_at..self.here()));
        }
        let split_block = self
            .split_blocks
            .iter_mut()
            .rev()
            .find(|split_block| split_block.span == outermost)
            .expect("internal: a split block neither vectorized nor in its first copy");
        let item = split_block.item;
        split_block.jumps.push(SplitJump {
            jump,
            conditional: send.span,
            mode: target,
            item,
        });
        (guard_register, true)
    }

    /// The split blocks vectorized here, in source order.
    fn vectorized_mode(&self) -> Vec<Span> {
        let mut mode = self.vectorized.clone();
        mode.sort_by_key(|span| (span.start, span.end));
        mode
    }

    /// Closes the stretches of the evaluations of the inlined blocks with
    /// temporaries lowered since `mark` (`ended_inlined`) here, where the
    /// inlined form that lowered them has read their value -- moved it into
    /// its result, or tested it: from the instructions with which each
    /// evaluation writes its temporaries afresh to here its temporaries and
    /// its vector register live, and nowhere past it,
    /// so that the collector's pre-pass drops what an ended evaluation left
    /// in them, as a real block's activation keeps nothing once it returned
    /// (`InlinedLifetime`; `r[vm.compiler.inlined-temporaries-fresh]`,
    /// `r[runtime.memory.weak]`). No instruction clears them: the next
    /// evaluation writes them afresh before it reads them, and no reader of
    /// a frame's registers but the program -- the debugger, a frame object,
    /// an evaluation at a stop -- reads one where the pre-pass would drop it
    /// (`Heap::tainted_before`). Answers the blocks closed.
    fn close_inlined_evaluations(&mut self, mark: usize) -> Vec<Span> {
        let end = self.here();
        let closed: Vec<OpenEvaluation> = self.ended_inlined.drain(mark..).collect();
        closed
            .into_iter()
            .map(|evaluation| {
                self.lifetimes
                    .push((evaluation.span, evaluation.fresh..end));
                evaluation.span
            })
            .collect()
    }

    /// `lower_inline_block_body`, the instructions the block lowered to
    /// pushed onto `blocks` as an inline block of the inlined form being
    /// lowered, when the metadata is collected.
    fn lower_inline_block_measured(
        &mut self,
        block: &ast::BlockExpression,
        use_: ValueUse,
        blocks: &mut Vec<TakenBlock>,
    ) -> u16 {
        self.lower_inline_block_continuing(block, use_, blocks, None)
    }

    /// `lower_inline_block_measured`, the first copy of a split block
    /// going on at `continue_at` where it ends, as the caller's next
    /// instruction would jump (`lower_inline_block_body`).
    fn lower_inline_block_continuing(
        &mut self,
        block: &ast::BlockExpression,
        use_: ValueUse,
        blocks: &mut Vec<TakenBlock>,
        continue_at: Option<u32>,
    ) -> u16 {
        let start = self.here();
        let result = self.lower_inline_block_body(block, use_, continue_at);
        if self.collected.is_some() {
            blocks.push(TakenBlock {
                span: block.span,
                place: BlockPlace::Inline(start..self.here()),
            });
        }
        result
    }

    /// The guard-failure path of an inlined loop: signals
    /// `NonBooleanReceiver`, as the native `whileTrue:`/`whileFalse:` does
    /// with a non-Boolean condition value. The path ends here.
    fn emit_signal_non_boolean(&mut self, register: u16) {
        self.emit(Instruction::SignalNonBoolean { register });
    }

    /// The shared shape behind every one-shot inlined form: `guard_register`
    /// exactly `Boolean(true)` runs `on_true`, exactly `Boolean(false)` runs
    /// `on_false`, anything else runs `on_fallback` (a real send). Each
    /// returns the register holding its value; the chosen one is `Move`d into
    /// `destination`.
    ///
    /// The three arms are mutually exclusive -- at most one of them ever
    /// executes for a given evaluation -- so the scratch allocator is reset to
    /// its pre-arm mark before each one, letting arms reuse the same registers
    /// instead of stacking their high-water marks. `guard_register` and
    /// `destination` (and any already-evaluated sibling register, e.g. another
    /// argument of the enclosing send) are all allocated before `mark` is
    /// taken, so the reset can never touch a register that outlives its arm.
    fn emit_guarded_branch(
        &mut self,
        guard_register: u16,
        destination: u16,
        on_true: impl FnOnce(&mut Self) -> u16,
        on_false: impl FnOnce(&mut Self) -> u16,
        on_fallback: impl FnOnce(&mut Self) -> u16,
    ) {
        let mark = self.next_scratch;
        let not_boolean_jump = self.emit(Instruction::JumpIfNotBoolean {
            register: guard_register,
            target: 0,
        });
        let false_jump = self.emit(Instruction::BranchIfFalse {
            register: guard_register,
            target: 0,
        });
        self.next_scratch = mark;
        let ended = self.ended_inlined.len();
        let true_result = on_true(self);
        self.emit(Instruction::Move {
            destination,
            source: true_result,
        });
        self.close_inlined_evaluations(ended);
        let after_true_jump = self.emit(Instruction::Jump { target: 0 });
        let false_label = self.here();
        self.patch_target(false_jump, false_label);
        self.next_scratch = mark;
        let false_result = on_false(self);
        self.emit(Instruction::Move {
            destination,
            source: false_result,
        });
        self.close_inlined_evaluations(ended);
        let after_false_jump = self.emit(Instruction::Jump { target: 0 });
        let fallback_label = self.here();
        self.patch_target(not_boolean_jump, fallback_label);
        self.next_scratch = mark;
        let fallback_result = on_fallback(self);
        self.emit(Instruction::Move {
            destination,
            source: fallback_result,
        });
        let end_label = self.here();
        self.patch_target(after_true_jump, end_label);
        self.patch_target(after_false_jump, end_label);
        self.next_scratch = mark;
    }

    /// `ifTrue:`/`ifFalse:`/`ifTrue:ifFalse:`/`ifFalse:ifTrue:`: an absent
    /// branch is `nil`, matching `True>>ifFalse:` and `False>>ifTrue:`,
    /// which answer `nil`. A branch's value is only moved into the send's
    /// own result, so `use_` -- what reads that result -- is what reads the
    /// branch's value. The result is `into`, the argument slot
    /// `lower_expression_into` lowers into, where there is one: each arm
    /// moves its value there anyway, and a result in a scratch register
    /// above the slot would cost a setter assignment another `Move` into
    /// it (`lower_setter_assign`). The slot was allocated before the
    /// guard, so no arm's scratch register is it.
    fn lower_if(
        &mut self,
        send: &ast::Send,
        true_block: Option<&ast::BlockExpression>,
        false_block: Option<&ast::BlockExpression>,
        use_: ValueUse,
        into: Option<u16>,
    ) -> u16 {
        let guard_register = self.lower_expression(&send.receiver);
        let destination = self.target_register(into);
        let mut true_blocks = Vec::new();
        let mut false_blocks = Vec::new();
        let mut fallback_index = 0;
        let mut split = false;
        let arms: Vec<&ast::BlockExpression> = true_block.into_iter().chain(false_block).collect();
        self.emit_guarded_branch(
            guard_register,
            destination,
            |lowerer| match true_block {
                Some(block) => lowerer.lower_inline_block_measured(block, use_, &mut true_blocks),
                None => lowerer.emit_nil(),
            },
            |lowerer| match false_block {
                Some(block) => lowerer.lower_inline_block_measured(block, use_, &mut false_blocks),
                None => lowerer.emit_nil(),
            },
            |lowerer| {
                let (result, jumped) = lowerer.lower_fallback_or_split(guard_register, send, &arms);
                fallback_index = lowerer.here().saturating_sub(1);
                split = jumped;
                result
            },
        );
        let mut blocks = true_blocks;
        blocks.append(&mut false_blocks);
        // The fallback send runs the same literals as closures; a fallback
        // path that jumps into a split block's second copy makes none here.
        if !split {
            blocks.extend(
                arms.iter()
                    .filter_map(|block| self.called_block(block.span, fallback_index)),
            );
        }
        let after = self.here();
        self.record_block_send(blocks, after, true);
        destination
    }

    /// An integer leaf's inlined fast path: two ways where
    /// `emit_guarded_branch` has three, because the instruction is its own
    /// guard and its `target` is the fallback.
    ///
    /// The receiver is lowered with `lower_operand` against the argument,
    /// because whatever the argument lowers to may write the receiver's
    /// register -- the same question `lower_arguments` asks for every send.
    ///
    /// The fallback reads the two registers the guard already filled instead
    /// of lowering the message a second time: re-lowering it would evaluate
    /// the argument's own side effects twice whenever the guard fails. What
    /// it emits is therefore the `SendPublic` the ordinary lowering would
    /// have emitted for this send, over the same receiver and argument
    /// values -- which is what makes the inlining a pure optimization, with every
    /// error and its text still coming from that send's primitive. It lands
    /// its result in the same `destination` the fast path writes, rather
    /// than in a scratch register of its own that a `Move` then copies: the
    /// two paths are mutually exclusive, and `destination` is neither
    /// operand: a fresh register allocated after both, or `into`, the
    /// argument slot the operation is lowered into
    /// (`lower_expression_into`), which was allocated before both.
    fn lower_integer_binary(
        &mut self,
        send: &ast::Send,
        operation: IntegerOperation,
        into: Option<u16>,
    ) -> u16 {
        // The parser gives a binary selector exactly one argument; name the
        // invariant so a mismatch surfaces here rather than as a bare
        // slice-index panic, as `control_flow::recognize` does for its own.
        debug_assert_eq!(
            send.message.arguments.len(),
            1,
            "internal: a binary selector takes exactly one argument, got {}",
            send.message.arguments.len()
        );
        let argument = &send.message.arguments[0];
        let left_register = self.lower_operand(&send.receiver, std::slice::from_ref(argument));
        let right_register = self.lower_expression(argument);
        // The fallback's one argument slot: the argument's own register when
        // it is a scratch register above the receiver, where the slot would
        // stand, and otherwise -- a named local -- a slot of its own, which
        // stays unwritten: a send of one argument reads its source in place.
        let argument_base = if right_register >= self.base && right_register > left_register {
            right_register
        } else {
            self.allocate_argument_slots(&[left_register, right_register], 1)
        };
        let destination = self.target_register(into);
        let fallback_jump = self.emit(Instruction::IntegerBinary {
            operation,
            destination,
            left: left_register,
            right: right_register,
            target: 0,
        });
        let after_fast_path_jump = self.emit(Instruction::Jump { target: 0 });
        let fallback_label = self.here();
        self.patch_target(fallback_jump, fallback_label);
        let call_site = self.take_call_site();
        let index = self.emit(Instruction::SendPublic {
            selector: selector_of(&send.message),
            receiver_register: left_register,
            argument_base,
            argument_sources: vec![right_register],
            destination,
            call_site,
        });
        self.record_send(
            index,
            Some(call_site),
            SendSpans::of_send(&send.receiver, &send.message),
        );
        let end_label = self.here();
        self.patch_target(after_fast_path_jump, end_label);
        destination
    }

    /// A mirror send with its failure block inline: `SendMirror`, then a jump
    /// over the block, then the block's body lowered into this body -- a `^`
    /// in it returns from the kernel method, as the failure path of a
    /// primitive method's body should (`docs/design/compiler.md`, "Mirror
    /// sends").
    ///
    /// The receiver, the subject and the leaf's arguments are lowered in
    /// order, each protected against what is lowered after it, as
    /// `lower_arguments` protects a send's arguments. The block is not
    /// lowered as a value: it is code at `failure`, run only when the leaf
    /// declines. Its value lands in the same `destination` the leaf writes,
    /// the two paths being mutually exclusive, and it is `Move`d there as
    /// `emit_guarded_branch` moves a branch's value -- after a block that
    /// ends in `^` that `Move` is unreachable, and harmless.
    ///
    /// Unlike an inlined conditional there is no fallback send: the mirror's
    /// class and method table are fixed, so nothing but this block can ever
    /// answer the leaf's failure, and no closure is built out of it.
    fn lower_mirror_send(
        &mut self,
        send: &ast::Send,
        primitive: MirrorPrimitive,
        block: &ast::BlockExpression,
        use_: ValueUse,
    ) -> u16 {
        let arguments = &send.message.arguments;
        let leaf = &arguments[..arguments.len() - 1];
        let mirror_register = self.lower_operand(&send.receiver, leaf);
        let [subject, rest @ ..] = leaf else {
            unreachable!("internal: every mirror selector takes a subject");
        };
        let subject_register = self.lower_operand(subject, rest);
        let (argument_base, argument_sources) =
            self.lower_arguments(&[mirror_register, subject_register], rest);
        let destination = self.allocate_scratch();
        let failure_jump = self.emit(Instruction::SendMirror {
            primitive,
            mirror_register,
            subject_register,
            argument_base,
            argument_sources,
            destination,
            failure: 0,
        });
        self.record_send(
            failure_jump,
            None,
            SendSpans::of_send(&send.receiver, &send.message),
        );
        let after_send_jump = self.emit(Instruction::Jump { target: 0 });
        let failure_label = self.here();
        self.patch_target(failure_jump, failure_label);
        let mut blocks = Vec::new();
        let ended = self.ended_inlined.len();
        let failure_result = self.lower_inline_block_measured(block, use_, &mut blocks);
        self.emit(Instruction::Move {
            destination,
            source: failure_result,
        });
        self.close_inlined_evaluations(ended);
        let end_label = self.here();
        self.patch_target(after_send_jump, end_label);
        self.record_block_send(blocks, end_label, true);
        destination
    }

    /// `and:`/`or:`: the short-circuit arm is the receiver's own Boolean
    /// value, the other arm the block's value as it is. A branch's value is
    /// only moved into the send's own result, so `use_` -- what reads that
    /// result -- is what reads the block's value, as in `lower_if`, and
    /// the result is `into` where there is one, as there.
    fn lower_and_or(
        &mut self,
        send: &ast::Send,
        block: &ast::BlockExpression,
        is_and: bool,
        use_: ValueUse,
        into: Option<u16>,
    ) -> u16 {
        let guard_register = self.lower_expression(&send.receiver);
        let destination = self.target_register(into);
        let mut blocks = Vec::new();
        let mut fallback_index = 0;
        let mut split = false;
        let evaluate =
            |lowerer: &mut Self| lowerer.lower_inline_block_measured(block, use_, &mut blocks);
        let fallback = |lowerer: &mut Self| {
            let (result, jumped) = lowerer.lower_fallback_or_split(guard_register, send, &[block]);
            fallback_index = lowerer.here().saturating_sub(1);
            split = jumped;
            result
        };
        if is_and {
            self.emit_guarded_branch(
                guard_register,
                destination,
                evaluate,
                |_| guard_register,
                fallback,
            );
        } else {
            self.emit_guarded_branch(
                guard_register,
                destination,
                |_| guard_register,
                evaluate,
                fallback,
            );
        }
        // The fallback send runs the same literal as a closure, unless the
        // fallback path jumped into a split block's second copy.
        if !split {
            blocks.extend(self.called_block(block.span, fallback_index));
        }
        let after = self.here();
        self.record_block_send(blocks, after, true);
        destination
    }

    /// A real loop: condition, guard, exit branch, body, back-edge. A
    /// non-Boolean condition value takes the path that signals
    /// `NonBooleanReceiver`, which never reaches the loop's end; a normal exit
    /// leaves `nil` in `destination`. The guard reads the condition's value on
    /// every iteration, whatever reads the loop's; nothing reads the body's.
    ///
    /// `span` is the loop's send's, `condition` is the condition block and
    /// whether the loop runs while it answers true -- `None` for `repeat`,
    /// whose body is the receiver and which has no exit but a return or a
    /// signal -- and `body` is `None` for the unary `whileTrue` and
    /// `whileFalse`.
    ///
    /// In a split block's second copy, a loop around a conditional whose
    /// fallback path the first copy jumps in at (`resuming`) is lowered
    /// twice: first a fragment, no loop at all, entered only at that
    /// fallback path, which runs the rest of the turn the jump left and
    /// goes on at the loop's head -- or leaves at its exit -- of the second,
    /// the loop itself, entered at its head. So no jump enters a loop past
    /// its head (`bytecode::leftovers`), and the two allocate alike
    /// (`r[vm.compiler.inlined-temporaries-split]`).
    fn lower_while(
        &mut self,
        span: Span,
        condition: Option<(&ast::BlockExpression, bool)>,
        body: Option<&ast::BlockExpression>,
    ) -> u16 {
        let resumes = self
            .resuming
            .iter()
            .flat_map(|copy| &copy.conditionals)
            .any(|conditional| span.start <= conditional.start && conditional.end <= span.end);
        if !resumes {
            let lowered = self.lower_loop(condition, body, true);
            let end_label = self.here();
            self.record_block_send(lowered.blocks, end_label, true);
            return lowered.destination;
        }
        let over = self.emit(Instruction::Jump { target: 0 });
        let mark = self.next_scratch;
        let fragment = self.lower_loop(condition, body, false);
        self.next_scratch = mark;
        let entry = self.here();
        self.patch_target(over, entry);
        // The jumps land in the fragment: the loop's own conditionals are
        // fallback paths of its own turns.
        let resuming = std::mem::take(&mut self.resuming);
        let lowered = self.lower_loop(condition, body, true);
        self.resuming = resuming;
        debug_assert!(
            self.too_large.is_some() || fragment.destination == lowered.destination,
            "internal: a loop's fragment and the loop answer different registers"
        );
        self.patch_target(fragment.back_edge, lowered.loop_start);
        if let (Some(exit_jump), Some(exit_label)) = (fragment.exit_jump, lowered.exit_label) {
            self.patch_target(exit_jump, exit_label);
        }
        let end_label = self.here();
        self.record_block_send(fragment.blocks, end_label, true);
        self.record_block_send(lowered.blocks, end_label, true);
        lowered.destination
    }

    /// `lower_while`'s loop, its back edge to its own head and its exit to
    /// its own end where `own`, and otherwise, for a fragment, both left
    /// for the caller to patch, and no temporary cleared at its end, which
    /// no path reaches.
    fn lower_loop(
        &mut self,
        condition: Option<(&ast::BlockExpression, bool)>,
        body: Option<&ast::BlockExpression>,
        own: bool,
    ) -> LoweredLoop {
        let destination = self.emit_nil();
        let loop_start = self.here();
        let mut blocks = Vec::new();
        let ended = self.ended_inlined.len();
        self.loops_lowered += 1;
        let guard = condition.map(|(condition, while_true)| {
            let guard_register =
                self.lower_inline_block_measured(condition, ValueUse::Read, &mut blocks);
            let not_boolean_jump = self.emit(Instruction::JumpIfNotBoolean {
                register: guard_register,
                target: 0,
            });
            let exit_jump = if while_true {
                self.emit(Instruction::BranchIfFalse {
                    register: guard_register,
                    target: 0,
                })
            } else {
                self.emit(Instruction::BranchIfTrue {
                    register: guard_register,
                    target: 0,
                })
            };
            // The condition's evaluation ends once its value is tested:
            // the body never reads its temporaries.
            let condition_blocks = self.close_inlined_evaluations(ended);
            (
                guard_register,
                not_boolean_jump,
                exit_jump,
                condition_blocks,
            )
        });
        if let Some(body) = body {
            // A split body's first copy goes straight to the back edge.
            self.lower_inline_block_continuing(
                body,
                ValueUse::Discarded,
                &mut blocks,
                own.then_some(loop_start),
            );
            // A turn's evaluation of the body ends at the back edge, so
            // that no turn keeps the last one's temporaries.
            self.close_inlined_evaluations(ended);
        }
        let back_edge = self.emit(Instruction::Jump {
            target: if own { loop_start } else { 0 },
        });
        let mut exit_label = None;
        let guard_exit = guard.as_ref().map(|(_, _, exit_jump, _)| *exit_jump);
        if let Some((guard_register, not_boolean_jump, exit_jump, condition_blocks)) = guard {
            let fallback_label = self.here();
            self.patch_target(not_boolean_jump, fallback_label);
            // The handlers the signal runs see no temporary of the
            // condition's evaluation, which ended with its value, nor of the
            // body's last turn, as no activation of either block is left
            // once the real loop signals: the frame stands in no stretch of
            // theirs while they run. The value, which may be one of the
            // condition's, is moved out first, inside a stretch of the
            // condition's of its own.
            let signalled = if condition_blocks.is_empty() {
                guard_register
            } else {
                let moved = self.allocate_scratch();
                let move_at = self.here();
                self.emit(Instruction::Move {
                    destination: moved,
                    source: guard_register,
                });
                for span in condition_blocks {
                    self.lifetimes.push((span, move_at..move_at + 1));
                }
                moved
            };
            // The signal ends its path, like a return: nothing writes
            // `destination` after it, and the end label is reached only by
            // the exit branch.
            self.emit_signal_non_boolean(signalled);
            let label = self.here();
            if own {
                self.patch_target(exit_jump, label);
            }
            exit_label = Some(label);
        }
        self.loops_lowered -= 1;
        debug_assert_eq!(
            self.ended_inlined.len(),
            ended,
            "internal: a loop closes the stretches of every block it lowers"
        );
        LoweredLoop {
            destination,
            loop_start,
            back_edge,
            exit_jump: guard_exit,
            exit_label,
            blocks,
        }
    }

    /// Answers the body, and records its debugger metadata when it is
    /// collected. A body past a limit has none: it raises before it does
    /// anything else, so no step stops in it and it names no variable.
    pub(crate) fn finish(mut self, source: Span) -> CompiledCode {
        if let Some(limit) = self.too_large {
            // The literals first lowered in it go with it: their call sites
            // have numbers past the one the family's numbering goes back to,
            // which the sends lowered next take. One lowered before it keeps
            // its body.
            self.family
                .forget_since(self.literals_before, self.collector);
            return super::body_too_large(self.kind, self.argument_count, source, limit);
        }
        let metadata = self.collected.take().map(|collected| BodyMetadata {
            source,
            variables: self
                .collected_variables(
                    &collected.names,
                    &collected.inlined,
                    &collected.copied_through,
                )
                .into(),
            enclosing: self.visible_variables(),
            statements: collected.statements.into(),
            sends: collected.sends.into(),
            block_sends: collected.block_sends.into(),
            factory_pattern: None,
            header_pattern: None,
        });
        // Control-flow inlining and the integer leaves' fast path are the two
        // sources of a patched target, and every one of their labels is a
        // `here()` that `finish_body`'s terminator guarantees is a real
        // instruction index, so a target must be in range. Every instruction
        // `patch_target` accepts is listed below, and the two lists are one
        // defence: a third emitter that patches a target has to appear in
        // both. This check does *not* catch a never-patched target: an
        // unpatched `target` field stays `0`, which is always in range and
        // would pass silently here. Completeness against that failure mode
        // instead comes from each emitter's own emit/patch pairing (every
        // `emit(... { target: 0 })` in this module is paired with a
        // `patch_target` call before `finish` runs) -- an out-of-range target
        // is a compiler bug, not a program error, so it is a `debug_assert!`
        // -- checked on every debug test run, free in release.
        debug_assert!(
            self.code
                .instructions()
                .iter()
                .filter_map(|instruction| match instruction {
                    Instruction::Jump { target }
                    | Instruction::JumpIfNotBoolean { target, .. }
                    | Instruction::BranchIfFalse { target, .. }
                    | Instruction::BranchIfTrue { target, .. }
                    | Instruction::IntegerBinary { target, .. }
                    | Instruction::SendMirror {
                        failure: target, ..
                    } => Some(*target as usize),
                    _ => None,
                })
                .all(|target| target < self.code.len()),
            "internal: a jump target does not name an instruction of this body"
        );
        // Every register above a send's slots dead once it executes. The
        // bump allocator makes it true for every value but a setter
        // assignment's, which is the one value kept across a send:
        // `lower_setter_assign`'s `Move` into the slot makes it true there.
        // The scan checks it.
        let lifetimes = self.inlined_lifetimes();
        if cfg!(debug_assertions) {
            super::reference::check_leftovers(
                &self.code.instructions(),
                self.base,
                self.max_register,
                &lifetimes,
            );
        }
        let item_ranges = std::mem::take(&mut self.item_ranges);
        let mut code = CompiledCode::from_builder(
            self.kind,
            self.code,
            self.argument_count,
            self.max_register,
            self.layout.copied_count,
            // Every named register is below `base`, and every scratch
            // register -- a send's slots among them -- at or above it.
            self.base,
            self.statement_program_counter,
            source,
        );
        code.inlined_lifetimes = lifetimes;
        if self.stands_in {
            code = code.standing_in();
        }
        if let (Some(collector), Some(metadata)) = (self.collector, metadata) {
            collector.record(&code, metadata);
            collector.record_item_ranges(&code, item_ranges);
        }
        code
    }

    /// Whether the inlined block at `span` is split, its vector made only
    /// on a fallback path (`r[vm.compiler.inlined-temporaries-split]`).
    fn is_split(&self, span: Span) -> bool {
        self.layout
            .inlined_scope(span)
            .is_some_and(|scope| scope.split && scope.vector_register.is_some())
    }

    /// The registers of the inlined block with temporaries `span` this body
    /// lowers: its temporaries' and its vector's, contiguous
    /// (`Layout::inlined_scopes`).
    fn inlined_registers(&self, span: Span) -> Range<u16> {
        let scope = self
            .layout
            .inlined_scope(span)
            .expect("internal: an inlined block with temporaries the layout did not lay out");
        let count = u16::try_from(scope.places.len())
            .expect("internal: an inlined block's registers fit a u16, as its layout did");
        let end = scope.first_register + count + u16::from(scope.vector_register.is_some());
        scope.first_register..end
    }

    /// The stretches of `lifetimes`, each with its block's registers, in
    /// canonical order -- by registers, then by instructions -- one
    /// block's that touch or overlap joined into one, an empty one dropped
    /// (`InlinedLifetime`).
    fn inlined_lifetimes(&self) -> Box<[InlinedLifetime]> {
        let evaluations = self.lifetimes.iter().map(|(span, instructions)| {
            let mut registers = self.inlined_registers(*span);
            if self.is_split(*span) {
                // Its vector register lives by `vector_lifetimes`.
                registers.end -= 1;
            }
            (registers, instructions)
        });
        let vectors = self.vector_lifetimes.iter().map(|(span, instructions)| {
            let vector = self.inlined_registers(*span).end - 1;
            (vector..vector + 1, instructions)
        });
        let mut stretches: Vec<InlinedLifetime> = evaluations
            .chain(vectors)
            .filter(|(registers, instructions)| !registers.is_empty() && !instructions.is_empty())
            .map(|(registers, instructions)| InlinedLifetime {
                registers,
                instructions: instructions.clone(),
            })
            .collect();
        stretches.sort_unstable_by_key(|stretch| {
            (
                stretch.registers.start,
                stretch.registers.end,
                stretch.instructions.start,
            )
        });
        let mut joined: Vec<InlinedLifetime> = Vec::with_capacity(stretches.len());
        for stretch in stretches {
            match joined.last_mut() {
                Some(last)
                    if last.registers == stretch.registers
                        && stretch.instructions.start <= last.instructions.end =>
                {
                    last.instructions.end = last.instructions.end.max(stretch.instructions.end);
                }
                _ => joined.push(stretch),
            }
        }
        joined.into_boxed_slice()
    }

    /// The variables this body declares, for the debugger's metadata: the
    /// temporaries of the inlined blocks the body
    /// lowered, `inlined`, each in scope over its block's instructions, the
    /// block that starts last first, so that of two nested blocks the inner
    /// one's come first; then its own, `names` by resolver index. A fallback
    /// closure's body has no variable of its own but its arm's, an inlined
    /// block's.
    /// Each of the body's own assignable locals names the `MakeClosure`s
    /// that copy it (`VariableEntry::copied_by`).
    fn collected_variables(
        &self,
        names: &[DeclaredVariable],
        inlined: &[(InlinedNames, Range<u32>, bool)],
        copied_through: &[(u32, Rc<[u16]>)],
    ) -> Vec<VariableEntry> {
        // A layout holds one place per local the resolver numbers, and the
        // names are the same locals': a list that fell short would drop a
        // variable from the table without a word.
        debug_assert_eq!(names.len(), self.layout.places.len());
        // The `MakeClosure`s of the body that hand each register on by
        // value, or whose closure's body does.
        let mut copying: HashMap<u16, BTreeSet<u32>> = HashMap::new();
        for (instruction, index) in self.code.instructions().into_iter().zip(0_u32..) {
            if let Instruction::MakeClosure { copied, .. } = instruction {
                for register in copied {
                    copying.entry(register).or_default().insert(index);
                }
            }
        }
        for (index, registers) in copied_through {
            for register in registers.iter() {
                copying.entry(*register).or_default().insert(*index);
            }
        }
        // Only a register an assignment may write can go stale in a copy: a
        // parameter's and an immutable local's are read-only, and a vector
        // variable's copies share its slot.
        let copied_by = |access: Access| match access {
            Access::Register(register) if !self.read_only_locals[usize::from(register)] => copying
                .get(&register)
                .map_or_else(Box::default, |closures| closures.iter().copied().collect()),
            _ => Box::<[u32]>::default(),
        };
        let mut lowered: Vec<&(InlinedNames, Range<u32>, bool)> = inlined.iter().collect();
        lowered.sort_by_key(|(_, range, _)| std::cmp::Reverse(range.start));
        let own_inlined = lowered.into_iter().flat_map(|(block, range, vectorized)| {
            take_steps(block.names.len());
            block
                .names
                .iter()
                .enumerate()
                .filter_map(|(index, declared)| {
                    let index = super::local_index(index);
                    // In a split block's second copy a split temporary is
                    // read from its vector, in the first from its register.
                    let scope = self.layout.inlined_scope(block.span)?;
                    let location = if *vectorized {
                        scope.vectorized_location(index)
                    } else {
                        scope.location(index)
                    };
                    let access = access_through(0, location);
                    Some(VariableEntry {
                        name: declared.name,
                        assignable: declared.assignable,
                        depth: 0,
                        place: variable_place(access),
                        copied_by: copied_by(access),
                        scope: Some(range.clone()),
                        block: Some(block.span),
                        once: block.once,
                    })
                })
                .collect::<Vec<_>>()
        });
        take_steps(names.len());
        let own = names.iter().enumerate().map(|(index, declared)| {
            let access = access_through(0, self.layout.own_location(super::local_index(index)));
            VariableEntry {
                name: declared.name,
                assignable: declared.assignable,
                depth: 0,
                place: variable_place(access),
                copied_by: copied_by(access),
                scope: None,
                block: None,
                once: false,
            }
        });
        own_inlined.chain(own).collect()
    }

    /// What lists the variables of the frames around this body, when it is
    /// asked: a table of them made here would cost each literal every
    /// variable around it.
    fn visible_variables(&self) -> EnclosingVariables {
        self.enclosing
            .as_ref()
            .map_or_else(EnclosingVariables::default, |frame| {
                EnclosingVariables::Visible(Rc::new(VisibleVariables {
                    layout: Rc::clone(&self.layout),
                    frame: Rc::clone(frame),
                    captures: Rc::clone(&self.family.captures),
                }))
            })
    }
}

/// The variables a block's body sees in the frames around it, kept as what
/// the lowering knew of each and listed when the debugger asks for them.
pub(crate) struct VisibleVariables {
    /// The body's own layout: what it was handed.
    layout: Rc<Layout>,
    /// The nearest frame around it that runs no fallback closure's body.
    frame: Rc<EnclosingFrame>,
    captures: Rc<Captures>,
}

impl VisibleVariables {
    /// The variables of each enclosing frame, outward
    /// (`docs/design/debugger.md`, decision 10), before each frame's own
    /// those of its inlined blocks around the body, innermost first. A
    /// variable is read from the nearest frame that was handed it -- its
    /// value, or the vector it lives in -- this body's own registers first,
    /// then each enclosing frame's outward; one nothing was handed is read
    /// where its declaring frame keeps it. The frames counted run no
    /// fallback closure's body.
    ///
    /// A temporary of an inlined block that this body was not handed is
    /// listed in the frame that made the body's closure
    /// (`VariablePlace::Maker`), which only a stop knows: the frame that
    /// lowers the block, or the fallback closure of an arm around the body,
    /// lowers it too, and each has an evaluation of its own.
    pub(crate) fn list(&self) -> Vec<VariableEntry> {
        let mut listed = Vec::new();
        for (offset, frame) in self.frame.outward().enumerate() {
            // One per enclosing frame, and the parser bounds the
            // nesting far below `u16::MAX`, as `hops_above` says.
            let depth = u16::try_from(offset + 1)
                .expect("internal: more block nesting than the parser admits");
            let around =
                std::iter::successors(frame.around.as_deref(), |inlined| inlined.outer.as_deref());
            for InlinedAround { block, .. } in around {
                for (index, declared) in block.names.iter().enumerate() {
                    let location = |layout: &Layout| {
                        layout.inlined_location(
                            block.span,
                            super::local_index(index),
                            &self.captures,
                        )
                    };
                    let place = self
                        .handed(depth, location)
                        .map_or(VariablePlace::Maker, |(hops, location)| {
                            variable_place(access_through(hops, location))
                        });
                    listed.push(enclosing_entry(*declared, depth, place, Some(block.span)));
                }
            }
            let own = frame.names.iter().zip(0_u16..);
            for (declared, index) in own.take(frame.layout.places.len()) {
                let entry = frame.layout.captured_entry(index);
                let own = frame.layout.own_location(index);
                let location = |layout: &Layout| {
                    layout.copied_positions.contains_key(&entry).then(|| {
                        let register = layout.register_holding(entry);
                        match own {
                            Location::Register(_) => Location::Register(register),
                            Location::Vector { slot, .. } => Location::Vector {
                                vector_register: register,
                                slot,
                            },
                        }
                    })
                };
                let (hops, location) = self.handed(depth, location).unwrap_or((depth, own));
                let place = variable_place(access_through(hops, location));
                listed.push(enclosing_entry(*declared, depth, place, None));
            }
        }
        listed
    }

    /// Where the nearest frame short of the one `depth` out keeps the
    /// variable `location` finds in a layout, with how many frames out it is:
    /// this body's own, 0, then each frame around it.
    fn handed(
        &self,
        depth: u16,
        location: impl Fn(&Layout) -> Option<Location>,
    ) -> Option<(u16, Location)> {
        std::iter::once(&self.layout)
            .chain(self.frame.outward().map(|frame| &frame.layout))
            .zip(0..depth)
            .find_map(|(layout, hops)| Some((hops, location(layout)?)))
    }
}

/// The entry of a variable an enclosing frame declares. This body's
/// `MakeClosure`s name nothing an assignment to it must ask: a `Register`
/// place is a copy this frame was handed, and an `Outer` place the declaring
/// frame's own register, whose copies that frame's own entry names
/// (`VariableEntry::copied_by`).
fn enclosing_entry(
    declared: DeclaredVariable,
    depth: u16,
    place: VariablePlace,
    block: Option<Span>,
) -> VariableEntry {
    VariableEntry {
        name: declared.name,
        assignable: declared.assignable,
        depth,
        place,
        copied_by: Box::default(),
        scope: None,
        block,
        once: false,
    }
}

/// How the debugger's metadata names the place a body reaches a variable
/// at.
fn variable_place(access: Access) -> VariablePlace {
    match access {
        Access::Register(register) => VariablePlace::Register(register),
        Access::OuterRegister { hops, index } => VariablePlace::Outer {
            hops,
            register: index,
        },
        Access::Vector { vector, slot } => VariablePlace::Vector {
            vector: match vector {
                VectorAccess::Register(register) => VectorHolder::Register(register),
                VectorAccess::Outer { hops, index } => VectorHolder::Outer {
                    hops,
                    register: index,
                },
            },
            slot,
        },
        Access::Split {
            vector_register,
            slot,
            ..
        } => VariablePlace::Vector {
            vector: VectorHolder::Register(vector_register),
            slot,
        },
    }
}

/// A send's spans as the debugger's metadata names them
/// (`docs/design/debugger.md`, decision 15, "The return value of the last
/// call"): its receiver's -- `None` where nothing in the source spells
/// one -- its selector tokens', and the call's, from its receiver, or its
/// selector where the receiver is implicit or a cascade's, to its last
/// argument; whether the receiver, which a cascade's later message is
/// spanned without, reads as that message's in parentheses; and whether
/// the send is a setter assignment's.
#[derive(Clone, Copy)]
pub(super) struct SendSpans<'text> {
    pub(super) receiver: Option<Span>,
    pub(super) selector: &'text [Span],
    pub(super) call: Span,
    pub(super) parenthesize_receiver: bool,
    pub(super) setter: bool,
}

impl<'text> SendSpans<'text> {
    /// The send of `message` to `receiver`, the implicit receiver
    /// included. A cascade's later message, which the source spells
    /// apart from its receiver, is spanned without it, and names it in
    /// parentheses when it is a binary or keyword send written without
    /// them, as the message would read sent to it alone: `(a + b) c`.
    pub(super) fn of_send(
        receiver: &Expression,
        message: &'text ast::MessageSend,
    ) -> SendSpans<'text> {
        let spelled = receiver_span(receiver);
        let apart = spelled.is_some_and(|spelled| spelled.end <= message.span.start);
        let call = match spelled {
            Some(spelled) if !apart => spelled.merge(message.span),
            _ => message.span,
        };
        let parenthesize_receiver = apart
            && receiver.parentheses.is_empty()
            && matches!(
                &receiver.kind,
                ExpressionKind::Send(send)
                    if !matches!(send.message.selector, ast::Selector::Unary(_))
            );
        SendSpans {
            receiver: spelled,
            selector: &message.selector_spans,
            call,
            parenthesize_receiver,
            setter: false,
        }
    }

    /// A unary send the source spells as the identifier at `span` alone.
    pub(super) fn identifier(span: &'text Span) -> SendSpans<'text> {
        SendSpans {
            receiver: None,
            selector: std::slice::from_ref(span),
            call: *span,
            parenthesize_receiver: false,
            setter: false,
        }
    }

    /// The setter send of an assignment of `value` to the identifier at
    /// `target`, whose call is the whole assignment.
    pub(super) fn setter(target: &'text Span, value: &Expression) -> SendSpans<'text> {
        SendSpans {
            receiver: None,
            selector: std::slice::from_ref(target),
            call: target.merge(value.span),
            parenthesize_receiver: false,
            setter: true,
        }
    }
}

/// The span of a send's receiver, `None` for the implicit receiver the
/// parser made up.
fn receiver_span(receiver: &Expression) -> Option<Span> {
    (!receiver.synthesized).then_some(receiver.span)
}

/// The spans of the block literals among a send's `receiver` and
/// `arguments` -- the `source` of the closure each one makes -- which the
/// debugger's metadata records as the blocks the send takes
/// (`docs/design/debugger.md`, decision 17).
pub(super) fn taken_block_spans(
    receiver: Option<&Expression>,
    arguments: &[Expression],
) -> Vec<Span> {
    receiver
        .into_iter()
        .chain(arguments)
        .filter_map(|expression| match &expression.kind {
            ExpressionKind::Block(block) => Some(block.span),
            _ => None,
        })
        .collect()
}

pub(crate) fn selector_of(message: &ast::MessageSend) -> crate::Symbol {
    match &message.selector {
        ast::Selector::Unary(selector_name)
        | ast::Selector::Binary(selector_name)
        | ast::Selector::Keyword(selector_name) => crate::Symbol::intern(selector_name),
    }
}

/// An interpolated string as the sends `r[semantics.interpolation]` makes
/// it, `'h' , e asString , 't'`, planned once for both lowerings: its head
/// text, the receiver of the first `,`, and then each part the head's
/// String is concatenated with, left to right. Every expression is a part
/// and is sent `asString`; a middle or tail text is a part unless it is
/// empty. Dropping one changes nothing observable: the receiver of its `,`
/// is a String a String's `,` answered, and a String concatenated with the
/// empty String is a String of the same code points, equal and so
/// identical (`Value>>==`). The head is kept even when it is empty, since
/// its `,` is what refuses an `asString` that answers no String
/// (`docs/design/compiler.md`, "Interpolation").
pub(super) struct InterpolationPlan<'module> {
    pub(super) head: &'module str,
    pub(super) parts: Vec<InterpolationStep<'module>>,
}

/// A part of an `InterpolationPlan`, the argument of one `,`, with the
/// spans the debugger's metadata names its sends by: nothing in the source
/// spells them, so the `asString` send is named by the interpolation's
/// `\( … )` and the `,` by the part it adds, its receiver the string up to
/// that part.
pub(super) struct InterpolationStep<'module> {
    pub(super) argument: InterpolationArgument<'module>,
    /// `\( … )`, from the `\(` closing the text before through the `)`
    /// opening the text after; the text's own span for a text part.
    pub(super) spelled: [Span; 1],
    /// From the interpolation's start through the end of the part before.
    pub(super) receiver: Span,
}

pub(super) enum InterpolationArgument<'module> {
    Text(&'module str),
    Expression {
        expression: &'module Expression,
        as_string: AsStringSend,
    },
}

/// The send `e asString` is when written out, which an expression part's
/// `asString` send has to be, so that a private `asString` is reached
/// exactly where the written-out sends reach it: `self asString` is a self
/// send and `outer N asString` an outer send (§5.7, §5.9), each a lexical
/// send whose receiver is part of its binding; every other expression's
/// `asString` is a public send to its value. The parser refuses
/// `"\(super)"`, so no super send arises.
#[derive(Clone, Copy)]
pub(super) enum AsStringSend {
    Public,
    Lexical { depth: u16 },
}

impl AsStringSend {
    /// Read off what the resolver decided for the expression itself: an
    /// explicit `self`, and a bare `outer N`, bound `EnclosingObject`, the
    /// receiver of the outer send at its depth.
    fn deciding(bindings: &HashMap<Span, Binding>, expression: &Expression) -> AsStringSend {
        match &expression.kind {
            ExpressionKind::Identifier(identifier)
                if identifier.name == "self" && !expression.synthesized =>
            {
                AsStringSend::Lexical { depth: 0 }
            }
            ExpressionKind::Send(send) => match bindings.get(&send.span) {
                Some(Binding::EnclosingObject { depth }) => AsStringSend::Lexical { depth: *depth },
                _ => AsStringSend::Public,
            },
            _ => AsStringSend::Public,
        }
    }
}

impl InterpolationStep<'_> {
    /// The `asString` send of an expression part.
    pub(super) fn as_string_spans(&self, expression: &Expression) -> SendSpans<'_> {
        SendSpans {
            receiver: Some(expression.span),
            selector: &self.spelled,
            call: self.spelled[0],
            parenthesize_receiver: false,
            setter: false,
        }
    }

    /// The `,` that adds the part.
    pub(super) fn concatenation_spans(&self) -> SendSpans<'_> {
        SendSpans {
            receiver: Some(self.receiver),
            selector: &self.spelled,
            call: self.receiver.merge(self.spelled[0]),
            parenthesize_receiver: false,
            setter: false,
        }
    }
}

/// The selector of each part's sends.
pub(super) fn as_string_selector() -> crate::Symbol {
    crate::Symbol::intern("asString")
}

pub(super) fn concatenation_selector() -> crate::Symbol {
    crate::Symbol::intern(",")
}

/// The `\(` that closes a head or middle text and the `)` that opens a
/// middle or tail text, each spelled as these bytes
/// (`r[lex.next.string.interpolation]`).
const OPENING_DELIMITER_LENGTH: u32 = 2;
const CLOSING_DELIMITER_LENGTH: u32 = 1;

pub(super) fn plan_interpolation<'module>(
    interpolation: &'module ast::Interpolation,
    bindings: &HashMap<Span, Binding>,
) -> InterpolationPlan<'module> {
    fn text_of(part: &ast::InterpolationPart) -> (&str, Span) {
        match part {
            ast::InterpolationPart::Text { value, span, .. } => (value.as_str(), *span),
            ast::InterpolationPart::Expression(_) => {
                panic!("internal: an interpolation alternates its texts and expressions")
            }
        }
    }
    let (head, head_span) = text_of(&interpolation.parts[0]);
    let start = interpolation.span.start;
    let mut parts = Vec::new();
    let mut previous_end = head_span.end;
    // After the head, an expression and the text that follows it, for each
    // `\( … )` (`ast::Interpolation`).
    for pair in interpolation.parts[1..].chunks(2) {
        let [ast::InterpolationPart::Expression(expression), text] = pair else {
            panic!("internal: an interpolation alternates its texts and expressions, a text last")
        };
        let (value, text_span) = text_of(text);
        let delimited = Span::new(
            previous_end - OPENING_DELIMITER_LENGTH,
            text_span.start + CLOSING_DELIMITER_LENGTH,
        );
        parts.push(InterpolationStep {
            argument: InterpolationArgument::Expression {
                expression,
                as_string: AsStringSend::deciding(bindings, expression),
            },
            spelled: [delimited],
            receiver: Span::new(start, previous_end),
        });
        if !value.is_empty() {
            parts.push(InterpolationStep {
                argument: InterpolationArgument::Text(value),
                spelled: [text_span],
                receiver: Span::new(start, delimited.end),
            });
        }
        previous_end = text_span.end;
    }
    InterpolationPlan { head, parts }
}

pub(super) fn lower_literal(literal: &ast::Literal) -> BytecodeLiteral {
    match literal {
        // Read once, here, by the one reader `dump-syntax` shares
        // (`number_literal`). The parser admits only number literals that
        // denote a value (§5.1.1 bounds none; `check_radix_number` refuses a
        // radix or digit that denotes nothing), so a refusal is a compiler
        // invariant, not a program error.
        ast::Literal::Integer { text, .. } | ast::Literal::Float { text, .. } => {
            match read_number_literal(text) {
                Ok(NumberLiteral::Integer(value)) => match integer_literal(value) {
                    IntegerLiteral::Small(integer) => BytecodeLiteral::SmallInteger(integer),
                    IntegerLiteral::Large(integer) => BytecodeLiteral::LargeInteger(integer),
                },
                Ok(NumberLiteral::Float(value)) => BytecodeLiteral::Float(value),
                Err(message) => {
                    panic!("the parser admitted a number literal that denotes nothing: {message}")
                }
            }
        }
        ast::Literal::String { value, .. } => BytecodeLiteral::String(value.clone()),
        ast::Literal::Symbol { value, .. } => BytecodeLiteral::Symbol(crate::Symbol::intern(value)),
        ast::Literal::Boolean { value, .. } => BytecodeLiteral::Boolean(*value),
        ast::Literal::Nil { .. } => BytecodeLiteral::Nil,
        // Pattern matching is not built: the literal raises the error that
        // names the gap when it is evaluated (`semantics.gap.pattern`).
        ast::Literal::Pattern(_) => BytecodeLiteral::Unbuilt(Unbuilt::PatternLiteral),
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        reason = "a test's values are small literals and lengths it built"
    )]

    use super::super::capture::{RootBody, Splitting, analyze};
    use super::*;
    use indoc::{formatdoc, indoc};
    use std::path::PathBuf;

    /// A `Lowerer` for a body a test describes directly, over the capture
    /// analysis of that same body.
    fn lowerer_for<'a>(
        kind: CodeKind,
        argument_count: usize,
        temporaries: &[ast::SlotDeclaration],
        slot_initializers: Vec<&Expression>,
        statements: &[Statement],
        bindings: &'a Rc<HashMap<Span, Binding>>,
    ) -> Lowerer<'a> {
        let family = Rc::new(Family::new(analyze(
            RootBody {
                argument_count,
                temporaries,
                slot_initializers,
                statements,
            },
            bindings,
            Splitting::Allowed,
        )));
        Lowerer::new(
            kind,
            BodyKey::Root,
            argument_count,
            temporaries,
            bindings,
            family,
            false,
            Enclosing::default(),
            0,
            None,
        )
    }

    /// Parses `source` (a full, minimal `class ... ( ) ( <methods> ) : ()`
    /// module), resolves it for real via `crate::resolve`, and returns the
    /// module's instance-side method `index` plus the real bindings map it
    /// resolved under -- the same "parse a throwaway module" pattern
    /// `dispatch.rs`'s own tests use, so these tests exercise real
    /// `Binding`s rather than hand-built ones.
    pub(super) fn resolve_method(
        source: &str,
        index: usize,
    ) -> (ast::MethodDeclaration, Rc<HashMap<Span, Binding>>) {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            crate::SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let method = resolved
            .module
            .root_class
            .instance_side
            .methods()
            .nth(index)
            .expect("a method")
            .clone();
        (method, resolved.bindings.clone())
    }

    pub(super) fn method_lowerer<'a>(
        method: &ast::MethodDeclaration,
        bindings: &'a Rc<HashMap<Span, Binding>>,
    ) -> Lowerer<'a> {
        let argument_count = match &method.pattern {
            ast::MessagePattern::Unary { .. } => 0,
            ast::MessagePattern::Binary { .. } => 1,
            ast::MessagePattern::Keyword { parts, .. } => parts.len(),
        };
        lowerer_for(
            CodeKind::Method,
            argument_count,
            &method.body.temporaries,
            Vec::new(),
            &method.body.statements,
            bindings,
        )
    }

    fn return_expression(method: &ast::MethodDeclaration) -> &Expression {
        let StatementKind::Return(expression) = &method.body.statements[0].kind else {
            panic!("expected a return statement");
        };
        expression
    }

    #[test]
    fn a_literal_returns_a_fresh_scratch_register() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^42 )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings); // 0 parameters, 0 temporaries -> base 0
        let register = lowerer.lower_expression(return_expression(&method));
        assert_eq!(register, 14);
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![Instruction::LoadLiteral {
                destination: 14,
                literal: BytecodeLiteral::SmallInteger(42)
            }]
        );
        assert_eq!(code.register_count, 15);
        assert_eq!(code.kind, CodeKind::Method);
    }

    #[test]
    fn reading_a_parameter_returns_its_own_register_with_no_extra_instruction() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: x = ( ^x )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings); // 1 parameter (register 0)
        let register = lowerer.lower_expression(return_expression(&method));
        assert_eq!(
            register, 0,
            "reading a param should return its own register"
        );
        let code = lowerer.finish(method.span);
        assert!(
            code.instructions().is_empty(),
            "no instruction needed to read a param"
        );
        assert_eq!(code.argument_count, 1);
    }

    /// The value-register invariant: the register `lower_expression` returns
    /// must still hold that value when its consumer executes. A named local's
    /// own register is live storage, so an operand that has to survive an
    /// argument which can write it is copied into a scratch first.
    // spec: bytecode.instruction.move
    #[test]
    fn an_operand_that_a_later_argument_can_write_is_copied_out_of_its_local() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: x bar: y = ( ^x )
                  m = ( | t | t:: 1. ^self foo: t bar: (t:: 9) )
                ) : ()
            "},
            1,
        );
        let mut lowerer = method_lowerer(&method, &bindings); // temporary `t` is register 14
        for statement in &method.body.statements {
            lowerer.lower_statement(statement, ValueUse::Discarded);
        }
        let code = lowerer.finish(method.span);
        // An explicit `self` receiver is a depth-0 lexical send.
        let instructions = code.instructions();
        let Some(Instruction::SendLexical {
            argument_sources, ..
        }) = instructions
            .iter()
            .find(|instruction| matches!(instruction, Instruction::SendLexical { .. }))
        else {
            panic!("expected the keyword send");
        };
        assert_ne!(
            argument_sources[0], 14,
            "`t` is register 14; the first argument must not be its live register"
        );
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: argument_sources[0],
                source: 14
            }),
            "the copy out of `t` is a Move emitted before the assignment"
        );
    }

    /// ... and the fast path is kept: an operand no later operand can write
    /// still costs zero instructions.
    #[test]
    fn an_operand_no_later_argument_can_write_stays_in_its_own_register() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  m: a with: b = ( ^a foo: b bar: 3 )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings); // parameters a, b = registers 0, 1
        lowerer.lower_expression(return_expression(&method));
        let code = lowerer.finish(method.span);
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { .. })),
            "no operand needs a copy here: {:?}",
            code.instructions()
        );
        assert_eq!(
            code.instructions()
                .iter()
                .filter_map(|instruction| match instruction {
                    Instruction::SendPublic {
                        receiver_register,
                        argument_sources,
                        ..
                    } => Some((*receiver_register, argument_sources.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec![(0, vec![1, 17])],
            "receiver and first argument are read straight out of their own registers, the literal out of its slot"
        );
    }

    /// A parameter cannot be written once its activation starts (§3.6), so
    /// the send in `rest` that would force a copy out of a mutable local
    /// forces none here.
    #[test]
    fn a_parameter_operand_is_never_copied() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  m: argument = ( ^argument foo: self bar )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings); // `argument` is register 0
        lowerer.lower_expression(return_expression(&method));
        let code = lowerer.finish(method.span);
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { .. })),
            "a parameter needs no copy: {:?}",
            code.instructions()
        );
    }

    /// Likewise an immutable local: only its initializer writes it.
    #[test]
    fn an_immutable_local_operand_is_never_copied() {
        let source = indoc! {"
            class X = Object new (
            ) (
              m = ( | local = 1. | ^local foo: self bar )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // `local` is register 14
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { source: 14, .. })),
            "an immutable local needs no copy: {:?}",
            code.instructions()
        );
    }

    /// The receiver register of the one `SendPublic` whose selector is
    /// `selector`.
    fn public_receiver(code: &CompiledCode, selector: &str) -> u16 {
        let instructions = code.instructions();
        let Some(Instruction::SendPublic {
            receiver_register, ..
        }) = instructions.iter().find(
            |instruction| matches!(instruction, Instruction::SendPublic { selector: sent, .. } if sent.as_str() == selector),
        ) else {
            panic!("expected a `{selector}` send: {:?}", code.instructions())
        };
        *receiver_register
    }

    /// After closure conversion a converted closure writes no register of
    /// another activation, so a send is no longer a write of every local. A
    /// mutable local that no inlinable branch of the body assigns survives
    /// every send lowered after it, and the operand stays in its own
    /// register.
    #[test]
    fn an_operand_is_no_longer_copied_because_a_send_might_write_it() {
        let source = indoc! {"
            class X = Object new (
            ) (
              m = ( | t ::= 1. | ^t + self foo )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // `t` is register 14
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { source: 14, .. })),
            "nothing the `foo` send runs can write `t`'s register: {:?}",
            code.instructions()
        );
        assert_eq!(
            public_receiver(&code, "+"),
            14,
            "the `+` send reads `t`'s own register"
        );
    }

    /// The exception: a fallback closure writes by reference exactly the
    /// locals its inlinable branch assigns, and it can be kept and run at any
    /// later time, so any send may be the one that runs it.
    #[test]
    fn an_operand_a_branch_assigns_is_still_copied() {
        let source = indoc! {"
            class X = Object new (
            ) (
              m: c = ( | t ::= 1. | c ifTrue: [t:: 9]. ^t + self foo )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // `c` is register 0, `t` register 15
        let receiver = public_receiver(&code, "+");
        assert_ne!(
            receiver,
            15,
            "the `ifTrue:` fallback closure can write `t` from inside `foo`: {:?}",
            code.instructions()
        );
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: receiver,
                source: 15
            }),
            "the copy out of `t` is a Move: {:?}",
            code.instructions()
        );
    }

    /// And an assignment lowered between the operand and its consumer writes
    /// the register directly, whatever any closure can reach.
    #[test]
    fn an_operand_a_later_argument_assigns_is_still_copied() {
        let source = indoc! {"
            class X = Object new (
            ) (
              first: x second: y = ( ^x )
              m = ( | t ::= 1. | ^self first: t second: (t:: 9) )
            ) : ()
        "};
        let code = lower_whole_method(source, 1); // `t` is register 14
        // An explicit `self` receiver is a depth-0 lexical send.
        let instructions = code.instructions();
        let Some(Instruction::SendLexical {
            argument_sources, ..
        }) = instructions
            .iter()
            .find(|instruction| matches!(instruction, Instruction::SendLexical { .. }))
        else {
            panic!("expected the keyword send: {:?}", code.instructions());
        };
        assert_ne!(argument_sources[0], 14, "`t` is register 14");
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: argument_sources[0],
                source: 14
            }),
            "the copy out of `t` is a Move: {:?}",
            code.instructions()
        );
    }

    /// The two nested inlined loops of
    /// `goldens/language/block/writes_two_inlined_levels_deep.ns`, as a method body
    /// and as a block body. Both levels are loops on purpose: a loop's
    /// guard-failure path signals `NonBooleanReceiver`, with no closure, so no
    /// inlinable conditional assigns `t` and `branch_assigned` is false. The
    /// copy can therefore come only from resolving the assignment's target
    /// back to `t`'s own register, which is where `writes_register`'s
    /// `inlined_depth` arithmetic is.
    const TWO_INLINED_LEVELS: &str = "t + ({[outerDone] whileFalse: [
                     [innerDone] whileFalse: [innerDone:: true. t:: 30].
                     outerDone:: true]. 1} at: 2)";

    /// The register the `+` send reads its receiver out of, and the register
    /// the copy out of `t` (register 14) went into.
    fn receiver_and_copy_of_the_binary_send(code: &CompiledCode) -> (u16, u16) {
        let receiver = public_receiver(code, "+");
        let instructions = code.instructions();
        let Some(Instruction::Move { destination, .. }) = instructions
            .iter()
            .find(|instruction| matches!(instruction, Instruction::Move { source: 14, .. }))
        else {
            panic!(
                "expected a copy out of `t`'s register: {:?}",
                code.instructions()
            );
        };
        (receiver, *destination)
    }

    /// In a root body a wrong `inlined_depth` underflows `declaring_scope`'s
    /// `scopes.len() - 1 - depth` and panics, which a release build would
    /// still hit.
    #[test]
    fn an_assignment_two_inlined_levels_deep_in_a_method_copies_the_operand() {
        let source = formatdoc! {"
            class X = Object new (
            ) (
              m = (
                | t ::= 2. outerDone ::= false. innerDone ::= false. |
                ^{TWO_INLINED_LEVELS}
              )
            ) : ()
        "};
        let code = lower_whole_method(&source, 0); // `t` is register 14
        let (receiver, copy) = receiver_and_copy_of_the_binary_send(&code);
        assert_ne!(receiver, 14, "`t` is written before the `+` send reads it");
        assert_eq!(
            receiver,
            copy,
            "the `+` send reads the copy of `t`: {:?}",
            code.instructions()
        );
    }

    /// Inside a block body the scope stack is more than one frame deep, so
    /// an off-by-one does not underflow: it resolves against the enclosing
    /// frame's layout instead and answers no register of this body at all --
    /// a missed copy, and silent wrong output at exit status 0. This is the
    /// case the panic above cannot stand in for.
    #[test]
    fn an_assignment_two_inlined_levels_deep_in_a_block_copies_the_operand() {
        let source = formatdoc! {"
            class X = Object new (
            ) (
              m = (
                ^[ | t ::= 2. outerDone ::= false. innerDone ::= false. |
                   {TWO_INLINED_LEVELS}]
              )
            ) : ()
        "};
        let code = lower_whole_method(&source, 0);
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure { code: block, .. }) = instructions.first() else {
            panic!("expected the block literal: {:?}", code.instructions());
        };
        assert_eq!(
            block.copied_count, 0,
            "the block reads nothing of its method, so `t` is its register 14"
        );
        let (receiver, copy) = receiver_and_copy_of_the_binary_send(block);
        assert_ne!(receiver, 14, "`t` is written before the `+` send reads it");
        assert_eq!(
            receiver,
            copy,
            "the `+` send reads the copy of `t`: {:?}",
            block.instructions()
        );
    }

    #[test]
    fn assigning_a_named_temporary_emits_store_local_and_records_the_statement_range() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( | t | t:: 7. ^t )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings); // temporary `t` is register 0, base 1
        lowerer.lower_statement(&method.body.statements[0], ValueUse::Discarded); // `t:: 7.`
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: BytecodeLiteral::SmallInteger(7)
                },
                Instruction::StoreLocal {
                    source: 15,
                    slot: 14
                },
            ]
        );
        assert_eq!(code.register_count, 16);
        assert_eq!(code.statement_program_counter, vec![(0, 0..2)]);
    }

    #[test]
    fn scratch_registers_reset_between_statements() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( | t | t:: 1. t:: 2. ^t )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings);
        lowerer.lower_statement(&method.body.statements[0], ValueUse::Discarded);
        lowerer.lower_statement(&method.body.statements[1], ValueUse::Discarded);
        let code = lowerer.finish(method.span);
        // Both literals land in scratch register 1 -- the allocator reset
        // between statements instead of growing.
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::StoreLocal {
                    source: 15,
                    slot: 14
                },
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: BytecodeLiteral::SmallInteger(2)
                },
                Instruction::StoreLocal {
                    source: 15,
                    slot: 14
                },
            ]
        );
        assert_eq!(code.register_count, 16);
        assert_eq!(code.statement_program_counter, vec![(0, 0..2), (1, 2..4)]);
    }

    #[test]
    fn an_integer_literal_beyond_i64_lowers_to_a_large_integer_literal() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^99999999999999999999 )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings);
        lowerer.lower_expression(return_expression(&method));
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![Instruction::LoadLiteral {
                destination: 14,
                literal: BytecodeLiteral::LargeInteger(
                    crate::ArbitraryInteger::parse("99999999999999999999", 10).unwrap()
                ),
            }]
        );
    }

    #[test]
    fn a_radix_literal_is_parsed_at_compile_time() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^16rFF )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings);
        lowerer.lower_expression(return_expression(&method));
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![Instruction::LoadLiteral {
                destination: 14,
                literal: BytecodeLiteral::SmallInteger(255)
            }]
        );
    }

    #[test]
    fn an_ordinary_send_evaluates_receiver_then_arguments() {
        // `~=` rather than `+`: an integer leaf lowers to the inlined fast
        // path instead, which is a shape of its own
        // (`an_integer_addition_lowers_to_the_inlined_fast_path`).
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: x = ( ^3 ~= x )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings);
        let destination = lowerer.lower_expression(return_expression(&method));
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: BytecodeLiteral::SmallInteger(3)
                },
                Instruction::SendPublic {
                    selector: crate::Symbol::intern("~="),
                    receiver_register: 15,
                    argument_base: 16,
                    argument_sources: vec![0],
                    destination: 17,
                    call_site: CallSite { number: 0 },
                },
            ]
        );
        assert_eq!(destination, 17);
        assert_eq!(code.register_count, 18);
        assert_eq!(code.family_size, 1);
    }

    #[test]
    fn a_bare_implicit_send_lowers_to_send_lexical() {
        // `foo`'s body (`^bar`) resolves `bar` as an implicit-receiver unary
        // send at depth 0 (`bar` is a sibling method) -- `Binding::LexicalSend`.
        let source = indoc! {"
            class X = Object new (
            ) (
              bar = ( ^42 )
              foo = ( ^bar )
            ) : ()
        "};
        let (foo, bindings) = resolve_method(source, 1);
        let mut lowerer = method_lowerer(&foo, &bindings);
        let destination = lowerer.lower_expression(return_expression(&foo));
        let code = lowerer.finish(foo.span);
        assert_eq!(
            code.instructions(),
            vec![Instruction::SendLexical {
                depth: 0,
                selector: crate::Symbol::intern("bar"),
                argument_base: 14,
                argument_sources: vec![],
                destination: 14,
                call_site: CallSite { number: 0 },
            }]
        );
        assert_eq!(destination, 14);
    }

    #[test]
    fn a_keyword_implicit_send_and_a_super_send_lower_without_a_receiver_register() {
        let source = indoc! {"
            class X = Object new (
            ) (
              at: i put: v = ( ^v )
              foo = ( at: 1 put: 2. ^super printString )
            ) : ()
        "};
        let (foo, bindings) = resolve_method(source, 1);
        let mut lowerer = method_lowerer(&foo, &bindings);
        lowerer.lower_statement(&foo.body.statements[0], ValueUse::Discarded);
        let code = lowerer.finish(foo.span);
        assert!(matches!(
            &code.instruction(2),
            Instruction::SendLexical { depth: 0, selector, argument_sources, .. }
                if selector.as_str() == "at:put:" && argument_sources.len() == 2
        ));
        let (foo, bindings) = resolve_method(source, 1);
        let mut lowerer = method_lowerer(&foo, &bindings);
        lowerer.lower_expression(match &foo.body.statements[1].kind {
            StatementKind::Return(expression) => expression,
            _ => panic!(),
        });
        let code = lowerer.finish(foo.span);
        assert!(matches!(
            &code.instruction(0),
            Instruction::SendSuper { selector, argument_sources, destination: 14, .. }
                if selector.as_str() == "printString" && argument_sources.is_empty()
        ));
    }

    #[test]
    fn a_slot_assignment_lowers_to_a_setter_lexical_send() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              bump = ( n:: n + 1 )
            ) : ()
        "};
        let (bump, bindings) = resolve_method(source, 0);
        let mut lowerer = method_lowerer(&bump, &bindings);
        lowerer.lower_statement(&bump.body.statements[0], ValueUse::Discarded);
        let code = lowerer.finish(bump.span);
        assert!(matches!(
            code.instructions().last(),
            Some(Instruction::SendLexical { depth: 0, selector, argument_sources, .. })
                if selector.as_str() == "n:" && argument_sources.len() == 1
        ));
    }

    /// The argument register of every `n:` setter send in `code`, in order.
    fn setter_arguments(code: &CompiledCode) -> Vec<u16> {
        code.instructions()
            .iter()
            .filter_map(|instruction| match instruction {
                Instruction::SendLexical {
                    selector,
                    argument_sources,
                    ..
                } if selector.as_str() == "n:" => Some(argument_sources[0]),
                _ => None,
            })
            .collect()
    }

    /// The copy `lower_setter_assign` makes for a setter send protects the
    /// assignment's *value* from the user code that setter runs, which can
    /// write the local before anything reads the value -- even a consumer
    /// that is the very next instruction. Only where nothing reads the value
    /// is the copy pure overhead: one instruction, and one more register in
    /// every activation's `temporaries`. This test pins the cheap form for a
    /// statement; the tests after it pin the copy for each position that
    /// reads the value, and `ns-cli`'s
    /// `an_assignment_through_a_setter_answers_the_value_before_the_setter_ran`
    /// pins what a program observes.
    ///
    /// `true ifTrue: [t:: 2]` is what makes the copy possible at all after
    /// closure conversion: it is the fallback closure of an inlined
    /// conditional that writes `t`, by reference, from inside the setter
    /// (`docs/design/execution.md`, "Fewer protective copies"). Without it
    /// neither this test nor the next would copy, and the pair would not
    /// contrast.
    #[test]
    fn a_slot_assignment_in_statement_position_does_not_copy_its_value() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              m = ( | t | t:: 1. true ifTrue: [t:: 2]. n:: t )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // temporary `t` is register 0
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { source: 14, .. })),
            "nothing reads the assignment's value, so it needs no copy: {:?}",
            code.instructions()
        );
        assert_eq!(
            setter_arguments(&code),
            vec![14],
            "the setter takes `t`'s own register"
        );
    }

    #[test]
    fn a_returned_slot_assignment_copies_its_value_out_of_the_local() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              m = ( | t | t:: 1. true ifTrue: [t:: 2]. ^n:: t )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // temporary `t` is register 0
        let [copy] = setter_arguments(&code)[..] else {
            panic!("expected one setter send: {:?}", code.instructions());
        };
        assert_ne!(copy, 0, "the setter can write `t` before `Return` reads");
        assert!(code.instructions().contains(&Instruction::Move {
            destination: copy,
            source: 14
        }));
        assert_eq!(
            code.instructions().last(),
            Some(&Instruction::Return { register: copy })
        );
    }

    #[test]
    fn a_slot_initializer_that_assigns_a_slot_copies_its_value_out_of_the_local() {
        // A method body stands in for the initializer expressions, as in
        // `a_slot_initializer_is_one_statement_ending_in_initialize_slot`; the
        // mutable temporary gives the assignment a named local to hand on --
        // a parameter would need no copy at all
        // (`a_slot_initializer_that_assigns_a_parameter_copies_nothing`).
        // Lowering an `Initializer` from a method's own temporaries is an
        // artificial shape -- a real initializer has no locals of its own --
        // used here only to pin `materialize`'s copy mechanism generically,
        // independent of `CodeKind`. The first initializer is what makes `p`
        // one a fallback closure can write, and so the copy possible at all
        // (`a_slot_assignment_in_statement_position_does_not_copy_its_value`).
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              foo: c = ( | p | c ifTrue: [p:: 1]. ^n:: p )
            ) : ()
        "};
        let (method, bindings) = resolve_method(source, 0);
        let initializers: Vec<&Expression> = method
            .body
            .statements
            .iter()
            .map(|statement| match &statement.kind {
                StatementKind::Expression(expression) | StatementKind::Return(expression) => {
                    expression
                }
            })
            .collect();
        let mut lowerer = lowerer_for(
            CodeKind::Initializer,
            1, // `c` is the factory parameter, register 0
            &method.body.temporaries,
            initializers.clone(),
            &[],
            &bindings,
        );
        lowerer.lower_slot_initializer(initializers[0], 3, Span::new(0, 0));
        lowerer.lower_slot_initializer(initializers[1], 4, Span::new(0, 0));
        let code = lowerer.finish(method.span);
        let [copy] = setter_arguments(&code)[..] else {
            panic!("expected one setter send: {:?}", code.instructions());
        };
        assert_ne!(
            copy, 1,
            "the setter can write `p` before `InitializeSlot` reads"
        );
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: copy,
                source: 15
            }),
            "the copy out of `p` is a Move: {:?}",
            code.instructions()
        );
        assert_eq!(
            code.instructions().last(),
            Some(&Instruction::InitializeSlot {
                source: copy,
                own_index: 4
            })
        );
    }

    /// A parameter needs no copy even here: nothing but its own
    /// initialization can write it (`a_parameter_operand_is_never_copied`),
    /// so the setter send reads it straight out of its own register.
    #[test]
    fn a_slot_initializer_that_assigns_a_parameter_copies_nothing() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              foo: p = ( ^n:: p )
            ) : ()
        "};
        let (method, bindings) = resolve_method(source, 0);
        let mut lowerer = lowerer_for(
            CodeKind::Initializer,
            1,
            &[],
            vec![return_expression(&method)],
            &[],
            &bindings,
        );
        lowerer.lower_slot_initializer(return_expression(&method), 4, Span::new(0, 0));
        let code = lowerer.finish(method.span);
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { .. })),
            "a parameter needs no copy: {:?}",
            code.instructions()
        );
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::SendLexical {
                    depth: 0,
                    selector: crate::Symbol::intern("n:"),
                    argument_base: 15,
                    argument_sources: vec![0],
                    destination: 16,
                    call_site: CallSite { number: 0 },
                },
                Instruction::InitializeSlot {
                    source: 0,
                    own_index: 4
                },
            ]
        );
    }

    /// A block answers its last statement's value, so that statement's
    /// assignment is copied; an earlier statement's is not. `t` is a mutable
    /// block-local temporary, not a parameter: a parameter would need no
    /// copy at all (`a_parameter_operand_is_never_copied`). The block's
    /// `true ifTrue: [t:: 1]` is what makes `t` one a fallback closure can
    /// write, and so the copy possible at all
    /// (`a_slot_assignment_in_statement_position_does_not_copy_its_value`);
    /// its receiver is a literal so that the block captures nothing and `t`
    /// stays the block's register 14, its first above the header's numbers.
    #[test]
    fn a_blocks_last_slot_assignment_copies_its_value_and_an_earlier_one_does_not() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              m = ( ^[ | t | true ifTrue: [t:: 1]. n:: t. n:: t] )
            ) : ()
        "};
        let code = lower_whole_method(source, 0);
        let Instruction::MakeClosure { code: block, .. } = &code.instruction(0) else {
            panic!("expected the block literal: {:?}", code.instructions());
        };
        let [discarded, read] = setter_arguments(block)[..] else {
            panic!("expected two setter sends: {:?}", block.instructions());
        };
        assert_eq!(
            discarded, 14,
            "the first value is discarded: `t`'s own register"
        );
        assert_ne!(read, 14, "the block answers the second value");
        assert!(block.instructions().contains(&Instruction::Move {
            destination: read,
            source: 14
        }));
        assert_eq!(
            block.instructions().last(),
            Some(&Instruction::ImplicitReturn { register: read })
        );
    }

    /// A block parameter is read-only exactly like a method parameter
    /// (`a_parameter_operand_is_never_copied`): `lower_block_literal` builds
    /// its own `Lowerer` with its own `read_only_locals`, so the second
    /// setter send here reads `t` straight out of its own register too.
    #[test]
    fn a_block_parameter_operand_is_never_copied() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              m = ( ^[:t | n:: t. n:: t] )
            ) : ()
        "};
        let code = lower_whole_method(source, 0);
        let Instruction::MakeClosure { code: block, .. } = &code.instruction(0) else {
            panic!("expected the block literal: {:?}", code.instructions());
        };
        assert!(
            !block
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::Move { source: 0, .. })),
            "a block parameter needs no copy: {:?}",
            block.instructions()
        );
        assert_eq!(
            setter_arguments(block),
            vec![0, 0],
            "both setter sends read `t`'s own register directly"
        );
    }

    /// An inlined block's last statement is read exactly when the inlined
    /// form's own value is -- a loop condition always, a loop body never.
    /// The leading `true ifTrue: [t:: 1]` is what makes `t` one a fallback
    /// closure can write, and so the copy possible at all
    /// (`a_slot_assignment_in_statement_position_does_not_copy_its_value`).
    #[test]
    fn an_inlined_blocks_last_slot_assignment_is_copied_only_when_its_value_is_read() {
        let source = indoc! {"
            class X = Object new (
              | n ::= 0. |
            ) (
              discarded: c = ( | t | true ifTrue: [t:: 1]. c ifTrue: [n:: t] ifFalse: [n:: t]. c and: [n:: t] )
              returned: c = ( | t | true ifTrue: [t:: 1]. ^c ifTrue: [n:: t] ifFalse: [n:: t] )
              returnedAnd: c = ( | t | true ifTrue: [t:: 1]. ^c and: [n:: t] )
              loop = ( | t | true ifTrue: [t:: 1]. [n:: t] whileTrue: [n:: t] )
            ) : ()
        "};
        // `c` is register 0 and `t` register 15; `loop`'s `t` is register 14.
        let discarded = lower_whole_method(source, 0);
        assert_eq!(setter_arguments(&discarded), vec![15, 15, 15]);
        for (index, count) in [(1, 2), (2, 1)] {
            let returned = lower_whole_method(source, index);
            let arguments = setter_arguments(&returned);
            assert_eq!(arguments.len(), count);
            assert!(
                arguments.iter().all(|&argument| argument > 15),
                "the send's value is read, so each branch's is: {:?}",
                returned.instructions()
            );
        }
        let loop_code = lower_whole_method(source, 3);
        let [condition, body] = setter_arguments(&loop_code)[..] else {
            panic!("expected two setter sends: {:?}", loop_code.instructions());
        };
        assert_ne!(condition, 14, "the guard reads the condition's value");
        assert_eq!(body, 14, "nothing reads the loop body's value");
    }

    /// §5.7: a name no enclosing declaration declares is `self
    /// Array`, which `Object`'s accessor answers (§3.2) -- a
    /// depth-0 lexical send, never a constant load.
    #[test]
    fn a_bare_builtin_class_name_lowers_to_a_self_send() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo = ( ^Array )
            ) : ()
        "};
        let (foo, bindings) = resolve_method(source, 0);
        let mut lowerer = method_lowerer(&foo, &bindings);
        let destination = lowerer.lower_expression(return_expression(&foo));
        let code = lowerer.finish(foo.span);
        let [
            Instruction::SendLexical {
                depth: 0,
                selector,
                argument_sources,
                destination: send_destination,
                ..
            },
        ] = &code.instructions()[..]
        else {
            panic!(
                "expected one depth-0 lexical send: {:?}",
                code.instructions()
            );
        };
        assert_eq!(selector.as_str(), "Array");
        assert!(argument_sources.is_empty());
        assert_eq!(*send_destination, destination);
    }

    #[test]
    fn a_cascade_reuses_one_receiver_register_across_every_message() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo = ( | c | c:: List new. c add: 1; add: 2 )
            ) : ()
        "};
        let (foo, bindings) = resolve_method(source, 0);
        let mut lowerer = method_lowerer(&foo, &bindings); // temporary `c` is register 14
        lowerer.lower_statement(&foo.body.statements[0], ValueUse::Discarded);
        lowerer.lower_statement(&foo.body.statements[1], ValueUse::Discarded);
        let code = lowerer.finish(foo.span);
        let receiver_registers: Vec<u16> = code
            .instructions()
            .iter()
            .filter_map(|instruction| match instruction {
                Instruction::SendPublic {
                    receiver_register, ..
                } => Some(*receiver_register),
                _ => None,
            })
            .collect();
        // `List new`, then the cascade's two `add:` sends.
        assert_eq!(receiver_registers.len(), 3);
        // Nothing the `add:` sends run can write `c`'s register -- no
        // inlinable branch of this body assigns it, so no fallback closure
        // reaches it -- so the cascade reads `c` itself.
        assert_eq!(
            receiver_registers[1],
            14,
            "the cascade receiver is `c`'s own register: {:?}",
            code.instructions()
        );
        assert_eq!(
            receiver_registers[1], receiver_registers[2],
            "both cascade sends share one receiver register"
        );
        // Four call sites: `self List` (§5.7), `new` and the two
        // `add:` sends.
        assert_eq!(code.family_size, 4);
    }

    /// The registers the cascade's `add:` sends read their receiver out of.
    fn cascade_receivers(code: &CompiledCode) -> (u16, u16) {
        let receiver_registers: Vec<u16> = code
            .instructions()
            .iter()
            .filter_map(|instruction| match instruction {
                Instruction::SendPublic {
                    selector,
                    receiver_register,
                    ..
                } if selector.as_str() == "add:" => Some(*receiver_register),
                _ => None,
            })
            .collect();
        let [first, second] = receiver_registers[..] else {
            panic!(
                "expected the cascade's two sends: {:?}",
                code.instructions()
            );
        };
        (first, second)
    }

    /// When a fallback closure *can* write the receiver's local, the sends
    /// between the cascade's messages can run it, so the receiver is copied
    /// out first and every message still shares that one register.
    #[test]
    fn a_cascade_receiver_a_branch_assigns_is_copied_out_of_its_local() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo = (
                | c |
                c:: List new.
                true ifTrue: [c:: List new].
                c add: 1; add: 2
              )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // temporary `c` is register 0
        let (first, second) = cascade_receivers(&code);
        assert_ne!(first, 0, "the receiver must not be `c`'s own live register");
        assert_eq!(first, second, "both cascade sends share one register");
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: first,
                source: 14
            }),
            "the copy out of `c` is a Move: {:?}",
            code.instructions()
        );
    }

    /// And the arguments of *every* message are lowered before the last send
    /// reads the receiver, not only the first's -- so an assignment in a
    /// later message's argument copies the receiver out just as one in the
    /// first message's does.
    #[test]
    fn a_cascade_receiver_a_later_messages_argument_assigns_is_copied_out_of_its_local() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo = (
                | c |
                c:: List new.
                c add: 1; add: (c:: List new)
              )
            ) : ()
        "};
        let code = lower_whole_method(source, 0); // temporary `c` is register 0
        let (first, second) = cascade_receivers(&code);
        assert_ne!(first, 0, "the receiver must not be `c`'s own live register");
        assert_eq!(first, second, "both cascade sends share one register");
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: first,
                source: 14
            }),
            "the copy out of `c` is a Move: {:?}",
            code.instructions()
        );
    }

    #[test]
    fn hops_count_only_frame_scopes_within_the_depth() {
        let frame = ScopeKind::Frame { key: BodyKey::Root };
        let inlined = ScopeKind::Inlined {
            span: Span::new(0, 0),
        };
        // [Frame, Inlined, Frame] innermost-last: from the innermost frame,
        // resolver depth 2 (block -> inlined -> method) names scope 0, and
        // one frame stands above it.
        assert_eq!(hops_above(&[frame, inlined, frame], 0), 1);
        // From directly inside an inlined block, depth 1 is the enclosing
        // frame's own registers: zero hops.
        assert_eq!(hops_above(&[frame, inlined], 0), 0);
        // No inlining anywhere: hops == depth.
        assert_eq!(hops_above(&[frame, frame, frame], 0), 2);
        assert_eq!(hops_above(&[frame], 0), 0);
    }

    fn lower_whole_method(source: &str, index: usize) -> CompiledCode {
        let (method, bindings) = resolve_method(source, index);
        let mut lowerer = method_lowerer(&method, &bindings);
        lowerer.lower_local_initializers(&method.body.temporaries);
        lowerer.lower_body(&method.body.statements);
        lowerer.finish(method.span)
    }

    #[test]
    fn a_method_with_no_explicit_return_implicitly_returns_self() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( 1 + 1 )
                ) : ()
            "},
            0,
        );
        assert_eq!(
            &code.instructions()[code.instructions().len() - 2..],
            &[
                Instruction::LoadSelf { destination: 17 },
                Instruction::ImplicitReturn { register: 17 }
            ]
        );
    }

    #[test]
    fn an_explicit_method_return_is_a_plain_return_with_nothing_appended() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^1 )
                ) : ()
            "},
            0,
        );
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::Return { register: 14 },
            ]
        );
    }

    // spec: bytecode.instruction.make-closure
    #[test]
    fn a_block_literal_compiles_to_its_own_code_carried_by_make_closure() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^[ :x | x ] )
                ) : ()
            "},
            0,
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure {
            destination: 14,
            parameters,
            code: block,
            copied,
        }) = instructions.first()
        else {
            panic!(
                "expected a MakeClosure instruction, got {:?}",
                code.instructions()
            );
        };
        assert_eq!(parameters.as_slice(), &[crate::Symbol::intern("x")]);
        assert!(
            copied.is_empty(),
            "the block captures nothing, so it is handed nothing"
        );
        assert_eq!(block.kind, CodeKind::Block);
        assert_eq!(block.argument_count, 1);
        // `x` is the block's own register 0: read with no instruction, then
        // returned as the block's implicit value.
        assert_eq!(
            block.instructions(),
            vec![Instruction::ImplicitReturn { register: 0 }]
        );
        assert_eq!(block.statement_program_counter, vec![(0, 0..0)]);
    }

    /// A family's sends are numbered densely in the order they are emitted,
    /// blocks included, and every body records one past the highest number in
    /// itself and the blocks nested in it (`docs/design/dispatch.md`, "Code
    /// families").
    // spec: bytecode.call-site
    #[test]
    fn a_family_numbers_its_sends_densely_across_nested_blocks() {
        let source = indoc! {"
            class Subject = Object new (
            ) (
              public run: items = (
                items size.
                items do: [:each | each printString. [:inner | inner foo] value: each].
                ^items isEmpty
              )
            ) : ()
        "};
        let code = lower_whole_method(source, 0);
        let numbers = |code: &CompiledCode| -> Vec<u32> {
            code.instructions()
                .iter()
                .filter_map(Instruction::call_site)
                .map(|site| site.number)
                .collect()
        };
        let first_block = |code: &CompiledCode| -> Rc<CompiledCode> {
            code.instructions()
                .iter()
                .find_map(|instruction| match instruction {
                    Instruction::MakeClosure { code: block, .. } => Some(block.clone()),
                    _ => None,
                })
                .expect("the body creates a block")
        };
        // Emission order: `size` 0; the `do:` block's `printString` 1; the inner
        // block's `foo` 2, lowered when its literal is reached; `value:` 3;
        // `do:` 4, after its block literal; `isEmpty` 5. Verified against
        // `ns-next-analyzer disasm` on START when the plan was written.
        assert_eq!(numbers(&code), vec![0, 4, 5]);
        assert_eq!(code.family_size, 6);
        let block = first_block(&code);
        assert_eq!(numbers(&block), vec![1, 3]);
        assert_eq!(block.family_size, 4);
        let inner = first_block(&block);
        assert_eq!(numbers(&inner), vec![2]);
        assert_eq!(inner.family_size, 3);
    }

    /// The same source as the by-reference model's own test: the block reads
    /// `x` out of its own copied register and writes `t` through the vector
    /// the method built for it, with no frame hop at all.
    // spec: bytecode.instruction.make-vector
    // spec: bytecode.instruction.load-vector
    // spec: bytecode.instruction.store-vector
    #[test]
    fn a_block_reads_a_copied_value_and_writes_through_its_scopes_vector() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: x = ( | t | ^[ t:: x ] )
                ) : ()
            "},
            0,
        );
        // `x` is r0, `t` is r15 (unused: it lives in the vector), the
        // vector is r16.
        assert_eq!(
            code.instruction(0),
            Instruction::MakeVector {
                destination: 16,
                size: 1
            }
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure {
            code: block,
            copied,
            ..
        }) = instructions.get(1)
        else {
            panic!()
        };
        // The parameter's own register, then the vector register, which
        // the block holds in its first two registers above the header.
        assert_eq!(*copied, vec![0, 16]);
        assert_eq!(block.copied_count, 2);
        assert_eq!(block.outer_reach, 0);
        assert_eq!(
            block.instructions(),
            vec![
                Instruction::StoreVector {
                    vector: 15,
                    index: 0,
                    source: 14
                }, // t:: x
                Instruction::ImplicitReturn { register: 14 },
            ]
        );
    }

    #[test]
    fn a_block_reads_a_copied_variable_as_its_own_register() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: x = ( ^[x] )
                ) : ()
            "},
            0,
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure {
            code: block,
            copied,
            ..
        }) = instructions.first()
        else {
            panic!()
        };
        assert_eq!(*copied, vec![0]); // the parameter's own register
        assert_eq!(block.copied_count, 1);
        assert_eq!(
            block.instructions(),
            vec![Instruction::ImplicitReturn { register: 14 }]
        );
        assert_eq!(block.outer_reach, 0);
    }

    #[test]
    fn a_block_that_writes_shares_its_scopes_vector() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( | t | ^[t:: 1] )
                ) : ()
            "},
            0,
        );
        assert_eq!(
            code.instruction(0),
            Instruction::MakeVector {
                destination: 15,
                size: 1
            }
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure {
            code: block,
            copied,
            ..
        }) = instructions.get(1)
        else {
            panic!()
        };
        assert_eq!(*copied, vec![15]); // the vector register
        assert_eq!(
            block.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::StoreVector {
                    vector: 14,
                    index: 0,
                    source: 15
                },
                Instruction::ImplicitReturn { register: 15 },
            ]
        );
    }

    /// Checks `code`, and every block it makes, against the rule that an
    /// indirection vector is never a value: `handed` are the registers its
    /// maker handed it a vector in, and with the ones its own `MakeVector`s
    /// write, nothing else writes them and only a vector instruction, as
    /// its vector, and a closure's creation, which hands the vector on,
    /// read them.
    fn assert_vectors_are_no_values(code: &CompiledCode, handed: &[u16]) {
        let instructions = code.instructions();
        let mut vectors = handed.to_vec();
        for instruction in &instructions {
            if let Instruction::MakeVector { destination, .. } = instruction {
                vectors.push(*destination);
            }
        }
        for instruction in &instructions {
            if let Some(written) = crate::bytecode::register_written(instruction) {
                assert!(
                    !vectors.contains(&written)
                        || matches!(instruction, Instruction::MakeVector { .. }),
                    "{instruction:?} overwrites the vector in register {written}"
                );
            }
            for read in crate::bytecode::registers_read(instruction) {
                if !vectors.contains(&read) {
                    continue;
                }
                let as_vector = match instruction {
                    Instruction::LoadVector { vector, .. } => *vector == read,
                    Instruction::StoreVector { vector, source, .. } => {
                        *vector == read && *source != read
                    }
                    Instruction::MakeClosure { copied, .. } => copied.contains(&read),
                    _ => false,
                };
                assert!(
                    as_vector,
                    "{instruction:?} reads the vector in register {read} as a value"
                );
            }
            if let Instruction::MakeClosure {
                code: block,
                copied,
                ..
            } = instruction
            {
                let handed_on: Vec<u16> = copied
                    .iter()
                    .enumerate()
                    .filter(|(_, source)| vectors.contains(source))
                    .map(|(position, _)| {
                        block.argument_count
                            + crate::bytecode::HEADER_REGISTERS
                            + u16::try_from(position).expect("a block copies few registers")
                    })
                    .collect();
                assert_vectors_are_no_values(block, &handed_on);
            }
        }
    }

    /// A local a block writes after its capture lives in an indirection
    /// vector, which is never a value: in the method and in the block,
    /// only the vector instructions and the closure's creation read the
    /// vector's register, and nothing writes the local's own register, so
    /// it stays nil.
    // spec: vm.compiler.vector-never-a-value
    #[test]
    fn an_indirection_vector_is_read_only_as_a_vector() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo = ( | t b | t:: 1. b:: [ t:: t + 1 ]. b value. ^t + 1 )
            ) : ()
        "};
        let (method, bindings) = resolve_method(source, 0);
        let mut lowerer = method_lowerer(&method, &bindings);
        // `t`'s own register, as the body's layout places it.
        let own_register = lowerer
            .layout
            .local_register(super::super::temporary_index(lowerer.argument_count, 0));
        assert_ne!(
            Some(own_register),
            lowerer.layout.vector_register,
            "`t` has a register of its own beside the vector's"
        );
        lowerer.lower_local_initializers(&method.body.temporaries);
        lowerer.lower_body(&method.body.statements);
        let code = lowerer.finish(method.span);
        assert!(
            own_register < code.register_count,
            "`t`'s own register is one of the body's"
        );
        assert!(
            code.instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::MakeVector { .. })),
            "`t` lives in a vector"
        );
        let block = code
            .instructions()
            .iter()
            .find_map(|instruction| match instruction {
                Instruction::MakeClosure { code: block, .. } => Some(block.clone()),
                _ => None,
            })
            .expect("the method makes the block");
        assert!(
            block
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::StoreVector { .. })),
            "the block writes `t` through the vector it is handed"
        );
        assert_vectors_are_no_values(&code, &[]);
        assert!(
            code.instructions()
                .iter()
                .all(|instruction| crate::bytecode::register_written(instruction)
                    != Some(own_register)),
            "the vector variable's own register stays nil"
        );
    }

    #[test]
    fn a_doubly_nested_block_is_handed_the_variable_by_the_block_between() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: x = ( ^[[x]] )
                ) : ()
            "},
            0,
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure {
            code: outer,
            copied,
            ..
        }) = instructions.first()
        else {
            panic!()
        };
        assert_eq!(*copied, vec![0]);
        let instructions = outer.instructions();
        let Some(Instruction::MakeClosure {
            code: inner,
            copied: inner_copied,
            ..
        }) = instructions.first()
        else {
            panic!()
        };
        // The middle block holds it in its own first copied register.
        assert_eq!(*inner_copied, vec![14]);
        assert_eq!(
            inner.instructions(),
            vec![Instruction::ImplicitReturn { register: 14 }]
        );
    }

    #[test]
    fn the_fallback_closure_of_an_inlined_conditional_stays_by_reference() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo: c = ( | t | c ifTrue: [t:: 1]. ^t )
                ) : ()
            "},
            0,
        );
        let fallback = code
            .instructions()
            .iter()
            .find_map(|instruction| match instruction {
                Instruction::MakeClosure {
                    code: block,
                    copied,
                    ..
                } => {
                    assert!(copied.is_empty());
                    Some(block.clone())
                }
                _ => None,
            })
            .expect("the fallback path builds a real closure");
        assert!(fallback.instructions().iter().any(|instruction| matches!(
            instruction,
            Instruction::StoreOuterLocal {
                depth: 1,
                index: 15,
                ..
            }
        )));
        assert_eq!(fallback.outer_reach, 1);
        // Nothing captured `t`, so it stays a register.
        assert!(
            !code
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::MakeVector { .. }))
        );
    }

    #[test]
    fn a_return_inside_a_block_is_a_non_local_return() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^[ ^1 ] )
                ) : ()
            "},
            0,
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure { code: block, .. }) = instructions.first() else {
            panic!()
        };
        assert_eq!(
            block.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::NonLocalReturn { register: 14 },
            ]
        );
    }

    #[test]
    fn an_empty_block_returns_nil_and_a_multi_statement_block_returns_its_last_value() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( [ ] value. ^[ 1. 2 ] value )
                ) : ()
            "},
            0,
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure { code: empty, .. }) = instructions.first() else {
            panic!()
        };
        assert_eq!(
            empty.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::Nil
                },
                Instruction::ImplicitReturn { register: 14 }
            ]
        );
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure { code: two, .. }) = instructions.get(2) else {
            panic!("{:?}", code.instructions())
        };
        assert_eq!(
            two.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::SmallInteger(2)
                },
                Instruction::ImplicitReturn { register: 14 },
            ]
        );
    }

    #[test]
    fn an_empty_inlined_block_yields_nil() {
        // A literally empty inlined block: `lower_inline_block_body`'s "no
        // statements" path (`result` stays `None`, falling back to
        // `emit_nil`), which no other test reaches directly.
        let code = compile_foo("x ifTrue: [] ifFalse: [2]");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::LoadLiteral {
                literal: BytecodeLiteral::Nil,
                ..
            }
        )));
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::LoadLiteral {
                literal: BytecodeLiteral::SmallInteger(2),
                ..
            }
        )));
    }

    #[test]
    fn a_dynamic_array_literal_lowers_to_make_array() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^{ 1. 2. 3 } )
                ) : ()
            "},
            0,
        );
        let mut lowerer = method_lowerer(&method, &bindings);
        let destination = lowerer.lower_expression(return_expression(&method));
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: BytecodeLiteral::SmallInteger(2)
                },
                Instruction::LoadLiteral {
                    destination: 16,
                    literal: BytecodeLiteral::SmallInteger(3)
                },
                Instruction::MakeArray {
                    destination: 17,
                    element_registers: vec![14, 15, 16]
                },
            ]
        );
        assert_eq!(destination, 17);
    }

    #[test]
    fn an_initializer_discards_a_top_level_return_and_always_returns_self() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^1 )
                ) : ()
            "},
            0,
        );
        // Reuse `foo`'s `^1` as if it were an initializer expression: kind Initializer, 0 arguments.
        let mut lowerer = lowerer_for(
            CodeKind::Initializer,
            0,
            &[],
            Vec::new(),
            &method.body.statements,
            &bindings,
        );
        lowerer.lower_body(&method.body.statements);
        let code = lowerer.finish(method.span);
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: BytecodeLiteral::SmallInteger(1)
                },
                Instruction::LoadSelf { destination: 15 },
                Instruction::ImplicitReturn { register: 15 },
            ]
        );
    }

    // spec: bytecode.instruction.initialize-slot
    #[test]
    fn a_slot_initializer_is_one_statement_ending_in_initialize_slot() {
        let (method, bindings) = resolve_method(
            indoc! {"
                class X = Object new (
                ) (
                  foo = ( ^6 * 7 )
                ) : ()
            "},
            0,
        );
        let initializer = return_expression(&method);
        let mut lowerer = lowerer_for(
            CodeKind::Initializer,
            0,
            &[],
            vec![initializer],
            &[],
            &bindings,
        );
        lowerer.lower_slot_initializer(initializer, 4, Span::new(0, 0));
        let code = lowerer.finish(method.span);
        // `6`, `7`, the inlined `*` with its guard and its fallback send,
        // then the field write: six instructions, all one statement.
        assert!(matches!(
            code.instructions().last(),
            Some(Instruction::InitializeSlot {
                source: 16,
                own_index: 4
            })
        ));
        assert_eq!(code.statement_program_counter, vec![(0, 0..6)]);
    }

    /// Compiles `foo: x = ( ^<body> )` and returns the method's code.
    fn compile_foo(body: &str) -> CompiledCode {
        let full = formatdoc! {"
            class X = Object new (
            ) (
              foo: x = ( ^{body} )
            ) : ()
        "};
        lower_whole_method(&full, 0)
    }

    fn has<F: Fn(&Instruction) -> bool>(code: &CompiledCode, predicate: F) -> bool {
        code.instructions().iter().any(predicate)
    }

    /// Lowers `method` of a nested class `C` in a kernel-shaped module that
    /// `resolve_kernel` resolved, so that its sends to `vmMirror` carry
    /// `Binding::MirrorSend`.
    fn lower_kernel_method(method: &str) -> CompiledCode {
        let source = formatdoc! {"
            class K vmMirror: theMirror = Object new (
              | private vmMirror = theMirror. |
            ) (
              class C = Object new () (
                {method}
              )
            ) : ()
        "};
        let module = ns_syntax::parse(&source).expect("parse");
        let Ok(resolved) = crate::resolver::resolve_kernel(
            module,
            Rc::from(source.as_str()),
            crate::SourceOrigin::File(PathBuf::from("t.ns")),
        ) else {
            panic!("the kernel-shaped module resolves");
        };
        let method = resolved
            .module
            .root_class
            .instance_side
            .nested_classes()
            .next()
            .expect("a nested class")
            .instance_side
            .methods()
            .next()
            .expect("a method");
        let mut lowerer = method_lowerer(method, &resolved.bindings);
        lowerer.lower_local_initializers(&method.body.temporaries);
        lowerer.lower_body(&method.body.statements);
        lowerer.finish(method.span)
    }

    /// The failure block is code at `failure`, not a closure: the send
    /// evaluates the mirror, the subject and the leaf's argument, then either
    /// jumps over the block or runs it in this body, where its `^` returns
    /// from the method.
    // spec: bytecode.instruction.send-mirror
    #[test]
    fn a_mirror_send_lowers_its_failure_block_inline() {
        let code = lower_kernel_method(
            "foo: argument = ( ^vmMirror string: self concatenate: argument ifFail: [^nil] )",
        );
        let primitive =
            crate::builtins::primitive::mirror_primitive_named("string:concatenate:ifFail:")
                .expect("the mirror has string:concatenate:ifFail:");
        let expected = vec![
            Instruction::SendLexical {
                depth: 1,
                selector: crate::Symbol::intern("vmMirror"),
                argument_base: 15,
                argument_sources: vec![],
                destination: 15,
                call_site: CallSite { number: 0 },
            },
            Instruction::LoadSelf { destination: 16 },
            // The leaf's argument is the parameter, which the send copies
            // into its slot, r3.
            Instruction::SendMirror {
                primitive,
                mirror_register: 15,
                subject_register: 16,
                argument_base: 17,
                argument_sources: vec![0],
                destination: 18,
                failure: 4,
            },
            Instruction::Jump { target: 8 },
            Instruction::LoadLiteral {
                destination: 19,
                literal: BytecodeLiteral::Nil,
            },
            Instruction::Return { register: 19 },
            Instruction::LoadLiteral {
                destination: 20,
                literal: BytecodeLiteral::Nil,
            },
            Instruction::Move {
                destination: 18,
                source: 20,
            },
            Instruction::Return { register: 18 },
        ];
        assert_eq!(code.instructions(), expected, "{:#?}", code.instructions());
        // The one call site is `vmMirror`'s lexical send: `SendMirror`
        // carries none, since nothing about it is looked up at run time.
        assert_eq!(code.family_size, 1);
        assert_eq!(code.outer_reach, 0);
    }

    /// A mirror send's failure block is lowered into this body with the
    /// initializers of its temporaries, so an initializer that assigns a
    /// local read before the send as an operand makes the operand a copy:
    /// the array's first element is not `x`'s own register, which its last
    /// element reads after the send.
    // spec: vm.compiler.value-register
    #[test]
    fn an_initializer_in_a_mirror_sends_failure_block_copies_an_operand_it_assigns() {
        let code = lower_kernel_method(indoc! {"
            foo: argument = (
              | x ::= 1. |
              ^{x. vmMirror string: self concatenate: argument ifFail: [ | t = x:: 5. | nil ]. x}
            )
        "});
        let instructions = code.instructions();
        let Some(Instruction::MakeArray {
            element_registers, ..
        }) = instructions
            .iter()
            .find(|instruction| matches!(instruction, Instruction::MakeArray { .. }))
        else {
            panic!("expected the array: {instructions:?}");
        };
        let (first, own) = (element_registers[0], element_registers[2]);
        assert_ne!(
            first, own,
            "the initializer writes `x` before the array reads its first element: {instructions:?}"
        );
        assert!(
            instructions.contains(&Instruction::Move {
                destination: first,
                source: own
            }),
            "the first element is a copy out of `x`: {instructions:?}"
        );
    }

    /// The instance initializer and a lazy slot's getter run against the
    /// level's own slots; an ordinary method does not.
    // spec: bytecode.instruction.return-slot-if-filled
    #[test]
    fn an_initializer_and_a_lazy_getter_address_their_own_slots_and_a_method_does_not() {
        let source = indoc! {"
            class X = Object new (
              | a = 1. |
            ) (
              lazy b = 2.

              m = ( ^a )
            ) : ()
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(
            module,
            Rc::from(source),
            crate::SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter = crate::Interpreter::bootstrap();
        let class = interpreter.load_module(&resolved);
        let mixin = interpreter.enter(|mutator| {
            let crate::ValueKind::Object(object) = mutator.fetch(&class).kind() else {
                panic!("expected a class object");
            };
            mutator
                .heap()
                .class_application(object)
                .expect("a class")
                .mixin
                .clone()
        });
        let initializer = mixin.initializer_code.as_ref().expect("an initializer");
        assert!(initializer.addresses_own_slots);
        let flag_of = |selector: &str| {
            mixin
                .compiled_methods()
                .find(|method| method.selector.as_str() == selector)
                .unwrap_or_else(|| panic!("a method {selector}"))
                .code
                .addresses_own_slots
        };
        assert!(flag_of("b"), "the lazy getter");
        assert!(!flag_of("m"));
    }

    /// A failure argument that is not a literal block is an ordinary send
    /// to the mirror, under the optimized lowering as under the reference.
    #[test]
    fn a_mirror_send_whose_failure_argument_is_not_a_block_is_an_ordinary_send() {
        let code =
            lower_kernel_method("foo: argument = ( ^vmMirror stringSize: self ifFail: argument )");
        assert!(!has(&code, |instruction| matches!(
            instruction,
            Instruction::SendMirror { .. }
        )));
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "stringSize:ifFail:"
        )));
    }

    #[test]
    fn if_true_if_false_with_literal_blocks_compiles_to_a_guarded_branch_with_a_fallback_send() {
        let code = compile_foo("x ifTrue: [1] ifFalse: [2]");
        assert!(
            has(&code, |instruction| matches!(
                instruction,
                Instruction::JumpIfNotBoolean { register: 0, .. }
            )),
            "{:#?}",
            code.instructions()
        );
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::BranchIfFalse { register: 0, .. }
        )));
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::LoadLiteral {
                literal: BytecodeLiteral::SmallInteger(1),
                ..
            }
        )));
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::LoadLiteral {
                literal: BytecodeLiteral::SmallInteger(2),
                ..
            }
        )));
        // The fallback path is a real send of the original selector with real closures.
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, receiver_register: 0, .. } if selector.as_str() == "ifTrue:ifFalse:"
        )));
        assert_eq!(
            code.instructions()
                .iter()
                .filter(|instruction| matches!(instruction, Instruction::MakeClosure { .. }))
                .count(),
            2
        );
    }

    #[test]
    fn a_non_literal_block_argument_is_an_ordinary_send_with_no_guard() {
        let code = compile_foo("x ifTrue: x ifFalse: [2]");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "ifTrue:ifFalse:"
        )));
        assert!(!has(&code, |instruction| matches!(
            instruction,
            Instruction::JumpIfNotBoolean { .. }
        )));
    }

    // spec: vm.compiler.inlined-temporaries-fresh
    #[test]
    fn a_block_with_temporaries_is_inlined() {
        let code = compile_foo("x ifTrue: [ | t | t:: 1. t ] ifFalse: [2]");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::JumpIfNotBoolean { .. }
        )));
        // Its temporary is a register of the method's, set to nil where the
        // inlined arm starts.
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::LoadLiteral {
                destination,
                literal: BytecodeLiteral::Nil,
            } if *destination < code.local_count
        )));
    }

    /// Every nil load into a register of `registers`.
    fn nil_loads_into(code: &CompiledCode, registers: &Range<u16>) -> usize {
        code.instructions()
            .iter()
            .filter(|instruction| {
                matches!(
                    instruction,
                    Instruction::LoadLiteral {
                        destination,
                        literal: BytecodeLiteral::Nil,
                    } if registers.contains(destination)
                )
            })
            .count()
    }

    // spec: bytecode.register.inlined-lifetimes
    // spec: vm.compiler.inlined-temporaries-fresh
    #[test]
    fn a_loops_blocks_live_over_their_own_turns_and_are_never_nilled_at_its_end() {
        let code = compile_foo("[ | c | c:: x. c ] whileTrue: [ | b | b:: x ]");
        let lifetimes = &code.inlined_lifetimes;
        let instructions = code.instructions();
        // The condition's first stretch ends at the branch that tests its
        // value, the body's before its back edge, where a turn has ended;
        // the condition's second is
        // the path that signals `NonBooleanReceiver`, which moves the
        // value out of it.
        assert_eq!(lifetimes.len(), 3, "{lifetimes:?}");
        let condition = &lifetimes[0];
        let signal = &lifetimes[1];
        let body = &lifetimes[2];
        assert_eq!(signal.registers, condition.registers);
        assert!(
            matches!(
                instructions[signal.instructions.start as usize],
                Instruction::Move { .. }
            ) && signal.instructions.len() == 1,
            "{instructions:#?} {lifetimes:?}"
        );
        assert!(
            matches!(
                instructions[condition.instructions.end as usize - 1],
                Instruction::BranchIfFalse { .. }
            ),
            "{instructions:#?} {lifetimes:?}"
        );
        assert!(
            matches!(
                instructions[body.instructions.end as usize],
                Instruction::Jump { target } if target < body.instructions.start
            ),
            "{instructions:#?} {lifetimes:?}"
        );
        // Apart: a frame in the body holds no condition's temporary, and
        // one in the condition no body's.
        assert!(condition.instructions.end <= body.instructions.start);
        // One nil each, the fresh start of an evaluation; none where the
        // loop is left.
        assert_eq!(nil_loads_into(&code, &condition.registers), 1);
        assert_eq!(nil_loads_into(&code, &body.registers), 1);
    }

    // spec: bytecode.register.inlined-lifetimes
    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_split_blocks_vector_lives_only_past_its_fallback_paths() {
        // The arm writes `t`, so a fallback closure would hold it by
        // reference: the block splits, its vector made only on the path
        // where `x` is no Boolean.
        let code = compile_foo("x ifTrue: [ | t | t:: 1. x ifTrue: [t:: 2]. t ] ifFalse: [0]");
        let instructions = code.instructions();
        let vectors: Vec<usize> = instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| matches!(instruction, Instruction::MakeVector { .. }))
            .map(|(index, _)| index)
            .collect();
        assert_eq!(vectors.len(), 1, "{instructions:#?}");
        let Instruction::MakeVector { destination, .. } = instructions[vectors[0]] else {
            unreachable!()
        };
        let stretches: Vec<&InlinedLifetime> = code
            .inlined_lifetimes
            .iter()
            .filter(|lifetime| lifetime.registers == (destination..destination + 1))
            .collect();
        // The fallback path's, from its `MakeVector` to its jump, and the
        // second copy's.
        assert_eq!(stretches.len(), 2, "{:?}", code.inlined_lifetimes);
        assert_eq!(stretches[0].instructions.start, vectors[0] as u32);
        assert!(matches!(
            instructions[stretches[0].instructions.end as usize - 1],
            Instruction::Jump { .. }
        ));
        // The temporary's own stretch covers the whole evaluation, the
        // vector's lies inside it, and its first copy is not the vector's.
        let temporary = code
            .inlined_lifetimes
            .iter()
            .find(|lifetime| lifetime.registers.end == destination)
            .expect("the temporary's stretch");
        assert!(temporary.instructions.start < stretches[0].instructions.start);
        assert!(stretches[1].instructions.end <= temporary.instructions.end);
    }

    // spec: bytecode.instruction.integer-binary
    #[test]
    fn an_integer_addition_lowers_to_the_inlined_fast_path() {
        let code = compile_foo("1 + 2");
        assert!(
            has(&code, |instruction| matches!(
                instruction,
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    ..
                }
            )),
            "{:#?}",
            code.instructions()
        );
    }

    #[test]
    fn the_inlined_fast_path_keeps_the_ordinary_send_as_its_fallback() {
        // The fallback is what raises every error the fast path declines to
        // handle, so it must still be emitted -- and it must be a real send,
        // not a second copy of the arithmetic.
        let code = compile_foo("1 + 2");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "+"
        )));
    }

    /// The whole design rests on the fallback being the very send the
    /// ordinary lowering would have emitted, over the very registers the
    /// guard already read: lowering the message a second time would evaluate
    /// the argument's own side effects twice whenever the guard fails.
    #[test]
    fn the_inlined_fast_paths_fallback_reuses_the_registers_the_guard_read() {
        let code = compile_foo("x + (x bump)");
        let instructions = code.instructions();
        let Some(Instruction::IntegerBinary { left, right, .. }) = instructions
            .iter()
            .find(|instruction| matches!(instruction, Instruction::IntegerBinary { .. }))
        else {
            panic!("expected the fast path: {:#?}", code.instructions())
        };
        let instructions = code.instructions();
        let Some(Instruction::SendPublic {
            receiver_register,
            argument_sources,
            ..
        }) = instructions.iter().find(
            |instruction| matches!(instruction, Instruction::SendPublic { selector, .. } if selector.as_str() == "+"),
        ) else {
            panic!("expected the fallback send: {:#?}", code.instructions())
        };
        assert_eq!(*receiver_register, *left);
        assert_eq!(*argument_sources, vec![*right]);
        assert_eq!(
            code.instructions()
                .iter()
                .filter(|instruction| matches!(
                    instruction,
                    Instruction::SendPublic { selector, .. } if selector.as_str() == "bump"
                ))
                .count(),
            1,
            "the argument is evaluated once, on both paths: {:#?}",
            code.instructions()
        );
    }

    #[test]
    fn a_super_send_of_an_inlinable_selector_is_not_inlined() {
        // `super + x` starts its lookup above the receiver's class, which the
        // guard cannot reproduce, so it stays an ordinary send.
        let code = compile_foo("super + 2");
        assert!(!has(&code, |instruction| matches!(
            instruction,
            Instruction::IntegerBinary { .. }
        )));
    }

    /// The inlined form must ask the same question about its receiver's
    /// register that the ordinary send asks. `total` is assigned inside an
    /// inlinable conditional's block, so the fallback closure that
    /// conditional's guard failure builds writes `total` by reference, and
    /// any later send may be the one that runs it -- including the
    /// argument's own send and the fast path's fallback. The guard must
    /// therefore read a copy, not `total`'s own register. Getting this wrong
    /// is silent wrong output at exit status 0.
    #[test]
    fn a_local_read_across_an_inlined_arithmetic_fallback_is_copied() {
        let code = lower_whole_method(
            indoc! {"
                class X = Object new (
                ) (
                  bump: value = ( ^value + 1 )
                  foo = (
                    | total |
                    total:: 1.
                    true ifTrue: [total:: 2].
                    ^total + (self bump: total)
                  )
                ) : ()
            "},
            1,
        );
        // `foo` takes no parameters, so its only local `total` is register
        // 14, the first above the header's numbers.
        let instructions = code.instructions();
        let Some(Instruction::IntegerBinary { left, .. }) = instructions
            .iter()
            .find(|instruction| matches!(instruction, Instruction::IntegerBinary { .. }))
        else {
            panic!("expected the fast path: {:#?}", code.instructions())
        };
        assert_ne!(
            *left, 14,
            "`total` can be written before the guard reads it"
        );
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: *left,
                source: 14
            }),
            "the guard reads the copy of `total`: {:#?}",
            code.instructions()
        );
    }

    #[test]
    fn while_true_compiles_to_a_back_edge_jump_and_a_non_boolean_signal() {
        let code = compile_foo("[x] whileTrue: [x]");
        let back_edge =
            code.instructions().iter().enumerate().find_map(
                |(index, instruction)| match instruction {
                    Instruction::Jump { target } if (*target as usize) < index => Some(*target),
                    _ => None,
                },
            );
        assert!(
            back_edge.is_some(),
            "expected a backward Jump, got {:#?}",
            code.instructions()
        );
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SignalNonBoolean { .. }
        )));
        assert!(!has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "whileTrue:"
        )));
        assert!(
            !has(&code, |instruction| matches!(
                instruction,
                Instruction::MakeClosure { .. }
            )),
            "an inlined loop materializes no closures"
        );
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::BranchIfFalse { .. }
        )));
        let code = compile_foo("[x] whileFalse: [x]");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::BranchIfTrue { .. }
        )));
    }

    /// The unary loops and `repeat` on a block literal compile as
    /// `whileTrue:` does: a back edge, no closure and no send of the loop's
    /// selector; `repeat` has no guard at all, and a `^` in its block is
    /// the method's own return.
    #[test]
    fn the_unary_loops_and_repeat_compile_to_a_back_edge_and_no_closure() {
        for (body, selector, guarded) in [
            ("[x] whileTrue", "whileTrue", true),
            ("[x] whileFalse", "whileFalse", true),
            ("[x ifTrue: [^x]] repeat", "repeat", false),
        ] {
            let code = compile_foo(body);
            assert!(
                code.instructions()
                    .iter()
                    .enumerate()
                    .any(|(index, instruction)| matches!(
                        instruction,
                        Instruction::Jump { target } if (*target as usize) < index
                    )),
                "{body}: a back edge, in {:#?}",
                code.instructions()
            );
            assert!(
                !has(&code, |instruction| matches!(
                    instruction,
                    Instruction::SendPublic { selector: sent, .. } if sent.as_str() == selector
                )),
                "{body}: the loop is not sent"
            );
            assert_eq!(
                has(&code, |instruction| matches!(
                    instruction,
                    Instruction::SignalNonBoolean { .. }
                )),
                guarded,
                "{body}: a guard on the condition alone"
            );
        }
        let code = compile_foo("[x ifTrue: [^x]] repeat");
        assert!(
            has(&code, |instruction| matches!(
                instruction,
                Instruction::Return { .. }
            )),
            "the block's `^` is the method's return: {:#?}",
            code.instructions()
        );
    }

    /// A receiver that is no block literal of no parameter keeps the send.
    #[test]
    fn a_unary_loop_on_a_block_with_a_parameter_is_sent() {
        let code = compile_foo("[:each | x] repeat");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "repeat"
        )));
    }

    #[test]
    fn a_reference_inside_an_inlined_block_addresses_the_enclosing_frame_directly() {
        // `x` inside the inlined block is `OuterLocal { depth: 1, index: 0 }`
        // to the resolver; at run time it is the current frame's register 0.
        let code = compile_foo("x ifTrue: [x] ifFalse: [nil]");
        assert!(!has(&code, |instruction| matches!(
            instruction,
            Instruction::LoadOuterLocal { .. }
        )));
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::Move { source: 0, .. }
        )));
    }

    /// A fallback closure's body makes the vector of its own arm's
    /// temporaries with its first instruction and lowers the arm once, and
    /// a block with temporaries inside the arm is split there as the method
    /// splits both.
    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_fallback_closure_s_body_lowers_its_own_arm_unsplit() {
        let code = compile_foo(
            "x ifTrue: [ | t ::= 1. | x ifTrue: [ t:: 2 ]. \
             true ifTrue: [ | u ::= 3. | x ifTrue: [ u:: 4 ]. x foo: u ]. x bar: t ]",
        );
        let sends = |code: &CompiledCode, name: &str| {
            code.instructions()
                .iter()
                .filter(|instruction| {
                    matches!(instruction, Instruction::SendPublic { selector, .. } if selector.as_str() == name)
                })
                .count()
        };
        assert_eq!(sends(&code, "bar:"), 2, "the method splits the arm");
        assert!(!matches!(
            code.instruction(0),
            Instruction::MakeVector { .. }
        ));
        let fallback = code
            .instructions()
            .iter()
            .filter_map(|instruction| match instruction {
                Instruction::MakeClosure { code, .. } => Some(Rc::clone(code)),
                _ => None,
            })
            .find(|made| sends(made, "bar:") > 0)
            .expect("the outer arm's fallback closure");
        assert!(fallback.stands_in());
        assert!(matches!(
            fallback.instruction(0),
            Instruction::MakeVector { size: 1, .. }
        ));
        assert_eq!(sends(&fallback, "bar:"), 1, "its own arm once");
        assert_eq!(sends(&fallback, "foo:"), 2, "the block inside it split");
    }

    /// A block literal in a conditional's arm is one body, whether the
    /// inline copy of the arm or the fallback closure makes it: the
    /// closure's body reads the variable out of the frame it stands in for
    /// and hands it on as the method does.
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn a_real_block_nested_in_an_inlined_block_is_the_same_body_in_the_fallback_closure() {
        let code = compile_foo("x ifTrue: [ [ x ] value ] ifFalse: [nil]");
        let closures_of = |code: &CompiledCode| -> Vec<(Rc<CompiledCode>, Vec<u16>)> {
            code.instructions()
                .iter()
                .filter_map(|instruction| match instruction {
                    Instruction::MakeClosure { code, copied, .. } => {
                        Some((code.clone(), copied.clone()))
                    }
                    _ => None,
                })
                .collect()
        };
        // The inlined true arm's own `[ x ]`, then the two closures the
        // fallback send is given.
        let closures = closures_of(&code);
        assert_eq!(closures.len(), 3);
        let (inlined_arm_block, copied) = &closures[0];
        assert!(!inlined_arm_block.stands_in());
        assert_eq!(*copied, vec![0], "handed the method's own register for x");
        assert_eq!(
            inlined_arm_block.instruction(0),
            Instruction::ImplicitReturn { register: 14 }
        );
        assert_eq!(inlined_arm_block.outer_reach, 0);
        let (fallback_true_block, fallback_copied) = &closures[1];
        assert!(fallback_true_block.stands_in());
        assert!(fallback_copied.is_empty());
        assert_eq!(fallback_true_block.outer_reach, 1);
        let Instruction::LoadOuterLocal {
            destination: loaded,
            depth: 1,
            index: 0,
        } = fallback_true_block.instruction(0)
        else {
            panic!("the fallback closure reads x out of the method's frame")
        };
        let nested = closures_of(fallback_true_block);
        assert_eq!(nested.len(), 1);
        assert!(Rc::ptr_eq(&nested[0].0, inlined_arm_block));
        assert_eq!(nested[0].1, vec![loaded]);
    }

    #[test]
    fn a_return_inside_an_inlined_block_follows_the_enclosing_code_kind() {
        let code = compile_foo("x ifTrue: [^1] ifFalse: [^2]");
        assert_eq!(
            code.instructions()
                .iter()
                .filter(|instruction| matches!(instruction, Instruction::Return { .. }))
                .count(),
            3,
            "{:#?}",
            code.instructions()
        );
        assert!(!has(&code, |instruction| matches!(
            instruction,
            Instruction::NonLocalReturn { .. }
        )));
        // Inside a block body the same `^` is a non-local return.
        let code = compile_foo("[ x ifTrue: [^1] ifFalse: [^2] ]");
        let instructions = code.instructions();
        let Some(Instruction::MakeClosure { code: block, .. }) = instructions.first() else {
            panic!()
        };
        assert!(
            block
                .instructions()
                .iter()
                .any(|instruction| matches!(instruction, Instruction::NonLocalReturn { .. }))
        );
    }

    #[test]
    fn inlined_statements_do_not_clobber_live_registers_of_the_enclosing_statement() {
        // `x foo: (x bar) with: (x ifTrue: [x baz. 1] ifFalse: [2])`: the
        // first argument's register must survive the inlined `x baz` statement.
        let code = compile_foo("x foo: (x bar) with: (x ifTrue: [x baz. 1] ifFalse: [2])");
        let bar_destination = code
            .instructions()
            .iter()
            .find_map(|instruction| match instruction {
                Instruction::SendPublic {
                    selector,
                    destination,
                    ..
                } if selector.as_str() == "bar" => Some(*destination),
                _ => None,
            })
            .expect("a bar send");
        let baz_destination = code
            .instructions()
            .iter()
            .find_map(|instruction| match instruction {
                Instruction::SendPublic {
                    selector,
                    destination,
                    ..
                } if selector.as_str() == "baz" => Some(*destination),
                _ => None,
            })
            .expect("a baz send");
        assert_ne!(bar_destination, baz_destination);
        let instructions = code.instructions();
        let Some(Instruction::SendPublic {
            selector, argument_sources, ..
        }) = instructions.iter().rev().find(
            |instruction| matches!(instruction, Instruction::SendPublic { selector, .. } if selector.as_str() == "foo:with:"),
        )
        else {
            panic!("expected a foo:with: send")
        };
        assert_eq!(selector.as_str(), "foo:with:");
        assert_eq!(argument_sources[0], bar_destination);
    }

    /// The evaluated arm moves the block's value into the result as it is:
    /// no literal `true` or `false` is loaded to coerce it.
    #[test]
    fn and_or_answer_the_block_value_and_short_circuit() {
        for source in ["x and: [x]", "x or: [x]"] {
            let code = compile_foo(source);
            assert!(
                !has(&code, |instruction| matches!(
                    instruction,
                    Instruction::LoadLiteral {
                        literal: BytecodeLiteral::Boolean(_),
                        ..
                    }
                )),
                "{source}"
            );
        }
        let code = compile_foo("x and: [x]");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "and:"
        )));
        let code = compile_foo("x or: [x]");
        assert!(has(&code, |instruction| matches!(
            instruction,
            Instruction::SendPublic { selector, .. } if selector.as_str() == "or:"
        )));
    }

    #[test]
    fn mutually_exclusive_branch_arms_reuse_registers_instead_of_stacking() {
        // Each arm needs several live registers on its own (a chain of two
        // binary sends holding both operands alive), but the arms never run
        // together -- register count must stay bounded by the costliest single
        // arm, not grow with the sum of all three arms' code size. Before the
        // `emit_guarded_branch` scratch-allocator reset, this body compiled to
        // 15 registers; the arms now share scratch space and it compiles to
        // 21: `x`, the header's fourteen numbers, the guard and the
        // destination, and the costliest arm's own scratch registers.
        let code = compile_foo("x ifTrue: [(x + 1) + (x + 2)] ifFalse: [(x + 3) + (x + 4)]");
        assert_eq!(code.register_count, 21, "{:#?}", code.instructions());
    }

    #[test]
    fn inlined_statements_are_inside_the_enclosing_statements_program_counter_range() {
        let code = compile_foo("x ifTrue: [x foo. x bar] ifFalse: [nil]");
        assert_eq!(
            code.statement_program_counter.len(),
            1,
            "the inlined statements are part of statement 0"
        );
        assert_eq!(
            code.statement_program_counter[0].1,
            0..code.instructions().len()
        );
    }

    /// `foo<pattern> = ( | t0 t1 ... | <statements> )`, with `count`
    /// generated temporaries, lowered whole.
    fn lower_with_temporaries(pattern: &str, count: usize, statements: &str) -> CompiledCode {
        let temporaries: String = (0..count).map(|index| format!("t{index} ")).collect();
        lower_whole_method(
            &formatdoc! {"
                class X = Object new (
                ) (
                  foo{pattern} = ( | {temporaries}| {statements} )
                ) : ()
            "},
            0,
        )
    }

    /// The instruction limit, on the counter the lowerer keeps: a body of
    /// `INSTRUCTION_LIMIT` instructions is still one, the next instruction
    /// is not emitted and makes it too large, and it compiles to the
    /// raising body that names the limit. Emitted directly, since a source
    /// of 2^20 instructions is too slow to compile in the suite.
    // spec: bytecode.limit.instructions
    #[test]
    fn a_body_past_the_instruction_limit_is_too_large() {
        let bindings = Rc::new(HashMap::new());
        let family = Rc::new(Family::new(analyze(
            RootBody {
                argument_count: 0,
                temporaries: &[],
                slot_initializers: Vec::new(),
                statements: &[],
            },
            &bindings,
            Splitting::Allowed,
        )));
        let mut lowerer = Lowerer::new(
            CodeKind::Method,
            BodyKey::Root,
            0,
            &[],
            &bindings,
            family,
            false,
            Enclosing::default(),
            0,
            None,
        );
        let destination = lowerer.allocate_scratch();
        let limit = crate::bytecode::INSTRUCTION_LIMIT as usize;
        for _ in 0..limit {
            lowerer.emit(Instruction::LoadSelf { destination });
        }
        assert_eq!(lowerer.too_large, None);
        assert_eq!(lowerer.here() as usize, limit);
        lowerer.emit(Instruction::LoadSelf { destination });
        assert_eq!(lowerer.too_large, Some(BodyLimit::Instructions));
        assert_eq!(lowerer.here() as usize, limit);
        let code = lowerer.finish(Span::new(0, 0));
        assert_eq!(
            code.instruction(0),
            Instruction::LoadLiteral {
                destination: HEADER_REGISTERS,
                literal: BytecodeLiteral::BodyTooLarge(BodyLimit::Instructions),
            }
        );
        assert_eq!(code.instruction_count(), 2);
    }

    /// The body `compiler::body_too_large` builds for a body of `kind`
    /// taking `argument_count` arguments: its one register is the first
    /// above the header's numbers.
    fn assert_raises_too_large(code: &CompiledCode, kind: CodeKind, argument_count: u16) {
        let register = argument_count + HEADER_REGISTERS;
        assert_eq!(code.kind, kind);
        assert_eq!(
            code.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: register,
                    literal: BytecodeLiteral::BodyTooLarge(BodyLimit::Registers),
                },
                Instruction::ImplicitReturn { register },
            ]
        );
        assert_eq!(code.argument_count, argument_count);
        assert_eq!(code.register_count, register + 1);
        assert_eq!(code.copied_count, 0);
        assert_eq!(code.statement_program_counter, vec![(0, 0..2)]);
    }

    fn loads_body_too_large(code: &CompiledCode) -> bool {
        has(code, |instruction| {
            matches!(
                instruction,
                Instruction::LoadLiteral {
                    literal: BytecodeLiteral::BodyTooLarge(_),
                    ..
                }
            )
        })
    }

    /// The header's numbers, `u16::MAX - 1 - HEADER_REGISTERS` temporaries
    /// and the scratch register `self` is answered from fill the ceiling
    /// exactly; one temporary more needs a register past it, and more
    /// temporaries than registers cannot even be laid out. Neither panics:
    /// both compile to the raising body.
    // spec: bytecode.limit.registers
    #[test]
    fn a_body_past_the_register_ceiling_compiles_to_one_that_raises() {
        let fitting = usize::from(u16::MAX - 1 - HEADER_REGISTERS);
        let at_the_ceiling = lower_with_temporaries("", fitting, "");
        assert_eq!(at_the_ceiling.register_count, u16::MAX);
        assert!(!loads_body_too_large(&at_the_ceiling));

        let one_scratch_past = lower_with_temporaries("", fitting + 1, "");
        assert_raises_too_large(&one_scratch_past, CodeKind::Method, 0);

        let locals_past = lower_with_temporaries(": a with: b", usize::from(u16::MAX) + 1, "^a");
        assert_raises_too_large(&locals_past, CodeKind::Method, 2);
    }

    /// The scratch registers alone can pass the ceiling: a tuple's elements
    /// are each in a register of their own until `MakeArray` reads them.
    // spec: bytecode.limit.registers
    #[test]
    fn scratch_registers_past_the_ceiling_compile_to_a_body_that_raises() {
        let tuple = |count: usize| {
            let elements: String = (0..count).map(|_| "1. ").collect();
            compile_foo(&format!("{{{elements}}}"))
        };
        // `x` is r0 and the header's numbers follow, so `u16::MAX - 2 -
        // HEADER_REGISTERS` elements and the tuple's own register fill it
        // exactly.
        let fitting = usize::from(u16::MAX - 2 - HEADER_REGISTERS);
        let at_the_ceiling = tuple(fitting);
        assert_eq!(at_the_ceiling.register_count, u16::MAX);
        assert!(!loads_body_too_large(&at_the_ceiling));
        assert_raises_too_large(&tuple(fitting + 1), CodeKind::Method, 1);
    }

    /// A block is judged on its own: one whose copied value and temporaries
    /// pass the ceiling raises, its creator hands it no copied value, and
    /// the method that creates it compiles as it would around any block.
    #[test]
    fn a_block_past_the_register_ceiling_raises_and_its_creator_hands_it_nothing() {
        let temporaries: String = (0..usize::from(u16::MAX))
            .map(|index| format!("t{index} "))
            .collect();
        let code = compile_foo(&format!("[ | {temporaries}| x ]"));
        assert!(!loads_body_too_large(&code));
        let Some(Instruction::MakeClosure {
            code: block,
            copied,
            ..
        }) = code
            .instructions()
            .into_iter()
            .find(|instruction| matches!(instruction, Instruction::MakeClosure { .. }))
        else {
            panic!("the method creates the block")
        };
        assert!(copied.is_empty());
        assert_raises_too_large(&block, CodeKind::Block, 0);
    }

    /// More parameters than a `u16` counts: the raising block takes
    /// `u16::MAX` of them, all its registers, and loads into the last, which
    /// the literal raises before writing; its `MakeClosure` names as many,
    /// so the two agree.
    #[test]
    fn a_block_with_more_parameters_than_registers_takes_as_many_as_it_can_count() {
        let parameters: String = (0..=usize::from(u16::MAX))
            .map(|index| format!(":p{index} "))
            .collect();
        let code = compile_foo(&format!("[{parameters}| p0 ]"));
        let Some(Instruction::MakeClosure {
            code: block,
            parameters,
            copied,
            ..
        }) = code
            .instructions()
            .into_iter()
            .find(|instruction| matches!(instruction, Instruction::MakeClosure { .. }))
        else {
            panic!("the method creates the block")
        };
        assert_eq!(parameters.len(), usize::from(u16::MAX));
        assert!(copied.is_empty());
        assert_eq!(block.argument_count, u16::MAX);
        assert_eq!(block.register_count, u16::MAX);
        assert_eq!(
            block.instructions(),
            vec![
                Instruction::LoadLiteral {
                    destination: u16::MAX - 1,
                    literal: BytecodeLiteral::BodyTooLarge(BodyLimit::Registers),
                },
                Instruction::ImplicitReturn {
                    register: u16::MAX - 1
                },
            ]
        );
    }

    /// The methods the argument-slot tests send from: a keyword send to
    /// `self`, a send to a scratch receiver of a parameter, a super send of
    /// a send's value, and an implicit-receiver keyword send.
    const ARGUMENT_SLOT_SENDS: &str = indoc! {"
        class X = Object new (
        ) (
          foo: first bar: second = ( ^first )
          foo: first = ( ^first )
          a = ( ^self )
          b = ( ^self )
          toSelf = ( ^self foo: 1 bar: 2 )
          toScratch: x = ( ^self a foo: x )
          toSuper = ( ^super foo: (b bar) )
          implicit = ( ^foo: 3 )
        ) : ()
    "};

    /// The receiver register, the argument base and the argument sources of
    /// the one send of `selector` in `code`; no receiver for a lexical or a
    /// super send.
    fn argument_slots_of(code: &CompiledCode, selector: &str) -> (Option<u16>, u16, Vec<u16>) {
        code.instructions()
            .into_iter()
            .find_map(|instruction| match instruction {
                Instruction::SendPublic {
                    selector: sent,
                    receiver_register,
                    argument_base,
                    argument_sources,
                    ..
                }
                | Instruction::SendInlinable {
                    selector: sent,
                    receiver_register,
                    argument_base,
                    argument_sources,
                    ..
                } if sent.as_str() == selector => {
                    Some((Some(receiver_register), argument_base, argument_sources))
                }
                Instruction::SendLexical {
                    selector: sent,
                    argument_base,
                    argument_sources,
                    ..
                }
                | Instruction::SendSuper {
                    selector: sent,
                    argument_base,
                    argument_sources,
                    ..
                } if sent.as_str() == selector => Some((None, argument_base, argument_sources)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected a `{selector}` send: {:?}", code.instructions()))
    }

    /// A send of `selector` in `code` names `arity` contiguous slots, at or
    /// above `first_scratch` and above a scratch receiver, inside the body's
    /// registers; answers its base and its sources.
    fn assert_contiguous_slots(
        code: &CompiledCode,
        selector: &str,
        arity: usize,
        first_scratch: u16,
    ) -> (u16, Vec<u16>) {
        let (receiver, argument_base, argument_sources) = argument_slots_of(code, selector);
        assert_eq!(argument_sources.len(), arity, "{:?}", code.instructions());
        assert!(
            argument_base >= first_scratch,
            "the slots of `{selector}` start at r{argument_base}, below the first scratch register r{first_scratch}"
        );
        if let Some(receiver) = receiver.filter(|receiver| *receiver >= first_scratch) {
            assert!(
                argument_base > receiver,
                "the slots of `{selector}` start at r{argument_base}, not after its receiver r{receiver}"
            );
        }
        assert!(
            u32::from(argument_base) + arity as u32 <= u32::from(code.register_count),
            "the slots of `{selector}` run past the body's {} registers",
            code.register_count
        );
        (argument_base, argument_sources)
    }

    #[test]
    fn a_send_to_self_names_contiguous_argument_slots() {
        let code = lower_whole_method(ARGUMENT_SLOT_SENDS, 4);
        assert_contiguous_slots(&code, "foo:bar:", 2, 0);
    }

    /// A parameter is never copied: it is the argument's source, and the
    /// send itself copies it into its slot.
    #[test]
    fn a_send_to_a_scratch_receiver_names_its_slots_after_the_receiver() {
        let code = lower_whole_method(ARGUMENT_SLOT_SENDS, 5);
        let (_, sources) = assert_contiguous_slots(&code, "foo:", 1, 1);
        assert_eq!(sources, vec![0], "`x` is register 0, passed as it is");
    }

    #[test]
    fn a_super_send_names_contiguous_argument_slots() {
        let code = lower_whole_method(ARGUMENT_SLOT_SENDS, 6);
        assert_contiguous_slots(&code, "foo:", 1, 0);
    }

    #[test]
    fn an_implicit_receiver_send_names_contiguous_argument_slots() {
        let code = lower_whole_method(ARGUMENT_SLOT_SENDS, 7);
        assert_contiguous_slots(&code, "foo:", 1, 0);
    }

    /// The value `x` had when the first argument was evaluated, not 3: the
    /// protective copy goes into the first slot, which is then its source.
    #[test]
    fn a_local_a_later_argument_assigns_is_copied_into_its_slot() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo: first bar: second = ( ^first )
              m = ( | x ::= 1. | ^self foo: x bar: (x:: 3) )
            ) : ()
        "};
        let code = lower_whole_method(source, 1); // `x` is register 14
        let (argument_base, sources) = assert_contiguous_slots(&code, "foo:bar:", 2, 1);
        assert_ne!(
            sources[0], 14,
            "`x` is register 14, which the second argument writes"
        );
        assert_eq!(sources[0], argument_base, "the copy is the first slot");
        assert!(
            code.instructions().contains(&Instruction::Move {
                destination: argument_base,
                source: 14
            }),
            "the copy out of `x` is a Move into the slot: {:?}",
            code.instructions()
        );
    }

    /// The methods the tests of arguments lowered into their slots send
    /// from: a send's value and a literal, and an inlined conditional.
    const ARGUMENTS_INTO_SLOTS: &str = indoc! {"
        class X = Object new (
        ) (
          foo: first baz: second = ( ^first )
          foo: first = ( ^first )
          a = ( ^self )
          straight = ( ^self foo: (a bar) baz: 3 )
          branch: c = ( ^self foo: (c ifTrue: [1] ifFalse: [2]) )
        ) : ()
    "};

    /// A send's value and a literal are produced in their slots: both are
    /// their own sources, and nothing is moved.
    #[test]
    fn a_send_and_a_literal_argument_are_lowered_into_their_slots() {
        let code = lower_whole_method(ARGUMENTS_INTO_SLOTS, 3);
        let (argument_base, sources) = assert_contiguous_slots(&code, "foo:baz:", 2, 0);
        assert_eq!(
            sources,
            vec![argument_base, argument_base + 1],
            "{:?}",
            code.instructions()
        );
        assert!(
            !has(&code, |instruction| matches!(
                instruction,
                Instruction::Move { .. }
            )),
            "no argument is moved: {:?}",
            code.instructions()
        );
    }

    /// An inlined conditional's result is the slot: each of its three arms
    /// moves its value there, so the send copies nothing.
    #[test]
    fn an_inlined_conditional_argument_is_lowered_into_its_slot() {
        let code = lower_whole_method(ARGUMENTS_INTO_SLOTS, 4);
        let (argument_base, sources) = assert_contiguous_slots(&code, "foo:", 1, 1);
        assert_eq!(sources, vec![argument_base], "{:?}", code.instructions());
        let moves_into_the_slot = code
            .instructions()
            .iter()
            .filter(|instruction| {
                matches!(
                    instruction,
                    Instruction::Move { destination, .. } if *destination == argument_base
                )
            })
            .count();
        assert_eq!(
            moves_into_the_slot,
            3,
            "the true arm, the false arm and the fallback each move into the slot: {:?}",
            code.instructions()
        );
    }

    /// An inlined integer operation's fast path and its fallback send both
    /// write its destination, which is the slot: the send copies nothing.
    #[test]
    fn an_inlined_integer_operation_argument_is_lowered_into_its_slot() {
        let source = indoc! {"
            class X = Object new (
            ) (
              foo: first = ( ^first )
              m: n = ( ^self foo: n - 1 )
            ) : ()
        "};
        let code = lower_whole_method(source, 1);
        let (argument_base, sources) = assert_contiguous_slots(&code, "foo:", 1, 1);
        assert_eq!(sources, vec![argument_base], "{:?}", code.instructions());
        assert!(
            has(&code, |instruction| matches!(
                instruction,
                Instruction::IntegerBinary { destination, .. } if *destination == argument_base
            )),
            "the fast path writes the slot: {:?}",
            code.instructions()
        );
        assert!(
            !has(&code, |instruction| matches!(
                instruction,
                Instruction::Move { destination, .. } if *destination == argument_base
            )),
            "nothing is moved into the slot: {:?}",
            code.instructions()
        );
    }

    /// A setter's value is lowered into its one slot, which is then its
    /// source and the assignment's value: the inlined operation's fast path
    /// and its fallback send write the slot, and nothing is moved into it,
    /// whether the assignment's value is discarded or answered.
    #[test]
    fn a_setter_value_is_lowered_into_its_slot() {
        let source = indoc! {"
            class X = Object new (
              | sum ::= 0. |
            ) (
              add: n = ( sum:: sum + n )
              answer: n = ( ^sum:: sum + n )
            ) : ()
        "};
        for index in 0..2 {
            let code = lower_whole_method(source, index);
            let (argument_base, sources) = assert_contiguous_slots(&code, "sum:", 1, 1);
            assert_eq!(sources, vec![argument_base], "{:?}", code.instructions());
            assert!(
                has(&code, |instruction| matches!(
                    instruction,
                    Instruction::IntegerBinary { destination, .. } if *destination == argument_base
                )),
                "the fast path writes the slot: {:?}",
                code.instructions()
            );
            assert!(
                !has(&code, |instruction| matches!(
                    instruction,
                    Instruction::Move { destination, .. } if *destination == argument_base
                )),
                "nothing is moved into the slot: {:?}",
                code.instructions()
            );
        }
        let answered = lower_whole_method(source, 1);
        let (_, argument_base, _) = argument_slots_of(&answered, "sum:");
        assert!(
            has(&answered, |instruction| matches!(
                instruction,
                Instruction::Return { register } if *register == argument_base
            )),
            "the assignment's value is the slot: {:?}",
            answered.instructions()
        );
    }

    /// A setter's value an inlined conditional produces is in the slot
    /// already: the conditional's true arm, false arm and fallback each
    /// move their value there, and nothing else does -- no `Move` copies
    /// the value into the slot from a result register above it.
    #[test]
    fn a_setter_value_an_inlined_conditional_produces_is_in_its_slot() {
        let source = indoc! {"
            class X = Object new (
              | direction ::= nil. |
            ) (
              choose: c = ( direction:: c ifTrue: [1] ifFalse: [2] )
            ) : ()
        "};
        let code = lower_whole_method(source, 0);
        let (argument_base, sources) = assert_contiguous_slots(&code, "direction:", 1, 1);
        assert_eq!(sources, vec![argument_base], "{:?}", code.instructions());
        let moves_into_the_slot = code
            .instructions()
            .iter()
            .filter(|instruction| {
                matches!(
                    instruction,
                    Instruction::Move { destination, .. } if *destination == argument_base
                )
            })
            .count();
        assert_eq!(
            moves_into_the_slot,
            3,
            "only the conditional's three arms move into the slot: {:?}",
            code.instructions()
        );
    }
}
