//! The templates' operands (`macro_assembler::Operands`), each instruction
//! run alone in machine code with every operand where no register it names
//! lies, and compared with the interpreter.
//!
//! `Subject::check` is the harness: it lowers one instruction through
//! `baseline::lower`, as baseline code and as optimized code -- there in an
//! inlined scope, its operands in slots and then in machine registers, and the immediates as constants --, with `Displaced`
//! naming each operand's place. The registers the instruction names hold the
//! dead word meanwhile, and the header's receiver and current class a word that
//! is neither, so that a template or a leaf that reads one fails. The
//! instruction done, the instructions after it run interpreted, so that what a
//! case observes -- the result, a field, an element of a vector -- is read by
//! the interpreter in both runs. A new instruction whose template takes
//! operands is one more case.

use crate::StressMode;
use std::cell::Cell;
use std::rc::Rc;

use indoc::formatdoc;

use super::FrameLayout;
use super::baseline;
use super::macro_assembler::{Abi, MacroAssembler, Operand};
use super::optimizing::description::FrameSlot;
use super::stubs::SavedRegisters;
use super::{CompileSettings, FrameEntry, Resumption, enter_machine_code, install_body};
use crate::bytecode::{CodeKind, CompiledCode, HEADER_REGISTERS, Instruction, Literal};
use crate::compiler::Lowering;
use crate::heap::{ActivationHeader, ActivationReference, Heap, Root, Word};
use crate::interpreter::instantiate::InitializerBody;
use crate::interpreter::{Arguments, HostSignal, HostStart, Interpreter, Mutator};
use crate::mixin::MethodEntry;
use crate::types::{ActivationKind, Continuation};
use crate::{SourceOrigin, Symbol, Value, ValueKind};

/// Where a test has the instruction being lowered find its operands: each
/// register it names, the header's receiver and current class among them,
/// with the place its template is handed instead.
#[derive(Clone, Debug)]
pub(crate) struct Displaced {
    places: Vec<(u16, Operand)>,
}

impl Displaced {
    /// The place of the register `register`: every one the instruction
    /// names is displaced.
    pub(super) fn operand(&self, register: u16) -> Operand {
        self.places
            .iter()
            .find(|(named, _)| *named == register)
            .unwrap_or_else(|| {
                panic!("a template asked for the operand {register}, which no case names")
            })
            .1
    }

    /// Each place that is a machine register, with the slot whose word it
    /// starts with (`slot_of`).
    pub(super) fn in_registers(&self) -> impl Iterator<Item = (FrameSlot, ns_assembler::Register)> {
        self.places
            .iter()
            .zip(0u16..)
            .filter_map(|((_, operand), index)| match operand {
                Operand::Register(register) => Some((slot_of(index), *register)),
                Operand::Slot(_) | Operand::Constant(_) => None,
            })
    }
}

/// The first register a case's instructions may name.
const FIRST: u16 = HEADER_REGISTERS;
/// How many they may name.
const NAMED: u16 = 8;
/// The first slot operands are displaced to.
const DISPLACED: u16 = FIRST + NAMED;
/// The register 0 of the inlined scope the optimized runs lower in, past
/// every operand's slot.
const SCOPE: u16 = DISPLACED + NAMED + 3;
/// The registers of a case's frame: the scope's header and the registers it
/// names among them, so that a read of one is a read of the frame.
const REGISTERS: u16 = SCOPE + FIRST + NAMED;
/// The first argument slot of a case that calls something, past every word
/// the harness compares: the callee's frame lies there.
const PLACED: u16 = REGISTERS;

/// The slot the place of this index starts in.
fn slot_of(index: u16) -> FrameSlot {
    assert!(index < NAMED + 3, "a case names few registers");
    FrameSlot(DISPLACED + index)
}

/// Who runs the case's first instruction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tier {
    Interpreter,
    /// Baseline code, the operands in slots.
    Baseline,
    /// Optimized code in an inlined scope, the operands in slots.
    OptimizedFromSlots,
    /// The same, as many operands as fit in machine registers.
    OptimizedFromRegisters,
    /// The same, each operand it reads that is an immediate a constant of
    /// the code, as a frame node's or a poll's own value may be.
    OptimizedFromConstants,
}

/// What a case's frame starts with.
struct Start {
    receiver: Root,
    current_class: Root,
    kind: Kind,
    /// The frame's own arguments, its first registers.
    arguments: Vec<Root>,
    /// The registers holding a value, the others dead.
    registers: Vec<(u16, Root)>,
    /// The closure a block's frame runs, `kind` being `Block`.
    closure: Option<Root>,
}

impl Start {
    fn argument_count(&self) -> u16 {
        crate::heap::register_number(self.arguments.len())
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// An initializer's part of its class's level, which names no method.
    Level,
    Factory,
    /// A body-less declaration's own code.
    Declaration,
    /// The body of `Start::closure`.
    Block,
}

/// Builds what a case's frame starts with.
type StartOf<'case> = &'case dyn Fn(&mut Subject) -> Start;

/// One instruction, and how what it did is read.
struct Case<'case> {
    name: &'static str,
    /// The instruction, then those the interpreter observes it by.
    instructions: Vec<Instruction>,
    /// The registers the instruction reads, and the header's two if so.
    reads: Vec<u16>,
    result: Option<u16>,
    /// Builds the frame's values, afresh for each run.
    start: StartOf<'case>,
    /// Whether the template exits for the interpreter to run the
    /// instruction again.
    declines: bool,
    /// Whether the frame's recorded guard is dropped first, so that an
    /// own-slot access takes its leaf.
    drops_guard: bool,
    /// Whether the literal table has no range for the body.
    without_literal_rows: bool,
    /// How often the interpreter runs the body first, which fills its
    /// sites, so that machine code finds its callee there.
    interpreted_before: usize,
    /// Whether it does so on another body of the same instructions, which
    /// compiles the callee but leaves the case's site vacant, so that the
    /// leaf decides.
    on_another_body: bool,
    /// Whether the frame's own header holds its current class: the leaf
    /// that decides a send looked up at it finds it there, and no template
    /// may.
    leaf_reads_class: bool,
    /// How often the first run of the instruction in machine code calls the
    /// miss leaf, for a send that is answered, by which the case knows who
    /// decided it.
    misses: Option<u64>,
    /// The instruction a run of the first goes on at: the next, or, for a
    /// mirror send whose row's leaf declines, its failure, at which nothing
    /// is written.
    goes_on_at: u32,
}

impl Default for Case<'_> {
    fn default() -> Self {
        Case {
            name: "",
            instructions: Vec::new(),
            reads: Vec::new(),
            result: None,
            start: &|_| unreachable!("a case builds its frame"),
            declines: false,
            drops_guard: false,
            without_literal_rows: false,
            interpreted_before: 0,
            on_another_body: false,
            leaf_reads_class: false,
            misses: None,
            goes_on_at: 1,
        }
    }
}

fn receiver() -> u16 {
    Heap::receiver_register(0)
}

fn current_class() -> u16 {
    Heap::current_class_register(0)
}

thread_local! {
    /// How many operands of inlined scopes this thread's compiles found in
    /// machine registers.
    static INLINED_REGISTER_OPERANDS: Cell<u64> = const { Cell::new(0) };
}

/// Notes that a template of an inlined scope was handed an operand in a
/// machine register (`BodyAssembler::operand`).
pub(super) fn note_inlined_register_operand() {
    INLINED_REGISTER_OPERANDS.set(INLINED_REGISTER_OPERANDS.get() + 1);
}

/// The module the cases' objects come from.
struct Subject {
    interpreter: Interpreter,
    module: Root,
    /// Whether only the cases that decline are run.
    only_declines: bool,
    /// How many cases ran.
    checked: usize,
    /// The frames below the next run's that its closure's home is one of,
    /// popped once it is done.
    homes: Vec<ActivationReference>,
}

impl Subject {
    fn new() -> Subject {
        let slots: String = (0..300)
            .map(|index| format!("public slot{index} "))
            .collect();
        let source = formatdoc! {"
            class Subject = Value new () (
              public class Plain = Object new (
                |
                  public first ::= 11.
                  public second ::= 22.
                |
              ) ()
              public class Wide = Object new (
                |
                  {slots}
                |
              ) ()
              public class Constant of: anObject = Value new (
                |
                  public held = anObject.
                |
              ) ()
              public class Mixed = Object new () ()
              public class Applying = Object new <: Mixed () ()
              public class Library = Object new () (
                public class Marker = Object new () ()
              )
              public class Declared = Object new <: marker.
              marker = (
                ^Library new Marker
              )
              public class Derived from: anObject = Constant of: anObject () ()
              public class Marked by: anObject = Object new (
                |
                  public mark = anObject.
                |
              ) ()
              public class Marking = Object new <: Marked by: 'mark' () ()
              public class Above = Object new () (
                public none = (
                  ^{{1. 2}}
                )
                public one: first two: second = (
                  ^{{first. second}}
                )
                public a: a b: b c: c d: d e: e f: f = (
                  ^{{a. b. c. d. e. f}}
                )
                public a: a b: b c: c d: d e: e f: f g: g = (
                  ^{{a. b. c. d. e. f. g}}
                )
              )
              public class Below = Above new () (
                public one: first two: second = (
                  ^{{second. first. 0}}
                )
                private hidden: first = (
                  ^{{first. 4}}
                )
              )
              public outward: first = (
                ^{{first. 5}}
              )
              private inward: first = (
                ^{{first. 6}}
              )
              public vector = (
                ^{{31. 32. 33}}
              )
              class Keeping = Object new () (
                public ifTrue: action = (
                  ^action
                )
              )
              public reader = (
                | held ::= 41. |
                ^Keeping new ifTrue: [
                  held:: held + 1.
                ]
              )
              public seven = (
                ^[
                  7
                ]
              )
              public text = (
                ^'text'
              )
              public unshared = (
                ^Plain new
              )
              public warm = (
                ^self
              )
            )
        "};
        let module = ns_syntax::parse(&source).expect("parse");
        let resolved = crate::resolve(
            module,
            source.as_str().into(),
            SourceOrigin::File("test.ns".into()),
        )
        .unwrap_or_else(|_| panic!("the module resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        interpreter.set_jit_enabled(true);
        // A case's body reads registers its frame starts with, which no
        // compiled body does, so the analysis every trace of the stack asks
        // (`bytecode::leftovers`) refuses it: no stress mode traces or
        // stops at a case's safepoints. Nor does one compile it, a body
        // the optimizer refuses for the same reason, patch it, or have the
        // callee of a send leave its machine code, or free that code, as a
        // compaction does between the runs that had it compiled and the one
        // that calls it: a case runs in the code it assembles and ends in it.
        #[cfg(debug_assertions)]
        {
            interpreter.set_stress(StressMode::MoveObjects, false);
            interpreter.set_stress(StressMode::CollectHeap, false);
            interpreter.set_stress(StressMode::CollectNursery, false);
            interpreter.set_stress(StressMode::SuspendFrames, false);
            interpreter.set_stress(StressMode::PauseDebugger, false);
            interpreter.set_stress(StressMode::StepDebugger, false);
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_stress(StressMode::CompactCode, false);
            interpreter.set_stress(StressMode::InterpretCallees, false);
        }
        interpreter.set_stress(StressMode::ForceDeopts, false);
        interpreter.set_stress(StressMode::DiscardOptimized, false);
        interpreter.set_stress(StressMode::ReenterLoops, false);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        // The zone, which the first compile makes; nothing the cases run
        // interpreted compiles after it.
        interpreter.set_stress(StressMode::CompileEarly, true);
        let class = interpreter.load_module(&resolved);
        let module = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        expect_ok(
            interpreter.send(&module, Symbol::intern("warm"), &[]),
            "warm",
        );
        interpreter.set_stress(StressMode::CompileEarly, false);
        Subject {
            interpreter,
            module,
            only_declines: false,
            checked: 0,
            homes: Vec::new(),
        }
    }

    /// What `selector` answers, sent to `receiver`.
    fn send(&mut self, receiver: &Root, selector: &str, arguments: &[Root]) -> Root {
        expect_ok(
            self.interpreter
                .send(receiver, Symbol::intern(selector), arguments),
            selector,
        )
    }

    fn integer(&mut self, integer: i64) -> Root {
        self.interpreter
            .enter(|mutator| mutator.stash(Value::small_integer(integer)))
    }

    /// What the module itself answers to `selector`.
    fn made(&mut self, selector: &str) -> Root {
        let module = self.module();
        self.send(&module, selector, &[])
    }

    fn module(&mut self) -> Root {
        self.interpreter
            .enter(|mutator| mutator.stash(mutator.fetch(&self.module)))
    }

    /// A frame running for `receiver` at the level of `current_class`.
    fn in_level(receiver: Root, current_class: Root, registers: Vec<(u16, Root)>) -> Start {
        Start {
            receiver,
            current_class,
            kind: Kind::Level,
            arguments: Vec::new(),
            registers,
            closure: None,
        }
    }

    /// Runs `case` in every tier, twice on one body, and holds each run to
    /// the interpreter's: a literal's first run fills its row through the
    /// leaf, and its second loads it from the row.
    fn check(&mut self, case: &Case<'_>) {
        if self.only_declines && !case.declines {
            return;
        }
        self.checked += 1;
        let interpreted = self.run_twice(case, Tier::Interpreter);
        for tier in [
            Tier::Baseline,
            Tier::OptimizedFromSlots,
            Tier::OptimizedFromRegisters,
            Tier::OptimizedFromConstants,
        ] {
            assert_eq!(
                self.run_twice(case, tier),
                interpreted,
                "{} in {tier:?}",
                case.name
            );
        }
    }

    /// What `case`'s two runs in `tier` on one body answer.
    fn run_twice(&mut self, case: &Case<'_>, tier: Tier) -> [String; 2] {
        let start = (case.start)(self);
        let code = body_of(&case.instructions, &start);
        self.interpreter
            .set_literal_rows_refused(case.without_literal_rows);
        let before = if case.on_another_body {
            body_of(&case.instructions, &start)
        } else {
            Rc::clone(&code)
        };
        for _ in 0..case.interpreted_before {
            let start = (case.start)(self);
            self.run(case, Tier::Interpreter, &start, &before);
        }
        let missed = |subject: &mut Subject| {
            subject
                .interpreter
                .enter(|mutator| mutator.jit.statistics.miss_leaf_calls)
        };
        let missed_before = missed(self);
        let first = self.run(case, tier, &start, &code);
        if let (Some(misses), true) = (case.misses, tier != Tier::Interpreter) {
            assert_eq!(
                missed(self) - missed_before,
                misses,
                "{} in {tier:?}: who decided the send",
                case.name
            );
        }
        if !case.without_literal_rows && code.body().literal_row(0).is_some() {
            self.interpreter.enter(|mutator| {
                let row = mutator.heap.literal_base(&code).expect("the body's rows");
                assert!(
                    mutator.heap.literal_row(row).is_some(),
                    "{} in {tier:?}: the first run fills the row",
                    case.name
                );
            });
        }
        let start = (case.start)(self);
        [first, self.run(case, tier, &start, &code)]
    }

    /// Runs `case` on `code`, its first instruction in `tier` and the rest
    /// interpreted, and answers what it answered or the error it raised.
    fn run(
        &mut self,
        case: &Case<'_>,
        tier: Tier,
        start: &Start,
        code: &Rc<CompiledCode>,
    ) -> String {
        let depth = self
            .interpreter
            .enter(|mutator| mutator.heap.activation_depth());
        let ran = self.interpreter.enter(|mutator| {
            let activation = push(mutator, start, code);
            if case.drops_guard {
                mutator
                    .heap
                    .activation_record_guard(activation, crate::mixin::DispatchId::NONE);
            }
            if tier == Tier::Interpreter {
                return Ran::GoesOn(activation);
            }
            run_first_in_machine_code(mutator, activation, code, start, case, tier)
        });
        let answered = match ran {
            Ran::Returned(value) => value,
            Ran::GoesOn(activation) => {
                match self
                    .interpreter
                    .run_from_host(HostStart::Run(activation), depth)
                {
                    Ok(answer) => self
                        .interpreter
                        .enter(|mutator| rendered(mutator, mutator.fetch(&answer))),
                    Err(HostSignal::Error(error)) => format!("raised {}", error.message),
                    Err(HostSignal::Return) => panic!("{}: a return left the run", case.name),
                }
            }
        };
        let homes = std::mem::take(&mut self.homes);
        self.interpreter.enter(|mutator| {
            for home in homes.into_iter().rev() {
                mutator.heap.pop_activation(home);
            }
        });
        answered
    }
}

/// How a case's frame goes on after its first instruction.
enum Ran {
    /// Interpreted, from this frame's first instruction.
    GoesOn(ActivationReference),
    /// Not at all: the instruction returned this value.
    Returned(String),
}

/// The frame `start` describes, pushed to run `code`.
fn push<'gc>(
    mutator: &mut Mutator<'gc>,
    start: &Start,
    code: &Rc<CompiledCode>,
) -> ActivationReference {
    let class = mutator
        .fetch(&start.current_class)
        .as_object()
        .expect("a class object");
    let kind = match start.kind {
        Kind::Level => ActivationKind::Initializer(class, InitializerBody::OwnPart),
        Kind::Factory => ActivationKind::Factory(class),
        Kind::Declaration => ActivationKind::Initializer(class, InitializerBody::Full),
        Kind::Block => {
            let closure = start.closure.as_ref().expect("a block's frame runs one");
            ActivationKind::Closure(mutator.fetch(closure).as_object().expect("a closure"))
        }
    };
    let feedback_base = mutator.feedback_base_for(code);
    let header = ActivationHeader {
        receiver: mutator.fetch(&start.receiver),
        current_class: Some(class),
        kind,
        method: None,
        feedback_base,
        code: Rc::clone(code),
        then: Continuation::Deliver,
        counted: true,
    };
    let arguments: Vec<Value<'_>> = start
        .arguments
        .iter()
        .map(|argument| mutator.fetch(argument))
        .collect();
    let Ok(activation) = mutator.heap.push_activation(
        header,
        Arguments::Values(&arguments.as_slice()),
        code.registers_above_header(),
    ) else {
        panic!("the stack has room for one frame");
    };
    for (register, value) in &start.registers {
        let value = mutator.fetch(value);
        mutator
            .heap
            .activation_set_local(activation, *register, value);
    }
    activation
}

/// A word of the frame's header a template of an instruction with operands
/// has no business with, in the receiver's and the current class's places.
const NO_OPERAND: i64 = 0x5EED;

/// How the frame of `code` is laid out whose registers are numbered from
/// `scope` on: as baseline code's, or in an inlined scope as optimized code's,
/// which passes a callee's arguments at its end.
pub(super) fn layout_of(code: &CompiledCode, scope: u16) -> FrameLayout {
    let registers = u32::from(scope) + u32::from(super::sends::window_end(code));
    let layout = FrameLayout::of_registers(registers);
    if scope == 0 {
        return layout;
    }
    let instruction = code.instruction(0);
    let sources = instruction.argument_slots();
    let most_arguments = sources
        .map_or(0, |(_, sources)| {
            crate::heap::register_number(sources.len())
        })
        .max(code.argument_count);
    FrameLayout {
        extent: registers + u32::from(most_arguments),
        passes_at_the_end: true,
        ..layout
    }
}

/// Runs the first instruction of `code` in machine code in the frame
/// `activation`, its operands displaced as `tier` has them. Once it is done
/// the frame is replaced by one that runs the case's other instructions, its
/// registers as the interpreter would have left them; where it declined, the
/// frame is put back, to run the instruction again.
fn run_first_in_machine_code(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &Rc<CompiledCode>,
    start: &Start,
    case: &Case<'_>,
    tier: Tier,
) -> Ran {
    let mut macro_assembler = MacroAssembler::new(Abi::host());
    macro_assembler.set_count_back_edges(false);
    let roles = macro_assembler.roles();
    let mut free: Vec<ns_assembler::Register> = roles
        .allocatable
        .iter()
        .copied()
        .filter(|register| roles.takes_operand(*register))
        .collect();
    assert!(free.len() >= 2, "every convention holds two operands");
    let named: Vec<u16> = case
        .result
        .into_iter()
        .chain(case.reads.iter().copied())
        .collect();
    let mut displaced_to = |register: u16, index: u16| {
        let word = mutator.heap.physical_word(activation, register);
        // An object's address has its three low bits clear.
        let is_immediate = word.trailing_zeros() < 3;
        let is_result = index == 0 && case.result.is_some();
        match tier {
            Tier::OptimizedFromRegisters if !free.is_empty() => Operand::Register(free.remove(0)),
            Tier::OptimizedFromConstants if is_immediate && !is_result => Operand::Constant(word),
            _ => Operand::Slot(slot_of(index)),
        }
    };
    let displaced = Displaced {
        places: named
            .iter()
            .zip(0u16..)
            .map(|(register, index)| (*register, displaced_to(*register, index)))
            .collect(),
    };
    let shift = if tier == Tier::Baseline { 0 } else { SCOPE };

    // The operands' words into their slots, a result's place among them,
    // which starts with a word of its own.
    let physical: Vec<u64> = (0..REGISTERS)
        .map(|index| mutator.heap.physical_word(activation, index))
        .collect();
    let mut words = vec![Word::DEAD_REGISTER_BITS; usize::from(REGISTERS)];
    let argument_count = start.argument_count();
    let header = usize::from(FIRST + argument_count);
    words[..header].copy_from_slice(&physical[..header]);
    let no_operand = mutator
        .heap
        .machine_word_of(Value::small_integer(NO_OPERAND));
    let mut started = Vec::new();
    for (register, index) in named.iter().zip(0u16..) {
        let is_result = index == 0 && case.result.is_some();
        let word = if is_result {
            no_operand
        } else {
            physical[usize::from(*register)]
        };
        words[usize::from(slot_of(index).0)] = word;
        started.push(word);
    }
    if matches!(start.kind, Kind::Block) {
        words[usize::from(Heap::operand_register(argument_count))] = no_operand;
    }
    for argument in &mut words[..usize::from(argument_count)] {
        *argument = no_operand;
    }
    words[usize::from(Heap::receiver_register(argument_count))] = no_operand;
    if !case.leaf_reads_class {
        words[usize::from(Heap::current_class_register(argument_count))] = no_operand;
    }
    if shift > 0 {
        let scope = usize::from(shift);
        let (own, inlined) = words.split_at_mut(scope);
        inlined[..header].copy_from_slice(&own[..header]);
        // The physical frame's own guard and level are another body's.
        let (guard, level) = Heap::own_slot_registers(argument_count);
        for register in [guard, level] {
            own[usize::from(register)] = no_operand;
        }
    }
    for (word, index) in words.iter().zip(0u16..) {
        mutator.heap.set_physical_word(activation, index, *word);
    }

    let literal_base = mutator.heap.literal_base(code);
    assert_eq!(
        literal_base.is_none(),
        case.without_literal_rows || code.body().literal_row(0).is_none(),
        "{}: a literal has a row unless the case refuses it",
        case.name
    );
    let feedback_base = mutator.feedback_base_for(code);
    let settings = CompileSettings {
        counting: false,
        futures_exit: false,
        annotate: false,
        literal_base,
    };
    let body = baseline::compile_displaced(
        code,
        macro_assembler,
        feedback_base,
        literal_base,
        &displaced,
        shift,
        match start.kind {
            Kind::Factory => baseline::BodyRole::Factory,
            Kind::Level | Kind::Declaration => baseline::BodyRole::EnteredOnly,
            Kind::Block => baseline::BodyRole::Block,
        },
    )
    .unwrap_or_else(|_| panic!("{}: the instruction assembles", case.name));
    let offset = body.map.starts()[0];
    let Ok(index) = install_body(
        &mut mutator.jit,
        code,
        None,
        feedback_base,
        body,
        settings,
        None,
    ) else {
        panic!("{}: the zone has room for one instruction", case.name);
    };
    mutator.jit.stand_calls_in_scope(index, shift);
    let layout = layout_of(code, shift);
    let extent = layout.extent;
    mutator.jit.bodies[index as usize].layout = layout;
    let entry = ns_memory::CodeOffset(mutator.jit.bodies[index as usize].start + offset);
    let register_base = mutator.heap.activation_register_base(activation);
    let end = Heap::register_base_position(register_base).register(extent);
    let resumption = enter_machine_code(
        mutator,
        activation,
        register_base,
        FrameEntry::of_baseline(entry, end),
    );

    let program_counter = match resumption {
        Resumption::Returned { value } => {
            assert!(!case.declines, "{}: the instruction declines", case.name);
            // The return took the count back, which the pop takes too.
            mutator.heap.adjust_counted_depth(1);
            mutator.heap.pop_returned();
            let value = mutator.heap.machine_value(value);
            return Ran::Returned(rendered(mutator, value));
        }
        Resumption::Interpreted {
            activation: innermost,
            program_counter,
        } => {
            assert!(innermost.same(activation), "{}: one frame", case.name);
            program_counter
        }
        Resumption::Safepoint { .. }
        | Resumption::Pushed { .. }
        | Resumption::AtARow { .. }
        | Resumption::Unwinds
        | Resumption::ReturnedToSend { .. } => {
            panic!("{}: nothing polls or calls", case.name)
        }
    };
    assert_eq!(
        program_counter,
        if case.declines { 0 } else { case.goes_on_at },
        "{} in {tier:?}: declined at 0, done at another",
        case.name
    );
    if let Instruction::NonLocalReturn { .. } = case.instructions[0] {
        let handed = [0, 1].map(|index| {
            let value = mutator.heap.machine_leaf_operand(index);
            mutator.heap.machine_word_of(value)
        });
        assert_eq!(
            handed.as_slice(),
            started,
            "{} in {tier:?}: the closure and the value, handed to the cut",
            case.name
        );
    }
    // Each operand's place as machine code left it: one read is unchanged,
    // and so is a result's after a decline. The body a call ran keeps no
    // machine register, so that only a refused call leaves one as it was
    // -- no code reads a register after a call returned.
    let sends = case.instructions[0].feedback_site().is_some()
        || matches!(case.instructions[0], Instruction::ResolveFuture { .. });
    let called = !case.declines && sends;
    let left: Vec<u64> = displaced
        .places
        .iter()
        .map(|(_, operand)| match operand {
            Operand::Constant(word) => *word,
            Operand::Slot(slot) => mutator.heap.physical_word(activation, slot.0),
            Operand::Register(register) => {
                mutator.jit.block.get(SavedRegisters::word_of(register.0))
            }
        })
        .collect();
    let has_result = case.result.is_some() && !case.declines && case.goes_on_at == 1;
    let written = usize::from(has_result);
    for (((_, operand), left), started) in displaced
        .places
        .iter()
        .zip(&left)
        .zip(&started)
        .skip(written)
    {
        assert!(
            left == started || (called && matches!(operand, Operand::Register(_))),
            "{} in {tier:?}: {operand:?}, which it reads, is as it was",
            case.name
        );
    }
    for (word, index) in words.iter().zip(0u16..).skip(header) {
        // The scope's own header holds the guard an own-slot access records.
        let in_a_header = (SCOPE..SCOPE + FIRST + argument_count).contains(&index);
        let is_a_place = (DISPLACED..SCOPE).contains(&index);
        assert!(
            in_a_header || is_a_place || mutator.heap.physical_word(activation, index) == *word,
            "{} in {tier:?}: register {index} is written, which is no operand's",
            case.name
        );
    }
    for (word, index) in physical.iter().zip(0u16..) {
        mutator.heap.set_physical_word(activation, index, *word);
    }
    if case.declines {
        return Ran::GoesOn(activation);
    }
    // A run starts at its frame's first instruction.
    mutator.heap.pop_activation(activation);
    let observed = &case.instructions[case.goes_on_at as usize..];
    let observing = push(mutator, start, &body_of(observed, start));
    if let Some(result) = case.result.filter(|_| has_result) {
        mutator.heap.set_physical_word(observing, result, left[0]);
    }
    Ran::GoesOn(observing)
}

/// The body of `instructions`, as `start`'s kind of code.
fn body_of(instructions: &[Instruction], start: &Start) -> Rc<CompiledCode> {
    let kind = match start.kind {
        Kind::Block => CodeKind::Block,
        Kind::Level | Kind::Factory | Kind::Declaration => CodeKind::Initializer,
    };
    let code = body_of_kind(kind, instructions, start.argument_count());
    if matches!(start.kind, Kind::Declaration) {
        code.mark_declaration_code();
    }
    code
}

/// The body of `instructions`, of `kind` and `argument_count` arguments.
fn body_of_kind(
    kind: CodeKind,
    instructions: &[Instruction],
    argument_count: u16,
) -> Rc<CompiledCode> {
    Rc::new(CompiledCode::new(
        kind,
        instructions.to_vec(),
        argument_count,
        PLACED + NAMED,
        0,
        Vec::new(),
        ns_syntax::Span::new(0, 0),
    ))
}

/// `value` as a case compares it: an `Array` by its elements, any other by
/// its description, an object under construction as one.
fn rendered<'gc>(mutator: &Mutator<'gc>, value: Value<'gc>) -> String {
    match value.kind() {
        ValueKind::Object(array) if mutator.heap.array_element_count(array).is_some() => {
            let elements: Vec<String> = mutator
                .heap
                .array_elements(array)
                .into_iter()
                .flatten()
                .map(|element| rendered(mutator, element))
                .collect();
            format!("[{}]", elements.join(" "))
        }
        _ => {
            let unfinished = value
                .as_object()
                .is_some_and(|object| mutator.heap.object_under_construction(object));
            let state = if unfinished {
                " under construction"
            } else {
                ""
            };
            format!("{}{state}", mutator.heap.describe(value))
        }
    }
}

fn expect_ok(result: crate::interpreter::HostResult, what: &str) -> Root {
    match result {
        Ok(value) => value,
        Err(HostSignal::Error(error)) => panic!("{what}: {}", error.message),
        Err(HostSignal::Return) => panic!("{what}: a return left the run"),
    }
}

/// The registers the cases name.
const FIRST_LOCAL: u16 = FIRST;
const SECOND_LOCAL: u16 = FIRST + 1;
const THIRD_LOCAL: u16 = FIRST + 2;
const FOURTH_LOCAL: u16 = FIRST + 3;
const FIFTH_LOCAL: u16 = FIRST + 4;

fn returns(register: u16) -> Instruction {
    Instruction::Return { register }
}

/// Every case of the instructions whose templates take operands.
fn check_every_case(subject: &mut Subject) {
    literals(subject);
    vectors(subject);
    enclosing_objects(subject);
    own_slots(subject);
    instances(subject);
    clauses(subject);
    returns_of_a_value(subject);
    public_sends(subject);
    sends_to_the_mirror(subject);
    lexical_sends(subject);
    super_sends(subject);
    initializers(subject);
    inlined_mirror_sends(subject);
    outer_locals(subject);
    non_local_returns(subject);
    // Last: once a future was made, a row's leaf that declines leaves the
    // send to the interpreter.
    futures(subject);
}

/// A frame of the module's own method whose registers hold small integers.
fn plain(subject: &mut Subject) -> Start {
    let (receiver, class) = (subject.made("Plain"), subject.made("Plain"));
    let registers = [
        FIRST_LOCAL,
        SECOND_LOCAL,
        THIRD_LOCAL,
        FOURTH_LOCAL,
        FIFTH_LOCAL,
    ]
    .iter()
    .zip(1i64..)
    .map(|(register, integer)| (*register, subject.integer(integer)))
    .collect();
    Subject::in_level(receiver, class, registers)
}

fn literals(subject: &mut Subject) {
    for (name, literal, without_literal_rows) in [
        ("a string's literal", Literal::String("abc".into()), false),
        (
            "a string's literal without a row",
            Literal::String("abc".into()),
            true,
        ),
        ("a boxed float's literal", Literal::Float(1e300), false),
    ] {
        subject.check(&Case {
            name,
            instructions: vec![
                Instruction::LoadLiteral {
                    destination: FIRST_LOCAL,
                    literal,
                },
                returns(FIRST_LOCAL),
            ],
            result: Some(FIRST_LOCAL),
            start: &plain,
            without_literal_rows,
            ..Case::default()
        });
    }
}

fn vectors(subject: &mut Subject) {
    for size in [0, 3, 300] {
        subject.check(&Case {
            name: "MakeVector",
            instructions: vec![
                Instruction::MakeVector {
                    destination: FIRST_LOCAL,
                    size,
                },
                returns(FIRST_LOCAL),
            ],
            result: Some(FIRST_LOCAL),
            start: &plain,
            ..Case::default()
        });
    }
    for elements in [
        vec![],
        vec![SECOND_LOCAL],
        vec![
            FIRST_LOCAL,
            SECOND_LOCAL,
            THIRD_LOCAL,
            FOURTH_LOCAL,
            FIFTH_LOCAL,
        ],
    ] {
        subject.check(&Case {
            name: "MakeArray",
            instructions: vec![
                Instruction::MakeArray {
                    destination: FIFTH_LOCAL + 1,
                    element_registers: elements.clone(),
                },
                returns(FIFTH_LOCAL + 1),
            ],
            reads: elements,
            result: Some(FIFTH_LOCAL + 1),
            start: &plain,
            ..Case::default()
        });
    }
    let with_a_vector = |subject: &mut Subject| {
        let mut start = plain(subject);
        start.registers[0].1 = subject.made("vector");
        start
    };
    for (name, index, declines) in [
        ("LoadVector", 1, false),
        ("LoadVector past the vector's end", 9, true),
    ] {
        subject.check(&Case {
            name,
            instructions: vec![
                Instruction::LoadVector {
                    destination: SECOND_LOCAL,
                    vector: FIRST_LOCAL,
                    index,
                },
                returns(SECOND_LOCAL),
            ],
            reads: vec![FIRST_LOCAL],
            result: Some(SECOND_LOCAL),
            start: &with_a_vector,
            declines,
            ..Case::default()
        });
        subject.check(&Case {
            name: "StoreVector",
            instructions: vec![
                Instruction::StoreVector {
                    vector: FIRST_LOCAL,
                    index,
                    source: THIRD_LOCAL,
                },
                returns(FIRST_LOCAL),
            ],
            reads: vec![FIRST_LOCAL, THIRD_LOCAL],
            start: &with_a_vector,
            declines,
            ..Case::default()
        });
    }
    subject.check(&Case {
        name: "LoadVector of no vector",
        instructions: vec![
            Instruction::LoadVector {
                destination: SECOND_LOCAL,
                vector: FIRST_LOCAL,
                index: 0,
            },
            returns(SECOND_LOCAL),
        ],
        reads: vec![FIRST_LOCAL],
        result: Some(SECOND_LOCAL),
        start: &plain,
        declines: true,
        ..Case::default()
    });
}

fn enclosing_objects(subject: &mut Subject) {
    let in_a_method = |subject: &mut Subject| {
        let class = subject.made("Plain");
        let receiver = subject.send(&class, "new", &[]);
        Subject::in_level(receiver, class, Vec::new())
    };
    let in_a_declaration = |subject: &mut Subject| {
        let class = subject.made("Declared");
        let receiver = subject.send(&class, "new", &[]);
        Start {
            kind: Kind::Declaration,
            ..Subject::in_level(receiver, class, Vec::new())
        }
    };
    for depth in 0..3 {
        for (name, start) in [
            ("LoadEnclosingObject", &in_a_method as StartOf<'_>),
            (
                "LoadEnclosingObject in a declaration's own code",
                &in_a_declaration,
            ),
        ] {
            subject.check(&Case {
                name,
                instructions: vec![
                    Instruction::LoadEnclosingObject {
                        destination: FIRST_LOCAL,
                        depth,
                    },
                    returns(FIRST_LOCAL),
                ],
                reads: vec![receiver(), current_class()],
                result: Some(FIRST_LOCAL),
                start,
                ..Case::default()
            });
        }
    }
}

fn own_slots(subject: &mut Subject) {
    let with_its_level = |subject: &mut Subject| {
        let class = subject.made("Plain");
        let receiver = subject.send(&class, "new", &[]);
        let registers = vec![
            (FIRST_LOCAL, subject.integer(5)),
            (SECOND_LOCAL, subject.integer(6)),
        ];
        Subject::in_level(receiver, class, registers)
    };
    let without_its_level = |subject: &mut Subject| {
        let class = subject.made("Plain");
        let receiver = subject.module();
        let registers = vec![
            (FIRST_LOCAL, subject.integer(5)),
            (SECOND_LOCAL, subject.integer(6)),
        ];
        Subject::in_level(receiver, class, registers)
    };
    let starts: [(StartOf<'_>, bool, bool); 3] = [
        (&with_its_level, false, false),
        (&with_its_level, true, false),
        (&without_its_level, false, true),
    ];
    for (start, drops_guard, declines) in starts {
        let case = |name, first, result, reads| Case {
            name,
            instructions: first,
            reads,
            result,
            start,
            declines,
            drops_guard,
            ..Case::default()
        };
        subject.check(&case(
            "LoadOwnSlot",
            vec![
                Instruction::LoadOwnSlot {
                    destination: SECOND_LOCAL,
                    own_index: 1,
                },
                returns(SECOND_LOCAL),
            ],
            Some(SECOND_LOCAL),
            vec![receiver()],
        ));
        subject.check(&case(
            "ReturnSlotIfFilled",
            vec![
                Instruction::ReturnSlotIfFilled { own_index: 1 },
                returns(SECOND_LOCAL),
            ],
            None,
            vec![receiver()],
        ));
        let read_back = Instruction::LoadOwnSlot {
            destination: SECOND_LOCAL,
            own_index: 1,
        };
        for initialize in [
            Instruction::InitializeSlot {
                source: FIRST_LOCAL,
                own_index: 1,
            },
            Instruction::InitializeSlotProvisionally {
                source: FIRST_LOCAL,
                own_index: 1,
            },
        ] {
            subject.check(&case(
                "InitializeSlot",
                vec![initialize, read_back.clone(), returns(SECOND_LOCAL)],
                None,
                vec![receiver(), FIRST_LOCAL],
            ));
        }
    }
    // §3.1.1: a value's slot, whose store its class checks.
    let in_a_value = |held: &'static str| {
        move |subject: &mut Subject| {
            let class = subject.made("Constant");
            let five = subject.integer(5);
            let receiver = subject.send(&class, "of:", &[five]);
            let held = subject.made(held);
            Subject::in_level(receiver, class, vec![(FIRST_LOCAL, held)])
        }
    };
    let (of_a_value, of_no_value) = (in_a_value("text"), in_a_value("unshared"));
    for (start, declines) in [(&of_a_value as StartOf<'_>, false), (&of_no_value, true)] {
        subject.check(&Case {
            name: "InitializeSlot of a value",
            instructions: vec![
                Instruction::InitializeSlot {
                    source: FIRST_LOCAL,
                    own_index: 0,
                },
                Instruction::LoadOwnSlot {
                    destination: SECOND_LOCAL,
                    own_index: 0,
                },
                returns(SECOND_LOCAL),
            ],
            reads: vec![receiver(), FIRST_LOCAL],
            start,
            declines,
            ..Case::default()
        });
    }
}

fn instances(subject: &mut Subject) {
    let factory_of = |class: &'static str| {
        move |subject: &mut Subject| {
            let class_object = subject.made(class);
            Start {
                kind: Kind::Factory,
                ..Subject::in_level(class_object, subject.made(class), Vec::new())
            }
        }
    };
    let (plain_class, wide, constant) = (
        factory_of("Plain"),
        factory_of("Wide"),
        factory_of("Constant"),
    );
    let no_class = |subject: &mut Subject| Start {
        receiver: subject.integer(4),
        ..factory_of("Plain")(subject)
    };
    let starts: [(StartOf<'_>, bool); 4] = [
        (&plain_class, false),
        (&wide, false),
        (&constant, false),
        (&no_class, true),
    ];
    for (start, declines) in starts {
        subject.check(&Case {
            name: "AllocateInstance",
            instructions: vec![
                Instruction::AllocateInstance {
                    destination: FIRST_LOCAL,
                },
                returns(FIRST_LOCAL),
            ],
            reads: vec![receiver()],
            result: Some(FIRST_LOCAL),
            start,
            declines,
            ..Case::default()
        });
    }
    let with_an_instance = |subject: &mut Subject| {
        let class = subject.made("Constant");
        let instance = subject.interpreter.enter(|mutator| {
            let receiver = mutator.fetch(&class);
            let Ok(instance) = mutator.allocate_instance(receiver) else {
                panic!("the class is instantiated");
            };
            mutator.stash(instance)
        });
        let receiver = subject.module();
        Subject::in_level(receiver, class, vec![(FIRST_LOCAL, instance)])
    };
    subject.check(&Case {
        name: "CompleteInstance",
        instructions: vec![
            Instruction::CompleteInstance {
                instance: FIRST_LOCAL,
            },
            returns(FIRST_LOCAL),
        ],
        reads: vec![FIRST_LOCAL],
        start: &with_an_instance,
        ..Case::default()
    });
}

fn clauses(subject: &mut Subject) {
    let start = |subject: &mut Subject| {
        let class = subject.made("Applying");
        let receiver = subject.send(&class, "new", &[]);
        let registers = vec![(FIRST_LOCAL, subject.integer(5))];
        Subject::in_level(receiver, class, registers)
    };
    for (selector, declines) in [("new", false), ("other", true)] {
        subject.check(&Case {
            name: "CheckAppliedClause",
            instructions: vec![
                Instruction::CheckAppliedClause {
                    steps: 1,
                    selector: Symbol::intern(selector),
                },
                returns(FIRST_LOCAL),
            ],
            reads: vec![current_class()],
            start: &start,
            declines,
            ..Case::default()
        });
    }
}

fn returns_of_a_value(subject: &mut Subject) {
    for (name, instruction) in [
        ("Return", returns(FIRST_LOCAL)),
        (
            "ImplicitReturn",
            Instruction::ImplicitReturn {
                register: FIRST_LOCAL,
            },
        ),
    ] {
        subject.check(&Case {
            name,
            instructions: vec![instruction],
            reads: vec![FIRST_LOCAL],
            start: &plain,
            ..Case::default()
        });
    }
}

/// The register a case's call answers into.
const ANSWER: u16 = FIRST + 7;
/// How often the interpreter runs a body whose callee is to have machine
/// code: its second entry compiles it.
const UNTIL_COMPILED: usize = 3;

/// A frame of `Below`'s own code for an instance of it, which its first
/// register holds too; the six after it hold small integers.
fn below(subject: &mut Subject) -> Start {
    let class = subject.made("Below");
    let receiver = subject.send(&class, "new", &[]);
    let mut registers = vec![(FIRST, subject.send(&class, "new", &[]))];
    for register in 1..7 {
        registers.push((FIRST + register, subject.integer(i64::from(register))));
    }
    Subject::in_level(receiver, class, registers)
}

/// Checks the send `instruction`, which reads `reads`, twice: its callee
/// found through the site's cell, with no word of the frame's header the
/// send's to read, and decided by the miss leaf, which finds the current
/// class there.
fn check_send(subject: &mut Subject, name: &'static str, instruction: &Instruction, reads: &[u16]) {
    for on_another_body in [false, true] {
        subject.check(&Case {
            name,
            instructions: vec![instruction.clone(), returns(ANSWER)],
            reads: reads.to_vec(),
            result: Some(ANSWER),
            start: &below,
            interpreted_before: UNTIL_COMPILED,
            on_another_body,
            leaf_reads_class: on_another_body,
            misses: Some(u64::from(on_another_body)),
            ..Case::default()
        });
    }
}

/// Checks a send that nothing understands: the call is refused, and the
/// interpreter raises the error.
fn check_refused(
    subject: &mut Subject,
    name: &'static str,
    instruction: &Instruction,
    reads: &[u16],
) {
    // The handler has no machine code, and would run above the caller.
    let _leaving = super::inlining_tests::UncompiledCalleesLeave::at_each_call();
    subject.check(&Case {
        name,
        instructions: vec![instruction.clone(), returns(ANSWER)],
        reads: reads.to_vec(),
        result: Some(ANSWER),
        start: &below,
        declines: true,
        leaf_reads_class: true,
        ..Case::default()
    });
}

fn public_sends(subject: &mut Subject) {
    let send = |selector: &str, arguments: &[u16]| Instruction::SendPublic {
        selector: Symbol::intern(selector),
        receiver_register: FIRST,
        argument_base: PLACED,
        argument_sources: arguments.iter().map(|index| FIRST + index).collect(),
        destination: ANSWER,
        call_site: crate::bytecode::CallSite { number: 0 },
    };
    let every: Vec<u16> = (FIRST..ANSWER).collect();
    for (selector, arguments) in [
        ("none", &[][..]),
        ("one:two:", &[2, 1]),
        ("a:b:c:d:e:f:", &[1, 2, 3, 4, 5, 6]),
        // More than the placement registers hold.
        ("a:b:c:d:e:f:g:", &[1, 2, 3, 4, 5, 6, 1]),
    ] {
        let reads = &every[..=arguments.len().min(6)];
        check_send(subject, "SendPublic", &send(selector, arguments), reads);
    }
    for (selector, arguments) in [
        ("nobody", &[][..]),
        ("nobody:", &[1]),
        ("v:w:x:y:z:q:", &[1, 2, 3, 4, 5, 6]),
        ("u:v:w:x:y:z:q:", &[1, 2, 3, 4, 5, 6, 1]),
    ] {
        let reads = &every[..=arguments.len().min(6)];
        check_refused(
            subject,
            "SendPublic of what nobody understands",
            &send(selector, arguments),
            reads,
        );
    }
    // A row's stub, whose leaf takes what the inlined allocation does not.
    let of_an_array_class = |subject: &mut Subject| {
        let mut start = below(subject);
        start.registers[0].1 = subject.interpreter.enter(|mutator| {
            let class = mutator.builtin_class(crate::types::BuiltinClass::Array);
            mutator.stash(Value::object(class))
        });
        start.registers[1].1 = subject.integer(254);
        start
    };
    subject.check(&Case {
        name: "SendPublic of a row",
        instructions: vec![send("new:", &[1]), returns(ANSWER)],
        reads: vec![FIRST, FIRST + 1],
        result: Some(ANSWER),
        start: &of_an_array_class,
        interpreted_before: UNTIL_COMPILED,
        misses: Some(0),
        ..Case::default()
    });
    // A setter past the fields that have a stub: the leaf stub's leaf runs
    // it from the site's own cell or, after a miss, decides the send again.
    let of_a_wide = |subject: &mut Subject| {
        let mut start = below(subject);
        let class = subject.made("Wide");
        start.registers[0].1 = subject.send(&class, "new", &[]);
        start
    };
    for on_another_body in [false, true] {
        subject.check(&Case {
            name: "SendPublic of an accessor past the stubs",
            instructions: vec![send("slot299:", &[1]), returns(ANSWER)],
            reads: vec![FIRST, FIRST + 1],
            result: Some(ANSWER),
            start: &of_a_wide,
            interpreted_before: UNTIL_COMPILED,
            on_another_body,
            misses: Some(u64::from(on_another_body)),
            ..Case::default()
        });
    }
}

/// The sends of a row to the mirror, which the leaf stub's leaf decides
/// (`inline_cache::act_at`): it runs one, and declines `Array new:`'s, whose
/// leaf would record a decline of the inlined allocation at the send of
/// whichever activation is innermost.
fn sends_to_the_mirror(subject: &mut Subject) {
    let of_the_mirror = |subject: &mut Subject| {
        let mut start = below(subject);
        let (mirror, class) = subject.interpreter.enter(|mutator| {
            let class = mutator.builtin_class(crate::types::BuiltinClass::Array);
            (
                mutator.stash(mutator.vm_mirror()),
                mutator.stash(Value::object(class)),
            )
        });
        start.registers[0].1 = mirror;
        start.registers[1].1 = class;
        start
    };
    for (selector, arguments, declines) in [
        ("integer:floorDivide:ifFail:", [5, 2, 3], false),
        ("arrayClass:new:ifFail:", [1, 2, 3], true),
    ] {
        subject.check(&Case {
            name: "SendPublic of a row to the mirror",
            instructions: vec![
                Instruction::SendPublic {
                    selector: Symbol::intern(selector),
                    receiver_register: FIRST,
                    argument_base: PLACED,
                    argument_sources: arguments.iter().map(|index| FIRST + index).collect(),
                    destination: ANSWER,
                    call_site: crate::bytecode::CallSite { number: 0 },
                },
                returns(ANSWER),
            ],
            reads: std::iter::once(0)
                .chain(arguments)
                .map(|index| FIRST + index)
                .collect(),
            result: Some(ANSWER),
            start: &of_the_mirror,
            declines,
            interpreted_before: UNTIL_COMPILED,
            ..Case::default()
        });
    }
}

/// A `SendMirror` of the row `selector` names, of the registers from `FIRST`
/// on numbered by `mirror`, `subject` and `arguments`; the second
/// instruction answers its value, the third its failure's.
fn mirror_send(selector: &str, mirror: u16, subject: u16, arguments: &[u16]) -> Vec<Instruction> {
    let send = Instruction::SendMirror {
        primitive: crate::builtins::primitive::mirror_primitive_named(selector)
            .expect("a row of the mirror"),
        mirror_register: FIRST + mirror,
        subject_register: FIRST + subject,
        argument_base: PLACED,
        argument_sources: arguments.iter().map(|index| FIRST + index).collect(),
        destination: ANSWER,
        failure: 2,
    };
    vec![send, returns(ANSWER), returns(FIRST + 6)]
}

/// The mirror sends with their failure inline: answered, declined by the
/// row's leaf, which goes on at the failure, and left to the interpreter,
/// their arguments where they lie and placed in the send's slots.
fn inlined_mirror_sends(subject: &mut Subject) {
    let start = |subject: &mut Subject| {
        let mut start = below(subject);
        start.registers[0].1 = subject
            .interpreter
            .enter(|mutator| mutator.stash(mutator.vm_mirror()));
        start.registers[3].1 = subject.interpreter.enter(|mutator| {
            let class = mutator.builtin_class(crate::types::BuiltinClass::Array);
            mutator.stash(Value::object(class))
        });
        start.registers[4].1 = subject.integer(254);
        start.registers[5].1 = subject.made("text");
        start
    };
    // The registers hold: 0 the mirror, 1 and 2 themselves, 3 the class
    // Array, 4 the size 254 and 5 a string.
    let (floor_divide, copy) = ("integer:floorDivide:ifFail:", "string:copyFrom:to:ifFail:");
    for (name, selector, [mirror, receiver], arguments, goes_on_at, declines) in [
        (
            "no argument",
            "objectClass:ifFail:",
            [0, 5],
            &[][..],
            1,
            false,
        ),
        ("one argument", floor_divide, [0, 4], &[2], 1, false),
        ("arguments in order", copy, [0, 5], &[1, 2], 1, false),
        ("arguments out of order", copy, [0, 5], &[2, 1], 1, false),
        ("an argument twice", copy, [0, 5], &[2, 2], 1, false),
        (
            "an allocation past the inlined one",
            "arrayClass:new:ifFail:",
            [0, 3],
            &[4],
            1,
            false,
        ),
        ("a row that declines", floor_divide, [0, 5], &[2], 2, false),
        ("a row that raises", floor_divide, [0, 4], &[5], 1, true),
        ("no mirror", floor_divide, [1, 4], &[2], 1, true),
    ] {
        let mut reads = vec![FIRST + mirror, FIRST + receiver];
        for argument in arguments {
            if !reads.contains(&(FIRST + argument)) {
                reads.push(FIRST + argument);
            }
        }
        subject.check(&Case {
            name,
            instructions: mirror_send(selector, mirror, receiver, arguments),
            reads,
            result: Some(ANSWER),
            start: &start,
            declines,
            goes_on_at,
            ..Case::default()
        });
    }
}

/// The frame of a block that runs the closure `closure`, whose registers
/// hold small integers.
fn in_the_block(subject: &mut Subject, closure: Root) -> Start {
    Start {
        kind: Kind::Block,
        closure: Some(closure),
        ..plain(subject)
    }
}

/// A closure whose home, still running, is a frame below the case's own.
fn closure_of_a_running_home(subject: &mut Subject) -> Root {
    let home = plain(subject);
    let (home, closure) = subject.interpreter.enter(|mutator| {
        let activation = push(mutator, &home, &body_of(&[returns(FIRST_LOCAL)], &home));
        let frame = mutator.heap.reify(activation);
        let class = mutator.builtin_class(crate::types::BuiltinClass::Closure);
        let closure = mutator.heap.allocate_closure(
            class,
            crate::heap::NewClosure {
                code: body_of_kind(CodeKind::Block, &[returns(FIRST_LOCAL)], 0),
                captured_frame: frame,
                copied: Vec::new(),
                feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
            },
        );
        (activation, mutator.stash(Value::object(closure)))
    });
    subject.homes.push(home);
    closure
}

/// The closure of a block made in a block's frame, both frames still
/// running and the inner one's closure capturing the outer's, whose own
/// captured a method's: how the reference lowering nests every block.
fn closure_two_out(subject: &mut Subject) -> Root {
    let outer = closure_of_a_running_home(subject);
    let start = in_the_block(subject, outer);
    let (frame, closure) = subject.interpreter.enter(|mutator| {
        let activation = push(mutator, &start, &body_of(&[returns(FIRST_LOCAL)], &start));
        let frame = mutator.heap.reify(activation);
        let class = mutator.builtin_class(crate::types::BuiltinClass::Closure);
        let closure = mutator.heap.allocate_closure(
            class,
            crate::heap::NewClosure {
                code: body_of_kind(CodeKind::Block, &[returns(FIRST_LOCAL)], 0),
                captured_frame: frame,
                copied: Vec::new(),
                feedback_base: crate::interpreter::FeedbackBase::NOT_ASSIGNED,
            },
        );
        (activation, mutator.stash(Value::object(closure)))
    });
    subject.homes.push(frame);
    closure
}

/// A variable of the frame a block's closure captured: one that runs, one
/// that returned, and one two closures out. The home's register is the
/// instruction's to name; the closure and the frame's own register are the
/// template's operands.
fn outer_locals(subject: &mut Subject) {
    let running = |subject: &mut Subject| {
        let closure = closure_of_a_running_home(subject);
        in_the_block(subject, closure)
    };
    let returned = |subject: &mut Subject| {
        let closure = subject.made("reader");
        in_the_block(subject, closure)
    };
    let two_out = |subject: &mut Subject| {
        let closure = closure_two_out(subject);
        in_the_block(subject, closure)
    };
    // The register of the home the module's own block reads.
    let reader = subject.made("reader");
    let of_returned = subject.interpreter.enter(|mutator| {
        let closure = mutator.fetch(&reader).as_object().expect("a closure");
        let code = mutator.heap.closure_code(closure).expect("its body");
        (0..code.instruction_count())
            .find_map(|index| match code.instruction(index) {
                Instruction::LoadOuterLocal { depth, index, .. } => Some((depth, index)),
                _ => None,
            })
            .expect("the block reads its home's variable")
    });
    assert_eq!(of_returned.0, 1);
    for (name, start, (depth, index)) in [
        (
            "an outer local of a running frame",
            &running as StartOf<'_>,
            (1, THIRD_LOCAL),
        ),
        ("an outer local of a returned frame", &returned, of_returned),
        (
            "an outer local two closures out",
            &two_out,
            (2, THIRD_LOCAL),
        ),
    ] {
        let load = |destination| Instruction::LoadOuterLocal {
            destination,
            depth,
            index,
        };
        let closure = Heap::operand_register(0);
        subject.check(&Case {
            name,
            instructions: vec![load(SECOND_LOCAL), returns(SECOND_LOCAL)],
            reads: vec![closure],
            result: Some(SECOND_LOCAL),
            start,
            ..Case::default()
        });
        subject.check(&Case {
            name,
            instructions: vec![
                Instruction::StoreOuterLocal {
                    source: FIFTH_LOCAL,
                    depth,
                    index,
                },
                load(SECOND_LOCAL),
                returns(SECOND_LOCAL),
            ],
            reads: vec![closure, FIFTH_LOCAL],
            start,
            ..Case::default()
        });
    }
}

/// A `^` in a block whose frame the run loop entered machine code at, whose
/// return the interpreter raises: the cut was handed the closure and the
/// value (`run_first_in_machine_code`), and changed nothing.
fn non_local_returns(subject: &mut Subject) {
    let start = |subject: &mut Subject| {
        let closure = subject.made("reader");
        in_the_block(subject, closure)
    };
    subject.check(&Case {
        name: "NonLocalReturn",
        instructions: vec![Instruction::NonLocalReturn {
            register: SECOND_LOCAL,
        }],
        reads: vec![Heap::operand_register(0), SECOND_LOCAL],
        start: &start,
        declines: true,
        ..Case::default()
    });
}

/// `MakeFuture`, observed by resolving what it made.
fn make_future(closure: u16) -> Vec<Instruction> {
    vec![
        Instruction::MakeFuture {
            destination: SECOND_LOCAL,
            closure,
        },
        Instruction::ResolveFuture {
            destination: THIRD_LOCAL,
            source: SECOND_LOCAL,
        },
        returns(THIRD_LOCAL),
    ]
}

/// A frame whose first register holds the closure the module answers to
/// `seven`.
fn with_a_closure(subject: &mut Subject) -> Start {
    let mut start = plain(subject);
    start.registers[0].1 = subject.made("seven");
    start
}

fn futures(subject: &mut Subject) {
    for (name, closure, declines) in [
        ("MakeFuture", FIRST_LOCAL, false),
        ("MakeFuture of no closure", FOURTH_LOCAL, true),
    ] {
        subject.check(&Case {
            name,
            instructions: make_future(closure),
            reads: vec![closure],
            result: Some(SECOND_LOCAL),
            start: &with_a_closure,
            declines,
            ..Case::default()
        });
    }
    let with_a_future = |resolved: bool| {
        move |subject: &mut Subject| {
            use crate::interpreter::future::{COMPUTATION_FIELD, RESOLVED, STATE_FIELD};
            let mut start = plain(subject);
            let closure = subject.made("seven");
            let future = subject.interpreter.enter(|mutator| {
                let closure = mutator.fetch(&closure).as_object().expect("a closure");
                let future = mutator.new_future(closure);
                if resolved {
                    for (field, value) in [(COMPUTATION_FIELD, 7), (STATE_FIELD, RESOLVED)] {
                        let value = Value::small_integer(value);
                        assert!(mutator.heap.instance_set_field(future, field, value));
                    }
                }
                mutator.stash(Value::object(future))
            });
            start.registers[0].1 = future;
            start
        }
    };
    let (unresolved, resolved) = (with_a_future(false), with_a_future(true));
    for (name, start) in [
        ("ResolveFuture of no future", &plain as StartOf<'_>),
        ("ResolveFuture of a resolved one", &resolved),
        ("ResolveFuture that forces one", &unresolved),
    ] {
        subject.check(&Case {
            name,
            instructions: vec![
                Instruction::ResolveFuture {
                    destination: SECOND_LOCAL,
                    source: FIRST_LOCAL,
                },
                returns(SECOND_LOCAL),
            ],
            reads: vec![FIRST_LOCAL],
            result: Some(SECOND_LOCAL),
            start,
            interpreted_before: UNTIL_COMPILED,
            ..Case::default()
        });
    }
    // A decline is seen through by the interpreter from now on.
    let (mirror_send, start) = (
        mirror_send("integer:floorDivide:ifFail:", 0, 5, &[2]),
        |subject: &mut Subject| {
            subject
                .interpreter
                .enter(|mutator| mutator.note_futures_made());
            let mut start = below(subject);
            start.registers[0].1 = subject
                .interpreter
                .enter(|mutator| mutator.stash(mutator.vm_mirror()));
            start.registers[5].1 = subject.made("vector");
            start
        },
    );
    subject.check(&Case {
        name: "a row that declines once a future was made",
        instructions: mirror_send,
        reads: vec![FIRST, FIRST + 5, FIRST + 2],
        result: Some(ANSWER),
        start: &start,
        declines: true,
        ..Case::default()
    });
}

/// The heap's first future is made by the template's leaf, which every
/// other case of `MakeFuture` that makes one leaves out.
// spec: vm.machine.leaf-contract
#[test]
fn the_first_future_is_the_leafs_and_goes_where_the_template_says() {
    for tier in [
        Tier::Baseline,
        Tier::OptimizedFromSlots,
        Tier::OptimizedFromRegisters,
        Tier::OptimizedFromConstants,
    ] {
        let mut subject = Subject::new();
        let case = Case {
            name: "the first MakeFuture",
            instructions: make_future(FIRST_LOCAL),
            reads: vec![FIRST_LOCAL],
            result: Some(SECOND_LOCAL),
            start: &with_a_closure,
            ..Case::default()
        };
        let made =
            |subject: &mut Subject| subject.interpreter.enter(|mutator| mutator.futures_made);
        assert!(!made(&mut subject), "the inline bump takes no first future");
        assert_eq!(subject.run_twice(&case, tier), ["7", "7"], "in {tier:?}");
        assert!(made(&mut subject), "in {tier:?}");
    }
}

fn lexical_sends(subject: &mut Subject) {
    let send = |selector: &str, depth: u16| Instruction::SendLexical {
        depth,
        selector: Symbol::intern(selector),
        argument_base: PLACED,
        argument_sources: vec![FIRST + 1],
        destination: ANSWER,
        call_site: crate::bytecode::CallSite { number: 0 },
    };
    let reads = [receiver(), current_class(), FIRST + 1];
    for (selector, depth) in [("hidden:", 0), ("inward:", 1), ("outward:", 1)] {
        check_send(subject, "SendLexical", &send(selector, depth), &reads);
    }
    for depth in 0..3 {
        check_refused(
            subject,
            "SendLexical of what nobody understands",
            &send("nobody:", depth),
            &reads,
        );
    }
}

fn super_sends(subject: &mut Subject) {
    let send = |selector: &str| Instruction::SendSuper {
        selector: Symbol::intern(selector),
        argument_base: PLACED,
        argument_sources: vec![FIRST + 1, FIRST + 2],
        destination: ANSWER,
        call_site: crate::bytecode::CallSite { number: 0 },
    };
    let reads = [receiver(), current_class(), FIRST + 1, FIRST + 2];
    check_send(subject, "SendSuper", &send("one:two:"), &reads);
    check_refused(
        subject,
        "SendSuper of what nobody understands",
        &send("one:nobody:"),
        &reads,
    );
}

/// An instance of the class the module answers to `class`, its initializer
/// not run.
fn uninitialized(subject: &mut Subject, class: &str) -> (Root, Root) {
    let class = subject.made(class);
    let instance = subject.interpreter.enter(|mutator| {
        let receiver = mutator.fetch(&class);
        let Ok(instance) = mutator.allocate_instance(receiver) else {
            panic!("the class is instantiated");
        };
        mutator.stash(instance)
    });
    (class, instance)
}

fn initializers(subject: &mut Subject) {
    let site = |number| crate::bytecode::CallSite { number };
    // What the slot `selector` of the instance the call answered holds.
    let slot = |selector: &str| Instruction::SendPublic {
        selector: Symbol::intern(selector),
        receiver_register: ANSWER,
        argument_base: PLACED,
        argument_sources: Vec::new(),
        destination: FIRST + 6,
        call_site: site(1),
    };
    // The factory's own argument is copied above its window.
    let of_a_factory = |subject: &mut Subject| {
        let (class, instance) = uninitialized(subject, "Constant");
        Start {
            kind: Kind::Factory,
            arguments: vec![subject.made("text")],
            ..Subject::in_level(class, subject.made("Constant"), vec![(FIRST + 1, instance)])
        }
    };
    let of_no_class = |subject: &mut Subject| Start {
        receiver: subject.integer(4),
        ..of_a_factory(subject)
    };
    let level_of = |class: &'static str| {
        move |subject: &mut Subject| {
            let (class, instance) = uninitialized(subject, class);
            let text = subject.made("text");
            Subject::in_level(instance, class, vec![(FIRST + 1, text)])
        }
    };
    let (derived, marking) = (level_of("Derived"), level_of("Marking"));
    let initialize_instance = Instruction::InitializeInstance {
        instance: FIRST + 1,
        destination: ANSWER,
        call_site: site(0),
    };
    let initialize_superclass = |selector: &str| Instruction::InitializeSuperclass {
        steps: 1,
        selector: Symbol::intern(selector),
        argument_base: PLACED,
        argument_sources: vec![FIRST + 1],
        destination: ANSWER,
        call_site: site(0),
    };
    let initialize_applied_level = |steps| Instruction::InitializeAppliedLevel {
        steps,
        argument_base: PLACED,
        argument_sources: vec![FIRST + 1],
        destination: ANSWER,
        call_site: site(0),
    };
    let of_the_factory = vec![Heap::receiver_register(1), 0, FIRST + 1];
    let of_a_level = vec![receiver(), current_class(), FIRST + 1];
    let cases: [(_, _, StartOf<'_>, _, _, bool); 6] = [
        (
            "InitializeInstance",
            initialize_instance.clone(),
            &of_a_factory,
            &of_the_factory,
            "held",
            false,
        ),
        (
            "InitializeInstance of no class",
            initialize_instance,
            &of_no_class,
            &of_the_factory,
            "held",
            true,
        ),
        (
            "InitializeSuperclass",
            initialize_superclass("of:"),
            &derived,
            &of_a_level,
            "held",
            false,
        ),
        (
            "InitializeSuperclass by another factory's name",
            initialize_superclass("by:"),
            &derived,
            &of_a_level,
            "held",
            true,
        ),
        (
            "InitializeAppliedLevel",
            initialize_applied_level(1),
            &marking,
            &of_a_level,
            "mark",
            false,
        ),
        (
            "InitializeAppliedLevel of a level no clause added",
            initialize_applied_level(2),
            &marking,
            &of_a_level,
            "mark",
            true,
        ),
    ];
    for (name, instruction, start, reads, selector, declines) in cases {
        for on_another_body in [false, true] {
            subject.check(&Case {
                name,
                instructions: vec![instruction.clone(), slot(selector), returns(FIRST + 6)],
                reads: reads.clone(),
                result: Some(ANSWER),
                start,
                declines,
                interpreted_before: UNTIL_COMPILED,
                on_another_body,
                ..Case::default()
            });
        }
    }
}

/// Every template takes its operands from the places it is handed, in
/// baseline and in optimized code, and answers the interpreter's result.
// spec: vm.machine.leaf-contract
#[test]
fn every_template_with_operands_answers_the_interpreters_result() {
    check_every_case(&mut Subject::new());
}

/// A template that declines, by itself or because its leaf refused, exits
/// with every operand it read as it was, in a slot and in a machine
/// register, and with its result's place not written, so that the exit's
/// description still names each value and the interpreter runs the
/// instruction again (`run_first_in_machine_code` compares them).
// spec: vm.machine.decline-before-write
#[test]
fn a_leaf_that_declines_leaves_every_operand_unchanged() {
    let mut subject = Subject::new();
    subject.only_declines = true;
    check_every_case(&mut subject);
    assert!(subject.checked >= 10, "the declining cases ran");
}

/// The class `source` declares, loaded for optimized code to run.
fn loaded(source: &str) -> (Interpreter, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    // What is inlined follows from the caches' feedback, which the stress mode
    // `CLEAR_CACHES` would vacate; a body the stress mode `PATCH_STATEMENTS` or
    // `STEP_DEBUGGER` patched is neither optimized nor inlined; the stress mode
    // `COMPACT_CODE` frees the copies, and a frame the suspension one reified
    // leaves them.
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::ClearCaches, false);
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
        interpreter.set_stress(StressMode::CompactCode, false);
        interpreter.set_stress(StressMode::InterpretCallees, false);
        interpreter.set_stress(StressMode::SuspendFrames, false);
    }
    interpreter.set_jit_enabled(true);
    let class = interpreter.load_module(&resolved);
    (interpreter, class)
}

/// What `instance` answers to `run`, which must have been optimized
/// meanwhile, or a method it runs, with another inlined in it whose
/// instructions found operands in machine registers.
fn run_with_inlined_register_operands(interpreter: &mut Interpreter, instance: &Root) -> String {
    INLINED_REGISTER_OPERANDS.set(0);
    let sites = interpreter.jit_statistics().inlined_sites;
    let answer = expect_ok(
        interpreter.send(instance, Symbol::intern("run"), &[]),
        "run",
    );
    assert!(
        interpreter.jit_statistics().inlined_sites > sites,
        "the callee is inlined"
    );
    assert!(
        INLINED_REGISTER_OPERANDS.get() > 0,
        "an operand of the callee lies in a machine register"
    );
    interpreter.enter(|mutator| rendered(mutator, mutator.fetch(&answer)))
}

/// A copy of `middle:` with `made` inlined in it, whose `MakeArray` finds its
/// first elements in machine registers. `made`'s registers are numbered
/// from its own scope, and the register the first element lies in has, as a
/// number of the physical frame's, that of a later element's in the scope:
/// each element must be the value of the register the instruction names in
/// its own scope. `middle:` is too heavy to be inlined itself and holds
/// little else, so that registers an operand may lie in are left.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn an_inlined_scopes_operands_are_its_own_registers() {
    const ELEMENTS: usize = 24;
    const ROUNDS: usize = 30_000;
    let constants: Vec<String> = (2..ELEMENTS).map(|index| index.to_string()).collect();
    let source = formatdoc! {"
        class Subject = Object new (
          |
            first ::= 0.
            second = 1.
          |
        ) (
          made = (
            ^{{first. second. {}}}
          )
          middle: value = (
            value < 0 ifTrue: [
              ^{{{}}}
            ].
            ^self made
          )
          public run = (
            |
              round ::= 0.
              last
            |
            [round < {ROUNDS}] whileTrue: [
              first:: round.
              last:: self middle: round.
              round:: round + 1.
            ].
            ^last
          )
        )
    ", constants.join(". "), ["0"; 60].join(". ")};
    let (mut interpreter, class) = loaded(&source);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    assert_eq!(
        run_with_inlined_register_operands(&mut interpreter, &instance),
        format!("[{} 1 {}]", ROUNDS - 1, constants.join(" ")),
        "an element is not the value of the callee's own register"
    );
}

/// A store into its receiver's own slot by an inlined method, the value it
/// stores in a machine register and its scope's entered level poisoned: the
/// frame of `p:…`, popped just before, held in that word the id of the
/// class's ancestor, at whose level the slot is `a`. Only an image holds a
/// method that addresses its own slots, so `store:`'s body is made here.
// spec: vm.machine.own-slot-access-guarded
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn an_inlined_scopes_own_slot_store_takes_the_level_its_entry_wrote() {
    const ROUNDS: usize = 30_000;
    const POISONED: usize = 15;
    let keywords = |argument: &dyn Fn(usize) -> String| {
        (0..POISONED)
            .map(|index| format!("p: {}", argument(index)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let source = formatdoc! {"
        class Subject = Object new () (
          public class Base = Object new (
            | public a ::= 1. |
          ) ()
          public class Derived = Base new (
            | public b ::= 2. public level ::= 0. |
          ) (
            {} = (
              p0 isNil ifTrue: [
                ^{{{}}}
              ].
              ^p0
            )
            store: value = (
              ^value
            )
            public run = (
              | round ::= 0. |
              [round < {ROUNDS}] whileTrue: [
                self {}.
                self store: round + 1.
                round:: round + 1.
              ].
              ^{{a. b}}
            )
          )
        )
    ", keywords(&|index| format!("p{index}")), ["0"; 60].join(". "), keywords(&|_| "level".to_owned())};
    let (mut interpreter, class) = loaded(&source);
    let module = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let derived = expect_ok(
        interpreter.send(&module, Symbol::intern("Derived"), &[]),
        "Derived",
    );
    let ancestor = interpreter.enter(|mutator| {
        let class = mutator.fetch(&derived).as_object().expect("a class object");
        let application = mutator.heap.class_application(class).expect("applied");
        let superclass = application.superclass.clone().expect("a superclass");
        let argument = 0;
        let store = body_of_kind(
            CodeKind::Method,
            &[
                Instruction::InitializeSlot {
                    source: argument,
                    own_index: 0,
                },
                returns(argument),
            ],
            1,
        );
        let mut mixin = (*application.mixin).clone();
        let selector = Symbol::intern("store:");
        let mut method = (**mixin.compiled_method(selector).expect("store:")).clone();
        method.code = store;
        mixin
            .methods
            .insert(selector, MethodEntry::Compiled(Rc::new(method)));
        let doctored = mutator.apply_mixin(&Rc::new(mixin), Some(&superclass));
        assert!(mutator.heap.class_set_application(class, doctored));
        let index = i64::try_from(superclass.index().index()).expect("an id fits an i64");
        mutator.stash(Value::small_integer(index))
    });
    let instance = expect_ok(
        interpreter.send(&derived, Symbol::intern("new"), &[]),
        "new",
    );
    expect_ok(
        interpreter.send(&instance, Symbol::intern("level:"), &[ancestor]),
        "level:",
    );
    assert_eq!(
        run_with_inlined_register_operands(&mut interpreter, &instance),
        format!("[1 {ROUNDS}]"),
        "a store left its class's own slots"
    );
}

/// A block reaches a variable of a frame machine code pushed -- a
/// conditional's fallback block, since its receiver is no Boolean --, whose
/// method reified it with no leaf call before: a debug build's check of the
/// variable's register reads the frame's register count, which only the
/// frame's prologue has written by then. The call before lays an argument
/// that is no register count over the word.
#[cfg(debug_assertions)]
// spec: vm.activation.marriage
#[test]
fn a_block_reaches_a_variable_of_a_frame_no_leaf_has_seen() {
    const ROUNDS: usize = 40;
    const LAID_OVER: usize = 15;
    let keywords = |argument: &dyn Fn(usize) -> String| {
        (0..LAID_OVER)
            .map(|index| format!("p: {}", argument(index)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let source = formatdoc! {"
        class Subject = Object new (
          | yes = Yes new. |
        ) (
          class Yes = Object new () (
            public ifTrue: action = (
              ^action value
            )
          )
          {} = (
            ^p0
          )
          counting = (
            | count ::= 1. |
            yes ifTrue: [
              count:: count + 1.
            ].
            ^count
          )
          public run = (
            |
              round ::= 0.
              sum ::= 0.
            |
            [round < {ROUNDS}] whileTrue: [
              self {}.
              sum:: sum + self counting.
              round:: round + 1.
            ].
            ^sum
          )
        )
    ", keywords(&|index| format!("p{index}")), keywords(&|_| "0".to_owned())};
    let (mut interpreter, class) = loaded(&source);
    // Each has machine code exit where it otherwise would not.
    interpreter.set_stress(StressMode::ForceDeopts, false);
    interpreter.set_stress(StressMode::DiscardOptimized, false);
    interpreter.set_stress(StressMode::ReenterLoops, false);
    interpreter.set_stress(StressMode::MoveObjects, false);
    interpreter.set_stress(StressMode::CollectHeap, false);
    interpreter.set_stress(StressMode::CollectNursery, false);
    interpreter.set_stress(StressMode::PauseDebugger, false);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let run = |interpreter: &mut Interpreter| {
        let answer = expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        let rendered = interpreter.enter(|mutator| rendered(mutator, mutator.fetch(&answer)));
        assert_eq!(rendered, (2 * ROUNDS).to_string());
    };
    run(&mut interpreter);
    run(&mut interpreter);
    // The exits but the polls', every one of which the stress mode `EXIT_LOOPS`
    // takes.
    let exits = |interpreter: &Interpreter| {
        let statistics = interpreter.jit_statistics();
        statistics.exits - statistics.safepoint_exits
    };
    let before = exits(&interpreter);
    run(&mut interpreter);
    assert_eq!(
        exits(&interpreter),
        before,
        "every access found its register in the frame's window"
    );
}

/// A register lies at one address, whoever computes it: a frame of the
/// activation stack as the run loop pushes it, in which machine code stores
/// into each word the address it has for it -- through the template's slot
/// and the leaf's address alike, in the physical frame and in an inlined
/// scope --, and in which each finds what the other wrote. The next
/// register lies one word lower: the stack grows downwards.
// spec: vm.activation.offset-fixed
// spec: vm.activation.register-base-from-argument-count
#[test]
fn a_register_s_address_is_the_same_in_rust_and_in_machine_code() {
    const ARGUMENTS: u16 = 5;
    // Past the reach of a load's short negative offset, on both encoders.
    const TEMPORARIES: u16 = 60;
    const HEADER: std::ops::Range<u16> = ARGUMENTS..ARGUMENTS + HEADER_REGISTERS;
    const COUNT: u16 = HEADER.end + TEMPORARIES;
    // An inlined scope over the frame's last registers.
    const INLINED: u16 = HEADER.end + 20;
    const COPIED: [(u16, u16); 3] = [(HEADER.end, 1), (3, HEADER.end + 1), (COUNT - 1, 4)];
    let mut subject = Subject::new();
    let module = subject.module();
    let class = subject.made("Plain");
    let arguments = (0..ARGUMENTS)
        .map(|index| subject.integer(i64::from(index)))
        .collect();
    let start = Start {
        arguments,
        ..Subject::in_level(module, class, Vec::new())
    };
    let code = Rc::new(CompiledCode::new(
        CodeKind::Initializer,
        vec![returns(0)],
        ARGUMENTS,
        COUNT,
        0,
        Vec::new(),
        ns_syntax::Span::new(0, 0),
    ));
    let registers = || (0..COUNT).filter(|register| !HEADER.contains(register));
    subject.interpreter.enter(|mutator| {
        // Below it a frame of the same shape, so that its base is not the
        // stack's.
        let below = push(mutator, &start, &code);
        let activation = push(mutator, &start, &code);
        let base = Heap::register_base_position(mutator.heap.activation_register_base(activation));
        let address = |heap: &Heap<'_>, register: u16| {
            heap.machine_address_of(base.register(u32::from(register)))
        };

        let mut machine = super::stubs::testing::Machine::new();
        machine.set_block_word(
            super::stubs::BlockWord::StackOrigin,
            mutator.heap.activation_stack_origin_address(),
        );
        // Each word its own address, the scope's from the scope.
        let addresses = machine.body(|macro_assembler| {
            let target = macro_assembler.roles().allocatable[0];
            for register in registers().filter(|register| *register < INLINED) {
                macro_assembler.load_slot_address(target, FrameSlot(register));
                macro_assembler.store_frame_register(register, target);
            }
            macro_assembler.set_scope_offset(INLINED);
            for register in INLINED..COUNT {
                macro_assembler.load_slot_address(target, FrameSlot(register));
                macro_assembler.store_frame_register(register - INLINED, target);
            }
            macro_assembler.set_scope_offset(0);
            macro_assembler.exit(super::stubs::ExitKind::Reexecute, 0);
        });
        // A word Rust wrote, read by machine code, and back.
        let copies = machine.body(|macro_assembler| {
            let value = macro_assembler.roles().allocatable[0];
            for (source, target) in COPIED {
                macro_assembler.load_physical_register(value, source);
                macro_assembler.store_physical_register(target, value);
            }
            macro_assembler.set_scope_offset(INLINED);
            macro_assembler.load_frame_register(value, 2);
            macro_assembler.store_frame_register(3, value);
            macro_assembler.set_scope_offset(0);
            macro_assembler.exit(super::stubs::ExitKind::Reexecute, 1);
        });
        let run = |body| {
            let (exit, _) = machine.run(
                body,
                &mut [],
                super::register_base_word(base),
                false,
                &mut (),
                &[],
            );
            exit
        };

        assert_eq!(
            run(addresses),
            super::stubs::MachineExit::Reexecute { program_counter: 0 }
        );
        for register in registers() {
            let expected = address(&mutator.heap, register);
            assert_eq!(
                mutator.heap.physical_word(activation, register),
                expected,
                "register {register}"
            );
            assert_eq!(
                mutator.heap.position_of_machine_address(expected),
                Some(base.register(u32::from(register)))
            );
            assert_eq!(
                expected,
                address(&mutator.heap, 0) - u64::from(register) * 8,
                "register {register} lies below register 0"
            );
        }

        for register in registers() {
            let word = mutator
                .heap
                .machine_word_of(Value::small_integer(1000 + i64::from(register)));
            mutator.heap.set_physical_word(activation, register, word);
        }
        assert_eq!(
            run(copies),
            super::stubs::MachineExit::Reexecute { program_counter: 1 }
        );
        for (source, target) in COPIED.into_iter().chain([(INLINED + 2, INLINED + 3)]) {
            let expected = mutator
                .heap
                .machine_word_of(Value::small_integer(1000 + i64::from(source)));
            assert_eq!(
                mutator.heap.physical_word(activation, target),
                expected,
                "register {source} copied to {target}"
            );
        }
        mutator.heap.pop_activation(activation);
        mutator.heap.pop_activation(below);
    });
}
