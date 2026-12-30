//! A stopped run's stack as the agent reads it (`docs/design/debugger.md`,
//! "Reading the stack at a stop"): the run's frames, innermost first --
//! the activations on the activation stack, then the senders suspended
//! into their frame objects -- each named for what it runs and, through
//! its body's metadata, placed in its module's current text; and a frame's
//! variables: `self` and its named variables over its whole lexical chain
//! (decisions 10 and 13), or, for a body with no metadata, its arguments
//! and the registers the leftover analysis says hold what the frame wrote.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::{Rc, Weak};

use super::metadata::again::{BodyOrigin, Member, module_is_shipped, module_name, qualified_name};
use super::metadata::{BodyMetadata, Cache, VariableEntry, VariablePlace, VectorHolder};
use super::remote::{
    Event, FrameDescription, FrameKind, FrameLocation, SendLocation, Variable, VariableValue,
};
use super::stepping::RecordedCall;
use super::values::StopValues;
use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CompiledCode, HEADER_REGISTERS};
use crate::hash::{IdentityBuildHasher, IdentityMap};
use crate::heap::walk::{
    ActivatedFor, MadeIn, PhysicalFrame, RunningScope, Scope, ScopeCursor, StackPosition,
};
use crate::heap::{ActivationReference, ClassReference, FrameReference, Heap};
use crate::interpreter::Mutator;
use crate::interpreter::instantiate::{InitializerBody, initializer_name};
use crate::jit::held;
use crate::mixin::{MethodEntry, Mixin};
use crate::{Root, Symbol, Value};
use ns_syntax::Span;

/// One frame of the stopped run, as the stop keeps it between commands.
#[cfg_attr(test, derive(Clone))]
pub(crate) enum StackFrame {
    /// A scope on the activation stack, which nothing pushes or pops while
    /// the program is stopped.
    Running(RunningScope),
    /// An activation suspended into its frame object, held as a `Root`
    /// so that the stop names it across commands whatever the frame
    /// object's handle.
    Suspended(Root),
}

impl StackFrame {
    /// The frame `activation` is.
    pub(crate) fn running(activation: ActivationReference) -> StackFrame {
        StackFrame::Running(RunningScope::of_activation(activation))
    }

    /// The frame `cursor` stands at, kept for a stop.
    pub(crate) fn of_scope<'gc>(heap: &Heap<'gc>, cursor: ScopeCursor<'gc>) -> StackFrame {
        match cursor.named() {
            Ok(running) => StackFrame::Running(running),
            Err(frame) => {
                StackFrame::Suspended(heap.stash(Value::object(heap.frame_object(frame))))
            }
        }
    }

    /// The frame as one command reads it, which found it (`found`) or walked
    /// to it.
    pub(crate) fn read<'gc>(&self, heap: &Heap<'gc>) -> ScopeCursor<'gc> {
        match self {
            StackFrame::Running(running) => ScopeCursor::running(heap, *running),
            StackFrame::Suspended(root) => {
                let Some(frame) = heap
                    .fetch(root)
                    .as_object()
                    .and_then(|object| heap.object_frame(object))
                else {
                    unreachable!("internal: the stop holds a suspended frame's frame object")
                };
                ScopeCursor::in_object(frame)
            }
        }
    }

    /// `read` of a frame named earlier, which is read again where it stands in
    /// machine code: a collection since forgot what was read of it.
    pub(crate) fn found<'gc>(&self, mutator: &mut Mutator<'gc>) -> ScopeCursor<'gc> {
        if let StackFrame::Running(running) = self {
            held::make_readable(mutator, running.frame(), false);
        }
        self.read(&mutator.heap)
    }
}

/// The frames of the run a stop stands in, innermost first, down to its base,
/// each walked to when a command first asks for one as far down
/// (`docs/design/debugger.md`, "Reading the stack at a stop"): a stop reads as
/// many as it is asked for, however many stand.
///
/// The activations on the activation stack are walked from the top down to the
/// run's floor (`ScopeCursor::lies_above`): the activations below belong to the
/// host's sends that started this run, which the stop does not show. An
/// activation whose sender is suspended -- the stress mode `SUSPEND_FRAMES`
/// suspends every activation of the run into its frame object and resumes the
/// top one -- returns to that frame rather than to the one below it, and the
/// walk goes on through the senders the suspended frames name
/// (`ScopeCursor::sender`) until one names none. That chain stays within
/// the run: only the run's own safepoint suspends, only its activations
/// at its floor or above, and the lowest of them names no sender, since it
/// returns below the floor.
///
/// The outermost position as the floor walks every run's frames: an
/// activation whose sender is suspended was resumed above the activations
/// below the suspending run's floor, so the walk goes on from the one below
/// it once the suspended chain ends -- below the floor of a stop, which
/// ends the walk there.
pub(crate) struct RunFrames {
    floor: StackPosition,
    /// Those walked to so far, whose names stay theirs while the program is
    /// stopped, since nothing pushes or pops.
    known: Vec<StackFrame>,
    /// The index of the last of `known` that lies on the stack.
    lowest: Option<usize>,
    /// Whether `known` holds them all.
    ended: bool,
}

impl RunFrames {
    /// Those of the run whose base lies at `floor`.
    pub(crate) fn above(floor: StackPosition) -> RunFrames {
        RunFrames {
            floor,
            known: Vec::new(),
            lowest: None,
            ended: false,
        }
    }

    /// `frame` alone, for a test.
    #[cfg(test)]
    pub(crate) fn only(frame: StackFrame) -> RunFrames {
        RunFrames {
            floor: StackPosition::OUTERMOST,
            known: vec![frame],
            lowest: Some(0),
            ended: true,
        }
    }

    /// The frame at `index`, read where it stands; `None` past the last.
    pub(crate) fn get(&mut self, mutator: &mut Mutator<'_>, index: usize) -> Option<&StackFrame> {
        self.walk_to(mutator, index);
        let frame = self.known.get(index)?;
        frame.found(mutator);
        Some(frame)
    }

    /// Walks on until the frame at `index` is known, or none is left.
    fn walk_to(&mut self, mutator: &mut Mutator<'_>, index: usize) {
        while self.known.len() <= index && !self.ended {
            match self.next(mutator) {
                Some(scope) => {
                    if scope.name().is_some() {
                        self.lowest = Some(self.known.len());
                    }
                    self.known.push(StackFrame::of_scope(&mutator.heap, scope));
                }
                None => self.ended = true,
            }
        }
        #[cfg(debug_assertions)]
        if self.ended && self.floor != StackPosition::OUTERMOST {
            let counted = counted_frames(mutator);
            assert!(
                counted.is_none_or(|counted| counted == self.known.len()),
                "internal: {counted:?} frames are counted of a run of {}",
                self.known.len()
            );
        }
    }

    /// The frame below the last of `known`.
    fn next<'gc>(&self, mutator: &mut Mutator<'gc>) -> Option<ScopeCursor<'gc>> {
        let below = match (self.known.last(), self.lowest) {
            (Some(last), Some(lowest)) => {
                let last = last.found(mutator);
                if let Some(sender) = held::sender(mutator, last)
                    && let Scope::Suspended(frame) = sender.scope()
                {
                    debug_assert!(
                        mutator.heap.frame_is_suspended(frame),
                        "internal: a suspended activation's sender is suspended until it \
                         returns to it"
                    );
                    return Some(sender);
                }
                let lowest = self.known[lowest].found(mutator);
                held::make_sender_readable(mutator, lowest);
                lowest.below(&mutator.heap)
            }
            _ => ScopeCursor::innermost(&mutator.heap),
        };
        below.filter(|scope| scope.lies_above(&mutator.heap, self.floor))
    }

    /// How many there are.
    pub(crate) fn count(&mut self, mutator: &mut Mutator<'_>) -> usize {
        if !self.ended {
            if let Some(counted) = counted_frames(mutator) {
                return counted;
            }
            self.walk_to(mutator, usize::MAX);
        }
        self.known.len()
    }

    /// Whether the frames known so far still have their names once an
    /// evaluation ran, whose begin found the stop at `stood`: a frame that was
    /// suspended or made the interpreter's meanwhile has another, and those
    /// below it with it. Only the frames next to the interpreter's topmost are
    /// ever made its own, so that the first stretch that stands says it of all.
    pub(crate) fn stand_as(&self, mutator: &Mutator<'_>, stood: StoppedAt) -> bool {
        mutator.heap.suspension_count() == 0 && StoppedAt::now(mutator) == stood
    }
}

/// Where the program stands stopped: its topmost frame, and the compiled frames
/// that stand below frames of the interpreter's.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoppedAt {
    top: Option<RunningScope>,
    held: Option<(usize, PhysicalFrame)>,
}

impl StoppedAt {
    pub(crate) fn now(mutator: &Mutator<'_>) -> StoppedAt {
        StoppedAt {
            top: ScopeCursor::innermost(&mutator.heap).and_then(ScopeCursor::name),
            held: held::innermost_held(mutator),
        }
    }
}

/// How many frames the innermost run has, by the count of the depth limit, which
/// each push raises and each return lowers wherever it is made: `None` where that
/// is not their number, while an activation the limit does not count may run
/// (`Heap::note_uncounted`), or one is suspended, which may be no frame of this
/// run.
fn counted_frames(mutator: &Mutator<'_>) -> Option<usize> {
    let heap = &mutator.heap;
    let below = mutator.breakpoints.depth_below_run();
    (!heap.may_hold_uncounted() && heap.suspension_count() == 0)
        .then(|| heap.counted_depth() - below)
}

/// The instance of every initializer activation of the stack, innermost
/// first, an instance whose initializer runs at several levels once for
/// each, read by the walk `RunFrames` makes of every run: the
/// instances whose construction is still running. An initializer
/// activation stays on the stack until its factory's `CompleteInstance`
/// is the next instruction, so no factory runs for an instance without one
/// of them naming it. Read by an install, which marks such an instance
/// under construction when its class becomes a value
/// (`r[runtime.install]`); the handles are not kept past the commit that
/// asks.
pub(crate) fn constructions_running<'gc>(
    mutator: &mut Mutator<'gc>,
) -> Vec<crate::heap::ObjectReference<'gc>> {
    let mut frames = RunFrames::above(StackPosition::OUTERMOST);
    let mut constructed = Vec::new();
    let mut index = 0;
    while let Some(frame) = frames.get(mutator, index) {
        let heap = &mutator.heap;
        let frame = frame.read(heap);
        if let ActivatedFor::Initializer(..) = frame.activated_for(heap) {
            constructed.extend(frame.receiver(heap).as_object());
        }
        index += 1;
    }
    constructed
}

/// `body_of` for a running activation: what a step floods
/// (`stepping.rs`).
pub(crate) fn running_body(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
) -> (
    Rc<CompiledCode>,
    Option<BodyOrigin>,
    Option<Rc<BodyMetadata>>,
) {
    body_of(mutator, &StackFrame::running(activation))
}

/// The body `frame` runs, which declaration it belongs to, and its
/// metadata, compiled again on the first ask (`Cache::metadata`). The
/// metadata is looked up before anything else is read off the frame, so
/// that no handle is held across the compilation.
fn body_of<'gc>(
    mutator: &mut Mutator<'gc>,
    frame: &StackFrame,
) -> (
    Rc<CompiledCode>,
    Option<BodyOrigin>,
    Option<Rc<BodyMetadata>>,
) {
    let (code, origin) = {
        let heap = &mutator.heap;
        let frame = frame.read(heap);
        let code = frame.code(heap);
        let origin = origin_of(heap, &mutator.debug_metadata.members, frame, &code);
        (code, origin)
    };
    let metadata = origin
        .as_ref()
        .and_then(|origin| Cache::metadata(mutator, &code, origin));
    (code, origin, metadata)
}

/// `body_of` for any frame of the stop: what an evaluation compiles in
/// (`evaluation::compile`).
pub(crate) fn body(
    mutator: &mut Mutator<'_>,
    frame: &StackFrame,
) -> (
    Rc<CompiledCode>,
    Option<BodyOrigin>,
    Option<Rc<BodyMetadata>>,
) {
    body_of(mutator, frame)
}

/// What a stop names a frame's body by: its declaration, its metadata,
/// its name as the stack trace gives it and whether it is shipped.
pub(crate) struct NamedBody {
    origin: Option<BodyOrigin>,
    metadata: Option<Rc<BodyMetadata>>,
    name: String,
    shipped: bool,
}

/// What decides a frame's `NamedBody` while the program stands stopped:
/// its body's address, its kind and its current class -- what `origin_of`
/// and `name_of` read off the frame -- each class by its identity key,
/// which no object changes while a stop serves its commands
/// (`StopValues::class_names`).
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct BodyKey {
    code: usize,
    kind: KindKey,
    current_class: Option<usize>,
}

/// An `ActivatedFor` as a `BodyKey` holds it.
#[derive(PartialEq, Eq, Hash)]
enum KindKey {
    Method(Symbol),
    Block,
    TopLevel,
    Initializer(usize, InitializerBody),
    SuperclassClause(usize),
    Factory(usize),
}

/// The key of `frame`, which runs `code`.
fn body_key<'gc>(heap: &Heap<'gc>, frame: ScopeCursor<'gc>, code: &Rc<CompiledCode>) -> BodyKey {
    let class_key = |class: ClassReference<'gc>| heap.object_identity_key(class);
    let kind = match frame.activated_for(heap) {
        ActivatedFor::Method(selector) => KindKey::Method(selector),
        ActivatedFor::Block => KindKey::Block,
        ActivatedFor::TopLevel => KindKey::TopLevel,
        ActivatedFor::Initializer(level, body) => KindKey::Initializer(class_key(level), body),
        ActivatedFor::SuperclassClause(declaring) => {
            KindKey::SuperclassClause(class_key(declaring))
        }
        ActivatedFor::Factory(class) => KindKey::Factory(class_key(class)),
    };
    BodyKey {
        code: Rc::as_ptr(code).addr(),
        kind,
        current_class: frame.current_class(heap).map(class_key),
    }
}

/// `body_of` of `stack_frame`, with its name and whether it is shipped,
/// named once per `BodyKey` while the stop's names stand (`values`).
fn named_body(
    mutator: &mut Mutator<'_>,
    stack_frame: &StackFrame,
    values: &mut StopValues,
) -> (Rc<CompiledCode>, Rc<NamedBody>) {
    let (code, key) = {
        let heap = &mutator.heap;
        let frame = stack_frame.read(heap);
        let code = frame.code(heap);
        let key = body_key(heap, frame, &code);
        (code, key)
    };
    if let Some(named) = values.named_body(&key) {
        return (code, named);
    }
    let (code, origin, metadata) = body_of(mutator, stack_frame);
    let name = name_of(mutator, stack_frame.read(&mutator.heap), origin.as_ref());
    let shipped = origin_is_shipped(mutator, origin.as_ref());
    let named = Rc::new(NamedBody {
        origin,
        metadata,
        name,
        shipped,
    });
    values.remember_body(key, &code, Rc::clone(&named));
    (code, named)
}

/// The frame object of `frame`: a running activation's, reified for it,
/// or the one a suspended activation lives in.
pub(crate) fn reified<'gc>(mutator: &mut Mutator<'gc>, frame: &StackFrame) -> FrameReference<'gc> {
    let scope = frame.found(mutator);
    held::reified(mutator, scope)
}

/// Which declaration's member `frame` runs (`origin_of`), read without
/// its metadata: what a step filter decides by (`stepping::is_filtered`).
pub(crate) fn origin(mutator: &Mutator<'_>, frame: &StackFrame) -> Option<BodyOrigin> {
    let heap = &mutator.heap;
    let frame = frame.read(heap);
    let code = frame.code(heap);
    origin_of(heap, &mutator.debug_metadata.members, frame, &code)
}

/// Whether `frame` runs a body of a shipped module: a frame the client
/// folds away, whose values are withheld (`docs/design/debugger.md`,
/// "Marking objects", "Folding the shipped frames"), in which nothing is
/// evaluated, restarted or forced to return -- decided as the step
/// filter decides it (`stepping::decide_filtered`).
pub(crate) fn is_shipped(mutator: &Mutator<'_>, frame: &StackFrame) -> bool {
    origin_is_shipped(mutator, origin(mutator, frame).as_ref())
}

/// Whether a body of the declaration `origin` names belongs to a shipped
/// module; `None`, a top-level frame's, belongs to none.
pub(crate) fn origin_is_shipped(mutator: &Mutator<'_>, origin: Option<&BodyOrigin>) -> bool {
    origin
        .and_then(|origin| module_is_shipped(mutator, &origin.mixin))
        .unwrap_or(false)
}

/// Whether `frame` is a block's activation.
pub(crate) fn is_block(heap: &Heap<'_>, frame: &StackFrame) -> bool {
    frame.read(heap).runs_a_block(heap)
}

/// Whether `frame` is a factory's activation, the stack trace's
/// `FrameKind::Factory`: decided by the frame's kind, which every factory
/// frame has, with metadata or without it.
pub(crate) fn is_factory(heap: &Heap<'_>, frame: &StackFrame) -> bool {
    matches!(
        frame.read(heap).activated_for(heap),
        ActivatedFor::Factory(_)
    )
}

/// Whether `frame` is an initializer's activation, which answers its
/// instance whatever ends it.
pub(crate) fn is_initializer(heap: &Heap<'_>, frame: &StackFrame) -> bool {
    matches!(
        frame.read(heap).activated_for(heap),
        ActivatedFor::Initializer(..)
    )
}

/// The body `frame` runs.
pub(crate) fn code(heap: &Heap<'_>, frame: &StackFrame) -> Rc<CompiledCode> {
    frame.read(heap).code(heap)
}

/// The program counter `frame` stores: the instruction it goes on from.
pub(crate) fn program_counter(heap: &Heap<'_>, frame: &StackFrame) -> u32 {
    frame.read(heap).program_counter(heap)
}

/// The frame `hops` closures' captured frames out from a stopped frame,
/// as `Reader::outer` reaches it.
pub(crate) struct OuterFrame {
    /// Its body.
    code: Rc<CompiledCode>,
    /// The body's metadata, `None` where it has none.
    metadata: Option<Rc<BodyMetadata>>,
    /// The program counter it stands at while its activation runs or is
    /// suspended; `None` once it returned.
    program_counter: Option<u32>,
    /// Whether a stop restarted it (`unwinding::RestartedFrames`): its
    /// activation began again, so where it stands says nothing of the
    /// evaluation a block it made before the restart was made in.
    restarted: bool,
    /// Its entries of inlined blocks' temporaries, by block and name, listed
    /// at the first ask (`OuterFrame::temporary`).
    temporaries: OnceCell<HashMap<(Span, Symbol), Vec<VariableEntry>>>,
}

impl OuterFrame {
    /// Whether a block may already hold a copy of the local the frame's
    /// body keeps in `register`: one of the `MakeClosure`s its entry names
    /// may have run before the frame's program counter, or, once the frame
    /// returned, any of them. A register its table names no local of is
    /// answered as copied, as is every register of a body without
    /// metadata: nothing says otherwise.
    pub(crate) fn may_have_copied(&self, register: u16) -> bool {
        let Some(metadata) = &self.metadata else {
            return true;
        };
        let Some(entry) = metadata
            .variables
            .iter()
            .find(|entry| entry.depth == 0 && entry.place == VariablePlace::Register(register))
        else {
            return true;
        };
        !entry.copied_by.is_empty()
            && self.program_counter.is_none_or(|program_counter| {
                crate::bytecode::may_have_run(&self.code, &entry.copied_by, program_counter)
            })
    }

    /// Where the frame keeps the temporary `name` of the inlined block
    /// `block` for the evaluation a closure it made there was made in.
    ///
    /// A frame that lowers the block holds it in its own register or vector,
    /// which hold whichever evaluation runs now: it answers only while it
    /// runs, stands in the block and evaluates it at most once per
    /// activation, so that this evaluation is that one, and never for a
    /// frame a stop restarted, which may stand in a later evaluation. One
    /// that was handed the temporary has that evaluation's.
    fn temporary(&self, block: Span, name: Symbol) -> Temporary {
        let Some(metadata) = &self.metadata else {
            return Temporary::Gone;
        };
        let temporaries = self.temporaries.get_or_init(|| {
            let mut temporaries: HashMap<_, Vec<VariableEntry>> = HashMap::new();
            let enclosing = metadata.enclosing.list();
            for entry in metadata.variables.iter().cloned().chain(enclosing) {
                if let Some(block) = entry.block {
                    temporaries
                        .entry((block, entry.name))
                        .or_default()
                        .push(entry);
                }
            }
            temporaries
        });
        let entries = temporaries.get(&(block, name));
        let entries = entries.map_or(&[][..], Vec::as_slice);
        let Some(first) = entries.first() else {
            return Temporary::Gone;
        };
        if first.depth > 0 {
            return match first.place {
                VariablePlace::Maker => Temporary::FurtherOut,
                _ => Temporary::Held(first.clone()),
            };
        }
        let Some(program_counter) = self.program_counter.filter(|_| !self.restarted) else {
            return Temporary::Gone;
        };
        // A split block's temporary has an entry a copy.
        entries
            .iter()
            .find(|entry| entry.once && entry.in_scope_at(program_counter))
            .map_or(Temporary::Gone, |entry| Temporary::Held(entry.clone()))
    }
}

/// What a frame knows of an inlined block's temporary
/// (`OuterFrame::temporary`).
enum Temporary {
    /// Its own entry says where it is.
    Held(VariableEntry),
    /// The frame that made it knows.
    FurtherOut,
    /// Nothing holds the evaluation asked for any more.
    Gone,
}

/// The frames a stopped frame's closure was made in: the closure's captured
/// frame, that frame's closure's, and so on (`held::makers`).
struct Makers<'frame> {
    stack_frame: &'frame StackFrame,
    /// Whether each of them, the nearest first, runs a fallback closure's
    /// body, which no step outward counts.
    stand_in: Vec<bool>,
    /// Those read so far, by how many captured frames out each is.
    read: HashMap<u16, Option<OuterFrame>>,
}

impl<'frame> Makers<'frame> {
    fn of_frame(mutator: &mut Mutator<'_>, stack_frame: &'frame StackFrame) -> Makers<'frame> {
        let scope = stack_frame.read(&mutator.heap);
        let stand_in = held::makers(mutator, scope)
            .into_iter()
            .map_while(|maker| Some(maker.code(&mutator.heap)?.stands_in()))
            .collect();
        Makers {
            stack_frame,
            stand_in,
            read: HashMap::new(),
        }
    }

    /// How many captured frames out the frame lies that is `steps` steps
    /// outward of the one `from` captured frames out; `None` where there
    /// are fewer.
    fn captured_frames(&self, from: u16, steps: u16) -> Option<u16> {
        if steps == 0 {
            return Some(from);
        }
        self.stand_in
            .iter()
            .zip(1..=u16::MAX)
            .skip(usize::from(from))
            .filter(|(stands_in, _)| !**stands_in)
            .map(|(_, hops)| hops)
            .nth(usize::from(steps) - 1)
    }

    /// `entry` as this stop finds it, an entry of the frame `from` captured
    /// frames out: its depth and its place counted in captured frames of the
    /// stopped frame. `Nowhere` where a frame of the way is missing.
    fn found_from(&self, from: u16, entry: VariableEntry) -> VariableEntry {
        let reach = |steps, register| {
            self.captured_frames(from, steps)
                .map(|hops| VariablePlace::Outer { hops, register })
        };
        let place = match entry.place {
            VariablePlace::Register(register) if from == 0 => {
                Some(VariablePlace::Register(register))
            }
            VariablePlace::Register(register) => reach(0, register),
            VariablePlace::Outer { hops, register } => reach(hops, register),
            VariablePlace::Vector { vector, slot } => {
                let vector = match vector {
                    VectorHolder::Register(register) if from == 0 => {
                        Some(VectorHolder::Register(register))
                    }
                    VectorHolder::Register(register) => Some(VectorHolder::Outer {
                        hops: from,
                        register,
                    }),
                    VectorHolder::Outer { hops, register } => self
                        .captured_frames(from, hops)
                        .map(|hops| VectorHolder::Outer { hops, register }),
                };
                vector.map(|vector| VariablePlace::Vector { vector, slot })
            }
            VariablePlace::Maker | VariablePlace::Nowhere => None,
        };
        let depth = self.captured_frames(from, entry.depth);
        VariableEntry {
            depth: depth.unwrap_or(entry.depth),
            place: place
                .filter(|_| depth.is_some())
                .unwrap_or(VariablePlace::Nowhere),
            ..entry
        }
    }

    /// `entry`, one of the stopped frame's own table, as this stop finds it
    /// (`found_from`); a temporary the frame was not handed is looked for in
    /// the frames its closure was made in, outward to the first that lowers
    /// its block or was handed it.
    fn found(&mut self, mutator: &mut Mutator<'_>, entry: VariableEntry) -> VariableEntry {
        let (VariablePlace::Maker, Some(block)) = (entry.place, entry.block) else {
            return self.found_from(0, entry);
        };
        for hops in (1..=u16::MAX).take(self.stand_in.len()) {
            let stack_frame = self.stack_frame;
            let maker = self
                .read
                .entry(hops)
                .or_insert_with(|| outer_frame(mutator, stack_frame, hops));
            let held = maker
                .as_ref()
                .map_or(Temporary::Gone, |maker| maker.temporary(block, entry.name));
            match held {
                Temporary::Held(held) => {
                    let VariableEntry { depth, place, .. } = self.found_from(hops, held);
                    return VariableEntry {
                        depth,
                        place,
                        ..entry
                    };
                }
                Temporary::FurtherOut => {}
                Temporary::Gone => break,
            }
        }
        VariableEntry {
            place: VariablePlace::Nowhere,
            ..entry
        }
    }
}

/// The variables of `metadata`, the body `stack_frame` runs, the frame
/// shows where it stands: those in scope at its program counter
/// (`BodyMetadata::variables_at`), in the table's order, each with its depth
/// and its place counted in closures' captured frames out from this frame.
/// The table counts steps outward, which pass over the bodies of fallback
/// closures; a stop knows which of them the frame's closure was made in, and
/// so where a temporary of an inlined block is which the body was not handed
/// (`VariablePlace::Maker`): one found nowhere is `Nowhere`, shown as not
/// available, and claims its name. The scopes it was made in keep a record where
/// they stand, so that the next stop's variables, and an evaluation's, find them
/// without the frames between.
pub(crate) fn shown_variables(
    mutator: &mut Mutator<'_>,
    stack_frame: &StackFrame,
    metadata: &BodyMetadata,
) -> Vec<VariableEntry> {
    let scope = stack_frame.found(mutator);
    held::keep_makers_found(mutator, scope);
    let program_counter = program_counter(&mutator.heap, stack_frame);
    let mut makers = Makers::of_frame(mutator, stack_frame);
    metadata
        .variables_at(program_counter)
        .into_iter()
        .map(|entry| makers.found(mutator, entry))
        .collect()
}

/// The frame `hops` closures' captured frames out from `frame` (`hops`
/// above 0), its body's metadata compiled again on the first ask; `None`
/// where a hop finds no captured frame or the frame names no body.
pub(crate) fn outer_frame(
    mutator: &mut Mutator<'_>,
    frame: &StackFrame,
    hops: u16,
) -> Option<OuterFrame> {
    let (code, origin, program_counter, restarted) = {
        let scope = frame.read(&mutator.heap);
        let makers = held::makers(mutator, scope);
        let maker = *makers.get(usize::from(hops).checked_sub(1)?)?;
        let heap = &mutator.heap;
        let code = maker.code(heap)?;
        let scope = maker.scope();
        let restarted = (scope.object(heap))
            .is_some_and(|object| mutator.breakpoints.restarted.holds(heap, object));
        let program_counter = maker.running().map(|scope| scope.program_counter(heap));
        let origin = origin_of(heap, &mutator.debug_metadata.members, scope, &code);
        (code, origin, program_counter, restarted)
    };
    let metadata = origin
        .as_ref()
        .and_then(|origin| Cache::metadata(mutator, &code, origin));
    Some(OuterFrame {
        code,
        metadata,
        program_counter,
        restarted,
        temporaries: OnceCell::new(),
    })
}

/// The descriptions of `count` of the run's `frames`, innermost first, from the
/// `start`th, every frame whose index `hidden` holds hidden, the innermost
/// placed at its declaration's header when the stop is its header stop,
/// `at_header` (decision 12).
pub(crate) fn stack_trace(
    mutator: &mut Mutator<'_>,
    frames: &mut RunFrames,
    (start, count): (usize, usize),
    hidden: Range<usize>,
    at_header: bool,
    values: &mut StopValues,
) -> Vec<FrameDescription> {
    let mut descriptions = Vec::new();
    for index in start..start.saturating_add(count) {
        let Some(stack_frame) = frames.get(mutator, index) else {
            break;
        };
        let (code, named) = named_body(mutator, stack_frame, values);
        let heap = &mutator.heap;
        let frame = stack_frame.read(heap);
        let kind = frame.activated_for(heap);
        let program_counter = frame.program_counter(heap) as usize;
        let location = named
            .origin
            .as_ref()
            .zip(named.metadata.as_deref())
            .and_then(|(origin, metadata)| {
                // A frame below the top waits on the send at its program
                // counter; the top one stands wherever the stretch left it.
                let waiting = index > 0;
                let header = (at_header && index == 0)
                    .then_some(metadata.header_pattern)
                    .flatten();
                let standing = Standing {
                    program_counter,
                    waiting,
                    header,
                };
                location(mutator, origin, metadata, &code, standing)
            });
        let shipped = named.shipped;
        let kind = frame_kind(kind, named.origin.as_ref());
        let receiver = held::receiver(mutator, frame);
        let receiver = values.describe(mutator, receiver, shipped);
        descriptions.push(FrameDescription {
            kind,
            name: named.name.clone(),
            program_counter,
            source: code.source,
            location,
            receiver,
            hidden: hidden.contains(&index),
            shipped,
        });
    }
    descriptions
}

/// The name of `frame`, which belongs to the declaration `origin` names,
/// as the stack trace names it (`frame_name`).
fn name_of<'gc>(
    mutator: &Mutator<'gc>,
    frame: ScopeCursor<'gc>,
    origin: Option<&BodyOrigin>,
) -> String {
    let heap = &mutator.heap;
    let owner = origin.and_then(|origin| qualified_name(mutator, &origin.mixin));
    frame_name(
        heap,
        frame.activated_for(heap),
        origin,
        owner,
        frame.current_class(heap),
    )
}

/// The code of `stack_frame`, a frame of the stack trace
/// (`Command::FrameCode`): its body named as the stack trace names the
/// frame, its bytecode marked at the program counter the frame stands at,
/// and, for a running frame stopped in machine code, the listing of the
/// code a return to it resumes (`jit::frame_code_listing`). A suspended
/// frame goes on interpreted whenever it is resumed: its suspension keeps
/// no compiled bit.
pub(crate) fn frame_code<'gc>(mutator: &Mutator<'gc>, stack_frame: &StackFrame) -> Event {
    let heap = &mutator.heap;
    let read = stack_frame.read(heap);
    let named = |scope: ScopeCursor<'gc>| {
        let origin = origin_of(
            heap,
            &mutator.debug_metadata.members,
            scope,
            &scope.code(heap),
        );
        name_of(mutator, scope, origin.as_ref())
    };
    let body = named(read);
    let program_counter = Some(program_counter(heap, stack_frame));
    let bytecode = crate::bytecode::disassemble_marked(&read.code(heap), &body, program_counter);
    let machine = crate::jit::frame_code_listing(mutator, read, &body, named).map(Box::new);
    Event::FrameCode {
        body,
        bytecode,
        machine,
    }
}

/// What a frame of `kind`, whose body belongs to `origin`, runs, a method by
/// the selector its name takes (`frame_name`).
fn frame_kind(kind: ActivatedFor<'_>, origin: Option<&BodyOrigin>) -> FrameKind {
    match kind {
        ActivatedFor::Method(sent) => FrameKind::Method {
            selector: named_selector(sent, origin).to_string(),
        },
        ActivatedFor::Block => FrameKind::Block,
        ActivatedFor::Initializer(..) => FrameKind::Initializer,
        ActivatedFor::SuperclassClause(_) => FrameKind::SuperclassClause,
        ActivatedFor::Factory(_) => FrameKind::Factory,
        ActivatedFor::TopLevel => FrameKind::TopLevel,
    }
}

/// The selector a method's frame sent `sent` is named by: its origin's
/// (`method_running`), or `sent` where it has none.
fn named_selector(sent: Symbol, origin: Option<&BodyOrigin>) -> Symbol {
    match origin.map(|origin| &origin.member) {
        Some(Member::Method(selector)) => *selector,
        _ => sent,
    }
}

/// Which declaration's member `frame`, running `code`, belongs to: a
/// method's is its current class's mixin's, an initializer's the mixin
/// that carries the body (`Heap::initializer_mixin`), a superclass
/// clause's the nested declaration it is the clause of, a factory's its
/// class's declaration, and a block's that of the body whose family holds
/// it. Each is the version whose member holds the frame's body
/// (`running_version`): an install re-applies every class object of the
/// declaration it edits over the new version and rebuilds every body of
/// it, so a frame still running a body of the old version names the
/// current version through its class, and only the body tells the two
/// apart. `None` for a top-level frame, and for a block no body of its
/// class's level creates.
fn origin_of<'gc>(
    heap: &Heap<'gc>,
    members: &MemberIndexes,
    frame: ScopeCursor<'gc>,
    code: &Rc<CompiledCode>,
) -> Option<BodyOrigin> {
    let level_mixin = |class: ClassReference<'gc>| {
        heap.class_application(class)
            .map(|application| Rc::clone(&application.mixin))
    };
    // A body-less declaration's class object is the level its last clause
    // adds, whose application carries the applied mixin: its factory and
    // its full initializer are the declaration's.
    let declaration = |class: ClassReference<'gc>| {
        heap.class_body_less_declaration(class)
            .cloned()
            .or_else(|| level_mixin(class))
    };
    match frame.activated_for(heap) {
        ActivatedFor::Method(selector) => {
            let (mixin, selector) =
                method_running(heap, members, frame.current_class(heap)?, selector, code)?;
            Some(BodyOrigin {
                mixin,
                member: Member::Method(selector),
            })
        }
        ActivatedFor::Initializer(level, body) => {
            let current = heap.initializer_mixin(level, body)?;
            let mixin = running_version(heap, &current, |version| {
                body.code_of(version)
                    .is_some_and(|initializer| Rc::ptr_eq(&initializer, code))
            })
            .unwrap_or(current);
            Some(BodyOrigin {
                mixin,
                member: Member::Initializer(body),
            })
        }
        ActivatedFor::SuperclassClause(declaring) => {
            let mut index = 0;
            let mixin = heap
                .nested_mixins(&level_mixin(declaring)?)
                .into_iter()
                .find_map(|nested| {
                    running_version(heap, &nested, |version| {
                        match version
                            .clause_codes
                            .iter()
                            .position(|clause| Rc::ptr_eq(clause, code))
                        {
                            Some(found) => {
                                index = found;
                                true
                            }
                            None => false,
                        }
                    })
                })?;
            Some(BodyOrigin {
                mixin,
                member: Member::Clause(index),
            })
        }
        ActivatedFor::Factory(class) => Some(BodyOrigin {
            mixin: declaration(class)?,
            member: Member::Factory,
        }),
        ActivatedFor::Block => {
            let class = frame.current_class(heap)?;
            let body_less = heap.class_body_less_declaration(class).cloned();
            body_less
                .into_iter()
                .chain(level_mixin(class))
                .find_map(|current| {
                    let mut member = None;
                    let mixin = running_version(heap, &current, |version| {
                        member = members.member_holding(version, code);
                        member.is_some()
                    })?;
                    Some(BodyOrigin {
                        mixin,
                        member: member?,
                    })
                })
                .or_else(|| clause_block_origin(heap, members, &level_mixin(class)?, code))
        }
        ActivatedFor::TopLevel => None,
    }
}

/// The method an activation on the level `class`, sent `sent`, runs the body
/// `code` of: the version of the level's mixin that holds it
/// (`running_version`) and the selector every name of the frame takes, the
/// one its blocks are named by (`MemberIndexes::member_holding`). That is
/// `sent` but where an image names one body by several selectors: a frame
/// object names the method the body was registered with, not the send, so only
/// an order of the selectors names a frame alike running and suspended. The
/// current version and `sent` where no version holds the body so. `None` for a
/// class without an application. Two lookups for a body of the current
/// version, once its index is built, never a walk of the class's methods.
pub(crate) fn method_running<'gc>(
    heap: &Heap<'gc>,
    members: &MemberIndexes,
    class: ClassReference<'gc>,
    sent: Symbol,
    code: &Rc<CompiledCode>,
) -> Option<(Rc<Mixin>, Symbol)> {
    let current = Rc::clone(&heap.class_application(class)?.mixin);
    let holding = running_version(heap, &current, |version| {
        version
            .compiled_method(sent)
            .is_some_and(|method| Rc::ptr_eq(&method.code, code))
    });
    let mixin = holding.unwrap_or(current);
    let selector = match members.member_holding(&mixin, code) {
        Some(Member::Method(selector)) => selector,
        _ => sent,
    };
    Some((mixin, selector))
}

/// The origin of a block a superclass clause creates, a block of a
/// NewspeakNext parenthesized receiver
/// (`r[semantics.superclass.parenthesized-receiver]`; a clause message's
/// arguments are lowered into the applying declaration's initializer
/// instead): its frame's current class is the clause's, the level that
/// declares the nested class, so the clause is a member of one of that
/// level's nested mixins, never of the level's own -- the one whose
/// clause's family holds `code`. `None` for a block no clause of the
/// level's nested declarations creates.
fn clause_block_origin(
    heap: &Heap<'_>,
    members: &MemberIndexes,
    declaring: &Rc<Mixin>,
    code: &Rc<CompiledCode>,
) -> Option<BodyOrigin> {
    let mut member = None;
    heap.nested_mixins(declaring)
        .into_iter()
        .find_map(|nested| {
            running_version(heap, &nested, |version| {
                member = members
                    .member_holding(version, code)
                    .filter(|found| matches!(found, Member::Clause(_)));
                member.is_some()
            })
        })
        .and_then(|mixin| {
            Some(BodyOrigin {
                mixin,
                member: member?,
            })
        })
}

/// The version of `current`'s mixin `holds` accepts: `current` itself,
/// else the newest version an install superseded that the heap still
/// holds (`Heap::superseded_mixins`) -- it keeps every version some
/// running body was compiled in -- under the same id. `None` when no
/// version is accepted.
fn running_version(
    heap: &Heap<'_>,
    current: &Rc<Mixin>,
    mut holds: impl FnMut(&Rc<Mixin>) -> bool,
) -> Option<Rc<Mixin>> {
    if holds(current) {
        return Some(Rc::clone(current));
    }
    let id = heap.known_mixin_id(current)?;
    heap.superseded_mixins()
        .iter()
        .rev()
        .find(|version| heap.known_mixin_id(version) == Some(id) && holds(version))
        .cloned()
}

/// The member holding each body of each mixin version a closure's or a
/// method's frame was placed in (`origin_of`, `method_running`), built once per
/// version on its first ask, a debugger's or an activation's text's: a stop
/// then costs its frames, never a walk of every member's family of the level
/// for each of them. Kept by the metadata cache (`Cache::members`), each
/// version held weakly, so that its index goes with it and its address is no
/// other mixin's while the index lives. A version never changes once built --
/// an install builds a new one -- so an index is never stale; the cache clears
/// it at every install with the rest.
#[derive(Default)]
pub(crate) struct MemberIndexes {
    /// Each version's index, by the version's address.
    indexes: RefCell<IdentityMap<usize, MemberIndex>>,
    /// How many indexes may be kept before the dead ones are dropped:
    /// twice what lived at the last drop, so that the drops cost as much
    /// as the inserts, and no more.
    prune_at: Cell<usize>,
}

/// A mixin version and the member holding each of its bodies, by the
/// body's address.
struct MemberIndex {
    mixin: Weak<Mixin>,
    members: Rc<IdentityMap<usize, Member>>,
}

/// The fewest indexes kept before the dead ones are dropped.
const FIRST_PRUNE: usize = 256;

impl MemberIndexes {
    /// The member of `mixin` whose family -- its body and the blocks it
    /// creates, transitively -- holds `code`: the first, in the order
    /// methods as the source writes them, initializer bodies, superclass
    /// clause, whose family does.
    pub(crate) fn member_holding(
        &self,
        mixin: &Rc<Mixin>,
        code: &Rc<CompiledCode>,
    ) -> Option<Member> {
        self.members_of(mixin)
            .get(&Rc::as_ptr(code).addr())
            .cloned()
    }

    /// `mixin`'s index, built on the first ask.
    fn members_of(&self, mixin: &Rc<Mixin>) -> Rc<IdentityMap<usize, Member>> {
        let key = Rc::as_ptr(mixin).addr();
        if let Some(index) = self.indexes.borrow().get(&key) {
            return Rc::clone(&index.members);
        }
        let members = Rc::new(index_members(mixin));
        let mut indexes = self.indexes.borrow_mut();
        if indexes.len() >= self.prune_at.get().max(FIRST_PRUNE) {
            indexes.retain(|_, index| index.mixin.strong_count() > 0);
            self.prune_at.set(2 * indexes.len());
        }
        indexes.insert(
            key,
            MemberIndex {
                mixin: Rc::downgrade(mixin),
                members: Rc::clone(&members),
            },
        );
        members
    }

    /// Forgets every index.
    pub(crate) fn clear(&mut self) {
        self.indexes.get_mut().clear();
    }
}

/// Every body of `mixin`'s members' families, each by its address with
/// the first member, in the order `MemberIndexes::member_holding` states,
/// whose family holds it. A worklist per family, not a recursion: an
/// image's bodies may nest deeper than any text bounds.
fn index_members(mixin: &Mixin) -> IdentityMap<usize, Member> {
    let mut roots: Vec<(Rc<CompiledCode>, Member)> = Vec::new();
    for (selector, entry) in mixin.methods_in_source_order() {
        if let MethodEntry::Compiled(method) = entry {
            roots.push((Rc::clone(&method.code), Member::Method(selector)));
        }
    }
    for kind in [
        InitializerBody::Full,
        InitializerBody::OwnPart,
        InitializerBody::Standalone,
    ] {
        if let Some(body) = kind.code_of(mixin) {
            roots.push((body, Member::Initializer(kind)));
        }
    }
    for (index, clause) in mixin.clause_codes.iter().enumerate() {
        roots.push((Rc::clone(clause), Member::Clause(index)));
    }
    let mut members: IdentityMap<usize, Member> = IdentityMap::default();
    for (root, member) in roots {
        for_each_in_family(root, |body_address| {
            members
                .entry(body_address)
                .or_insert_with(|| member.clone());
        });
    }
    members
}

/// Calls `visit` with the address of `root` and of each block it creates,
/// transitively, each once. A worklist, not a recursion: an image's
/// bodies may nest deeper than any text bounds.
fn for_each_in_family(root: Rc<CompiledCode>, mut visit: impl FnMut(usize)) {
    let mut pending = vec![root];
    let mut seen: HashSet<usize, IdentityBuildHasher> = HashSet::default();
    while let Some(body) = pending.pop() {
        let body_address = Rc::as_ptr(&body).addr();
        if seen.insert(body_address) {
            visit(body_address);
            pending.extend(
                body.body()
                    .created_blocks()
                    .map(|block| Rc::clone(block.code)),
            );
        }
    }
}

/// The member of `mixin` whose family holds `code`, found by walking every
/// member's family: what `MemberIndexes::member_holding` answers, its
/// oracle in the tests.
#[cfg(test)]
fn member_holding_by_walk(mixin: &Mixin, code: &Rc<CompiledCode>) -> Option<Member> {
    for (selector, entry) in mixin.methods_in_source_order() {
        if let MethodEntry::Compiled(method) = entry
            && family_holds(&method.code, code)
        {
            return Some(Member::Method(selector));
        }
    }
    for kind in [
        crate::interpreter::instantiate::InitializerBody::Full,
        crate::interpreter::instantiate::InitializerBody::OwnPart,
        crate::interpreter::instantiate::InitializerBody::Standalone,
    ] {
        if kind
            .code_of(mixin)
            .is_some_and(|body| family_holds(&body, code))
        {
            return Some(Member::Initializer(kind));
        }
    }
    mixin
        .clause_codes
        .iter()
        .position(|clause| family_holds(clause, code))
        .map(Member::Clause)
}

/// Whether `code` is `root` or a block `root` creates, transitively. A
/// worklist, not a recursion: an image's bodies may nest deeper than any
/// text bounds. The walks' own, the indexes' oracles in the tests.
#[cfg(test)]
fn family_holds(root: &Rc<CompiledCode>, code: &Rc<CompiledCode>) -> bool {
    let mut pending = vec![Rc::clone(root)];
    let mut seen: HashSet<usize, IdentityBuildHasher> = HashSet::default();
    while let Some(body) = pending.pop() {
        if Rc::ptr_eq(&body, code) {
            return true;
        }
        if seen.insert(Rc::as_ptr(&body).addr()) {
            pending.extend(
                body.body()
                    .created_blocks()
                    .map(|block| Rc::clone(block.code)),
            );
        }
    }
    false
}

/// What a frame runs, as a reader names it: `Foo>>bar`, `Foo class>>bar`,
/// `[] in Foo>>bar`, `Foo initializer` -- `Foo initializer, own part`
/// and `Foo initializer, standalone` for the other two initializer bodies
/// (`instantiate::initializer_name`), a body serving as two kinds named
/// as the trace names it (`InitializerBody::named_as`) --,
/// `Foo superclass clause`,
/// `Foo class>>new:` for a factory and `top level`, `Foo` its
/// declaration's `qualified` name -- its module's id and version, and
/// `/` before a class inside the module, `com.acme.util.Util@1.0.0/Inner`
/// -- so that each frame names one module (`docs/design/modules.md`,
/// decision 8). Named after its current class where it has no origin, or
/// its origin's mixin where no heap registered it, which name no module.
pub(crate) fn frame_name<'gc>(
    heap: &Heap<'gc>,
    kind: ActivatedFor<'gc>,
    origin: Option<&BodyOrigin>,
    qualified: Option<String>,
    class: Option<ClassReference<'gc>>,
) -> String {
    let owner = match (qualified, origin) {
        (Some(qualified), _) => qualified,
        (None, Some(origin)) => origin.mixin.reflected_name(),
        (None, None) => class.map_or_else(String::new, |class| heap.class_display_name(class)),
    };
    let named_as =
        |body: InitializerBody| origin.map_or(body, |origin| body.named_as(&origin.mixin));
    match kind {
        ActivatedFor::Method(sent) => {
            format!("{owner}>>{}", named_selector(sent, origin))
        }
        ActivatedFor::Block => match origin.map(|origin| &origin.member) {
            Some(Member::Method(selector)) => format!("[] in {owner}>>{selector}"),
            Some(Member::Initializer(body)) => {
                format!("[] in {}", initializer_name(&owner, named_as(*body)))
            }
            Some(Member::Clause(index)) => format!(
                "[] in {}",
                crate::interpreter::nested::clause_name(&owner, *index)
            ),
            Some(Member::Factory) | None => format!("[] in {owner}"),
        },
        ActivatedFor::Initializer(_, body) => initializer_name(&owner, named_as(body)),
        ActivatedFor::SuperclassClause(_) => match origin.map(|origin| &origin.member) {
            Some(Member::Clause(index)) => crate::interpreter::nested::clause_name(&owner, *index),
            // A body no version of the declaration holds yet -- the
            // install's fresh clause bodies while it evaluates them -- does
            // not say which clause it is, so the frame is named for the
            // clauses together rather than for one it may not be.
            _ => format!("{owner} inheritance clause"),
        },
        ActivatedFor::Factory(_) => {
            let selector = crate::mixin::factory_entry_selector(
                origin.and_then(|origin| origin.mixin.factory),
            );
            format!("{owner} class>>{selector}")
        }
        ActivatedFor::TopLevel => String::from("top level"),
    }
}

/// Where in its body a frame stands, as `location` places it.
struct Standing {
    /// The index it stands at.
    program_counter: usize,
    /// Whether it waits on the send at that index, below the top.
    waiting: bool,
    /// Its declaration's header, for an initializer at its header stop.
    header: Option<Span>,
}

/// Where a frame stands in its module's current text: the innermost
/// statement holding its program counter -- a factory's header pattern,
/// and an initializer's at its header stop, which stands before its
/// first statement however its first instruction is placed -- and, for a
/// frame waiting on a send, that send's receiver and selector. `None` for
/// a declaration no heap registered.
fn location(
    mutator: &Mutator<'_>,
    origin: &BodyOrigin,
    metadata: &BodyMetadata,
    code: &CompiledCode,
    standing: Standing,
) -> Option<FrameLocation> {
    let Standing {
        program_counter,
        waiting,
        header,
    } = standing;
    let module = module_name(mutator, &origin.mixin)?;
    let program_counter = u32::try_from(program_counter).ok()?;
    // Inlined blocks' statements lie inside their statement's range: the
    // narrowest that holds the program counter is the innermost. A program
    // counter no statement holds, but one ends at -- the return a body
    // ends with, where a step out of a block its last statement's send
    // took stops -- stands at the outermost statement it follows, the one
    // the program just ran, rather than at the whole body.
    let statement = metadata.factory_pattern.or(header).or_else(|| {
        let holding = metadata
            .statements
            .iter()
            .rev()
            .filter(|entry| entry.instructions.contains(&program_counter))
            .min_by_key(|entry| entry.instructions.len());
        let followed = || {
            metadata
                .statements
                .iter()
                .filter(|entry| entry.instructions.end == program_counter)
                .max_by_key(|entry| entry.instructions.len())
        };
        holding.or_else(followed).map(|entry| entry.span)
    });
    let send = waiting
        .then(|| {
            metadata
                .sends
                .binary_search_by_key(&program_counter, |entry| entry.index)
                .ok()
        })
        .flatten()
        .map(|found| {
            let entry = &metadata.sends[found];
            SendLocation {
                receiver: entry.receiver,
                selector: entry.selector.to_vec(),
            }
        });
    Some(FrameLocation {
        module,
        // A program counter no statement holds -- the return a body ends
        // with -- stands in the body.
        statement: statement.unwrap_or(code.source),
        send,
    })
}

/// How many characters the name of a returned value's call keeps; a
/// longer call leaves out its middle (`one_line`).
const CALL_NAME_LIMIT: usize = 60;

/// The name of the call a step recorded the answer of, as the stop
/// reports it (`ReturnedValue::call`): the send's source, sliced from the
/// text its body's metadata was compiled from (`Cache::metadata_with_text`)
/// -- a cascade's later message after its receiver's, in parentheses
/// where the entry says so -- without its comments, on one line; or,
/// where the body has no metadata -- an image built with
/// `--strip-source` -- or the call is no send the source spells, what
/// the instruction says (`Call::name`).
pub(crate) fn call_name(mutator: &mut Mutator<'_>, call: RecordedCall) -> String {
    let RecordedCall {
        code,
        index,
        call,
        origin,
    } = call;
    let spelled = origin.and_then(|origin| {
        let (metadata, text) = Cache::metadata_with_text(mutator, &code, &origin)?;
        let program_counter = u32::try_from(index).ok()?;
        let found = metadata
            .sends
            .binary_search_by_key(&program_counter, |entry| entry.index)
            .ok()?;
        let entry = &metadata.sends[found];
        let dialect = ns_syntax::lexer::dialect_of(&text);
        let call = uncommented(
            text.get(entry.call.start as usize..entry.call.end as usize)?,
            dialect,
        );
        let receiver = entry
            .receiver
            .filter(|receiver| receiver.end <= entry.call.start);
        let named = match receiver {
            Some(receiver) => {
                let receiver = uncommented(
                    text.get(receiver.start as usize..receiver.end as usize)?,
                    dialect,
                );
                if entry.parenthesize_receiver {
                    format!("({receiver}) {call}")
                } else {
                    format!("{receiver} {call}")
                }
            }
            None => call,
        };
        Some(one_line(&named))
    });
    spelled.unwrap_or_else(|| call.name())
}

/// `source`, a send's text, with every comment in it blanked out: a
/// send's span starts and ends at a token, never inside a comment or a
/// literal, so its text lexes alone, in `dialect`, its module's, as it
/// does in its module.
fn uncommented(source: &str, dialect: ns_syntax::ast::Dialect) -> String {
    let lexed = ns_syntax::lexer::Lexer::new(source, dialect).run_keeping_comments();
    let mut text = String::with_capacity(source.len());
    let mut from = 0;
    for comment in &lexed.comments {
        let (start, end) = (comment.span.start as usize, comment.span.end as usize);
        if start < from || source.get(from..start).is_none() || source.get(start..end).is_none() {
            continue;
        }
        text.push_str(&source[from..start]);
        text.push(' ');
        from = end;
    }
    text.push_str(source.get(from..).unwrap_or_default());
    text
}

/// `text` on one line, each run of whitespace one space, its middle left
/// out where it is longer than `CALL_NAME_LIMIT` characters: the start
/// and the end are kept, each cut at a space where one is, so that the
/// receiver and the last selector part stay readable.
fn one_line(text: &str) -> String {
    let spaced = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let characters: Vec<char> = spaced.chars().collect();
    if characters.len() <= CALL_NAME_LIMIT {
        return spaced;
    }
    let half = (CALL_NAME_LIMIT - 1) / 2;
    let mut head = half;
    if characters[head] != ' '
        && let Some(space) = characters[..head]
            .iter()
            .rposition(|character| *character == ' ')
    {
        head = space;
    }
    let mut tail = characters.len() - half;
    if characters[tail - 1] != ' '
        && let Some(space) = characters[tail..]
            .iter()
            .position(|character| *character == ' ')
    {
        tail += space + 1;
    }
    let head: String = characters[..head].iter().collect();
    let tail: String = characters[tail..].iter().collect();
    format!("{} … {}", head.trim_end(), tail.trim_start())
}

/// The variables of `stack_frame`: `self`, then, with the body's metadata, each
/// named variable once, the innermost of a name, read where it lives
/// (`named_variables`); without it, each argument and each register below
/// the first scratch register (`numbered_variables`). A shipped frame's
/// are withheld, its outer variables too.
pub(crate) fn variables(
    mutator: &mut Mutator<'_>,
    stack_frame: &StackFrame,
    values: &mut StopValues,
) -> Vec<Variable> {
    let (code, named) = named_body(mutator, stack_frame, values);
    let shipped = named.shipped;
    let shown = named
        .metadata
        .as_deref()
        .map(|metadata| shown_variables(mutator, stack_frame, metadata));
    let read = read_values(mutator, stack_frame, &code, shown.as_deref());
    read.into_iter()
        .map(|(name, value)| Variable {
            name,
            value: value.map_or(VariableValue::Unavailable, |value| {
                VariableValue::Shown(values.describe(mutator, value, shipped))
            }),
        })
        .collect()
}

/// A variable of a frame, by name, and its value; `None` where it lives
/// nowhere any more.
pub(crate) type NamedValue<'gc> = (String, Option<Value<'gc>>);

/// The variables of `stack_frame`, as `variables` shows them, each named and
/// read where it lives -- `None` for one that lives nowhere any more -- and the
/// frame's name. What the memory view reads a frame by, so that a referrer on
/// the stack is a variable this view shows (`memory::referrers`).
pub(crate) fn frame_values<'gc>(
    mutator: &mut Mutator<'gc>,
    stack_frame: &StackFrame,
    values: &mut StopValues,
) -> (String, Vec<NamedValue<'gc>>) {
    let (code, named) = named_body(mutator, stack_frame, values);
    let shown = named
        .metadata
        .as_deref()
        .map(|metadata| shown_variables(mutator, stack_frame, metadata));
    let read = read_values(mutator, stack_frame, &code, shown.as_deref());
    (named.name.clone(), read)
}

/// The variables of `stack_frame`, which runs `code`, named by `shown`,
/// the entries of its metadata it shows (`shown_variables`), where it has
/// some, as `frame_values` reads them.
fn read_values<'gc>(
    mutator: &mut Mutator<'gc>,
    stack_frame: &StackFrame,
    code: &Rc<CompiledCode>,
    shown: Option<&[VariableEntry]>,
) -> Vec<NamedValue<'gc>> {
    let mut reader = Reader::of_frame(mutator, stack_frame, code);
    let receiver = held::receiver(reader.mutator, reader.frame);
    let mut read = vec![(String::from("self"), Some(receiver))];
    match shown {
        Some(shown) => named_variables(&mut reader, shown, &mut read),
        None => numbered_variables(&mut reader, &mut read),
    }
    read
}

/// Whether the variable at `place` of `stack_frame` is a vector variable
/// whose vector does not exist yet: its holder, read as the variables view
/// reads it, is nil, the frame stopped before its `MakeVector`. A holder
/// not available is no such case -- the variable lives nowhere any more.
pub(crate) fn vector_not_made(
    mutator: &mut Mutator<'_>,
    stack_frame: &StackFrame,
    place: VariablePlace,
) -> bool {
    let VariablePlace::Vector { vector, .. } = place else {
        return false;
    };
    let code = code(&mutator.heap, stack_frame);
    let holder = Reader::of_frame(mutator, stack_frame, &code).vector(vector);
    holder.is_some_and(|holder| holder.is_nil())
}

/// Whether `stack_frame` holds the variable at each of `places`, read as
/// the variables view reads it (`Reader::place`): `false` for one the view
/// shows as not available, which an evaluation refuses to read or write.
pub(crate) fn available(
    mutator: &mut Mutator<'_>,
    stack_frame: &StackFrame,
    places: impl Iterator<Item = VariablePlace>,
) -> Vec<bool> {
    let code = code(&mutator.heap, stack_frame);
    let mut reader = Reader::of_frame(mutator, stack_frame, &code);
    places.map(|place| reader.is_available(place)).collect()
}

/// Whether `stack_frame` still holds everything a restart begins it with
/// (`interpreter::unwind::can_start_again`).
pub(crate) fn can_start_again(heap: &Heap<'_>, stack_frame: &StackFrame) -> bool {
    let code = code(heap, stack_frame);
    let frame = stack_frame.read(heap);
    let program_counter = frame.program_counter(heap) as usize;
    crate::interpreter::unwind::can_start_again(&code, program_counter, |register| {
        frame.holds(heap, register)
    })
}

/// Whether the body `code` belongs to a shipped module, decided by the
/// code alone: by the registered mixin one of whose members' families
/// holds it -- a method, an initializer or a superclass clause, or a
/// block one of them creates -- and that mixin's module. What withholds
/// a closure in the memory view (`memory::referrers`), whatever frame it
/// captured, if any. `None` when no registered mixin holds it: a body of
/// a version an edit replaced, or a top-level one.
pub(crate) fn code_is_shipped(mutator: &Mutator<'_>, code: &Rc<CompiledCode>) -> Option<bool> {
    let heap = &mutator.heap;
    let holder = heap
        .mixin_ids()
        .into_iter()
        .filter_map(|id| heap.mixin(id))
        .find(|mixin| {
            mutator
                .debug_metadata
                .members
                .member_holding(mixin, code)
                .is_some()
        })?;
    Some(module_is_shipped(mutator, &holder).unwrap_or(true))
}

/// What reads one stopped frame's variables.
struct Reader<'reader, 'gc> {
    /// Changed only where a frame that stands holds a value its code made no
    /// object of (`held::shown`).
    mutator: &'reader mut Mutator<'gc>,
    frame: ScopeCursor<'gc>,
    code: &'reader CompiledCode,
    /// The scopes the frame's block was made in (`held::makers`).
    makers: Vec<MadeIn<'gc>>,
}

impl<'reader, 'gc> Reader<'reader, 'gc> {
    /// The reader of `stack_frame`, which runs `code`.
    fn of_frame(
        mutator: &'reader mut Mutator<'gc>,
        stack_frame: &StackFrame,
        code: &'reader CompiledCode,
    ) -> Reader<'reader, 'gc> {
        let frame = stack_frame.read(&mutator.heap);
        let makers = held::makers(mutator, frame);
        Reader {
            mutator,
            frame,
            code,
            makers,
        }
    }

    /// Register `register` of the frame itself, if it is a named one --
    /// an argument, or one past the header's numbers and below the first
    /// scratch register -- that is not tainted, and was not dropped after
    /// its last read before a debugger kept every variable
    /// (`Heap::keeps_every_variable`), or under a stress mode, which never
    /// does: the collector's pre-pass
    /// drops such a register (`Heap::trace_stack`) and a suspension drops it
    /// in the `Array` it copies into, since it may hold a word a callee or a popped
    /// frame left -- a stale handle, or a debug build's poison, whose read
    /// is refused -- or an ended evaluation's object. Below `local_count`
    /// the tainted ones are an inlined block's temporaries outside every
    /// stretch of theirs (`leftovers::with_ended_temporaries`), which the
    /// check keeps the reader from.
    fn own(&mut self, register: u16) -> Option<Value<'gc>> {
        is_named_register(self.code, register)
            .then(|| held::shown(self.mutator, self.frame, register))
            .flatten()
    }

    /// Register `register` of the frame `hops` closures' captured frames
    /// out (decision 10). `None` where a hop finds no captured frame, and
    /// where the frame reached keeps no registers: its activation returned
    /// without keeping them (`Heap::frame_registers_kept`), unless the
    /// closure that hopped to it reads its registers by reference, whose
    /// creation made its activation keep them -- which also vouches for a
    /// frame an image decoded, whose record says neither, and whose nil may
    /// stand for a variable the return dropped, since the record has no word
    /// for one: such a nil is taken for that where the return would drop it.
    fn outer(&mut self, hops: u16, register: u16) -> Option<Value<'gc>> {
        let (maker, code) = self.outward(hops, register)?;
        // A running frame's registers are read only where the leftover
        // analysis calls them live, as the frame's own.
        let value = match maker {
            MadeIn::Running(scope) => held::shown(self.mutator, scope, register)?,
            MadeIn::Returned(frame) => self.mutator.heap.frame_held(frame, register)?,
        };
        let heap = &self.mutator.heap;
        let decoded = !maker.keeps_registers(heap);
        let dropped = decoded
            && value.is_nil()
            && heap
                .registers_needed_no_more(&code, 0, Asked::Returned)
                .iter()
                .any(|range| range.contains(&register));
        (!dropped).then_some(value)
    }

    /// The scope `outer` reads `register` of, with the body it runs, where that
    /// one has the register.
    fn outward(&self, hops: u16, register: u16) -> Option<(MadeIn<'gc>, Rc<CompiledCode>)> {
        let heap = &self.mutator.heap;
        let hopped = usize::from(hops).checked_sub(1)?;
        let maker = *self.makers.get(hopped)?;
        let mut reach = self.code.outer_reach;
        for hopped_from in &self.makers[..hopped] {
            reach = hopped_from.code(heap)?.outer_reach;
        }
        let code = maker.code(heap)?;
        // A block's reach passes through a fallback closure's body, whose
        // registers its making keeps for nobody (`CompiledCode::retains_for`).
        if (reach == 0 || code.stands_in()) && !maker.keeps_registers(heap) {
            return None;
        }
        is_named_register(&code, register).then_some((maker, code))
    }

    /// Whether `place` answers something, asked without the value: the code of a
    /// frame that stands may have made no object of it.
    fn is_available(&mut self, place: VariablePlace) -> bool {
        match place {
            VariablePlace::Register(register) => {
                is_named_register(self.code, register)
                    && self.frame.shows(&self.mutator.heap, register)
            }
            VariablePlace::Outer { hops, register } => {
                let running = self
                    .outward(hops, register)
                    .and_then(|(maker, _)| maker.running());
                match running {
                    Some(running) => running.shows(&self.mutator.heap, register),
                    None => self.outer(hops, register).is_some(),
                }
            }
            VariablePlace::Maker | VariablePlace::Nowhere | VariablePlace::Vector { .. } => {
                self.place(place).is_some()
            }
        }
    }

    /// The variable at `place`; `None` where it lives nowhere any more:
    /// its register, or its vector's holder, is not available, or its
    /// place is `Nowhere`. A holder that holds no vector yet answers nil.
    fn place(&mut self, place: VariablePlace) -> Option<Value<'gc>> {
        match place {
            VariablePlace::Maker | VariablePlace::Nowhere => None,
            VariablePlace::Register(register) => self.own(register),
            VariablePlace::Outer { hops, register } => self.outer(hops, register),
            VariablePlace::Vector { vector, slot } => {
                let vector = self.vector(vector)?;
                // A frame that has not run its `MakeVector` yet -- stopped
                // at its push -- holds nil where the vector goes: the
                // variable is in scope from its start, nil until written
                // (decision 13), never "not yet assigned".
                if vector.is_nil() {
                    return Some(Value::nil());
                }
                (self.mutator.heap).array_element(vector.as_object()?, usize::from(slot))
            }
        }
    }

    /// What the holder of a vector holds, read as a variable is.
    fn vector(&mut self, holder: VectorHolder) -> Option<Value<'gc>> {
        match holder {
            VectorHolder::Register(register) => self.own(register),
            VectorHolder::Outer { hops, register } => self.outer(hops, register),
        }
    }
}

/// Whether `register` is one a body names: an argument, or one past the
/// header's numbers and below the first scratch register.
pub(crate) fn is_named_register(code: &CompiledCode, register: u16) -> bool {
    register < code.argument_count
        || (code.argument_count + HEADER_REGISTERS..code.local_count).contains(&register)
}

/// Each of the `shown` variables (`shown_variables`) once, the innermost
/// of a name -- the body's own come first -- read where it lives; a
/// scratch register is never shown (decision 13).
fn named_variables<'gc>(
    reader: &mut Reader<'_, 'gc>,
    shown: &[VariableEntry],
    read: &mut Vec<(String, Option<Value<'gc>>)>,
) {
    let mut named: HashSet<_, IdentityBuildHasher> = HashSet::default();
    for entry in shown {
        if named.insert(entry.name) {
            read.push((entry.name.to_string(), reader.place(entry.place)));
        }
    }
}

/// Each argument, `argument 1` up, then each register past the header's
/// numbers below the first scratch register (`CompiledCode::local_count`),
/// by number -- an activation's from the activation stack, a suspended
/// one's from its frame object (`Heap::frame_local`) -- but those the
/// leftover analysis finds tainted (`Reader::own`).
fn numbered_variables<'gc>(
    reader: &mut Reader<'_, 'gc>,
    read: &mut Vec<(String, Option<Value<'gc>>)>,
) {
    let code = reader.code;
    let locals = (code.argument_count + HEADER_REGISTERS)..code.local_count;
    for register in (0..code.argument_count).chain(locals) {
        let Some(value) = reader.own(register) else {
            continue;
        };
        let name = if register < code.argument_count {
            format!("argument {}", register + 1)
        } else {
            format!("register {register}")
        };
        read.push((name, Some(value)));
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use ns_syntax::Span;

    use super::{Member, MemberIndexes, member_holding_by_walk, one_line};
    use crate::Symbol;
    use crate::bytecode::{CodeKind, CompiledCode, Instruction};
    use crate::compiler::Lowering;
    use crate::mixin::{MethodEntry, Mixin, MixinMethod};

    /// Every `.ns` file under `directory`, at any depth.
    fn sources_under(directory: &Path, into: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
            .expect("a directory")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                sources_under(&path, into);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                into.push(path);
            }
        }
    }

    /// `mixin`, its class side and every declaration nested in it, at any
    /// depth, each once.
    fn every_mixin(mixin: &Rc<Mixin>, into: &mut Vec<Rc<Mixin>>) {
        into.push(Rc::clone(mixin));
        if let Some(class_side) = &mixin.class_side {
            every_mixin(class_side, into);
        }
        for nested in mixin.declared_nested().iter() {
            every_mixin(nested, into);
        }
    }

    /// Every body of `mixin`'s members, the blocks they create included,
    /// and its factory's.
    fn every_body(mixin: &Mixin, into: &mut Vec<Rc<CompiledCode>>) {
        let mut pending: Vec<Rc<CompiledCode>> = Vec::new();
        for entry in mixin.methods.values() {
            match entry {
                MethodEntry::Compiled(method) => pending.push(Rc::clone(&method.code)),
                MethodEntry::Factory(factory) => pending.push(Rc::clone(&factory.code)),
                MethodEntry::SlotAccessor(_) | MethodEntry::Primitive(_) => {}
            }
        }
        pending.extend(
            [
                &mixin.initializer_code,
                &mixin.own_initializer_code,
                &mixin.standalone_initializer_code,
            ]
            .into_iter()
            .flatten()
            .cloned()
            .chain(mixin.clause_codes.iter().cloned()),
        );
        let mut seen = std::collections::HashSet::new();
        while let Some(body) = pending.pop() {
            if !seen.insert(Rc::as_ptr(&body).addr()) {
                continue;
            }
            pending.extend(
                body.body()
                    .created_blocks()
                    .map(|block| Rc::clone(block.code)),
            );
            into.push(body);
        }
    }

    /// A body two selectors name, as an image may write it, is the member of
    /// the first of them by text, whichever was interned first: the order a
    /// method table's symbols are numbered in names no frame.
    // spec: vm.compiler.boot-path-invisible
    #[test]
    fn a_body_two_methods_share_is_named_whatever_was_interned_first() {
        let body = |start: u32| {
            Rc::new(CompiledCode::new(
                CodeKind::Method,
                vec![Instruction::Return { register: 0 }],
                0,
                4,
                0,
                Vec::new(),
                Span::new(start, start + 1),
            ))
        };
        let (shared, earlier) = (body(20), body(10));
        for selectors in [["bodyA", "bodyB"], ["bodyD", "bodyC"]] {
            // Interned in this order, so numbered in it.
            let selectors = selectors.map(Symbol::intern);
            let mut mixin = Mixin::empty(Symbol::intern("Sharing"));
            for (selector, code) in [
                (selectors[0], &shared),
                (selectors[1], &shared),
                (Symbol::intern("last"), &earlier),
            ] {
                mixin.methods.insert(
                    selector,
                    MethodEntry::Compiled(Rc::new(MixinMethod {
                        selector,
                        access: ns_syntax::ast::AccessModifier::Public,
                        argument_count: 0,
                        declaration: None,
                        code: Rc::clone(code),
                        fast_path: std::cell::Cell::new(None),
                        recognized_fast_path: None,
                        class_accessor: None,
                    })),
                );
            }
            let mut by_text = selectors.map(Symbol::as_str);
            by_text.sort_unstable();
            let order: Vec<&str> = mixin
                .methods_in_source_order()
                .iter()
                .map(|(selector, _)| selector.as_str())
                .collect();
            assert_eq!(order, ["last", by_text[0], by_text[1]]);
            let member = MemberIndexes::default().member_holding(&Rc::new(mixin), &shared);
            assert!(
                matches!(&member, Some(Member::Method(selector)) if selector.as_str() == by_text[0]),
                "{:?}",
                by_text
            );
        }
    }

    /// The index answers for every body what the walk of every member's
    /// family answers, over every mixin of every golden, benchmark and
    /// shipped module and every body of the same module -- a body of
    /// another declaration of it answering no member.
    #[test]
    fn the_member_index_answers_what_the_walk_answers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        sources_under(&root.join("goldens"), &mut files);
        sources_under(&root.join("benchmarks"), &mut files);
        let mut resolved_modules: Vec<Rc<crate::ResolvedModule>> = files
            .iter()
            .filter_map(|file| {
                let source = std::fs::read_to_string(file).expect("readable");
                let module = ns_syntax::parse(&source).ok()?;
                crate::resolve(
                    module,
                    Rc::from(source.as_str()),
                    crate::SourceOrigin::File(file.clone()),
                )
                .ok()
                .map(Rc::new)
            })
            .collect();
        resolved_modules.push(crate::interpreter::kernel::resolved_kernel());
        for shipped in crate::interpreter::core_library::SHIPPED_MODULES {
            resolved_modules.push(crate::interpreter::core_library::resolved_shipped_module(
                shipped.name,
            ));
        }
        let mut interpreter = crate::Interpreter::bootstrap_with(Lowering::Optimized);
        let indexes = MemberIndexes::default();
        let (mut checked, mut held) = (0usize, 0usize);
        for resolved in &resolved_modules {
            let module = interpreter.compile_module(resolved);
            let mut mixins = Vec::new();
            every_mixin(&module, &mut mixins);
            let mut bodies = Vec::new();
            for mixin in &mixins {
                every_body(mixin, &mut bodies);
            }
            for mixin in &mixins {
                for body in &bodies {
                    let indexed = indexes.member_holding(mixin, body);
                    assert_eq!(indexed, member_holding_by_walk(mixin, body));
                    checked += 1;
                    held += usize::from(indexed.is_some());
                }
            }
        }
        assert!(held > 10_000 && checked > held, "{held} of {checked}");
    }

    /// A call's text is shown on one line, each run of whitespace one
    /// space, and a short one whole.
    #[test]
    fn a_call_is_named_on_one_line() {
        assert_eq!(
            one_line(
                "self
      first: answer
	  second: 2"
            ),
            "self first: answer second: 2"
        );
        assert_eq!(
            one_line("(kinds at: which) value"),
            "(kinds at: which) value"
        );
    }

    /// A call past the limit keeps its start and its end, cut at spaces,
    /// and one with no space to cut at is cut where the limit falls.
    #[test]
    fn a_long_call_leaves_out_its_middle() {
        let words = "receiver first: 1 second: 2 third: 3 fourth: 4 fifth: 5 sixth: 6 seventh: 7";
        let named = one_line(words);
        assert_eq!(
            named,
            "receiver first: 1 second: 2 … fifth: 5 sixth: 6 seventh: 7"
        );
        assert!(named.chars().count() <= 62, "{named}");
        let unbroken = "x".repeat(100);
        let named = one_line(&unbroken);
        assert_eq!(named, format!("{} … {}", "x".repeat(29), "x".repeat(29)));
    }
}
