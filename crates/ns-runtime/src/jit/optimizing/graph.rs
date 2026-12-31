//! The optimizing compiler's intermediate form (`docs/design/execution.md`,
//! "One tier, an SSA graph, the macro assembler"): a control-flow graph in
//! SSA form over one body's instructions, built by `build::build` in one
//! pass and checked by `verify::verify`.
//!
//! A value is one value from its definition to its last use, whatever runs
//! between: a frame node, which may run Newspeak code, ends what the
//! machine registers hold, and the allocation gives a value that crosses
//! one a slot of the frame, which the collector rewrites as it moves what
//! the slot names (`allocate`). Which value a register of the interpreter's
//! is bound to is only what a description names. The one exception is a
//! register a block names by reference (`Graph::shared`), which such code
//! may write: it lives in its own frame word, stored at every assignment
//! (`Node::StoreShared`) and read again past every frame node
//! (`Node::FrameRead`). Every node but a frame node is register
//! arithmetic that runs no Newspeak code: none emits a call but a store's
//! out of line, through the write barrier into its remembering leaf
//! (`Node::calls_leaf`).
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use crate::bytecode::leftovers::{self, SortedRanges};
use crate::bytecode::{CodeKind, HEADER_REGISTERS, InlinedLifetime, IntegerOperation};
use crate::heap::header_words::{HeaderUse, HeaderWords};
use crate::heap::record_size::CLOSURE_FIXED_FIELDS;
use crate::heap::{ApplicationIndex, CodeId, Heap, Immediate};
use crate::jit::arrivals::{Arrived, LoopArrivals};
use crate::jit::float_operations::FloatOperation;
use crate::jit::integer_operations::SmallIntegerOperation;
use crate::mixin::DispatchId;
use crate::types::BuiltinClass;

#[cfg(ns_jit)]
use super::evidence::BodyEvidence;
pub(crate) use super::plan::{EliminatedId, ScopeId};
use super::snapshot::{DeadSets, SnapshotInstruction};

/// A block of the graph: its index in `Graph::blocks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct BlockId(pub(crate) u32);

impl BlockId {
    /// The block of a value whose defining block a pass removed
    /// (`ValueDefinition::block`): no block of any graph, so that a lookup
    /// by it fails rather than reading another block.
    pub(crate) const REMOVED: BlockId = BlockId(u32::MAX);

    pub(crate) fn index(self) -> usize {
        usize::try_from(self.0).expect("internal: a block id fits a usize")
    }

    pub(crate) fn of_index(index: usize) -> BlockId {
        BlockId(u32::try_from(index).expect("internal: a body has fewer than 2^32 blocks"))
    }
}

/// A value of the graph, defined once, by a node or a phi: its index in
/// `Graph::values`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ValueId(pub(crate) u32);

impl ValueId {
    pub(crate) fn index(self) -> usize {
        usize::try_from(self.0).expect("internal: a value id fits a usize")
    }
}

/// Which blocks naming its registers by reference a scope's activation has
/// made on the way to a block of the graph, for a scope whose ways the graph
/// keeps apart (`docs/design/execution.md`, "The graph splits where a block
/// shares its variables"). It only rises while the activation runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) enum SharingState {
    /// None: no register is anyone's but the code's.
    #[default]
    Free,
    /// One the compile eliminated: the activation keeps what such a block
    /// names, and nobody but the code reads or writes it.
    Noted,
    /// One that was made: the registers blocks share lie in their own words.
    Open,
}

/// What the way to a block of the graph says of the frame there: the state of
/// each scope whose ways the graph keeps apart, of those the block stands in,
/// outermost first; and which registers it dropped an eliminated block in.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct SharingWay {
    pub(crate) states: Vec<(ScopeId, SharingState)>,
    /// The physical registers, ascending, whose variable a making on some way
    /// to the block found needed no more, and that nothing has written since:
    /// they hold the word of a dropped one, whatever the plan found in them
    /// (`SharingWay::block_in`, `Flat::find_dropped`).
    pub(crate) dropped: Vec<u16>,
}

impl SharingWay {
    /// The state of `scope` on the way; `None` for one whose ways are not kept
    /// apart.
    pub(crate) fn state_of(&self, scope: ScopeId) -> Option<SharingState> {
        (self.states.iter())
            .find(|(id, _)| *id == scope)
            .map(|(_, state)| *state)
    }

    /// The eliminated block the register `register` of `owner` holds on the way
    /// where a frame stands before `owner`'s instruction at `program_counter`.
    ///
    /// The one place that says so: the builder binds by it, the liveness keeps
    /// what the block copied by it, the descriptions name the block by it, so
    /// that an exit makes it, and the replay checks by it. The plan's own answer
    /// (`GraphScope::eliminated_before`) is by the program counter alone, which
    /// a way that dropped the variable passes too.
    pub(crate) fn block_in(
        &self,
        owner: &GraphScope,
        program_counter: u32,
        register: u16,
    ) -> Option<EliminatedId> {
        (self.blocks_in(owner, program_counter))
            .find(|(holder, _)| *holder == register)
            .map(|(_, block)| block)
    }

    /// Every register of `owner` that holds an eliminated block there, and the
    /// block (`block_in`).
    pub(crate) fn blocks_in<'owner>(
        &'owner self,
        owner: &'owner GraphScope,
        program_counter: u32,
    ) -> impl Iterator<Item = (u16, EliminatedId)> + 'owner {
        let planned = owner.eliminated_before.get(program_counter as usize);
        (planned.into_iter().flatten().copied()).filter(|(register, _)| {
            let physical = owner.offset.saturating_add(*register);
            self.dropped.binary_search(&physical).is_err()
        })
    }

    /// Whether `scope` retains its registers on the way, `run_decides` saying it
    /// for one whose ways are not kept apart.
    pub(crate) fn retention(
        &self,
        scope: ScopeId,
        run_decides: impl FnOnce() -> bool,
    ) -> Retention {
        match self.state_of(scope) {
            Some(SharingState::Free) => Retention::None,
            Some(state) => Retention::Made(state),
            None if run_decides() => Retention::ByRun,
            None => Retention::None,
        }
    }

    /// The registers of `shared` that lie in their own words on the way: all of
    /// them, but none where the body's own scope has made no block that names
    /// one.
    pub(crate) fn shared_of<'shared>(
        &self,
        shared: &'shared SortedRanges,
    ) -> &'shared SortedRanges {
        static NONE: SortedRanges = SortedRanges::none();
        match self.state_of(ScopeId::ROOT) {
            Some(SharingState::Free | SharingState::Noted) => &NONE,
            Some(SharingState::Open) | None => shared,
        }
    }
}

/// A way of a graph, by its number in `Graph::ways`: 0 the one that keeps no
/// scope apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub(crate) struct WayId(pub(crate) u32);

/// Whether the graph keeps the ways of a scope apart by its `SharingState`
/// (`split`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Split {
    /// It makes no block that names its registers by reference, and no frame
    /// that made one arrives: there is one way.
    #[default]
    Never,
    /// It does.
    Ways,
    /// It would lay out more steps than a compile may (`plan::Limits::split`):
    /// every register such a block names lies where the block finds it from
    /// the scope's entry on.
    OverLimit,
}

/// Whether the activation of a scope retains its registers for a block that
/// names them by reference, as the code knows it at a block of the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retention {
    /// It made none.
    None,
    /// The run decides it, and a word of the frame says it
    /// (`Node::NoteRetained`, `closures::make_closure`).
    ByRun,
    /// It made one, as the block's way says.
    Made(SharingState),
}

impl Retention {
    /// Whether code in which a scope retains its registers as `self` says goes
    /// on right in an activation that shares its own as `sharing` says: a
    /// description names what a block may still read where it retains them alone,
    /// and an activation without one would keep more than it has to.
    #[cfg(ns_jit)]
    pub(crate) fn takes(self, sharing: SharingState) -> bool {
        match self {
            Retention::None => sharing == SharingState::Free,
            Retention::ByRun => true,
            Retention::Made(most) => sharing != SharingState::Free && sharing <= most,
        }
    }

    /// Whether `self` is the way of exactly such an activation.
    #[cfg(ns_jit)]
    pub(crate) fn is_of(self, sharing: SharingState) -> bool {
        match self {
            Retention::Made(most) => sharing == most,
            Retention::None | Retention::ByRun => self.takes(sharing),
        }
    }
}

/// A body's graph: its blocks, block 0 the entry, where each value is
/// defined, and the scopes its blocks belong to -- the body's own, and
/// each body inlined into it -- `ScopeId::ROOT` the body's; empty for a
/// graph made by hand, which says nothing of the leftover analysis.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Graph {
    pub(crate) blocks: Vec<Block>,
    pub(crate) values: Vec<ValueDefinition>,
    pub(crate) scopes: Vec<GraphScope>,
    /// The ways its blocks belong to (`Block::way`), the one that keeps no
    /// scope apart first.
    pub(crate) ways: Vec<SharingWay>,
    /// The applications the arms always inlined that the graph lays out
    /// were decided for, each once: a field an accessor's node addresses
    /// is that application's layout's, which the copy then relies on
    /// (`jit::CopyDependencies`).
    pub(crate) arm_applications: Vec<ApplicationIndex>,
    /// The sends laid out as their arms -- a type-case, or an unguarded
    /// arm, an inlined scope or a callee always inlined -- rather than
    /// sent: what `--jit-statistics` counts as inlined sites.
    pub(crate) inlined_sites: u32,
    /// The guard of a `Float`'s sends in the heap the tree was taken from,
    /// if any arm of the tree's sites was decided for it: the arm a
    /// type-case on a `Float64` value goes to (`represent`'s folding).
    /// `None` for a graph made by hand, whose type-cases fold to their
    /// fall-through.
    pub(crate) float_guard: Option<DispatchId>,
    /// Whether `represent::choose_representations` ran on the graph: until
    /// it does, every value is tagged, a float operation's result too.
    pub(crate) representations_chosen: bool,
    /// Whether the representations were chosen and none is a `Float64`:
    /// set once by `represent::choose_representations`, after which no
    /// pass changes a representation, so that the liveness and the
    /// allocation, which ask at every join and copy, never walk the
    /// values to find what the choice already found
    /// (`Graph::holds_float64`).
    pub(crate) float_free: bool,
    /// Whether the code may make a block of the body's own scope, so that the
    /// frame may have an object: the code tests the frame's reified word at
    /// the body's returns, and takes in a frame that has its object already
    /// (`docs/design/execution.md`, "Optimized code makes its own frame's
    /// object"). Never false where a frame node makes one
    /// (`makes_own_block`); true too where the graph was built with one that
    /// a type-case on a `Float64`, folded to its trap since, cut off
    /// (`represent`'s folding), and where a frame with its object is to
    /// arrive at a loop (`GraphScope::arrivals`).
    pub(crate) reifying: bool,
    /// Whether one of those blocks may name registers by reference, so that
    /// the code marks its frame as one that retains them; as `reifying`,
    /// never false where one does, and true where a frame so marked is to
    /// arrive in a body whose ways are not kept apart.
    pub(crate) retaining: bool,
    /// The registers of the body's own scope that such blocks may read and
    /// write whenever the frame is not running this code: every register a
    /// block of the body names, in this code or out of it, since a frame may
    /// come in with a block it made elsewhere. Each keeps its own word of
    /// the frame, which every assignment stores into and every read past a
    /// frame node or a merge reads. Empty where the code may make no such
    /// block and notes none it eliminated.
    pub(crate) shared: SortedRanges,
    /// Whether a frame that retains its registers for a block made outside
    /// this code may go on in code of the same plan that shares them
    /// (`build::takes_kept_blocks`).
    pub(crate) takes_kept_blocks: bool,
    /// Each step's start as the builder recorded it -- the block, the index
    /// of the step's first node and the program counter of its standing point
    /// -- in order, which the representations pass hands to the blocks
    /// (`Graph::place_step_starts`, `Block::step_starts`) only for a graph
    /// holding a `Float64`, the one whose passes read them: a graph without
    /// one makes no list of its own for each block.
    pub(crate) built_step_starts: Vec<(usize, usize, u32)>,
    /// Whether the graph may hold a `Float64`: false only for a graph the
    /// builder made without a node that may define one -- a constant whose
    /// word is a `SmallFloat64`, a float operation answering a `Float` --
    /// whose representations the pass then chooses without a walk of its
    /// nodes or values (`represent::choose_representations`).
    pub(crate) float_candidates: bool,
    /// The tagged words the code goes on with rather than make another
    /// (`represent::cache_words`), each with a `Float64` it is the word of
    /// (`r[vm.machine.float-shadow]`).
    pub(crate) float_words: BTreeMap<ValueId, FloatWord>,
    /// Each conversion a word stands for, for the verifier alone, so listed
    /// only in a build with debug assertions.
    pub(crate) float_claims: Vec<FloatClaim>,
    /// Where the words of the copy's frame the allocation gives to values
    /// begin: past the arguments, the return address and the receiver
    /// (`lay_out`). 0 for a graph made by hand, whose frame nobody describes.
    pub(crate) raw_start: u32,
    /// One past the last word of the interpreter's frames an exit writes in the
    /// copy's place, those of every scope that can stand at once.
    pub(crate) rebuilt: u32,
    /// The words from `raw_start` on that no value is given.
    pub(crate) fixed: FixedWords,
    /// Where the current class of the body's own scope is (`lay_out`).
    pub(crate) own_class: OwnClass,
}

/// Where the current class of a frame's own body is found while optimized code
/// runs in it.
///
/// Its tag is one byte: a wider one would be where an `Option` of what the
/// installed code says keeps its `None`, and each copy of that would be split
/// around it (`docs/design/execution.md`, "Keeping the hot path in registers").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum OwnClass {
    /// In the frame's header, where the call wrote it.
    #[default]
    Held,
    /// The frame is a factory's, which runs on its class: it is the receiver.
    Receiver,
    /// So many superclasses above the receiver's class: a copy made for a
    /// receiver's application and the one its body is entered at.
    Above(u16),
    /// The frame is a block's: the class of the frame its closure captured.
    OfClosure,
}

/// The words of a copy's frame past its receiver that the code, a leaf or a
/// block's code finds by a number of its own: a value is given none of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FixedWords {
    /// Ascending.
    words: Vec<u16>,
    /// By the scope.
    scopes: Vec<ScopeWords>,
}

impl FixedWords {
    pub(crate) fn contains(&self, word: u16) -> bool {
        self.words.binary_search(&word).is_ok()
    }

    /// Ascending.
    pub(crate) fn words(&self) -> &[u16] {
        &self.words
    }
}

/// The words of its header a scope's code reads and writes beside the receiver
/// and the class: where the interpreter's frame has them for the body's own,
/// and among the frame's first free words for an inlined scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ScopeWords {
    /// Its flags, where the code notes in them that it made a block that names
    /// the scope's registers.
    pub(crate) flags: Option<u16>,
    /// Its guard and its entered level, where it addresses its own slots.
    pub(crate) own_slots: Option<(u16, u16)>,
}

/// What a cached tagged word stands for (`Graph::float_words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FloatWord {
    pub(crate) float: ValueId,
    /// Whether it is the word on every way, and `nil` on none.
    pub(crate) certain: bool,
}

/// That the code of `block` takes `word` for the tagged word of the `Float64`
/// `float`, whose conversion there `represent::cache_words` dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FloatClaim {
    pub(crate) block: BlockId,
    pub(crate) word: ValueId,
    pub(crate) float: ValueId,
}

/// One scope of a graph, and how its registers are numbered in the physical
/// frame (`docs/design/execution.md`, "Inlining"): its register `r` is the
/// physical frame's register `offset + r`, the number the interpreter's
/// activation of it would give the word, its header's among them. The
/// numbers name values in the descriptions; the running code keeps no word
/// for them, and only an exit writes the words they stand for. An inlined
/// scope's receiver and current class are bindings of their two header
/// words (`HeaderBinding`), which the interrupt points inside it describe
/// like any register's; its other header words the exit computes, and no
/// node reads or writes them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GraphScope {
    pub(crate) code_id: CodeId,
    /// What kind of body it is (`BodyFacts::kind`): a block's activation
    /// holds its closure in its header.
    pub(crate) kind: CodeKind,
    /// The scope that sends it and the program counter of the send;
    /// `None` for the root.
    pub(crate) parent: Option<(ScopeId, u32)>,
    pub(crate) offset: u16,
    pub(crate) argument_count: u16,
    /// How many values its closure copied (`BodyFacts::copied_count`), which
    /// lie past its header.
    pub(crate) copied_count: u16,
    /// How many registers the body names (`Snapshot::register_count`).
    pub(crate) register_count: u16,
    /// Whether its code addresses its own slots, so that its header's guard
    /// word is written and read (`BodyFacts::addresses_own_slots`).
    pub(crate) addresses_own_slots: bool,
    /// The registers its frame needs no more at each of the body's
    /// instructions, in its own numbering (`Snapshot::dead`).
    pub(crate) dead: Arc<DeadSets>,
    /// Those the collector's pre-pass may drop in it (`Snapshot::nilled`).
    pub(crate) nilled: Option<Arc<DeadSets>>,
    /// The stretches of the body's inlined blocks' registers
    /// (`Snapshot::inlined_lifetimes`).
    pub(crate) inlined_lifetimes: Box<[InlinedLifetime]>,
    /// The program counters of the scope's loop heads whose entry check
    /// trapped in an earlier copy (`Snapshot::entries_trapped`), whose
    /// phis stay tagged.
    pub(crate) entries_trapped: Vec<u32>,
    /// What refused frames brought at the scope's loop heads
    /// (`Snapshot::arrivals`), by ascending head.
    pub(crate) arrivals: Vec<LoopArrivals>,
    /// For a block's scope, the eliminated block whose `value` it runs:
    /// its activation's closure is that block, made by the exit.
    pub(crate) block: Option<EliminatedId>,
    /// The registers the plan found an eliminated block in before each of the
    /// body's instructions, in its own numbering, and the block
    /// (`plan::ScopePlan::eliminated_before`). It knows no way, so that what a
    /// register holds is asked of `SharingWay::block_in`.
    pub(crate) eliminated_before: Vec<Vec<(u16, EliminatedId)>>,
    /// The eliminated blocks the scope itself makes, whose home it is.
    pub(crate) makes: Vec<MadeBlock>,
    pub(crate) split: Split,
    /// What the body's own code says of its frames, by which the replay
    /// checks a compile's descriptions (`Snapshot::evidence`).
    #[cfg(ns_jit)]
    pub(crate) evidence: Option<Arc<BodyEvidence>>,
    /// How an inlined scope's current class is found, `None` for the root,
    /// whose is `Graph::own_class`: computed before each of its frame
    /// nodes, whose templates read it, and by the exit's walk, which writes
    /// it, for an exit in a scope that has not, so that no inlined entry
    /// pays for it where nothing reads it.
    pub(crate) class: Option<ClassRecipe>,
}

/// An eliminated block, as its home scope knows it: an exit that finds it
/// live makes a closure of the values the home's registers hold
/// (`jit::materialize`), and a scope that runs it reads them there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MadeBlock {
    pub(crate) block: EliminatedId,
    /// The block's body.
    pub(crate) code_id: CodeId,
    /// The home's registers whose values it copies.
    pub(crate) copied: Box<[u16]>,
    /// Whether it names registers of frames by reference, so that its
    /// home's `retains_registers` flag is set once it is made.
    pub(crate) retains: bool,
}

/// How an inlined scope's current class is found: `steps` superclass
/// steps up from the class `start` names of `from` -- the scope's
/// receiver, or the current class of the scope `from` names, its sender
/// for a private lexical or a `super` send and its home for a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClassRecipe {
    pub(crate) from: Option<ScopeId>,
    pub(crate) start: ClassStart,
    pub(crate) steps: u16,
}

/// Why a physical register number fits a `u16`: the plan inlines a scope
/// only where its every register does (`plan::Planner::take`).
pub(crate) const FRAME_BOUND: &str =
    "internal: an inlined scope's registers lie below u16::MAX, which the plan keeps";

/// A header word of an inlined scope that is a binding of the allocation
/// like a register's: every description inside the scope names its value,
/// which the exit writes there, as it does the header's other words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeaderBinding {
    Receiver,
    CurrentClass,
}

impl GraphScope {
    /// The one scope of a body that names `register_count` registers, takes
    /// no argument and never lets one die, for a test's graph.
    #[cfg(test)]
    pub(crate) fn alone(register_count: u16) -> GraphScope {
        GraphScope {
            code_id: CodeId::from_raw(0),
            kind: CodeKind::Method,
            parent: None,
            offset: 0,
            argument_count: 0,
            copied_count: 0,
            register_count,
            addresses_own_slots: false,
            dead: Arc::new(DeadSets::default()),
            nilled: None,
            inlined_lifetimes: Box::default(),
            entries_trapped: Vec::new(),
            arrivals: Vec::new(),
            block: None,
            eliminated_before: Vec::new(),
            makes: Vec::new(),
            split: Split::Never,
            #[cfg(ns_jit)]
            evidence: None,
            class: None,
        }
    }

    /// The physical register of the header word `binding` names.
    pub(crate) fn header_register(&self, binding: HeaderBinding) -> u16 {
        let register = match binding {
            HeaderBinding::Receiver => Heap::receiver_register(self.argument_count),
            HeaderBinding::CurrentClass => Heap::current_class_register(self.argument_count),
        };
        self.offset.checked_add(register).expect(FRAME_BOUND)
    }

    /// The field of the closure a frame of the body runs that holds the value
    /// `register` is entered with, for one its closure copied.
    pub(crate) fn copied_field(&self, register: usize) -> Option<u32> {
        let first = usize::from(self.argument_count) + usize::from(HEADER_REGISTERS);
        let position = register.checked_sub(first)?;
        (position < usize::from(self.copied_count)).then(|| {
            u32::try_from(CLOSURE_FIXED_FIELDS + position)
                .expect("internal: a body's registers are numbered in 16 bits")
        })
    }

    /// Whether a frame of the body holds a value in `register`, not its
    /// header's, from its push on: an argument, or a value its closure
    /// copied.
    pub(crate) fn is_entered_with(&self, register: u16) -> bool {
        let copied = self.argument_count.saturating_add(HEADER_REGISTERS);
        register < self.argument_count
            || (copied..copied.saturating_add(self.copied_count)).contains(&register)
    }

    /// The physical registers of the header words the exit writes, those
    /// before the receiver, a binding, and those past it: none for the
    /// root, whose header is its frame's own. The current class among them
    /// is a binding too, but only from where a frame node computes it
    /// (`GraphScope::class`): before that the exit's walk computes and
    /// writes it, and nothing reads it.
    pub(crate) fn exit_words(&self) -> [Range<u16>; 2] {
        if self.parent.is_none() {
            return [0..0, 0..0];
        }
        let header = self
            .offset
            .checked_add(self.argument_count)
            .expect(FRAME_BOUND);
        let receiver = self.header_register(HeaderBinding::Receiver);
        let end = header.checked_add(HEADER_REGISTERS).expect(FRAME_BOUND);
        [header..receiver, receiver + 1..end]
    }

    /// Whether the scope makes an eliminated block that names registers by
    /// reference.
    pub(crate) fn eliminates_a_retaining_block(&self) -> bool {
        self.makes.iter().any(|made| made.retains)
    }

    /// Whether only the run of the code decides whether the scope makes such a
    /// block, so that it notes in its flags word whether it made one
    /// (`Node::NoteRetained`): not where its ways are kept apart, which say it.
    pub(crate) fn notes_retained(&self) -> bool {
        self.split != Split::Ways && self.eliminates_a_retaining_block()
    }

    /// One past the highest physical register the scope's body names.
    pub(crate) fn top(&self) -> u16 {
        self.offset.saturating_add(self.register_count)
    }
}

/// Where a value is defined: a phi or a node of a block, by its index in
/// the block's `phis` or `nodes`; what kind of value it is known to be
/// wherever it is read; and how it is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ValueDefinition {
    /// The defining block; `BlockId::REMOVED` for a value whose block a
    /// pass removed, which nothing reads and `verify` refuses a use of.
    pub(crate) block: BlockId,
    pub(crate) place: Place,
    pub(crate) kind: ValueKind,
    pub(crate) representation: Representation,
}

/// How a value is held (`docs/design/execution.md`, "Numbers", decisions
/// 1 to 3): a tagged word, as the interpreter's frame holds every value,
/// or the raw bits of a double, which only a float operation, a `Float`
/// constant, the checked conversion at a loop's entry and a phi of such
/// values define. A `SmallInteger` stays tagged: on the 61-bit encoding
/// its tagged operation's overflow flag is the exact range test. A
/// `Float64` value's class is `Float`; its kind is `ValueKind::Unknown`,
/// since no kind names a `Float`. Every value is `Tagged` until
/// `represent::choose_representations` decides otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Representation {
    Tagged,
    Float64,
}

/// What a value is known to be, so that what it is is not tested again
/// (`docs/design/execution.md`, "Speculation", "Guards and traps"): a value
/// is of a kind only where its definition guarantees it -- an integer
/// fast path's result, which exists only on the way its tests passed, a
/// constant's word, or a phi whose every input is of the kind -- and the
/// graph's values are never written, so the kind holds at every read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValueKind {
    Unknown,
    SmallInteger,
    Boolean,
}

impl ValueKind {
    /// The kind of an `IntegerBinary` fast path's result: a
    /// `SmallInteger` for arithmetic and a row's operation, which decline
    /// what leaves 61 bits, and a Boolean for a comparison.
    pub(crate) fn of_operation(operation: SmallIntegerOperation) -> ValueKind {
        let operation = match operation {
            SmallIntegerOperation::Instruction(operation) => operation,
            SmallIntegerOperation::Row(_) => return ValueKind::SmallInteger,
        };
        match operation {
            IntegerOperation::Add
            | IntegerOperation::Subtract
            | IntegerOperation::Multiply
            | IntegerOperation::FloorDivide => ValueKind::SmallInteger,
            IntegerOperation::Less
            | IntegerOperation::Greater
            | IntegerOperation::LessOrEqual
            | IntegerOperation::GreaterOrEqual
            | IntegerOperation::Equal => ValueKind::Boolean,
        }
    }

    /// The kind of a `FloatOperation`'s result: a Boolean for a
    /// comparison and a class test, a `SmallInteger` for `asInteger`,
    /// which declines past the range, and otherwise a `Float`, which no
    /// kind names.
    pub(crate) fn of_float_operation(operation: FloatOperation) -> ValueKind {
        match operation {
            FloatOperation::Compare { .. }
            | FloatOperation::IsNaN
            | FloatOperation::IsFinite
            | FloatOperation::IsInfinite => ValueKind::Boolean,
            FloatOperation::AsInteger => ValueKind::SmallInteger,
            FloatOperation::Arithmetic { .. }
            | FloatOperation::SquareRoot
            | FloatOperation::Negated
            | FloatOperation::Absolute
            | FloatOperation::Floor
            | FloatOperation::Ceiling
            | FloatOperation::Truncated
            | FloatOperation::Rounded
            | FloatOperation::IntegerAsFloat => ValueKind::Unknown,
        }
    }

    /// The kind of an immediate word.
    pub(crate) fn of_word(word: u64) -> ValueKind {
        if Immediate::is_small_integer_word(word) {
            ValueKind::SmallInteger
        } else if word == Immediate::boolean(true).bits()
            || word == Immediate::boolean(false).bits()
        {
            ValueKind::Boolean
        } else {
            ValueKind::Unknown
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Phi(usize),
    Node(usize),
}

/// What defines a value, as `Graph::definition` answers it.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Definition<'graph> {
    Phi(&'graph Phi),
    Node(&'graph Node),
}

/// Where each step of a block begins, by its first node's position and
/// its instruction's program counter (`Block::step_starts`): one thin
/// pointer, allocated only for a block given a start, so that a block of
/// a graph without a `Float64`, which is given none, pays a word for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StepStarts(Option<Box<StepList>>);

/// `StepStarts`' list, boxed so that the block holds one pointer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct StepList(Vec<(usize, u32)>);

impl StepStarts {
    pub(crate) fn push(&mut self, start: (usize, u32)) {
        self.0.get_or_insert_default().0.push(start);
    }
}

impl From<Vec<(usize, u32)>> for StepStarts {
    fn from(starts: Vec<(usize, u32)>) -> Self {
        StepStarts((!starts.is_empty()).then(|| Box::new(StepList(starts))))
    }
}

impl std::ops::Deref for StepStarts {
    type Target = [(usize, u32)];

    fn deref(&self) -> &[(usize, u32)] {
        self.0.as_deref().map_or(&[], |list| list.0.as_slice())
    }
}

impl std::ops::DerefMut for StepStarts {
    fn deref_mut(&mut self) -> &mut [(usize, u32)] {
        self.0
            .as_deref_mut()
            .map_or(&mut [], |list| list.0.as_mut_slice())
    }
}

impl<'a> IntoIterator for &'a mut StepStarts {
    type Item = &'a mut (usize, u32);
    type IntoIter = std::slice::IterMut<'a, (usize, u32)>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// A straight run of nodes, entered only at its top.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Block {
    /// The scope the block's instructions belong to: a block holds one
    /// scope's alone.
    pub(crate) scope: ScopeId,
    /// The index of the block's first instruction in its scope's body.
    /// The entry block a body whose first instruction is a loop's head is
    /// given holds no instruction and names 0 as well.
    pub(crate) program_counter: u32,
    /// The scope and the instruction whose leftover analysis holds at the
    /// block's top, which is also where a frame goes on that leaves at a
    /// back edge to it: the block's own first instruction, but for the
    /// block an inlined scope's entry begins -- the scope's frame is not
    /// laid there yet -- whose point is its sender's send.
    pub(crate) stands_at: (ScopeId, u32),
    /// The way it belongs to, which holds from its top to its end but for
    /// the block a last step makes, which only the blocks after it know of.
    pub(crate) way: WayId,
    pub(crate) phis: Vec<Phi>,
    pub(crate) nodes: Vec<Node>,
    pub(crate) end: End,
    /// Every block with an edge to this one, once each, in the order the
    /// phis' inputs follow.
    pub(crate) predecessors: Vec<BlockId>,
    /// Whether an edge from this block or one after it leads here: the
    /// head of a loop, whose phis were made before their back edges were
    /// seen.
    pub(crate) loop_head: bool,
    /// Each step of the block's own scope the builder lowered into it: the
    /// index of the step's first node, and the instruction before which
    /// the step's leftover analysis holds (`Block::stands_at`'s rule) --
    /// the instruction an exit taken anywhere inside the step runs again,
    /// since nothing of the step is done before its last node. In order;
    /// empty for a block made by hand or by a pass, whose exits run its
    /// first instruction again.
    pub(crate) step_starts: StepStarts,
    /// Whether the end is the last step's own -- a jump, a branch, a
    /// return, a trap, a type-case -- rather than the fall into the next
    /// block past a step that is done.
    pub(crate) end_is_step: bool,
}

/// The value a register holds where control from several blocks meets:
/// one input per predecessor, in the order of `Block::predecessors`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Phi {
    /// The register the value is bound to at the block's top; none for a
    /// `Float64`'s cached word (`Graph::float_words`), which no register
    /// of the interpreter's holds.
    pub(crate) register: Option<u16>,
    pub(crate) value: ValueId,
    pub(crate) inputs: Vec<ValueId>,
    /// What frames bring in the register at the loop's head that no
    /// predecessor does, if they do: what those an earlier copy refused
    /// brought, or, in a register only a block may still read, what a dropped
    /// variable left. One more input, whose value no block defines, since such
    /// a frame comes in by the head's entry alone (`metadata::head_restores`).
    /// The phi is of no kind and held in no form that value is not of.
    pub(crate) arrives: Option<Arrived>,
}

/// One node of a block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    /// The register's value as its own frame word holds it: at the entry,
    /// where the caller or the interpreter left it there, and for a register
    /// blocks share (`Graph::shared`) wherever its word may have been
    /// written since.
    FrameRead { register: u16, value: ValueId },
    /// An immediate literal's word (`jit::immediate_literal`). `self` is
    /// not a constant: the receiver is a word of the frame, which a
    /// collection may move.
    Constant { value: ValueId, word: u64 },
    /// The receiver, read from the frame's header.
    Receiver { value: ValueId },
    /// Binds the register to the value: what a description after it names
    /// for the register. Emits nothing.
    Copy {
        destination_register: u16,
        source: ValueId,
    },
    /// The word of `register`, one blocks share (`Graph::shared`), `:=`
    /// `source`, which the register is bound to: laid right after every
    /// assignment of it, so that its word is current wherever a block may
    /// read it, at every merge and at every description. Emits no call.
    StoreShared { register: u16, source: ValueId },
    /// The `SmallInteger` fast path of `IntegerBinary`, the instruction
    /// at `program_counter`, its result bound to `destination_register`;
    /// `fallback` is the block holding the instruction's fallback send,
    /// where control goes with the register still unwritten when the fast
    /// path does not apply -- or `None`, where the feedback says the
    /// fallback never ran: the fast path's failure is then a trap, which
    /// writes the frame back and exits to run the instruction again
    /// (`docs/design/execution.md`, "Speculation", "Guards and traps"), so
    /// that past the node the result is certain and no merge with the
    /// fallback's way costs a phi. An arm always inlined whose callee is a
    /// `SmallInteger` row machine code computes
    /// (`integer_operations::IntegerRowOperation`) is the node too, its
    /// `operation` the row's, `right` its argument -- none for `abs` --
    /// and its failure always a trap. `mixed` is, for an arm of a
    /// `SmallInteger` receiver always inlined, its row's mixed operation
    /// on the same operands -- a `Float` argument's -- which the fast
    /// path's failure runs out of line before the fallback or the trap,
    /// which its own decline takes (`floats::emit`): two `SmallInteger`s
    /// run the fast path alone, and a `Float` argument stays in machine
    /// code.
    IntegerBinary {
        operation: SmallIntegerOperation,
        program_counter: u32,
        destination_register: u16,
        value: ValueId,
        left: ValueId,
        right: Option<ValueId>,
        fallback: Option<BlockId>,
        mixed: Option<FloatOperation>,
    },
    /// An arm always inlined whose callee is a row machine code computes
    /// (`float_operations::FloatOperation`), at the send at `program_counter`: a
    /// `Float` receiver's operation, or a `SmallInteger` receiver's mixed
    /// one, of `receiver` and, for a binary operation, `argument`, tagged
    /// in and out, a result outside the `SmallFloat64` range boxed in
    /// eden. It runs no Newspeak code and calls nothing. Its decline -- an
    /// operand the operation does not take, every case the row's leaf
    /// decides -- is a trap that runs the send again: it is only ever an
    /// always-inlined arm's, as `NewArray` is. A box that finds eden
    /// without room under its limit is no failed speculation: it takes
    /// the exit for a full eden, which runs the send again as the trap
    /// does but counts nothing against the copy (`ExitKind::EdenFull`).
    FloatOperation {
        operation: FloatOperation,
        program_counter: u32,
        destination_register: u16,
        value: ValueId,
        receiver: ValueId,
        argument: Option<ValueId>,
    },
    /// `Array new:` inlined, at the send at `program_counter`: a new Array
    /// of as many `nil`s as `size` says, bumped in eden as the row's stub
    /// allocates it (`MacroAssembler::allocate_nil_array`), when `class`
    /// is the kernel's `Array` and `size` a `SmallInteger` from 0 to
    /// `MAX_INLINE_ARRAY_ELEMENTS`. It runs no Newspeak code and calls
    /// nothing. Its decline -- any other class object or size, every case
    /// the row's leaf decides -- is a trap that runs the send again: it is
    /// only ever an always-inlined arm's, whose checks the builder lays
    /// before the arm's bindings with no block of the send to go to,
    /// unlike the `IntegerBinary` instruction's fast path, whose fallback
    /// send is a block of its own. An eden with no room under its limit is
    /// no failed speculation: it takes the exit for a full eden, which
    /// runs the send again as the trap does but counts nothing against
    /// the copy (`ExitKind::EdenFull`).
    NewArray {
        program_counter: u32,
        destination_register: u16,
        value: ValueId,
        class: ValueId,
        size: ValueId,
    },
    /// A customized copy's read of the receiver's field at
    /// `absolute_index` (`LoadOwnSlot`, `ReturnSlotIfFilled`): the
    /// `own_index` offset by the entered application's own slot base,
    /// which the copy's key fixes. It checks no guard: the receiver was
    /// verified at the copy's entry, and whatever could replace it -- a
    /// forward, an install -- runs after an exit, past which the frame goes
    /// on in baseline code (`docs/design/execution.md`, "Speculation", "Own
    /// slots at fixed offsets").
    /// Nor does it check the field exists: every object of a program class
    /// is an ordinary instance of exactly its application's slot count,
    /// which the allocation makes and the image decoder holds a loaded one
    /// to (`image::decode`'s `check_program_instances`, and its checks of
    /// a shipped class's records as they are read).
    OwnSlotLoad {
        value: ValueId,
        receiver: ValueId,
        absolute_index: u32,
    },
    /// Every other instruction, of the scope `scope`, emitted by the
    /// baseline's template with its registers numbered in the scope.
    /// `instruction` is as the scope's body holds it, numbered
    /// from the scope's register 0, and `program_counter` its index there;
    /// `reads` and `written` name physical registers. `reads` pairs each
    /// register the template reads with the value it is handed there --
    /// those `registers_read` names, and the header words of an inlined
    /// scope the instruction reads, its receiver and current class --, which
    /// the emission hands it as operands wherever the value lies. `written`
    /// is the register `register_written` names, with the value the node
    /// defines, whose place the template writes its result into.
    ///
    /// The instruction may run code that moves every object: a value read
    /// after it, or named by its description, lies in a slot of the frame
    /// while it runs (`allocate`).
    Frame {
        scope: ScopeId,
        program_counter: u32,
        instruction: SnapshotInstruction,
        reads: Box<[(u16, ValueId)]>,
        written: Option<(u16, ValueId)>,
    },
    /// The current class of an inlined scope, as a compiled call computes
    /// its callee's (`sends::send_public`): `steps` superclass steps up
    /// from the class `start` names of `from`. Emits no call.
    CurrentClass {
        value: ValueId,
        from: ValueId,
        start: ClassStart,
        steps: u16,
    },
    /// The two words of the block's inlined scope its own-slot instructions
    /// read, written at the scope's entry as a push writes them: the
    /// recorded guard `none`, so that the first access checks the receiver
    /// and records its guard, and the entered level `level`. No prologue
    /// wrote either, and a frame laid there before may have left any word in
    /// them. Emits no call.
    EnterOwnSlotLevel { level: EnteredLevel },
    /// The `retains_registers` flag of `scope`'s frame, set where the scope
    /// makes a block that names registers by reference and that the compile
    /// eliminated, and cleared at the entry of an inlined scope that makes
    /// one, whose flags word no push wrote. So whichever tier runs the
    /// activation, the frame an exit leaves keeps its registers exactly
    /// where the interpreter's would (`Heap::retain_registers`;
    /// `r[runtime.memory.variable-lifetime]`). Emits no call.
    NoteRetained { scope: ScopeId, retained: bool },
    /// The program counter of an instruction at `program_counter` of the
    /// body's own scope at which the interpreter stores it -- a send the
    /// copy inlined, a `MakeClosure` whose block it eliminated -- stored
    /// into the frame's program counter word, as the interpreter stores
    /// it: only in code that may reify its frame (`Graph::reifying`), whose
    /// divorce, and the exit's walk, read it (`build::build_inlined_copy`).
    /// Emits no call.
    StoreProgramCounter { program_counter: u32 },
    /// An always-inlined getter, or a lazy slot's getter: field `field` of
    /// the object `object` names, the absolute index the lookup resolved
    /// the accessor to for the arm's receiver application, which the
    /// type-case's guard -- or, taken without a test, the scope's known
    /// receiver -- vouches the object is of. It checks the field exists no
    /// more than `OwnSlotLoad` does, for the same reason, and no guard:
    /// what could replace the object runs after an exit.
    FieldLoad {
        value: ValueId,
        object: ValueId,
        field: u32,
    },
    /// An always-inlined setter: `source` stored into field `field` of the
    /// object `object` names, as `FieldLoad` addresses it, through the
    /// inline write barrier, whose remembering leaf it may call. The
    /// setter answers its receiver, which the builder binds the send's
    /// destination to.
    FieldStore {
        object: ValueId,
        field: u32,
        source: ValueId,
    },
    /// `==` inlined: `true` where the two words are the same, `false`
    /// where they differ and the words alone decide it -- as
    /// `object_class::identical` and its decline for a future decide it
    /// -- and a trap, running the send at `program_counter` again, where
    /// they do not: either a future, for which the leaf declines. No
    /// number reaches it on its left, whose bits would decide: every
    /// number is a `Value`, whose `==` is `=`.
    ///
    /// With `constant_receiver`, `Value>>=` inlined for a receiver of
    /// `nil`'s, `true`'s or `false`'s class, decided as the row stub of
    /// `value:sameAs:ifFail:` decides it (`MacroAssembler::constant_identity`):
    /// `true` for the same word, `false` for another immediate or an
    /// object of another application, and a trap for a receiver that is
    /// none of the three words -- an instance of their own class -- for a
    /// future argument and for an argument of the receiver's application,
    /// which the leaf walks.
    IdentityCompare {
        value: ValueId,
        left: ValueId,
        right: ValueId,
        constant_receiver: bool,
        program_counter: u32,
    },
    /// `class` inlined: the class object of `object`, as
    /// `Mutator::class_of` finds it -- an object's class word, an
    /// immediate's class from the machine words -- which never needs the
    /// heap's tables, so it is a simple node.
    ClassOf { value: ValueId, object: ValueId },
    /// A builtin class's accessor inlined: the class object of `class`,
    /// read from its machine word (`MachineWord::BuiltinClassWord`), which
    /// the step state rewrites after every mover, as `act` reads it from
    /// the builtin classes' table -- so it is a simple node.
    BuiltinClass { value: ValueId, class: BuiltinClass },
    /// `at:` of an `Array`, a `ByteArray` or a String inlined: the element
    /// the one-based `index` names of the object `object` names, a
    /// String's its code point. Every check
    /// the row's leaf makes -- the object's kind, the index a
    /// `SmallInteger` within its bounds -- is a trap that runs the send at
    /// `program_counter` again, so that the interpreter decides, and
    /// raises, what the leaf would.
    IndexedLoad {
        kind: LoadKind,
        value: ValueId,
        object: ValueId,
        index: ValueId,
        program_counter: u32,
    },
    /// `size` of an `Array` or a String inlined: the element count of the
    /// object `object` names, or its code points, as a `SmallInteger`. The
    /// one check the row's leaf makes, the object's kind, is a trap that
    /// runs the send at `program_counter` again.
    IndexedSize {
        kind: SizedKind,
        value: ValueId,
        object: ValueId,
        program_counter: u32,
    },
    /// `at:put:` of an `Array` or a `ByteArray` inlined -- no String is
    /// ever stored into -- as `IndexedLoad` checks it, a `ByteArray`'s
    /// byte also checked to be a `SmallInteger` from 0 to 255: `source`
    /// stored, into an `Array` through the inline write barrier, only once
    /// every check passed. It answers `source`, which the builder binds
    /// the send's destination to.
    IndexedStore {
        kind: IndexedKind,
        object: ValueId,
        index: ValueId,
        source: ValueId,
        program_counter: u32,
    },
    /// Traps, running the send at `program_counter` again, where `value`
    /// is `nil`: a lazy slot's getter inlined finds its slot unfilled, and
    /// the interpreter runs the getter, its initializer and all.
    TrapIfNil {
        value: ValueId,
        program_counter: u32,
    },
    /// The tagged word of the `Float64` value `input`, made where a use
    /// needs one -- a send, a store, a return, a test of its class -- and no
    /// word made of it before is known to reach the use
    /// (`represent::cache_words`): a `SmallFloat64`'s word, or a `Float`
    /// boxed in eden. `cached` is the word one of the ways to the use may
    /// have made, `nil` on the others: answered where it is not `nil`, so
    /// that a loop tagging one unchanged value makes one box
    /// (`r[vm.machine.float-shadow]`). A box that finds eden
    /// without room under its limit takes the exit for a full eden, which
    /// runs the instruction at `program_counter` -- the use's -- again, as a
    /// float
    /// operation's does (`ExitKind::EdenFull`). It runs no Newspeak code.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    FloatToTagged {
        program_counter: u32,
        value: ValueId,
        input: ValueId,
        cached: Option<ValueId>,
    },
    /// The double of the tagged value `input`, on the edge into a loop
    /// whose phi it enters as a `Float64` (`docs/design/execution.md`,
    /// "Numbers", decision 3) -- or into a head whose back edges a fold
    /// removed --: checked, a trap that runs the loop head's instruction
    /// at `program_counter` again for anything but a `Float`, a
    /// `SmallInteger` included, since `1` and `1.0` are two objects of two
    /// classes.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    TaggedToFloat {
        program_counter: u32,
        value: ValueId,
        input: ValueId,
    },
    /// A `Float` literal whose word is a `SmallFloat64`'s, as the raw
    /// `bits` of its double: a `Float64`. A boxed literal stays a load of
    /// its body's literal row.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    FloatConstant { value: ValueId, bits: u64 },
    /// A block the compile never creates (`plan::BlockPlan::Eliminated`):
    /// a value no machine code reads -- every use of it is an inlined
    /// `value` send of it or a move. An exit that finds it live makes the
    /// closure and writes it into every register the interrupt point says
    /// holds it (`jit::materialize`). Emitted as `nil`.
    EliminatedBlock { value: ValueId, block: EliminatedId },
}

/// What an inlined indexed access reads or writes at the element's
/// address (`Node::IndexedLoad`, `Node::IndexedStore`): an `Array`'s
/// elements, or a `ByteArray`'s bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndexedKind {
    Array,
    ByteArray,
}

/// What an inlined `at:` reads (`Node::IndexedLoad`): an element at its
/// address, or a String's or a Symbol's code point, which no store
/// writes -- so that a store into a String is no node the graph can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadKind {
    Element(IndexedKind),
    CodePoint,
}

/// What an inlined `size` counts (`Node::IndexedSize`): an `Array`'s
/// elements, or a String's or a Symbol's code points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SizedKind {
    Array,
    String,
}

/// The application an inlined scope whose code addresses its own slots is
/// entered at (`Node::EnterOwnSlotLevel`), its current class's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EnteredLevel {
    /// The one the plan knows (`plan::ScopePlan::entered`), which the copy
    /// relies on.
    Known(ApplicationIndex),
    /// That of the class in this value: for a block inlined in a body whose
    /// receiver the compile does not know.
    OfClass(ValueId),
}

/// Where a `Node::CurrentClass` starts its steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassStart {
    /// The class of the object `from`: a public or a lexical send's
    /// receiver.
    ClassOf,
    /// The class `from` is: the sender's current class, at which a
    /// private lexical send's lookup starts and one step below which a
    /// `super` send's does.
    Class,
}

/// How a block ends. A `Jump` or `Branch` edge to a block at or before
/// its own is a back edge, which polls.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum End {
    Jump(BlockId),
    /// Goes on at `next`, before a loop's head, always. `arriving`, which
    /// nothing runs, leads to the head on the way of a frame that shares its
    /// registers with a block made elsewhere, so that the loop of that way has
    /// its place in the graph and such a frame its poll to come in at
    /// (`split::Runs::arrivals`).
    Arrival {
        next: BlockId,
        arriving: BlockId,
    },
    /// A Boolean test, the instruction at `program_counter`: `if_true`
    /// for `true`, `if_false` for `false`, `not_boolean` for any other
    /// value. The interpreter's three branch instructions each decide one
    /// of them and go on at the next instruction otherwise, so two of the
    /// three are the same block. `not_boolean` is `None` where there is no
    /// third way: the condition is known to be a Boolean
    /// (`ValueKind::Boolean`), and nothing is tested for it; or else the
    /// feedback says it never ran, and any other value traps, running the
    /// instruction again (`Graph::end_trap`).
    Branch {
        program_counter: u32,
        condition: ValueId,
        if_true: BlockId,
        if_false: BlockId,
        not_boolean: Option<BlockId>,
    },
    /// Returns `value`, read from the physical register `register`: in
    /// code that may reify its frame, where the body's own returns are frame nodes,
    /// the `^` of a block the compile eliminated whose home is the body's
    /// own scope, whose value waits in that frame word across the
    /// frame's divorce (`emit`'s `return_divorced`).
    Return {
        value: ValueId,
        register: u16,
    },
    /// A customized copy's `ReturnSlotIfFilled`: returns `value`, the
    /// slot it read, unless it is `nil`, a lazy slot not yet computed
    /// (§6.3.3), and goes on at `next`, the slot's initializer, if it is.
    ReturnUnlessNil {
        value: ValueId,
        next: BlockId,
    },
    /// The block ends in a frame node that does not fall through: a
    /// non-local return, a signal, a load that always raises.
    Frame,
    /// The block ends in a frame node that goes on at `next` or jumps to
    /// `target`: a mirror send, whose failure code is `target`.
    FrameJump {
        next: BlockId,
        target: BlockId,
    },
    /// The send at `program_counter`, whose call site `site` the feedback
    /// says never ran: the block writes the frame back and exits to run
    /// it in the interpreter, which fills the site's cache. A trap does
    /// not fall through, so nothing after the send is built on this way.
    Trap {
        program_counter: u32,
        site: u32,
    },
    /// The send at `program_counter` of `scope`, its call site `site`,
    /// lowered with its receivers' callees inlined: `receiver`'s guard
    /// tested against each arm's in the cache's order, each arm's block the
    /// entry of its callee's scope; for any other receiver `fall_through`,
    /// the block holding the send itself, or, for `None`, a trap that runs
    /// the send again in the interpreter.
    TypeCase {
        program_counter: u32,
        scope: ScopeId,
        receiver: ValueId,
        arms: Vec<(DispatchId, BlockId)>,
        fall_through: Option<BlockId>,
        site: u32,
    },
}

impl Node {
    /// The value the node defines, if it defines one.
    pub(crate) fn defined(&self) -> Option<ValueId> {
        match self {
            Node::FrameRead { value, .. }
            | Node::Constant { value, .. }
            | Node::Receiver { value }
            | Node::IntegerBinary { value, .. }
            | Node::FloatOperation { value, .. }
            | Node::NewArray { value, .. }
            | Node::OwnSlotLoad { value, .. }
            | Node::CurrentClass { value, .. }
            | Node::FieldLoad { value, .. }
            | Node::IdentityCompare { value, .. }
            | Node::ClassOf { value, .. }
            | Node::BuiltinClass { value, .. }
            | Node::IndexedLoad { value, .. }
            | Node::IndexedSize { value, .. }
            | Node::FloatToTagged { value, .. }
            | Node::TaggedToFloat { value, .. }
            | Node::FloatConstant { value, .. }
            | Node::EliminatedBlock { value, .. } => Some(*value),
            Node::Frame { written, .. } => written.map(|(_, value)| value),
            Node::Copy { .. }
            | Node::StoreShared { .. }
            | Node::EnterOwnSlotLevel { .. }
            | Node::NoteRetained { .. }
            | Node::StoreProgramCounter { .. }
            | Node::FieldStore { .. }
            | Node::IndexedStore { .. }
            | Node::TrapIfNil { .. } => None,
        }
    }

    /// What the value the node defines is known to be, by the node alone:
    /// a byte read is a `SmallInteger`, and an identity a Boolean.
    pub(crate) fn kind(&self) -> ValueKind {
        match self {
            Node::Constant { word, .. } => ValueKind::of_word(*word),
            Node::IntegerBinary {
                operation, mixed, ..
            } => match (ValueKind::of_operation(*operation), mixed) {
                // A mixed operation's sum is a `Float`.
                (ValueKind::SmallInteger, Some(_)) => ValueKind::Unknown,
                (kind, _) => kind,
            },
            Node::FloatOperation { operation, .. } => ValueKind::of_float_operation(*operation),
            Node::IdentityCompare { .. } => ValueKind::Boolean,
            Node::IndexedLoad {
                kind: LoadKind::Element(IndexedKind::ByteArray) | LoadKind::CodePoint,
                ..
            }
            | Node::IndexedSize { .. } => ValueKind::SmallInteger,
            Node::FrameRead { .. }
            | Node::Receiver { .. }
            | Node::Copy { .. }
            | Node::StoreShared { .. }
            | Node::OwnSlotLoad { .. }
            | Node::Frame { .. }
            | Node::CurrentClass { .. }
            | Node::EnterOwnSlotLevel { .. }
            | Node::NoteRetained { .. }
            | Node::StoreProgramCounter { .. }
            | Node::FieldLoad { .. }
            | Node::FieldStore { .. }
            | Node::ClassOf { .. }
            | Node::BuiltinClass { .. }
            | Node::NewArray { .. }
            | Node::IndexedLoad {
                kind: LoadKind::Element(IndexedKind::Array),
                ..
            }
            | Node::IndexedStore { .. }
            | Node::TrapIfNil { .. }
            | Node::FloatToTagged { .. }
            | Node::TaggedToFloat { .. }
            | Node::FloatConstant { .. }
            | Node::EliminatedBlock { .. } => ValueKind::Unknown,
        }
    }

    /// The program counter of the trap the node takes when its fast path
    /// fails, if it takes one: an integer fast path with no fallback, and
    /// every check of a callee always inlined, each of which runs the send
    /// again, and the checked conversion at a loop's entry. An
    /// allocation's exit for a full eden -- a float operation's box, a new
    /// Array's, a tagging's (`FloatToTagged`) -- runs its instruction again
    /// from the same interrupt point, described as the trap is, but is no
    /// trap: it counts nothing against the copy (`ExitKind::EdenFull`).
    pub(crate) fn trap(&self) -> Option<u32> {
        match self {
            Node::IntegerBinary {
                program_counter,
                fallback: None,
                ..
            }
            | Node::FloatOperation {
                program_counter, ..
            }
            | Node::NewArray {
                program_counter, ..
            }
            | Node::IdentityCompare {
                program_counter, ..
            }
            | Node::IndexedLoad {
                program_counter, ..
            }
            | Node::IndexedSize {
                program_counter, ..
            }
            | Node::IndexedStore {
                program_counter, ..
            }
            | Node::TrapIfNil {
                program_counter, ..
            }
            | Node::FloatToTagged {
                program_counter, ..
            }
            | Node::TaggedToFloat {
                program_counter, ..
            } => Some(*program_counter),
            _ => None,
        }
    }

    /// Whether the node is a simple node whose code calls a Rust leaf,
    /// across which only the registers `Roles::survive_leaf_calls` counts
    /// keep their values: a store into an object, whose inline barrier
    /// calls the remembering leaf for an old object it stores a young
    /// one into. A frame node is an interrupt point, not a leaf call,
    /// after which no machine register holds a value.
    pub(crate) fn calls_leaf(&self) -> bool {
        match self {
            Node::FieldStore { .. }
            | Node::IndexedStore {
                kind: IndexedKind::Array,
                ..
            } => true,
            Node::FrameRead { .. }
            | Node::Constant { .. }
            | Node::Receiver { .. }
            | Node::Copy { .. }
            | Node::StoreShared { .. }
            | Node::IntegerBinary { .. }
            | Node::FloatOperation { .. }
            | Node::NewArray { .. }
            | Node::OwnSlotLoad { .. }
            | Node::Frame { .. }
            | Node::CurrentClass { .. }
            | Node::EnterOwnSlotLevel { .. }
            | Node::NoteRetained { .. }
            | Node::StoreProgramCounter { .. }
            | Node::FieldLoad { .. }
            | Node::IdentityCompare { .. }
            | Node::ClassOf { .. }
            | Node::BuiltinClass { .. }
            | Node::IndexedLoad { .. }
            | Node::IndexedSize { .. }
            | Node::IndexedStore {
                kind: IndexedKind::ByteArray,
                ..
            }
            | Node::TrapIfNil { .. }
            | Node::FloatToTagged { .. }
            | Node::TaggedToFloat { .. }
            | Node::FloatConstant { .. }
            | Node::EliminatedBlock { .. } => false,
        }
    }

    /// The values the node reads, in operand order.
    pub(crate) fn uses(&self) -> Vec<ValueId> {
        match self {
            Node::FrameRead { .. }
            | Node::Constant { .. }
            | Node::Receiver { .. }
            | Node::EnterOwnSlotLevel {
                level: EnteredLevel::Known(_),
            }
            | Node::NoteRetained { .. }
            | Node::StoreProgramCounter { .. }
            | Node::BuiltinClass { .. }
            | Node::FloatConstant { .. }
            | Node::EliminatedBlock { .. } => Vec::new(),
            Node::Copy { source, .. }
            | Node::StoreShared { source, .. }
            | Node::EnterOwnSlotLevel {
                level: EnteredLevel::OfClass(source),
            }
            | Node::CurrentClass { from: source, .. }
            | Node::FieldLoad { object: source, .. }
            | Node::ClassOf { object: source, .. }
            | Node::IndexedSize { object: source, .. }
            | Node::TrapIfNil { value: source, .. }
            | Node::TaggedToFloat { input: source, .. } => vec![*source],
            Node::FloatToTagged { input, cached, .. } => {
                [Some(*input), *cached].into_iter().flatten().collect()
            }
            Node::OwnSlotLoad { receiver, .. } => vec![*receiver],
            Node::IntegerBinary { left, right, .. } => {
                [Some(*left), *right].into_iter().flatten().collect()
            }
            Node::IdentityCompare { left, right, .. } => vec![*left, *right],
            Node::NewArray { class, size, .. } => vec![*class, *size],
            Node::FloatOperation {
                receiver, argument, ..
            } => [Some(*receiver), *argument].into_iter().flatten().collect(),
            Node::FieldStore { object, source, .. } => vec![*object, *source],
            Node::IndexedLoad { object, index, .. } => vec![*object, *index],
            Node::IndexedStore {
                object,
                index,
                source,
                ..
            } => vec![*object, *index, *source],
            Node::Frame { reads, .. } => reads.iter().map(|(_, value)| *value).collect(),
        }
    }

    /// The values the node reads, in operand order, to be replaced: a
    /// frame node's are the values its reads pair with its registers.
    pub(crate) fn uses_mut(&mut self) -> Vec<&mut ValueId> {
        match self {
            Node::FrameRead { .. }
            | Node::Constant { .. }
            | Node::Receiver { .. }
            | Node::EnterOwnSlotLevel {
                level: EnteredLevel::Known(_),
            }
            | Node::NoteRetained { .. }
            | Node::StoreProgramCounter { .. }
            | Node::BuiltinClass { .. }
            | Node::FloatConstant { .. }
            | Node::EliminatedBlock { .. } => Vec::new(),
            Node::Copy { source, .. }
            | Node::StoreShared { source, .. }
            | Node::EnterOwnSlotLevel {
                level: EnteredLevel::OfClass(source),
            }
            | Node::CurrentClass { from: source, .. }
            | Node::FieldLoad { object: source, .. }
            | Node::ClassOf { object: source, .. }
            | Node::IndexedSize { object: source, .. }
            | Node::TrapIfNil { value: source, .. }
            | Node::TaggedToFloat { input: source, .. }
            | Node::OwnSlotLoad {
                receiver: source, ..
            } => vec![source],
            Node::FloatToTagged { input, cached, .. } => [Some(input), cached.as_mut()]
                .into_iter()
                .flatten()
                .collect(),
            Node::IntegerBinary { left, right, .. } => {
                [Some(left), right.as_mut()].into_iter().flatten().collect()
            }
            Node::IdentityCompare { left, right, .. } => vec![left, right],
            Node::NewArray { class, size, .. } => vec![class, size],
            Node::FloatOperation {
                receiver, argument, ..
            } => [Some(receiver), argument.as_mut()]
                .into_iter()
                .flatten()
                .collect(),
            Node::FieldStore { object, source, .. } => vec![object, source],
            Node::IndexedLoad { object, index, .. } => vec![object, index],
            Node::IndexedStore {
                object,
                index,
                source,
                ..
            } => vec![object, index, source],
            Node::Frame { reads, .. } => reads.iter_mut().map(|(_, value)| value).collect(),
        }
    }

    /// The block the node's failure goes to, if it goes to one rather
    /// than to a trap or nowhere: an integer fast path's fallback.
    pub(crate) fn fallback(&self) -> Option<BlockId> {
        match self {
            Node::IntegerBinary { fallback, .. } => *fallback,
            _ => None,
        }
    }
}

impl End {
    /// The blocks the end leads to, each once.
    pub(crate) fn successors(&self) -> Vec<BlockId> {
        let mut successors = Vec::new();
        self.successors_into(&mut successors);
        successors
    }

    /// `successors`, appended to `successors`: the block order and the
    /// bindings' fixed point ask every block's in every pass, so that a
    /// list of their own for each would be most of their cost.
    pub(crate) fn successors_into(&self, successors: &mut Vec<BlockId>) {
        let start = successors.len();
        let mut add = |block: BlockId| {
            if !successors[start..].contains(&block) {
                successors.push(block);
            }
        };
        match self {
            End::Jump(target) | End::ReturnUnlessNil { next: target, .. } => add(*target),
            End::Branch {
                if_true,
                if_false,
                not_boolean,
                ..
            } => {
                add(*if_true);
                add(*if_false);
                if let Some(not_boolean) = not_boolean {
                    add(*not_boolean);
                }
            }
            End::Return { .. } | End::Frame | End::Trap { .. } => {}
            End::FrameJump { next, target }
            | End::Arrival {
                next,
                arriving: target,
            } => {
                add(*next);
                add(*target);
            }
            End::TypeCase {
                arms, fall_through, ..
            } => {
                for (_, block) in arms {
                    add(*block);
                }
                if let Some(fall_through) = fall_through {
                    add(*fall_through);
                }
            }
        }
    }

    /// Whether the end leads to `block`.
    pub(crate) fn leads_to(&self, block: BlockId) -> bool {
        match self {
            End::Jump(target) | End::ReturnUnlessNil { next: target, .. } => *target == block,
            End::Branch {
                if_true,
                if_false,
                not_boolean,
                ..
            } => *if_true == block || *if_false == block || *not_boolean == Some(block),
            End::Return { .. } | End::Frame | End::Trap { .. } => false,
            End::FrameJump { next, target }
            | End::Arrival {
                next,
                arriving: target,
            } => *next == block || *target == block,
            End::TypeCase {
                arms, fall_through, ..
            } => arms.iter().any(|(_, arm)| *arm == block) || *fall_through == Some(block),
        }
    }

    /// The value the end reads, if it reads one, to be replaced.
    pub(crate) fn uses_mut(&mut self) -> Option<&mut ValueId> {
        match self {
            End::Branch { condition, .. } => Some(condition),
            End::TypeCase { receiver, .. } => Some(receiver),
            End::Return { value, .. } | End::ReturnUnlessNil { value, .. } => Some(value),
            End::Jump(_)
            | End::Arrival { .. }
            | End::Frame
            | End::FrameJump { .. }
            | End::Trap { .. } => None,
        }
    }

    /// Every block the end names, to be replaced: each target once per
    /// mention, so that a block named twice is replaced in both places.
    pub(crate) fn targets_mut(&mut self) -> Vec<&mut BlockId> {
        match self {
            End::Jump(target) | End::ReturnUnlessNil { next: target, .. } => vec![target],
            End::Branch {
                if_true,
                if_false,
                not_boolean,
                ..
            } => [Some(if_true), Some(if_false), not_boolean.as_mut()]
                .into_iter()
                .flatten()
                .collect(),
            End::Return { .. } | End::Frame | End::Trap { .. } => Vec::new(),
            End::FrameJump { next, target }
            | End::Arrival {
                next,
                arriving: target,
            } => vec![next, target],
            End::TypeCase {
                arms, fall_through, ..
            } => arms
                .iter_mut()
                .map(|(_, block)| block)
                .chain(fall_through.as_mut())
                .collect(),
        }
    }

    /// The value the end reads, if it reads one.
    pub(crate) fn uses(&self) -> Option<ValueId> {
        match self {
            End::Branch { condition, .. } => Some(*condition),
            End::TypeCase { receiver, .. } => Some(*receiver),
            End::Return { value, .. } | End::ReturnUnlessNil { value, .. } => Some(*value),
            End::Jump(_)
            | End::Arrival { .. }
            | End::Frame
            | End::FrameJump { .. }
            | End::Trap { .. } => None,
        }
    }
}

impl Block {
    /// The blocks control goes to from this one, each once: the end's,
    /// then an integer fast path's fallback.
    pub(crate) fn successors(&self) -> Vec<BlockId> {
        let mut successors = Vec::new();
        self.successors_into(&mut successors);
        successors
    }

    /// `successors`, appended to `successors` (`End::successors_into`).
    pub(crate) fn successors_into(&self, successors: &mut Vec<BlockId>) {
        let start = successors.len();
        self.end.successors_into(successors);
        for node in &self.nodes {
            if let Some(fallback) = node.fallback()
                && !successors[start..].contains(&fallback)
            {
                successors.push(fallback);
            }
        }
    }

    /// Whether the state at the top of the block is decided there and brought
    /// about on each way in, rather than being that of its one way in: where
    /// several ways meet, and where phis take what one brings. The builder
    /// makes a loop's head of a block only a jump back reaches, whose phis have
    /// one input.
    pub(crate) fn merges(&self) -> bool {
        self.predecessors.len() > 1 || !self.phis.is_empty()
    }

    /// Whether this block may lead to one that `merges`: what that way owes the
    /// merge stands past this block's end, on the way there alone. So the block
    /// has no other way on, and its end leaves room for it: a jump, or a test
    /// that returns on its other way. A branch has none, though both its
    /// ways go to one block.
    pub(crate) fn may_enter_a_merge(&self) -> bool {
        matches!(self.end, End::Jump(_) | End::ReturnUnlessNil { .. })
            && self.successors().len() == 1
    }

    /// Where in this block control leaves for `successor`: past every
    /// node when the end leads there, before the fast path when only an
    /// integer fast path's fallback does, since the fallback is taken
    /// with the fast path's result unbound. `None` if no edge leads there.
    pub(crate) fn exit_position(&self, successor: BlockId) -> Option<usize> {
        if self.end.leads_to(successor) {
            return Some(self.nodes.len());
        }
        self.nodes
            .iter()
            .position(|node| node.fallback() == Some(successor))
    }
}

impl Graph {
    /// The graph of `blocks`, its value table found from their phis and
    /// nodes, with each value's kind (`kinds_of`); a value defined twice is
    /// recorded at its first definition, which `verify` then refuses.
    pub(crate) fn from_blocks(blocks: Vec<Block>) -> Graph {
        let mut found: Vec<Option<ValueDefinition>> = Vec::new();
        let mut record = |value: ValueId, block: BlockId, place: Place, kind: ValueKind| {
            let index = value.index();
            if found.len() <= index {
                found.resize(index + 1, None);
            }
            found[index].get_or_insert(ValueDefinition {
                block,
                place,
                kind,
                representation: Representation::Tagged,
            });
        };
        for (block_index, block) in blocks.iter().enumerate() {
            let block_id = BlockId::of_index(block_index);
            for (index, phi) in block.phis.iter().enumerate() {
                record(phi.value, block_id, Place::Phi(index), ValueKind::Unknown);
            }
            for (index, node) in block.nodes.iter().enumerate() {
                if let Some(value) = node.defined() {
                    record(value, block_id, Place::Node(index), node.kind());
                }
            }
        }
        let values = found
            .into_iter()
            .map(|definition| {
                definition.expect("internal: every value id up to the last is defined")
            })
            .collect();
        let mut graph = Graph {
            blocks,
            values,
            scopes: Vec::new(),
            ways: vec![SharingWay::default()],
            arm_applications: Vec::new(),
            inlined_sites: 0,
            float_guard: None,
            representations_chosen: false,
            float_free: false,
            reifying: false,
            retaining: false,
            shared: SortedRanges::default(),
            takes_kept_blocks: false,
            built_step_starts: Vec::new(),
            float_candidates: true,
            float_words: BTreeMap::new(),
            float_claims: Vec::new(),
            raw_start: 0,
            rebuilt: 0,
            fixed: FixedWords::default(),
            own_class: OwnClass::Held,
        };
        graph.find_phi_kinds();
        graph
    }

    /// The words of the interpreter's header the frame holds while the code
    /// runs.
    pub(crate) fn kept_header(&self) -> HeaderWords {
        let root = self.scope(ScopeId::ROOT);
        HeaderWords::of_optimized(HeaderUse {
            runs_a_block: root.kind == CodeKind::Block,
            initializes: root.kind == CodeKind::Initializer,
            reifies: self.reifying,
            notes_retained: root.notes_retained(),
            addresses_own_slots: root.addresses_own_slots,
            holds_its_class: self.own_class == OwnClass::Held,
        })
    }

    /// Whether the code reads the current class of its own body's scope: a
    /// template of one of its instructions does, an inlined scope's is found
    /// from it, or the code may make the frame's object, which names it.
    fn reads_its_class(&self) -> bool {
        let root = self.scope(ScopeId::ROOT);
        let word = root.header_register(HeaderBinding::CurrentClass);
        let mut nodes = self.blocks.iter().flat_map(|block| &block.nodes);
        self.reifying
            || nodes.any(|node| match node {
                Node::FrameRead { register, .. } => *register == word,
                Node::Frame {
                    scope, instruction, ..
                } => *scope == ScopeId::ROOT && instruction.header_read().current_class,
                _ => false,
            })
    }

    /// Decides which words of the copy's frame are no value's, once its scopes,
    /// the registers blocks share and what it makes are known: the header's
    /// that the code reads and each shared register, both where the interpreter
    /// has them, and what an inlined scope needs of a header, in the lowest
    /// words free besides. Scopes that never stand at once share theirs.
    /// `own_class` is where the class of the body's own scope is found if no
    /// word holds it, as none does where the code never reads it.
    #[cfg(ns_jit)]
    pub(crate) fn lay_out(&mut self, rebuilt: u32, own_class: OwnClass) {
        if !self.reads_its_class() {
            self.own_class = own_class;
        }
        let argument_count = self.scope(ScopeId::ROOT).argument_count;
        let first = Heap::receiver_register(argument_count) + 1;
        let mut words: std::collections::BTreeSet<u16> = (self.kept_header())
            .registers(argument_count)
            .chain(self.shared.iter().cloned().flatten())
            .filter(|word| *word >= first)
            .collect();
        let mut next = first;
        let mut free = || {
            while !words.insert(next) {
                next += 1;
            }
            next
        };
        let mut scopes: Vec<ScopeWords> = Vec::with_capacity(self.scopes.len());
        let mut depths: Vec<usize> = Vec::with_capacity(self.scopes.len());
        let mut by_depth: Vec<ScopeWords> = Vec::new();
        for (number, scope) in (0..).map(ScopeId).zip(&self.scopes) {
            let notes = self.run_decides_retention(number);
            let Some((sender, _)) = scope.parent else {
                depths.push(0);
                // The flags of a frame that may have an object say what its
                // divorce keeps, whatever the code knows of it.
                let notes = notes || self.reifying && scope.split == Split::Ways;
                scopes.push(ScopeWords {
                    flags: notes.then(|| Heap::machine_divorce(argument_count).flags_register),
                    own_slots: (scope.addresses_own_slots)
                        .then(|| Heap::own_slot_registers(argument_count)),
                });
                continue;
            };
            let depth = depths[sender.0 as usize] + 1;
            depths.push(depth);
            if by_depth.len() < depth {
                by_depth.resize(depth, ScopeWords::default());
            }
            let shared = &mut by_depth[depth - 1];
            scopes.push(ScopeWords {
                flags: notes.then(|| *shared.flags.get_or_insert_with(&mut free)),
                own_slots: (scope.addresses_own_slots)
                    .then(|| *shared.own_slots.get_or_insert_with(|| (free(), free()))),
            });
        }
        self.raw_start = first.into();
        self.rebuilt = rebuilt;
        self.fixed = FixedWords {
            words: words.into_iter().collect(),
            scopes,
        };
    }

    /// The words of the frame `scope`'s code finds its own header's in.
    pub(crate) fn words_of(&self, scope: ScopeId) -> ScopeWords {
        (self.fixed.scopes.get(scope.0 as usize))
            .copied()
            .unwrap_or_default()
    }

    /// The first word past the receiver that is a value's, if it is anything's.
    pub(crate) fn first_free_word(&self) -> u32 {
        let words = self.fixed.words().iter().copied().map(u32::from);
        let taken = words
            .zip(self.raw_start..)
            .take_while(|(word, next)| word == next);
        self.raw_start + u32::try_from(taken.count()).expect("internal: they are words of a frame")
    }

    /// Whether the code divorces its own frame while it holds the value an
    /// inlined block returns from it.
    pub(crate) fn returns_past_a_divorce(&self) -> bool {
        self.reifying && self.scopes.len() > 1
    }

    /// Whether `word` holds one thing from the frame's push on: an argument,
    /// the receiver, or a word no value is given.
    pub(crate) fn keeps_its_place(&self, word: u16) -> bool {
        u32::from(word) < self.raw_start || self.fixed.contains(word)
    }

    /// Hands each step start the builder recorded to its block
    /// (`built_step_starts`).
    pub(crate) fn place_step_starts(&mut self) {
        for (block, start, program_counter) in std::mem::take(&mut self.built_step_starts) {
            self.blocks[block]
                .step_starts
                .push((start, program_counter));
        }
    }

    /// `from_blocks`, its blocks belonging to `scopes`.
    pub(crate) fn with_scopes(blocks: Vec<Block>, scopes: Vec<GraphScope>) -> Graph {
        let mut graph = Graph::from_blocks(blocks);
        graph.scopes = scopes;
        graph
    }

    /// The scope `id` names.
    pub(crate) fn scope(&self, id: ScopeId) -> &GraphScope {
        &self.scopes[id.0 as usize]
    }

    /// The physical registers whose words the collector's pre-pass may drop
    /// while a frame stands, in a block of `way`, before the instruction at
    /// `program_counter` of `scope`, or in the send it is (`Standing`); none for
    /// a graph that knows no scope.
    pub(crate) fn nilled_at(
        &self,
        way: WayId,
        place: (ScopeId, u32),
        standing: Standing,
    ) -> SortedRanges {
        if self.scopes.is_empty() {
            return SortedRanges::default();
        }
        nilled_at(&self.scopes, self.way(way), place, standing)
    }

    /// The physical registers whose words hold nothing of a value any more
    /// for optimized code that goes on, in a block of `way`, from before the
    /// instruction at `program_counter` of `scope`, or from the send it is: those dead
    /// there and those of the inlined blocks whose stretches have ended
    /// (`Asked::Lost`).
    pub(crate) fn lost_at(
        &self,
        way: WayId,
        place: (ScopeId, u32),
        standing: Standing,
    ) -> SortedRanges {
        if self.scopes.is_empty() {
            return SortedRanges::default();
        }
        registers_at(&self.scopes, self.way(way), place, standing, Asked::Lost)
    }

    /// The physical registers a frame needs no more in a block of `way`
    /// where, of its scopes whose run decides it, `retaining` alone made a
    /// block naming its registers by reference, or none did
    /// (`Asked::Unneeded`).
    pub(crate) fn unneeded_at(
        &self,
        way: WayId,
        (scope, program_counter): (ScopeId, u32),
        standing: Standing,
        retaining: Option<ScopeId>,
    ) -> SortedRanges {
        if self.scopes.is_empty() {
            return SortedRanges::default();
        }
        let retains =
            |id| retaining == Some(id) || matches!(self.retention(way, id), Retention::Made(_));
        registers_at(
            &self.scopes,
            self.way(way),
            (scope, program_counter),
            standing,
            Asked::Unneeded { retains: &retains },
        )
    }

    /// The way `way` numbers.
    pub(crate) fn way(&self, way: WayId) -> &SharingWay {
        &self.ways[way.0 as usize]
    }

    /// Whether the activation of `scope` retains its registers in a block of
    /// `way`.
    pub(crate) fn retention(&self, way: WayId, scope: ScopeId) -> Retention {
        self.way(way)
            .retention(scope, || self.run_decides_retention(scope))
    }

    /// The registers blocks share with the code in `block`, each in its own
    /// word of the frame there: all of `shared`, or none where the body's own
    /// scope has made no block yet that names one.
    pub(crate) fn shared_in(&self, block: BlockId) -> &SortedRanges {
        self.way_of(block).shared_of(&self.shared)
    }

    fn way_of(&self, block: BlockId) -> &SharingWay {
        self.way(self.block(block).way)
    }

    /// The state of `scope` in `block`; `None` for one whose ways the graph
    /// does not keep apart, or that the block does not stand in.
    pub(crate) fn state_in(&self, block: BlockId, scope: ScopeId) -> Option<SharingState> {
        self.way_of(block).state_of(scope)
    }

    /// The physical registers no description names where the frame stands, in
    /// a block of `way`, at the instruction at `program_counter` of `scope`, as
    /// `standing` says (`unnamed_at`); none for a graph that knows no scope.
    pub(crate) fn unnamed_at(
        &self,
        way: WayId,
        (scope, program_counter): (ScopeId, u32),
        standing: Standing,
    ) -> SortedRanges {
        if self.scopes.is_empty() {
            return SortedRanges::default();
        }
        unnamed_at(
            &self.scopes,
            self.way(way),
            &|id| self.retention(way, id),
            (scope, program_counter),
            standing,
        )
    }

    /// Whether the run of this code decides whether a frame of `scope`
    /// retains its registers: where the scope notes a block the compile
    /// eliminated, and in the body's own scope, where a `MakeClosure` the
    /// code runs makes one that names registers. In any other scope a
    /// `MakeClosure` leaves the copy; a frame marked elsewhere is refused at
    /// a loop's head (`jit::switch_refusal`).
    pub(crate) fn run_decides_retention(&self, scope: ScopeId) -> bool {
        let scope_of = self.scope(scope);
        scope_of.notes_retained()
            || self.retaining && scope == ScopeId::ROOT && scope_of.split != Split::Ways
    }

    /// Whether the graph holds a frame node of the body's own scope that
    /// makes a block, and whether one of them makes one that names registers
    /// by reference, where the code reaches it.
    pub(crate) fn makes_own_block(&self) -> (bool, bool) {
        let mut made = (false, false);
        for node in super::liveness::block_order(self)
            .into_iter()
            .flat_map(|block| &self.block(block).nodes)
        {
            if let Node::Frame {
                scope: ScopeId::ROOT,
                instruction: instruction @ SnapshotInstruction::MakeClosure { .. },
                ..
            } = node
            {
                made = (true, made.1 || instruction.retains());
            }
        }
        made
    }

    /// `scope` and every scope it is inlined into, innermost first.
    #[cfg(test)]
    pub(crate) fn chain(&self, scope: ScopeId) -> Vec<ScopeId> {
        let mut chain = vec![scope];
        let mut next = self.scope(scope).parent;
        while let Some((parent, _)) = next {
            chain.push(parent);
            next = self.scope(parent).parent;
        }
        chain
    }

    /// Whether each value may be the word of a dropped variable
    /// (`Word::DEAD_REGISTER`), which no code reads but to hand it on to where a
    /// block may still read it: one bound past the last read, one a frame
    /// brings at a loop's head (`Phi::arrives`), and every phi one goes into.
    #[cfg(all(ns_jit, debug_assertions))]
    pub(crate) fn may_be_dropped(&self) -> Vec<bool> {
        let mut dropped = vec![false; self.values.len()];
        let mut into: std::collections::HashMap<ValueId, Vec<ValueId>> =
            std::collections::HashMap::new();
        let mut pending: Vec<ValueId> = Vec::new();
        for block in &self.blocks {
            for phi in &block.phis {
                if phi.arrives == Some(Arrived::Any) {
                    pending.push(phi.value);
                }
                for input in &phi.inputs {
                    into.entry(*input).or_default().push(phi.value);
                }
            }
            pending.extend(block.nodes.iter().filter_map(|node| match node {
                Node::Constant { value, word }
                    if *word == crate::heap::Word::DEAD_REGISTER_BITS =>
                {
                    Some(*value)
                }
                _ => None,
            }));
        }
        while let Some(value) = pending.pop() {
            if !std::mem::replace(&mut dropped[value.0 as usize], true) {
                pending.extend(into.get(&value).into_iter().flatten());
            }
        }
        dropped
    }

    /// Each phi's kind: the one its every input has, found optimistically
    /// -- a phi not yet decided counts as agreeing with any kind -- so
    /// that a loop's phi whose inputs are its entry's `SmallInteger` and
    /// the fast path that adds to it is a `SmallInteger` too. A phi's kind
    /// only falls, from undecided to a kind to `Unknown`, so the search
    /// ends; one still undecided, whose inputs are only phis like it,
    /// stays `Unknown`.
    fn find_phi_kinds(&mut self) {
        let mut decided: Vec<Option<ValueKind>> = self
            .values
            .iter()
            .map(|definition| match definition.place {
                Place::Phi(_) => None,
                Place::Node(_) => Some(definition.kind),
            })
            .collect();
        let mut changed = true;
        while changed {
            changed = false;
            for block in &self.blocks {
                for phi in &block.phis {
                    let mut met = phi.arrives.map(Arrived::kind);
                    for input in &phi.inputs {
                        // An input the table does not hold is one `verify`
                        // refuses: it says nothing of the phi.
                        let kind = decided
                            .get(input.index())
                            .copied()
                            .unwrap_or(Some(ValueKind::Unknown));
                        met = match (met, kind) {
                            (met, None) => met,
                            (None, Some(kind)) => Some(kind),
                            (Some(met), Some(kind)) if met == kind => Some(met),
                            (Some(_), Some(_)) => Some(ValueKind::Unknown),
                        };
                    }
                    let slot = &mut decided[phi.value.index()];
                    if met.is_some() && *slot != met {
                        *slot = met;
                        changed = true;
                    }
                }
            }
        }
        for (definition, decided) in self.values.iter_mut().zip(decided) {
            if matches!(definition.place, Place::Phi(_)) {
                definition.kind = decided.unwrap_or(ValueKind::Unknown);
            }
        }
    }

    /// Forgets every value's kind: a compile without speculation builds
    /// stage 1's code, which tests every operand and every condition.
    pub(crate) fn forget_kinds(&mut self) {
        for definition in &mut self.values {
            definition.kind = ValueKind::Unknown;
        }
    }

    /// What `value` is known to be.
    pub(crate) fn kind(&self, value: ValueId) -> ValueKind {
        self.values[value.index()].kind
    }

    /// How `value` is held.
    pub(crate) fn representation(&self, value: ValueId) -> Representation {
        self.values[value.index()].representation
    }

    /// Whether any value is a `Float64`: the passes and the allocation
    /// spend nothing on the float representation where none is.
    pub(crate) fn holds_float64(&self) -> bool {
        !self.float_free
            && self
                .values
                .iter()
                .any(|value| value.representation == Representation::Float64)
    }

    /// Whether `value` is a `Float64`, whose class is `Float`.
    pub(crate) fn is_float(&self, value: ValueId) -> bool {
        // A float-free graph answers without reading the value's
        // definition: the liveness and the allocation ask at every operand.
        !self.float_free && self.representation(value) == Representation::Float64
    }

    /// The program counter of the trap `block`'s end takes, if it takes
    /// one: a send never executed, or a conditional with no third way
    /// whose condition is not known to be a Boolean, which any other value
    /// fails.
    pub(crate) fn end_trap(&self, block: BlockId) -> Option<u32> {
        match self.block(block).end {
            End::Trap {
                program_counter, ..
            } => Some(program_counter),
            End::Branch {
                program_counter,
                condition,
                not_boolean: None,
                ..
            } if self.kind(condition) != ValueKind::Boolean => Some(program_counter),
            End::TypeCase {
                program_counter,
                fall_through: None,
                ..
            } => Some(program_counter),
            _ => None,
        }
    }

    pub(crate) fn block(&self, block: BlockId) -> &Block {
        &self.blocks[block.index()]
    }

    /// The word of `value` when a constant defines it.
    pub(crate) fn constant_word(&self, value: ValueId) -> Option<u64> {
        match self.defining_node(value)? {
            Node::Constant { word, .. } => Some(*word),
            _ => None,
        }
    }

    /// The node that defines `value`; `None` for a phi's.
    pub(crate) fn defining_node(&self, value: ValueId) -> Option<&Node> {
        let ValueDefinition { block, place, .. } = self.values[value.index()];
        match place {
            Place::Node(index) => {
                let node = &self.block(block).nodes[index];
                // A place a pass read before it laid the block again names
                // another value's node, whose answer would be taken for
                // this value's at exit status 0.
                debug_assert_eq!(
                    node.defined(),
                    Some(value),
                    "internal: the definition of {value:?} is placed where it lies"
                );
                Some(node)
            }
            Place::Phi(index) => {
                debug_assert_eq!(
                    self.block(block).phis.get(index).map(|phi| phi.value),
                    Some(value),
                    "internal: the definition of {value:?} is placed where it lies"
                );
                None
            }
        }
    }

    /// The phi or node that defines `value`.
    #[cfg(test)]
    pub(crate) fn definition(&self, value: ValueId) -> Definition<'_> {
        let ValueDefinition { block, place, .. } = self.values[value.index()];
        let block = self.block(block);
        match place {
            Place::Phi(index) => Definition::Phi(&block.phis[index]),
            Place::Node(index) => Definition::Node(&block.nodes[index]),
        }
    }

    /// The blocks that head a loop, in block order.
    #[cfg(test)]
    pub(crate) fn loop_heads(&self) -> impl Iterator<Item = BlockId> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.loop_head)
            .map(|(index, _)| BlockId::of_index(index))
    }
}

/// How a frame stands at an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// It runs the instruction next, or again.
    Before,
    /// The callee of the instruction runs and will deliver to it.
    InSend,
}

/// Which registers `registers_at` answers.
#[derive(Clone, Copy)]
enum Asked<'asked> {
    /// Those of `GraphScope::dead`, and the registers of the inlined blocks
    /// whose stretches have ended, which `dead` leaves out since a stretch
    /// does not follow control flow
    /// (`r[vm.compiler.inlined-temporaries-fresh]`). A frame word `Nilled`
    /// holds beside these is one only a block
    /// reading the frame by reference may still read: the pre-pass keeps it
    /// where the frame made such a block, and where it drops it, nobody
    /// reads the word.
    Lost,
    /// Those the collector's pre-pass may drop, and so no fewer: in a frame
    /// that made no block naming its registers by reference, all it needs
    /// no more in that form, and the registers of the inlined blocks whose
    /// stretches have ended.
    Nilled,
    /// Those a frame needs no more where the scopes `retains` says, and no
    /// other, made a block naming its registers by reference, whichever
    /// blocks the compile eliminated: what a description lists the rest of,
    /// those a scope needs only if its run made one apart from every scope's.
    Unneeded {
        retains: &'asked dyn Fn(ScopeId) -> bool,
    },
}

/// The physical registers nothing needs any more before the instruction at
/// `program_counter` of `scope`, one of `scopes`: the scope's own there,
/// and every register past the highest it names, where no frame lies --
/// what a callee inlined there left, past the sender's own; for each scope
/// it is inlined into, that scope's own in the send it is inlined at,
/// among the registers below the slots the send lays it on, the rest being
/// the callee's; and the header words the exit writes of every inlined
/// scope of the chain, which no instruction reads.
///
/// An argument of an inlined scope is its sender's slot, one word, and so
/// dead only where neither needs it. A register whose value a live
/// eliminated block copied is not dead, whatever its home's instructions
/// still read: the exit makes the closure from it, and a block that runs
/// keeps every value it captured (`r[runtime.memory.variable-lifetime]`).
pub(crate) fn nilled_at(
    scopes: &[GraphScope],
    way: &SharingWay,
    place: (ScopeId, u32),
    standing: Standing,
) -> SortedRanges {
    registers_at(scopes, way, place, standing, Asked::Nilled)
}

/// The physical registers no description names where a frame of `scopes`
/// stands at the instruction at `program_counter` of `scope`: those it
/// needs no more whichever of its scopes made a block naming registers by
/// reference, where the run of the code decides it, and with those that did
/// where `way` does (`Graph::retention`). The
/// builder, the liveness and the descriptions ask this one function, so that
/// a register has a value wherever a description names it, and a value lives
/// no longer than something names or reads it
/// (`r[runtime.memory.variable-lifetime]`).
pub(crate) fn unnamed_at(
    scopes: &[GraphScope],
    way: &SharingWay,
    retention: &dyn Fn(ScopeId) -> Retention,
    (scope, program_counter): (ScopeId, u32),
    standing: Standing,
) -> SortedRanges {
    let unneeded = |retaining: Option<ScopeId>| {
        let retains = |id| retaining == Some(id) || matches!(retention(id), Retention::Made(_));
        let asked = Asked::Unneeded { retains: &retains };
        registers_at(scopes, way, (scope, program_counter), standing, asked)
    };
    let mut unnamed = unneeded(None);
    let mut next = Some(scope);
    while let Some(id) = next {
        if retention(id) == Retention::ByRun {
            unnamed = unnamed.within(&unneeded(Some(id)));
        }
        next = scopes[id.0 as usize].parent.map(|(sender, _)| sender);
    }
    unnamed
}

/// `lost_at`, `nilled_at` and `unneeded_at`.
fn registers_at(
    scopes: &[GraphScope],
    way: &SharingWay,
    (scope, program_counter): (ScopeId, u32),
    standing: Standing,
    asked: Asked<'_>,
) -> SortedRanges {
    // The chain, innermost first.
    let mut chain = vec![(scope, program_counter, standing)];
    while let Some((sender, call)) = scopes[chain[chain.len() - 1].0.0 as usize].parent {
        chain.push((sender, call, Standing::InSend));
    }
    // The eliminated blocks found live, and what their homes keep for them:
    // each may hold another in a register it copied.
    let mut live: Vec<EliminatedId> = Vec::new();
    loop {
        let mut found = chain_registers_at(scopes, &chain, asked, &live);
        let known = live.len();
        for ((id, program_counter, _), dead) in chain.iter().zip(found.each()) {
            let owner = &scopes[id.0 as usize];
            let held = (way.blocks_in(owner, *program_counter))
                .filter(|(register, _)| {
                    let physical = owner.offset.saturating_add(*register);
                    !leftovers::holds(dead, physical)
                })
                .map(|(_, block)| block);
            for block in owner.block.into_iter().chain(held) {
                if !live.contains(&block) {
                    live.push(block);
                }
            }
        }
        if live.len() > known {
            continue;
        }
        // Each scope's below the slots the next one in lies on.
        let mut limit = u16::MAX;
        for (index, (id, _, _)) in chain.iter().enumerate() {
            for range in found.of_mut(index) {
                range.end = range.end.min(limit);
            }
            limit = scopes[id.0 as usize].offset;
        }
        let mut registers = found.ranges;
        registers.push(scopes[scope.0 as usize].top()..u16::MAX);
        registers.extend(
            chain
                .iter()
                .flat_map(|(id, _, _)| scopes[id.0 as usize].exit_words()),
        );
        return SortedRanges::from_ranges(registers);
    }
}

/// What `chain_registers_at` found, in one allocation, since a compile asks
/// at every step and every point.
struct ChainRegisters {
    /// Each scope's registers, the outermost's first.
    ranges: Vec<Range<u16>>,
    /// Where each scope's begin, the outermost's first.
    starts: Vec<usize>,
}

impl ChainRegisters {
    /// Where those of the scope at `index` of the chain, innermost first,
    /// lie.
    fn span(&self, index: usize) -> Range<usize> {
        let position = self.starts.len() - 1 - index;
        let end = self.starts.get(position + 1);
        self.starts[position]..end.copied().unwrap_or(self.ranges.len())
    }

    /// Each scope's, in the chain's order.
    fn each(&self) -> impl Iterator<Item = &[Range<u16>]> {
        (0..self.starts.len()).map(|index| &self.ranges[self.span(index)])
    }

    fn of_mut(&mut self, index: usize) -> &mut [Range<u16>] {
        let span = self.span(index);
        &mut self.ranges[span]
    }
}

/// Each scope of `chain`'s own registers `asked` asks for, in the physical
/// numbering, the eliminated blocks of `live` being live: its arguments
/// among them only where its sender needs them no more either. A scope's
/// are ascending and disjoint.
fn chain_registers_at(
    scopes: &[GraphScope],
    chain: &[(ScopeId, u32, Standing)],
    asked: Asked<'_>,
    live: &[EliminatedId],
) -> ChainRegisters {
    let mut found = ChainRegisters {
        ranges: Vec::with_capacity(16),
        starts: Vec::with_capacity(chain.len()),
    };
    // From the outermost in, whose arguments no scope shares.
    for (id, program_counter, standing) in chain.iter().rev() {
        let owner = &scopes[id.0 as usize];
        let made = owner.makes.iter().filter(|made| live.contains(&made.block));
        let retains = made.clone().any(|made| made.retains);
        let sets = match (asked, &owner.nilled) {
            (Asked::Nilled, Some(nilled)) if !retains => nilled,
            (Asked::Unneeded { retains }, Some(nilled)) if !retains(*id) => nilled,
            _ => &owner.dead,
        };
        let mut own = Cow::Borrowed(match standing {
            Standing::Before => sets.before(*program_counter),
            Standing::InSend => sets.in_send(*program_counter),
        });
        if !owner.inlined_lifetimes.is_empty() {
            own = Cow::Owned(leftovers::with_ended_temporaries(
                own.into_owned(),
                &owner.inlined_lifetimes,
                *program_counter,
            ));
        }
        let mut kept: Vec<u16> = made.flat_map(|made| made.copied.iter().copied()).collect();
        if !kept.is_empty() {
            kept.sort_unstable();
            own = Cow::Owned(leftovers::ranges_without(&own, &kept));
        }
        let own = own.iter().map(|range| {
            range.start.saturating_add(owner.offset)..range.end.saturating_add(owner.offset)
        });
        let shared_end = owner.offset.saturating_add(owner.argument_count);
        let start = found.ranges.len();
        match found.starts.last().map(|sender| *sender..start) {
            None => found.ranges.extend(own),
            Some(sender) => {
                for range in own {
                    let shared = range.start..range.end.min(shared_end);
                    // The sender's that meet it alone, both ascending and
                    // disjoint: a crafted sender has thousands beside them.
                    let from = found.ranges[sender.clone()]
                        .partition_point(|other| other.end <= shared.start);
                    for position in sender.start + from..sender.end {
                        let other = found.ranges[position].clone();
                        if other.start >= shared.end {
                            break;
                        }
                        let both = shared.start.max(other.start)..shared.end.min(other.end);
                        if !both.is_empty() {
                            found.ranges.push(both);
                        }
                    }
                    let unshared = range.start.max(shared_end)..range.end;
                    if !unshared.is_empty() {
                        found.ranges.push(unshared);
                    }
                }
            }
        }
        found.starts.push(start);
    }
    found
}

#[cfg(test)]
mod tests {
    /// The arguments of an inlined callee are its sender's slots, dead only
    /// where neither needs them: what both say is joined within the ranges
    /// they hold, never their product, however many each has.
    // spec: image.untrusted
    #[test]
    fn a_callee_s_dead_arguments_are_joined_within_what_both_hold() {
        use std::sync::Arc;

        use super::{Asked, GraphScope, ScopeId, Standing, chain_registers_at};
        use crate::jit::optimizing::snapshot::DeadSets;

        /// One dead register in two below this in the sender, and in the
        /// callee one in two of its arguments, which lie on the upper half.
        const REGISTERS: u16 = 2_000;
        let striped = |until: u16| (0..until).step_by(2).map(|index| index..index + 1);
        let scope = |parent, offset, argument_count, dead: Vec<_>| GraphScope {
            parent,
            offset,
            argument_count,
            dead: Arc::new(DeadSets::of_each(&[dead])),
            ..GraphScope::alone(REGISTERS)
        };
        let half = REGISTERS / 2;
        let scopes = [
            scope(None, 0, 0, striped(REGISTERS).collect()),
            scope(
                Some((ScopeId::ROOT, 0)),
                half,
                half,
                striped(half).collect(),
            ),
        ];
        let found = chain_registers_at(
            &scopes,
            &[
                (ScopeId(1), 0, Standing::Before),
                (ScopeId::ROOT, 0, Standing::InSend),
            ],
            Asked::Lost,
            &[],
        );
        let shared: Vec<_> = striped(REGISTERS)
            .filter(|range| range.start >= half)
            .collect();
        let of_callee = found.each().next().expect("the callee's");
        assert_eq!(of_callee, shared, "both have them dead");
        // The sender's lie beside them, and a `Vec` doubles its room.
        assert!(
            found.ranges.capacity() <= usize::from(4 * REGISTERS),
            "room for {} ranges",
            found.ranges.capacity()
        );
    }

    /// A node stays the size the optimizer was measured at: every pass copies
    /// nodes, and the 24 bytes of one `Vec` more in each cost it 2 to 3% of
    /// its time. A block holds its step starts as
    /// one pointer (`StepStarts`), which only a graph with a `Float64`
    /// fills.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_node_stays_the_size_the_optimizer_was_measured_at() {
        assert_eq!(std::mem::size_of::<super::Node>(), 80);
        assert_eq!(std::mem::size_of::<super::Block>(), 152);
    }
}
