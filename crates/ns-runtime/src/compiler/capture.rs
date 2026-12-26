//! The capture analysis of closure conversion (`docs/design/execution.md`,
//! "Closure conversion"): for one code family -- a root body and
//! every block literal in it -- which of a body's locals live in registers
//! and which in its indirection vector, and what each real block is handed
//! when it is created.
//!
//! A pre-pass of the optimized lowering, not of the resolver: only the
//! compiler knows which blocks `control_flow::recognize` inlines, and a
//! variable read only inside an inlined block is not captured at all. The
//! reference lowering reaches every variable by reference and never calls
//! this.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use ns_syntax::Span;
use ns_syntax::ast::{self, Expression, ExpressionKind, Statement, StatementKind};

use super::control_flow::{self, InlineForm};
use super::simultaneous;
use crate::types::Binding;

/// A body of one code family: its root, or a block literal named by its
/// span -- a real block's, or the fallback closure an inlined conditional's
/// arm becomes -- or the temporaries of a block the lowering inlines,
/// which live in the registers of every body that lowers it
/// (`r[vm.compiler.inlined-temporaries-fresh]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BodyKey {
    Root,
    Block(Span),
    Inlined(Span),
}

/// Where one of a body's own locals lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Register,
    /// Slot `0..vector_size` of the body's indirection vector.
    Vector(u16),
    /// A temporary of an inlined block that only the fallback closures of
    /// conditionals inside the block reach and that one of them would
    /// otherwise put in a vector: in its register on the Boolean paths,
    /// where no such closure exists, and in slot `0..vector_size` of the
    /// block's vector from the fallback path that makes one on
    /// (`r[vm.compiler.inlined-temporaries-split]`). Only a block's
    /// temporaries are ever split, and a block's needing ones all are, or
    /// none.
    Split(u16),
}

impl Place {
    /// The vector slot of a local a closure is handed the vector of.
    pub(crate) fn slot(self) -> Option<u16> {
        match self {
            Place::Register => None,
            Place::Vector(slot) | Place::Split(slot) => Some(slot),
        }
    }
}

/// The most expression nodes a split block's code may hold as the
/// lowering emits it: both copies, each with every block inside it, a
/// block split inside it twice too, and in a second copy every inlined
/// loop around a conditional whose fallback path may jump there once more,
/// as the fragment the jump lands in (`Walker::lowered_size`, which counts
/// the second copy whole and so bounds the code from above). Splitting a
/// block (`r[vm.compiler.inlined-temporaries-split]`) saves an allocation
/// and a memory access per access on its Boolean path, at the price of
/// that code; past this size it costs more -- in the code a body carries,
/// in the instruction cache and in the time the JIT compiles it -- than
/// the one vector per evaluation the block falls back to, which stays as
/// correct. 256 holds a loop body of some thirty statements twice; the
/// loops that motivated the split hold a tenth of it.
pub(crate) const SPLIT_SIZE_LIMIT: usize = 256;

/// Whether the analysis may split an inlined block's temporaries
/// (`Place::Split`). Refused only for a family compiled again because a
/// body of it grew past the instruction limit with its blocks split
/// (`super::lower_family`), so that splitting makes no body too large that
/// was not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Splitting {
    Allowed,
    Refused,
}

/// One entry of a block's copied values: a variable's value, or the whole
/// indirection vector of the body that declares the variables it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Captured {
    Variable { body: BodyKey, index: u16 },
    Vector { body: BodyKey },
}

impl Captured {
    /// The body that declares what is handed on.
    pub(crate) fn declaring(self) -> BodyKey {
        match self {
            Captured::Variable { body, .. } | Captured::Vector { body } => body,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BodyCaptures {
    /// One entry per local, by resolver index: the parameters, then the
    /// temporaries, in declaration order.
    pub(crate) places: Vec<Place>,
    pub(crate) vector_size: u16,
    /// One entry per local: whether a block of an inlined conditional in this
    /// body assigns it, and so whether the fallback closure of that
    /// conditional can write its register at any later time ("Fallback
    /// blocks"). What the protective copies read
    /// (`docs/design/execution.md`, "Fewer protective copies"): a send is a
    /// write of a local's register only for a local this names.
    pub(crate) branch_assigned: Vec<bool>,
    /// What this block is handed when it is created, in order; its registers
    /// are `argument_count + position`. Empty for `BodyKey::Root`. For the
    /// fallback closure of a conditional's arm, the temporaries of the
    /// inlined blocks around it in its frame that it needs: every other
    /// variable it reaches by reference.
    pub(crate) copied: Vec<Captured>,
    /// One entry per local: whether anything but its initialization may
    /// write it -- not a parameter, nor a local declared with `=` unless it
    /// is simultaneous (`Walker::declare`).
    pub(crate) mutable: Vec<bool>,
}

#[derive(Debug, Default)]
pub(crate) struct Captures {
    bodies: HashMap<BodyKey, BodyCaptures>,
    /// Whether any inlined block's temporaries are split.
    splits: bool,
    /// Set by a body of the family that passed the instruction limit:
    /// with `splits`, the family is compiled again without splitting
    /// (`super::lower_family`).
    instruction_limit_passed: Cell<bool>,
    /// Per body that lowers them -- a root or a real block, and a fallback
    /// closure an inlined conditional's arm becomes, the arm itself among
    /// them -- the spans of the inlined blocks with temporaries lowered into
    /// it, in the order the walk enters them: its layout gives each a run of
    /// registers of its own.
    inlined_scopes: HashMap<BodyKey, Vec<Span>>,
}

impl Captures {
    pub(crate) fn body(&self, key: BodyKey) -> &BodyCaptures {
        self.bodies
            .get(&key)
            .unwrap_or_else(|| panic!("internal: no capture analysis for body {key:?}"))
    }

    /// Whether each local of `key` may be written by more than its
    /// initialization, by resolver index.
    pub(crate) fn mutable(&self, key: BodyKey) -> &[bool] {
        &self.body(key).mutable
    }

    /// The inlined blocks with temporaries `key` lowers, in walk order.
    pub(crate) fn inlined_scopes(&self, key: BodyKey) -> &[Span] {
        self.inlined_scopes.get(&key).map_or(&[], Vec::as_slice)
    }

    /// Whether any inlined block's temporaries are split.
    pub(crate) fn splits(&self) -> bool {
        self.splits
    }

    /// Records that a body of the family passed the instruction limit.
    pub(crate) fn note_instruction_limit_passed(&self) {
        self.instruction_limit_passed.set(true);
    }

    /// Whether a body of the family passed the instruction limit.
    pub(crate) fn instruction_limit_passed(&self) -> bool {
        self.instruction_limit_passed.get()
    }

    #[cfg(test)]
    pub(crate) fn keys(&self) -> impl Iterator<Item = BodyKey> {
        self.bodies.keys().copied()
    }
}

/// A root body, in the order the optimized lowering lowers it: the local
/// initializers, then a slot initializer per initialized slot (an instance
/// initializer only), then the statements.
#[derive(Clone)]
pub(crate) struct RootBody<'a> {
    pub(crate) argument_count: usize,
    pub(crate) temporaries: &'a [ast::SlotDeclaration],
    pub(crate) slot_initializers: Vec<&'a Expression>,
    pub(crate) statements: &'a [Statement],
}

/// A body whose named locals do not fit a `u16` (`super::named_locals_fit`)
/// is neither declared nor walked, nor is anything nested in it: the
/// lowering compiles it to `super::body_too_large` without asking for its
/// layout, and the resolver's indices for its locals past `u16::MAX` name
/// nothing.
pub(crate) fn analyze(
    root: RootBody<'_>,
    bindings: &HashMap<Span, Binding>,
    splitting: Splitting,
) -> Captures {
    if !super::named_locals_fit(root.argument_count, root.temporaries.len()) {
        return Captures::default();
    }
    let argument_count = super::saturated_count(root.argument_count);
    let mut walker = Walker {
        bindings,
        scopes: Vec::new(),
        position: 0,
        next_loop: 0,
        creation: HashMap::new(),
        facts: HashMap::new(),
        locals: HashMap::new(),
        needs: HashMap::new(),
        inlined_scopes: HashMap::new(),
        splitting,
        vector_locals: HashSet::new(),
        splittable_blocks: HashSet::new(),
        nodes: 0,
        open_regions: Vec::new(),
    };
    walker.declare(BodyKey::Root, argument_count, root.temporaries);
    walker.scopes.push(Scope::Frame { key: BodyKey::Root });
    walker.open_region(OpenKind::Frame);
    walker.local_initializers(BodyKey::Root, argument_count, root.temporaries);
    for initializer in &root.slot_initializers {
        walker.expression(initializer);
    }
    walker.statements(root.statements);
    let root_region = walker
        .close_region()
        .expect("internal: the root body's region is the outermost");
    walker.scopes.pop();
    walker.finish(&root_region)
}

#[derive(Clone, Copy)]
enum Scope {
    Frame {
        key: BodyKey,
    },
    Inlined {
        /// A block of an inlined `ifTrue:`/`ifFalse:`/`and:`/`or:`, whose
        /// fallback path builds a real closure out of the same block.
        conditional: bool,
        /// The inlined loop this block belongs to, if any.
        loop_number: Option<u32>,
        /// The block's span: `BodyKey::Inlined` of it names the
        /// temporaries it declares, and, for a conditional's block,
        /// `BodyKey::Block` of it the fallback closure made of it.
        span: Span,
    },
}

/// A local, named by the body that declares it and its resolver index.
type LocalKey = (BodyKey, u16);

/// What a block needs of the bodies around it: each local once, in first
/// reference order, asked for once a reference and so without a walk.
#[derive(Default)]
struct Needs {
    in_order: Vec<LocalKey>,
    noted: HashSet<LocalKey>,
}

impl Needs {
    fn note(&mut self, local: LocalKey) {
        if self.noted.insert(local) {
            self.in_order.push(local);
        }
    }
}

#[derive(Default)]
struct Facts {
    /// A block other than the declaring body assigns it: always shared.
    written_by_block: bool,
    /// A real block reaches it -- not only the fallback closures of
    /// conditionals in its declaring frame -- so it cannot be split.
    reached_by_a_real_block: bool,
    /// The earliest position at which a real block that reads it is created.
    first_capture: Option<u32>,
    /// The inlined loops of the declaring body that were open at each such
    /// creation.
    capture_loops: HashSet<u32>,
    writes: Vec<Write>,
}

struct Write {
    position: u32,
    loops: Vec<u32>,
    /// Inside a block of an inlined conditional, whose fallback closure can
    /// run at any later time.
    conditional: bool,
}

struct Walker<'a> {
    bindings: &'a HashMap<Span, Binding>,
    /// Mirrors the resolver's scope chain: every block literal is a scope,
    /// inlined or not, so a `Binding`'s depth indexes it directly.
    scopes: Vec<Scope>,
    position: u32,
    next_loop: u32,
    /// Per real block: where its `MakeClosure` stands, and which inlined
    /// loops of its creating frame were open there.
    creation: HashMap<BodyKey, (u32, Vec<u32>)>,
    facts: HashMap<LocalKey, Facts>,
    /// Per body: whether each local is mutable, by resolver index.
    locals: HashMap<BodyKey, Vec<bool>>,
    /// Per real block: the variables of enclosing bodies it needs, in first
    /// reference order, including everything its own nested blocks need --
    /// and per fallback closure of a conditional's block, the temporaries of
    /// the inlined blocks around it in its frame that it or a block in it
    /// needs.
    needs: HashMap<BodyKey, Needs>,
    /// See `Captures::inlined_scopes`.
    inlined_scopes: HashMap<BodyKey, Vec<Span>>,
    splitting: Splitting,
    /// The mutable locals that need a vector (`needs_vector`), and the
    /// inlined blocks that may be split (`Walker::splittable`): decided
    /// once at the walk's end, before the split's size measure asks for
    /// them at every conditional.
    vector_locals: HashSet<LocalKey>,
    splittable_blocks: HashSet<Span>,
    /// The expression nodes walked so far: what sizes a region.
    nodes: usize,
    /// The regions open now, the root body's outermost.
    open_regions: Vec<OpenRegion>,
}

/// A part of the root body's code that the split's size measure weighs
/// apart (`Walker::lowered_size`): what the lowering may emit more than
/// once.
enum Region {
    /// An inlined block with temporaries, which a split lowers twice.
    Block {
        span: Span,
        nodes: usize,
        regions: Vec<Region>,
    },
    /// An inlined loop -- its condition and body -- which a split block's
    /// second copy lowers twice, as a fragment and a loop, around a
    /// conditional a jump lands at.
    Loop { nodes: usize, regions: Vec<Region> },
    /// A real block: a body of its own, which the frame's jumps never
    /// enter.
    Frame { nodes: usize, regions: Vec<Region> },
    /// An inlined conditional, by its arms: one whose fallback path may
    /// jump into a split block's second copy.
    Conditional { arms: Vec<Span> },
}

/// A region being walked: its kind, the nodes walked before it, the
/// regions inside it and their nodes. Its own nodes are those it holds
/// outside them.
struct OpenRegion {
    kind: OpenKind,
    start: usize,
    regions: Vec<Region>,
    inner_nodes: usize,
}

#[derive(Clone, Copy)]
enum OpenKind {
    Block(Span),
    Loop,
    Frame,
}

impl<'a> Walker<'a> {
    fn declare(&mut self, key: BodyKey, argument_count: u16, temporaries: &[ast::SlotDeclaration]) {
        // A parameter is immutable (§3.6), and so is a local slot declared
        // with `=`; only those can never need the vector. A simultaneous
        // temporary (§6.3.2) is written twice whatever its declaration says
        // -- its future, then its value at the clause's end -- and a
        // sibling's future block may have read it in between.
        let mutable = std::iter::repeat_n(false, argument_count as usize)
            .chain(temporaries.iter().map(|temporary| {
                temporary.mutability != ast::SlotMutability::Immutable || temporary.simultaneous
            }))
            .collect();
        self.locals.insert(key, mutable);
        self.needs.insert(key, Needs::default());
    }

    /// The innermost frame's key, and its position in `scopes`.
    fn current_frame(&self) -> (BodyKey, usize) {
        for (position, scope) in self.scopes.iter().enumerate().rev() {
            if let Scope::Frame { key } = scope {
                return (*key, position);
            }
        }
        unreachable!("internal: a capture walk outside every frame")
    }

    /// The loops opened above the scope at `position` that are open here:
    /// for a local of a frame every loop of that frame, for a temporary of
    /// an inlined block only the loops inside that block, since each
    /// evaluation of the block has temporaries of its own.
    fn open_loops(&self, position: usize) -> Vec<u32> {
        self.scopes[position + 1..]
            .iter()
            .filter_map(|scope| match scope {
                Scope::Inlined { loop_number, .. } => *loop_number,
                Scope::Frame { .. } => None,
            })
            .collect()
    }

    /// Whether anything between the scope at `position` and here is a
    /// block of an inlined conditional.
    fn inside_conditional(&self, position: usize) -> bool {
        self.scopes[position + 1..].iter().any(|scope| {
            matches!(
                scope,
                Scope::Inlined {
                    conditional: true,
                    ..
                }
            )
        })
    }

    /// The scope that declares the local a binding at `depth` names: a
    /// frame, or an inlined block with temporaries.
    fn declaring(&self, depth: u16) -> (BodyKey, usize) {
        let position = self.scopes.len() - 1 - depth as usize;
        match self.scopes[position] {
            Scope::Frame { key } => (key, position),
            Scope::Inlined { span, .. } => (BodyKey::Inlined(span), position),
        }
    }

    fn binding_of(&self, span: Span) -> Option<(u16, u16)> {
        match self.bindings.get(&span) {
            Some(Binding::Local(index)) => Some((0, *index)),
            Some(Binding::OuterLocal { depth, index }) => Some((*depth, *index)),
            _ => None,
        }
    }

    /// The bodies between the scope at `declaring_position`, which declares
    /// a local of `declaring_key`, and here, that reach the local as a
    /// closure does -- through what they were handed when they were made --
    /// outermost first: every real block, and, for a temporary of an
    /// inlined block, also the fallback closure of every conditional's
    /// block in the same frame. Such a closure reaches its frame's own
    /// locals by reference, which a temporary of an inlined block would
    /// outlive: the frame's register holds the temporary of a later
    /// evaluation by the time a kept fallback closure runs
    /// (`r[vm.compiler.inlined-temporaries-fresh]`). Past a real block, a
    /// conditional's fallback closure reaches the variable by reference
    /// through that block, which holds it for as long as it runs.
    fn blocks_between(&self, declaring_key: BodyKey, declaring_position: usize) -> Vec<BodyKey> {
        let mut through_a_frame = !matches!(declaring_key, BodyKey::Inlined(_));
        self.scopes[declaring_position + 1..]
            .iter()
            .filter_map(|scope| match scope {
                Scope::Frame { key } => {
                    through_a_frame = true;
                    Some(*key)
                }
                Scope::Inlined {
                    conditional: true,
                    span,
                    ..
                } if !through_a_frame => Some(BodyKey::Block(*span)),
                Scope::Inlined { .. } => None,
            })
            .collect()
    }

    /// Every block between the scope that declares a local and here
    /// (`blocks_between`) needs that local -- a middle block carries what an
    /// inner one needs -- and the outermost of those blocks is where it is
    /// captured. Answers that outermost block, or `None` when the reference
    /// stands where the local is a register of its own.
    fn note_need(
        &mut self,
        declaring_key: BodyKey,
        index: u16,
        declaring_position: usize,
    ) -> Option<BodyKey> {
        let blocks = self.blocks_between(declaring_key, declaring_position);
        let outermost = blocks.first().copied()?;
        if matches!(declaring_key, BodyKey::Inlined(_))
            && self.scopes[declaring_position + 1..]
                .iter()
                .any(|scope| matches!(scope, Scope::Frame { .. }))
        {
            self.facts
                .entry((declaring_key, index))
                .or_default()
                .reached_by_a_real_block = true;
        }
        for block in &blocks {
            self.needs
                .get_mut(block)
                .expect("internal: undeclared block")
                .note((declaring_key, index));
        }
        Some(outermost)
    }

    /// A read of a local: every block between its declaring scope and here
    /// needs it, and the outermost of those blocks is where it is captured.
    fn reference(&mut self, identifier: &ast::Identifier) {
        let Some((depth, index)) = self.binding_of(identifier.span) else {
            return;
        };
        let (declaring_key, declaring_position) = self.declaring(depth);
        let Some(outermost) = self.note_need(declaring_key, index, declaring_position) else {
            return;
        };
        let (position, loops) = self
            .creation
            .get(&outermost)
            .cloned()
            .expect("internal: a block referenced before it was entered");
        let facts = self.facts.entry((declaring_key, index)).or_default();
        facts.first_capture = Some(match facts.first_capture {
            Some(earlier) => earlier.min(position),
            None => position,
        });
        facts.capture_loops.extend(loops);
    }

    /// A write of a local, from wherever the walk currently stands.
    fn write(&mut self, declaring_key: BodyKey, index: u16, declaring_position: usize) {
        self.position += 1;
        if !self
            .blocks_between(declaring_key, declaring_position)
            .is_empty()
        {
            // A block that only ever *writes* an enclosing local still needs
            // to reach it, so it is handed the vector exactly as a reading
            // block would be -- and every block between it and the declaring
            // scope has to carry that vector to it.
            self.note_need(declaring_key, index, declaring_position);
            self.facts
                .entry((declaring_key, index))
                .or_default()
                .written_by_block = true;
            return;
        }
        let write = Write {
            position: self.position,
            loops: self.open_loops(declaring_position),
            conditional: self.inside_conditional(declaring_position),
        };
        self.facts
            .entry((declaring_key, index))
            .or_default()
            .writes
            .push(write);
    }

    fn assign(&mut self, target: &ast::Identifier) {
        let Some((depth, index)) = self.binding_of(target.span) else {
            return;
        };
        let (declaring_key, declaring_position) = self.declaring(depth);
        self.write(declaring_key, index, declaring_position);
    }

    fn local_initializers(
        &mut self,
        key: BodyKey,
        argument_count: u16,
        temporaries: &[ast::SlotDeclaration],
    ) {
        let frame_position = self.scopes.len() - 1;
        for (offset, temporary) in temporaries.iter().enumerate() {
            let Some(initializer) = &temporary.initializer else {
                continue;
            };
            // A simultaneous initializer is its future's block, walked as the
            // real block the lowering makes of it, so what it reads is
            // captured there (`simultaneous::future_block`).
            match simultaneous::future_block(temporary) {
                Some(block) => self.expression(&block),
                None => self.expression(initializer),
            }
            self.write(
                key,
                super::temporary_index(argument_count, offset),
                frame_position,
            );
        }
        // The clause's end: each simultaneous temporary written again with
        // its resolved value, in declaration order, after every future's
        // block was created.
        for (offset, temporary) in temporaries.iter().enumerate() {
            if temporary.simultaneous && temporary.initializer.is_some() {
                self.write(
                    key,
                    super::temporary_index(argument_count, offset),
                    frame_position,
                );
            }
        }
    }

    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            match &statement.kind {
                StatementKind::Expression(expression) | StatementKind::Return(expression) => {
                    self.expression(expression)
                }
            }
        }
    }

    fn expression(&mut self, expression: &Expression) {
        self.nodes += 1;
        match &expression.kind {
            ExpressionKind::Identifier(identifier) => self.reference(identifier),
            // An object literal is refused by `parse`
            // (`r[syntax.gap.object-literal]`).
            ExpressionKind::Literal(_) | ExpressionKind::ObjectLiteral(_) => {}
            ExpressionKind::Interpolation(interpolation) => {
                for inner in interpolation.expressions() {
                    self.expression(inner);
                }
            }
            ExpressionKind::Assign { target, value, .. } => {
                self.expression(value);
                self.assign(target);
            }
            ExpressionKind::Send(send) => self.send(send),
            ExpressionKind::Cascade(cascade) => {
                self.expression(&cascade.receiver);
                for message in std::iter::once(&cascade.first).chain(cascade.rest.iter()) {
                    for argument in &message.arguments {
                        self.expression(argument);
                    }
                }
            }
            ExpressionKind::Block(block) => self.real_block(block),
            ExpressionKind::DynamicArray { elements, .. } => {
                for element in elements {
                    self.expression(element);
                }
            }
        }
    }

    /// Mirrors `lower_send` through the shared gate: only an ordinary
    /// explicit-receiver send is offered to `recognize`, and a lexical or
    /// `super` send has no receiver expression to walk.
    fn send(&mut self, send: &ast::Send) {
        if control_flow::is_ordinary_send(self.bindings, send) {
            // A mirror send's failure block is lowered inline
            // (`lower_mirror_send`), so it is no closure here either. It is
            // not `conditional`: that flag says a fallback closure built out
            // of the block can write this frame later, and a `SendMirror`
            // builds none -- a receiver that is not the mirror is an internal
            // error, not a send (`interpreter::mirror::send_inlined`).
            if let Some((_, block)) = control_flow::recognize_mirror_send(self.bindings, send) {
                self.expression(&send.receiver);
                let arguments = &send.message.arguments;
                for argument in &arguments[..arguments.len() - 1] {
                    self.expression(argument);
                }
                self.inlined_block(block, false, None);
                return;
            }
            if let Some(form) = control_flow::recognize(send) {
                self.inlined(send, form);
                return;
            }
            self.expression(&send.receiver);
        }
        for argument in &send.message.arguments {
            self.expression(argument);
        }
    }

    fn inlined(&mut self, send: &ast::Send, form: InlineForm<'_>) {
        match form {
            InlineForm::IfTrueIfFalse(first, second) => {
                self.expression(&send.receiver);
                self.note_conditional(vec![first.span, second.span]);
                self.inlined_block(first, true, None);
                self.inlined_block(second, true, None);
            }
            InlineForm::IfTrue(block)
            | InlineForm::IfFalse(block)
            | InlineForm::And(block)
            | InlineForm::Or(block) => {
                self.expression(&send.receiver);
                self.note_conditional(vec![block.span]);
                self.inlined_block(block, true, None);
            }
            InlineForm::WhileTrue { condition, body }
            | InlineForm::WhileFalse { condition, body } => {
                let number = self.next_loop;
                self.next_loop += 1;
                self.open_region(OpenKind::Loop);
                self.inlined_block(condition, false, Some(number));
                if let Some(body) = body {
                    self.inlined_block(body, false, Some(number));
                }
                self.close_region();
            }
            InlineForm::Repeat { body } => {
                let number = self.next_loop;
                self.next_loop += 1;
                self.open_region(OpenKind::Loop);
                self.inlined_block(body, false, Some(number));
                self.close_region();
            }
        }
    }

    /// Opens a region of the split's size measure where the walk stands.
    fn open_region(&mut self, kind: OpenKind) {
        self.open_regions.push(OpenRegion {
            kind,
            start: self.nodes,
            regions: Vec::new(),
            inner_nodes: 0,
        });
    }

    /// Closes the innermost region, which joins the one around it, and
    /// answers it where none is around it: the root body's.
    fn close_region(&mut self) -> Option<Region> {
        let open = self
            .open_regions
            .pop()
            .expect("internal: a region closed that was never opened");
        let total = self.nodes - open.start;
        let nodes = total - open.inner_nodes;
        let regions = open.regions;
        let region = match open.kind {
            OpenKind::Block(span) => Region::Block {
                span,
                nodes,
                regions,
            },
            OpenKind::Loop => Region::Loop { nodes, regions },
            OpenKind::Frame => Region::Frame { nodes, regions },
        };
        match self.open_regions.last_mut() {
            Some(around) => {
                around.inner_nodes += total;
                around.regions.push(region);
                None
            }
            None => Some(region),
        }
    }

    /// An inlined conditional whose arms are `arms`, in the region the
    /// walk stands in.
    fn note_conditional(&mut self, arms: Vec<Span>) {
        if let Some(around) = self.open_regions.last_mut() {
            around.regions.push(Region::Conditional { arms });
        }
    }

    fn inlined_block(
        &mut self,
        block: &ast::BlockExpression,
        conditional: bool,
        loop_number: Option<u32>,
    ) {
        if conditional {
            // The fallback closure made of the block when the receiver is
            // not a Boolean: made where the conditional stands, and handed
            // the temporaries of the inlined blocks around it in this frame
            // that it needs (`blocks_between`). It reaches its frame's own
            // locals by reference and declares none itself: it lowers the
            // block as this frame does, inline, so that every body that
            // makes a block of what is nested in it hands that block the
            // same (`docs/design/execution.md`, "Fallback blocks").
            let key = BodyKey::Block(block.span);
            let (_, creating_frame) = self.current_frame();
            self.position += 1;
            let loops = self.open_loops(creating_frame);
            self.creation.insert(key, (self.position, loops));
            self.declare(key, 0, &[]);
        }
        // Every body that lowers the block inline gives its temporaries
        // registers of its own: the frame, the fallback closure of every
        // conditional's block between the frame and this one, and this
        // one's own. At most as many as conditionals nest, which the
        // parser bounds.
        let lowering_bodies: Vec<BodyKey> =
            if block.body.temporaries.is_empty() {
                Vec::new()
            } else {
                let (frame, frame_position) = self.current_frame();
                std::iter::once(frame)
                    .chain(self.scopes[frame_position + 1..].iter().filter_map(
                        |scope| match scope {
                            Scope::Inlined {
                                conditional: true,
                                span,
                                ..
                            } => Some(BodyKey::Block(*span)),
                            Scope::Inlined { .. } | Scope::Frame { .. } => None,
                        },
                    ))
                    .chain(conditional.then_some(BodyKey::Block(block.span)))
                    .collect()
            };
        self.scopes.push(Scope::Inlined {
            conditional,
            loop_number,
            span: block.span,
        });
        let with_temporaries = !lowering_bodies.is_empty();
        if with_temporaries {
            // The gate admits only temporaries that fit
            // (`control_flow::as_inlinable_block`).
            let key = BodyKey::Inlined(block.span);
            self.declare(key, 0, &block.body.temporaries);
            for body in lowering_bodies {
                self.inlined_scopes
                    .entry(body)
                    .or_default()
                    .push(block.span);
            }
            self.open_region(OpenKind::Block(block.span));
            self.local_initializers(key, 0, &block.body.temporaries);
        }
        self.statements(&block.body.statements);
        if with_temporaries {
            self.close_region();
        }
        self.scopes.pop();
    }

    fn real_block(&mut self, block: &ast::BlockExpression) {
        if !super::named_locals_fit(block.parameters.len(), block.body.temporaries.len()) {
            return;
        }
        let key = BodyKey::Block(block.span);
        let (_, creating_frame) = self.current_frame();
        self.position += 1;
        let loops = self.open_loops(creating_frame);
        self.creation.insert(key, (self.position, loops));
        let argument_count = super::saturated_count(block.parameters.len());
        self.declare(key, argument_count, &block.body.temporaries);
        self.scopes.push(Scope::Frame { key });
        self.open_region(OpenKind::Frame);
        self.local_initializers(key, argument_count, &block.body.temporaries);
        self.statements(&block.body.statements);
        self.close_region();
        self.scopes.pop();
    }

    /// The inlined blocks whose temporaries are split: each whose every
    /// temporary that needs a vector is reached by no real block, and
    /// whose code, lowered as `lowered_size` measures it, stays within
    /// `SPLIT_SIZE_LIMIT` -- the blocks inside it decided first.
    fn split_blocks(&self, root: &Region) -> HashSet<Span> {
        let mut split = HashSet::new();
        if self.splitting == Splitting::Allowed {
            self.decide_splits(root, &mut split);
        }
        split
    }

    /// `split_blocks` for the blocks in `region`, innermost first.
    fn decide_splits(&self, region: &Region, split: &mut HashSet<Span>) {
        let (Region::Block { regions, .. }
        | Region::Loop { regions, .. }
        | Region::Frame { regions, .. }) = region
        else {
            return;
        };
        for inner in regions {
            self.decide_splits(inner, split);
        }
        if let Region::Block { span, .. } = region
            && self.splittable_blocks.contains(span)
        {
            split.insert(*span);
            if self.lowered_size(region, false, split) > SPLIT_SIZE_LIMIT {
                split.remove(span);
            }
        }
    }

    /// Whether the inlined block `span` has a temporary that needs a
    /// vector, and no such temporary a real block reaches: whether only
    /// fallback paths need its vector.
    fn splittable(&self, span: Span) -> bool {
        let key = BodyKey::Inlined(span);
        let mutable = &self.locals[&key];
        let needing: Vec<&Facts> = (0..mutable.len())
            .map(|index| (key, super::local_index(index)))
            .filter(|local| self.vector_locals.contains(local))
            .filter_map(|local| self.facts.get(&local))
            .collect();
        !needing.is_empty() && needing.iter().all(|facts| !facts.reached_by_a_real_block)
    }

    /// Whether the fallback path of the conditional whose arms are `arms`
    /// may jump into a split block's second copy: whether an arm needs a
    /// temporary that may be split.
    fn may_jump(&self, arms: &[Span]) -> bool {
        arms.iter().any(|arm| {
            self.needs.get(&BodyKey::Block(*arm)).is_some_and(|needs| {
                needs.in_order.iter().any(|(body, index)| match body {
                    BodyKey::Inlined(span) => {
                        self.vector_locals.contains(&(*body, *index))
                            && self.splittable_blocks.contains(span)
                    }
                    _ => false,
                })
            })
        })
    }

    /// Whether `regions` hold, in their own frame, a conditional whose
    /// fallback path may jump into a split block's second copy.
    fn holds_a_jump(&self, regions: &[Region]) -> bool {
        regions.iter().any(|region| match region {
            Region::Conditional { arms } => self.may_jump(arms),
            Region::Block { regions, .. } | Region::Loop { regions, .. } => {
                self.holds_a_jump(regions)
            }
            Region::Frame { .. } => false,
        })
    }

    /// The expression nodes of the code the lowering emits for `region`
    /// where the blocks `split` are split -- at most, so that a block
    /// within the limit is one whose code is: a split block's code twice,
    /// its second copy whole, and in a second copy, where `active`, each
    /// inlined loop around a conditional that may jump once more, as the
    /// fragment `Lowerer::lower_while` lowers in front of it -- the loop
    /// itself lowered as outside every second copy, the fragment as inside
    /// --, so that the code inside `d` such nested loops counts `d + 2`
    /// times. A real block's body is compiled once whatever copies of the
    /// code around it make it, but counted with each, which bounds the code
    /// from above. Past `SPLIT_SIZE_LIMIT`
    /// the count stops early: the measure only decides a comparison.
    fn lowered_size(&self, region: &Region, active: bool, split: &HashSet<Span>) -> usize {
        match region {
            Region::Block {
                span,
                nodes,
                regions,
            } => {
                let first = self.lowered_sum(*nodes, regions, active, split);
                if split.contains(span) {
                    first.saturating_add(self.lowered_sum(*nodes, regions, true, split))
                } else {
                    first
                }
            }
            Region::Loop { nodes, regions } => {
                if active && self.holds_a_jump(regions) {
                    let fragment = self.lowered_sum(*nodes, regions, true, split);
                    fragment.saturating_add(self.lowered_sum(*nodes, regions, false, split))
                } else {
                    self.lowered_sum(*nodes, regions, active, split)
                }
            }
            Region::Frame { nodes, regions } => self.lowered_sum(*nodes, regions, false, split),
            Region::Conditional { .. } => 0,
        }
    }

    /// `nodes` and the `lowered_size` of each of `regions`.
    fn lowered_sum(
        &self,
        nodes: usize,
        regions: &[Region],
        active: bool,
        split: &HashSet<Span>,
    ) -> usize {
        let mut total = nodes;
        for region in regions {
            if total > SPLIT_SIZE_LIMIT {
                break;
            }
            total = total.saturating_add(self.lowered_size(region, active, split));
        }
        total
    }

    /// Decides `vector_locals`, each local's writes read once, and then
    /// `splittable_blocks`, each block's locals.
    fn decide_vectors(&mut self) {
        self.vector_locals = self
            .facts
            .iter()
            .filter(|((body, index), facts)| {
                self.locals[body][usize::from(*index)] && needs_vector(facts)
            })
            .map(|(local, _)| *local)
            .collect();
        self.splittable_blocks = self
            .locals
            .keys()
            .filter_map(|key| match key {
                BodyKey::Inlined(span) if self.splittable(*span) => Some(*span),
                _ => None,
            })
            .collect();
    }

    fn finish(mut self, root: &Region) -> Captures {
        self.decide_vectors();
        let split = self.split_blocks(root);
        let mut bodies: HashMap<BodyKey, BodyCaptures> = HashMap::new();
        for (key, mutable) in &self.locals {
            let mut places = vec![Place::Register; mutable.len()];
            let mut branch_assigned = vec![false; mutable.len()];
            let mut vector_size = 0;
            let splits = matches!(key, BodyKey::Inlined(span) if split.contains(span));
            for index in 0..mutable.len() {
                // Every declared body's locals fit a `u16` (`analyze`).
                let Some(facts) = self.facts.get(&(*key, super::local_index(index))) else {
                    continue;
                };
                branch_assigned[index] = facts.writes.iter().any(|write| write.conditional);
                if self
                    .vector_locals
                    .contains(&(*key, super::local_index(index)))
                {
                    places[index] = if splits {
                        Place::Split(vector_size)
                    } else {
                        Place::Vector(vector_size)
                    };
                    // At most one slot per local, and the locals fit.
                    vector_size = vector_size
                        .checked_add(1)
                        .expect("internal: more vector slots than a body has locals");
                }
            }
            bodies.insert(
                *key,
                BodyCaptures {
                    places,
                    vector_size,
                    branch_assigned,
                    copied: Vec::new(),
                    mutable: mutable.clone(),
                },
            );
        }
        for (block, needs) in &self.needs {
            let mut copied: Vec<Captured> = Vec::new();
            let mut handed: HashSet<Captured> = HashSet::new();
            for (body, index) in &needs.in_order {
                let entry = match bodies[body].places[*index as usize] {
                    Place::Register => Captured::Variable {
                        body: *body,
                        index: *index,
                    },
                    // Only a conditional's fallback closure reaches a split
                    // temporary, and it is made only once the vector is.
                    Place::Vector(_) | Place::Split(_) => Captured::Vector { body: *body },
                };
                if handed.insert(entry) {
                    copied.push(entry);
                }
            }
            bodies
                .get_mut(block)
                .expect("internal: undeclared block")
                .copied = copied;
        }
        Captures {
            bodies,
            splits: !split.is_empty(),
            instruction_limit_passed: Cell::new(false),
            inlined_scopes: self.inlined_scopes,
        }
    }
}

/// The rule (`docs/design/execution.md`, "Where the analysis lives"): a
/// captured mutable local is copied unless something can write it once a
/// block holds it.
fn needs_vector(facts: &Facts) -> bool {
    if facts.written_by_block {
        return true;
    }
    let Some(first_capture) = facts.first_capture else {
        return false;
    };
    facts.writes.iter().any(|write| {
        write.position > first_capture
            || write.conditional
            || write
                .loops
                .iter()
                .any(|number| facts.capture_loops.contains(number))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::formatdoc;
    use std::path::PathBuf;

    /// Analyses the first instance-side method of a one-method module.
    fn analyze_method(body: &str) -> Captures {
        analyze_method_splitting(body, Splitting::Allowed)
    }

    /// `analyze_method`, splitting as `splitting` says.
    fn analyze_method_splitting(body: &str, splitting: Splitting) -> Captures {
        let source = formatdoc! {"
            class X = Object new (
            ) (
              foo = ( {body} )
            ) : ()
        "};
        let module = ns_syntax::parse(&source).expect("parse");
        let resolved = crate::resolve(
            module,
            std::rc::Rc::from(source.as_str()),
            crate::SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let method = resolved
            .module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("a method")
            .clone();
        analyze(
            RootBody {
                argument_count: 0,
                temporaries: &method.body.temporaries,
                slot_initializers: Vec::new(),
                statements: &method.body.statements,
            },
            &resolved.bindings,
            splitting,
        )
    }

    /// The root body's place for the local at `index`.
    fn place(captures: &Captures, index: usize) -> Place {
        captures.body(BodyKey::Root).places[index]
    }

    /// The one block of a body whose root has exactly one block literal.
    fn only_block(captures: &Captures) -> &BodyCaptures {
        let keys: Vec<BodyKey> = captures
            .keys()
            .filter(|key| *key != BodyKey::Root)
            .collect();
        assert_eq!(keys.len(), 1, "expected exactly one block literal");
        captures.body(keys[0])
    }

    /// The only inlined block with temporaries `captures` holds, and the
    /// places of those temporaries.
    fn only_inlined(captures: &Captures) -> (BodyKey, &BodyCaptures) {
        let keys: Vec<BodyKey> = captures
            .keys()
            .filter(|key| matches!(key, BodyKey::Inlined(_)))
            .collect();
        assert_eq!(
            keys.len(),
            1,
            "expected exactly one inlined block with temporaries"
        );
        (keys[0], captures.body(keys[0]))
    }

    // spec: vm.compiler.inlined-temporaries-fresh
    #[test]
    fn an_inlined_temporary_set_once_per_turn_is_copied() {
        // The loop around the capture is the method's, not the block's: each
        // turn has a temporary of its own, so the closure copies it.
        let captures =
            analyze_method("| i ::= 0. | [i < 3] whileTrue: [ | t ::= i. | [t]. i:: i + 1 ]");
        let (key, inlined) = only_inlined(&captures);
        assert_eq!(inlined.places, vec![Place::Register]);
        assert_eq!(
            captures.inlined_scopes(BodyKey::Root),
            &[match key {
                BodyKey::Inlined(span) => span,
                _ => unreachable!(),
            }]
        );
        let block = captures
            .keys()
            .find(|key| matches!(key, BodyKey::Block(_)))
            .map(|key| captures.body(key))
            .expect("the captured block");
        assert_eq!(
            block.copied,
            vec![Captured::Variable {
                body: key,
                index: 0
            }]
        );
    }

    // spec: vm.compiler.inlined-temporaries-fresh
    #[test]
    fn an_inlined_temporary_written_after_its_capture_lives_in_a_vector() {
        let captures = analyze_method(
            "| i ::= 0. | [i < 3] whileTrue: [ | t ::= i. | [t]. t:: 9. i:: i + 1 ]",
        );
        let (_, inlined) = only_inlined(&captures);
        assert_eq!(inlined.places, vec![Place::Vector(0)]);
        assert_eq!(inlined.vector_size, 1);
    }

    // spec: vm.compiler.inlined-temporaries-fresh
    // spec: vm.compiler.inlined-temporaries-split
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn a_fallback_closure_is_handed_the_inlined_temporaries_it_reads() {
        // The conditional's fallback closure would read the frame's register
        // by reference, which a later turn overwrites: it is handed `t`, and
        // `t`, written inside the conditional, lives in the turn's vector --
        // on the fallback path only, the block split.
        let captures = analyze_method(
            "| i ::= 0. | [i < 3] whileTrue: [ | t ::= i. | i > 1 ifTrue: [t:: t + 1]. i:: i + 1 ]",
        );
        let (key, inlined) = only_inlined(&captures);
        assert_eq!(inlined.places, vec![Place::Split(0)]);
        assert_eq!(inlined.vector_size, 1);
        let arm = captures
            .keys()
            .find(|candidate| matches!(candidate, BodyKey::Block(_)))
            .map(|candidate| captures.body(candidate))
            .expect("the conditional's arm");
        assert_eq!(arm.copied, vec![Captured::Vector { body: key }]);
    }

    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_block_compiled_again_unsplit_keeps_its_temporaries_in_the_vector() {
        let captures = analyze_method_splitting(
            "| i ::= 0. | [i < 3] whileTrue: [ | t ::= i. | i > 1 ifTrue: [t:: t + 1]. i:: i + 1 ]",
            Splitting::Refused,
        );
        let (_, inlined) = only_inlined(&captures);
        assert_eq!(inlined.places, vec![Place::Vector(0)]);
    }

    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_temporary_a_real_block_reaches_keeps_its_block_unsplit() {
        // The real block `[t]` is made on the Boolean path too, so the
        // vector it is handed must exist there: no split.
        let captures = analyze_method(
            "| i ::= 0. r ::= nil. | [i < 3] whileTrue: [ | t ::= i. | r:: [t]. i > 1 ifTrue: [t:: t + 1]. i:: i + 1 ]",
        );
        let (_, inlined) = only_inlined(&captures);
        assert_eq!(inlined.places, vec![Place::Vector(0)]);
    }

    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_block_past_the_split_limit_keeps_its_temporaries_in_the_vector() {
        let filler = " t:: t + 1.".repeat(SPLIT_SIZE_LIMIT / 2);
        let captures = analyze_method(&format!(
            "| i ::= 0. | [i < 3] whileTrue: [ | t ::= i. | i > 1 ifTrue: [t:: t + 1].{filler} i:: i + 1 ]"
        ));
        let (_, inlined) = only_inlined(&captures);
        assert_eq!(inlined.places, vec![Place::Vector(0)]);
        let small = analyze_method(
            "| i ::= 0. | [i < 3] whileTrue: [ | t ::= i. | i > 1 ifTrue: [t:: t + 1]. t:: t + 1. i:: i + 1 ]",
        );
        assert_eq!(only_inlined(&small).1.places, vec![Place::Split(0)]);
    }

    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_loop_around_a_jumping_conditional_counts_once_more_in_the_second_copy() {
        // The same loop and conditional, both within the limit lowered
        // twice: around the conditional, the second copy lowers the loop
        // once more as the fragment the jump lands in, which passes the
        // limit; after the loop, nothing is lowered a third time.
        let filler = " t:: t + 1.".repeat(24);
        let around = analyze_method(&format!(
            "| i ::= 0. j ::= 0. | [i < 3] whileTrue: [ | t ::= i. | [j < 1] whileTrue: [ i > 1 ifTrue: [t:: t + 1].{filler} j:: j + 1 ]. i:: i + 1 ]"
        ));
        assert_eq!(
            only_inlined(&around).1.places,
            vec![Place::Vector(0)],
            "the fragment counted"
        );
        let after = analyze_method(&format!(
            "| i ::= 0. j ::= 0. | [i < 3] whileTrue: [ | t ::= i. | [j < 1] whileTrue: [{filler} j:: j + 1 ]. i > 1 ifTrue: [t:: t + 1]. i:: i + 1 ]"
        ));
        assert_eq!(only_inlined(&after).1.places, vec![Place::Split(0)]);
    }

    #[test]
    fn a_variable_written_only_before_capture_is_copied() {
        let captures = analyze_method("| x ::= 0. | x:: 7. ^[x]");
        assert_eq!(place(&captures, 0), Place::Register);
        assert_eq!(
            only_block(&captures).copied,
            vec![Captured::Variable {
                body: BodyKey::Root,
                index: 0
            }]
        );
    }

    #[test]
    fn a_variable_written_after_capture_goes_into_the_vector() {
        let captures = analyze_method("| x ::= 0. reader ::= nil. | reader:: [x]. x:: 2. ^reader");
        assert_eq!(place(&captures, 0), Place::Vector(0));
        assert_eq!(captures.body(BodyKey::Root).vector_size, 1);
        assert_eq!(
            only_block(&captures).copied,
            vec![Captured::Vector {
                body: BodyKey::Root
            }]
        );
    }

    /// A simultaneous temporary is written twice -- its future, then its
    /// value at the clause's end -- so a sibling's future block that reads it
    /// must share it through the vector, not copy the nil its register held.
    #[test]
    fn a_simultaneous_temporary_a_sibling_reads_goes_into_the_vector() {
        let captures = analyze_method("|| first = [second]. second = 2. || ^first");
        assert_eq!(
            place(&captures, 1),
            Place::Vector(0),
            "second is read by first's future block and written at the clause's end"
        );
    }

    #[test]
    fn a_variable_a_block_writes_goes_into_the_vector() {
        let captures = analyze_method("| count ::= 0. | ^[count:: count + 1]");
        assert_eq!(place(&captures, 0), Place::Vector(0));
    }

    /// A block that never reads the variable still has to be handed its
    /// scope's vector: the write goes through it.
    #[test]
    fn a_block_that_only_writes_is_handed_the_vector() {
        let captures = analyze_method("| count ::= 0. | ^[count:: 1]");
        assert_eq!(place(&captures, 0), Place::Vector(0));
        assert_eq!(
            only_block(&captures).copied,
            vec![Captured::Vector {
                body: BodyKey::Root
            }]
        );
    }

    /// And so does every block between it and the declaring frame.
    #[test]
    fn a_middle_block_carries_a_vector_an_inner_block_only_writes() {
        let captures = analyze_method("| count ::= 0. | ^[[count:: 1]]");
        let blocks: Vec<&BodyCaptures> = captures
            .keys()
            .filter(|key| *key != BodyKey::Root)
            .map(|key| captures.body(key))
            .collect();
        assert_eq!(blocks.len(), 2);
        for block in blocks {
            assert_eq!(
                block.copied,
                vec![Captured::Vector {
                    body: BodyKey::Root
                }]
            );
        }
    }

    #[test]
    fn a_parameter_and_an_immutable_local_are_never_in_the_vector() {
        let captures = analyze_method("| five = 5. | ^[five]");
        assert_eq!(place(&captures, 0), Place::Register);
    }

    #[test]
    fn a_write_in_an_inlined_loop_that_also_captures_goes_into_the_vector() {
        let captures = analyze_method(
            "| index ::= 0. x ::= 0. blocks ::= nil. | \
             [index < 3] whileTrue: [x:: index. blocks add: [x]. index:: index + 1]. ^blocks",
        );
        assert_eq!(place(&captures, 1), Place::Vector(0));
    }

    #[test]
    fn a_write_in_an_inlined_loop_condition_that_also_captures_goes_into_the_vector() {
        let captures = analyze_method(
            "| index ::= 0. x ::= 0. blocks ::= nil. | \
             [x:: index. index < 3] whileTrue: [blocks add: [x]. index:: index + 1]. ^blocks",
        );
        assert_eq!(place(&captures, 1), Place::Vector(0));
    }

    #[test]
    fn a_write_in_an_inlined_branch_goes_into_the_vector_only_when_a_block_captures() {
        let captured = analyze_method(
            "| x ::= 1. reader ::= nil. | true ifTrue: [x:: 2]. reader:: [x]. ^reader",
        );
        assert_eq!(place(&captured, 0), Place::Vector(0));
        assert!(captured.body(BodyKey::Root).branch_assigned[0]);

        let uncaptured = analyze_method("| x ::= 1. | true ifTrue: [x:: 2]. ^x");
        assert_eq!(place(&uncaptured, 0), Place::Register);
        assert!(uncaptured.body(BodyKey::Root).branch_assigned[0]);
    }

    /// A mirror send's failure block is inlined but builds no fallback
    /// closure, so a local it assigns is not `branch_assigned`: no later
    /// send can write it, and it stays in its register.
    #[test]
    fn a_write_in_a_mirror_sends_failure_block_is_not_branch_assigned() {
        let source = indoc::indoc! {"
            class K vmMirror: theMirror = Object new (
              | private vmMirror = theMirror. |
            ) (
              class C = Object new () (
                foo = ( | x ::= 1. | vmMirror stringSize: self ifFail: [x:: 2]. ^x )
              )
            ) : ()
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let Ok(resolved) = crate::resolver::resolve_kernel(
            module,
            std::rc::Rc::from(source),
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
        let captures = analyze(
            RootBody {
                argument_count: 0,
                temporaries: &method.body.temporaries,
                slot_initializers: Vec::new(),
                statements: &method.body.statements,
            },
            &resolved.bindings,
            Splitting::Allowed,
        );
        assert_eq!(place(&captures, 0), Place::Register);
        assert!(!captures.body(BodyKey::Root).branch_assigned[0]);
        // The failure block is no closure: the root is the only body.
        assert_eq!(captures.bodies.len(), 1);
    }

    #[test]
    fn a_variable_read_only_in_an_inlined_block_is_not_captured() {
        let captures = analyze_method("| x ::= 4. | ^true ifTrue: [x + 1] ifFalse: [0]");
        assert_eq!(place(&captures, 0), Place::Register);
        // The arms are declared as the fallback closures made of them when
        // the receiver is not a Boolean, which reach the method's own locals
        // by reference: neither is handed anything.
        assert_eq!(captures.keys().count(), 3);
        assert!(
            captures
                .keys()
                .all(|key| captures.body(key).copied.is_empty())
        );
    }

    #[test]
    fn a_middle_block_carries_what_an_inner_block_needs() {
        let captures = analyze_method("| x ::= 1. | ^[[x]]");
        let mut blocks: Vec<&BodyCaptures> = captures
            .keys()
            .filter(|key| *key != BodyKey::Root)
            .map(|key| captures.body(key))
            .collect();
        assert_eq!(blocks.len(), 2);
        blocks.sort_by_key(|block| block.copied.len());
        for block in blocks {
            assert_eq!(
                block.copied,
                vec![Captured::Variable {
                    body: BodyKey::Root,
                    index: 0
                }]
            );
        }
    }

    #[test]
    fn an_initializer_of_a_local_counts_as_a_write() {
        // The reader is created first, so the initializer of `x` -- which the
        // lowering runs as the body's first statements, in declaration order
        // -- writes after the capture.
        let captures = analyze_method("| reader ::= [x]. x ::= 1. | ^reader");
        assert_eq!(place(&captures, 1), Place::Vector(0));
    }
}
