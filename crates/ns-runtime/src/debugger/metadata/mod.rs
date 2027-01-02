//! A body's debugger metadata: its statement starts, its sends and its
//! named variables (`docs/design/debugger.md`, decisions 4, 10 and 13).
//! Never stored with the body: the debugger compiles the body's source
//! again with a `MetadataCollector`, and the lowerer records each body's
//! tables on the side as it finishes it (decision 5).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use ns_syntax::Span;

use crate::Symbol;
use crate::bytecode::{CallSite, CompiledCode};
use crate::compiler::lower::VisibleVariables;
use crate::compiler::reference::ByReferenceVariables;

pub(crate) mod again;
pub(crate) mod breakable;
mod cache;
mod check;

pub(crate) use cache::{Cache, synthesized_standing};

/// The tables of one compiled body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BodyMetadata {
    /// The body's source in the text it was compiled again from: what
    /// places the running body in its module's current text, where its own
    /// `CompiledCode::source` counts in the text its version was read in.
    /// Empty for a factory, as a factory body's own is.
    pub(crate) source: Span,
    /// Every statement start in emission order: the body's own statements,
    /// its local, slot and simultaneous initializers and prologue entries
    /// (wherever `statement_program_counter` gets a range), and every
    /// statement of an inlined block.
    pub(crate) statements: Box<[StatementEntry]>,
    /// Every send, `SendMirror` included, by ascending index.
    pub(crate) sends: Box<[SendEntry]>,
    /// Every send that takes a block literal as its receiver or an
    /// argument, inlined or not, in emission order: what a step out of
    /// such a block leaves (`docs/design/debugger.md`, decision 17).
    pub(crate) block_sends: Box<[BlockSendEntry]>,
    /// The variables the body declares: the
    /// temporaries of the inlined blocks the body lowers, each block's
    /// in scope over its own instructions only, the innermost block's
    /// first; then the body's own variables (parameters, then temporaries,
    /// in resolver order).
    /// What a frame shows is `variables_at` its program counter.
    pub(crate) variables: Box<[VariableEntry]>,
    /// The variables of the scopes around the body.
    pub(crate) enclosing: EnclosingVariables,
    /// Where a factory's frame stands: its class header's factory message
    /// pattern, or the class's name for a header that writes none, in the
    /// module's current text (decision 12). A factory's body has no source
    /// and no statement start, so this is its one position. `None` for
    /// every body the lowerers compile.
    pub(crate) factory_pattern: Option<Span>,
    /// Where an initializer's frame stands at its header stop, its entry
    /// before its first statement that a step into a superclass clause or
    /// a `<:` clause's message makes: its declaration's header, as the
    /// factory's `factory_pattern` gives it (decision 12). Set when the
    /// level is compiled again, for an initializer body itself, not its
    /// blocks; `None` for every other body.
    pub(crate) header_pattern: Option<Span>,
}

/// A place a line breakpoint or a step stops at: the instructions one
/// statement compiled to, and the statement's source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StatementEntry {
    pub(crate) instructions: Range<u32>,
    pub(crate) span: Span,
}

/// One send instruction and the source it was lowered from: what smart
/// step into offers, and what a frame standing at the send highlights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SendEntry {
    /// The send instruction's index in its body.
    pub(crate) index: u32,
    /// `None` for a `SendMirror`, which has no call site.
    pub(crate) call_site: Option<CallSite>,
    /// `None` where nothing in the source spells the receiver: an
    /// implicit-receiver send and a setter assignment.
    pub(crate) receiver: Option<Span>,
    /// The selector's tokens (`ast::MessageSend::selector_spans`); the
    /// identifier's span for a unary send kept as an identifier and for a
    /// setter assignment.
    pub(crate) selector: Box<[Span]>,
    /// The call, from its receiver -- or its selector, where the receiver
    /// is implicit or a cascade's later message's, which the source spells
    /// apart -- to its last argument; a setter assignment's whole
    /// assignment: what names the value it answered
    /// (`docs/design/debugger.md`, "The return value of the last call").
    pub(crate) call: Span,
    /// Whether a receiver spelled apart from the call -- a cascade's --
    /// is named in parentheses before it: a binary or keyword send
    /// written without them.
    pub(crate) parenthesize_receiver: bool,
    /// Whether the send is a setter assignment's, whose answer -- the
    /// receiver -- is no value a step reports: the assigned value's call
    /// stays the last.
    pub(crate) setter: bool,
}

/// A send that takes block literals, the compiler's inlined forms among
/// them -- `ifTrue:`, `and:`, `whileTrue:`, a mirror send's failure
/// block -- and where a frame of the body stands while each of its
/// blocks runs: what a step out taken in one of them leaves (decision
/// 17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlockSendEntry {
    pub(crate) blocks: Box<[TakenBlock]>,
    /// Whether the send is one of the forms the optimized lowering
    /// inlines -- the reference lowering's `SendInlinable` and its loop
    /// among them -- which a step out leaves for the next statement start
    /// after it, as a step over of the whole form would; a step out of a
    /// real send's block stops at `after`, the send's return point.
    pub(crate) inlined: bool,
    /// The index after the send's whole lowering: after an inlined form's
    /// last instruction, its join or its loop's exit, and after a real
    /// send, the instruction after it.
    pub(crate) after: u32,
}

/// One block literal a send takes, by its source -- the `source` of the
/// closure a `MakeClosure` makes of it -- and where it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TakenBlock {
    pub(crate) span: Span,
    pub(crate) place: BlockPlace,
}

/// Where a frame of the body stands while a block it took runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockPlace {
    /// Lowered inline: the block's statements are these instructions of
    /// the body itself.
    Inline(Range<u32>),
    /// Run as a closure by the send at `send` -- a real send, an inlined
    /// form's fallback send, a reference-lowered loop's `value` -- which
    /// the frame stands at while the block's frame runs above, the closure
    /// made by the `MakeClosure` at `closure`: an index, which names the
    /// running body's block as well as the body compiled again, whose
    /// spans an install may have moved.
    Called { send: u32, closure: u32 },
}

/// A variable a body declares, as a collecting lowerer lists it by
/// resolver index -- its parameters, then its temporaries -- for its own
/// variable table and those of the blocks it encloses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeclaredVariable {
    pub(crate) name: Symbol,
    /// See `VariableEntry::assignable`.
    pub(crate) assignable: bool,
}

/// The variables a body of `parameters` and `temporaries` declares, in
/// resolver order: no parameter is assignable, and a temporary is unless
/// it is declared immutable (§3.6).
pub(crate) fn declared_variables(
    parameters: Vec<Symbol>,
    temporaries: &[ns_syntax::ast::SlotDeclaration],
) -> Rc<[DeclaredVariable]> {
    parameters
        .into_iter()
        .map(|name| DeclaredVariable {
            name,
            assignable: false,
        })
        .chain(temporaries.iter().map(|temporary| DeclaredVariable {
            name: Symbol::intern(&temporary.name.name),
            assignable: temporary.mutability != ns_syntax::ast::SlotMutability::Immutable,
        }))
        .collect()
}

impl BodyMetadata {
    /// The variables a frame of the body shows while it stands at
    /// `program_counter`: every one in scope there, in the table's order,
    /// so that the first of a name is the innermost: the body's own, then
    /// those of the scopes around it.
    pub(crate) fn variables_at(&self, program_counter: u32) -> Vec<VariableEntry> {
        self.variables
            .iter()
            .filter(|entry| entry.in_scope_at(program_counter))
            .cloned()
            .chain(self.enclosing.list())
            .collect()
    }
}

/// The variables of the scopes around a body: each enclosing scope's,
/// outward, an enclosing frame's inlined blocks around the body before its
/// own.
#[derive(Clone)]
pub(crate) enum EnclosingVariables {
    /// Listed when the body was compiled.
    Listed(Box<[VariableEntry]>),
    /// Listed when asked for, off what the optimized lowering kept of the
    /// frames around the body.
    Visible(Rc<VisibleVariables>),
    /// Listed when asked for, off the names of the bodies around it, which
    /// every block in one shares, as the reference lowering reaches them.
    ByReference(ByReferenceVariables),
}

impl EnclosingVariables {
    pub(crate) fn list(&self) -> Vec<VariableEntry> {
        match self {
            EnclosingVariables::Listed(entries) => entries.to_vec(),
            EnclosingVariables::Visible(visible) => visible.list(),
            EnclosingVariables::ByReference(variables) => variables.list(),
        }
    }
}

impl Default for EnclosingVariables {
    fn default() -> EnclosingVariables {
        EnclosingVariables::Listed(Box::default())
    }
}

/// By the entries, however they are kept.
impl PartialEq for EnclosingVariables {
    fn eq(&self, other: &EnclosingVariables) -> bool {
        self.list() == other.list()
    }
}

impl Eq for EnclosingVariables {}

impl std::fmt::Debug for EnclosingVariables {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.list().fmt(formatter)
    }
}

/// A named variable: one the body or an enclosing scope declares, in
/// scope over the whole body from its start, `nil` until written (decision
/// 13), or the temporary of a block the body lowers inline, in scope over
/// that block's instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VariableEntry {
    pub(crate) name: Symbol,
    /// Whether an assignment may write it: a mutable local's, never a
    /// parameter's or an immutable local's (§3.6), wherever it lives --
    /// what an expression evaluated in the frame is held to
    /// (`resolver::FrameVariable`).
    pub(crate) assignable: bool,
    /// The lexical distance in frame scopes from the body to the scope
    /// that declares the variable: 0 for the body's own, inlined scopes
    /// and the bodies of fallback closures not counted. At a stop
    /// (`stack::shown_variables`), the distance in closures' captured
    /// frames, which counts the latter.
    pub(crate) depth: u16,
    pub(crate) place: VariablePlace,
    /// The indices of this body's `MakeClosure`s that hand the variable to
    /// their block by value, ascending, those of a fallback closure whose
    /// body hands it to a block it makes among them: once one of them has run
    /// (`bytecode::may_have_run`), an assignment would leave that copy
    /// stale (`docs/design/debugger.md`, "Assigning a captured variable").
    /// Empty for a variable no block copies, one in an indirection vector,
    /// a parameter and an immutable local, which nothing assigns, every
    /// variable under the reference lowering, which copies nothing, and
    /// every enclosing scope's variable (`depth` above 0), whose copies
    /// this body's index space cannot name. For such a variable the place
    /// decides: a `Register` is a copy this frame was handed, which an
    /// assignment would leave its siblings stale beside, so it is always
    /// refused; a `Vector` slot is shared by every copy and is assigned;
    /// and an `Outer { hops, register }` is the declaring frame's own
    /// register, decided by the declaring body's own depth-0 entry for
    /// that register -- its `copied_by` and `may_have_run` at the
    /// declaring frame's program counter in the declaring body's code --
    /// and refused whenever that list is non-empty if the declaring frame
    /// no longer runs.
    pub(crate) copied_by: Box<[u32]>,
    /// The instructions over which an inlined block's temporary is in
    /// scope: from the first after the block's start, which sets it afresh,
    /// to the block's end, the end included, which a frame waiting on a
    /// send that ends the block stands at. `None` for every other variable,
    /// in scope over the whole body.
    pub(crate) scope: Option<Range<u32>>,
    /// The inlined block that declares the variable, by its source; `None`
    /// for a frame's own variable. Names the block in every body that lowers
    /// it, so that a frame can ask the one that made it for its entry
    /// (`VariablePlace::Maker`).
    pub(crate) block: Option<Span>,
    /// Whether the body evaluates the inlined block at most once per
    /// activation -- it stands in none of its inlined loops, and is no
    /// loop's condition or body -- so that while a frame of it stands in the
    /// block, the evaluation that runs is the one everything made in the
    /// block was made in. False for every other variable, and for one the
    /// body does not declare.
    pub(crate) once: bool,
}

impl VariableEntry {
    /// Whether a frame standing at `program_counter` shows the variable.
    pub(crate) fn in_scope_at(&self, program_counter: u32) -> bool {
        self.scope
            .as_ref()
            .is_none_or(|range| range.start <= program_counter && program_counter <= range.end)
    }
}

/// Where a frame of the body reads a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariablePlace {
    /// In this frame: a parameter, a temporary or a value it was handed.
    Register(u16),
    /// In the frame `hops` steps outward, no frame that runs a fallback
    /// closure's body counted (`CompiledCode::stands_in`); at a stop, `hops`
    /// closures' captured frames out, which counts them
    /// (`stack::shown_variables`).
    Outer { hops: u16, register: u16 },
    /// In a slot of an indirection vector.
    Vector { vector: VectorHolder, slot: u16 },
    /// Wherever the frame that made this one's closure keeps it: a temporary
    /// of an inlined block around the body, which the body was not handed.
    /// Several bodies may make a block literal and lower the block around it
    /// inline -- the frame, and the fallback closure of each conditional's
    /// arm between -- and each has an evaluation of its own, so only a stop
    /// says which one it is, where `stack::shown_variables` puts the place
    /// it found, or `Nowhere`.
    Maker,
    /// Nowhere the frame may read it: a temporary of an inlined block which
    /// no frame the closure was made in was handed, and which the frame that
    /// lowers the block may hold for another evaluation than the one this
    /// closure was made in, or holds no more. Found at a stop only. It claims
    /// the name, shown
    /// as not available and refused to an evaluation, so that no variable
    /// further out of the same name stands in for it.
    Nowhere,
}

/// The register an indirection vector is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VectorHolder {
    Register(u16),
    Outer { hops: u16, register: u16 },
}

/// Where the lowering lowered one item of an inline block -- a
/// temporary's initializer, a simultaneous temporary's resolution, a
/// statement -- in one of its copies: measured by the lowerer around the
/// item's lowering (`Lowerer::lower_inline_items`), as it measures a
/// body's own statements for `statement_program_counter`, not by the
/// collector's statement starts it is the ground truth for. Kept only by
/// a collector of the metadata oracle (`check_debug_metadata`), never in
/// a body's tables or its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemRange {
    /// The inline block's span.
    pub(crate) block: Span,
    /// The item's span, its statement's in the debugger's metadata.
    pub(crate) span: Span,
    /// The instructions the item was lowered to in this copy, from its
    /// first to the one after its last.
    pub(crate) instructions: Range<u32>,
}

/// What one compilation collected, each body's tables keyed by the body
/// (`EncodedBody::identity`), so that a family's blocks, which the
/// compilation hands back only inside their creators' `MakeClosure`s, are
/// found by the code itself.
#[derive(Default)]
pub(crate) struct MetadataCollector {
    bodies: RefCell<HashMap<usize, BodyMetadata>>,
    /// Each body's inline items' ranges, keyed as `bodies`, where the
    /// collector keeps them (`keeping_item_ranges`): the oracle's alone.
    item_ranges: Option<RefCell<HashMap<usize, Box<[ItemRange]>>>>,
}

impl MetadataCollector {
    pub(crate) fn new() -> MetadataCollector {
        MetadataCollector::default()
    }

    /// A collector that keeps each body's inline items' ranges beside its
    /// tables, for the metadata oracle.
    pub(crate) fn keeping_item_ranges() -> MetadataCollector {
        MetadataCollector {
            item_ranges: Some(RefCell::default()),
            ..MetadataCollector::default()
        }
    }

    /// Whether the collector keeps the inline items' ranges: the
    /// lowerer measures them only for one that does.
    pub(crate) fn keeps_item_ranges(&self) -> bool {
        self.item_ranges.is_some()
    }

    /// Records `ranges` as the inline items' ranges of `code`, which was
    /// just compiled, where the collector keeps them.
    pub(crate) fn record_item_ranges(&self, code: &CompiledCode, ranges: Vec<ItemRange>) {
        if let Some(item_ranges) = &self.item_ranges {
            item_ranges
                .borrow_mut()
                .insert(code.body().identity(), ranges.into());
        }
    }

    /// The inline items' ranges of `code`, taken out of the collector;
    /// `None` where it keeps none or did not compile `code`.
    pub(crate) fn take_item_ranges(&self, code: &CompiledCode) -> Option<Box<[ItemRange]>> {
        self.item_ranges
            .as_ref()?
            .borrow_mut()
            .remove(&code.body().identity())
    }

    /// Records `metadata` as the tables of `code`, which was just
    /// compiled.
    pub(crate) fn record(&self, code: &CompiledCode, metadata: BodyMetadata) {
        self.bodies
            .borrow_mut()
            .insert(code.body().identity(), metadata);
    }

    /// How many bodies' tables are held.
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        self.bodies.borrow().len()
    }

    /// Drops the tables of `body` alone.
    pub(crate) fn forget(&self, body: &CompiledCode) {
        self.bodies.borrow_mut().remove(&body.body().identity());
        if let Some(item_ranges) = &self.item_ranges {
            item_ranges.borrow_mut().remove(&body.body().identity());
        }
    }

    /// Drops the tables of `block` and of every block it creates,
    /// transitively: the blocks of a body past a compiler limit, which
    /// were recorded as they were finished and are dropped with their
    /// creator. An entry left under a dropped body's identity would be
    /// answered for the next body allocated there that records none -- a
    /// body past a limit -- so the collector holds the tables of no body
    /// but those the compilation still holds. A worklist, not a recursion,
    /// as every walk of a family is.
    pub(crate) fn forget_family(&self, block: &Rc<CompiledCode>) {
        let mut visited = HashSet::new();
        let mut pending = vec![Rc::clone(block)];
        while let Some(body) = pending.pop() {
            if !visited.insert(address(&body)) {
                continue;
            }
            self.forget(&body);
            pending.extend(
                body.body()
                    .created_blocks()
                    .map(|created| Rc::clone(created.code)),
            );
        }
    }

    /// Moves the entry of `from` to `onto`: a body cloned after it was
    /// compiled (the kernel's unwind marker).
    pub(crate) fn rekey(&self, from: &CompiledCode, onto: &CompiledCode) {
        let mut bodies = self.bodies.borrow_mut();
        if let Some(metadata) = bodies.remove(&from.body().identity()) {
            bodies.insert(onto.body().identity(), metadata);
        }
        if let Some(item_ranges) = &self.item_ranges {
            let mut item_ranges = item_ranges.borrow_mut();
            if let Some(ranges) = item_ranges.remove(&from.body().identity()) {
                item_ranges.insert(onto.body().identity(), ranges);
            }
        }
    }

    /// The tables of `code`, taken out of the collector; `None` for a body
    /// this collection did not compile.
    pub(crate) fn take(&self, code: &CompiledCode) -> Option<BodyMetadata> {
        self.bodies.borrow_mut().remove(&code.body().identity())
    }

    /// The tables of `code`, left in the collector.
    #[cfg(test)]
    pub(crate) fn tables_of(&self, code: &CompiledCode) -> Option<BodyMetadata> {
        self.bodies.borrow().get(&code.body().identity()).cloned()
    }

    /// Whether the collector holds no body's tables.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.bodies.borrow().is_empty()
    }
}

/// A body's address, which names it while it lives: what the pairing,
/// the cache and the check key a running body by.
fn address(code: &Rc<CompiledCode>) -> usize {
    Rc::as_ptr(code).addr()
}

#[cfg(test)]
mod tests;
