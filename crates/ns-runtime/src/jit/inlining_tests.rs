//! What the exit leaves of a frame of optimized code that inlines, read
//! where only the crate can read it (`docs/design/execution.md`,
//! "Inlining"): the activations each inlined scope stands for at an exit,
//! the class a leaf called inside one looks a send up from, and the
//! prologue's refusal of a call its deepest chain of scopes would take past
//! the depth limit.

use crate::StressMode;
use indoc::indoc;

use crate::bytecode::CodeKind;
use crate::heap::read_scopes::ReadRegister;
use crate::heap::walk::{ScopeCursor, StackPosition};
use crate::heap::{ActivationReference, CodeId, Heap};
use crate::interpreter::Mutator;
use crate::interpreter::inline_cache::MethodSide;
use crate::{HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol};

/// A frame of optimized code an exit at a poll made the interpreter's, its
/// scopes' activations on the stack, which goes on at its loop's head
/// (`JitState::left_at_poll`).
#[cfg_attr(
    not(debug_assertions),
    expect(dead_code, reason = "the tests of `polls`, a debug build's, read them")
)]
pub(crate) struct LeftAtPoll {
    /// The copy's physical frame.
    physical: ActivationReference,
    /// How many scopes the poll stops in, the physical frame's among them.
    scopes: u16,
    /// The copy as it was installed when the frame left, its install, the
    /// offset the exit handed over and where the copy started.
    installed: crate::jit::Installed,
    copy: std::rc::Rc<crate::jit::OptimizedMetadata>,
    installation: u64,
    offset: u32,
    start: u32,
    /// The words of the physical frame's registers once it was rebuilt.
    words: Vec<u64>,
    /// The words of its frame as its code left them.
    slots: Vec<u64>,
}

/// The words of `frame`, which runs `installed`, optimized code.
pub(crate) fn words_of_optimized(
    mutator: &Mutator<'_>,
    installed: &crate::jit::Installed,
    frame: crate::heap::walk::PhysicalFrame,
) -> Vec<u64> {
    let base = frame.register_base(installed.code.argument_count);
    (0..installed.layout.extent)
        .map(|word| mutator.heap.walked_word(base.register(word)))
        .collect()
}

/// What a test runs on such a frame before it may switch
/// (`JitState::after_poll_exit`).
pub(crate) type PollHook = fn(&mut Mutator<'_>, &LeftAtPoll);

/// Notes the frame at `physical`, which left `installed` at `address`, where
/// its exit was a poll's.
pub(crate) fn note_left_at_poll(
    mutator: &mut Mutator<'_>,
    (installed, address): (&crate::jit::Installed, usize),
    copy: &std::rc::Rc<crate::jit::OptimizedMetadata>,
    (physical, slots): (crate::heap::walk::PhysicalFrame, Vec<u64>),
) {
    use crate::jit::stubs::{BlockWord, ExitKind};

    mutator.jit.left_at_poll = None;
    let kind = mutator.jit.block.get(BlockWord::ExitKind.index());
    if kind != ExitKind::Safepoint as u64 || mutator.jit.after_poll_exit.is_none() {
        return;
    }
    let Some((_, offset)) = mutator.jit.copy_and_offset(installed.index, address) else {
        return;
    };
    let point = copy
        .descriptions
        .point(offset)
        .expect("a poll is described");
    let physical = mutator.heap.machine_activation_at(physical);
    let base = Heap::register_base_position(mutator.heap.activation_register_base(physical));
    let words = (0..)
        .map(|register| base.register(register))
        .take_while(|slot| mutator.heap.activation_stack_top().is_above(*slot))
        .map(|slot| mutator.heap.walked_word(slot))
        .collect();
    let body = &mutator.jit.bodies[installed.index as usize];
    let (installation, start) = (body.installation, body.start);
    mutator.jit.left_at_poll = Some(LeftAtPoll {
        physical,
        scopes: u16::try_from(point.scopes.len()).expect("a few scopes"),
        installed: installed.clone(),
        copy: std::rc::Rc::clone(copy),
        installation,
        offset,
        start,
        words,
        slots,
    });
}

/// Forgets the frame the last exit noted: a suspension of the whole stack has
/// popped it, and what goes on in its place is a frame made from its object.
#[cfg(debug_assertions)]
pub(crate) fn forget_the_poll_s_frame(mutator: &mut Mutator<'_>) {
    mutator.jit.left_at_poll = None;
}

/// Runs `JitState::after_poll_exit` on the frame the last exit noted.
pub(crate) fn look_at_the_poll_s_frame(mutator: &mut Mutator<'_>) {
    let left = mutator.jit.left_at_poll.take();
    if let (Some(left), Some(hook)) = (left, mutator.jit.after_poll_exit) {
        hook(mutator, &left);
    }
}

/// What a test records of every exit's stack and every send a leaf decides
/// (`JitState::recorder`).
#[derive(Default)]
pub(crate) struct Recorder {
    exits: Vec<RecordedExit>,
    /// Each send a leaf decided or ran (`leaves::sending`): the body it is
    /// in, its program counter and whether that body is an inlined scope's.
    leaf_sends: Vec<LeafSend>,
    /// Each frame that went on in its body's baseline code -- returned to
    /// (`jit::resumed`), or switched into it at a backward jump
    /// (`jit::back_edge_ready`): how many exits were recorded before it, its body,
    /// the program counter it went on at and whether the code it entered
    /// is its body's twin, which a reified frame goes on in.
    resumptions: Vec<(usize, CodeId, u32, bool)>,
    /// Each frame that stopped in machine code and was returned to with a
    /// safepoint requested, so that it goes on interpreted instead -- by a real
    /// request where the run loop switches, by a stress mode's hold too where
    /// machine code hands on (`vm::machine_code_switch`): how many exits and
    /// how many blocks were recorded before it, its body and the program
    /// counter it goes on at.
    left_interpreted: Vec<(usize, usize, CodeId, u32)>,
    /// Each block an exit made (`materialize::make_blocks`), with
    /// how many resumptions were recorded before it.
    blocks: Vec<(usize, RecordedBlock)>,
    /// Each frame that switched into optimized code at a backward jump
    /// (`jit::switch_into_optimized`): the body of the frame at the jump,
    /// the body of the copy's frame, how many activations between them
    /// the copy inlined, and whether the copy's frame came marked to retain
    /// its registers.
    optimized_switches: Vec<(CodeId, CodeId, u16, bool)>,
    /// Each walk an exit made over the compiled frames of its stretch
    /// (`materialize::walk_exit`).
    walks: Vec<RecordedWalk>,
    /// Whether the last walk's frames are being materialized.
    materializing: bool,
    /// Each non-local return the cut carried out.
    cuts: Vec<RecordedCut>,
}

/// A walk an exit made: where it found register 0 of each compiled frame of
/// its stretch, innermost first, the first that of the callee a refused
/// call did not push where `refused` says so.
struct RecordedWalk {
    registers: Vec<StackPosition>,
    /// Where each of those frames ends, for one whose code passes every
    /// callee's arguments there.
    ends: Vec<Option<StackPosition>>,
    refused: bool,
    /// Whether the first is that of a callee that had returned into the return
    /// stub.
    returned: bool,
    /// Whether an interpreter's send called the frame the stretch began at.
    entered_by_call: bool,
    /// How often the return addresses' table was asked by the walk and by the
    /// materialization of every frame it found, up to the innermost's end
    /// (`record_walk_end`); by the walk alone where nothing followed it.
    lookups: u64,
    /// How often it had been asked before the walk.
    lookups_before: u64,
    /// The exits recorded before it: the index of its own.
    exits: usize,
}

/// Where a scope lies on the stack an exit left, and where the instruction
/// it stopped at lays a callee, as its body's bytecode says.
#[derive(Clone, Copy)]
struct Placement {
    registers: StackPosition,
    is_block: bool,
    is_initializer: bool,
    argument_count: u16,
    /// The first slot and how many arguments are placed.
    call: Option<(u16, u16)>,
}

/// Records a walk, the table asked `lookups_before` times before it.
pub(crate) fn record_walk(
    mutator: &mut Mutator<'_>,
    frames: Vec<(StackPosition, Option<StackPosition>)>,
    entered_by_call: bool,
    lookups_before: u64,
) {
    use crate::jit::stubs::{BlockWord, ExitKind};

    let lookups = mutator.jit.return_lookups.get() - lookups_before;
    let kind = mutator.jit.block.get(BlockWord::ExitKind.index());
    // `walk_exit` answers 0 for an entry the run loop pushed with nothing
    // above it, and the stub materializes nothing.
    let materializing = frames.len() > 1 || entered_by_call;
    let (registers, ends) = frames.into_iter().unzip();
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        recorder.walks.push(RecordedWalk {
            registers,
            ends,
            refused: kind == ExitKind::PushRefused as u64,
            returned: kind == ExitKind::LeftAtReturn as u64,
            entered_by_call,
            lookups,
            lookups_before,
            exits: recorder.exits.len(),
        });
        recorder.materializing = materializing;
    }
}

/// Adds the frames an exit left standing to its walk, which found the callee of
/// the first alone (`held::innermost_stretch`).
fn read_the_last_walk(mutator: &mut Mutator<'_>) {
    let before = mutator.jit.return_lookups.get();
    let frames = crate::jit::held::innermost_stretch(mutator);
    let lookups = mutator.jit.return_lookups.get() - before;
    let exits = mutator
        .jit
        .recorder
        .as_ref()
        .map(|recorder| recorder.exits.len());
    if let Some(recorder) = mutator.jit.recorder.as_mut()
        && let Some(walk) = recorder.walks.last_mut()
        && Some(walk.exits) == exits
        && let Some(frames) = frames
        && walk.registers.last() == Some(&frames[0].0)
    {
        walk.lookups += lookups;
        for (registers, end) in frames.into_iter().skip(1) {
            walk.registers.push(registers);
            walk.ends.push(end);
        }
    }
}

/// Records that every frame of the last walk, if this exit made one, is
/// materialized.
pub(crate) fn record_walk_end(mutator: &mut Mutator<'_>) {
    let lookups = mutator.jit.return_lookups.get();
    if let Some(recorder) = mutator.jit.recorder.as_mut()
        && std::mem::take(&mut recorder.materializing)
        && let Some(walk) = recorder.walks.last_mut()
    {
        walk.lookups = lookups - walk.lookups_before;
    }
}

/// A cut that reached its home.
struct RecordedCut {
    /// The frames above the home, and how many of them ran optimized code.
    passed: usize,
    optimized: usize,
    /// How often it asked the return addresses' table.
    lookups: u64,
}

/// Records a cut that passed `passed` frames above its home, `optimized` of
/// them in optimized code.
pub(crate) fn record_cut(
    mutator: &mut Mutator<'_>,
    (passed, optimized): (usize, usize),
    lookups: u64,
) {
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        recorder.cuts.push(RecordedCut {
            passed,
            optimized,
            lookups,
        });
    }
}

/// A send a leaf decided or ran.
struct LeafSend {
    code: Option<CodeId>,
    program_counter: usize,
    selector: Symbol,
    inlined: bool,
    /// Whether the leaf fills the sites of the code the send is in.
    fills_its_own_sites: bool,
}

/// What an exit made of one block optimized code eliminated, as the
/// stack reads right after.
#[derive(Debug, Clone, Copy)]
struct RecordedBlock {
    /// How many registers it was written into, and of how many scopes.
    registers: usize,
    scopes: usize,
    /// Whether every one of them reads back the one closure.
    one_object: bool,
    /// Whether the closure's captured frame is its home's activation's
    /// frame object, married to it.
    home_married: bool,
    /// The body of its home's activation.
    home: CodeId,
    /// Where its home's activation stands: at the send it waits for, or at the
    /// instruction the exit left it at.
    home_program_counter: usize,
    /// Whether a scope of the chain runs the block, its activation's
    /// closure the one made.
    run_by_a_scope: bool,
    /// Whether its frame lies below the innermost the exit left.
    below: bool,
}

/// Records the block the exit made, `closure`, over `home`: the words that
/// hold it and the frames of the activations that run it, in a frame
/// `below` the innermost or not, as the stack reads it.
pub(crate) fn record_block<'gc>(
    mutator: &mut Mutator<'gc>,
    (holders, runs): (
        &[crate::heap::walk::StackPosition],
        &[crate::heap::walk::PhysicalFrame],
    ),
    closure: crate::heap::ObjectReference<'gc>,
    home: ActivationReference,
    below: bool,
) {
    if mutator.jit.recorder.is_none() {
        return;
    }
    let heap = &mutator.heap;
    let bits = heap.machine_word_of(crate::Value::object(closure));
    // The scope a word lies in: the innermost whose frame reaches it, down to
    // the block's home and to compiled frames that stand, whose scopes may be
    // unread.
    let scopes: std::collections::HashSet<Option<usize>> = holders
        .iter()
        .map(|slot| {
            let mut cursor = crate::heap::walk::ScopeCursor::innermost(heap)?;
            let mut position = 0;
            loop {
                let activation = cursor.activation()?;
                let base = heap.activation_register_base(activation);
                let base = crate::heap::Heap::register_base_position(base);
                if base.register_at(*slot).is_some() {
                    return Some(position);
                }
                if activation.same(home) || heap.returns_into_standing(activation) {
                    return None;
                }
                position += 1;
                cursor = cursor.below(heap)?;
            }
        })
        .collect();
    let recorded = RecordedBlock {
        registers: holders.len(),
        scopes: scopes.len(),
        one_object: holders.iter().all(|slot| heap.walked_word(*slot) == bits),
        home_married: heap
            .activation_reified(home)
            .zip(heap.closure_captured_frame(closure))
            .is_some_and(|(married, captured)| {
                heap.frame_object(married).same(heap.frame_object(captured))
            }),
        home: heap.activation_code_id(home),
        home_program_counter: heap.activation_program_counter(home),
        run_by_a_scope: runs.iter().any(|frame| {
            heap.activation_closure(heap.machine_activation_at(*frame))
                .is_some_and(|running| running.same(closure))
        }),
        below,
    };
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        let resumed_before = recorder.resumptions.len();
        recorder.blocks.push((resumed_before, recorded));
    }
}

/// The stack an exit left, innermost first, as the run loop found it, how
/// many activations the heap counted live, and whether the exit left an
/// inlined scope of optimized code (`JitState::exited_physical`).
struct RecordedExit {
    frames: Vec<RecordedFrame>,
    depth: usize,
    /// The activations the depth limit counts (`Heap::counted_depth`).
    counted: usize,
    /// The bits of each frame's first argument, as `frames` lists them;
    /// `None` for one that takes none.
    #[cfg_attr(
        not(debug_assertions),
        expect(dead_code, reason = "the stress modes' tests alone read it")
    )]
    first_arguments: Vec<Option<u64>>,
    inlined: bool,
    /// Whether the exit is a trap.
    trapped: bool,
    /// Where each frame lies, as `frames` lists them.
    placements: Vec<Placement>,
}

/// One activation as an observer reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecordedFrame {
    selector: Option<Symbol>,
    code: CodeId,
    program_counter: usize,
    compiled: bool,
    /// Whether its current class is its receiver's class; `None` for a
    /// receiver that is no object, or none yet.
    class_is_the_receiver_s: Option<bool>,
}

fn describe<'gc>(heap: &Heap<'gc>, scope: ScopeCursor<'gc>) -> RecordedFrame {
    // An inlined block's activation names no closure until its exit made it:
    // whether it is a method's is asked of its body.
    let code = scope.code_id(heap);
    let selector = heap.code_method(code).map(|method| method.selector);
    let reads = scope.compiled().map(|running| heap.read_scope(running));
    let class_is_the_receiver_s = if reads.is_none_or(|read| read.runs_on_objects()) {
        let class = scope.current_class(heap);
        let object = scope.receiver(heap).as_object();
        object.map(|object| class.is_some_and(|class| class.same(heap.object_class(object))))
    } else {
        None
    };
    RecordedFrame {
        selector,
        code,
        program_counter: scope.program_counter(heap) as usize,
        compiled: scope.is_compiled(heap),
        class_is_the_receiver_s,
    }
}

thread_local! {
    /// Whether an `UncompiledCalleesLeave` lives.
    static CALLS_LEAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether an `UncompiledCalleesLeave` lives.
pub(super) fn uncompiled_callees_leave() -> bool {
    CALLS_LEAVE.get()
}

/// While it lives, each call of a callee without machine code is an exit, for
/// the tests of the walk that begins at one.
pub(super) struct UncompiledCalleesLeave;

impl UncompiledCalleesLeave {
    pub(super) fn at_each_call() -> Self {
        CALLS_LEAVE.set(true);
        Self
    }
}

impl Drop for UncompiledCalleesLeave {
    fn drop(&mut self) {
        CALLS_LEAVE.set(false);
    }
}

/// Records the stack an exit left, from `innermost` down to the bottom;
/// `inlined` when it left an inlined scope, `trapped` when it is a trap.
pub(crate) fn record_exit(
    mutator: &mut Mutator<'_>,
    innermost: ActivationReference,
    inlined: bool,
    trapped: bool,
) {
    if mutator.jit.recorder.is_none() {
        return;
    }
    // The whole stack is recorded, those frames too that the exit left
    // standing in machine code, each read where it stands.
    read_the_last_walk(mutator);
    crate::jit::held::read_all(mutator);
    let mut frames = Vec::new();
    let mut first_arguments = Vec::new();
    let mut placements = Vec::new();
    let innermost = ScopeCursor::standing(innermost);
    for scope in std::iter::successors(Some(innermost), |scope| scope.below(&mutator.heap)) {
        frames.push(describe(&mutator.heap, scope));
        let code = scope.code(&mutator.heap);
        let program_counter = scope.program_counter(&mutator.heap);
        placements.push(Placement {
            registers: scope.position(&mutator.heap).expect("it is on the stack"),
            is_block: code.kind == CodeKind::Block,
            is_initializer: code.kind == CodeKind::Initializer,
            argument_count: code.argument_count,
            call: crate::jit::sends::call_slots(&code, program_counter)
                .map(|slots| (slots.argument_base, slots.argument_count)),
        });
        first_arguments.push((code.argument_count > 0).then(|| match scope.compiled() {
            Some(running) => match mutator.heap.read_scope(running).held(0) {
                Some(ReadRegister::Value(value)) => mutator.heap.machine_word_of(value),
                Some(ReadRegister::Double(_) | ReadRegister::Block) | None => {
                    crate::heap::Word::DEAD_REGISTER_BITS
                }
            },
            None => {
                let base = (mutator.heap).activation_register_base(scope.standing_activation());
                mutator.heap.frame_word_bits(base, 0)
            }
        }));
    }
    let depth = mutator.heap.activation_depth();
    let counted = mutator.heap.counted_depth();
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        recorder.exits.push(RecordedExit {
            frames,
            depth,
            counted,
            first_arguments,
            inlined,
            trapped,
            placements,
        });
    }
}

/// Records the frame `activation` going on in its body's baseline code at
/// `program_counter`, entering it at `entry` -- returned to
/// (`jit::resumed`) or switched into at a backward jump
/// (`jit::back_edge_ready`) -- and whether that code is the body's twin.
pub(crate) fn record_resumption(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    program_counter: u32,
    entry: ns_memory::CodeOffset,
) {
    let code = mutator.heap.activation_code_id(activation);
    let twin = mutator
        .jit
        .zone
        .as_ref()
        .map(|zone| zone.writer.zone().executable_address(entry))
        .and_then(|address| mutator.jit.body_of(address))
        .is_some_and(|installed| installed.reifies);
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        let exits = recorder.exits.len();
        recorder
            .resumptions
            .push((exits, code, program_counter, twin));
    }
}

/// Records the frame `activation`, which stopped in machine code, going on
/// interpreted at `program_counter` for the safepoint requested by the time it
/// was returned to.
pub(crate) fn record_left_interpreted(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    program_counter: usize,
) {
    let program_counter = u32::try_from(program_counter).expect("a small body");
    let code = mutator.heap.activation_code_id(activation);
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        let before = (recorder.exits.len(), recorder.blocks.len());
        recorder
            .left_interpreted
            .push((before.0, before.1, code, program_counter));
    }
}

/// Records the switch of `innermost` into the optimized copy of
/// `physical`, which inlined the `inlined` activations between them.
pub(crate) fn record_optimized_switch(
    mutator: &mut Mutator<'_>,
    innermost: ActivationReference,
    physical: ActivationReference,
    inlined: u16,
) {
    let switch = (
        mutator.heap.activation_code_id(innermost),
        mutator.heap.activation_code_id(physical),
        inlined,
        mutator.heap.retains_registers(physical),
    );
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        recorder.optimized_switches.push(switch);
    }
}

/// Records the send of `selector` a leaf decides or runs, whose call returns
/// at `return_address`.
pub(crate) fn record_leaf_send(mutator: &mut Mutator<'_>, return_address: u64, selector: Symbol) {
    let address = super::materialize::return_address_of(return_address);
    let call = (mutator.jit.return_call(address)).expect("a leaf's send returns after a call");
    let installed = (mutator.jit.returned_into(&call)).expect("a call returns into a body");
    let running = mutator.jit.running_at(&installed, address);
    let code = mutator.heap.minted_code_id(&running.code);
    let own_base = mutator.caches.known_base(&running.code);
    if let Some(recorder) = mutator.jit.recorder.as_mut() {
        recorder.leaf_sends.push(LeafSend {
            code,
            program_counter: call.program_counter as usize,
            selector,
            inlined: running.inlined.is_some(),
            fills_its_own_sites: own_base == Some(running.feedback_base),
        });
    }
}

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// `outer:` sends `middle:`, which the plan inlines into `outer:`'s
/// optimized code, and `middle:` sends `probe:`, which weighs more than
/// the plan inlines, so that its send is a frame node of the inlined
/// scope: an interrupt point inside it.
const NESTED: &str = indoc! {"
    class Subject = Object new () (
      probe: value = (
        ^value + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0
      )
      middle: value = (
        ^self probe: value
      )
      outer: value = (
        ^self middle: value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `middle:` sends `three` to receivers of more classes than a site's
/// entries hold, inside its scope inlined into `outer:`: with a global cache
/// of two entries the send keeps missing, and its miss leaf decides it as
/// `middle:`'s.
const LEAF_IN_A_CALLEE: &str = indoc! {"
    class Subject = Object new (
      |
        receivers = {First new. Second new. Third new. Fourth new. Fifth new. Sixth new}.
      |
    ) (
      class First = Object new () (
        public three = (
          ^3
        )
      )
      class Second = Object new () (
        public three = (
          ^3
        )
      )
      class Third = Object new () (
        public three = (
          ^3
        )
      )
      class Fourth = Object new () (
        public three = (
          ^3
        )
      )
      class Fifth = Object new () (
        public three = (
          ^3
        )
      )
      class Sixth = Object new () (
        public three = (
          ^3
        )
      )
      middle: value = (
        ^value + (receivers at: value \\\\ 6 + 1) three
      )
      outer: value = (
        ^self middle: value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `ask:`, inlined into `outer:`, sends `probe:` to its enclosing object,
/// an `Outer` over one of more superclasses than a site's entries hold:
/// with a global cache of two entries the send keeps missing, and its miss
/// leaf looks `probe:` up from the class `ask:` runs at. From the class
/// `outer:` runs at it would find the module's `probe:`.
const LEXICAL_LEAF_IN_A_CALLEE: &str = indoc! {"
    class Subject = Object new (
      |
        public inners = {
          First new inner.
          Second new inner.
          Third new inner.
          Fourth new inner.
          Fifth new inner.
          Sixth new inner
        }.
      |
    ) (
      class One = Object new () (
        public share = (
          ^1
        )
      )
      class Two = Object new () (
        public share = (
          ^2
        )
      )
      class Three = Object new () (
        public share = (
          ^3
        )
      )
      class Four = Object new () (
        public share = (
          ^4
        )
      )
      class Five = Object new () (
        public share = (
          ^5
        )
      )
      class Six = Object new () (
        public share = (
          ^6
        )
      )
      class Outer = Object new () (
        class Inner = Object new () (
          public ask: value = (
            ^probe: value
          )
        )
        public inner = (
          ^Inner new
        )
        private probe: value = (
          ^value + self share
        )
      )
      class First = One new <: Outer new () ()
      class Second = Two new <: Outer new () ()
      class Third = Three new <: Outer new () ()
      class Fourth = Four new <: Outer new () ()
      class Fifth = Five new <: Outer new () ()
      class Sixth = Six new <: Outer new () ()
      class Caller = Object new () (
        public outer: value = (
          ^(inners at: value \\\\ 6 + 1) ask: value
        )
      )
      private probe: value = (
        ^value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          caller = Caller new.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (caller outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// Whether the environment turns the stress mode `COMPACT_CODE` on.
fn the_stress_mode_compact_code_is_on() -> bool {
    StressMode::CompactCode.is_on_in_environment()
}

/// What `run_recording` answers: the run's answer, what was recorded, the
/// code id and program counter of each send asked for, and the
/// activations the depth limit counted before the run.
struct Recording {
    answer: i64,
    recorder: Recorder,
    sends: Vec<(CodeId, usize)>,
    counted_before: usize,
}

/// `source`'s `run`, the JIT on whatever the environment says, every body
/// compiled at its first entry and optimized at its first spend -- and,
/// under `deopt`, its optimized code leaving at every n-th interrupt
/// point -- with the recorder on: the answer, what was recorded, the code
/// ids and the program counter of the one send of each of `sends`, a
/// selector of a body and the selector it sends, and the counted depth
/// before the run.
fn run_recording(source: &str, deopt: bool, sends: &[(&str, &str)]) -> Recording {
    run_recording_after(source, (false, deopt), sends)
}

/// `run_recording`, `run` run once before with nothing recorded when
/// `warmed`, no body optimized by a stress mode of the test's or of the
/// process, so that the caches hold what every send of a run reaches before
/// the first body is optimized.
fn run_recording_after(
    source: &str,
    (warmed, deopt): (bool, bool),
    sends: &[(&str, &str)],
) -> Recording {
    run_recording_configured(source, (warmed, deopt), sends, |_| {})
}

/// The stress mode `SUSPEND_FRAMES` off, for a test of how a frame below an
/// exit goes on in machine code: a suspended sender is resumed on the stack
/// by the run loop and goes on interpreted. Which senders that takes is the
/// schedule's: alone the mode suspends at about every other safepoint, and
/// under some seeds leaves none of the frames such a test looks for; beside
/// a mode that collects, the traced size stays so small that the suspension
/// comes at every safepoint and leaves none at all.
#[cfg_attr(
    not(debug_assertions),
    expect(unused_variables, reason = "only a debug build has the mode")
)]
fn never_suspended(interpreter: &mut Interpreter) {
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::SuspendFrames, false);
}

/// The stress mode `INTERPRET_CALLEES` off, for a test of the frames optimized
/// code calls one another's bodies in, which it leaves to the interpreter.
#[cfg_attr(
    not(debug_assertions),
    expect(unused_variables, reason = "only a debug build has the mode")
)]
fn callees_in_machine_code(interpreter: &mut Interpreter) {
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::InterpretCallees, false);
}

/// `run_recording_after`, the interpreter set up by `configure` before the
/// module is loaded, the instance made by `usingPlatform:` where the module
/// declares it.
fn run_recording_configured(
    source: &str,
    (warmed, deopt): (bool, bool),
    sends: &[(&str, &str)],
    configure: impl FnOnce(&mut Interpreter),
) -> Recording {
    run_recording_prepared(source, (warmed, deopt), sends, configure, |_| {})
}

/// `run_recording_configured`, `prepare` given the interpreter right before the
/// recorded run, once the stress modes that run has on are set.
fn run_recording_prepared(
    source: &str,
    (warmed, deopt): (bool, bool),
    sends: &[(&str, &str)],
    configure: impl FnOnce(&mut Interpreter),
    prepare: impl FnOnce(&mut Interpreter),
) -> Recording {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    // The runs' feedback is what the compiles read: the stress mode
    // `CLEAR_CACHES` would vacate it at the runs' safepoints.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    // The stress mode `STEP_DEBUGGER` is off for the same reason: a body a
    // step's one-shot breakpoints patched loses its machine code and every copy
    // that inlined it.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::StepDebugger, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    configure(&mut interpreter);
    let class = interpreter.load_module(&resolved);
    let instance = if source.contains("usingPlatform:") {
        let platform = interpreter.platform();
        expect_ok(
            interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
            "usingPlatform:",
        )
    } else {
        expect_ok(interpreter.instantiate(&class, &[]), "instantiate")
    };
    if warmed {
        // Under the stress mode `OPTIMIZE_EARLY` this run would optimize each
        // body before its caches hold what the plans of the recorded run read.
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
    }
    if deopt {
        interpreter.set_stress(StressMode::ForceDeopts, true);
    } else {
        interpreter.set_stress(StressMode::OptimizeEarly, true);
    }
    prepare(&mut interpreter);
    let counted_before = interpreter.enter(|mutator| {
        mutator.jit.recorder = Some(Recorder::default());
        mutator.heap.counted_depth()
    });
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let answer = interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        crate::ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run: expected a small integer"),
    });
    let (recorder, sends) = interpreter.enter(|mutator| {
        let recorder = mutator.jit.recorder.take().expect("recording");
        let sends = sends
            .iter()
            .map(|(body, sent)| {
                let code = crate::interpreter::method_code(
                    mutator,
                    &class,
                    MethodSide::Instance,
                    Symbol::intern(body),
                )
                .expect("the method");
                let program_counter = code
                    .instructions()
                    .iter()
                    .position(|instruction| match instruction {
                        crate::bytecode::Instruction::SendPublic { selector, .. }
                        | crate::bytecode::Instruction::SendLexical { selector, .. } => {
                            *selector == Symbol::intern(sent)
                        }
                        _ => false,
                    })
                    .expect("the send");
                (mutator.heap.code_id(&code), program_counter)
            })
            .collect();
        (recorder, sends)
    });
    Recording {
        answer,
        recorder,
        sends,
        counted_before,
    }
}

/// The sum `NESTED` and `LEAF_IN_A_CALLEE` answer, `addend` added to
/// every index below 3,000.
fn sum_of_indices(addend: i64) -> i64 {
    (0..3000).map(|index| index + addend).sum()
}

/// Under the stress mode `FORCE_DEOPTS` optimized code leaves at its interrupt
/// points, among them the send of `probe:` inside `middle:`'s scope
/// inlined into `outer:`: there the exit leaves two activations of the
/// one physical frame, each read as an interpreter's -- `middle:` the
/// innermost, at its `probe:` send, its caller `outer:`, at its `middle:`
/// send, each its own body -- and the heap counts every activation the
/// stack holds, the scope among them: live, and against the depth limit
/// exactly as the interpreter counts there, `run`, `outer:` and `middle:`
/// above what counted before the run, whatever a stress mode suspended.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn an_exit_inside_an_inlined_callee_leaves_two_interpreted_frames() {
    let Recording {
        answer,
        recorder,
        sends,
        counted_before,
    } = run_recording(
        NESTED,
        true,
        &[("middle:", "probe:"), ("outer:", "middle:")],
    );
    assert_eq!(answer, sum_of_indices(0));
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others is constant enough that no exit falls inside
    // the inlined scope to observe. The answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    let [(middle, probe_send), (outer, middle_send)] = sends[..] else {
        panic!("two sends");
    };
    let inside: Vec<&RecordedExit> = recorder
        .exits
        .iter()
        .filter(|exit| {
            exit.inlined
                && exit.frames.len() >= 2
                && exit.frames[0].selector == Some(Symbol::intern("middle:"))
                && exit.frames[1].selector == Some(Symbol::intern("outer:"))
        })
        .collect();
    assert!(
        !inside.is_empty(),
        "an exit inside the inlined scope, of {} exits",
        recorder.exits.len()
    );
    for exit in inside {
        let (innermost, caller) = (exit.frames[0], exit.frames[1]);
        assert_eq!(innermost.code, middle);
        assert_eq!(innermost.program_counter, probe_send);
        assert_eq!(caller.code, outer);
        assert_eq!(caller.program_counter, middle_send);
        assert_eq!(
            exit.depth,
            exit.frames.len(),
            "every activation of the stack is live, the scope among them"
        );
        assert_eq!(
            exit.counted,
            counted_before + 3,
            "the depth limit counts `run`, `outer:` and the scope `middle:`"
        );
    }
}

/// `outer:` inlines `adding:`, which sends nothing: its scope has no frame
/// node, so its copy never computes its current class. `run` adds
/// `delta` to every index below 3,000; `useFloats` makes it 3 / 2, no
/// `SmallInteger`.
const NO_FRAME_NODE: &str = indoc! {"
    class Subject = Object new (
      | delta ::= 1. |
    ) (
      adding: value = (
        ^value + delta
      )
      outer: value = (
        ^self adding: value
      )
      public useFloats = (
        delta:: 3 / 2.
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// An inlined scope with no frame node has its current class written by
/// the exit's walk alone: once `delta` is no `SmallInteger`, the addition
/// in `adding:`'s scope, inlined into `outer:`'s inlined into `run`,
/// traps, and the exit leaves both scopes' activations with their
/// receiver's class as their current class, as the interpreter's pushes
/// would have it.
// spec: vm.machine.inlined-scope-current-class
#[test]
fn the_exit_writes_the_current_class_of_a_scope_without_a_frame_node() {
    let module = ns_syntax::parse(NO_FRAME_NODE).expect("parse");
    let resolved = crate::resolve(
        module,
        NO_FRAME_NODE.into(),
        SourceOrigin::File("class.ns".into()),
    )
    .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let run = Symbol::intern("run");
    expect_ok(interpreter.send(&instance, run, &[]), "run");
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    expect_ok(interpreter.send(&instance, run, &[]), "run");
    expect_ok(
        interpreter.send(&instance, Symbol::intern("useFloats"), &[]),
        "useFloats",
    );
    interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
    let answer = expect_ok(interpreter.send(&instance, run, &[]), "run");
    let printed = interpreter.enter(|mutator| {
        let answer = mutator.fetch(&answer);
        mutator.heap.describe(answer)
    });
    assert_eq!(printed, "4503000");
    let stressed = StressMode::any_is_on_in_environment();
    if stressed {
        return;
    }
    let recorder = interpreter.enter(|mutator| mutator.jit.recorder.take().expect("recording"));
    let inside: Vec<&RecordedExit> = recorder
        .exits
        .iter()
        .filter(|exit| {
            exit.inlined
                && exit
                    .frames
                    .first()
                    .is_some_and(|frame| frame.selector == Some(Symbol::intern("adding:")))
        })
        .collect();
    assert!(
        !inside.is_empty(),
        "an exit inside the scope, of {} exits",
        recorder.exits.len()
    );
    for exit in inside {
        assert_eq!(exit.frames[0].class_is_the_receiver_s, Some(true));
        assert_eq!(exit.frames[1].class_is_the_receiver_s, Some(true));
    }
}

/// After an exit inside an inlined scope each scope the exit left is an
/// activation of its own going on in its own body's code: `middle:`, the
/// innermost, interpreted from the exit at its `probe:` send; `outer:`,
/// the scope it was inlined into, stopped at its `middle:` send and
/// resumed, once `middle:` returns, in `outer:`'s own baseline code right
/// past that send, as any frame an exit left below the innermost, but where a
/// safepoint is requested by then -- by a real request where the run loop
/// switches, by a stress mode's hold too where machine code hands on: it is
/// taken first, and `outer:` goes on interpreted at the same place. The answer
/// is the interpreter's.
// spec: vm.machine.exit-writes-every-scope
#[test]
fn each_scope_goes_on_in_its_own_baseline_code_after_an_exit() {
    let Recording {
        answer,
        recorder,
        sends,
        ..
    } = run_recording_configured(
        NESTED,
        (false, true),
        &[("middle:", "probe:"), ("outer:", "middle:")],
        never_suspended,
    );
    assert_eq!(answer, sum_of_indices(0));
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others is constant enough that no exit falls inside
    // the inlined scope to observe. The answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    let [(_, probe_send), (outer, middle_send)] = sends[..] else {
        panic!("two sends");
    };
    let after_send = u32::try_from(middle_send + 1).expect("a small body");
    let inside: Vec<usize> = (0..recorder.exits.len())
        .filter(|index| {
            let exit = &recorder.exits[*index];
            exit.inlined
                && exit.frames.len() >= 2
                && exit.frames[0].selector == Some(Symbol::intern("middle:"))
                && exit.frames[1].selector == Some(Symbol::intern("outer:"))
        })
        .collect();
    assert!(!inside.is_empty(), "an exit inside the inlined scope");
    for index in &inside {
        let exit = &recorder.exits[*index];
        assert_eq!(exit.frames[0].program_counter, probe_send);
        assert!(exit.frames[1].compiled, "`outer:` stands in machine code");
    }
    assert!(
        recorder
            .resumptions
            .iter()
            .filter(|(_, code, _, _)| *code == outer)
            .all(|(_, _, program_counter, _)| *program_counter == after_send),
        "`outer:` goes on nowhere but past its send"
    );
    // What becomes of an exit's `outer:` comes before the next such exit, which
    // a later activation of `outer:` makes: every exit's goes on in its code or
    // was left interpreted for a request, and one at least in its code.
    let nexts = inside[1..].iter().copied().chain([recorder.exits.len()]);
    let mut resumed = 0;
    for (index, next) in inside.iter().zip(nexts) {
        let own = index + 1..=next;
        if recorder
            .resumptions
            .iter()
            .any(|(exits, code, _, _)| own.contains(exits) && *code == outer)
        {
            resumed += 1;
            continue;
        }
        assert!(
            recorder
                .left_interpreted
                .iter()
                .any(|(exits, _, code, program_counter)| {
                    own.contains(exits) && (*code, *program_counter) == (outer, after_send)
                }),
            "after exit {index} `outer:` goes on in its own baseline code past its send, \
             or no request kept it from there"
        );
    }
    assert!(resumed > 0, "no `outer:` went on in its baseline code");
}

/// A leaf that decides a send inside an inlined scope decides that scope's
/// send, found by the call's return address, without a frame of it: the
/// miss leaf of `middle:`'s send of `three` reads `middle:`'s body at that
/// send, never `outer:`'s, and the answer is the interpreter's.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn a_leaf_called_from_an_inlined_scope_decides_that_scopes_send() {
    let Recording {
        answer,
        recorder,
        sends,
        ..
    } = run_recording_configured(
        LEAF_IN_A_CALLEE,
        (true, false),
        &[("middle:", "three")],
        |interpreter| interpreter.set_global_cache_size(2),
    );
    assert_eq!(answer, sum_of_indices(3));
    let [(middle, three)] = sends[..] else {
        panic!("one send");
    };
    let mut inlined = recorder
        .leaf_sends
        .iter()
        .filter(|send| send.inlined)
        .peekable();
    assert!(
        inlined.peek().is_some(),
        "a leaf decided an inlined scope's send"
    );
    for send in inlined {
        assert_eq!(send.selector, Symbol::intern("three"));
        assert_eq!(send.code, Some(middle));
        assert_eq!(send.program_counter, three, "at the send that missed");
        assert!(send.fills_its_own_sites, "and in `middle:`'s sites");
    }
}

/// The miss leaf of a lexical send inside an inlined scope starts its
/// lookup at that scope's current class, found from its receiver, never at
/// the class of the frame whose code inlined it: a lookup from there finds
/// another method.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn a_leaf_called_from_an_inlined_scope_looks_up_from_that_scopes_class() {
    let Recording {
        answer, recorder, ..
    } = run_recording_configured(
        LEXICAL_LEAF_IN_A_CALLEE,
        (true, false),
        &[],
        |interpreter| {
            interpreter.set_global_cache_size(2);
        },
    );
    assert_eq!(answer, sum_of_indices(0) + 500 * (1 + 2 + 3 + 4 + 5 + 6));
    assert!(
        recorder
            .leaf_sends
            .iter()
            .any(|send| send.inlined && send.selector == Symbol::intern("probe:")),
        "a leaf decided the inlined scope's send"
    );
}

/// `ask:` of `Inner`, inlined into `outer:`, hands an inlined `with:` a
/// block whose send of the private `probe:` goes to the enclosing object
/// of `Inner`, a `Library` over one of more superclasses than a site's
/// entries hold: with a global cache of two entries the send keeps
/// missing. The receiver's class is `Further`, which a `Holder` encloses
/// and `CLAUSE` puts above or onto `Inner`. From `Further` the lookup
/// would find the `Holder`'s `probe:`, and from the class `outer:` runs at
/// the module's.
const LEXICAL_LEAF_IN_A_BLOCK: &str = indoc! {"
    class Subject = Object new (
      |
        public inners = {
          (Holder on: First new) inner.
          (Holder on: Second new) inner.
          (Holder on: Third new) inner.
          (Holder on: Fourth new) inner.
          (Holder on: Fifth new) inner.
          (Holder on: Sixth new) inner
        }.
      |
    ) (
      class Library = Object new () (
        public class Inner = Object new () (
          with: action = (
            ^action value
          )
          public ask: value = (
            ^self with: [probe: value]
          )
        )
        private probe: value = (
          ^value + self share
        )
      )
      class One = Object new () (
        public share = (
          ^1
        )
      )
      class Two = Object new () (
        public share = (
          ^2
        )
      )
      class Three = Object new () (
        public share = (
          ^3
        )
      )
      class Four = Object new () (
        public share = (
          ^4
        )
      )
      class Five = Object new () (
        public share = (
          ^5
        )
      )
      class Six = Object new () (
        public share = (
          ^6
        )
      )
      class First = One new <: Library new () ()
      class Second = Two new <: Library new () ()
      class Third = Three new <: Library new () ()
      class Fourth = Four new <: Library new () ()
      class Fifth = Five new <: Library new () ()
      class Sixth = Six new <: Library new () ()
      class Holder on: library = Object new (
        | library = library. |
      ) (
        class Further = CLAUSE
        innerClass = (
          ^library Inner
        )
        public inner = (
          ^Further new
        )
        private probe: value = (
          ^-1
        )
      )
      class Caller = Object new () (
        public outer: value = (
          ^(inners at: value \\\\ 6 + 1) ask: value
        )
        public sum = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 3000] whileTrue: [
            sum:: sum + (outer: index).
            index:: index + 1.
          ].
          ^sum
        )
      )
      private probe: value = (
        ^-2
      )
      public run = (
        ^Caller new sum
      )
    )
"};

/// The miss leaf of a lexical send inside an inlined block, whose closure
/// optimized code never made -- a compile inlines only the blocks it
/// eliminates --, starts its lookup at the class the block's home runs at,
/// a superclass of the receiver's or a mixin's level: the receiver's own
/// class and the class of the scope that inlined them find another method,
/// and each library answers a sum of its own.
// spec: vm.dispatch.cache-records-lookup
// spec: vm.machine.inlined-scope-current-class
#[test]
fn a_leaf_called_from_an_inlined_block_looks_up_from_its_home_s_class() {
    for clause in ["innerClass new () ()", "Object new <: innerClass."] {
        let Recording {
            answer, recorder, ..
        } = run_recording_configured(
            &LEXICAL_LEAF_IN_A_BLOCK.replace("CLAUSE", clause),
            (true, false),
            &[],
            |interpreter| {
                interpreter.set_global_cache_size(2);
            },
        );
        assert_eq!(
            answer,
            sum_of_indices(0) + 500 * (1 + 2 + 3 + 4 + 5 + 6),
            "{clause}"
        );
        assert!(
            recorder
                .leaf_sends
                .iter()
                .any(|send| send.inlined && send.selector == Symbol::intern("probe:")),
            "{clause}: a leaf decided the inlined block's send"
        );
    }
}

/// `outer:` inlines `ask:`, whose body is `ASK`, down to a `super` send of
/// `probe:`, which `Base` answers, in a method too heavy to be inlined as
/// well: from `outer:`'s own superclass a lookup finds another one.
const SUPER_LEAF_IN_A_CALLEE: &str = indoc! {"
    class Subject = Object new () (
      class Base = Object new () (
        public probe: value = (
          value < 0 ifTrue: [
            ^{HEAVY}
          ].
          ^value + 1
        )
      )
      class Asked = Base new () (
        public probe: value = (
          ^-1
        )
        private hidden: value = (
          ^super probe: value
        )
        with: action = (
          ^action value
        )
        public ask: value = (
          ASK
        )
      )
      class Further = Asked new () ()
      class CallerBase = Object new () (
        public probe: value = (
          ^-2
        )
      )
      class Caller = CallerBase new (
        | asked = Further new. |
      ) (
        public outer: value = (
          ^asked ask: value
        )
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          caller = Caller new.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (caller outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// The miss leaf of a `super` send inside an inlined scope starts its
/// lookup above that scope's own class, wherever the class comes from: the
/// scope's receiver, the current class of the scope that sent it a private
/// message, or, for a block's, its home's -- past a scope between the two
/// whose receiver is a `Float` the frame holds raw. No program has a scope
/// there whose receiver is a block optimized code never made: a method of
/// `Closure`'s that is inlined sends its receiver something, for which the
/// block is made. The caches are vacated once the copy is there, as an install
/// vacates them, so that the leaf decides the send.
// spec: vm.dispatch.cache-records-lookup
// spec: vm.machine.inlined-scope-current-class
#[test]
fn a_leaf_called_from_an_inlined_scope_finds_the_class_wherever_it_comes_from() {
    for (name, ask) in [
        ("the receiver's", "^super probe: value"),
        ("the sender's", "^hidden: value"),
        ("a block's home's", "^self with: [super probe: value]"),
        (
            "past a raw float",
            "| last | value asFloat * 0.5 to: value * 0.5 do: [:step | last:: super probe: value]. ^last",
        ),
    ] {
        let source = SUPER_LEAF_IN_A_CALLEE
            .replace("ASK", ask)
            .replace("HEAVY", &["0"; 60].join(". "));
        let module = ns_syntax::parse(&source).expect("parse");
        let resolved = crate::resolve(
            module,
            source.as_str().into(),
            SourceOrigin::File("test.ns".into()),
        )
        .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        // Each takes the feedback the inlining reads, or the copies.
        #[cfg(debug_assertions)]
        {
            interpreter.set_stress(StressMode::ClearCaches, false);
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_stress(StressMode::StepDebugger, false);
            interpreter.set_stress(StressMode::CompactCode, false);
            interpreter.set_stress(StressMode::SuspendFrames, false);
        }
        interpreter.set_stress(StressMode::ForceDeopts, false);
        interpreter.set_stress(StressMode::DiscardOptimized, false);
        interpreter.set_jit_enabled(true);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let run = |interpreter: &mut Interpreter| {
            let answer = expect_ok(
                interpreter.send(&instance, Symbol::intern("run"), &[]),
                "run",
            );
            let answer = interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer());
            assert_eq!(answer, Some(sum_of_indices(1)), "{name}");
        };
        run(&mut interpreter);
        interpreter.set_stress(StressMode::OptimizeEarly, true);
        run(&mut interpreter);
        interpreter.enter(|mutator| {
            mutator.caches.invalidate();
            mutator.jit.recorder = Some(Recorder::default());
        });
        run(&mut interpreter);
        let recorder = interpreter
            .enter(|mutator| mutator.jit.recorder.take())
            .expect("recording");
        assert!(
            recorder
                .leaf_sends
                .iter()
                .any(|send| send.inlined && send.selector == Symbol::intern("probe:")),
            "{name}: a leaf decided the inlined scope's send"
        );
    }
}

/// Optimized code whose inlining nests a scope below its own refuses a
/// call whose push would leave the depth count within that one scope of
/// the depth limit word, naming the refusal as its inlining's, which
/// counts against no budget; one further from the word passes the
/// prologue, and one at the word is refused at the bound, as any call.
// spec: vm.machine.depth-count-agrees
#[test]
fn the_prologue_refuses_within_the_deepest_chain_of_the_limit() {
    use crate::heap::machine_words::MachineWord;
    use crate::jit::baseline::BodyRole;
    use crate::jit::macro_assembler::{Abi, MacroAssembler};
    use crate::jit::optimizing::{Speculation, compile_tree, tree_of_run};
    use crate::jit::stubs::MachineExit;
    use crate::jit::stubs::testing::Machine;

    let tree = tree_of_run(
        indoc! {"
            class Monomorphic = () (
              public run = (
                ^self helper: 3
              )
              public helper: number = (
                ^number + 1
              )
            )
        "},
        "run",
    );
    let optimized = compile_tree(
        &tree,
        MacroAssembler::new(Abi::host()),
        BodyRole::Method,
        false,
        Speculation::Traps,
    )
    .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
    assert_eq!(optimized.deepest_chain, 1, "`helper:` is inlined");
    let limit = 1000;
    let run_at = |depth: u64| {
        let mut machine = Machine::new();
        machine.set_machine_word(MachineWord::DepthCount, depth);
        machine.set_machine_word(MachineWord::DepthLimit, limit);
        machine.set_machine_word(MachineWord::OrdinaryStackEnd, 1 << 12);
        // An immediate receiver, whose guard no arm names: past the
        // prologue the type-case traps.
        machine.set_machine_word(
            MachineWord::CalleeReceiver,
            crate::heap::Immediate::small_integer(5)
                .expect("a SmallInteger")
                .bits(),
        );
        machine.lay_frames(0, optimized.layout.extent);
        let body = machine.install(&optimized.code);
        let leaves: [ns_memory::Leaf<()>; 4] = [|_, _| 0, |_, _| 0, |_, _| 0, |_, _| 0];
        let mut frame = vec![0u64; 1 << 12];
        machine.run_called(body, &mut frame, &mut (), &leaves).0
    };
    assert_eq!(
        run_at(limit - 1),
        MachineExit::PushRefused {
            at_the_bound: false,
            for_its_inlining: true,
        }
    );
    assert_eq!(
        run_at(limit),
        MachineExit::PushRefused {
            at_the_bound: true,
            for_its_inlining: false,
        }
    );
    assert!(
        matches!(run_at(limit - 2), MachineExit::Trap { .. }),
        "past the prologue"
    );
}

/// What the growth leaf is handed and answers, for the prologue's test.
#[derive(Default)]
struct Growth {
    extents: Vec<u64>,
}

fn refuse_growth(growth: &mut Growth, arguments: [u64; 3]) -> u64 {
    growth.extents.push(arguments[0]);
    1
}

fn no_leaf(_: &mut Growth, _: [u64; 3]) -> u64 {
    0
}

/// Optimized code's prologue holds the stack's ordinary room to the
/// deepest physical register its inlined scopes reach, not only to its
/// own window: with the room's end between the two, the call asks the
/// growth leaf for the inlined extent, and is refused when the leaf
/// makes no room; with room past it, the call goes on.
#[test]
fn the_prologue_holds_the_room_to_the_deepest_extent() {
    use crate::heap::machine_words::MachineWord;
    use crate::jit::baseline::BodyRole;
    use crate::jit::leaves::Leaf;
    use crate::jit::macro_assembler::{Abi, MacroAssembler};
    use crate::jit::optimizing::{Speculation, compile_tree, tree_of_run};
    use crate::jit::stubs::testing::Machine;
    use crate::jit::stubs::{BlockWord, MachineExit};

    let tree = tree_of_run(
        indoc! {"
            class Monomorphic = () (
              public run = (
                ^self helper: 3
              )
              public helper: number = (
                | a b c d e f g h |
                a:: number.
                b:: a.
                c:: b.
                d:: c.
                e:: d.
                f:: e.
                g:: f.
                h:: g.
                ^h + 1
              )
            )
        "},
        "run",
    );
    let window_end = u32::from(tree.root.facts.window_end());
    let optimized = compile_tree(
        &tree,
        MacroAssembler::new(Abi::host()),
        BodyRole::Method,
        false,
        Speculation::Traps,
    )
    .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
    assert_eq!(optimized.deepest_chain, 1, "`helper:` is inlined");
    let room = optimized.layout.room();
    assert!(room > window_end + 1, "the scope reaches past the window");
    let run_with_end = |end: u32| {
        let mut machine = Machine::new();
        machine.set_machine_word(MachineWord::DepthCount, 0);
        machine.set_machine_word(MachineWord::DepthLimit, 1000);
        machine.set_machine_word(MachineWord::OrdinaryStackEnd, u64::from(end));
        machine.set_machine_word(
            MachineWord::CalleeReceiver,
            crate::heap::Immediate::small_integer(5)
                .expect("a SmallInteger")
                .bits(),
        );
        machine.lay_frames(0, optimized.layout.extent);
        let body = machine.install(&optimized.code);
        let mut leaves: Vec<ns_memory::Leaf<Growth>> = vec![no_leaf; Leaf::GrowStack as usize + 1];
        leaves[Leaf::GrowStack as usize] = refuse_growth;
        let mut frame = vec![0u64; 1 << 12];
        let mut growth = Growth::default();
        let (exit, block) = machine.run_called(body, &mut frame, &mut growth, &leaves);
        let origin = block[BlockWord::StackOrigin.index()];
        let extents: Vec<u64> = growth.extents.iter().map(|end| origin - end).collect();
        (exit, extents)
    };
    let (exit, extents) = run_with_end(window_end + 1);
    assert_eq!(
        exit,
        MachineExit::PushRefused {
            at_the_bound: false,
            for_its_inlining: false,
        },
        "no room made for the inlined scope"
    );
    assert_eq!(
        extents,
        vec![u64::from(room) * 8],
        "the room of the rebuilt frames asked for"
    );
    let (exit, extents) = run_with_end(room);
    assert!(
        matches!(exit, MachineExit::Trap { .. }),
        "past the prologue"
    );
    assert!(extents.is_empty(), "room enough");
}

/// `outer:` inlines `helper:`, whose locals reach past `outer:`'s own
/// window, so that its copy's deepest extent lies above the window end
/// of the frame a push of `outer:` makes.
const ROOM_AT_A_PUSH: &str = indoc! {"
    class Subject = Object new () (
      helper: number = (
        | a b c d e f g h |
        a:: number.
        b:: a.
        c:: b.
        d:: c.
        e:: d.
        f:: e.
        g:: f.
        h:: g.
        ^h + 1
      )
      public outer: number = (
        ^self helper: number
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// The run loop's push of a body whose optimized copy inlines enters the
/// copy only where the frame has the room its inlined scopes reach
/// (`jit::entered`): with every push seating the ordinary end at the
/// pushed frame's window end, each host send of `outer:` goes on in its
/// baseline code, whose call of `helper:` grows the stack first, and
/// nothing is written past the seated end -- where entering the copy
/// would write `helper:`'s registers -- and every answer is the
/// interpreter's. Without the seat the same sends run the copy, which
/// grows nothing.
// spec: vm.machine.back-into-optimized-code
#[test]
fn a_push_enters_no_copy_whose_inlined_scopes_pass_the_stack_s_end() {
    let module = ns_syntax::parse(ROOM_AT_A_PUSH).expect("parse");
    let resolved = crate::resolve(
        module,
        ROOM_AT_A_PUSH.into(),
        SourceOrigin::File("room.ns".into()),
    )
    .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let outer = Symbol::intern("outer:");
    let send_outer = |interpreter: &mut Interpreter, number: i64| {
        let argument = interpreter.stash(crate::Value::small_integer(number));
        let answer = expect_ok(interpreter.send(&instance, outer, &[argument]), "outer:");
        interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer())
    };
    // The caches fill before `outer:` is optimized, so that its copy
    // inlines what its send reached.
    let run = |interpreter: &mut Interpreter| {
        let answer = expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer())
    };
    let sum: i64 = (1..=3000).sum();
    assert_eq!(run(&mut interpreter), Some(sum));
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    assert_eq!(run(&mut interpreter), Some(sum));
    let stressed = StressMode::any_is_on_in_environment();
    let inlined = interpreter.jit_inlined_bodies(&class, MethodSide::Instance, outer);
    if !stressed {
        assert_eq!(inlined, 1, "`outer:`'s copy inlines `helper:`");
        let before = interpreter.jit_statistics();
        assert_eq!(send_outer(&mut interpreter, 41), Some(42));
        let after = interpreter.jit_statistics();
        assert_eq!(
            after.stack_growths, before.stack_growths,
            "without the seat the copy runs, inlining the call"
        );
    }
    interpreter.enter(|mutator| mutator.heap.set_seat_ordinary_end_at_top(true));
    let before = interpreter.jit_statistics();
    for number in 0..10 {
        assert_eq!(send_outer(&mut interpreter, number), Some(number + 1));
    }
    let after = interpreter.jit_statistics();
    let disturbances = interpreter.enter(|mutator| {
        mutator.heap.set_seat_ordinary_end_at_top(false);
        mutator.heap.seat_disturbances()
    });
    assert_eq!(
        disturbances, 0,
        "nothing is written past a seated ordinary end before the stack grows"
    );
    if !stressed {
        assert!(
            after.stack_growths > before.stack_growths,
            "baseline code's call of `helper:` grows the stack: {} to {}",
            before.stack_growths,
            after.stack_growths
        );
    }
}

/// `outer:` inlines `middle:` and that `inner:`, whose frames the interpreter
/// lays one past the other, `inner:`'s of more variables; its code has words
/// for few values. `inner:` goes on in a way no run took where its argument is
/// past 5000.
#[cfg(debug_assertions)]
const REBUILT_AT_THE_END: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      same: value = (
        ^value
      )
      inner: number = (
        | a b c d |
        a:: number.
        b:: a.
        c:: b.
        d:: c.
        ^number > 5000 ifTrue: [self same: d] ifFalse: [d]
      )
      middle: number = (
        | mine |
        mine:: number + 1.
        ^(self inner: number) + mine
      )
      public outer: number = (
        | own |
        own:: number * 2.
        ^(self middle: number) + own
      )
      public run: number = (
        | sum ::= 0. |
        1 to: 20 do: [:index | sum:: sum + (self outer: number)].
        ^sum
      )
    )
"};

/// The interpreter's frames, which an exit writes in the place of one that
/// holds what its code uses, find their room at the stack's end: the copy is
/// entered only where the larger of the two fits, and so a trap in the
/// innermost of three scopes writes no word past the seated end.
#[cfg(debug_assertions)]
// spec: vm.machine.exit-writes-every-scope
// spec: vm.machine.raw-area
#[test]
fn the_frame_holds_its_rebuilt_size() {
    let mut subject =
        super::standing_tests::Subject::new(REBUILT_AT_THE_END, Lowering::Optimized, true);
    subject.warm("run:", 5, 20 * 21);
    let stressed = a_stress_mode_is_on();
    if !stressed {
        let id = subject.code("outer:");
        subject.interpreter.enter(|mutator| {
            let code = mutator.heap.code(id).expect("it lives");
            let layout = (mutator.jit.bodies.iter())
                .find(|body| {
                    let is_it =
                        (body.code.upgrade()).is_some_and(|each| std::rc::Rc::ptr_eq(&each, &code));
                    is_it && body.is_entrant() && body.tier == super::Tier::Optimized
                })
                .expect("its copy")
                .layout;
            let window = u32::from(crate::jit::sends::window_end(&code));
            assert!(
                layout.extent < window && window < layout.rebuilt,
                "{layout:?}"
            );
        });
    }
    // Where there is room the way is a trap of the copy, which stays after one.
    let ran = subject.send("outer:", 8000);
    assert_eq!(ran.answer, 32_001);
    let written = ran.after.inlined_frames_materialized - ran.before.inlined_frames_materialized;
    assert!(stressed || written >= 2, "{:?} {:?}", ran.before, ran.after);
    // The end at the interpreter's frame of `outer:`, past the copy's own.
    (subject.interpreter).enter(|mutator| mutator.heap.set_seat_ordinary_end_at_top(true));
    let trapping = subject.send("outer:", 6000).answer;
    let disturbances = subject.interpreter.enter(|mutator| {
        mutator.heap.set_seat_ordinary_end_at_top(false);
        mutator.heap.seat_disturbances()
    });
    assert_eq!(trapping, 24_001);
    assert_eq!(disturbances, 0, "no word was written past the seated end");
}

/// A loop with a call each turn, round which thirty variables live, given their
/// values in the reverse of the order they are declared in: more than there are
/// words below the interpreter's registers, so that the slots lie over those,
/// each over the register of another variable.
#[cfg(debug_assertions)]
fn a_loop_whose_slots_lie_over_the_registers(floats: bool) -> String {
    let names: Vec<String> = (0..30u8)
        .map(|each| format!("v{}", char::from(b'a' + each % 26)) + if each < 26 { "" } else { "x" })
        .collect();
    let assigned: String = (names.iter().enumerate().rev())
        .map(|(number, name)| {
            let value = if floats {
                format!("number * {number}.5e130")
            } else {
                format!("number + {number}")
            };
            format!("    {name}:: {value}.\n")
        })
        .collect();
    let summed: String = (names.iter().enumerate())
        .map(|(number, name)| {
            let share = if floats {
                format!("(({name} * 2.0e-130) asInteger)")
            } else {
                name.clone()
            };
            format!("    sum:: (sum * 3 + ({share} * {number})) \\\\ 1000003.\n")
        })
        .collect();
    format!(
        "class Subject usingPlatform: platform = Object new () (\n\
         \x20 public next: value = (\n    ^value + 1\n  )\n\
         \x20 public run: number = (\n    | {} index ::= 0. sum ::= 0. |\n{assigned}\
         \x20   [index < 200] whileTrue: [index:: self next: index].\n{summed}    ^sum\n  )\n\
         ) : ()\n",
        names.join(" ")
    )
}

/// A frame that goes on in optimized code at a loop's head finds each value in
/// its slot though the slots lie over the registers they come from, words and
/// raw doubles alike: the entry reads a copy of the frame.
#[cfg(debug_assertions)]
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_loop_s_head_takes_in_a_frame_its_slots_lie_over() {
    for floats in [false, true] {
        let source = a_loop_whose_slots_lie_over_the_registers(floats);
        let [interpreted, compiled] = [false, true].map(|jit| {
            let mut subject =
                super::standing_tests::Subject::new(&source, Lowering::Optimized, true);
            subject.interpreter.set_jit_enabled(jit);
            let first = subject.send("run:", 7).answer;
            subject.warm("run:", 7, first);
            let switched = subject.interpreter.jit_statistics().optimized_switches;
            assert!(!jit || a_stress_mode_is_on() || switched > 0, "{floats}");
            first
        });
        assert_eq!(compiled, interpreted, "{floats}");
    }
}

/// An inlined site that only ever saw one receiver meets another: the
/// type-case traps, the trap sets the site's trapped bit, the copy is
/// retired at its second trap there, and the copy compiled again has the
/// site's send as the type-case's way for receivers without an arm, so
/// that later runs with both receivers trap there no more. Every answer
/// is the interpreter's.
#[test]
fn an_inlined_site_meeting_an_unseen_receiver_traps_and_is_recompiled_with_its_send() {
    use crate::jit::optimizing::plan::{FallThrough, Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;

    let source = indoc! {"
        class Subject = Object new (
          | other = Other new. |
        ) (
          class Other = () (
            public value: number = (
              ^number * 2
            )
          )
          public value: number = (
            ^number + 1
          )
          outer: target at: number = (
            ^target value: number
          )
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 3000] whileTrue: [
              sum:: sum + (self outer: (index < 2000 ifTrue: [self] ifFalse: [other]) at: index).
              index:: index + 1.
            ].
            ^sum
          )
        )
    "};
    let expected: i64 = (0..3000)
        .map(|index| if index < 2000 { index + 1 } else { index * 2 })
        .sum();
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    // The stress mode `STEP_DEBUGGER` is off for the same reason: a body a
    // step's one-shot breakpoints patched loses its machine code and every copy
    // that inlined it.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::StepDebugger, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
    // The traps recorded so far in `outer:at:`'s code, the inlined
    // `value:` among it.
    let traps_of_outer = |interpreter: &mut Interpreter| {
        interpreter.enter(|mutator| {
            let recorder = mutator.jit.recorder.as_ref().expect("recording");
            recorder
                .exits
                .iter()
                .filter(|exit| exit.trapped)
                .filter(|exit| {
                    exit.frames
                        .iter()
                        .any(|frame| frame.selector == Some(Symbol::intern("outer:at:")))
                })
                .count()
        })
    };
    let run = |interpreter: &mut Interpreter| {
        let answer = expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
            crate::ValueKind::SmallInteger(integer) => integer,
            _ => panic!("run: expected a small integer"),
        })
    };
    assert_eq!(run(&mut interpreter), expected);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others leaves no copy compiled for one receiver to
    // meet the other and trap. Every answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        assert_eq!(run(&mut interpreter), expected);
        assert_eq!(run(&mut interpreter), expected);
        return;
    }
    let first = interpreter.jit_statistics();
    let trapped = traps_of_outer(&mut interpreter);
    assert!(trapped >= 1, "the unseen receiver traps: {first:?}");
    assert!(
        first.made_not_entrant >= 1,
        "the copy is retired: {first:?}"
    );
    // The site trapped: the plan now sends to a receiver without an arm.
    let site_plan = interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern("outer:at:"),
        )
        .expect("the method");
        let base = mutator.caches.known_base(&code).expect("it ran");
        let tree = SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            &Limits::STANDARD,
        )
        .expect("a compiled body is snapshotted");
        let send = tree
            .root
            .instructions
            .iter()
            .position(|instruction| instruction.argument_slots().is_some())
            .expect("the send");
        let facts = tree.root.sites[send].expect("its site");
        let planned = plan(&tree, crate::jit::optimizing::Speculation::Traps);
        let fall_through = planned
            .sites
            .get(&(
                crate::jit::optimizing::plan::ScopeId::ROOT,
                u32::try_from(send).expect("small"),
            ))
            .map(|site| site.fall_through);
        (facts.trapped, fall_through)
    });
    assert!(site_plan.0, "the trap set the site's bit");
    assert_ne!(
        site_plan.1,
        Some(FallThrough::Trap),
        "no trap for an unseen receiver"
    );
    // `run`'s own copy, compiled before it saw the other receiver, traps
    // at its own speculations; `outer:at:`'s, compiled again, never.
    assert_eq!(run(&mut interpreter), expected);
    assert_eq!(run(&mut interpreter), expected);
    assert_eq!(
        traps_of_outer(&mut interpreter),
        trapped,
        "the copy compiled again traps no more"
    );
}

/// `same:` and `trueSame:` compare `nil` and `true` with their argument
/// by `==`, which `Value` answers by `=`, and `falseEquals:` compares
/// `false` by `=`: `run` sends them constants, `SmallInteger`s and an
/// object, `instances` instances of `nil`'s and `true`'s own classes,
/// `futures` futures whose values are constants and an integer, each loop
/// counting the answers that are `true`, a `true` that should be `false`
/// by a million.
const CONSTANT_COMPARES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        Future = platform kernel Future.
      |
    ) (
      class Thing = () ()
      same: value = (
        ^nil == value
      )
      trueSame: value = (
        ^true == value
      )
      falseEquals: value = (
        ^false = value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          thing = Thing new.
        |
        [index < 3000] whileTrue: [
          (self same: nil) ifTrue: [sum:: sum + 1].
          (self same: index) ifTrue: [sum:: sum + 1000000].
          (self same: thing) ifTrue: [sum:: sum + 1000000].
          (self trueSame: true) ifTrue: [sum:: sum + 10].
          (self trueSame: false) ifTrue: [sum:: sum + 1000000].
          (self trueSame: thing) ifTrue: [sum:: sum + 1000000].
          (self falseEquals: false) ifTrue: [sum:: sum + 100].
          (self falseEquals: nil) ifTrue: [sum:: sum + 1000000].
          (self falseEquals: index) ifTrue: [sum:: sum + 1000000].
          index:: index + 1.
        ].
        ^sum
      )
      public instances = (
        |
          sum ::= 0.
          index ::= 0.
          undefined = UndefinedObject new.
          truth = True new.
        |
        [index < 3000] whileTrue: [
          (self same: undefined) ifTrue: [sum:: sum + 1].
          (self trueSame: truth) ifTrue: [sum:: sum + 10].
          index:: index + 1.
        ].
        ^sum
      )
      public futures = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          (self same: (Future computing: [nil])) ifTrue: [sum:: sum + 1].
          (self same: (Future computing: [index])) ifTrue: [sum:: sum + 1000000].
          (self trueSame: (Future computing: [true])) ifTrue: [sum:: sum + 10].
          (self trueSame: (Future computing: [nil])) ifTrue: [sum:: sum + 1000000].
          (self falseEquals: (Future computing: [false])) ifTrue: [sum:: sum + 100].
          (self falseEquals: (Future computing: [true])) ifTrue: [sum:: sum + 1000000].
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `CONSTANT_COMPARES`'s subject, as `subject_of` makes it.
fn constant_compares(jit: bool) -> (Interpreter, Root, Root) {
    subject_of(CONSTANT_COMPARES, jit)
}

/// `source`'s subject, the JIT on whatever the environment says and,
/// under `jit`, every body compiled at its first entry and optimized at
/// its first spend, with the recorder on; and its class.
fn subject_of(source: &str, jit: bool) -> (Interpreter, Root, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    // The runs' feedback is what the compiles read: the stress mode
    // `CLEAR_CACHES` would vacate it at the runs' safepoints.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` or `STEP_DEBUGGER` patched is
    // neither optimized nor inlined.
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
    }
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_stress(StressMode::OptimizeEarly, jit);
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let instance = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
    (interpreter, class, instance)
}

/// `selector` sent to `instance`, its answer a `SmallInteger`.
fn send_for_integer(interpreter: &mut Interpreter, instance: &Root, selector: &str) -> i64 {
    let answer = expect_ok(
        interpreter.send(instance, Symbol::intern(selector), &[]),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        crate::ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

/// `nil == x` and `true == x` send `Value>>==`, whose `self = other`
/// reaches `value:sameAs:ifFail:` for the constant, and `false = x`
/// reaches it at once: the plan of each of `same:`, `trueSame:` and
/// `falseEquals:` expresses that `=` as a compare for the constant
/// receiver -- inside the inlined `==` for the first two -- declining
/// nothing as not expressed, and the optimized code answers as the
/// interpreter, `true` for an instance of `nil`'s or `true`'s own class,
/// which `=` walks.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn nil_equals_is_expressed_after_value_identity_is_inlined() {
    use crate::builtins::primitive::{Primitive, ValuePrimitive};
    use crate::jit::optimizing::plan::{AlwaysInlined, ArmPlan, Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::trace_events::InlineDecline;

    let (expected, instances) = (3000 * 111, 3000 * 11);
    let (mut interpreted, _, subject) = constant_compares(false);
    assert_eq!(
        send_for_integer(&mut interpreted, &subject, "run"),
        expected
    );
    assert_eq!(
        send_for_integer(&mut interpreted, &subject, "instances"),
        instances
    );
    let (mut interpreter, class, instance) = constant_compares(true);
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "run"),
        expected
    );
    for selector in ["same:", "trueSame:", "falseEquals:"] {
        let (declined, expressed) = interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern(selector),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            let tree = SnapshotTree::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &Limits::STANDARD,
            )
            .expect("a compiled body is snapshotted");
            let planned = plan(&tree, crate::jit::optimizing::Speculation::Traps);
            let declined: Vec<InlineDecline> = planned
                .declined
                .iter()
                .map(|declined| declined.reason)
                .collect();
            let expressed = planned
                .sites
                .values()
                .flat_map(|site| site.arms.iter())
                .filter(|(_, _, arm)| {
                    *arm == ArmPlan::Always(AlwaysInlined::Primitive(Primitive::Value(
                        ValuePrimitive::SameAs,
                    )))
                })
                .count();
            (declined, expressed)
        });
        assert!(
            !declined.contains(&InlineDecline::NotExpressed),
            "{selector}: nothing declined as not expressed: {declined:?}"
        );
        assert_eq!(expressed, 1, "{selector}: the `=` is a compare");
    }
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "instances"),
        instances
    );
}

/// A future compared with `nil`, `true` or `false` in optimized code,
/// where the compare is expressed, goes to the send, which forces it and
/// compares its value: every answer is the interpreter's, `true` for a
/// future whose value is the constant.
// spec: vm.machine.row-stub-as-leaf
// spec: vm.dispatch.future-seen-through
#[test]
fn the_constant_compare_goes_to_the_send_for_a_future() {
    let expected = 3000 * 111;
    let (mut interpreted, _, subject) = constant_compares(false);
    assert_eq!(
        send_for_integer(&mut interpreted, &subject, "futures"),
        expected
    );
    let (mut interpreter, _, instance) = constant_compares(true);
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "run"),
        expected
    );
    // Only the exits `futures` makes count: `run` met no argument the
    // compare leaves to the send, so no site of it has trapped yet.
    interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
    let first = send_for_integer(&mut interpreter, &instance, "futures");
    // The first futures met the compares in optimized code and trapped
    // there, inside `==`'s scope and at `falseEquals:`'s own `=`; a
    // stress mode of the environment may have freed or left the copies
    // before.
    let a_stress_mode_is_on = StressMode::any_is_on_in_environment();
    if !a_stress_mode_is_on {
        let trapped_in = |interpreter: &mut Interpreter, selector: &str| {
            interpreter.enter(|mutator| {
                let recorder = mutator.jit.recorder.as_ref().expect("recording");
                recorder.exits.iter().any(|exit| {
                    exit.trapped
                        && exit
                            .frames
                            .first()
                            .is_some_and(|frame| frame.selector == Some(Symbol::intern(selector)))
                })
            })
        };
        assert!(
            trapped_in(&mut interpreter, "=="),
            "a future trapped at the compare inside `==`"
        );
        assert!(
            trapped_in(&mut interpreter, "falseEquals:"),
            "a future trapped at `false =`"
        );
    }
    assert_eq!(first, expected);
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "futures"),
        expected
    );
}

/// An Array's and a String's sizes and a String's code points, read by
/// `arraySize:`, `textSize:` and `element:of:` in loops: `run` reads them
/// in range, `edges` at the indices the leaf refuses -- 0, one past the
/// size, `true`, whose word shifted as a `SmallInteger`'s would be 2 --
/// and through a future index, which the leaf sees through;
/// `wideEdges` one past a wide string's size; and `formatEdges` sizes an
/// instance of a program's subclass of `Array` and of `String`, of no
/// Array's and no string's format, which the leaves decline and the
/// superclasses refuse.
const SIZES_AND_ELEMENTS: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      class Row = Array () ()
      class Text = String () ()
      arraySize: array = (
        ^array size
      )
      textSize: text = (
        ^text size
      )
      element: index of: text = (
        ^text at: index
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          array = Array new: 5.
          text = 'forward'.
          wide = 'ΩmΣ'.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self arraySize: array) + (self textSize: text) + (self textSize: wide)
              + (self element: 1 + (index \\\\ 7) of: text)
              + (self element: 1 + (index \\\\ 3) of: wide).
          index:: index + 1.
        ].
        ^sum
      )
      public edges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + ([self element: 0 of: 'forward'] on: Error do: [:error | 1])
              + ([self element: 8 of: 'forward'] on: Error do: [:error | 10])
              + ([self element: true of: 'forward'] on: Error do: [:error | 100])
              + (self element: (Future computing: [2]) of: 'forward').
          index:: index + 1.
        ].
        ^sum
      )
      public wideEdges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + ([self element: 4 of: 'ΩmΣ'] on: Error do: [:error | 1]).
          index:: index + 1.
        ].
        ^sum
      )
      public formatEdges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + ([self arraySize: Row new] on: Error do: [:error | 1])
              + ([self textSize: Text new] on: Error do: [:error | 10]).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// Whether an exit `interpreter`'s recorder holds trapped in a scope of
/// `selector`, its innermost frame; always when a stress mode of the
/// environment is on, which may have freed or left the copies before.
fn trapped_in(interpreter: &mut Interpreter, selector: &str) -> bool {
    let a_stress_mode_is_on = StressMode::any_is_on_in_environment();
    a_stress_mode_is_on
        || interpreter.enter(|mutator| {
            let recorder = mutator.jit.recorder.as_ref().expect("recording");
            recorder.exits.iter().any(|exit| {
                exit.trapped
                    && exit
                        .frames
                        .first()
                        .is_some_and(|frame| frame.selector == Some(Symbol::intern(selector)))
            })
        })
}

/// What `SIZES_AND_ELEMENTS`'s `run` answers: each turn an Array of 5,
/// two strings of 7 and 3 code points, and the code points of `forward`
/// and of `ΩmΣ` its index names.
fn sizes_and_elements_run() -> i64 {
    let (text, wide) = ([102, 111, 114, 119, 97, 114, 100], [937, 109, 931]);
    (0..3000_usize)
        .map(|index| 5 + 7 + 3 + text[index % 7] + wide[index % 3])
        .sum()
}

/// `size` of an Array and of a String and a String's `at:` are expressed
/// in optimized code: the plan of each of `arraySize:`, `textSize:` and
/// `element:of:` inlines its row as the size or the element read,
/// declining nothing as not expressed, and the optimized code answers as
/// the interpreter.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn sizes_and_a_string_s_element_are_expressed() {
    use crate::builtins::primitive::{CollectionPrimitive, Primitive, StringPrimitive};
    use crate::jit::optimizing::plan::{AlwaysInlined, ArmPlan, Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::trace_events::InlineDecline;

    let expected = sizes_and_elements_run();
    let (mut interpreted, _, subject) = subject_of(SIZES_AND_ELEMENTS, false);
    assert_eq!(
        send_for_integer(&mut interpreted, &subject, "run"),
        expected
    );
    let (mut interpreter, class, instance) = subject_of(SIZES_AND_ELEMENTS, true);
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "run"),
        expected
    );
    for (selector, primitive) in [
        (
            "arraySize:",
            Primitive::Collection(CollectionPrimitive::Size),
        ),
        ("textSize:", Primitive::String(StringPrimitive::Size)),
        ("element:of:", Primitive::String(StringPrimitive::ElementAt)),
    ] {
        let (declined, expressed) = interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern(selector),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            let tree = SnapshotTree::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &Limits::STANDARD,
            )
            .expect("a compiled body is snapshotted");
            let planned = plan(&tree, crate::jit::optimizing::Speculation::Traps);
            let declined: Vec<InlineDecline> = planned
                .declined
                .iter()
                .map(|declined| declined.reason)
                .collect();
            let expressed = planned
                .sites
                .values()
                .flat_map(|site| site.arms.iter())
                .filter(|(_, _, arm)| *arm == ArmPlan::Always(AlwaysInlined::Primitive(primitive)))
                .count();
            (declined, expressed)
        });
        assert!(
            !declined.contains(&InlineDecline::NotExpressed),
            "{selector}: nothing declined as not expressed: {declined:?}"
        );
        assert_eq!(expressed, 1, "{selector}: the row is expressed");
    }
}

/// A String's `at:` in optimized code, where it is expressed, goes to the
/// send for every index the leaf refuses, a wide string's one past its
/// size among them, and for a future index, which the leaf sees through;
/// and a `size` met by an instance of a program's subclass of `Array` or
/// `String` goes to the send, which the leaf declines and the superclass
/// refuses: every answer is the interpreter's. Such a receiver traps at
/// the type-case's guard, since its application is not the arm's; the
/// size node's own test of the format is reached by no program, an arm's
/// guard admitting only instances of the Array's or the String's own
/// application, whose format is that row's.
// spec: vm.machine.row-stub-as-leaf
// spec: vm.dispatch.future-seen-through
#[test]
fn a_string_s_element_goes_to_the_send_at_its_bounds() {
    let (mut interpreted, _, subject) = subject_of(SIZES_AND_ELEMENTS, false);
    // Each probe in a subject of its own, whose copies `run` made: a site
    // that trapped is sent, never expressed, in every later compile.
    for (selector, expected, trapped) in [
        ("edges", 3000 * (1 + 10 + 100 + 111), &["element:of:"][..]),
        ("wideEdges", 3000, &["element:of:"][..]),
        ("formatEdges", 3000 * 11, &["arraySize:", "textSize:"][..]),
    ] {
        assert_eq!(
            send_for_integer(&mut interpreted, &subject, selector),
            expected,
            "{selector} interpreted"
        );
        let (mut interpreter, _, instance) = subject_of(SIZES_AND_ELEMENTS, true);
        assert_eq!(
            send_for_integer(&mut interpreter, &instance, "run"),
            sizes_and_elements_run()
        );
        interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
        let first = send_for_integer(&mut interpreter, &instance, selector);
        for scope in trapped {
            assert!(
                trapped_in(&mut interpreter, scope),
                "{selector}: a refused case trapped in `{scope}`"
            );
        }
        assert_eq!(first, expected, "{selector}");
        assert_eq!(
            send_for_integer(&mut interpreter, &instance, selector),
            expected,
            "{selector} again"
        );
    }
}

/// A `SmallInteger`'s bit operations, `\\` and `abs`, each in a method of
/// its own, called by `run` with two `SmallInteger`s; the edges' methods
/// call them with operands the rows' leaves decide: a shift out of the
/// range, a negative count, a zero divisor, a `LargeInteger`, an argument
/// that is no integer and a future.
const INTEGER_ROWS: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      and: left with: right = (
        ^left bitAnd: right
      )
      or: left with: right = (
        ^left bitOr: right
      )
      xor: left with: right = (
        ^left bitXor: right
      )
      shift: value left: count = (
        ^value << count
      )
      shift: value right: count = (
        ^value >> count
      )
      modulo: left by: right = (
        ^left \\\\ right
      )
      absolute: value = (
        ^value abs
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self and: index with: 12) + (self or: index with: 3)
              + (self xor: index with: 5) + (self shift: index left: 2)
              + (self shift: index right: 1) + (self modulo: index - 1000 by: 7)
              + (self absolute: 1000 - index).
          index:: index + 1.
        ].
        ^sum
      )
      public shiftEdges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + ((self shift: 1 left: 61) \\\\ 7)
              + ([self shift: 1 left: -1] on: Error do: [:error | 10])
              + (self shift: 5 right: 200)
              + ([self shift: 5 right: -1] on: Error do: [:error | 100])
              + (self shift: 7 left: (Future computing: [1])).
          index:: index + 1.
        ].
        ^sum
      )
      public moduloEdges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + ([self modulo: 7 by: 0] on: Error do: [:error | 1])
              + (self modulo: -7 by: 2)
              + (self modulo: 7 by: (Future computing: [-2]))
              + (self modulo: 100000000000000000000 by: 7).
          index:: index + 1.
        ].
        ^sum
      )
      public bitEdges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self xor: 7 with: (Future computing: [6]))
              + ([self and: 7 with: nil] on: Error do: [:error | 10])
              + ((self or: 1152921504606846975 with: 100000000000000000000) \\\\ 1000).
          index:: index + 1.
        ].
        ^sum
      )
      public absoluteEdges = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + ((self absolute: -1152921504606846976) \\\\ 1000).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// What `INTEGER_ROWS`'s `run` answers.
fn integer_rows_run() -> i64 {
    (0..3000_i64)
        .map(|index| {
            (index & 12)
                + (index | 3)
                + (index ^ 5)
                + (index << 2)
                + (index >> 1)
                + (index - 1000).rem_euclid(7)
                + (1000 - index).abs()
        })
        .sum()
}

/// A `SmallInteger`'s `bitAnd:`, `bitOr:`, `bitXor:`, `<<`, `>>`, `\\`
/// and `abs` are expressed in optimized code: the plan of each method
/// that sends one inlines its row as an integer node, declining nothing
/// as not expressed, and the optimized code answers as the interpreter.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn integer_rows_are_expressed() {
    use crate::builtins::primitive::{AnyIntegerPrimitive, IntegerPrimitive, Primitive};
    use crate::jit::integer_operations::SmallIntegerOperation;
    use crate::jit::optimizing::plan::{AlwaysInlined, ArmPlan, Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::trace_events::InlineDecline;

    let expected = integer_rows_run();
    let (mut interpreted, _, subject) = subject_of(INTEGER_ROWS, false);
    assert_eq!(
        send_for_integer(&mut interpreted, &subject, "run"),
        expected
    );
    let (mut interpreter, class, instance) = subject_of(INTEGER_ROWS, true);
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "run"),
        expected
    );
    for (selector, primitive) in [
        ("and:with:", Primitive::Integer(IntegerPrimitive::BitAnd)),
        ("or:with:", Primitive::Integer(IntegerPrimitive::BitOr)),
        ("xor:with:", Primitive::Integer(IntegerPrimitive::BitXor)),
        (
            "shift:left:",
            Primitive::Integer(IntegerPrimitive::ShiftLeft),
        ),
        (
            "shift:right:",
            Primitive::AnyInteger(AnyIntegerPrimitive::ShiftRight),
        ),
        ("modulo:by:", Primitive::Integer(IntegerPrimitive::Modulo)),
        ("absolute:", Primitive::Integer(IntegerPrimitive::Absolute)),
    ] {
        let (declined, expressed) = interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern(selector),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            let tree = SnapshotTree::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &Limits::STANDARD,
            )
            .expect("a compiled body is snapshotted");
            let planned = plan(&tree, crate::jit::optimizing::Speculation::Traps);
            let declined: Vec<InlineDecline> = planned
                .declined
                .iter()
                .map(|declined| declined.reason)
                .collect();
            let expressed = planned
                .sites
                .values()
                .flat_map(|site| site.arms.iter())
                .filter(|(_, _, arm)| *arm == ArmPlan::Always(AlwaysInlined::Primitive(primitive)))
                .count();
            // The arm is laid out as the row's node, not as its send.
            let graph = crate::jit::optimizing::build::build_inlined(
                &tree,
                &planned,
                crate::jit::optimizing::Speculation::Traps,
            );
            let nodes = graph
                .blocks
                .iter()
                .flat_map(|block| &block.nodes)
                .filter(|node| {
                    matches!(
                        node,
                        crate::jit::optimizing::graph::Node::IntegerBinary {
                            operation: SmallIntegerOperation::Row(_),
                            ..
                        }
                    )
                })
                .count();
            (declined, expressed.min(nodes))
        });
        assert!(
            !declined.contains(&InlineDecline::NotExpressed),
            "{selector}: nothing declined as not expressed: {declined:?}"
        );
        assert_eq!(expressed, 1, "{selector}: the row is expressed as its node");
    }
}

/// A `SmallInteger` row's node in optimized code goes to the send for
/// every case the row's leaf decides -- a shift out of the range, a
/// negative count, a zero divisor, a `LargeInteger`, an argument that is
/// no integer, a future, the smallest `SmallInteger`'s `abs` -- by a trap
/// that runs the send again: every answer is the interpreter's.
// spec: vm.machine.row-stub-as-leaf
// spec: vm.dispatch.future-seen-through
#[test]
fn integer_rows_go_to_the_send_at_their_edges() {
    let (mut interpreted, _, subject) = subject_of(INTEGER_ROWS, false);
    // Each probe in a subject of its own, whose copies `run` made: a site
    // that trapped is sent, never expressed, in every later compile.
    for (selector, expected, trapped) in [
        (
            "shiftEdges",
            3000 * (2 + 10 + 100 + 14),
            &["shift:left:", "shift:right:"][..],
        ),
        ("moduloEdges", 3000 * (1 + 1 - 1 + 2), &["modulo:by:"][..]),
        (
            "bitEdges",
            3000 * (1 + 10 + 911),
            &["xor:with:", "and:with:", "or:with:"][..],
        ),
        ("absoluteEdges", 3000 * 976, &["absolute:"][..]),
    ] {
        assert_eq!(
            send_for_integer(&mut interpreted, &subject, selector),
            expected,
            "{selector} interpreted"
        );
        let (mut interpreter, _, instance) = subject_of(INTEGER_ROWS, true);
        assert_eq!(
            send_for_integer(&mut interpreter, &instance, "run"),
            integer_rows_run()
        );
        interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
        let first = send_for_integer(&mut interpreter, &instance, selector);
        for scope in trapped {
            assert!(
                trapped_in(&mut interpreter, scope),
                "{selector}: a refused case trapped in `{scope}`"
            );
        }
        assert_eq!(first, expected, "{selector}");
        assert_eq!(
            send_for_integer(&mut interpreter, &instance, selector),
            expected,
            "{selector} again"
        );
    }
}

/// `arrayClass` answers `Object`'s accessor `Array`, whose fast path is
/// the builtin class, and `run` makes an Array of two with it in a loop.
const BUILTIN_CLASS_ACCESSOR: &str = indoc! {"
    class Subject usingPlatform: platform = Value new () (
      arrayClass = (
        ^Array
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self arrayClass new: 2) size.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// A builtin class's accessor is expressed in optimized code: the graph
/// of `arrayClass` loads the `Array` class from the machine words as a
/// simple node, and sends nothing, and the optimized code answers as the
/// interpreter.
// spec: vm.machine.stub-acts-as-interpreter
#[test]
fn a_builtin_class_accessor_is_expressed() {
    use crate::jit::optimizing::graph::Node;
    use crate::jit::optimizing::plan::{Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::types::BuiltinClass;

    let (mut interpreted, _, subject) = subject_of(BUILTIN_CLASS_ACCESSOR, false);
    assert_eq!(send_for_integer(&mut interpreted, &subject, "run"), 6000);
    let (mut interpreter, class, instance) = subject_of(BUILTIN_CLASS_ACCESSOR, true);
    assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 6000);
    let (loads, sends) = interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern("arrayClass"),
        )
        .expect("the method");
        let base = mutator.caches.known_base(&code).expect("it ran");
        let tree = SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            &Limits::STANDARD,
        ).expect("a compiled body is snapshotted");
        let planned = plan(&tree, crate::jit::optimizing::Speculation::Traps);
        let graph = crate::jit::optimizing::build::build_inlined(
            &tree,
            &planned,
            crate::jit::optimizing::Speculation::Traps,
        );
        let nodes = || graph.blocks.iter().flat_map(|block| &block.nodes);
        let loads = nodes()
            .filter(|node| {
                matches!(
                    node,
                    Node::BuiltinClass {
                        class: BuiltinClass::Array,
                        ..
                    }
                )
            })
            .count();
        let sends = nodes()
            .filter(|node| {
                matches!(node, Node::Frame { instruction, .. } if instruction.argument_slots().is_some())
            })
            .count();
        (loads, sends)
    });
    assert_eq!(loads, 1, "the accessor is the class's load");
    assert_eq!(sends, 0, "nothing is sent");
}

/// `make` answers `Array new: 10`, and `run` sums the sizes of the
/// Arrays it makes in a loop.
const ARRAY_NEW: &str = indoc! {"
    class Subject usingPlatform: platform = Value new () (
      make = (
        ^Array new: 10
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + make size.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `Array new:` is expressed in a copy that speculates: the graph of
/// `make` allocates the Array in a node fed by the class's load, and
/// sends nothing; a copy that speculates nothing, which never traps,
/// sends it. The optimized code answers as the interpreter.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn array_new_is_expressed() {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::graph::Node;
    use crate::jit::optimizing::plan::{Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;
    use crate::types::BuiltinClass;

    let (mut interpreted, _, subject) = subject_of(ARRAY_NEW, false);
    assert_eq!(send_for_integer(&mut interpreted, &subject, "run"), 30000);
    let (mut interpreter, class, instance) = subject_of(ARRAY_NEW, true);
    assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 30000);
    let mut counts = |speculation: Speculation| {
        interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern("make"),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            let tree = SnapshotTree::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &Limits::STANDARD,
            )
            .expect("a compiled body is snapshotted");
            let planned = plan(&tree, speculation);
            let graph = crate::jit::optimizing::build::build_inlined(&tree, &planned, speculation);
            let nodes = || graph.blocks.iter().flat_map(|block| &block.nodes);
            let classes: Vec<_> = nodes()
                .filter_map(|node| match node {
                    Node::BuiltinClass {
                        value,
                        class: BuiltinClass::Array,
                    } => Some(*value),
                    _ => None,
                })
                .collect();
            // The program counters of `make`'s own sends each node
            // stands for.
            let allocations: Vec<u32> = nodes()
                .filter_map(|node| match node {
                    Node::NewArray {
                        class,
                        program_counter,
                        ..
                    } if classes.contains(class) => Some(*program_counter),
                    _ => None,
                })
                .collect();
            let sends: Vec<u32> = nodes()
                .filter_map(|node| match node {
                    Node::Frame {
                        instruction,
                        program_counter,
                        ..
                    } if instruction.argument_slots().is_some() => Some(*program_counter),
                    _ => None,
                })
                .collect();
            (allocations, sends)
        })
    };
    let (allocations, sends) = counts(Speculation::Traps);
    assert_eq!(
        allocations.len(),
        1,
        "a speculating copy allocates the Array from the class's load"
    );
    assert!(
        sends.is_empty(),
        "a speculating copy sends nothing: {sends:?}"
    );
    let (cautious_allocations, cautious_sends) = counts(Speculation::None);
    assert!(
        cautious_allocations.is_empty(),
        "a copy that speculates nothing allocates nothing itself"
    );
    assert!(
        cautious_sends.contains(&allocations[0]),
        "a copy that speculates nothing sends `new:`: {cautious_sends:?}"
    );
}

/// `small` answers `Array new: 10`, a size machine code allocates inline,
/// and `large:` `Array new:` of the size it is given, which `run` makes
/// 300, past the sizes it allocates inline.
const ARRAY_NEW_PAST_THE_INLINE_SIZES: &str = indoc! {"
    class Subject usingPlatform: platform = Value new () (
      small = (
        ^Array new: 10
      )
      large: size = (
        ^Array new: size
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + small size + (large: 300) size.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// The program counters of the `Node::NewArray`s and of the sends the
/// graph of `selector`'s method in `class` holds, as a copy that
/// speculates compiles it from the caches' feedback, and of the callees
/// its plan declined as not expressed.
fn allocations_and_sends_of(
    interpreter: &mut Interpreter,
    class: &Root,
    selector: &str,
) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    use crate::jit::optimizing::Speculation;
    use crate::jit::optimizing::graph::Node;
    use crate::jit::optimizing::plan::{Limits, plan};
    use crate::jit::optimizing::tree::SnapshotTree;

    interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            class,
            MethodSide::Instance,
            Symbol::intern(selector),
        )
        .expect("the method");
        let base = mutator.caches.known_base(&code).expect("it ran");
        let tree = SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            &Limits::STANDARD,
        )
        .expect("a compiled body is snapshotted");
        let planned = plan(&tree, Speculation::Traps);
        let not_expressed = planned
            .declined
            .iter()
            .filter(|declined| declined.reason == crate::trace_events::InlineDecline::NotExpressed)
            .map(|declined| declined.program_counter)
            .collect();
        let graph =
            crate::jit::optimizing::build::build_inlined(&tree, &planned, Speculation::Traps);
        let nodes = || graph.blocks.iter().flat_map(|block| &block.nodes);
        let allocations = nodes()
            .filter_map(|node| match node {
                Node::NewArray {
                    program_counter, ..
                } => Some(*program_counter),
                _ => None,
            })
            .collect();
        let sends = nodes()
            .filter_map(|node| match node {
                Node::Frame {
                    instruction,
                    program_counter,
                    ..
                } if instruction.argument_slots().is_some() => Some(*program_counter),
                _ => None,
            })
            .collect();
        (allocations, sends, not_expressed)
    })
}

/// A site whose `Array new:` took a size past the ones machine code
/// allocates inline records the decline -- in both runs at the
/// interpreter's first send, before the body is compiled; the mirror
/// method leaf's recording is `tests/jit.rs`'s
/// `a_site_that_declined_the_inline_allocation_takes_no_trap`, whose
/// optimized run fails without it -- and a copy that speculates sends
/// `new:` there rather than allocating in a node that would trap on the
/// size the program already gave it, its plan declining the row as not
/// expressed, as `--print-inlining` lists it; a site that never declined
/// is still allocated inline.
// spec: vm.machine.feedback-decides-layout
// spec: vm.machine.row-stub-as-leaf
#[test]
fn a_site_that_declined_the_inline_allocation_sends_new() {
    for jit in [false, true] {
        let (mut interpreter, class, instance) = subject_of(ARRAY_NEW_PAST_THE_INLINE_SIZES, jit);
        assert_eq!(
            send_for_integer(&mut interpreter, &instance, "run"),
            3000 * 310
        );
        let (small_allocations, small_sends, small_declined) =
            allocations_and_sends_of(&mut interpreter, &class, "small");
        assert_eq!(
            small_allocations.len(),
            1,
            "jit {jit}: a site that never declined allocates inline"
        );
        assert!(small_sends.is_empty(), "jit {jit}: {small_sends:?}");
        assert!(small_declined.is_empty(), "jit {jit}: {small_declined:?}");
        let (large_allocations, large_sends, large_declined) =
            allocations_and_sends_of(&mut interpreter, &class, "large:");
        assert!(
            large_allocations.is_empty(),
            "jit {jit}: a site that declined allocates nothing inline: {large_allocations:?}"
        );
        assert_eq!(
            large_sends.len(),
            1,
            "jit {jit}: a site that declined sends `new:`"
        );
        assert_eq!(
            large_declined, large_sends,
            "jit {jit}: the plan declines the row where it is sent"
        );
    }
}

/// `make:`, inlined into `outer:`, sends `new:` to more classes than a
/// site's entries hold, `Array` among them, so that no compile expresses
/// the allocation and the send goes through its cell to the row's stub.
/// `run` asks every `Array` of a size machine code allocates inline, and
/// `large` one past them.
const ARRAY_NEW_IN_A_CALLEE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        makers = {First. Second. Third. Fourth. Fifth. Sixth. Array}.
        size ::= 1.
      |
    ) (
      class First new: count = Object new () ()
      class Second new: count = Object new () ()
      class Third new: count = Object new () ()
      class Fourth new: count = Object new () ()
      class Fifth new: count = Object new () ()
      class Sixth new: count = Object new () ()
      make: maker = (
        ^maker new: size
      )
      outer: index = (
        ^self make: (makers at: index)
      )
      public run = (
        | index ::= 0. |
        [index < 3000] whileTrue: [
          self outer: index \\\\ 7 + 1.
          index:: index + 1.
        ].
        ^(self outer: 7) size
      )
      public large = (
        size:: 300.
        ^(self outer: 7) size
      )
    )
"};

/// An `Array new:` inside an inlined scope whose size machine code does not
/// allocate inline is recorded at that scope's own site, whose code and
/// feedback base the mirror method leaf finds by the call's return
/// address.
// spec: vm.machine.feedback-decides-layout
#[test]
fn a_declined_allocation_of_an_inlined_scope_is_recorded_at_its_site() {
    let (mut interpreter, class, instance) = subject_of(ARRAY_NEW_IN_A_CALLEE, true);
    let declined = |interpreter: &mut Interpreter| {
        interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern("make:"),
            )
            .expect("the method");
            let site = code
                .instructions()
                .iter()
                .enumerate()
                .filter_map(|(program_counter, _)| code.cached_send(program_counter))
                .find(|send| send.selector == Symbol::intern("new:"))
                .expect("the send")
                .call_site;
            let base = mutator.caches.known_base(&code).expect("it ran");
            mutator.caches.site_declined(base, site.number)
        })
    };
    // No body is optimized before `new:`'s site holds more classes than a
    // type-case would take.
    interpreter.set_stress(StressMode::OptimizeEarly, false);
    assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 1);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 1);
    assert!(!declined(&mut interpreter), "every size was a small one");
    assert_eq!(send_for_integer(&mut interpreter, &instance, "large"), 300);
    assert!(declined(&mut interpreter), "at the inlined scope's send");
}

/// `store:` stores a young `Array` into the `item` slot of `holder`
/// through the setter its optimized copy inlines, which `run` compiles;
/// `storeLast` stores one more, and `check` reads it back.
#[cfg(debug_assertions)]
const AN_OLD_HOLDER: &str = indoc! {"
    class Subject = Object new (
      | holder = Holder new. |
    ) (
      class Holder = Object new (
        | public item ::= nil. |
      ) ()
      store: index = (
        | element = Array new: 1. |
        element at: 1 put: index.
        holder item: element.
        ^index
      )
      public run = (
        | index ::= 0. |
        [index < 3000] whileTrue: [
          self store: index.
          index:: index + 1.
        ].
        ^0
      )
      public storeLast = (
        ^self store: 4242
      )
      public check = (
        ^holder item at: 1
      )
    )
"};

/// The setter `store:`'s optimized copy inlines is a store through the
/// barrier: once `run` has compiled the copy, a full collection makes the
/// holder old and leaves it unremembered, and the copy's store of a young
/// value into it remembers it, so that the remembered set verifies and
/// the scavenge after it keeps the value the old object names -- one the
/// barrier missed would leave it naming the vacated nursery, read back as
/// poison, or at exit status 0 as another object. A debug build's: the
/// collections on demand, the verification and the poison are its own.
#[cfg(debug_assertions)]
#[test]
fn a_setter_arm_stores_through_the_barrier() {
    use crate::jit::optimizing::build::build_inlined;
    use crate::jit::optimizing::graph::Node;
    use crate::jit::optimizing::plan::plan;
    use crate::jit::optimizing::{Speculation, tree_of_run};

    // What the copy compiles: the setter's store, which calls the barrier's
    // leaf.
    let tree = tree_of_run(AN_OLD_HOLDER, "store:");
    let graph = build_inlined(&tree, &plan(&tree, Speculation::Traps), Speculation::Traps);
    assert!(
        graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .any(|node| matches!(node, Node::FieldStore { .. })),
        "{graph:#?}"
    );

    let module = ns_syntax::parse(AN_OLD_HOLDER).expect("parse");
    let resolved = crate::resolve(
        module,
        AN_OLD_HOLDER.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    // The run's feedback is what the copy is compiled from: the stress mode
    // `CLEAR_CACHES` would vacate it at the run's safepoints.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    // The stress mode `COMPACT_CODE` frees every body no activation runs at the
    // run's safepoints, `store:`'s copy among them, and `run`'s frame,
    // switched into its own copy, which inlined `store:`, never sends
    // `store:` again to have its copy compiled anew: the copy this test
    // reads would be gone.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::CompactCode, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    // The stress mode `REENTER_LOOPS` leaves the frames here for the exit's
    // walk, which optimizes their callers in their stead: the copies this test
    // reads are `OPTIMIZE_EARLY`'s own.
    interpreter.set_stress(StressMode::ReenterLoops, false);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    assert!(
        interpreter.jit_customized_copies(&class, MethodSide::Instance, Symbol::intern("store:"))
            >= 1,
        "`store:` runs as a copy"
    );
    // The holder is old and unremembered from here on.
    interpreter.collect_now();
    expect_ok(
        interpreter.send(&instance, Symbol::intern("storeLast"), &[]),
        "storeLast",
    );
    interpreter.enter(|mutator| mutator.heap.verify_remembered_set());
    interpreter.scavenge_now();
    let checked = expect_ok(
        interpreter.send(&instance, Symbol::intern("check"), &[]),
        "check",
    );
    let checked = interpreter.enter(|mutator| match mutator.fetch(&checked).kind() {
        crate::ValueKind::SmallInteger(integer) => integer,
        _ => panic!("check: expected a small integer"),
    });
    assert_eq!(checked, 4242);
}

/// `step:with:` hands `check:at:with:`, which its copy inlines, the block
/// `double`, which both value only through inlined sends, so that the copy
/// eliminates it; `check:at:with:` first sends its prober `probe:`, which
/// the copy inlines for the `Plain` prober every pass is handed -- until,
/// from its second run on, `run` hands the last pass an `Other`, which no
/// arm of the type-case takes: a trap inside the inlined scope where the
/// block lies in two registers, `step:with:`'s local and
/// `check:at:with:`'s parameter. `step:with:` then counts in a loop of its
/// own, whose backward jumps take its frame back into machine code, and
/// values the block once more, so that its local holds it until then. `run`
/// answers three times the sum of 0 to 2,999.
const A_BLOCK_IN_TWO_SCOPES: &str = indoc! {"
    class Subject = Object new (
      | runs ::= 0. |
    ) (
      class Plain = () (
        public probe: value = (
          ^value
        )
      )
      class Other = () (
        public probe: value = (
          ^value
        )
      )
      check: action at: index with: prober = (
        | probed |
        probed:: prober probe: index.
        ^probed + (action value: index)
      )
      step: index with: prober = (
        |
          double = [:value | value * 2].
          result = self check: double at: index with: prober.
          count ::= 0.
        |
        [count < 10] whileTrue: [count:: count + 1].
        ^result + (double value: 0)
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          plain = Plain new.
          other = Other new.
        |
        runs:: runs + 1.
        [index < 3000] whileTrue: [
          sum:: sum + (self step: index with: ((runs > 1 and: [index = 2999]) ifTrue: [other] ifFalse: [plain])).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `step:with:` holds the block `double`, which it values only through
/// `apply:to:`, inlined, so that its copy eliminates it, and sends
/// `probe:`, which weighs more than the plan inlines and is optimized on
/// its own, its additions speculating on `SmallInteger`s: from its second
/// run on, `run` hands the last ten passes a `Float`, so that `probe:`'s
/// copy traps, leaving `step:with:`'s frame below it, standing in its
/// copy at the send with the block in its local. `run` answers twice the
/// sum of 0 to 2,999.
const A_BLOCK_BELOW_AN_EXIT: &str = indoc! {"
    class Subject = Object new (
      | runs ::= 0. |
    ) (
      probe: value = (
        ^value + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0
      )
      apply: action to: value = (
        ^action value: value
      )
      step: index with: value = (
        | double = [:each | each * 2]. |
        self probe: value.
        ^self apply: double to: index
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        runs:: runs + 1.
        [index < 3000] whileTrue: [
          sum:: sum + (self step: index with: ((runs > 1 and: [index >= 2990]) ifTrue: [index + 0.5] ifFalse: [index])).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `step:with:` hands `apply:to:`, inlined, a block that adds 1, whose
/// `value:` the copy inlines too: from its second run on, `run` hands the
/// last ten passes a `Float`, so that the addition traps inside the block
/// no one has made. `run` answers how many of its 3,000 passes answered
/// what they should.
const A_RUNNING_BLOCK_THAT_TRAPS: &str = indoc! {"
    class Subject = Object new (
      | runs ::= 0. |
    ) (
      apply: action to: value = (
        ^action value: value
      )
      step: value = (
        | successor = [:each | each + 1]. |
        ^self apply: successor to: value
      )
      public run = (
        |
          right ::= 0.
          index ::= 0.
          value
        |
        runs:: runs + 1.
        [index < 3000] whileTrue: [
          value:: (runs > 1 and: [index >= 2990]) ifTrue: [index + 0.5] ifFalse: [index].
          (self step: value) - 1 = value ifTrue: [right:: right + 1].
          index:: index + 1.
        ].
        ^right
      )
    )
"};

/// A trap inside a block no one has made makes it, and its activation runs
/// the one closure made, over the home's activation.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_block_that_runs_at_a_trap_is_its_activation_s_closure() {
    let Recording {
        answer, recorder, ..
    } = run_recording_after(A_RUNNING_BLOCK_THAT_TRAPS, (true, false), &[]);
    assert_eq!(answer, 3_000);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint: no
    // exit falls inside the inlined scopes to observe.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    assert!(
        recorder
            .blocks
            .iter()
            .any(|(_, block)| block.run_by_a_scope && block.home_married),
        "the trap makes the block its scope runs: {:?}",
        recorder.blocks
    );
}

/// `step:with:`'s copy inlines `outer:with:scaled:`, which inlines
/// `inner:with:scaled:`, whose `value + 1` traps on the last ten passes of
/// every run but the first, handed a `Float`: with the block `double` made
/// by no one, which `inner:with:scaled:` holds, with `wide` and `before` raw
/// doubles no `SmallFloat64` holds, and with an index in a machine register.
/// `run` answers how many of its 3,000 passes answered what they should.
const VALUES_IN_REGISTERS_AT_A_TRAP: &str = indoc! {"
    class Subject = Object new (
      | runs ::= 0. |
    ) (
      inner: action with: value scaled: scale = (
        |
          wide = scale * 3.0.
          next
        |
        next:: value + 1.
        ^(action value: next) + (wide = 7.5e200 ifTrue: [1] ifFalse: [0])
      )
      outer: action with: value scaled: scale = (
        |
          before = scale * 0.5.
          inner = self inner: action with: value scaled: scale.
        |
        ^inner + (before = 1.25e200 ifTrue: [10] ifFalse: [0])
      )
      step: index with: value = (
        | double = [:each | each * 2]. |
        ^(self outer: double with: value scaled: 2.5e200) + index
      )
      public run = (
        |
          right ::= 0.
          index ::= 0.
          value
        |
        runs:: runs + 1.
        [index < 3000] whileTrue: [
          value:: (runs > 1 and: [index >= 2990]) ifTrue: [index + 0.5] ifFalse: [index].
          (self step: index with: value) = (value * 2 + 13 + index) ifTrue: [right:: right + 1].
          index:: index + 1.
        ].
        ^right
      )
    )
"};

/// A trap two inlined scopes deep stores nothing on its way: the exit
/// finds a tagged value in a machine register, a double in a float
/// register, and makes the block and boxes each double. Every scope then
/// goes on with the values the interpreter would hold.
// spec: vm.machine.exit-writes-every-scope
// spec: vm.machine.raw-area
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_trap_reads_values_from_machine_registers() {
    use crate::jit::baseline::BodyRole;
    use crate::jit::macro_assembler::{Abi, MacroAssembler};
    use crate::jit::optimizing::description::DescribedPlace;
    use crate::jit::optimizing::{Speculation, compile_tree, tree_of_run};

    let tree = tree_of_run(VALUES_IN_REGISTERS_AT_A_TRAP, "step:with:");
    for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
        let copy = compile_tree(
            &tree,
            MacroAssembler::new(abi),
            BodyRole::Method,
            false,
            Speculation::Traps,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        let found = copy.sites.iter().any(|(offset, _)| {
            let point = copy.descriptions.point(*offset).expect("described");
            let places = || {
                let registers = point.scopes.iter().flat_map(|scope| &scope.registers);
                registers.map(|(_, place)| *place)
            };
            point.scopes.len() == 3
                && places().any(|place| matches!(place, DescribedPlace::Register(_)))
                && places().any(|place| matches!(place, DescribedPlace::FloatRegister(_)))
                && places().any(|place| matches!(place, DescribedPlace::Virtual(_)))
        });
        assert!(
            found,
            "{abi:?}: a trap leaves values in registers of both kinds"
        );
    }

    let Recording {
        answer, recorder, ..
    } = run_recording_after(VALUES_IN_REGISTERS_AT_A_TRAP, (true, false), &[]);
    assert_eq!(answer, 3_000);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint: no
    // exit falls inside the inlined scopes to observe.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    let inner = Some(Symbol::intern("inner:with:scaled:"));
    assert!(
        recorder
            .exits
            .iter()
            .any(|exit| exit.trapped && exit.inlined && exit.frames[0].selector == inner),
        "a trap inside `inner:with:scaled:`'s scope"
    );
    assert!(
        recorder
            .blocks
            .iter()
            .any(|(_, block)| block.one_object && block.home_married),
        "the trap makes the block: {:?}",
        recorder.blocks
    );
}

/// The trap inside `check:at:with:`'s scope, where the block
/// `step:with:` eliminated lies in two scopes' registers, makes one closure
/// of it, which every register that holds it answers, its captured frame
/// `step:with:`'s activation's frame object, married to it. The answer is
/// the interpreter's.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn an_eliminated_block_is_one_object_after_an_exit() {
    let Recording {
        answer, recorder, ..
    } = run_recording_after(A_BLOCK_IN_TWO_SCOPES, (true, false), &[]);
    assert_eq!(answer, sum_of_indices(0) * 3);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others is constant enough that no exit falls inside
    // the inlined scope to observe. The answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    assert!(!recorder.blocks.is_empty(), "an exit made a block");
    for (_, block) in &recorder.blocks {
        assert!(block.one_object, "{block:?}");
        assert!(block.home_married, "{block:?}");
    }
    assert!(
        recorder
            .blocks
            .iter()
            .any(|(_, block)| block.scopes >= 2 && block.registers >= 2),
        "a block held in `step:with:`'s local and `check:at:with:`'s parameter: {:?}",
        recorder.blocks
    );
}

/// The block an exit makes captures its home's activation, which it
/// reifies: `step:with:`, whose frame goes back into machine code, once
/// the inlined `check:at:with:` the trap left returns, in its body's twin,
/// the copy that keeps a reified frame's words, never in its lean code.
/// The answer is the interpreter's.
// spec: vm.machine.reify-only-in-twin
#[test]
fn the_home_of_a_materialized_block_goes_on_in_its_twin() {
    let Recording {
        answer,
        recorder,
        sends,
        ..
    } = run_recording_prepared(
        // Three times, since a frame's return may find a collection asked for,
        // and then goes on interpreted.
        &A_BLOCK_IN_TWO_SCOPES.replace("index = 2999", "index >= 2997"),
        (true, false),
        &[("step:with:", "check:at:with:")],
        never_suspended,
        // The first run has optimized the loop. The compile that the first trap's
        // `probe:` asks for early would meet that frame's return, and a copy of
        // `step:with:` compiled then knows `Other`, so that none traps again.
        |interpreter| interpreter.set_stress(StressMode::OptimizeEarly, false),
    );
    assert_eq!(answer, sum_of_indices(0) * 3);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others is constant enough that no exit falls inside
    // the inlined scope to observe. The answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    let [(step, check_send)] = sends[..] else {
        panic!("one send");
    };
    let after_send = u32::try_from(check_send + 1).expect("a small body");
    // Past the send, where the frame is returned to: its loop's backward jump
    // takes it into the twin too, had it gone on interpreted until then. And
    // before the next block of `step:with:`, which may be another activation's.
    // A block made where the frame stands elsewhere, at its loop's poll under a
    // stress mode, says nothing of that return.
    let made: Vec<(usize, usize, usize)> = recorder
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, (_, block))| block.home == step)
        .map(|(index, (resumed_before, block))| {
            (index, *resumed_before, block.home_program_counter)
        })
        .collect();
    let mut in_the_twin = 0;
    for (position, (index, resumed_before, stands_at)) in made.iter().enumerate() {
        if *stands_at != check_send {
            continue;
        }
        // What was recorded after this block and before the next: by the count
        // of blocks for a request's record, since the count of resumptions
        // stands still where a frame was not resumed.
        let (next, resumed_by_next) = made.get(position + 1).map_or(
            (recorder.blocks.len(), recorder.resumptions.len()),
            |(next, resumed_before, _)| (*next, *resumed_before),
        );
        if recorder.resumptions[*resumed_before..resumed_by_next]
            .iter()
            .any(|(_, resumed, program_counter, twin)| {
                (*resumed, *program_counter, *twin) == (step, after_send, true)
            })
        {
            in_the_twin += 1;
            continue;
        }
        assert!(
            recorder
                .left_interpreted
                .iter()
                .any(|(_, blocks, code, program_counter)| {
                    (index + 1..=next).contains(blocks)
                        && (*code, *program_counter) == (step, after_send)
                }),
            "after its block {position} of {} `step:with:` goes on in its twin, or no \
             request kept it from there",
            made.len()
        );
    }
    assert!(in_the_twin > 0, "no `step:with:` went on in its twin");
}

/// A frame of optimized code made the interpreter's as its callee returns has
/// the blocks its code eliminated made: `probe:`'s copy, which `step:with:`'s
/// copy called, traps, and `step:with:`'s frame, which goes on interpreted once
/// `probe:` returns, finds its block made, one closure in its local and married
/// to its frame. The answer is the interpreter's.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_block_in_a_frame_below_an_exit_is_made_there() {
    let _leaving = UncompiledCalleesLeave::at_each_call();
    let Recording {
        answer,
        recorder,
        sends,
        ..
    } = run_recording_configured(
        A_BLOCK_BELOW_AN_EXIT,
        (true, false),
        &[("step:with:", "probe:")],
        |interpreter| {
            callees_in_machine_code(interpreter);
            interpreter.enter(|mutator| mutator.jit.rebuild_at_return = Some(|_, _| true));
        },
    );
    assert_eq!(answer, sum_of_indices(0) * 2);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others is constant enough that no exit falls inside
    // the inlined scope to observe. The answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    let [(step, _)] = sends[..] else {
        panic!("one send");
    };
    let below: Vec<&RecordedBlock> = recorder
        .blocks
        .iter()
        .map(|(_, block)| block)
        .filter(|block| block.below && block.home == step)
        .collect();
    assert!(
        !below.is_empty(),
        "`step:with:`'s block was made below an exit: {:?}",
        recorder.blocks
    );
    for block in below {
        assert!(block.one_object && block.home_married, "{block:?}");
        assert!(block.registers >= 1, "{block:?}");
    }
}

/// `countOf:` hands `values do:` a block that counts, which its copy
/// eliminates where it inlines `Triple`'s `do:` for the `Triple` `run`
/// hands it; from its second run on, `run` hands the last pass a `Pair`,
/// which no arm of the type-case takes, so that the copy traps at the send
/// of `do:` with the block in its argument slot. `run` answers 2,999 times
/// 3, then 2 for the `Pair`.
const A_BLOCK_HANDED_TO_A_TRAPPING_SEND: &str = indoc! {"
    class Subject = Object new (
      | runs ::= 0. |
    ) (
      class Pair = () (
        public do: action = (
          action value: 1.
          action value: 2.
        )
      )
      class Triple = () (
        public do: action = (
          action value: 1.
          action value: 2.
          action value: 3.
        )
      )
      countOf: values = (
        | count ::= 0. |
        values do: [:each | count:: count + 1].
        ^count
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          small = Triple new.
        |
        runs:: runs + 1.
        [index < 3000] whileTrue: [
          sum:: sum + (self countOf: ((runs > 1 and: [index = 2999]) ifTrue: [Pair new] ifFalse: [small])).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// A type-case that finds a receiver none of its arms takes traps, and
/// the interpreter runs its send again, reading its arguments where the
/// send placed them: the exit makes the block the copy eliminated in its
/// argument slot, so that `Pair`'s `do:` is handed a closure, which
/// counts. The answer is the interpreter's.
#[test]
fn a_block_handed_to_a_send_a_type_case_traps_at_is_made_in_its_slot() {
    let Recording {
        answer,
        recorder,
        sends,
        ..
    } = run_recording_after(
        A_BLOCK_HANDED_TO_A_TRAPPING_SEND,
        (true, false),
        &[("countOf:", "do:")],
    );
    assert_eq!(answer, 2999 * 3 + 2);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint:
    // every other compaction spares optimized code and slides it, but the
    // freeing at the others leaves no copy compiled for the Arrays to
    // meet the `Pair` and trap. The answer is still the interpreter's.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    let [(count_of, _)] = sends[..] else {
        panic!("one send");
    };
    assert!(
        recorder.blocks.iter().any(|(_, block)| {
            block.home == count_of && !block.below && block.one_object && block.home_married
        }),
        "the trap made `countOf:`'s block: {:?}",
        recorder.blocks
    );
}

/// `sumOf:` hands its block to an `Empty`'s `do:`, `Array`'s, whose
/// mirror cannot read the size of an instance of a subclass, which holds
/// no elements: its failure way hands the block to `super do:`,
/// `Collection`'s, whose `subclassResponsibility` `Empty` answers with 0,
/// and `sumOf:` answers the 100 it began its `sum` with.
const A_BLOCK_HANDED_ON_ON_A_FAILURE_WAY: &str = indoc! {"
    class Subject = Object new (
      | empty = Empty new. |
    ) (
      class Empty = Array new () (
        public subclassResponsibility = (
          ^0
        )
      )
      sumOf: collection = (
        | sum ::= 100. |
        collection do: [:element | sum:: sum + element].
        ^sum
      )
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          total:: total + (self sumOf: empty).
          index:: index + 1.
        ].
        ^total
      )
    )
"};

/// The way of `Array`'s `do:` for a receiver whose size the mirror cannot
/// read, read as never run (`SUPER_SENDS_READ_AS_NEVER_RUN`), is a trap
/// on its `super do:` in a copy that speculates, and lets the block
/// `sumOf:` hands it escape nowhere: the copy of `sumOf:` inlines `do:`
/// for `Empty` and eliminates the block. Its first entry takes the way and
/// traps, the exit makes the block in `sumOf:`'s frame, and the
/// interpreter runs `super do:` with it; the trap marks the site, the
/// next one at the site retires the copy, and the copy compiled after it
/// sends `super do:`, the block created: no trap more, and every answer
/// the interpreter's.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_failure_way_that_starts_running_traps_and_its_block_is_made() {
    use crate::jit::optimizing::plan::{BlockPlan, Limits, plan};
    use crate::jit::optimizing::snapshot::SUPER_SENDS_READ_AS_NEVER_RUN;
    use crate::jit::optimizing::tree::SnapshotTree;

    SUPER_SENDS_READ_AS_NEVER_RUN.set(true);
    let _reset = core::mem::DropGuard::new((), |()| SUPER_SENDS_READ_AS_NEVER_RUN.set(false));
    let source = A_BLOCK_HANDED_ON_ON_A_FAILURE_WAY;
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let run = |interpreter: &mut Interpreter| {
        let answer = expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
            crate::ValueKind::SmallInteger(integer) => integer,
            _ => panic!("run: expected a small integer"),
        })
    };
    // A run that fills the caches before anything is optimized.
    assert_eq!(run(&mut interpreter), 300_000);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    interpreter.set_jit_counting(true);
    let sum_of = interpreter.enter(|mutator| {
        mutator.jit.recorder = Some(Recorder::default());
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern("sumOf:"),
        )
        .expect("the method");
        mutator.heap.code_id(&code)
    });
    let before = interpreter.jit_statistics();
    assert_eq!(run(&mut interpreter), 300_000);
    // The stress mode `COMPACT_CODE` compacts the zone at every safepoint, and
    // the freeing at every other compaction leaves no copy for the way to trap
    // in; `OPTIMIZE_EARLY`, `FORCE_DEOPTS`, `DISCARD_OPTIMIZED`,
    // `REENTER_LOOPS`, `LEAVE_CALLERS` and `INTERPRET_CALLEES` change which
    // copy runs when,
    // compiling one before the run above filled the caches, leaving one before
    // it reaches the way, or freeing it. The answer is still the interpreter's.
    let changes_the_copy = [
        StressMode::OptimizeEarly,
        StressMode::ForceDeopts,
        StressMode::DiscardOptimized,
        StressMode::ReenterLoops,
        StressMode::LeaveCallers,
        StressMode::InterpretCallees,
    ]
    .into_iter()
    .any(StressMode::is_on_in_environment);
    if the_stress_mode_compact_code_is_on() || changes_the_copy {
        assert_eq!(run(&mut interpreter), 300_000);
        assert_eq!(run(&mut interpreter), 300_000);
        return;
    }
    let first = interpreter.jit_statistics();
    let trapped_in_do = |interpreter: &mut Interpreter| {
        interpreter.enter(|mutator| {
            let recorder = mutator.jit.recorder.as_ref().expect("recording");
            recorder
                .exits
                .iter()
                .filter(|exit| exit.trapped)
                .filter(|exit| {
                    exit.frames
                        .first()
                        .is_some_and(|frame| frame.selector == Some(Symbol::intern("do:")))
                        && exit.frames.iter().any(|frame| frame.code == sum_of)
                })
                .count()
        })
    };
    let traps = trapped_in_do(&mut interpreter);
    assert!(traps >= 1, "the failure way traps in `do:`: {first:?}");
    assert!(
        first.eliminated_blocks - before.eliminated_blocks >= 1,
        "the copy eliminated the block: {first:?}"
    );
    let made = interpreter.enter(|mutator| {
        let recorder = mutator.jit.recorder.as_ref().expect("recording");
        recorder
            .blocks
            .iter()
            .filter(|(_, block)| block.home == sum_of && block.one_object && block.home_married)
            .count()
    });
    assert!(made >= 1, "the trap made `sumOf:`'s block");
    // The first trap marks the site, and the copy goes on being entered
    // until the second there retires it: every copy retired took two.
    let retired = first.made_not_entrant - before.made_not_entrant;
    assert!(
        retired >= 1,
        "the second trap at the site retires the copy: {first:?}"
    );
    assert!(
        first.traps - before.traps >= 2,
        "the first trap retires no copy: {first:?}"
    );
    assert!(
        u64::try_from(traps).unwrap_or(u64::MAX) > retired,
        "a copy retired only at its second trap: {traps} traps, {retired} retired"
    );
    // The site trapped: a compile of `sumOf:` now sends `super do:`, and
    // creates the block it is handed.
    let created = interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern("sumOf:"),
        )
        .expect("the method");
        let base = mutator.caches.known_base(&code).expect("it ran");
        let tree = SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            &Limits::STANDARD,
        )
        .expect("a compiled body is snapshotted");
        let planned = plan(&tree, crate::jit::optimizing::Speculation::Traps);
        planned
            .blocks
            .values()
            .all(|block| *block == BlockPlan::Created)
    });
    assert!(created, "the block is created once the way ran");
    // `run`'s copy, which inlines `sumOf:`, may have been compiled before
    // the site trapped, and traps there once; every copy compiled since
    // sends `super do:`.
    assert_eq!(run(&mut interpreter), 300_000);
    let settled = trapped_in_do(&mut interpreter);
    assert_eq!(run(&mut interpreter), 300_000);
    assert_eq!(run(&mut interpreter), 300_000);
    assert_eq!(
        trapped_in_do(&mut interpreter),
        settled,
        "the copies compiled again trap no more"
    );
}

/// Whether the environment turns a stress mode on, each of which changes
/// which code runs, or leaves it at every poll.
fn a_stress_mode_is_on() -> bool {
    StressMode::any_is_on_in_environment()
}

/// `lightly:until:` and `heavily:until:` make a block that names `count`
/// by reference where `chooser` is a `Keeper`, no Boolean, and none where
/// it is `false`, and then loop over polls, 100,000 times where they made
/// one and 90,000 times where not, making arrays that fill eden.
/// Each `run` method sends one of them once, for the caller of a frame
/// that polled goes on in its baseline code: the first inlined, the second
/// called, too heavy to inline. They read the chooser from a slot `keep`
/// and `refuse` write, so that no compile knows it.
const A_BLOCK_MADE_OR_NOT: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | keeper = Keeper new. chooser ::= false. bound ::= 0. |
    ) (
      class Keeper = Object new () (
        public ifTrue: block = (
          ^block value
        )
      )
      lightly: chooser until: bound = (
        |
          count ::= 1.
          index ::= 0.
        |
        chooser ifTrue: [count:: 2].
        [index < bound] whileTrue: [
          index:: index + 1.
          {index. index. index. index. index. index. index. index}.
        ].
        ^index
      )
      heavily: chooser until: bound = (
        |
          count ::= 1.
          index ::= 0.
        |
        chooser ifTrue: [count:: 2].
        [index < bound] whileTrue: [
          index:: index + 1.
          {index. index. index. index. index. index. index. index}.
          self add: index to: index.
          self add: index to: index.
          self add: index to: index.
          self add: index to: index.
          self add: index to: index.
          self add: index to: index.
        ].
        ^index
      )
      add: first to: second = (
        ^first + second
      )
      public keep = (
        chooser:: keeper.
        bound:: 100000.
        ^bound
      )
      public refuse = (
        chooser:: false.
        bound:: 90000.
        ^bound
      )
      public runLightly = (
        ^self lightly: chooser until: bound
      )
      public runHeavily = (
        ^self heavily: chooser until: bound
      )
    )
"};

thread_local! {
    /// For each poll a frame that may make a block by reference left
    /// its copy at, whether the copy inlined it, whether it was asked
    /// to make the block, and whether it was marked as one that did.
    static MARKS: std::cell::RefCell<std::collections::BTreeSet<(bool, bool, bool)>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

fn record_the_mark(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
    let innermost = mutator.heap.top_activation().expect("the frame stands");
    let code = mutator.heap.activation_code(innermost);
    let makes_one = code.instructions().iter().any(|instruction| {
        matches!(instruction, crate::bytecode::Instruction::MakeClosure { code, .. }
            if code.outer_reach > 0)
    });
    if !makes_one {
        return;
    }
    let base = mutator.heap.activation_register_base(innermost);
    let crate::ValueKind::SmallInteger(bound) = mutator.heap.register(base, 1).kind() else {
        panic!("`bound` is a small integer");
    };
    let mark = mutator.heap.retains_registers(innermost);
    let inlined = !stopped.physical.same(innermost);
    MARKS.with_borrow_mut(|marks| marks.insert((inlined, bound == 100_000, mark)));
}

/// The word that says whether a scope made a block naming its registers
/// by reference says no at every poll of one that made none, whatever
/// the frames that lay there before left in it, and yes where it did:
/// in a scope a copy inlined, whose word no push wrote, as in the
/// copy's own, whose prologue writes none in a build without debug
/// assertions. What a description names the word by rests on it.
// spec: runtime.memory.variable-lifetime
#[test]
fn the_word_a_scope_notes_its_block_in_is_right_at_every_poll() {
    // Each stress mode changes which code runs.
    if a_stress_mode_is_on() {
        return;
    }
    run_making_a_block_or_not(record_the_mark, &[]);
    let marks: Vec<(bool, bool, bool)> = MARKS.take().into_iter().collect();
    assert_eq!(
        marks,
        [
            (false, false, false),
            (false, true, true),
            (true, false, false),
            (true, true, true)
        ]
    );
}

/// Runs `A_BLOCK_MADE_OR_NOT`'s methods, with and without the block, until
/// their copies stand -- `heavily:until:`'s its own, `lightly:until:`'s
/// inlined -- and then twice more with `hook` on the frame every exit at a
/// poll made the interpreter's, the methods `interpreted` without machine code.
fn run_making_a_block_or_not(hook: PollHook, interpreted: &[&str]) {
    let (mut interpreter, class, instance) = subject_of(A_BLOCK_MADE_OR_NOT, true);
    interpreter.enter(|mutator| {
        for selector in interpreted {
            let selector = Symbol::intern(selector);
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                crate::interpreter::inline_cache::MethodSide::Instance,
                selector,
            );
            code.expect("the method").jit.refuse();
        }
    });
    interpreter.set_every_safepoint_exits(true);
    interpreter.set_stress(StressMode::ReenterLoops, true);
    let run = |interpreter: &mut Interpreter| {
        for (choice, selector) in [
            ("keep", "runLightly"),
            ("refuse", "runLightly"),
            ("keep", "runHeavily"),
            ("refuse", "runHeavily"),
        ] {
            let turns = send_for_integer(interpreter, &instance, choice);
            // Every frame of the run lies where one that made a block left
            // its word.
            let divorce = Heap::machine_divorce(0);
            let marked =
                divorce.no_flags | u64::from(divorce.retains_registers_bit.cast_unsigned());
            interpreter.enter(|mutator| mutator.heap.fill_above_the_top(1_000, marked));
            assert_eq!(send_for_integer(interpreter, &instance, selector), turns);
        }
    };
    for _ in 0..2 {
        run(&mut interpreter);
    }
    // A copy compiled before `lightly:until:` had run sends it; the next
    // inlines it.
    interpreter.enter(|mutator| {
        crate::jit::invalidate_all_optimized(
            mutator,
            crate::trace_events::InvalidationCause::BulkForward,
        );
    });
    for _ in 0..2 {
        run(&mut interpreter);
    }
    // From here on every frame enters its copy at the entry, and none at the
    // head of a loop, past it.
    interpreter.set_stress(StressMode::ReenterLoops, false);
    interpreter.enter(|mutator| mutator.jit.after_poll_exit = Some(hook));
    for _ in 0..2 {
        run(&mut interpreter);
    }
}

/// An exit at a poll, which only a stress mode and a stop make, and the
/// frame's switch back into optimized code at the loop's head, or not, once
/// the safepoint is served. Debug builds only, where a test sets the scavenge
/// threshold.
#[cfg(debug_assertions)]
mod polls {
    use super::*;
    use crate::StressMode;

    /// `run: count` sums 1 to `count` twice, each time through `to:do:`,
    /// whose block allocates an `Array` at every pass: once `run:`'s copy
    /// inlines `to:do:` and the block, the inner loop -- `to:do:`'s own, in
    /// its inlined scope -- polls with the block eliminated and live in
    /// `to:do:`'s parameter, and the scavenges the allocations ask for stop
    /// it there. `run: count` answers `count * (count + 1)`.
    const AN_ALLOCATING_INLINED_LOOP: &str = indoc! {"
        class Subject = Object new () (
          public run: count = (
            |
              sum ::= 0.
              round ::= 0.
              last
            |
            [round < 2] whileTrue: [
              1 to: count do: [:step |
                last:: {step. step. step. step. step. step. step. step}.
                sum:: sum + (last at: 8).
              ].
              round:: round + 1.
            ].
            ^sum
          )
        )
    "};

    /// `of: box upTo: count`, which `run: count` inlines, reads `box` before
    /// its loop alone: `run:`'s copy leaves the argument's word unwritten.
    const AN_ARGUMENT_DEAD_IN_A_LOOP: &str = indoc! {"
        class Subject = Object new () (
          public of: box upTo: limit = (
            |
              index ::= box size.
              last
            |
            [index < limit] whileTrue: [
              last:: {index. index. index. index. index. index. index. index}.
              index:: index + 1.
            ].
            ^index
          )

          public run: count = (
            |
              sum ::= 0.
              round ::= 0.
              box
            |
            [round < 2] whileTrue: [
              box:: Array new: 3.
              sum:: sum + (self of: box upTo: count).
              round:: round + 1.
            ].
            ^sum
          )
        )
    "};

    /// What `run_polling` answers: the run's answer, what was recorded, what
    /// the JIT counted while it ran, `run:`'s code id, the activations the
    /// depth limit counted before the run and after it, and the scavenges
    /// it took.
    struct Polled {
        answer: i64,
        recorder: Recorder,
        statistics: crate::jit::JitStatistics,
        run: CodeId,
        counted: (usize, usize),
        scavenges: usize,
    }

    /// `AN_ALLOCATING_INLINED_LOOP`'s `run: count`, the JIT on whatever the
    /// environment says, every body compiled at its first entry and
    /// optimized at its first spend, run six times for 100 first, so that
    /// `run:`'s copy inlines `to:do:` and its block, then once for `count`
    /// with a scavenge asked for at every 64 KiB eden takes, the recorder
    /// on, and `hook` run on each frame an exit at a poll made the
    /// interpreter's, before it may switch (`JitState::after_poll_exit`).
    fn run_polling(count: i64, hook: Option<PollHook>) -> Polled {
        run_polling_with(
            (AN_ALLOCATING_INLINED_LOOP, 10100),
            count,
            hook,
            (|_| {}, |_| {}),
        )
    }

    /// What a test sets the interpreter up with before a run.
    type SetUp = fn(&mut Interpreter);

    /// `run_polling` for `AN_ARGUMENT_DEAD_IN_A_LOOP`, whose inlined loop holds
    /// no block, so that a frame that left `run:`'s copy there goes back into
    /// it: a poll of `AN_ALLOCATING_INLINED_LOOP`'s inner loop, across which the
    /// copy keeps a block unmade, takes no frame in.
    fn run_polling_without_a_block(count: i64, hook: Option<PollHook>) -> Polled {
        let source = (AN_ARGUMENT_DEAD_IN_A_LOOP, 200);
        run_polling_with(source, count, hook, (|_| {}, |_| {}))
    }

    /// `run_polling` for `source`, whose `run: 100` answers `warmed`, the
    /// interpreter set up by `before_warming` once the module is loaded
    /// and by `before_measuring` before the measured run.
    fn run_polling_with(
        (source, warmed): (&str, i64),
        count: i64,
        hook: Option<PollHook>,
        (before_warming, before_measuring): (SetUp, SetUp),
    ) -> Polled {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
            .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        // The runs' feedback is what the compiles read: the stress mode
        // `CLEAR_CACHES` would vacate it at the runs' safepoints.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::ClearCaches, false);
        // A body the stress mode `PATCH_STATEMENTS` patched is neither
        // optimized nor inlined, and its baseline code exits at every
        // statement.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_jit_enabled(true);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::OptimizeEarly, true);
        // What becomes of a frame that left its code at a poll is asked here;
        // a scavenge would let it stand.
        interpreter.set_every_safepoint_exits(true);
        let class = interpreter.load_module(&resolved);
        before_warming(&mut interpreter);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let send_run = |interpreter: &mut Interpreter, count: i64| {
            let argument = interpreter.stash(crate::Value::small_integer(count));
            let answer = expect_ok(
                interpreter.send(&instance, Symbol::intern("run:"), &[argument]),
                "run:",
            );
            interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
                crate::ValueKind::SmallInteger(integer) => integer,
                _ => panic!("run:: expected a small integer"),
            })
        };
        for _ in 0..6 {
            assert_eq!(send_run(&mut interpreter, 100), warmed);
        }
        interpreter.set_scavenge_threshold(64 * 1024);
        before_measuring(&mut interpreter);
        let counted_before = interpreter.enter(|mutator| {
            mutator.jit.recorder = Some(Recorder::default());
            mutator.jit.after_poll_exit = hook;
            mutator.heap.counted_depth()
        });
        let scavenges = interpreter.collector_statistics().scavenges;
        let before = interpreter.jit_statistics();
        let answer = send_run(&mut interpreter, count);
        let after = interpreter.jit_statistics();
        let scavenges = interpreter.collector_statistics().scavenges - scavenges;
        let (recorder, run, counted_after) = interpreter.enter(|mutator| {
            mutator.jit.after_poll_exit = None;
            let recorder = mutator.jit.recorder.take().expect("recording");
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern("run:"),
            )
            .expect("the method");
            (
                recorder,
                mutator.heap.code_id(&code),
                mutator.heap.counted_depth(),
            )
        });
        Polled {
            answer,
            recorder,
            statistics: crate::jit::JitStatistics {
                optimized_switches: after.optimized_switches - before.optimized_switches,
                optimized_switches_folding: after.optimized_switches_folding
                    - before.optimized_switches_folding,
                optimized_switches_reified: after.optimized_switches_reified
                    - before.optimized_switches_reified,
                optimized_switch_refusals: after.optimized_switch_refusals
                    - before.optimized_switch_refusals,
                optimized_bodies: after.optimized_bodies - before.optimized_bodies,
                scopes_left_interpreted: after.scopes_left_interpreted
                    - before.scopes_left_interpreted,
                budget_exits: after.budget_exits - before.budget_exits,
                safepoint_exits: after.safepoint_exits - before.safepoint_exits,
                eden_full_exits: after.eden_full_exits - before.eden_full_exits,
                back_edge_switches: after.back_edge_switches - before.back_edge_switches,
                materialized_blocks: after.materialized_blocks - before.materialized_blocks,
                ..after
            },
            run,
            counted: (counted_before, counted_after),
            scavenges,
        }
    }

    /// The exits recorded inside `of:upTo:`'s scope inlined into `run:`: those
    /// whose innermost frame is `of:upTo:`'s and whose next is `run:`'s.
    fn exits_inside_the_scope(recorder: &Recorder, run: CodeId) -> Vec<&RecordedExit> {
        recorder
            .exits
            .iter()
            .filter(|exit| {
                exit.inlined
                    && exit.frames.len() >= 2
                    && exit.frames[0].selector == Some(Symbol::intern("of:upTo:"))
                    && exit.frames[1].code == run
            })
            .collect()
    }

    /// A frame that switches back into its copy at the poll it left gives
    /// back what the exit counted of its inlined scopes, exactly as their
    /// pushes would have counted them: at every exit inside `of:upTo:`'s scope
    /// -- the first, and every one after a frame went back in -- the stack
    /// holds `run:` and `of:upTo:` live, the depth limit counts the two above
    /// what it counted before the run, as the interpreter counts there, and
    /// once the run is done it counts what it did before. With no stress mode
    /// the frame goes back in at every poll, so that a switch precedes every
    /// exit but the first, and neither goes on in its baseline code.
    // spec: vm.machine.depth-count-agrees
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_switch_back_at_a_poll_counts_the_depth_the_interpreter_counts() {
        let Polled {
            answer,
            recorder,
            statistics,
            run,
            counted: (counted_before, counted_after),
            ..
        } = run_polling_without_a_block(20_000, None);
        assert_eq!(answer, 40_000);
        assert_eq!(counted_after, counted_before);
        let inside = exits_inside_the_scope(&recorder, run);
        for exit in &inside {
            assert_eq!(exit.depth, exit.frames.len(), "every activation is live");
            assert_eq!(
                exit.counted,
                counted_before + 2,
                "the depth limit counts `run:` and the scope `of:upTo:`"
            );
        }
        if a_stress_mode_is_on() {
            return;
        }
        assert!(
            inside.len() >= 2,
            "{} exits inside `of:upTo:`",
            inside.len()
        );
        assert!(statistics.optimized_switches_folding >= 1, "{statistics:?}");
        assert_eq!(
            statistics.optimized_switches,
            statistics.safepoint_exits + statistics.eden_full_exits,
            "{statistics:?}"
        );
        assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
        assert!(
            recorder.resumptions.is_empty(),
            "no frame goes on in its baseline code: {:?}",
            recorder.resumptions
        );
    }

    /// Reifies the innermost activation: a frame among the scopes of the
    /// frame that left.
    fn reify_the_innermost(mutator: &mut Mutator<'_>, _stopped: &LeftAtPoll) {
        if let Some(innermost) = mutator.heap.top_activation() {
            let _ = mutator.heap.reify(innermost);
        }
    }

    /// A frame does not switch back into its copy once a frame among its
    /// scopes is reified, since optimized code keeps no reified word for an
    /// inlined one: the scope goes on without its caller, in a copy of its own
    /// body, which takes it reified as it is, answering the interpreter's sum.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_reified_scope_is_folded_into_no_copy() {
        let Polled {
            answer, statistics, ..
        } = run_polling_without_a_block(2_000, Some(reify_the_innermost));
        assert_eq!(answer, 4_000);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(statistics.safepoint_exits >= 1, "{statistics:?}");
        assert_eq!(
            statistics.optimized_switches_reified, statistics.safepoint_exits,
            "{statistics:?}"
        );
        // Full eden stops the loop without the hook.
        assert_eq!(
            statistics.optimized_switches_folding, statistics.eden_full_exits,
            "{statistics:?}"
        );
    }

    /// Reifies the copy's own frame that left.
    fn reify_the_physical(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
        let _ = mutator.heap.reify(stopped.physical);
    }

    /// A frame reified at the safepoint of a poll goes back into its copy
    /// there, though the copy makes no block and its code ends no frame's
    /// object, answering the interpreter's sum.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_frame_reified_at_a_poll_goes_back_into_a_copy_without_a_block() {
        let Polled {
            answer, statistics, ..
        } = run_polling_without_a_block(2_000, Some(reify_the_physical));
        assert_eq!(answer, 4_000);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
        assert!(statistics.optimized_switches_reified >= 1, "{statistics:?}");
        assert!(statistics.optimized_switches_folding >= 1, "{statistics:?}");
    }

    /// `run:` keeps a block it makes before a loop that allocates, so that
    /// its frame is reified at every poll of the loop's head.
    const AN_ALLOCATING_LOOP_PAST_A_BLOCK: &str = indoc! {"
        class Subject = Object new (
          | kept |
        ) (
          public run: count = (
            |
              sum ::= 0.
              step ::= 1.
              last
            |
            kept:: [sum].
            [step <= count] whileTrue: [
              last:: {step. step. step. step. step. step. step. step}.
              sum:: sum + (last at: 8).
              step:: step + 1.
            ].
            ^sum
          )
        )
    "};

    /// A reified frame goes back into its copy at the head of the loop it left
    /// it in, where the copy's code tests for its object.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn a_poll_takes_its_reified_frame_back() {
        let Polled {
            answer,
            statistics,
            scavenges,
            ..
        } = run_polling_with(
            (AN_ALLOCATING_LOOP_PAST_A_BLOCK, 5050),
            20_000,
            None,
            (|_| {}, |_| {}),
        );
        assert_eq!(answer, 10_000 * 20_001);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(scavenges >= 2, "{scavenges} scavenges");
        assert!(statistics.optimized_switches_reified >= 1, "{statistics:?}");
        assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
    }

    /// Frees every optimized copy there is.
    fn free_every_copy(mutator: &mut Mutator<'_>, _stopped: &LeftAtPoll) {
        crate::jit::invalidate_all_optimized(
            mutator,
            crate::trace_events::InvalidationCause::BulkForward,
        );
    }

    /// A frame that left its copy does not go back in once the copy is freed
    /// -- found by its body and key, never by an address -- and goes on in
    /// baseline code with the block the copy eliminated made, answering the
    /// interpreter's sum.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_freed_copy_takes_no_frame() {
        let Polled {
            answer,
            recorder,
            statistics,
            ..
        } = run_polling(2_000, Some(free_every_copy));
        assert_eq!(answer, 2_000 * 2_001);
        if a_stress_mode_is_on() {
            return;
        }
        // Each switch is into a copy compiled since, once baseline code ran
        // the loop on.
        assert!(statistics.back_edge_switches >= 1, "{statistics:?}");
        assert!(
            statistics.optimized_switches <= statistics.optimized_bodies,
            "{statistics:?}"
        );
        assert!(
            recorder
                .blocks
                .iter()
                .any(|(_, block)| !block.below && block.one_object && block.home_married),
            "the poll's frame made its block: {:?}",
            recorder.blocks
        );
    }

    /// `run: count` adds 3 `count` times in a loop of its own, each turn
    /// checking that `holder`'s one element, which a collection rewrites
    /// like any field, is `current`, a young `Array` the loop keeps
    /// choosing again with no frame node between, so that the copy holds
    /// `holder` and `current` in machine registers across the loop's
    /// poll. `run: count` answers `3 * count`, and a big negative number
    /// for any turn that found `current` not what `holder` holds.
    const A_MOVED_OBJECT_ACROSS_A_POLL: &str = indoc! {"
        class Subject = Object new () (
          public run: count = (
            |
              sum ::= 0.
              index ::= 0.
              table
              holder
              current
            |
            table:: {3. 0. 0. 0}.
            holder:: {table}.
            current:: table.
            [index < count] whileTrue: [
              ((holder at: 1) == current)
                ifTrue: [sum:: sum + 3]
                ifFalse: [sum:: sum - 1000000].
              current:: index >= 0 ifTrue: [table] ifFalse: [holder].
              index:: index + 1.
            ].
            ^sum
          )
        )
    "};

    /// What the entry of the head a frame left before finds once the
    /// safepoint is served.
    #[derive(Clone, Copy, Debug)]
    struct AtTheHead {
        /// Whether an object a word the entry loads a machine register from
        /// named when the frame left lies elsewhere.
        moved_object: bool,
        /// Whether the copy starts elsewhere.
        moved_copy: bool,
    }

    thread_local! {
        /// One for each frame that left its copy at a poll and whose copy
        /// stands.
        static HEADS: std::cell::RefCell<Vec<AtTheHead>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    fn note_the_head(mutator: &mut Mutator<'_>, left: &LeftAtPoll) {
        // By its install, since a compaction numbers the bodies anew.
        let stands = |body: &&crate::jit::InstalledBody| {
            body.is_entrant() && body.installation == left.installation
        };
        let Some(body) = mutator.jit.bodies.iter().find(stands) else {
            return;
        };
        let poll = body.polls.iter().find(|poll| poll.exit == left.offset);
        let poll = poll.expect("the poll has an entry");
        let base = mutator.heap.activation_register_base(left.physical);
        let moved_object = poll.machine_sources.iter().any(|register| {
            let now = mutator.heap.frame_word_bits(base, *register);
            let object = mutator.heap.machine_value(now).as_object();
            let before = left.words.get(usize::from(*register));
            before.is_some_and(|before| now != *before) && object.is_some()
        });
        let head = AtTheHead {
            moved_object,
            moved_copy: body.start != left.start,
        };
        HEADS.with_borrow_mut(|heads| heads.push(head));
    }

    /// A frame going back into its optimized code at a poll finds the heap
    /// objects it holds in machine registers across the poll where the
    /// scavenge moved them: under the stress mode `COLLECT_NURSERY`, which
    /// scavenges at every safepoint, an object a frame word the poll's
    /// entry loads a machine register from named lay elsewhere when the
    /// frame went back in than when it left, every turn finds `current`
    /// the object `holder` holds -- `nil` restored, `holder at:` would trap
    /// and fail -- and the sum is the interpreter's.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn a_moved_object_held_across_a_poll_is_the_same_after_the_switch_back() {
        HEADS.take();
        let Polled {
            answer,
            statistics,
            scavenges,
            ..
        } = run_polling_with(
            (A_MOVED_OBJECT_ACROSS_A_POLL, 300),
            200,
            Some(note_the_head),
            (
                |_| {},
                |interpreter| interpreter.set_stress(StressMode::CollectNursery, true),
            ),
        );
        assert_eq!(answer, 3 * 200);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(scavenges >= 2, "{scavenges} scavenges");
        let heads = HEADS.take();
        assert_eq!(
            statistics.optimized_switches,
            heads.len() as u64,
            "every frame goes back in: {statistics:?}"
        );
        assert!(
            heads.iter().any(|head| head.moved_object),
            "an object a machine register is restored with moved during the safepoint: {heads:?}"
        );
    }

    /// `materialize::rebuild` on a frame a poll left, from a point a test
    /// made of the poll's own: a frame that stands is rebuilt, looked at
    /// and put back word for word, so that the run goes on as if nothing had
    /// been.
    mod rebuilds {
        use super::*;
        use crate::Value;
        use crate::heap::Word;
        use crate::heap::walk::StackPosition;
        use crate::jit::Resumption;
        use crate::jit::materialize::{FrameHeader, LeftFrame, rebuild};
        use crate::jit::optimizing::description::{
            DescribedPlace, FrameSlot, NotedWord, Point, RawSlot, ResultKind, RetainedRegisters,
            VirtualObject,
        };
        use crate::jit::stubs::SavedRegisters;

        /// A number no `SmallFloat64` holds, so that its `Float` is boxed.
        const BOXED: f64 = 1.0e300;

        thread_local! {
            /// How many frames a hook of this thread's test rebuilt.
            static REBUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        /// Runs `AN_ALLOCATING_INLINED_LOOP` with `hook` at its polls, and
        /// holds the run to its answer and `hook` to having rebuilt a
        /// frame.
        fn rebuilding_at_polls(hook: PollHook) {
            REBUILT.set(0);
            let Polled { answer, .. } = run_polling(2_000, Some(hook));
            assert_eq!(answer, 2_000 * 2_001);
            if a_stress_mode_is_on() {
                return;
            }
            assert!(REBUILT.get() > 0, "no frame was rebuilt");
        }

        /// The point of the poll the frame `stopped` names left, `None`
        /// unless it stopped in `to:do:`'s scope inlined into `run:`: the
        /// scope of `to:do:` first, whose parameter holds a block of
        /// `run:`'s that no one has made.
        fn point_inside_to_do(mutator: &Mutator<'_>, stopped: &LeftAtPoll) -> Option<Point> {
            let innermost = mutator.heap.top_activation()?;
            let base = mutator.heap.activation_register_base(innermost);
            let to_do = mutator.heap.activation_code(innermost);
            if stopped.scopes != 2
                || to_do.argument_count != 2
                || mutator.heap.register(base, 0).as_small_integer() != Some(2_000)
            {
                return None;
            }
            let point = stopped.copy.descriptions.point(stopped.offset)?;
            (point.objects.len() == 1).then_some(point)
        }

        /// The frame `stopped` names, whose scopes stand on the stack,
        /// rebuilt at `point` with `raw_area` past everything they hold and
        /// `result` delivered to it; what `check` finds; and every word of
        /// the frame put back.
        fn rebuilt<'gc>(
            mutator: &mut Mutator<'gc>,
            stopped: &LeftAtPoll,
            (point, raw_area): (&Point, &[u64]),
            result: Option<Value<'gc>>,
            check: impl FnOnce(&mut Mutator<'gc>, StackPosition, Resumption),
        ) {
            let mut installed = stopped.installed.clone();
            let base = Heap::register_base_position(
                mutator.heap.activation_register_base(stopped.physical),
            );
            let top = mutator.heap.activation_stack_top();
            let raw_start = base.register_at(top).expect("past the frame");
            installed.layout.raw_start = raw_start;
            for (register, bits) in (raw_start..).zip(raw_area) {
                mutator.heap.set_walked_word(base.register(register), *bits);
            }
            let words: Vec<u64> = (0..)
                .map(|register| base.register(register))
                .take_while(|slot| mutator.heap.activation_stack_top().is_above(*slot))
                .map(|slot| mutator.heap.walked_word(slot))
                .collect();
            let inlined = stopped.scopes - 1;
            mutator.heap.fold_inlined_scopes(stopped.physical, inlined);
            let left = LeftFrame {
                frame: Heap::physical_frame_of(stopped.physical),
                installed: &installed,
                copy: &stopped.copy,
                header: FrameHeader::Waiting,
                record: None,
            };
            let resumption = rebuild(mutator, &left, point, result);
            mutator.heap.adjust_counted_depth(i64::from(inlined));
            check(mutator, base, resumption);
            for (register, bits) in (0..).zip(words) {
                mutator.heap.set_walked_word(base.register(register), bits);
            }
            REBUILT.set(REBUILT.get() + 1);
        }

        /// The first two temporaries of `to:do:`, which has at least two.
        const TEMPORARIES: [u16; 2] = [
            2 + crate::bytecode::HEADER_REGISTERS,
            3 + crate::bytecode::HEADER_REGISTERS,
        ];

        /// The number in the physical frame of register 0 of `point`'s
        /// innermost scope.
        fn innermost_offset(stopped: &LeftAtPoll, point: &Point) -> u16 {
            let copy = &stopped.copy;
            copy.inlined_scope(point.scopes[0].scope)
                .expect("an inlined scope")
                .offset
        }

        /// `point` with `register` of its innermost scope at `place`.
        fn placed(point: &mut Point, register: u16, place: DescribedPlace) {
            let registers = &mut point.scopes[0].registers;
            registers.retain(|(each, _)| *each != register);
            registers.push((register, place));
            registers.sort_unstable_by_key(|(each, _)| *each);
        }

        fn two_registers_of_one_float(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            let Some(right) = point_inside_to_do(mutator, stopped) else {
                return;
            };
            let offset = innermost_offset(stopped, &right);
            let [first, second] = TEMPORARIES;
            let float_register = 5;
            mutator.jit.block.set(
                SavedRegisters::word_of_float(float_register),
                (-BOXED).to_bits(),
            );
            let places = [
                (DescribedPlace::Raw(RawSlot(1)), BOXED),
                (DescribedPlace::FloatRegister(float_register), -BOXED),
            ];
            for (place, value) in places {
                let mut point = right.clone();
                placed(&mut point, first, place);
                placed(&mut point, second, place);
                let raw_area = [0, BOXED.to_bits()];
                rebuilt(
                    mutator,
                    stopped,
                    (&point, &raw_area),
                    None,
                    |mutator, base, _| {
                        let words = [first, second].map(|register| {
                            let slot = base.register(u32::from(offset + register));
                            mutator.heap.walked_word(slot)
                        });
                        assert_eq!(words[0], words[1], "one object");
                        let float = mutator.heap.machine_value(words[0]);
                        assert_eq!(mutator.heap.float_value(float), Some(value));
                        assert!(float.as_object().is_some(), "a boxed Float");
                    },
                );
            }
        }

        /// A `Float64` several registers are bound to is boxed once at an
        /// exit, whether its double lies in the frame's raw area or in a
        /// float register the exit stub saved: a second box would only be a
        /// second allocation.
        // spec: vm.machine.raw-area
        #[test]
        fn a_float_in_two_registers_is_one_box_after_a_rebuild() {
            rebuilding_at_polls(two_registers_of_one_float);
        }

        fn a_block_over_its_home(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            let Some(point) = point_inside_to_do(mutator, stopped) else {
                return;
            };
            let offset = innermost_offset(stopped, &point);
            let (register, _) = *point.scopes[0]
                .registers
                .iter()
                .find(|(_, place)| *place == DescribedPlace::Virtual(0))
                .expect("a register of `to:do:` holds the block");
            let VirtualObject::Block { copied, .. } = &point.objects[0];
            let (home_register, _) = copied[0];
            let physical = stopped.physical;
            rebuilt(
                mutator,
                stopped,
                (&point, &[]),
                None,
                |mutator, base, resumption| {
                    let slot = base.register(u32::from(offset + register));
                    let closure = mutator
                        .heap
                        .machine_value(mutator.heap.walked_word(slot))
                        .as_object()
                        .expect("the block is made");
                    let home = mutator.heap.activation_reified(physical).expect("reified");
                    let captured = mutator.heap.closure_captured_frame(closure);
                    let captured = captured.expect("a closure captures a frame");
                    let heap = &mutator.heap;
                    assert!(heap.frame_object(home).same(heap.frame_object(captured)));
                    // It copied the vector `sum` and `last` are in, whose
                    // register `run:` still holds.
                    let copied = heap.closure_copied_values(closure).expect("copied");
                    let run = heap.activation_register_base(physical);
                    assert_eq!(copied.len(), 1);
                    assert_eq!(
                        heap.machine_word_of(copied[0]),
                        heap.frame_word_bits(run, home_register)
                    );
                    let Resumption::Interpreted {
                        activation,
                        program_counter,
                    } = resumption
                    else {
                        panic!("the interpreter goes on");
                    };
                    assert!(
                        heap.top_activation()
                            .is_some_and(|top| top.same(activation))
                    );
                    assert!(!activation.same(physical), "`to:do:` goes on");
                    assert_eq!(
                        program_counter as usize,
                        point.scopes[0].program_counter as usize
                    );
                },
            );
        }

        /// A block no one has made is made over the activation of the scope
        /// that is its home, which stands by then as an interpreter's frame
        /// and is married to the frame the block captured.
        // spec: vm.machine.eliminated-block-made-once
        #[test]
        fn a_block_names_the_home_rebuilt_before_it() {
            rebuilding_at_polls(a_block_over_its_home);
        }

        fn with_eden_full(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            // Once a run: filling eden takes a while.
            if REBUILT.get() > 0 {
                return;
            }
            let Some(mut point) = point_inside_to_do(mutator, stopped) else {
                return;
            };
            let offset = innermost_offset(stopped, &point);
            let [first, _] = TEMPORARIES;
            placed(&mut point, first, DescribedPlace::Raw(RawSlot(0)));
            let (block, _) = *point.scopes[0]
                .registers
                .iter()
                .find(|(_, place)| *place == DescribedPlace::Virtual(0))
                .expect("a register of `to:do:` holds the block");
            loop {
                let filling = mutator.new_float(BOXED);
                let object = filling.as_object().expect("a boxed Float");
                if mutator.heap.lies_old_and_remembered(object) {
                    break;
                }
            }
            rebuilt(
                mutator,
                stopped,
                (&point, &[BOXED.to_bits()]),
                None,
                |mutator, base, _| {
                    for register in [first, block] {
                        let slot = base.register(u32::from(offset + register));
                        let value = mutator.heap.machine_value(mutator.heap.walked_word(slot));
                        let object = value.as_object().expect("an object");
                        assert!(mutator.heap.lies_old_and_remembered(object));
                    }
                    mutator.heap.verify_remembered_set();
                },
            );
        }

        /// An exit makes what no object was yet with eden full: the box, the
        /// block and the frame it captures go to the old space, born
        /// remembered, and nothing collects, since the values the exit read
        /// are in no root.
        // spec: vm.heap.old-allocations-born-remembered
        // spec: vm.heap.collection-only-at-safepoint
        #[test]
        fn a_rebuild_allocates_with_eden_full() {
            rebuilding_at_polls(with_eden_full);
        }

        fn two_words_swapped(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            let Some(mut point) = point_inside_to_do(mutator, stopped) else {
                return;
            };
            let offset = innermost_offset(stopped, &point);
            let base = Heap::register_base_position(
                mutator.heap.activation_register_base(stopped.physical),
            );
            let [first, second] = TEMPORARIES;
            let slot = |register: u16| base.register(u32::from(offset + register));
            let own = Heap::receiver_register(2);
            let before = [first, second].map(|register| mutator.heap.walked_word(slot(register)));
            // None is the receiver's, 1.
            let [one, two, three] = [11, 12, 13]
                .map(|number| mutator.heap.machine_word_of(Value::small_integer(number)));
            mutator.heap.set_walked_word(slot(first), one);
            mutator.heap.set_walked_word(slot(second), two);
            let receiver = mutator.heap.walked_word(slot(own));
            // The receiver's value lies in a register's word, and the
            // register's in a constant.
            placed(
                &mut point,
                first,
                DescribedPlace::Tagged(FrameSlot(offset + second)),
            );
            placed(
                &mut point,
                second,
                DescribedPlace::Tagged(FrameSlot(offset + own)),
            );
            point.scopes[0].receiver = DescribedPlace::Tagged(FrameSlot(offset + first));
            placed(&mut point, 0, DescribedPlace::Constant(three));
            rebuilt(mutator, stopped, (&point, &[]), None, |mutator, _, _| {
                let word = |register| mutator.heap.walked_word(slot(register));
                assert_eq!([word(first), word(second), word(own)], [two, receiver, one]);
                assert_eq!(word(0), three);
            });
            for (register, bits) in [first, second].into_iter().zip(before) {
                mutator.heap.set_walked_word(slot(register), bits);
            }
        }

        /// A place may be the word another value goes to, in a ring as well:
        /// each is read before any word is written.
        // spec: vm.machine.exit-writes-every-scope
        #[test]
        fn a_rebuild_whose_places_overlap_reads_all_of_them_first() {
            rebuilding_at_polls(two_words_swapped);
        }

        fn a_noted_block(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            let Some(right) = point_inside_to_do(mutator, stopped) else {
                return;
            };
            let offset = innermost_offset(stopped, &right);
            let base = Heap::register_base_position(
                mutator.heap.activation_register_base(stopped.physical),
            );
            let [first, noted] = TEMPORARIES;
            let slot = |register: u16| base.register(u32::from(offset + register));
            let before = mutator.heap.walked_word(slot(noted));
            for made in [false, true] {
                let mut point = right.clone();
                let innermost = &mut point.scopes[0];
                innermost
                    .registers
                    .retain(|(each, _)| *each != first && *each != noted);
                innermost.retained = Some(RetainedRegisters {
                    noted: NotedWord {
                        slot: FrameSlot(offset + noted),
                        bit: 9,
                    },
                    registers: vec![(
                        first,
                        DescribedPlace::Constant(crate::heap::Immediate::boolean(true).bits()),
                    )],
                });
                mutator
                    .heap
                    .set_walked_word(slot(noted), u64::from(made) << 9);
                rebuilt(
                    mutator,
                    stopped,
                    (&point, &[]),
                    None,
                    |mutator, _, resumption| {
                        let Resumption::Interpreted { activation, .. } = resumption else {
                            panic!("the interpreter goes on");
                        };
                        assert_eq!(mutator.heap.retains_registers(activation), made);
                        let expected = if made {
                            crate::heap::Immediate::boolean(true).bits()
                        } else {
                            Word::DEAD_REGISTER_BITS
                        };
                        assert_eq!(mutator.heap.walked_word(slot(first)), expected);
                    },
                );
            }
            mutator.heap.set_walked_word(slot(noted), before);
        }

        /// A register only a block naming its frame's registers by
        /// reference still reads is written, and the frame marked to keep
        /// it, where the word the description names says the frame made such
        /// a block, and dropped where it made none.
        // spec: runtime.memory.variable-lifetime
        // spec: vm.activation.dead-registers-nilled
        #[test]
        fn a_scope_keeps_its_registers_for_a_block_only_where_it_made_one() {
            rebuilding_at_polls(a_noted_block);
        }

        thread_local! {
            /// Whether each root frame `the_root_s_noted_block` rebuilt had
            /// made its block.
            static ROOTS: std::cell::RefCell<std::collections::BTreeSet<bool>> =
                const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
        }

        fn the_root_s_noted_block(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            if stopped.scopes != 1 {
                return;
            }
            let (copy, installed) = (&stopped.copy, &stopped.installed);
            let point = copy.descriptions.point(stopped.offset);
            let point = point.expect("described");
            let Some(retained) = &point.scopes[0].retained else {
                return;
            };
            assert!(!retained.registers.is_empty(), "the block reads `count`");
            let argument_count = installed.code.argument_count;
            let divorce = Heap::machine_divorce(argument_count);
            assert_eq!(retained.noted.slot, FrameSlot(divorce.flags_register));
            assert_eq!(1 << retained.noted.bit, divorce.retains_registers_bit);
            let frame = Heap::physical_frame_of(stopped.physical);
            let base = frame.register_base(argument_count);
            // `bound`, the second argument, says which run it is
            // (`A_BLOCK_MADE_OR_NOT`).
            let registers = mutator.heap.activation_register_base(stopped.physical);
            let bound = mutator.heap.register(registers, 1).as_small_integer();
            let made = bound == Some(100_000);
            let caller = ScopeCursor::standing(stopped.physical)
                .below(&mutator.heap)
                .expect("a method sent it")
                .standing_activation();
            let words: Vec<u64> = (0..)
                .map(|register| base.register(register))
                .take(usize::try_from(installed.layout.room()).expect("a small frame"))
                .map(|slot| mutator.heap.walked_word(slot))
                .collect();
            for (register, bits) in (0..).zip(&stopped.slots) {
                mutator.heap.set_walked_word(base.register(register), *bits);
            }
            // Its class is found from the receiver, which a collection since
            // may have moved.
            let receiver = Heap::receiver_register(argument_count);
            (mutator.heap).set_walked_word(
                base.register(u32::from(receiver)),
                words[usize::from(receiver)],
            );
            // The stack as the walk of an exit finds it, before the frame
            // machine code pushed is the interpreter's.
            mutator.heap.fold_inlined_scopes(caller, 1);
            let left = LeftFrame {
                frame,
                installed,
                copy,
                header: FrameHeader::Unwritten {
                    caller: Heap::physical_frame_of(caller),
                },
                record: None,
            };
            let Resumption::Interpreted { activation, .. } = rebuild(mutator, &left, &point, None)
            else {
                panic!("the interpreter goes on");
            };
            mutator.heap.adjust_counted_depth(1);
            assert!(activation.same(stopped.physical));
            assert_eq!(mutator.heap.retains_registers(activation), made);
            for (register, place) in &retained.registers {
                let DescribedPlace::Tagged(slot) = place else {
                    panic!("`count` lies in a word of the frame: {place:?}");
                };
                let expected = if made {
                    stopped.slots[usize::from(slot.0)]
                } else {
                    Word::DEAD_REGISTER_BITS
                };
                let word = mutator
                    .heap
                    .walked_word(base.register(u32::from(*register)));
                assert_eq!(word, expected);
            }
            for (register, bits) in (0..).zip(words) {
                mutator.heap.set_walked_word(base.register(register), bits);
            }
            ROOTS.with_borrow_mut(|roots| roots.insert(made));
        }

        /// So does the frame's own scope, whose mark is a bit of the header
        /// word its code noted it in, and which the rebuilt frame's header is
        /// written from (`Heap::write_machine_frame`), where the walk of an
        /// exit finds a frame machine code pushed.
        // spec: runtime.memory.variable-lifetime
        // spec: vm.activation.dead-registers-nilled
        #[test]
        fn a_frame_keeps_its_registers_for_a_block_only_where_it_made_one() {
            // Each stress mode changes which code runs.
            if a_stress_mode_is_on() {
                return;
            }
            run_making_a_block_or_not(the_root_s_noted_block, &["runLightly", "runHeavily"]);
            let roots: Vec<bool> = ROOTS.take().into_iter().collect();
            assert_eq!(roots, [false, true]);
        }

        fn a_delivered_result(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
            let Some(mut point) = point_inside_to_do(mutator, stopped) else {
                return;
            };
            let offset = innermost_offset(stopped, &point);
            let [first, _] = TEMPORARIES;
            point.result = ResultKind::Tagged(first);
            point.scopes[0].registers.retain(|(each, _)| *each != first);
            let result = Value::small_integer(77);
            let expected = usize::try_from(point.scopes[0].program_counter).expect("fits") + 1;
            rebuilt(
                mutator,
                stopped,
                (&point, &[]),
                Some(result),
                |mutator, base, resumption| {
                    let slot = base.register(u32::from(offset + first));
                    let word = mutator.heap.walked_word(slot);
                    assert_eq!(
                        mutator.heap.machine_value(word).as_small_integer(),
                        Some(77)
                    );
                    let Resumption::Interpreted {
                        program_counter, ..
                    } = resumption
                    else {
                        panic!("the interpreter goes on");
                    };
                    assert_eq!(program_counter as usize, expected);
                },
            );
        }

        /// The value of the call a frame waited for goes where the
        /// innermost scope's instruction puts it, and that scope goes on
        /// past the instruction.
        // spec: vm.machine.scope-resumes-at-boundary
        #[test]
        fn a_rebuild_with_a_result_goes_on_past_the_call() {
            rebuilding_at_polls(a_delivered_result);
        }
    }

    /// An exit drops the register of an inlined scope that nothing needs
    /// any more, where optimized code stored nothing: what lay in the word
    /// before is no value of the frame's, and a walk over the senders reads
    /// a method's arguments (`jit::sender_or_parent_of`).
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn an_exit_drops_an_argument_the_inlined_scope_needs_no_more() {
        let Polled {
            answer, recorder, ..
        } = run_polling_with(
            (AN_ARGUMENT_DEAD_IN_A_LOOP, 200),
            2_000,
            None,
            (|_| {}, |_| {}),
        );
        assert_eq!(answer, 4_000);
        if a_stress_mode_is_on() {
            return;
        }
        let selector = Some(Symbol::intern("of:upTo:"));
        let words: Vec<Option<u64>> = recorder
            .exits
            .iter()
            .filter(|exit| exit.inlined && exit.frames[0].selector == selector)
            .map(|exit| exit.first_arguments[0])
            .collect();
        assert!(!words.is_empty(), "a poll of the inlined loop exits");
        assert!(
            words
                .iter()
                .all(|word| *word == Some(crate::heap::Word::DEAD_REGISTER_BITS)),
            "{words:x?}"
        );
    }

    /// `AN_ARGUMENT_DEAD_IN_A_LOOP` with `inner:`, too heavy to be inlined,
    /// between `run:` and `of:upTo:`, so that machine code calls the copy
    /// that inlines the latter, and with a loop in `heavy:`, as heavy, which
    /// `of:upTo:` calls at each turn.
    const AN_ARGUMENT_DEAD_BESIDE_CALLS: &str = indoc! {"
        class Subject = Object new () (
          heavy: value = (
            | last index ::= 0. |
            [index < 8] whileTrue: [
              last:: {index. index. index. index. index. index. index. index}.
              index:: index + 1.
            ].
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            last:: ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4)).
            ^index
          )

          public of: box upTo: limit = (
            |
              index ::= box size.
              last
            |
            [index < limit] whileTrue: [
              CALL
              last:: {index. index. index. index. index. index. index. index}.
              index:: index + 1.
            ].
            ^index
          )

          inner: count = (
            | last |
            last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
            last:: ((count max: 1) max: (count max: 2)) max: ((count max: 3) max: (count max: 4)).
            ^self of: (Array new: 3) upTo: count
          )

          public run: count = (
            |
              sum ::= 0.
              round ::= 0.
            |
            [round < 2] whileTrue: [
              sum:: sum + (self inner: count).
              round:: round + 1.
            ].
            ^sum
          )
        )
    "};

    thread_local! {
        /// The first argument of `of:upTo:`'s scope, made the interpreter's
        /// as `heavy:`, which it called and which had left its code, returned.
        static ARGUMENTS_BELOW: std::cell::RefCell<Vec<u64>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    fn note_the_argument_below_heavy(
        mutator: &mut Mutator<'_>,
        moment: crate::jit::held::AtReturn,
    ) -> bool {
        if moment == crate::jit::held::AtReturn::Stands {
            let scopes = crate::jit::held::scopes_at_a_return(mutator, moment);
            return (scopes[0].compiled()).is_some_and(|scope| !scope.is_own());
        }
        let heap = &mutator.heap;
        let innermost = heap.top_activation().expect("it was rebuilt");
        if matches!(heap.activation_kind(innermost),
            crate::types::ActivationKind::Method(name) if name == Symbol::intern("of:upTo:"))
        {
            let word = heap.frame_word_bits(heap.activation_register_base(innermost), 0);
            ARGUMENTS_BELOW.with_borrow_mut(|words| words.push(word));
        }
        true
    }

    /// So does an exit inside a copy machine code called, for the frame it
    /// left, and whatever makes the frame that waits for a callee the
    /// interpreter's, which stands in its copy until then: each at the
    /// inlined scope `of:upTo:`, whose first argument nothing reads on.
    // spec: vm.machine.optimized-frame-is-interpreters
    #[test]
    fn an_exit_of_a_called_copy_or_of_its_callee_drops_the_argument_too() {
        for calling in [false, true] {
            ARGUMENTS_BELOW.take();
            let source = AN_ARGUMENT_DEAD_BESIDE_CALLS.replace(
                "CALL",
                if calling {
                    "last:: self heavy: index."
                } else {
                    ""
                },
            );
            let rebuilds = |interpreter: &mut Interpreter| {
                interpreter.enter(|mutator| {
                    mutator.jit.rebuild_at_return = Some(note_the_argument_below_heavy);
                });
            };
            let configure = if calling {
                rebuilds
            } else {
                |_: &mut Interpreter| {}
            };
            let Polled {
                answer, recorder, ..
            } = run_polling_with((&source, 200), 2_000, None, (configure, |_| {}));
            assert_eq!(answer, 4_000);
            if a_stress_mode_is_on() {
                return;
            }
            let inlined = Some(Symbol::intern("of:upTo:"));
            let left_itself = recorder
                .exits
                .iter()
                .filter(|exit| exit.inlined && exit.frames[0].selector == inlined)
                .map(|exit| exit.first_arguments[0].expect("it takes one"));
            let words: Vec<u64> = if calling {
                ARGUMENTS_BELOW.take()
            } else {
                left_itself.collect()
            };
            assert!(!words.is_empty(), "calling: {calling}, no such exit");
            assert!(
                words
                    .iter()
                    .all(|word| *word == crate::heap::Word::DEAD_REGISTER_BITS),
                "calling: {calling}, {words:x?}"
            );
        }
    }

    /// `run` hands `held:` a `WeakArray` and answers 1 where its slot is
    /// `nil` once the loop there ends. `held:`, which `run`'s copy inlines,
    /// makes no block that reads its registers by reference, `no` being
    /// `false`, and its loop reads `object` no more.
    const A_VARIABLE_NOTHING_READS_ON: &str = indoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            weak = platform kernel WeakArray new: 1.
            no = false.
          |
        ) (
          public held: slots = (
            |
              object ::= nil.
              index ::= 0.
            |
            no ifTrue: [object:: nil].
            [index < 4000] whileTrue: [
              index:: index + 1.
              {index}.
            ].
            ^slots at: 1
          )

          public run = (
            ^(self held: weak) isNil ifTrue: [1] ifFalse: [0]
          )
        )
    "};

    /// The register of `held:`'s `object`: the first past its argument and
    /// the header.
    const OBJECT: u16 = 1 + crate::bytecode::HEADER_REGISTERS;

    /// At the first poll alone, gives the innermost frame, `held:`'s, an
    /// array in `object` that otherwise only the `WeakArray` holds, and
    /// installs a copy like `run`'s again for the frame to switch into.
    fn hold_an_array(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
        mutator.jit.after_poll_exit = None;
        let innermost = mutator.heap.top_activation().expect("the frame stands");
        let base = mutator.heap.activation_register_base(innermost);
        let array = mutator.new_array(vec![crate::Value::nil()]);
        let slots = mutator
            .heap
            .register(base, 0)
            .as_object()
            .expect("an array");
        mutator
            .heap
            .weak_array_set_element(slots, 0, crate::Value::object(array));
        mutator
            .heap
            .set_register(base, OBJECT, crate::Value::object(array));
        install_the_copy_again(mutator, stopped);
    }

    /// `hold_an_array` for a frame that made a block reading its registers
    /// by reference, as its own copy's code would have noted it.
    fn hold_an_array_for_a_block(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
        let innermost = mutator.heap.top_activation().expect("the frame stands");
        mutator.heap.retain_registers(innermost);
        hold_an_array(mutator, stopped);
    }

    /// A frame that made a block reading its registers by reference is
    /// folded into no copy whose code makes none in its scope: the copy's
    /// exits write the scope's header without the mark, and the collector
    /// would drop what the block still reads. One that made none is folded,
    /// and its variable let go.
    // spec: vm.machine.switch-into-optimized-code
    // spec: runtime.memory.variable-lifetime
    #[test]
    fn a_frame_that_retains_its_registers_is_folded_into_no_scope_that_notes_none() {
        for (hook, retained) in [
            (hold_an_array as PollHook, false),
            (hold_an_array_for_a_block, true),
        ] {
            let (mut interpreter, _, instance) = subject_of(A_VARIABLE_NOTHING_READS_ON, true);
            interpreter.set_every_safepoint_exits(true);
            interpreter.set_stress(StressMode::ReenterLoops, true);
            for _ in 0..6 {
                assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 1);
            }
            interpreter.set_scavenge_threshold(16 * 1024);
            interpreter.enter(|mutator| mutator.jit.after_poll_exit = Some(hook));
            let before = interpreter.jit_statistics();
            let answer = send_for_integer(&mut interpreter, &instance, "run");
            let after = interpreter.jit_statistics();
            if a_stress_mode_is_on() {
                continue;
            }
            let held = interpreter.enter(|mutator| mutator.jit.after_poll_exit.is_none());
            assert!(held, "a poll's exit came");
            let folded = after.optimized_switches_folding - before.optimized_switches_folding;
            assert_eq!(answer, i64::from(!retained), "{folded} folded");
            assert_eq!(folded > 0, !retained, "{folded} folded");
        }
    }

    /// `mix:times:`, which `run`'s copy inlines, loops over a value of every
    /// kind the code past the loop's head takes a register to hold: numbers
    /// it counts in machine registers, a `Float` it reads, which `run` holds
    /// too, and one it computes that no `SmallFloat64` holds, both kept as
    /// doubles, a Boolean, a constant, and one value two variables hold;
    /// while `run` keeps values of its own below it. Each turn allocates, so
    /// that polls stop the loop. `run` answers how many of six values are what
    /// they should be.
    const EVERY_KIND_OF_PLACE: &str = indoc! {"
        class Subject = Object new () (
          mix: scale times: limit = (
            |
              sum ::= 1.0e200.
              index ::= 0.
              even ::= true.
              fixed ::= 3.
              other = limit.
            |
            [index < limit] whileTrue: [
              {index}.
              sum:: sum + scale.
              even:: index = fixed.
              index:: index + 1.
            ].
            ^{sum. even. fixed. other}
          )

          public run = (
            |
              before = {7}.
              weight = 0.25 * 2.0.
              mixed = self mix: weight times: 4000.
              right ::= 0.
            |
            (mixed at: 1) = 1.0e200 ifTrue: [right:: right + 1].
            (mixed at: 2) = false ifTrue: [right:: right + 1].
            (mixed at: 3) = 3 ifTrue: [right:: right + 1].
            (mixed at: 4) = 4000 ifTrue: [right:: right + 1].
            (before at: 1) = 7 ifTrue: [right:: right + 1].
            weight = 0.5 ifTrue: [right:: right + 1].
            ^right
          )
        )
    "};

    /// A frame interpreted at a loop's head goes into the copy that inlined
    /// its body with each value where the code past the poll takes it from
    /// -- a machine register, a float register, a raw slot or a frame word
    /// --, each checked in the activation that holds it: the facts name an
    /// activation of the chain and a register of its own, in the callee and
    /// in the caller. What the run answers is the interpreter's.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_switch_in_fills_every_kind_of_place() {
        use crate::jit::baseline::BodyRole;
        use crate::jit::macro_assembler::{Abi, MacroAssembler};
        use crate::jit::optimizing::metadata::Holds;
        use crate::jit::optimizing::{Speculation, compile_tree, tree_of_run};

        let tree = tree_of_run(EVERY_KIND_OF_PLACE, "run");
        let copy = compile_tree(
            &tree,
            MacroAssembler::new(Abi::host()),
            BodyRole::Method,
            false,
            Speculation::Traps,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        let poll = copy
            .polls
            .iter()
            .find(|poll| poll.facts.scopes.len() == 2)
            .expect("the inlined loop polls");
        assert!(!poll.facts.refused);
        let words = &poll.facts.words;
        type Kind = (&'static str, fn(&Holds) -> bool);
        let kinds: [Kind; 4] = [
            ("a number", |holds| *holds == Holds::SmallInteger),
            ("a Boolean", |holds| *holds == Holds::Boolean),
            ("a Float", |holds| *holds == Holds::Float),
            ("another's value", |holds| *holds == Holds::SameValue),
        ];
        for (what, holds) in kinds {
            assert!(
                words
                    .iter()
                    .any(|fact| fact.register.scope == 0 && holds(&fact.holds)),
                "{what}: {words:?}"
            );
        }
        // `weight` in `run`'s own frame.
        assert!(
            words
                .iter()
                .any(|fact| fact.register.scope == 1 && fact.holds == Holds::Float),
            "{words:?}"
        );

        let instantiated = EVERY_KIND_OF_PLACE.replacen(
            "class Subject =",
            "class Subject usingPlatform: platform =",
            1,
        );
        let (mut interpreter, _, instance) = subject_of(&instantiated, true);
        interpreter.set_every_safepoint_exits(true);
        interpreter.set_stress(StressMode::ReenterLoops, true);
        for _ in 0..6 {
            assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 6);
        }
        interpreter.set_scavenge_threshold(16 * 1024);
        interpreter.enter(|mutator| mutator.jit.after_poll_exit = Some(install_the_copy_once_more));
        let before = interpreter.jit_statistics();
        assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 6);
        let after = interpreter.jit_statistics();
        if a_stress_mode_is_on() {
            return;
        }
        assert!(
            after.optimized_switches_folding > before.optimized_switches_folding,
            "the callee's frame switches into its caller's copy: {after:?}"
        );
    }

    /// `install_the_copy_again` at the first poll alone, so that the frame
    /// switches into another install's copy than it left.
    fn install_the_copy_once_more(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
        mutator.jit.after_poll_exit = None;
        install_the_copy_again(mutator, stopped);
    }

    /// `note_the_head`, and at the first poll has the machine code of `spare`,
    /// compiled before `run:`'s copy, freed, so that the next compaction has
    /// the copy to slide.
    fn note_the_head_and_free_the_spare_body(mutator: &mut Mutator<'_>, left: &LeftAtPoll) {
        note_the_head(mutator, left);
        let spare = mutator.jit.bodies.iter().find_map(|body| {
            let code = body.code.upgrade()?;
            (body.is_entrant() && code.argument_count == 0).then_some(code)
        });
        if let Some(spare) = spare {
            crate::jit::abandon(mutator, &spare);
        }
    }

    /// A frame goes back into its optimized code at the poll it left after
    /// a compaction of the code zone moved the copy: under the stress mode
    /// `COMPACT_CODE`, which compacts the zone at every safepoint and every
    /// other time spares the bodies with optimized code, sliding them, a frame
    /// went back in at a copy that starts elsewhere than where it left it,
    /// the head's entry looked up afresh, and the sum is the interpreter's.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_frame_switches_back_into_the_copy_a_compaction_moved() {
        HEADS.take();
        let source = AN_ARGUMENT_DEAD_IN_A_LOOP
            .replace(
                "  public run: count = (",
                "  spare = (\n    | index ::= 0. |\n    [index < 3] whileTrue: [index:: index + 1].\n  )\n\
                 \x20 public run: count = (",
            )
            .replace(
                "[round < 2] whileTrue: [",
                "count = 100 ifTrue: [self spare].\n[round < 2] whileTrue: [",
            );
        let Polled {
            answer, statistics, ..
        } = run_polling_with(
            (&source, 200),
            300,
            Some(note_the_head_and_free_the_spare_body),
            (
                |_| {},
                |interpreter| interpreter.set_stress(StressMode::CompactCode, true),
            ),
        );
        assert_eq!(answer, 600);
        if a_stress_mode_is_on() {
            return;
        }
        let heads = HEADS.take();
        assert!(
            heads.iter().any(|head| head.moved_copy),
            "a compaction moved a copy a frame had left: {heads:?}"
        );
        // Every one whose copy stands goes back in; where the compaction
        // spared none, the frame waits for the next copy.
        assert!(
            statistics.optimized_switches >= heads.len() as u64,
            "{heads:?} {statistics:?}"
        );
    }

    /// Frees every optimized copy and compiles the one the frame that left
    /// ran afresh, for the same body and key: what a safepoint
    /// that frees a copy and then installs what was requested since can
    /// do. Under no stress mode the copy is installed again.
    fn install_the_copy_again(mutator: &mut Mutator<'_>, stopped: &LeftAtPoll) {
        let physical = stopped.physical;
        let code = mutator.heap.activation_code(physical);
        let frame = mutator.heap.activation_receiver_and_current_class(physical);
        crate::jit::invalidate_all_optimized(
            mutator,
            crate::trace_events::InvalidationCause::BulkForward,
        );
        let cause = crate::jit::RequestCause {
            spent_by: &code,
            walk_end: crate::trace_events::RecompileWalkEnd::NotWalked,
        };
        crate::jit::request_optimization(mutator, &code, Some(frame), cause);
        crate::jit::optimize_requested(mutator);
        let key = crate::jit::activation_key(&mutator.heap, &code, physical);
        let installed = match key {
            Some(key) => mutator.jit.copy_of(&code, key).is_some(),
            None => mutator.jit.optimized(&code).is_some(),
        };
        assert!(
            a_stress_mode_is_on() || installed,
            "the copy is installed again"
        );
    }

    /// A frame that left its optimized code at a poll goes into a copy
    /// installed for the same body and key since its own was freed by that
    /// copy's own facts, which name the loop's head and never the poll the
    /// frame left at, answering the interpreter's sum.
    // spec: vm.machine.entered-only-at-entries
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_copy_installed_again_in_its_place_takes_the_frame_by_its_own_facts() {
        let Polled {
            answer, statistics, ..
        } = run_polling_without_a_block(2_000, Some(install_the_copy_again));
        assert_eq!(answer, 4_000);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(statistics.optimized_switches_folding >= 1, "{statistics:?}");
        assert_eq!(
            statistics.optimized_switches,
            statistics.safepoint_exits + statistics.eden_full_exits,
            "{statistics:?}"
        );
        assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
    }

    /// Makes the optimized code compiled from now on give no poll an entry.
    fn refuse_poll_entries(interpreter: &mut Interpreter) {
        interpreter.enter(|mutator| mutator.jit.refuse_poll_entries = true);
    }

    /// A frame that leaves a copy whose polls have no entry has none to go
    /// back to: its loop goes on in baseline code, the exit counts no scope
    /// left interpreted for a switch, and the sum is the interpreter's.
    // spec: vm.machine.back-into-optimized-code
    #[test]
    fn a_frame_of_a_copy_without_entries_goes_on_in_baseline_code() {
        let Polled {
            answer,
            recorder,
            statistics,
            ..
        } = run_polling_with(
            (AN_ALLOCATING_INLINED_LOOP, 10100),
            2_000,
            None,
            (refuse_poll_entries, |_| {}),
        );
        assert_eq!(answer, 2_000 * 2_001);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(statistics.safepoint_exits >= 1, "{statistics:?}");
        assert_eq!(statistics.scopes_left_interpreted, 0, "{statistics:?}");
        assert_eq!(statistics.optimized_switches, 0, "{statistics:?}");
        assert!(statistics.materialized_blocks >= 1, "{statistics:?}");
        assert!(!recorder.resumptions.is_empty(), "baseline code goes on");
    }

    /// Such a loop leaves its baseline code no more often than its body's
    /// budget runs out, however many turns are left.
    // spec: vm.machine.back-into-optimized-code
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_loop_without_an_entry_tries_the_copy_once_a_budget() {
        const BUDGET: i64 = 20_000;
        for count in [2_000, 8_000] {
            let Polled {
                answer, statistics, ..
            } = run_polling_with(
                (AN_ALLOCATING_INLINED_LOOP, 10100),
                count,
                None,
                (refuse_poll_entries, |interpreter| {
                    interpreter.set_stress(StressMode::OptimizeEarly, false);
                    interpreter.set_optimization_budget(BUDGET);
                }),
            );
            assert_eq!(answer, count * (count + 1));
            if a_stress_mode_is_on() {
                return;
            }
            assert!(statistics.materialized_blocks >= 1, "{statistics:?}");
            // A turn spends less than forty of the budget's instructions.
            let budgets = count * 40 / BUDGET + 1;
            assert!(
                statistics.budget_exits <= budgets.unsigned_abs(),
                "{statistics:?}"
            );
            assert_eq!(
                statistics.optimized_switch_refusals,
                statistics.budget_exits + statistics.safepoint_exits,
                "{statistics:?}"
            );
        }
    }
}

/// `work:with:`, inherited by `First` and `Second`, loops over its
/// partner's `work: 0 with:`, which runs no loop of its own but sends
/// `burn:`, whose loop makes `count` arrays.
#[cfg(debug_assertions)]
const A_BODY_BELOW_ITSELF: &str = indoc! {"
    class Subject = Object new (
      |
        count ::= 1.
      |
    ) (
      class Base = Object new () (
        burn: turns = (
          |
            sum ::= 0.
            index ::= 0.
            last
          |
          [index < turns] whileTrue: [
            last:: {index. index. index. index. index. index. index. index}.
            sum:: sum + (last at: 8).
            index:: index + 1.
          ].
          ^sum
        )
        public work: turns with: partner = (
          |
            total ::= 0.
            turn ::= 0.
          |
          turns = 0 ifTrue: [
            total:: total + 1 - 2 + 3 - 4 + 5 - 6 + 7 - 8 + 4.
            total:: total + 1 - 2 + 3 - 4 + 5 - 6 + 7 - 8 + 4.
            total:: total + 1 - 2 + 3 - 4 + 5 - 6 + 7 - 8 + 4.
            total:: total + 1 - 2 + 3 - 4 + 5 - 6 + 7 - 8 + 4.
            total:: total + (self burn: count).
            count:: 1.
          ].
          [turn < turns] whileTrue: [
            total:: total + (partner work: 0 with: self).
            turn:: turn + 1.
          ].
          ^total
        )
      ) : ()
      class First = Base new () () : ()
      class Second = Base new () () : ()
      public many = (
        count:: 3500.
      )
      public first = (
        ^First new
      )
      public second = (
        ^Second new
      )
      public base = (
        ^Base
      )
    ) : ()
"};

/// A frame stands in its copy through a collection a callee asks for, and
/// goes on there though its body's row is parked meanwhile for the copy of
/// another key, whose compile is then put off: `work:with:` of a `Second`, sent
/// by the frame of a `First`, is the recompilee of `burn:`'s run-out, which
/// comes after the collection.
#[cfg(debug_assertions)]
// spec: vm.machine.standing-frames
#[test]
fn a_recompile_put_off_leaves_the_caller_in_its_copy() {
    let module = ns_syntax::parse(A_BODY_BELOW_ITSELF).expect("parse");
    let resolved = crate::resolve(
        module,
        A_BODY_BELOW_ITSELF.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    interpreter.set_stress(StressMode::ClearCaches, false);
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_stress(StressMode::StepDebugger, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    // The frame that asks for the scavenge leaves for it, its callers do not.
    interpreter.set_every_safepoint_exits(true);
    interpreter.set_optimization_budget(5_000);
    let class = interpreter.load_module(&resolved);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let made = |interpreter: &mut Interpreter, name: &str| {
        expect_ok(interpreter.send(&subject, Symbol::intern(name), &[]), name)
    };
    let first = made(&mut interpreter, "first");
    let partner = made(&mut interpreter, "first");
    let second = made(&mut interpreter, "second");
    let work = |interpreter: &mut Interpreter, partner: &crate::Root, turns: i64| {
        let turns = interpreter.stash(crate::Value::small_integer(turns));
        let selector = Symbol::intern("work:with:");
        let answer = interpreter.send(&first, selector, &[turns, partner.clone()]);
        expect_ok(answer, "work:with:");
    };
    // Both classes seen before the copy is made, so that neither traps.
    work(&mut interpreter, &second, 2);
    for _ in 0..20 {
        work(&mut interpreter, &partner, 500);
    }
    made(&mut interpreter, "many");
    interpreter.set_optimization_budget(40_000);
    interpreter.set_scavenge_threshold(64 * 1024);
    let base = made(&mut interpreter, "base");
    let (code, held) = interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &base,
            MethodSide::Instance,
            Symbol::intern("work:with:"),
        )
        .expect("the method");
        // The body ran most of its wait, and its next copy finds no room.
        crate::jit::budgets::spend_down_to(mutator, &code, 5_000);
        let lean = code.jit.map.get();
        mutator.jit.bodies[lean as usize].optimized_needed = u32::MAX;
        mutator.jit.zone_exhausted = true;
        (code, mutator.jit.held_compiles)
    });
    let before = interpreter.jit_statistics();
    work(&mut interpreter, &second, 40);
    let after = interpreter.jit_statistics();
    let held_after = interpreter.enter(|mutator| mutator.jit.held_compiles);
    if a_stress_mode_is_on() {
        return;
    }
    // `burn:`'s run-out had the walk ask for the copy for `Second`, and that
    // compile was put off.
    assert!(after.safepoint_exits > before.safepoint_exits);
    assert_eq!(after.recompilees_above - before.recompilees_above, 1);
    assert_eq!(held_after, held + 1, "put off");
    let installed = |copy: &&crate::jit::CustomizedCopy| copy.body != crate::jit::NO_BODY;
    assert_eq!(code.jit.copies.borrow().iter().filter(installed).count(), 1);
    // The frame of `First` never left its copy.
    assert_eq!(after.optimized_switches, before.optimized_switches);
    assert_eq!(
        after.scopes_left_interpreted,
        before.scopes_left_interpreted
    );
    assert!(after.returns_into_standing > before.returns_into_standing);
}

/// `looping`, `keeping`, which makes a block every turn, and `calling`, whose
/// copy inlines `turning`, loop and, once a run, send a message the setter of
/// the class's slot `doesNotUnderstand` answers, which has optimized code leave
/// the frame to the interpreter at the 10th turn.
#[cfg(debug_assertions)]
const LOOPS_LEFT_ONCE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | doesNotUnderstand ::= nil. |
    ) (
      turning = (
        |
          index ::= 0.
        |
        [index < 40] whileTrue: [
          index = 10 ifTrue: [ self missing. ].
          index:: index + 1.
        ].
        ^index
      )
      public looping = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 40] whileTrue: [
          sum:: sum + (index = 10 ifTrue: [self missing. 100] ifFalse: [1]).
          index:: index + 1.
        ].
        ^sum
      )
      public keeping = (
        |
          sum ::= 0.
          index ::= 0.
          kept
        |
        [index < 40] whileTrue: [
          kept:: [sum].
          sum:: sum + (index = 10 ifTrue: [self missing. 100] ifFalse: [1]).
          index:: index + 1.
        ].
        ^kept value
      )
      public calling = (
        |
          sum ::= 0.
          round ::= 0.
        |
        [round < 3] whileTrue: [
          sum:: sum + self turning.
          round:: round + 1.
        ].
        ^sum
      )
      public first = (
        ^1
      )
    ) : ()
"};

/// A full collection frees the code id of a body nothing runs, and the body
/// takes another at its next push. Its copy stays, and takes a frame that
/// left it back at the next backward jump all the same: the body's own, a
/// reified one, and one of a body the copy inlined; though another body has
/// the old id by then, which the copy names nothing by.
#[cfg(debug_assertions)]
// spec: vm.machine.switch-into-optimized-code
// spec: vm.machine.zone-keeps-no-body-alive
#[test]
fn a_copy_takes_its_frames_back_after_its_body_s_code_id_changed() {
    for (selector, sum, switches) in [
        ("looping", 139, [1, 0, 0]),
        ("keeping", 139, [1, 0, 1]),
        ("calling", 120, [3, 3, 0]),
    ] {
        let (mut interpreter, class, instance) = subject_of(LOOPS_LEFT_ONCE, true);
        // Every send has run before a copy is made, so that `calling`'s
        // inlines the loop.
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        for run in 0..8 {
            interpreter.set_stress(StressMode::OptimizeEarly, run >= 2);
            let answer = send_for_integer(&mut interpreter, &instance, selector);
            assert_eq!(answer, sum, "{selector}");
        }
        let [code, other] = [selector, "first"].map(|name| {
            interpreter.enter(|mutator| {
                let name = Symbol::intern(name);
                crate::interpreter::method_code(mutator, &class, MethodSide::Instance, name)
                    .expect("the method")
            })
        });
        let (old, inlined) = interpreter.enter(|mutator| {
            let old = mutator.heap.minted_code_id(&code);
            let inlined = mutator.jit.inlined_bodies(&code);
            (old.expect("the body ran"), inlined)
        });
        interpreter.collect_now();
        if !a_stress_mode_is_on() {
            interpreter.enter(|mutator| {
                assert!(mutator.heap.code(old).is_none(), "{selector}: freed");
                while mutator.heap.code(old).is_none() {
                    let body = std::rc::Rc::new((*other).clone());
                    mutator.heap.code_id(&body);
                }
            });
        }
        let before = interpreter.jit_statistics();
        let answer = send_for_integer(&mut interpreter, &instance, selector);
        assert_eq!(answer, sum, "{selector}");
        let after = interpreter.jit_statistics();
        if a_stress_mode_is_on() {
            continue;
        }
        assert_eq!(inlined > 0, switches[1] > 0, "{selector}: inlines the loop");
        let new = interpreter.enter(|mutator| mutator.heap.minted_code_id(&code));
        assert_ne!(new, Some(old), "{selector}: the body has another id");
        assert_eq!(
            after.optimized_bodies, before.optimized_bodies,
            "{selector}: the copy of before the collection"
        );
        assert_eq!(
            after.optimized_switch_refusals, before.optimized_switch_refusals,
            "{selector}: refused"
        );
        let made = [
            after.optimized_switches - before.optimized_switches,
            after.optimized_switches_folding - before.optimized_switches_folding,
            after.optimized_switches_reified - before.optimized_switches_reified,
        ];
        assert_eq!(made, switches, "{selector}: all, folding, reified");
    }
}

/// The search for a frame's copy asserts that the copy is one of the frame's
/// own body, since nothing after it compares the two: `looping` and `keeping`
/// have one key on one receiver, and `looping`'s row is made to name the copy
/// of `keeping`, which passes for its own by tier and key.
#[cfg(debug_assertions)]
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_slot_that_names_another_body_s_copy_is_found() {
    use crate::interpreter::{Arguments, inline_cache::FeedbackBase};

    let (mut interpreter, _, instance) = subject_of(LOOPS_LEFT_ONCE, true);
    for _ in 0..6 {
        for selector in ["looping", "keeping"] {
            let answer = send_for_integer(&mut interpreter, &instance, selector);
            assert_eq!(answer, 139, "{selector}");
        }
    }
    if a_stress_mode_is_on() {
        return;
    }
    interpreter.enter(|mutator| {
        let receiver = mutator.fetch(&instance);
        let current_class = mutator.class_of(receiver);
        let [looping, keeping] = ["looping", "keeping"].map(|name| {
            mutator
                .heap
                .class_application(current_class)
                .and_then(|application| {
                    let method = application.mixin.compiled_method(Symbol::intern(name));
                    method.cloned()
                })
                .expect("the method")
        });
        let code = std::rc::Rc::clone(&looping.code);
        let activation = mutator
            .heap
            .push_activation(
                crate::heap::ActivationHeader {
                    receiver,
                    current_class: Some(current_class),
                    kind: crate::types::ActivationKind::Method(looping.selector),
                    method: Some(looping),
                    code: std::rc::Rc::clone(&code),
                    feedback_base: FeedbackBase::NOT_ASSIGNED,
                    then: crate::types::Continuation::Deliver,
                    counted: true,
                },
                Arguments::Values(&[].as_slice()),
                0,
            )
            .expect("room");
        let found = |mutator: &Mutator<'_>| {
            crate::jit::copy_of_activation(&mutator.jit, &mutator.heap, activation)
                .map(|(index, _)| index)
        };
        let key = crate::jit::activation_key(&mutator.heap, &code, activation).expect("a key");
        let own = found(mutator).expect("`looping` has its copy");
        let other = keeping.code.jit.copy_row(key).expect("the same key").body;
        assert_ne!(other, crate::jit::NO_BODY, "`keeping` has its copy");
        assert_ne!(other, own);
        code.jit.set_copy_body(key, other);
        let search = std::panic::AssertUnwindSafe(|| found(mutator));
        let panic = std::panic::catch_unwind(search).expect_err("the assertion fires");
        code.jit.set_copy_body(key, own);
        assert_eq!(found(mutator), Some(own));
        mutator.heap.pop_activation(activation);
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied());
        assert_eq!(
            message,
            Some("internal: a body's slot names a copy of its own code")
        );
    });
}

/// What becomes of a budget row armed for a switch, and left at 0 by a
/// frame that entered its copy without spending it, once an exit that is no
/// collection's throws a frame out of a copy that runs its body.
#[cfg(debug_assertions)]
mod leftover_armings {
    use super::*;
    use crate::StressMode;
    use crate::jit::{CustomizedCopy, NO_BODY, budgets};
    use crate::{JitStatistics, Value};
    use std::rc::Rc;

    /// `run:` loops over `inner:`, which loops itself, and over `ask:`,
    /// both of which its copy inlines. At `run:`'s 11th turn `allocate:`,
    /// too large to be inlined, makes `within` arrays in each turn of
    /// `inner:then:`'s loop and `after` arrays past that loop, and the
    /// next turn, which a frame thrown out runs interpreted, leaves
    /// `inner:then:` out, whose entry would take its row's run-out; from `run:`'s
    /// turn `limit` on `ask:` is handed `other`, which `changing` makes of
    /// a class it was never handed before, so that the copy traps there.
    /// `calling:` calls `allocate:` at every turn, for `burnt` arrays at the
    /// 11th, and `poke:`, whose send the setter of a slot
    /// `doesNotUnderstand` answers from turn `from` on, an exit each time.
    const A_LOOP_OVER_AN_INLINED_LOOP: &str = indoc! {"
        class Subject = Object new (
          |
            within ::= 20.
            after ::= 20.
            limit ::= 30.
            usual = Usual new.
            other ::= Usual new.
            ghost = Ghost new.
            burnt ::= 0.
            from ::= 20.
          |
        ) (
          class Ghost = Object new (
            | public doesNotUnderstand ::= nil. |
          ) (
          ) : ()
          class Usual = Object new () (
            public weight = (
              ^1
            )
          ) : ()
          class Other = Object new () (
            public weight = (
              |
                index ::= 0.
              |
              [index < 2] whileTrue: [index:: index + 1].
              ^index - 1
            )
          ) : ()
          ask: value = (
            ^value weight
          )
          allocate: count = (
            |
              index ::= 0.
              sum ::= 0.
              last
            |
            [index < count] whileTrue: [
              last:: {index. index. index. index. index. index. index. index}.
              sum:: sum + (last at: 1) + (last at: 2) - (last at: 3).
              sum:: sum + (last at: 4) + (last at: 5) - (last at: 6).
              sum:: sum - (last at: 7) - (last at: 8).
              index:: index + 1.
            ].
            ^sum
          )
          public inner: inside then: outside = (
            |
              index ::= 0.
              sum ::= 0.
            |
            [index < 6] whileTrue: [
              sum:: sum + (self allocate: inside).
              index:: index + 1.
            ].
            ^sum + (self allocate: outside)
          )
          public none = (
            within:: 0.
            after:: 0.
          )
          public collectingWithin = (
            within:: 500.
          )
          public collectingAfter = (
            after:: 2000.
          )
          public fractional = (
            within:: 0.5.
          )
          public changing = (
            other:: Other new.
          )
          public restoring = (
            other:: Usual new.
          )
          public late = (
            limit:: 3000.
          )
          public burning = (
            burnt:: 60.
          )
          public quiet = (
            from:: 1000000.
          )
          public poking = (
            from:: 20.
          )
          public pokingLate = (
            from:: 40.
          )
          poke: turn = (
            ^turn < from ifTrue: [0] ifFalse: [ghost missing. 0]
          )
          public calling: turns = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              total:: total + (self allocate: (turn = 10 ifTrue: [burnt] ifFalse: [0])).
              total:: total + (self poke: turn).
              total:: total + (self ask: (turn < limit ifTrue: [usual] ifFalse: [other])).
              turn:: turn + 1.
            ].
            ^total
          )
          public making: turns = (
            |
              total ::= 0.
              turn ::= 0.
              made
            |
            [turn < turns] whileTrue: [
              made:: turn = 30 ifTrue: [{turn. turn}] ifFalse: [usual].
              total:: total + (self ask: (turn < limit ifTrue: [usual] ifFalse: [other])).
              turn:: turn + 1.
            ].
            ^total
          )
          public run: turns = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              turn = 11 ifFalse: [
                total:: total + (self
                  inner: (turn = 10 ifTrue: [within] ifFalse: [0])
                  then: (turn = 10 ifTrue: [after] ifFalse: [0])).
              ].
              total:: total + (self ask: (turn < limit ifTrue: [usual] ifFalse: [other])).
              turn:: turn + 1.
            ].
            ^total
          )
        ) : ()
    "};

    /// The JIT's own budget, which no loop below spends in its measured run.
    const PLAIN_BUDGET: i64 = 240_000;

    struct Subject {
        interpreter: Interpreter,
        class: Root,
        instance: Root,
    }

    impl Subject {
        /// A `Subject`, every body armed at `budget` and compiled at its
        /// first entry.
        fn new(budget: i64) -> Subject {
            let source = A_LOOP_OVER_AN_INLINED_LOOP;
            let module = ns_syntax::parse(source).expect("parse");
            let origin = SourceOrigin::File("test.ns".into());
            let resolved = crate::resolve(module, source.into(), origin)
                .unwrap_or_else(|_| panic!("the module resolves"));
            let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
            interpreter.set_stress(StressMode::ClearCaches, false);
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_stress(StressMode::StepDebugger, false);
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::CompileEarly, true);
            // The frame a scavenge stops leaves its code for it.
            interpreter.set_every_safepoint_exits(true);
            interpreter.set_optimization_budget(budget);
            let class = interpreter.load_module(&resolved);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            Subject {
                interpreter,
                class,
                instance,
            }
        }

        /// One whose `run:` has its copy, which inlines `inner:then:`, the
        /// budgets armed at the JIT's own since and a scavenge due every
        /// 64 KiB.
        fn warmed() -> Subject {
            let mut subject = Subject::new(5_000);
            for _ in 0..10 {
                subject.run(2_000);
            }
            subject.set("none");
            subject.interpreter.set_optimization_budget(PLAIN_BUDGET);
            subject.interpreter.set_scavenge_threshold(64 * 1024);
            subject
        }

        fn set(&mut self, name: &str) {
            let answer = self
                .interpreter
                .send(&self.instance, Symbol::intern(name), &[]);
            expect_ok(answer, name);
        }

        /// Sends `run:` (`answered`).
        fn run(&mut self, turns: i64) -> (JitStatistics, JitStatistics, usize) {
            self.answered("run:", turns)
        }

        /// Sends `selector`, whose answer is its turns, and answers what the
        /// JIT did before and after, and how many scavenges ran.
        fn answered(
            &mut self,
            selector: &str,
            turns: i64,
        ) -> (JitStatistics, JitStatistics, usize) {
            let scavenges = self.interpreter.collector_statistics().scavenges;
            let before = self.interpreter.jit_statistics();
            let argument = self.interpreter.stash(Value::small_integer(turns));
            let answer =
                self.interpreter
                    .send(&self.instance, Symbol::intern(selector), &[argument]);
            let answer = expect_ok(answer, selector);
            let sum = self
                .interpreter
                .enter(|mutator| mutator.fetch(&answer).as_small_integer());
            assert_eq!(sum, Some(turns));
            let scavenges = self.interpreter.collector_statistics().scavenges - scavenges;
            (before, self.interpreter.jit_statistics(), scavenges)
        }

        fn code(&mut self, selector: &str) -> Rc<crate::bytecode::CompiledCode> {
            let class = self.class.clone();
            self.interpreter.enter(|mutator| {
                crate::interpreter::method_code(
                    mutator,
                    &class,
                    MethodSide::Instance,
                    Symbol::intern(selector),
                )
                .expect("the method")
            })
        }

        /// Whether the row of `selector`'s body is armed for no switch and
        /// holds a wait.
        fn waits(&mut self, selector: &str) -> bool {
            let code = self.code(selector);
            self.interpreter.enter(|mutator| {
                !code.jit.budget.is_armed_for_a_switch()
                    && mutator
                        .heap
                        .armed_optimization_budget(&code)
                        .is_some_and(|held| held > 0)
            })
        }
    }

    /// A collection below the inner loop leaves `run:`'s frame in its copy,
    /// while the frame that asked for it leaves its own and switches back each
    /// time: a trap then leaves `run:`'s frame waiting its budget in baseline
    /// code, and nothing sends it straight back to the site it trapped at.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trap_after_a_collection_leaves_the_copy() {
        let mut subject = Subject::warmed();
        subject.set("collectingWithin");
        subject.set("changing");
        let (before, after, scavenges) = subject.run(60);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(scavenges >= 1, "{scavenges} scavenges");
        assert_eq!(after.traps - before.traps, 1);
        assert_eq!(after.made_not_entrant - before.made_not_entrant, 0);
        assert_eq!(
            after.optimized_switches - before.optimized_switches,
            after.safepoint_exits - before.safepoint_exits,
            "each a frame of `allocate:`"
        );
        assert_eq!(
            after.optimized_switches_folding, before.optimized_switches_folding,
            "neither loop of the copy switched back"
        );
        assert!(subject.waits("run:"));
    }

    /// The arming of a body the copy inlined that no frame the trap threw out
    /// runs stands past the trap of `ask:`, and a later activation of
    /// `inner:then:` takes it once without its held caller going back.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn an_inlined_body_s_arming_takes_no_trapped_caller_back() {
        let mut subject = Subject::warmed();
        let inner = subject.code("inner:then:");
        subject
            .interpreter
            .enter(|mutator| assert!(budgets::arm_again(mutator, &inner)));
        // Up to the turn before the trap's: the arming is left over.
        let (before, after, _) = subject.run(30);
        let left_over = !subject.waits("inner:then:");
        subject.set("changing");
        let (_, trapped, _) = subject.run(60);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(after.optimized_switches, before.optimized_switches);
        assert!(left_over, "the inner loop's body is armed still");
        assert_eq!(trapped.traps - after.traps, 1);
        assert_eq!(trapped.made_not_entrant, before.made_not_entrant);
        assert_eq!(trapped.optimized_switches, after.optimized_switches);
        assert!(trapped.budget_exits - after.budget_exits <= 1);
        assert!(subject.waits("inner:then:"));
        assert!(subject.waits("run:"));
    }

    /// An install's arming is left over where the frame enters the copy by
    /// the interpreter's own backward jump, and ends at the trap.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trap_ends_what_is_left_of_an_install_s_arming() {
        let mut subject = Subject::new(20_000);
        // `ask:` sent both ways before the copy is made.
        subject.run(40);
        subject.set("none");
        subject.set("late");
        subject.set("changing");
        let (before, after, _) = subject.run(3_050);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(after.optimized_bodies > before.optimized_bodies);
        assert_eq!(after.made_not_entrant - before.made_not_entrant, 0);
        assert_eq!(after.optimized_switches - before.optimized_switches, 1);
        assert_eq!(after.traps - before.traps, 1);
        assert!(subject.waits("run:"));
    }

    /// `calling:` with its copy, its row armed as the copy's install leaves
    /// it, `allocate:` compiled without one, and the budgets otherwise armed
    /// at the JIT's own.
    fn installed_calling() -> Subject {
        let mut subject = Subject::new(5_000);
        subject.set("burning");
        subject.answered("calling:", 40);
        subject.set("quiet");
        let [calling, allocate] = ["calling:", "allocate:"].map(|name| subject.code(name));
        subject.interpreter.enter(|mutator| {
            budgets::arm_wait(mutator, &allocate, PLAIN_BUDGET, PLAIN_BUDGET);
        });
        for _ in 0..12 {
            subject.answered("calling:", 100);
        }
        subject.interpreter.set_optimization_budget(PLAIN_BUDGET);
        let copies = |code: &Rc<crate::bytecode::CompiledCode>| {
            let copies = code.jit.copies.borrow();
            copies.iter().filter(|copy| copy.body != NO_BODY).count()
        };
        if !a_stress_mode_is_on() {
            assert_eq!([copies(&calling), copies(&allocate)], [1, 0]);
        }
        subject
            .interpreter
            .enter(|mutator| budgets::arm_for_install(mutator, &calling));
        subject
    }

    /// The budget exit of a callee leaves its caller standing in the copy just
    /// installed, so that the caller goes on there at the callee's return and
    /// takes no switch of its own.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_callee_s_budget_exit_leaves_its_caller_in_the_new_copy() {
        let mut subject = installed_calling();
        let allocate = subject.code("allocate:");
        subject
            .interpreter
            .enter(|mutator| budgets::spend_down_to(mutator, &allocate, 3_000));
        let (before, after, _) = subject.answered("calling:", 60);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(after.traps, before.traps);
        assert_eq!(after.optimized_bodies - before.optimized_bodies, 1);
        // The callee's run-out and its switch into the copy that asked for.
        assert_eq!(after.budget_exits - before.budget_exits, 1);
        assert_eq!(after.optimized_switches - before.optimized_switches, 1);
        assert!(after.returns_into_standing > before.returns_into_standing);
    }

    /// Below the copy a send exits at every turn from the 20th on: what is left
    /// of an arming sends the caller back once and no more.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_callee_that_exits_at_every_turn_has_an_arming_taken_once() {
        let mut subject = installed_calling();
        subject.set("poking");
        let (before, after, _) = subject.answered("calling:", 60);
        if a_stress_mode_is_on() {
            return;
        }
        // The 40 turns' own, and the one that switches the caller back.
        assert_eq!(after.exits - before.exits, 41);
        assert_eq!(after.budget_exits - before.budget_exits, 1);
        assert_eq!(after.optimized_switches - before.optimized_switches, 1);
        assert!(subject.waits("calling:"));
    }

    /// The same below a frame that trapped: what is left of its body's
    /// arming ended with the trap, and is not taken and kept for another by
    /// turns, an exit each time, while the frame may not switch.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trapped_frame_has_nothing_left_of_its_arming() {
        let mut subject = installed_calling();
        subject.set("pokingLate");
        subject.set("changing");
        let (before, after, _) = subject.answered("calling:", 60);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(after.traps - before.traps, 1);
        // The trap and the last 20 turns' own.
        assert_eq!(after.exits - before.exits, 21);
        assert_eq!(after.budget_exits, before.budget_exits);
        assert_eq!(after.optimized_switches, before.optimized_switches);
        assert!(subject.waits("calling:"));
    }

    /// A trap leaves the callers that ran another copy standing in it, whose
    /// speculation did not fail: `allocate:`, compiled for integers, is
    /// handed a `Float` and traps below `run:`'s copy, which goes on there.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_callee_s_trap_leaves_its_caller_in_its_copy() {
        let mut subject = Subject::warmed();
        subject.set("fractional");
        let run = subject.code("run:");
        subject
            .interpreter
            .enter(|mutator| assert!(budgets::arm_again(mutator, &run)));
        let (before, after, _) = subject.run(60);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(after.traps > before.traps);
        assert_eq!(
            after.scopes_left_interpreted,
            before.scopes_left_interpreted
        );
        assert_eq!(after.budget_exits, before.budget_exits);
        assert_eq!(after.optimized_switches, before.optimized_switches);
        assert!(after.returns_into_standing > before.returns_into_standing);
    }

    /// A trap counts against the copy though a collection is due: the tuple
    /// `making:` makes requests a scavenge, without an exit, and the trap
    /// follows in the same turn, before any poll. The loop of `Other`'s
    /// `weight` then takes the safepoint, so that `making:`'s frame, which
    /// would leave for it at its own poll, goes on in baseline code.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trap_with_a_safepoint_requested_leaves_no_scope_for_a_switch() {
        let mut subject = Subject::new(5_000);
        for _ in 0..10 {
            subject.answered("making:", 2_000);
        }
        subject.interpreter.set_optimization_budget(PLAIN_BUDGET);
        subject.interpreter.set_scavenge_threshold(8);
        subject.set("changing");
        let (before, after, scavenges) = subject.answered("making:", 35);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(scavenges, 1);
        assert_eq!(after.made_not_entrant - before.made_not_entrant, 0);
        assert_eq!(after.traps - before.traps, 1);
        assert_eq!(
            after.scopes_left_interpreted,
            before.scopes_left_interpreted
        );
        assert!(subject.waits("making:"));
    }

    /// A full collection carries a pending switch back to the row of the
    /// id the body has after it: the row still runs out at once, and the
    /// wait it replaced is kept.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.budget-words-name-own-row
    #[test]
    fn a_full_collection_carries_a_pending_switch_back() {
        let mut subject = Subject::warmed();
        let code = subject.code("run:");
        subject.interpreter.enter(|mutator| {
            budgets::arm_wait(mutator, &code, 7_000, PLAIN_BUDGET);
            assert!(budgets::arm_again(mutator, &code));
        });
        subject.interpreter.collect_now();
        subject.interpreter.enter(|mutator| {
            assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(0));
            assert_eq!(code.jit.budget.replaced_wait(), Some(7_000));
        });
    }

    /// A body's own copy freed leaves a switch back pending where another
    /// body's copy inlined it, into which a frame of the body can still
    /// go, and ends it where none did.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_freed_copy_keeps_the_switch_back_into_a_caller_s() {
        let mut subject = Subject::warmed();
        // Its own copy, beside `run:`'s, from sends of the host's.
        subject.interpreter.set_optimization_budget(5_000);
        for _ in 0..2_000 {
            let nothing = subject.interpreter.stash(Value::small_integer(0));
            let answer = subject.interpreter.send(
                &subject.instance,
                Symbol::intern("inner:then:"),
                &[nothing.clone(), nothing],
            );
            expect_ok(answer, "inner:then:");
        }
        let inner = subject.code("inner:then:");
        let run = subject.code("run:");
        if a_stress_mode_is_on() {
            return;
        }
        subject.interpreter.set_optimization_budget(PLAIN_BUDGET);
        subject.interpreter.enter(|mutator| {
            let retire = |mutator: &mut Mutator<'_>, code: &Rc<crate::bytecode::CompiledCode>| {
                let keys: Vec<_> = code
                    .jit
                    .copies
                    .borrow()
                    .iter()
                    .filter(|copy: &&CustomizedCopy| copy.body != NO_BODY)
                    .map(|copy| copy.key)
                    .collect();
                assert_eq!(keys.len(), 1, "one copy");
                let reason = crate::trace_events::RetireReason::Traps;
                assert!(crate::jit::retire_optimized(
                    mutator,
                    code,
                    Some(keys[0]),
                    reason
                ));
            };
            for code in [&inner, &run] {
                budgets::arm_wait(mutator, code, 7_000, PLAIN_BUDGET);
                assert!(budgets::arm_again(mutator, code));
            }
            retire(mutator, &inner);
            assert_eq!(mutator.heap.armed_optimization_budget(&inner), Some(0));
            assert_eq!(inner.jit.budget.replaced_wait(), Some(4 * PLAIN_BUDGET));
            retire(mutator, &run);
            assert_eq!(run.jit.budget.replaced_wait(), None);
            assert_eq!(
                mutator.heap.armed_optimization_budget(&run),
                Some(4 * PLAIN_BUDGET)
            );
        });
    }
}

/// `run` makes a block every turn, which reifies its frame and which its copy
/// eliminates, through a loop long enough for hundreds of its budgets to run
/// out once its copy is installed.
const A_LOOP_MAKING_A_BLOCK: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 1.
          block
        |
        [index <= 200000] whileTrue: [
          block:: [sum:: sum + index].
          block value.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// A reified frame is sent to the interpreter to switch once, and enters its
/// copy, whose code tests for no frame's object.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_reified_frame_whose_copy_makes_no_block_is_sent_to_it_once() {
    let module = ns_syntax::parse(A_LOOP_MAKING_A_BLOCK).expect("parse");
    let resolved = crate::resolve(
        module,
        A_LOOP_MAKING_A_BLOCK.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::ClearCaches, false);
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
    }
    interpreter.set_jit_enabled(true);
    interpreter.set_optimization_budget(5_000);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let statistics = interpreter.jit_statistics();
    let answer = interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        crate::ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run: expected a small integer"),
    });
    assert_eq!(answer, 200_000 * 200_001 / 2);
    let a_stress_mode_is_on = StressMode::any_is_on_in_environment();
    if a_stress_mode_is_on {
        return;
    }
    let exits = statistics.budget_exits - before.budget_exits;
    assert!(
        statistics.optimized_bodies > before.optimized_bodies,
        "the copy is installed: {statistics:?}"
    );
    assert_eq!(
        statistics.optimized_switches_reified,
        before.optimized_switches_reified + 1
    );
    assert!(exits < 10, "not sent at every run-out: {exits} exits");
}

/// `tagged:` keeps a fallback block that reads and writes its `shared`, made
/// once, before the loop that reads and writes it too and runs the block at
/// each turn; `run` runs the block once more after `tagged:` has returned.
const A_LOOP_THAT_RUNS_A_KEPT_BLOCK: &str = indoc! {"
    class Subject = Object new (
      | keeping = Keeping new. |
    ) (
      class Keeping = Object new (
        | held ::= nil. |
      ) (
        public ifTrue: action = (
          held:: action.
        )
        public value = (
          ^held value
        )
      )
      tagged: limit = (
        |
          shared ::= 0.
          sum ::= 0.
          index ::= 0.
        |
        keeping ifTrue: [
          shared:: shared + 3.
          shared
        ].
        [index < limit] whileTrue: [
          shared:: shared + index.
          keeping value.
          sum:: sum + shared.
          index:: index + 1.
        ].
        ^sum
      )
      public run = (
        ^(self tagged: 20000) + keeping value
      )
    ) : ()
"};

/// A frame that made a block naming its registers before its copy was
/// compiled goes on in the copy from its loop on, marked and with its
/// object as it is, and answers what the interpreter does. The block is
/// made once, before the loop, so that the mark is none the copy set.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_marked_frame_enters_the_copy_at_its_loop() {
    let source = A_LOOP_THAT_RUNS_A_KEPT_BLOCK;
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    for lowering in [Lowering::Optimized, Lowering::Reference] {
        let run = |jit: bool| {
            let mut interpreter = Interpreter::bootstrap_with(lowering);
            #[cfg(debug_assertions)]
            {
                interpreter.set_stress(StressMode::PatchStatements, false);
                interpreter.set_stress(StressMode::StepDebugger, false);
            }
            interpreter.set_jit_enabled(jit);
            interpreter.set_optimization_budget(5_000);
            let class = interpreter.load_module(&resolved);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            interpreter.enter(|mutator| mutator.jit.recorder = Some(Recorder::default()));
            let answer = send_for_integer(&mut interpreter, &instance, "run");
            let reified = interpreter.jit_statistics().optimized_switches_reified;
            let marked = interpreter.enter(|mutator| {
                let recorder = mutator.jit.recorder.as_ref().expect("recording");
                let switches = &recorder.optimized_switches;
                switches.iter().filter(|(.., marked)| *marked).count()
            });
            (answer, reified, marked)
        };
        let (interpreted, ..) = run(false);
        let (answer, reified, marked) = run(true);
        assert_eq!(answer, interpreted, "{lowering:?}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(reified >= 1, "the frame enters with its object");
            assert!(marked >= 1, "the frame enters marked");
        }
    }
}

/// What an optimizing compile's internal failure leaves: the copy refused
/// as any refusal leaves it, the program running on in its baseline code
/// with its answer unchanged, the failure counted and traced as a refusal
/// whose reason is `internal`, naming the check that failed -- here the
/// test's, which fails every compile under the guard a build without
/// debug assertions compiles under.
// spec: vm.machine.internal-failure-refuses
#[test]
fn an_optimizing_compile_s_internal_failure_refuses_the_copy() {
    struct Refusals(std::rc::Rc<std::cell::RefCell<Vec<crate::trace_events::CompileRefusal>>>);
    impl crate::TraceSink for Refusals {
        fn event(&mut self, event: &crate::TraceEvent) {
            if let crate::TraceEventKind::OptimizationRefused { reason, .. } = &event.kind {
                self.0.borrow_mut().push(*reason);
            }
        }
    }
    const SUMMING: &str = indoc! {"
        class Subject = Object new () (
          public run = (
            |
              sum ::= 0.
              index ::= 1.
            |
            [index <= 200000] whileTrue: [
              sum:: sum + index.
              index:: index + 1.
            ].
            ^sum.
          )
        ) : ()
    "};
    use crate::trace_events::{TraceCategories, TraceCategory, TraceFilter, TraceSettings};
    let module = ns_syntax::parse(SUMMING).expect("parse");
    let resolved = crate::resolve(module, SUMMING.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    // Under the stress mode `SUSPEND_FRAMES` the run compiles no body at all,
    // so no optimizing compile could fail; the test is about the refusal.
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
        interpreter.set_stress(StressMode::SuspendFrames, false);
    }
    interpreter.set_jit_enabled(true);
    interpreter.set_optimization_budget(5_000);
    let refusals = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    interpreter.set_trace(
        TraceSettings {
            categories: TraceCategories::default().with(TraceCategory::Optimize),
            filter: TraceFilter::everything(),
            printing: crate::trace_events::Printing::default(),
            print_filter: TraceFilter::everything(),
            describe_bodies: false,
        },
        Box::new(Refusals(std::rc::Rc::clone(&refusals))),
    );
    interpreter.enter(|mutator| mutator.jit.fail_optimizing_compiles = true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let statistics = interpreter.jit_statistics();
    let answer = interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        crate::ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run: expected a small integer"),
    });
    assert_eq!(answer, 200_000 * 200_001 / 2);
    assert_eq!(statistics.optimized_bodies, before.optimized_bodies);
    let counted = statistics.internal_refusals - before.internal_refusals;
    assert!(counted >= 1, "the failure is counted: {statistics:?}");
    let refusals = refusals.borrow();
    assert_eq!(refusals.len() as u64, counted, "each failure is traced");
    for refusal in refusals.iter() {
        assert_eq!(refusal.name(), "internal");
        let check = refusal
            .check()
            .expect("an internal refusal names its check");
        assert!(check.contains("jit/mod.rs:"), "{check}");
    }
}

/// A replacing compile the compiler refuses costs the program nothing but the
/// compile: the copy that refused the frame stays installed, the frame goes on
/// in baseline code with its answer unchanged, and the head asks no more.
// spec: vm.machine.refusal-is-feedback
#[test]
fn a_replacing_compile_that_is_refused_leaves_the_copy_where_it_is() {
    const TURNING: &str = indoc! {"
        class Subject = Object new () (
          make: index = (
            ^index printString
          )
          turningAt: turn = (
            |
              sum ::= 0.
              found ::= nil.
              index ::= 1.
            |
            [index <= 200000] whileTrue: [
              index = turn ifTrue: [found:: self make: index].
              sum:: sum + index.
              index:: index + 1.
            ].
            ^{found. sum}
          )
          public run = (
            ^(self turningAt: 0) at: 2
          )
          public turned = (
            | answered = self turningAt: 5000. |
            ^(answered at: 1) isNil ifTrue: [answered at: 2] ifFalse: [0 - (answered at: 2)]
          )
        ) : ()
    "};
    let module = ns_syntax::parse(TURNING).expect("parse");
    let resolved = crate::resolve(module, TURNING.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    interpreter.set_jit_enabled(true);
    interpreter.set_optimization_budget(5_000);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let sum = 200_000 * 200_001 / 2;
    assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), sum);
    let before = interpreter.jit_statistics();
    interpreter.enter(|mutator| mutator.jit.fail_optimizing_compiles = true);
    assert_eq!(
        send_for_integer(&mut interpreter, &instance, "turned"),
        -sum
    );
    let failed = interpreter.jit_statistics();
    assert_eq!(failed.replaced_copies, before.replaced_copies);
    assert_eq!(failed.optimized_bodies, before.optimized_bodies);
    if a_stress_mode_is_on() {
        return;
    }
    assert_eq!(
        failed.internal_refusals - before.internal_refusals,
        1,
        "{failed:?}"
    );
    assert_eq!(failed.invalidated_copies, before.invalidated_copies);
    interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            crate::interpreter::inline_cache::MethodSide::Instance,
            Symbol::intern("turningAt:"),
        )
        .expect("the method");
        assert_eq!(code.jit.copies.borrow().len(), 1, "one key");
        let key = code.jit.copies.borrow()[0].key;
        assert!(mutator.jit.copy_of(&code, key).is_some(), "the copy stands");
    });
}

/// `run` keeps a block that names `count`, made for a `keeper` that is no
/// Boolean, so that the block reads and writes it by reference, and then
/// loops.
#[cfg(debug_assertions)]
const A_LOOP_PAST_A_KEPT_BLOCK: &str = indoc! {"
    class Subject = Object new (
      | keeper = Keeper new. |
    ) (
      class Keeper = Object new (
        | kept ::= nil. |
      ) (
        public ifTrue: block = (
          kept:: block.
          ^nil
        )
      )
      public run = (
        |
          count ::= 1.
          index ::= 0.
        |
        keeper ifTrue: [count:: count + 1].
        [index < 100000] whileTrue: [index:: index + 1].
        ^index
      )
    ) : ()
"};

/// Whether a reified frame's copy can ever take it, which decides whether
/// its run-out is sent to the interpreter to switch, is what the switch
/// itself asks of the copy: that its code tests for a frame's object, that it
/// shares the registers with a marked frame's block, and that a poll of its
/// own scope takes frames.
#[cfg(debug_assertions)]
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_reified_frame_waits_where_its_copy_takes_none() {
    use crate::jit::{InstalledBody, JitState};

    let module = ns_syntax::parse(A_LOOP_PAST_A_KEPT_BLOCK).expect("parse");
    let resolved = crate::resolve(
        module,
        A_LOOP_PAST_A_KEPT_BLOCK.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    interpreter.set_stress(StressMode::ClearCaches, false);
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_stress(StressMode::StepDebugger, false);
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_optimization_budget(5_000);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let a_stress_mode_is_on = StressMode::any_is_on_in_environment();
    if a_stress_mode_is_on {
        return;
    }
    interpreter.enter(|mutator| {
        let run = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern("run"),
        )
        .expect("the method");
        let rows: Vec<u32> = run.jit.copies.borrow().iter().map(|row| row.body).collect();
        let copy = rows
            .into_iter()
            .find(|copy| mutator.jit.entrant_body(*copy).is_some())
            .expect("a copy");
        let takes = |body: &InstalledBody| {
            [false, true].map(|marked| JitState::takes_reified_frames(body, marked))
        };
        let copy = &mut mutator.jit.bodies[copy as usize];
        assert_eq!(takes(copy), [true, true]);
        copy.takes_kept_blocks = false;
        assert_eq!(takes(copy), [true, false], "a marked frame's block");
        copy.takes_kept_blocks = true;
        copy.reifies = false;
        assert_eq!(takes(copy), [true, false], "no test for an object");
        copy.reifies = true;
        for poll in &mut copy.polls {
            let mut facts = (*poll.facts).clone();
            facts.refused = true;
            poll.facts = std::rc::Rc::new(facts);
        }
        assert_eq!(takes(copy), [false, false], "no poll takes a frame");
    });
}

/// A frame a trap threw out of an optimized copy stays out of that copy
/// until its body's budget has run out of its own wait, by whichever way
/// it would go back in (`jit::held_out_of`).
#[cfg(debug_assertions)]
mod trapped_frames {
    use super::*;
    use crate::StressMode;
    use crate::interpreter::{Arguments, inline_cache::FeedbackBase};
    use crate::{JitStatistics, Value};

    /// Loops that hand `weight`'s send `odd` from their 31st turn on --
    /// `own:odd:` to `until`, `blocks:odd:`, whose copy makes the block it
    /// keeps, late, `scoped:odd:` in the loop of a body its copy inlines, of
    /// `long` turns once -- and `usual` before, each compiled for `usual`
    /// alone, so that the first `odd` traps and a second pass over the site in
    /// the same copy retires it. `late:odd:` makes a block at the turn
    /// `reifiedAt`. `loop:with:…` runs `call` at its 41st turn and allocates
    /// past its loop, where a collection throws its frame out with nothing of
    /// the loop left; `Second`'s `allocate:` is a loop small enough to be
    /// inlined, which runs its own budget out there. The `weight` of `exiting`
    /// sends what the setter of a slot `doesNotUnderstand` answers, an exit
    /// each time, and a `Leaving`'s last leaves the loop by a non-local return
    /// from the frame that called it. `driving:`'s copy inlines `held:with:`,
    /// which has one of its own too, and both inline `spin:at:`. `drivingHeld:`
    /// has a collection throw the driving frame out and then calls
    /// `held:with:`, which traps on `ArmingSteps`, has an activation of its own
    /// body arm its row at turn 5, and spins the budget of `spin:at:` out at
    /// turn 7.
    const LOOPS: &str = indoc! {"
        class Subject = Object new (
          |
            usual = Usual new.
            other = Other new.
            exiting = Exiting on: Ghost new.
            until ::= 1000.
            long ::= 3.
            reifiedAt ::= -1.
            first = First new.
            second = Second new.
            kept
          |
        ) (
          class Usual = Object new () (
            public weight = (
              ^1
            )
          )
          class Other = Object new () (
            public weight = (
              ^2 - 1
            )
          )
          class Ghost = Object new (
            | public doesNotUnderstand ::= nil. |
          ) (
          )
          class Exiting on: ghost = Object new (
            |
              ghost = ghost.
            |
          ) (
            public weight = (
              ghost missing.
              ^1
            )
          )
          class Leaving after: visits with: leave = Object new (
            |
              visits ::= visits.
              leave = leave.
            |
          ) (
            public weight = (
              visits:: visits - 1.
              visits = 0 ifTrue: [leave value].
              ^1
            )
          )
          class NoCall = Object new () (
            public go = (
              ^0
            )
          )
          class Call on: runner turns: turns with: call odd: odd then: count = Object new (
            |
              runner = runner.
              turns = turns.
              call = call.
              odd = odd.
              count = count.
            |
          ) (
            public go = (
              runner loop: turns with: call odd: odd then: count.
              ^0
            )
          )
          class Steps of: length then: count = Object new (
            |
              length = length.
              count = count.
            |
          ) (
            public at: turn = (
              ^length
            )
            public end = (
              ^first allocate: count
            )
          )
          class ArmingSteps on: runner of: length = Object new (
            |
              runner = runner.
              length = length.
              collecting = Steps of: 3 then: 2000.
            |
          ) (
            public at: turn = (
              turn = 5 ifTrue: [runner held: 5 with: collecting].
              ^turn = 7 ifTrue: [length] ifFalse: [3]
            )
            public end = (
              ^0
            )
          )
          class First = Object new () (
            public allocate: count = (
              |
                index ::= 0.
                sum ::= 0.
                last
              |
              [index < count] whileTrue: [
                last:: {index. index. index. index. index. index. index. index}.
                sum:: sum + (last at: 1) + (last at: 2) - (last at: 3).
                sum:: sum + (last at: 4) + (last at: 5) - (last at: 6).
                sum:: sum - (last at: 7) - (last at: 8).
                index:: index + 1.
              ].
              ^sum
            )
            public loop: turns with: call odd: odd then: count = (
              |
                total ::= 0.
                turn ::= 0.
              |
              [turn < turns] whileTrue: [
                total:: total + (self ask: (turn < 30 ifTrue: [usual] ifFalse: [odd])).
                turn = 40 ifTrue: [total:: total + call go].
                turn:: turn + 1.
              ].
              ^total + (self allocate: count)
            )
            ask: value = (
              ^value weight
            )
          )
          class Second = First new () (
            allocate: count = (
              |
                index ::= 0.
              |
              [index < count] whileTrue: [index:: index + 1].
              ^0
            )
          )
          ask: value = (
            ^value weight
          )
          own: turns odd: odd = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              total:: total + (turn < 30 ifTrue: [usual] ifFalse: [
                turn < until ifTrue: [odd] ifFalse: [usual]]) weight.
              turn:: turn + 1.
            ].
            ^total
          )
          polling: turns odd: odd = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              total:: total + (Array new: 200) size - 200.
              total:: total + (self ask: (turn < 30 ifTrue: [usual] ifFalse: [odd])).
              turn:: turn + 1.
            ].
            ^total
          )
          inner: turns odd: odd = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              total:: total + odd weight.
              turn:: turn + 1.
            ].
            ^total - turns
          )
          scoped: turns odd: odd = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              total:: total + (self
                inner: (turn = 30 ifTrue: [long] ifFalse: [3])
                odd: (turn < 30 ifTrue: [usual] ifFalse: [odd])).
              turn:: turn + 1.
            ].
            ^total + turn
          )
          blocks: turns odd: odd = (
            |
              total ::= 0.
              turn ::= 0.
            |
            kept:: [turn].
            [turn < turns] whileTrue: [
              total:: total + (turn < 20000 ifTrue: [usual] ifFalse: [odd]) weight.
              turn:: turn + 1.
            ].
            ^total
          )
          late: turns odd: odd = (
            |
              total ::= 0.
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              total:: total + (turn < 30 ifTrue: [usual] ifFalse: [odd]) weight.
              turn = reifiedAt ifTrue: [kept:: [turn]].
              turn:: turn + 1.
            ].
            ^total
          )
          public late: turns = (
            ^self late: turns odd: usual
          )
          public lateOdd: turns = (
            ^self late: turns odd: other
          )
          public longer = (
            long:: 40000.
          )
          public reifying = (
            reifiedAt:: 30.
          )
          public once = (
            until:: 31.
          )
          public own: turns = (
            ^self own: turns odd: usual
          )
          public ownOdd: turns = (
            ^self own: turns odd: other
          )
          public polling: turns = (
            ^self polling: turns odd: usual
          )
          public pollingOdd: turns = (
            ^self polling: turns odd: other
          )
          public scoped: turns = (
            ^self scoped: turns odd: usual
          )
          public scopedOdd: turns = (
            ^self scoped: turns odd: other
          )
          public blocks: turns = (
            ^self blocks: turns odd: usual
          )
          public blocksOdd: turns = (
            ^self blocks: turns odd: other
          )
          nested: runner odd: odd then: count = (
            |
              innermost = Call on: first turns: 5 with: NoCall new odd: usual then: count.
              middle = Call on: first turns: 60 with: innermost odd: odd then: 0.
            |
            ^runner loop: 60 with: middle odd: usual then: 0
          )
          public loops: turns = (
            first loop: turns with: (Call on: second turns: 5 with: NoCall new odd: usual then: 0)
              odd: usual then: 0.
            ^second loop: turns with: (Call on: first turns: 5 with: NoCall new odd: usual then: 0)
              odd: usual then: 0
          )
          public onlyFirst: turns = (
            ^first loop: turns with: (Call on: second turns: 5 with: NoCall new odd: usual then: 0)
              odd: usual then: 0
          )
          public installed: turns = (
            |
              innermost = Call on: second turns: 20 with: NoCall new odd: usual then: 100000.
              middle = Call on: first turns: 60 with: innermost odd: other then: 0.
            |
            ^second loop: turns with: middle odd: usual then: 0
          )
          public loopOdd: turns = (
            ^first
              loop: turns
              with: (Call on: first turns: 5 with: NoCall new odd: usual then: 2000)
              odd: other
              then: 0
          )
          public nestedSame: turns = (
            ^self nested: first odd: other then: 2000
          )
          public nestedOther: turns = (
            ^self nested: second odd: other then: 2000
          )
          public theFirst = (
            ^first
          )
          lengthOf: steps at: turn = (
            ^steps at: turn
          )
          spin: steps at: turn = (
            |
              index ::= 0.
              length = self lengthOf: steps at: turn.
            |
            [index < length] whileTrue: [index:: index + 1].
          )
          public held: turns with: steps = (
            |
              turn ::= 0.
            |
            [turn < turns] whileTrue: [
              self spin: steps at: turn.
              turn:: turn + 1.
            ].
            ^steps end
          )
          driving: turns with: steps then: count = (
            |
              total ::= 0.
              turn ::= 0.
              usualSteps = Steps of: 3 then: 1.
            |
            [turn < turns] whileTrue: [
              total:: total + (first allocate: (turn = 20 ifTrue: [count] ifFalse: [1])).
              total:: total + (self
                held: (turn = 20 ifTrue: [8] ifFalse: [3])
                with: (turn = 20 ifTrue: [steps] ifFalse: [usualSteps])).
              turn:: turn + 1.
            ].
            ^total + turn
          )
          public driving: turns = (
            self held: 1 with: (Steps of: 3 then: 1).
            self held: turns with: (Steps of: 3 then: 1).
            ^self driving: turns with: (Steps of: 3 then: 1) then: 1
          )
          public drivingHeld: turns = (
            ^self driving: turns with: (ArmingSteps on: self of: 100000) then: 2000
          )
          class LeavingCall on: runner turns: turns with: call = Object new (
            |
              runner = runner.
              turns = turns.
              call = call.
            |
          ) (
            public go = (
              runner loop: turns with: call odd: (Leaving after: 21 with: [^0]) then: 0.
              ^0
            )
          )
          public loopsLeaving: turns = (
            first loop: turns with: (Call on: second turns: 5 with: NoCall new odd: usual then: 0)
              odd: usual then: 0.
            ^second loop: turns with: (LeavingCall on: first turns: 5 with: NoCall new)
              odd: usual then: 0
          )
          public nestedLeaving: turns = (
            |
              innermost = Call on: first turns: 5 with: NoCall new odd: usual then: 2000.
              middle = LeavingCall on: first turns: turns with: innermost.
            |
            ^(second loop: 60 with: middle odd: usual then: 0) - 60 + turns
          )
          public nestedExiting: turns = (
            |
              innermost = Call on: first turns: 5 with: NoCall new odd: usual then: 2000.
              middle = Call on: first turns: turns with: innermost odd: exiting then: 0.
            |
            ^(second loop: 60 with: middle odd: usual then: 0) - 60 + turns
          )
        ) : ()
    "};

    /// The JIT's own budget, which no loop below spends in its measured run.
    const PLAIN_BUDGET: i64 = 240_000;

    struct Subject {
        interpreter: Interpreter,
        instance: Root,
    }

    impl Subject {
        /// One whose `selector` ran until its loop had its copy, compiled
        /// for `usual` alone, the budgets armed at `budget` since and a
        /// scavenge due every 64 KiB.
        fn warmed(selector: &str, budget: i64) -> Subject {
            let module = ns_syntax::parse(LOOPS).expect("parse");
            let origin = SourceOrigin::File("test.ns".into());
            let resolved = crate::resolve(module, LOOPS.into(), origin)
                .unwrap_or_else(|_| panic!("the module resolves"));
            let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
            interpreter.set_stress(StressMode::ClearCaches, false);
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_stress(StressMode::StepDebugger, false);
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::CompileEarly, true);
            // The frame a scavenge stops leaves its code for it.
            interpreter.set_every_safepoint_exits(true);
            interpreter.set_optimization_budget(5_000);
            let class = interpreter.load_module(&resolved);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut subject = Subject {
                interpreter,
                instance,
            };
            for _ in 0..10 {
                subject.run(selector, 2_000);
            }
            subject.interpreter.set_optimization_budget(budget);
            subject.interpreter.set_scavenge_threshold(64 * 1024);
            subject
        }

        fn set(&mut self, name: &str) {
            let answer = self
                .interpreter
                .send(&self.instance, Symbol::intern(name), &[]);
            expect_ok(answer, name);
        }

        /// Sends `selector`, whose answer is its turns, and answers what
        /// the JIT did meanwhile and how many scavenges ran.
        fn run(&mut self, selector: &str, turns: i64) -> Done {
            let scavenges = self.interpreter.collector_statistics().scavenges;
            let before = self.interpreter.jit_statistics();
            let argument = self.interpreter.stash(Value::small_integer(turns));
            let answer =
                self.interpreter
                    .send(&self.instance, Symbol::intern(selector), &[argument]);
            let answer = expect_ok(answer, selector);
            let sum = self
                .interpreter
                .enter(|mutator| mutator.fetch(&answer).as_small_integer());
            assert_eq!(sum, Some(turns), "{selector}");
            Done {
                before,
                after: self.interpreter.jit_statistics(),
                scavenges: self.interpreter.collector_statistics().scavenges - scavenges,
            }
        }

        /// Has the next frame that goes on past its callee's return arm its
        /// body's row (`arm_the_body_returned_to`).
        fn arm_at_the_next_return(&mut self) {
            self.interpreter.enter(|mutator| {
                mutator.jit.before_resumption = Some(arm_the_body_returned_to);
            });
        }

        /// Whether one has.
        fn armed(&mut self) -> bool {
            self.interpreter
                .enter(|mutator| mutator.jit.before_resumption.is_none())
        }

        /// The wait kept beside the arming the row of `loop:with:odd:then:`
        /// stands at, `None` where it is armed for no switch back.
        fn wait_beside_the_first_s_arming(&mut self) -> Option<i64> {
            let first = self
                .interpreter
                .send(&self.instance, Symbol::intern("theFirst"), &[]);
            let first = expect_ok(first, "theFirst");
            self.interpreter.enter(|mutator| {
                let class = mutator.class_of(mutator.fetch(&first));
                let selector = Symbol::intern("loop:with:odd:then:");
                mutator
                    .heap
                    .class_application(class)
                    .and_then(|application| application.mixin.compiled_method(selector).cloned())
                    .expect("the method")
                    .code
                    .jit
                    .budget
                    .replaced_wait()
            })
        }
    }

    struct Done {
        before: JitStatistics,
        after: JitStatistics,
        scavenges: usize,
    }

    impl Done {
        /// The traps, the copies retired and the switches into one.
        fn counts(&self) -> [u64; 3] {
            [
                self.after.traps - self.before.traps,
                self.after.made_not_entrant - self.before.made_not_entrant,
                self.after.optimized_switches - self.before.optimized_switches,
            ]
        }
    }

    /// A trap in the looping frame's own scope leaves it interpreted, whose
    /// next backward jump would switch it without a budget.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trap_in_the_frame_s_own_scope_keeps_it_out() {
        let mut subject = Subject::warmed("own:", PLAIN_BUDGET);
        let done = subject.run("ownOdd:", 200);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(done.counts(), [1, 0, 0]);
    }

    /// A trap in an inlined callee leaves the frame in baseline code, whose
    /// own poll with a scavenge due would switch it once that is served.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_safepoint_at_its_own_poll_keeps_a_trapped_frame_out() {
        let mut subject = Subject::warmed("polling:", PLAIN_BUDGET);
        let before_the_trap = subject.run("polling:", 30);
        let done = subject.run("pollingOdd:", 300);
        if a_stress_mode_is_on() {
            return;
        }
        assert!(done.scavenges >= before_the_trap.scavenges + 2);
        assert_eq!(done.counts()[..2], [1, 0]);
    }

    /// Arms the row of the body of the frame about to go on past its callee's
    /// return, as another frame of that body held out of its copy leaves it
    /// once that frame is gone (`budgets::end_withholding`), and does it once.
    fn arm_the_body_returned_to(mutator: &mut Mutator<'_>) {
        mutator.jit.before_resumption = None;
        let innermost = mutator.heap.top_activation().expect("a frame goes on");
        let code = mutator.heap.activation_code(innermost);
        assert!(crate::jit::budgets::arm_again(mutator, &code));
    }

    /// An arming made for another activation of the body, which takes it at no
    /// jump of its own, sends no trapped frame back.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn another_activation_s_arming_keeps_a_trapped_frame_out() {
        let runs = [60, 100].map(|turns| {
            let mut subject = Subject::warmed("loops:", PLAIN_BUDGET);
            subject.arm_at_the_next_return();
            let done = subject.run("loopOdd:", turns);
            let budget_exits = done.after.budget_exits - done.before.budget_exits;
            let counts = (done.counts(), budget_exits);
            (
                counts,
                subject.armed(),
                subject.wait_beside_the_first_s_arming(),
            )
        });
        if a_stress_mode_is_on() {
            return;
        }
        let [
            (short, short_armed, short_wait),
            (long, long_armed, long_wait),
        ] = runs;
        assert!(short_armed && long_armed);
        assert_eq!([short, long], [([1, 0, 0], 0); 2]);
        // The arming stands behind the frame, which took it: its turns are
        // spent from the wait beside it.
        assert!(
            long_wait.expect("armed") < short_wait.expect("armed"),
            "{long_wait:?}, {short_wait:?}"
        );
    }

    /// The mark lasts until the body's own wait has run out: the frame then
    /// switches into the copy it trapped in, whose site is handed `usual`
    /// again.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trapped_frame_switches_once_its_budget_ran_out() {
        let runs = [200, 40_000].map(|turns| {
            let mut subject = Subject::warmed("own:", 100_000);
            subject.set("once");
            let done = subject.run("ownOdd:", turns);
            let budget_exits = done.after.budget_exits - done.before.budget_exits;
            (done.counts(), budget_exits)
        });
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(runs, [([1, 0, 0], 0), ([1, 0, 1], 1)]);
    }

    /// The loop of a scope the copy had inlined takes its caller's frame
    /// no more back into the copy that trapped than the caller's own does.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn an_inlined_scope_s_loop_keeps_its_trapped_caller_out() {
        let mut subject = Subject::warmed("scoped:", PLAIN_BUDGET);
        let done = subject.run("scopedOdd:", 60);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(done.counts(), [1, 0, 0]);
    }

    /// While its caller is held out, the loop of a body the copy inlined is
    /// no candidate for that copy: its run-out asks for a copy of its own.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_loop_below_a_trapped_caller_gets_a_copy_of_its_own() {
        let mut subject = Subject::warmed("scoped:", 20_000);
        subject.set("longer");
        let done = subject.run("scopedOdd:", 32);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(done.counts(), [1, 0, 1]);
        assert_eq!(
            done.after.optimized_switches_folding, done.before.optimized_switches_folding,
            "it switched into its own copy"
        );
        assert_eq!(
            done.after.optimized_bodies,
            done.before.optimized_bodies + 1
        );
    }

    /// A frame reified in the turn it trapped in, on its way to its
    /// backward jump, is held out of its copy as it was.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trapped_frame_reified_since_stays_out() {
        let mut subject = Subject::warmed("late:", PLAIN_BUDGET);
        subject.set("reifying");
        let done = subject.run("lateOdd:", 200);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(done.counts(), [1, 0, 0]);
        assert_eq!(
            done.after.optimized_switches,
            done.before.optimized_switches
        );
    }

    /// A frame reified in its copy, by the block the copy makes, and trapped
    /// there is held out of it as any other is.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trap_keeps_a_reified_frame_out() {
        let mut subject = Subject::warmed("blocks:", 20_000);
        subject.run("blocks:", 20_200);
        let done = subject.run("blocksOdd:", 20_200);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(done.counts(), [1, 0, 0]);
    }

    /// A trap throws out the frame that trapped alone: its caller stands in
    /// its copy and goes on there, whether it ran the same one or another of
    /// the same body, for a receiver of another class.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.standing-frames
    #[test]
    fn a_trap_leaves_the_callers_that_ran_the_same_copy_standing() {
        let runs = ["nestedSame:", "nestedOther:"].map(|selector| {
            let mut subject = Subject::warmed("loops:", PLAIN_BUDGET);
            let done = subject.run(selector, 60);
            let budget_exits = done.after.budget_exits - done.before.budget_exits;
            (done.counts(), budget_exits)
        });
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(runs, [([1, 0, 0], 0); 2]);
    }

    /// A held frame's withheld arming hides from no one that it delivers to
    /// its caller's send: a loop it calls runs its own budget out meanwhile,
    /// and switches into the copy of the held frame's caller, which inlines
    /// them both, rather than have a copy of its own compiled.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_loop_below_a_withheld_arming_takes_its_caller_s_caller_s_copy() {
        let mut subject = Subject::warmed("driving:", PLAIN_BUDGET);
        subject.arm_at_the_next_return();
        let done = subject.run("drivingHeld:", 21);
        let armed = subject.armed();
        if a_stress_mode_is_on() {
            return;
        }
        assert!(armed);
        let left = done.after.safepoint_exits - done.before.safepoint_exits;
        let bodies = done.after.optimized_bodies - done.before.optimized_bodies;
        let exits = done.after.budget_exits - done.before.budget_exits;
        let folding =
            done.after.optimized_switches_folding - done.before.optimized_switches_folding;
        // A frame each scavenge stopped went back into its copy. The second
        // trap is the copy's, which expects other steps at `held:with:`'s end.
        assert_eq!(
            (done.counts(), exits, folding, bodies),
            ([2, 0, 1 + left], 1, 1, 0)
        );
    }

    /// An unwind past a frame held out of its copy lands in a caller that
    /// stands, which goes on in its own copy without a switch.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn an_unwind_past_a_held_frame_leaves_its_caller_in_its_copy() {
        let mut subject = Subject::warmed("loopsLeaving:", PLAIN_BUDGET);
        // Leaves at its 51st turn.
        let done = subject.run("nestedLeaving:", 1_000);
        if a_stress_mode_is_on() {
            return;
        }
        let budget_exits = done.after.budget_exits - done.before.budget_exits;
        assert_eq!((done.counts(), budget_exits), ([1, 0, 0], 0));
    }

    /// A held frame whose callee exits at every turn is entered at a return
    /// each time, where nothing asks whether it is held. An arming made for
    /// another activation meanwhile takes it out of its machine code at no
    /// turn, however many follow, and its caller, which stands, needs none.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn another_s_arming_costs_a_held_frame_no_exit_at_any_turn() {
        let runs = [60, 1_000].map(|turns| {
            let mut subject = Subject::warmed("loops:", PLAIN_BUDGET);
            subject.arm_at_the_next_return();
            let done = subject.run("nestedExiting:", turns);
            let budget_exits = done.after.budget_exits - done.before.budget_exits;
            let exits = done.after.exits - done.before.exits;
            (turns, done.counts(), subject.armed(), budget_exits, exits)
        });
        if a_stress_mode_is_on() {
            return;
        }
        for (turns, counts, armed, budget_exits, exits) in runs {
            assert!(exits >= turns.unsigned_abs() - 31, "{exits} exits");
            assert_eq!(counts, [1, 0, 0], "{turns} turns");
            assert!(armed, "{turns} turns");
            assert_eq!(budget_exits, 0, "{turns} turns");
        }
    }

    /// An install's arming, made for the copy of another receiver class
    /// while the frame is held, stays for the frame of that class below it,
    /// which switches; the held one does not.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn an_install_s_arming_a_trapped_frame_takes_stays_for_its_own() {
        let mut subject = Subject::warmed("onlyFirst:", PLAIN_BUDGET);
        let done = subject.run("installed:", 60);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(
            done.after.optimized_bodies,
            done.before.optimized_bodies + 1,
            "the copy for `Second`"
        );
        // One switch is the loop `allocate:` ran in the innermost frame,
        // folded into the new copy; the other the frame's the arming is for.
        assert_eq!(done.counts(), [1, 0, 2]);
        assert_eq!(
            done.after.optimized_switches_folding,
            done.before.optimized_switches_folding + 1
        );
    }

    /// A body without a budget row has no wait that could run out, so that
    /// its frame is not held out at all, rather than for good.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_trapped_frame_of_a_body_without_a_budget_is_not_held() {
        let mut subject = Subject::warmed("own:", PLAIN_BUDGET);
        subject.set("once");
        subject
            .interpreter
            .enter(|mutator| mutator.heap.take_every_optimization_budget_row());
        let done = subject.run("ownOdd:", 200);
        if a_stress_mode_is_on() {
            return;
        }
        assert_eq!(done.counts(), [1, 0, 1]);
    }

    /// A frame is held out of the very copy that trapped, for the run-outs
    /// of its body's budget counted then: a copy compiled in that one's
    /// place takes it at once.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn only_the_copy_that_trapped_holds_a_frame_out() {
        let mut subject = Subject::warmed("own:", PLAIN_BUDGET);
        let selector = Symbol::intern("own:odd:");
        subject.interpreter.enter(|mutator| {
            let receiver = mutator.fetch(&subject.instance);
            let current_class = mutator.class_of(receiver);
            let method = mutator
                .heap
                .class_application(current_class)
                .and_then(|application| application.mixin.compiled_method(selector).cloned())
                .expect("the method");
            let code = std::rc::Rc::clone(&method.code);
            let arguments = [Value::small_integer(1), Value::small_integer(1)];
            let activation = mutator
                .heap
                .push_activation(
                    crate::heap::ActivationHeader {
                        receiver,
                        current_class: Some(current_class),
                        kind: crate::types::ActivationKind::Method(selector),
                        method: Some(method),
                        code: std::rc::Rc::clone(&code),
                        feedback_base: FeedbackBase::NOT_ASSIGNED,
                        then: crate::types::Continuation::Deliver,
                        counted: true,
                    },
                    Arguments::Values(&arguments.as_slice()),
                    0,
                )
                .expect("room");
            let installation =
                crate::jit::copy_of_activation(&mutator.jit, &mutator.heap, activation)
                    .map(|(_, copy)| copy.installation);
            let run_outs = code.jit.budget.run_outs();
            let mut held = |installation: u64| {
                let trapped_in = crate::heap::TrappedIn {
                    installation,
                    run_outs,
                };
                mutator
                    .heap
                    .set_activation_trapped_in(activation, trapped_in);
                crate::jit::is_held(mutator, activation)
            };
            if let Some(installation) = installation {
                assert!(!held(installation + 1));
                assert!(held(installation));
                code.jit.budget.count_run_out();
                assert!(!held(installation));
            }
            mutator.heap.pop_activation(activation);
            assert!(a_stress_mode_is_on() || installation.is_some());
        });
    }
}

/// A body whose dead registers are too many for a snapshot, which only a
/// crafted image holds, is refused by the optimizing compile for good and
/// inlined by no other, as a method and as a block, and the program goes on
/// with its sends and its closure: here the longest body of each program,
/// the limit lowered to what its others stay below.
// spec: vm.activation.dead-registers-nilled
#[test]
fn a_body_with_too_many_dead_registers_is_neither_optimized_nor_inlined() {
    use crate::bytecode::Instruction;
    use crate::bytecode::leftovers::tests::{MOST_ANSWERED, tainted_ranges};
    use crate::jit::optimizing::plan::Limits;
    use crate::jit::optimizing::tree::SnapshotTree;

    const A_LONG_METHOD: &str = indoc! {"
        class Subject usingPlatform: platform = Object new () (
          long: value = (
            ^((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4))
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 2000] whileTrue: [
              sum:: sum + (self long: index).
              index:: index + 1.
            ].
            ^sum
          )
        )
    "};
    const A_LONG_BLOCK: &str = indoc! {"
        class Subject usingPlatform: platform = Object new () (
          sum: block = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 2000] whileTrue: [
              sum:: sum + (block value: index).
              index:: index + 1.
            ].
            ^sum
          )

          public run = (
            ^self sum: [:value |
              ((value max: 1) max: (value max: 2)) max: ((value max: 3) max: (value max: 4))
            ]
          )
        )
    "};
    let method = |mutator: &mut Mutator<'_>, class: &Root, selector: &str| {
        crate::interpreter::method_code(
            mutator,
            class,
            MethodSide::Instance,
            Symbol::intern(selector),
        )
        .expect("the method")
    };
    for (source, long, others) in [
        (A_LONG_METHOD, Some("long:"), &["run"][..]),
        (A_LONG_BLOCK, None, &["run", "sum:"]),
    ] {
        for limited in [false, true] {
            let (mut interpreter, class, instance) = subject_of(source, true);
            let (long, most) = interpreter.enter(|mutator| {
                let others: Vec<_> = others
                    .iter()
                    .map(|selector| method(mutator, &class, selector))
                    .collect();
                let long = match long {
                    Some(selector) => method(mutator, &class, selector),
                    None => others[0]
                        .instructions()
                        .into_iter()
                        .find_map(|instruction| match instruction {
                            Instruction::MakeClosure { code, .. } => Some(code),
                            _ => None,
                        })
                        .expect("the block"),
                };
                let most = others.iter().map(|code| tainted_ranges(code)).max();
                (long, most.expect("another body"))
            });
            assert!(tainted_ranges(&long) > most, "the longest body");
            MOST_ANSWERED.set(limited.then_some(most));
            for _ in 0..4 {
                // The index, but for the first five, which answer 4.
                assert_eq!(
                    send_for_integer(&mut interpreter, &instance, "run"),
                    1999 * 2000 / 2 - (1 + 2 + 3 + 4) + 5 * 4
                );
            }
            let (snapshotted, copies, looping) = interpreter.enter(|mutator| {
                let run = method(mutator, &class, "run");
                // The last sends the long body a value at each turn.
                let looping = method(mutator, &class, others[others.len() - 1]);
                let base = mutator.caches.known_base(&run).expect("it ran");
                let tree = SnapshotTree::take(
                    &run,
                    &mut mutator.heap,
                    &mutator.caches,
                    base,
                    None,
                    &Limits::STANDARD,
                )
                .expect("its own registers are few");
                let id = mutator.heap.code_id(&long);
                (
                    tree.snapshot_of(id).is_some(),
                    mutator.jit.customized_copies(&long)
                        + usize::from(mutator.jit.optimized(&long).is_some()),
                    mutator.jit.customized_copies(&looping),
                )
            });
            MOST_ANSWERED.set(None);
            assert_eq!(snapshotted, !limited);
            #[cfg(debug_assertions)]
            if a_stress_mode_is_on() {
                continue;
            }
            assert!(looping > 0, "the body around it is optimized");
            if limited {
                assert_eq!(copies, 0);
            }
        }
    }
}

/// A copy that eliminated a block reading its registers by reference, live
/// at no interrupt point, notes that its frame made it: its metadata says so
/// though it describes no point. Compiled code makes such a block only where
/// a guard, a point, follows it, so here the block of the method's tree is
/// exchanged for one that writes `value` in the method's frame.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_copy_without_a_point_notes_the_block_it_eliminated() {
    use crate::bytecode::{CompiledCode, Instruction};
    use crate::jit::optimizing::plan::Limits;
    use crate::jit::optimizing::snapshot::{
        Customization, RangesLeft, Snapshot, SnapshotInstruction,
    };
    use crate::jit::optimizing::tree::SnapshotTree;

    const SOURCE: &str = indoc! {"
        class Subject usingPlatform: platform = Object new () (
          public pass: block = (
            ^self
          )

          public run = (
            | value ::= 7. |
            self pass: [value:: 8].
            ^value
          )
        )
    "};
    const VALUE: u16 = crate::bytecode::HEADER_REGISTERS;
    let (mut interpreter, class, instance) = subject_of(SOURCE, true);
    assert_eq!(send_for_integer(&mut interpreter, &instance, "run"), 7);
    interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern("run"),
        )
        .expect("the method");
        let base = mutator.caches.known_base(&code).expect("it ran");
        // The copy for the receiver's application sends to `self` unguarded.
        let receiver = mutator.fetch(&instance);
        let object = receiver.as_object().expect("an object");
        let current_class = mutator.heap.object_class(object);
        let application = mutator
            .heap
            .class_application(current_class)
            .expect("an instance's class");
        let customization = crate::jit::CustomizationKey::of_activation(
            &mutator.heap,
            receiver,
            Some(current_class),
        )
        .and_then(|key| Customization::entered_at(&mutator.heap, key, &application));
        assert!(customization.is_some());
        let mut tree = SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            customization,
            &Limits::STANDARD,
        )
        .expect("a compiled body is snapshotted");
        let block = std::rc::Rc::new(CompiledCode::new(
            crate::bytecode::CodeKind::Block,
            vec![
                Instruction::LoadSelf { destination: VALUE },
                Instruction::StoreOuterLocal {
                    depth: 1,
                    index: VALUE,
                    source: VALUE,
                },
                Instruction::ImplicitReturn { register: VALUE },
            ],
            0,
            VALUE + 1,
            0,
            Vec::new(),
            ns_syntax::Span::new(0, 0),
        ));
        assert!(block.outer_reach > 0);
        let snapshot = Snapshot::take(
            &block,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            &mut RangesLeft::of_a_compile(),
        )
        .expect("a compiled body is snapshotted");
        for instruction in &mut tree.root.instructions {
            if let SnapshotInstruction::MakeClosure {
                block,
                copied,
                retains,
                ..
            } = instruction
            {
                *block = snapshot.code_id;
                copied.clear();
                *retains = true;
            }
        }
        // The body's own code says nothing of the block put there.
        tree.root.evidence = None;
        tree.blocks = std::collections::HashMap::from([(snapshot.code_id, snapshot)]);
        let mut optimized = crate::jit::optimizing::compile_tree(
            &tree,
            crate::jit::macro_assembler::MacroAssembler::new(
                crate::jit::macro_assembler::Abi::host(),
            ),
            crate::jit::baseline::BodyRole::Method,
            false,
            crate::jit::optimizing::Speculation::Traps,
        )
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        assert_eq!(optimized.eliminated.len(), 1, "the block is eliminated");
        assert!(
            !optimized
                .metadata
                .points
                .iter()
                .any(crate::jit::optimizing::metadata::InterruptPoint::stands_for_more_than_its_activation),
            "no point needs the walk"
        );
        let metadata = crate::jit::optimized_metadata(&mutator.heap, &mut optimized)
            .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        assert!(metadata.notes_retained);
    });
}

/// Every kind of body with a call to come back from -- a method, a block,
/// an initializer and a superclass clause's receiver --, each of which
/// sends in a loop, which its copy is entered at, then makes a block that
/// outlives it, or sends `collected`, at whose return a full collection
/// finds every frame of the run as an exit left it; or, where it may, ends
/// by a `return` out of a block a callee evaluates. A block made before the
/// loop reifies the frame, which its copy takes with its object.
/// `blockOfClause` and its neighbours answer the block the last body of the
/// kind made.
const EVERY_KIND_OF_BODY: &str = indoc! {"
    NewspeakNext
    class Subject usingPlatform: platform {
      |
        kernel = platform kernel.
        kept ::= nil.
        total ::= 0.
      |
    } {
      public class Base {} {
        public method weight {
          return 1.
        }
      }

      class Holder {} {
        public class Making extends
          (keep: ({more \\\\ 7 > 0} whileTrue: {more}) with: {more}) Base {} {}
        public class MakingTwice extends
          (keep: {more} and: ({more \\\\ 7 > 0} whileTrue: {more}) with: {more}) Base {} {}
        public class Collecting extends
          (keep: ({more \\\\ 7 > 0} whileTrue: {more}) with: collected) Base {} {}
        public class CollectingReified extends
          (keep: {more} and: ({more \\\\ 7 > 0} whileTrue: {more}) with: collected) Base {} {}
        public class Returning extends
          (evaluate: {more. return Base} after: ({more \\\\ 7 > 0} whileTrue: {more})) Base {} {}
      }

      class Making {
        |
          first = hold: {more}.
          looped = {more \\\\ 7 > 0} whileTrue: {more}.
          second = hold: {first}.
          third = more.
        |
      } {}

      class Collecting {
        |
          looped = {more \\\\ 7 > 0} whileTrue: {more}.
          second = collected.
          held = hold: {second}.
          loopedAgain = {more \\\\ 7 > 0} whileTrue: {more}.
          third = collected.
        |
      } {}

      method more {
        total:: total + 1.
        return total.
      }

      method hold: block {
        kept:: block.
        return block.
      }

      method keep: value with: block {
        kept:: block.
        return self.
      }

      method keep: first and: value with: block {
        kept:: block.
        return self.
      }

      method evaluate: block after: value {
        block value.
        return self.
      }

      method collected {
        kernel garbageCollect.
        return more.
      }

      method making {
        hold: {more}.
        {more \\\\ 7 > 0} whileTrue: {more}.
        hold: {more}.
        return more.
      }

      method collecting {
        {more \\\\ 7 > 0} whileTrue: {more}.
        collected.
        hold: {more}.
        {more \\\\ 7 > 0} whileTrue: {more}.
        collected.
        return more.
      }

      method returning {
        {more \\\\ 7 > 0} whileTrue: {more}.
        evaluate: {more. return more} after: more.
        return 0.
      }

      method making: count {
        | made ::= nil. |
        1 to: count do: {:each | more. hold: {more. each}. made:: more}.
        return made.
      }

      method evaluated: block {
        return block value: more.
      }

      public method blockOfClause {
        1 to: 40 do: {:each | Holder new Making new. Holder new MakingTwice new}.
        return kept.
      }

      public method blockOfInitializer {
        1 to: 40 do: {:each | Making new}.
        return kept.
      }

      public method blockOfMethod {
        1 to: 40 do: {:each | making}.
        return kept.
      }

      public method blockOfBlock {
        1 to: 40 do: {:each | 
          evaluated: {:value | hold: {more}. {more \\\\ 7 > 0} whileTrue: {more}. hold: {value}. more}
        }.
        return kept.
      }

      public method run {
        total:: 0.
        1 to: 40 do: {:each |
          total:: total + Holder new Collecting new weight.
          total:: total + Holder new CollectingReified new weight.
          total:: total + Holder new Returning new weight.
          Collecting new.
          collecting.
          returning.
          making: 3.
          evaluated: {:value | {more \\\\ 7 > 0} whileTrue: {more}. collected. more}.
        }.
        return total.
      }
    }
"};

/// A copy's role, whether its code makes its frame's object, and how often
/// it filled a header word.
type FillCount = (String, bool, &'static std::sync::atomic::AtomicU64);

thread_local! {
    /// The count of each copy compiled to fill words of its frame.
    static FILLS: std::cell::RefCell<Vec<FillCount>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The count a copy of `role`, whose code makes its frame's object where
/// `reifies` says, keeps of the words it fills. Its code counts by address, so
/// it lives as long as the process.
pub(crate) fn count_of_fills(
    role: crate::jit::baseline::BodyRole,
    reifies: bool,
) -> &'static std::sync::atomic::AtomicU64 {
    let count: &'static std::sync::atomic::AtomicU64 = Box::leak(Box::default());
    FILLS.with_borrow_mut(|fills| fills.push((format!("{role:?}"), reifies, count)));
    count
}

/// What a frame's description leaves out of its words is read by no one
/// after the call: with each such word filled with an object of another
/// kind as the call returns, every kind of body goes on, makes a block,
/// exits, is collected and returns out of a block as the interpreter does,
/// and the frame object of the block's home names the class its activation
/// ran for.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn a_word_no_description_lists_is_read_by_no_one() {
    let run = |filled: Option<bool>| {
        let (mut interpreter, _, instance) = subject_of(EVERY_KIND_OF_BODY, filled.is_some());
        if filled == Some(true) {
            interpreter.enter(|mutator| mutator.jit.fill_unlisted_words = true);
        }
        if filled.is_some() {
            interpreter.set_stress(StressMode::ReenterLoops, true);
        }
        let mut answers = Vec::new();
        for _ in 0..3 {
            answers.push(send_for_integer(&mut interpreter, &instance, "run"));
        }
        for selector in [
            "blockOfClause",
            "blockOfInitializer",
            "blockOfMethod",
            "blockOfBlock",
        ] {
            let block = expect_ok(
                interpreter.send(&instance, Symbol::intern(selector), &[]),
                selector,
            );
            interpreter.enter(|mutator| {
                let block = mutator.fetch(&block).as_object().expect("a block");
                let heap = &mutator.heap;
                let home = heap.closure_captured_frame(block).expect("its home");
                let named = match heap.frame_kind(home) {
                    crate::types::FrameKind::SuperclassClause(class)
                    | crate::types::FrameKind::Initializer(class, _) => class,
                    _ => return,
                };
                let current = heap.frame_current_class(home).expect("a class");
                assert!(
                    named.same(current),
                    "{selector}: the frame object names another class"
                );
            });
        }
        answers
    };
    let interpreted = run(None);
    assert_eq!(run(Some(false)), interpreted);
    FILLS.take();
    assert_eq!(run(Some(true)), interpreted);
    let filled: std::collections::BTreeSet<(String, bool)> = FILLS
        .take()
        .into_iter()
        .filter(|(_, _, count)| count.load(std::sync::atomic::Ordering::Relaxed) > 0)
        .map(|(role, reifies, _)| (role, reifies))
        .collect();
    if a_stress_mode_is_on() {
        return;
    }
    let copied_as = |role: &str, reifies| filled.contains(&(role.to_owned(), reifies));
    assert!(
        ["Initializer", "EnteredOnly"]
            .into_iter()
            .all(|role| copied_as(role, false) && copied_as(role, true)),
        "{filled:?}"
    );
}

/// `outer:`, `middle:` inlined into it, sends `value:value:` to a block
/// machine code finds in a slot, so that it calls it through a closure
/// stub, which shifts it past two slots. The block sends a factory whose
/// superclass clause places one argument on a class without code of its
/// own: the level is passed, and `Base`'s initializer, which takes none, lies
/// on the slot. It and the block send `leave:` to the module, which at every
/// 501st call asks for a full collection and sends `kept:`: a standing
/// request refuses the next call machine code makes, so that `kept:`'s is
/// refused at that depth whatever else a stress mode does. The request of a
/// budget that ran out refuses one too, but wherever the budget ends.
const EVERY_CALL: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
        action = [:first :second | (Bottom taking: first) kept + (leave: second)].
        count ::= 0.
      |
    ) (
      class Base = Object new (
        | public kept = leave: 3. |
      ) ()
      class Middle taking: ignored = Base new () ()
      class Bottom taking: number = Middle taking: number (
        | public own = number. |
      ) ()
      private leave: value = (
        count:: count + 1.
        ^count \\\\ 501 = 0
          ifTrue: [
            kernel garbageCollect.
            self kept: value
          ]
          ifFalse: [value]
      )
      private kept: value = (
        ^value
      )
      middle: value = (
        ^action value: value value: 1
      )
      outer: value = (
        ^1 + (self middle: value)
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (self outer: index).
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// `EVERY_CALL`'s run, recorded as `run_recording_configured` does.
fn every_call_recorded(
    warmed_and_deopt: (bool, bool),
    configure: impl FnOnce(&mut Interpreter),
) -> Recorder {
    let Recording {
        answer, recorder, ..
    } = run_recording_configured(EVERY_CALL, warmed_and_deopt, &[], configure);
    assert_eq!(answer, 3000 * 5);
    recorder
}

/// What `check_walks` met among the walks it checked.
#[derive(Default, Debug)]
struct Met {
    /// Walks that found a frame above the entry's.
    walks: usize,
    /// Blocks machine code called with arguments, past the send's slots.
    shifted_blocks: usize,
    /// Initializers that take none of the arguments their call placed.
    passed_levels: usize,
    /// Frames that stand for more than one scope, below another.
    inlined_scopes: usize,
    refused: usize,
    /// Refused calls whose callee stood past the send's slots.
    refused_past_the_slots: usize,
    entered_by_call: usize,
    entered_at_push: usize,
    /// Stretches that began at a block machine code had shifted when it
    /// called it, in an earlier stretch.
    entered_at_a_shifted_block: usize,
    /// Stretches of one shape with all four at once: a shifted block, a
    /// passed level's initializer, an inlined scope and a refused call.
    of_every_kind: usize,
}

/// Holds every walk `recorder` holds to the stack its exit left: each frame the
/// walk found begins a scope of that stack, and lies where the scope that
/// called it lays a callee by its own bytecode -- on the slots, or its
/// arguments at the end of a frame of optimized code, a block machine code
/// called past the arguments placed there --, which the walk did not ask; and
/// the walk asked the return addresses' table once for each frame it stepped
/// to. Answers what the walks met.
fn check_walks(recorder: &Recorder) -> Met {
    let place = |position| {
        let place = StackPosition::OUTERMOST.register_at(position);
        place.expect("nothing lies below the outermost end")
    };
    let mut met = Met::default();
    let mut shifted = Vec::new();
    for walk in &recorder.walks {
        assert_eq!(
            walk.lookups,
            walk.registers.len() as u64 - 1,
            "one lookup for each frame stepped to"
        );
        if walk.entered_by_call {
            met.entered_by_call += 1;
        } else {
            met.entered_at_push += 1;
        }
        // A call refused at once leaves the sender interpreting, no exit.
        if walk.registers.len() == 1 {
            continue;
        }
        met.walks += 1;
        let stack = &recorder.exits[walk.exits].placements;
        let mut here = (0, 0, 0);
        let mut position = 0;
        // A callee that has returned into the return stub is no frame of the
        // stack the exit left.
        let steps = walk.registers.iter().enumerate();
        for (step, callee) in steps.skip(usize::from(walk.returned)) {
            let caller = if step == 0 && walk.refused {
                let caller = stack[0];
                let (first, count) = caller.call.expect("a refused call's sender stands at it");
                let lies = place(*callee);
                let first = walk.ends[1]
                    .map_or(place(caller.registers) + u32::from(first), |end| {
                        place(end) - u32::from(count)
                    });
                if lies == first + u32::from(count) && count > 0 {
                    met.refused_past_the_slots += 1;
                } else {
                    assert_eq!(lies, first);
                }
                met.refused += 1;
                0
            } else {
                let found = stack[position..]
                    .iter()
                    .position(|scope| scope.registers == *callee)
                    .expect("a walked frame begins a scope of the stack");
                if found > 0 {
                    here.2 += 1;
                }
                let scope = stack[position + found];
                let entry = step + 1 == walk.registers.len();
                let Some(caller) = stack.get(position + found + 1) else {
                    assert!(entry, "only the entry's frame lies at the bottom");
                    continue;
                };
                let lies = place(*callee);
                let Some((first, count)) = caller.call else {
                    assert!(entry, "machine code calls only at a call");
                    continue;
                };
                let past = scope.is_block && count > 0;
                let end = walk.ends.get(step + 1).copied().flatten();
                let first = end.map_or(place(caller.registers) + u32::from(first), |end| {
                    place(end) - u32::from(count)
                });
                let count = u32::from(count);
                if entry {
                    // Whoever began the stretch laid it, some push above the
                    // sender's window, where an earlier walk found it if the
                    // sender's frame has an area.
                    let was_shifted = lies == first + count || shifted.contains(callee);
                    if past && !walk.entered_by_call && was_shifted {
                        met.entered_at_a_shifted_block += 1;
                    }
                    continue;
                }
                let shift = if past { count } else { 0 };
                assert_eq!(lies, first + shift, "the callee's place");
                if past {
                    shifted.push(*callee);
                }
                here.0 += usize::from(past);
                here.1 +=
                    usize::from(scope.is_initializer && u32::from(scope.argument_count) < count);
                position + found + 1
            };
            position = caller;
        }
        met.shifted_blocks += here.0;
        met.passed_levels += here.1;
        met.inlined_scopes += here.2;
        if walk.refused && here.0 > 0 && here.1 > 0 && here.2 > 0 {
            met.of_every_kind += 1;
        }
    }
    met
}

/// The exit's walk steps from each compiled frame to its caller's: over an
/// inlined scope, a block a closure stub shifted, an initializer of a
/// passed level and a refused call, all in one stretch, each found where
/// the bytecode of the scope that called it lays it.
// spec: vm.machine.observers-after-exit
#[test]
fn the_walk_finds_every_frame_of_a_stretch() {
    let _leaving = UncompiledCalleesLeave::at_each_call();
    let recorder = every_call_recorded((true, false), callees_in_machine_code);
    let met = check_walks(&recorder);
    assert!(met.of_every_kind > 0, "{met:?}");
}

/// Under the stress mode `FORCE_DEOPTS` optimized code leaves at its interrupt
/// points, so that stretches begin wherever a frame goes on: at a push and at
/// an interpreter's call, in a scope an exit rebuilt from an inlined one, and
/// in a block that a closure stub shifted when it called it, which a frame
/// suspended below its callee would never do (`never_suspended`). Every
/// walk still ends at the frame its stretch began at.
// spec: vm.machine.observers-after-exit
#[test]
fn a_walk_ends_at_the_frame_its_stretch_began_at() {
    let _leaving = UncompiledCalleesLeave::at_each_call();
    let configure = |interpreter: &mut Interpreter| {
        never_suspended(interpreter);
        callees_in_machine_code(interpreter);
        // Each frame a call comes back to goes on interpreted, and calls from
        // there.
        interpreter.enter(|mutator| mutator.jit.rebuild_at_return = Some(|_, _| true));
    };
    let recorder = every_call_recorded((false, true), configure);
    let met = check_walks(&recorder);
    let after_a_run = every_call_recorded((true, true), configure);
    check_walks(&after_a_run);
    // `COMPACT_CODE`'s compactions at every safepoint leave too few
    // compiled frames in a stretch.
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    assert!(met.entered_by_call > 0, "{met:?}");
    assert!(met.entered_at_push > 0, "{met:?}");
    assert!(met.entered_at_a_shifted_block > 0, "{met:?}");
    let begin_in_an_inlined_scope = |recorder: &Recorder| {
        let begins = recorder.walks.iter().filter(|walk| {
            let entry = walk.registers.last().expect("the entry's frame");
            recorder.exits[..walk.exits].last().is_some_and(|before| {
                before.inlined
                    && (before.placements[0].registers == *entry
                        || walk.entered_by_call
                            && before.placements[0].registers.register_at(*entry).is_some())
            })
        });
        begins.count()
    };
    // Few stretches do, and where the stress mode `DISCARD_OPTIMIZED` frees the
    // copies that inline, only those of a run whose caches are filled already.
    assert!(begin_in_an_inlined_scope(&recorder) + begin_in_an_inlined_scope(&after_a_run) > 0);
}

/// Every walk ends at the frame its stretch began at, in the warmed run and
/// the one `FORCE_DEOPTS` makes exit, also where the process has the stress mode
/// `SUSPEND_FRAMES` on, which rebuilds the stack at the safepoints of its
/// schedule. `a_walk_ends_at_the_frame_its_stretch_began_at` switches the mode off
/// (`never_suspended`) and holds which kinds of stretch the runs meet too, which
/// under the mode its schedule decides; with the mode off this test holds
/// nothing beyond that one.
// spec: vm.machine.observers-after-exit
#[test]
fn a_walk_ends_at_its_stretch_s_start_under_suspensions() {
    let _leaving = UncompiledCalleesLeave::at_each_call();
    for warmed_and_deopt in [(true, true), (false, true)] {
        let recorder = every_call_recorded(warmed_and_deopt, |_| {});
        let met = check_walks(&recorder);
        assert!(met.walks > 0, "{warmed_and_deopt:?}: {met:?}");
    }
}

/// Blocks of two arguments that call themselves until the depth limit
/// refuses the call: in the prologue of a block its closure stub has
/// shifted already, so that the walk begins past the send's slots, at a
/// callee that was never pushed.
const BLOCKS_TO_THE_LIMIT: &str = indoc! {"
    class Subject = Object new (
      | action ::= nil. |
    ) (
      public run = (
        action:: [:first :second | (action value: first + 1 value: second) + 1].
        ^[action value: 0 value: 1] on: Error do: [:error | 7]
      )
    )
"};

/// A refused call's walk begins at the callee that was not pushed, where the
/// frame register stood: past the send's slots for a block's own prologue,
/// on them for a stub that refuses (`the_walk_finds_every_frame_of_a_stretch`).
// spec: vm.machine.observers-after-exit
#[test]
fn a_walk_from_a_block_refused_at_the_limit_begins_past_the_slots() {
    let _leaving = UncompiledCalleesLeave::at_each_call();
    // `INTERPRET_CALLEES` would have every call on the way down leave, each
    // exit recorded with the whole stack below it.
    let Recording {
        answer, recorder, ..
    } = run_recording_configured(
        BLOCKS_TO_THE_LIMIT,
        (true, false),
        &[],
        callees_in_machine_code,
    );
    assert_eq!(answer, 7);
    let met = check_walks(&recorder);
    assert!(met.refused_past_the_slots > 0, "{met:?}");
}

/// `down:` calls itself through a block of one argument to a depth, and at
/// the bottom either evaluates `end`, whose `^` returns from `run` machine
/// code's way, or meets an `ensure:`, which machine code leaves for.
const TO_A_DEPTH: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        public depth ::= 0.
        step = [:number :end | self down: number to: end].
      |
    ) (
      down: number to: end = (
        number = 0 ifTrue: [^end value].
        ^(step value: number - 1 value: end) + 1
      )
      cut = (
        ^1 + (self down: depth to: [^100])
      )
      leave = (
        ^self down: depth to: [[0] ensure: [nil]]
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 20] whileTrue: [
          sum:: sum + self cut + self leave.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// An exit's walk and the cut each ask the return addresses' table once a
/// frame, however deep the stretch: at ten times the depth the longest
/// walk is about ten times as long and asks about ten times as often.
// spec: vm.machine.cut-pops-as-returns-pop
#[test]
fn a_walk_asks_the_return_table_once_a_frame_at_every_depth() {
    let _leaving = UncompiledCalleesLeave::at_each_call();
    let longest = |depth: i64| {
        let source = TO_A_DEPTH.replace("depth ::= 0", &format!("depth ::= {depth}"));
        // In baseline code throughout: a scope inlined on the way would
        // leave the cut to the unwinder.
        let (mut interpreter, _, instance) = subject_of(&source, true);
        interpreter.set_stress(StressMode::ForceDeopts, false);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        interpreter.set_optimization_budget(i64::MAX);
        // A collection or a compaction at a poll on the way down ends the
        // stretch there, so that no cut passes the whole depth.
        #[cfg(debug_assertions)]
        {
            interpreter.set_stress(StressMode::CollectHeap, false);
            interpreter.set_stress(StressMode::CompactCode, false);
        }
        let answer = send_for_integer(&mut interpreter, &instance, "run");
        assert_eq!(answer, 20 * (100 + depth));
        let recorder = interpreter
            .enter(|mutator| mutator.jit.recorder.take())
            .expect("recording");
        check_walks(&recorder);
        for cut in &recorder.cuts {
            assert_eq!(cut.lookups, cut.passed as u64, "one lookup for each frame");
        }
        let walk = recorder.walks.iter().map(|walk| walk.lookups).max();
        let cut = recorder.cuts.iter().map(|cut| cut.lookups).max();
        (walk.unwrap_or(0), cut.unwrap_or(0))
    };
    let (shallow, deep) = (longest(10), longest(100));
    assert!(shallow.0 >= 10 && shallow.1 >= 10, "{shallow:?}");
    assert!(
        deep.0 >= 100 && deep.0 <= 12 * shallow.0,
        "{shallow:?} {deep:?}"
    );
    assert!(
        deep.1 >= 100 && deep.1 <= 12 * shallow.1,
        "{shallow:?} {deep:?}"
    );
}

/// `down:to:` calls itself to a depth, too heavy to be inlined, and at the
/// bottom evaluates `end`, whose `^` returns from `run`.
const TO_A_DEPTH_UNINLINED: &str = indoc! {"
    class Subject usingPlatform: platform = Object new () (
      down: number to: end = (
        {HEAVY}.
        number = 0 ifTrue: [^end value].
        ^(self down: number - 1 to: end) + 1
      )
      cut = (
        ^1 + (self down: 30 to: [^100])
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 200] whileTrue: [
          sum:: sum + self cut.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// A cut that passes frames of optimized code, none of which called inside
/// an inlined scope, asks the return addresses' table once a frame too:
/// whether the caller's call stands in one is read off the entry the table
/// answered (`JitState::inlined_in`).
// spec: vm.machine.cut-pops-as-returns-pop
#[test]
fn a_cut_through_optimized_callers_asks_the_return_table_once_a_frame() {
    let source = TO_A_DEPTH_UNINLINED.replace("HEAVY", &["0"; 60].join(". "));
    let (mut interpreter, _, instance) = subject_of(&source, true);
    interpreter.set_stress(StressMode::ForceDeopts, false);
    callees_in_machine_code(&mut interpreter);
    // A collection, a compaction or an invalidation throws the optimized
    // copies out, or ends the stretch at a poll on the way down.
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::CollectHeap, false);
        interpreter.set_stress(StressMode::CompactCode, false);
    }
    interpreter.set_stress(StressMode::DiscardOptimized, false);
    let answer = send_for_integer(&mut interpreter, &instance, "run");
    assert_eq!(answer, 200 * 100);
    let recorder = interpreter
        .enter(|mutator| mutator.jit.recorder.take())
        .expect("recording");
    let optimized = recorder.cuts.iter().map(|cut| cut.optimized).max();
    assert!(optimized >= Some(30), "{optimized:?}");
    for cut in &recorder.cuts {
        assert_eq!(cut.lookups, cut.passed as u64, "one lookup for each frame");
    }
}

/// `Middle` runs no initializer of its own, so that `Bottom`'s calls
/// `Base`'s, which takes none of the arguments the invocation placed. Every
/// seventh one meets an `ensure:`, for which machine code leaves while
/// `Base`'s initializer lies on the slots.
const A_PASSED_LEVEL: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | count ::= 0. |
    ) (
      class Base = Object new (
        | public kept = leave: 3. |
      ) ()
      class Middle taking: ignored = Base new () ()
      class Bottom taking: number = Middle taking: number (
        | public own = number. |
      ) ()
      leave: value = (
        count:: count + 1.
        count \\\\ 7 = 0 ifTrue: [^[value] ensure: [nil]].
        ^value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 210] whileTrue: [
          | bottom |
          bottom:: Bottom taking: index.
          sum:: sum + bottom kept + bottom own.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// As `A_PASSED_LEVEL`, with three arguments placed, objects of eden among
/// them, which the sender reads again after the call, and locals of the
/// passed level's initializer live across what leaves machine code.
const A_PASSED_LEVEL_OF_THREE_ARGUMENTS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      | count ::= 0. |
    ) (
      class Base = Object new (
        |
          public kept = [
            | first second |
            first:: {leave: 3}.
            second:: {leave: 4}.
            (first at: 1) + (second at: 1)
          ] value.
        |
      ) ()
      class Middle first: first second: second third: third = Base new () ()
      class Bottom first: first second: second third: third = Middle first: {first} second: {second} third: {third} (
        | public own = (first at: 1) + (second at: 1) + (third at: 1). |
      ) ()
      leave: value = (
        count:: count + 1.
        count \\\\ 7 = 0 ifTrue: [^[value] ensure: [nil]].
        ^value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 210] whileTrue: [
          | bottom |
          bottom:: Bottom first: {index} second: {1} third: {2}.
          sum:: sum + bottom kept + bottom own.
          index:: index + 1.
        ].
        ^sum
      )
    )
"};

/// A collection while machine code's call of a passed level's initializer
/// stands takes that frame, which lies where its sender's slots begin, for
/// the sender's callee, and what the sender still reads stays right.
// spec: vm.activation.only-senders-callee-on-slots
#[test]
fn a_collection_accepts_a_passed_level_s_initializer_on_slots_it_takes_nothing_of() {
    for (source, each) in [(A_PASSED_LEVEL, 3), (A_PASSED_LEVEL_OF_THREE_ARGUMENTS, 10)] {
        for optimize in [false, true] {
            let (mut interpreter, _, instance) = subject_of(source, true);
            interpreter.set_stress(StressMode::OptimizeEarly, optimize);
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CollectHeap, true);
            let answer = send_for_integer(&mut interpreter, &instance, "run");
            assert_eq!(answer, 210 * each + 209 * 210 / 2, "optimized: {optimize}");
        }
    }
}

/// The facts of one value are asked of whichever of its registers the frame
/// still holds: where the first is dropped the next is held to what the value
/// is, and those after it to that one, whichever activation's block may read
/// them; a value whose every word is dropped is held to nothing, and none of
/// it reaches the next value's facts.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_dropped_word_leaves_a_value_s_facts_to_the_words_still_held() {
    use crate::heap::{Immediate, Word};
    use crate::jit::failed_facts;
    use crate::jit::optimizing::metadata::{Holds, RetainedBy, ScopeRegister, WordFact};
    use crate::trace_events::OptimizedSwitchRefusal::{Constant, SharedValue, ValueKind};

    const DEAD: u64 = Word::DEAD_REGISTER_BITS;
    let integer = |value| Immediate::small_integer(value).expect("small").bits();
    let float = |value| Immediate::small_float(value).expect("small").bits();
    let (one, two) = (integer(1), integer(2));
    let (half, third) = (float(0.5), float(0.25));
    let cases = [
        (Holds::Word(one), [DEAD, DEAD, DEAD], vec![]),
        (Holds::Word(one), [DEAD, one, one], vec![]),
        (Holds::Word(one), [DEAD, two, DEAD], vec![(1, Constant)]),
        (
            Holds::Word(one),
            [DEAD, two, one],
            vec![(1, Constant), (2, SharedValue)],
        ),
        (Holds::Word(one), [one, DEAD, two], vec![(2, SharedValue)]),
        (Holds::Any, [DEAD, one, two], vec![(2, SharedValue)]),
        (Holds::Any, [DEAD, DEAD, two], vec![]),
        (Holds::Float, [DEAD, half, half], vec![]),
        (Holds::Float, [DEAD, half, third], vec![(2, SharedValue)]),
        (Holds::Float, [DEAD, DEAD, one], vec![(2, ValueKind)]),
        (
            Holds::SmallInteger,
            [half, DEAD, half],
            vec![(0, ValueKind), (2, SharedValue)],
        ),
    ];
    for (value, words, expected) in cases {
        // Each a block's of another activation, and past them a number the
        // frame keeps, which holds one.
        let mut facts: Vec<WordFact> = (0..3_u16)
            .map(|register| WordFact {
                register: ScopeRegister {
                    scope: register,
                    register,
                },
                holds: if register == 0 {
                    value
                } else {
                    Holds::SameValue
                },
                retained_by: Some(RetainedBy {
                    scope: register,
                    shared: false,
                }),
            })
            .collect();
        facts.push(WordFact {
            register: ScopeRegister {
                scope: 0,
                register: 3,
            },
            holds: Holds::SmallInteger,
            retained_by: None,
        });
        let words = [words[0], words[1], words[2], two];
        let failed: Vec<_> = failed_facts(
            &facts,
            |fact| {
                let word = words[usize::from(fact.register.register)];
                (word != DEAD).then_some(word)
            },
            |bits| {
                assert_ne!(bits, DEAD, "a dropped word is no value to read");
                [(half, 0.5), (third, 0.25)]
                    .into_iter()
                    .find_map(|(word, number)| (word == bits).then_some(number))
            },
        )
        .map(|failed| (failed.register.register, failed.reason))
        .collect();
        assert_eq!(failed, expected, "{value:?} {words:x?}");
    }
}

/// A step into beside a copy that holds the stepping frame and frames above it.
mod steps_beside_a_shared_copy {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::{MethodSide, StressMode, a_stress_mode_is_on, expect_ok, indoc};
    use crate::image::{ModuleSource, load, snapshot};
    use crate::jit::optimizing::plan::INLINES_THE_HANDLER_SEARCH;
    use crate::modules::ModuleIdentity;
    use crate::{Command, DebugRemote, Event, Interpreter, Lowering, StopReason, Symbol};

    /// `passOn:` passes an exception no other handler takes, whose default
    /// action loops and answers. `cold` runs it without one.
    const PASSING: &str = indoc! {"
        class Passing = Object new () (
          class Passed = Exception new () (
            public defaultAction = (
              | index ::= 0. |
              [index < 3] whileTrue: [index:: index + 1].
              ^index
            )
          )
          note = (
            | noted ::= 1. |
            noted:: noted + 3.
            ^noted
          )
          passOn: exception = (
            exception isNil ifTrue: [^0].
            ^exception pass + self note
          )
          public run = (
            ^[Passed new signal] on: Passed do: [:exception | ^self passOn: exception]
          )
          public cold = (
            ^self passOn: nil
          )
        ) : ()
    "};

    fn set_exception_breakpoints(remote: &DebugRemote, uncaught: bool) {
        remote.send(Command::SetExceptionBreakpoints {
            uncaught,
            caught: false,
            halt: false,
            classes: Vec::new(),
        });
    }

    /// The next event of `remote` that `is_awaited` takes.
    fn event(remote: &DebugRemote, is_awaited: impl Fn(&Event) -> bool) -> Event {
        loop {
            match remote.next_event(Duration::from_secs(10)) {
                Some(event) if is_awaited(&event) => return event,
                Some(_) => {}
                None => panic!("the awaited event never came"),
            }
        }
    }

    /// The name of the first frame the stopped program shows.
    fn first_shown(remote: &DebugRemote) -> String {
        remote.send(Command::WHOLE_STACK);
        let answer = event(remote, |event| matches!(event, Event::StackTrace { .. }));
        let Event::StackTrace { frames, .. } = answer else {
            unreachable!("only a stack trace was awaited");
        };
        let shown = frames.into_iter().find(|frame| !frame.hidden);
        shown.expect("a frame is shown").name
    }

    /// `PASSING`'s instance loaded from an image without its source, so that no
    /// body of its has metadata.
    fn without_source() -> (Interpreter, crate::Root) {
        let module = ns_syntax::parse(PASSING).expect("parse");
        let origin = crate::SourceOrigin::File("passing.ns".into());
        let resolved = crate::resolve(module, PASSING.into(), origin)
            .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let identity = ModuleIdentity::undeclared("passing.ns", "Passing");
        let bytes = interpreter
            .enter(|mutator| {
                let class = mutator.fetch(&class).as_object().expect("the module class");
                let modules = [ModuleSource {
                    class,
                    identity: &identity,
                    with_source: false,
                }];
                snapshot(mutator, &modules, &[mutator.fetch(&instance)])
            })
            .unwrap_or_else(|error| panic!("{error}"));
        let mut image = load(&bytes).unwrap_or_else(|error| panic!("{error}"));
        (image.interpreter, image.roots.remove(0))
    }

    /// Steps into from the stop `remote` waits for, and answers the frames shown
    /// at both.
    fn stepped_into(remote: &DebugRemote) -> [String; 2] {
        let is_stop = |event: &Event| matches!(event, Event::Stopped { .. });
        event(remote, is_stop);
        let stopped = first_shown(remote);
        set_exception_breakpoints(remote, false);
        remote.send(Command::StepInto);
        let Event::Stopped { reason, .. } = event(remote, is_stop) else {
            unreachable!("only a stop was awaited");
        };
        assert!(matches!(reason, StopReason::Step), "{reason:?}");
        [stopped, first_shown(remote)]
    }

    /// The copy of `passOn:` holds the method, `pass`, the handler search and the
    /// default action, whose loop goes back into it while the step waits for a
    /// push: the return to `passOn:` meets no safepoint, and the step stops in
    /// what `passOn:` sends next all the same, in a body without metadata too.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_step_into_stops_in_what_its_frame_sends_after_a_return_inside_one_copy() {
        INLINES_THE_HANDLER_SEARCH.set(true);
        let (mut interpreter, instance) = without_source();
        interpreter.set_jit_enabled(true);
        let remote = interpreter.attach_debugger();
        set_exception_breakpoints(&remote, false);
        let send = |interpreter: &mut Interpreter, selector: &str| {
            let sent = interpreter.send(&instance, Symbol::intern(selector), &[]);
            let answer = expect_ok(sent, selector);
            interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer())
        };
        for _ in 0..5 {
            assert_eq!(send(&mut interpreter, "run"), Some(7));
        }
        // `passOn:` alone gets a copy, so that none of what it inlined has one
        // the loop would enter first.
        interpreter.set_stress(StressMode::OptimizeEarly, true);
        for _ in 0..5 {
            assert_eq!(send(&mut interpreter, "cold"), Some(0));
        }
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        set_exception_breakpoints(&remote, true);
        if !a_stress_mode_is_on() {
            let class = interpreter.enter(|mutator| {
                let instance = mutator.fetch(&instance);
                mutator.stash(crate::Value::object(mutator.class_of(instance)))
            });
            // `pass`, the search, its test of a handler and the default action.
            let method = Symbol::intern("passOn:");
            let inlined = interpreter.jit_inlined_bodies(&class, MethodSide::Instance, method);
            assert!(inlined >= 4, "{inlined}");
        }
        let finished = Arc::new(AtomicBool::new(false));
        let agent = std::thread::spawn({
            let finished = Arc::clone(&finished);
            move || {
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    stepped_into(&remote)
                }));
                // Lets the run end whatever came of the step.
                while !finished.load(Ordering::SeqCst) {
                    remote.send(Command::Continue);
                    remote.next_event(Duration::from_millis(10));
                }
                caught
            }
        });
        let answer = send(&mut interpreter, "run");
        finished.store(true, Ordering::SeqCst);
        let stood = agent
            .join()
            .expect("the agent's thread")
            .unwrap_or_else(|failure| std::panic::resume_unwind(failure));
        assert_eq!(stood, ["Passing>>passOn:", "Passing>>note"]);
        assert_eq!(answer, Some(7));
    }
}
