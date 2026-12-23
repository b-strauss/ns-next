//! What the descriptions say, held to the points they were written from,
//! to the leftover analysis and to the code of every body of the goldens.

use std::collections::{BTreeSet, HashMap};

use indoc::indoc;

use super::*;
use crate::Lowering;
use crate::bytecode::leftovers::{self, Asked};
use crate::bytecode::{CodeKind, HEADER_REGISTERS};
use crate::interpreter::inline_cache::FeedbackBase;
use crate::jit::baseline::BodyRole;
use crate::jit::macro_assembler::{Abi, MacroAssembler};
use crate::jit::optimizing::Speculation;
use crate::jit::optimizing::emit::OptimizedBody;
use crate::jit::optimizing::snapshot::{RangesLeft, Snapshot};
use crate::jit::optimizing::tree::SnapshotTree;

/// Random numbers from a seed (SplitMix64).
struct Random(u64);

impl Random {
    /// A generator from a seed fresh at every run, which it prints and
    /// `NS_NEXT_DESCRIPTION_SEED` repeats.
    fn seeded() -> Random {
        use std::hash::{BuildHasher, RandomState};

        let seed = std::env::var("NS_NEXT_DESCRIPTION_SEED").map_or_else(
            |_| RandomState::new().hash_one(0),
            |seed| {
                seed.parse()
                    .expect("NS_NEXT_DESCRIPTION_SEED is a whole number")
            },
        );
        println!("NS_NEXT_DESCRIPTION_SEED={seed}");
        Random(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// A number below `bound`, small ones as likely as all others.
    fn below(&mut self, bound: u64) -> u64 {
        let bound = if self.next().is_multiple_of(2) {
            bound.min(8)
        } else {
            bound
        };
        self.next() % bound
    }

    fn number(&mut self) -> u16 {
        u16::try_from(self.below(1 << 16)).expect("below 2^16")
    }

    fn one_in(&mut self, count: u64) -> bool {
        self.next().is_multiple_of(count)
    }
}

const KINDS: u64 = 7;

fn random_place(random: &mut Random, kind: u64) -> DescribedPlace {
    match kind {
        0 => DescribedPlace::Tagged(FrameSlot(random.number())),
        1 => DescribedPlace::Raw(RawSlot(random.number())),
        2 => DescribedPlace::ShadowOrRaw {
            tagged: FrameSlot(random.number()),
            raw: RawSlot(random.number()),
        },
        3 => DescribedPlace::Constant(if random.one_in(4) {
            u64::MAX
        } else {
            random.next() >> random.below(64)
        }),
        4 => DescribedPlace::Register(u8::try_from(random.below(256)).expect("a byte")),
        5 => DescribedPlace::FloatRegister(u8::try_from(random.below(256)).expect("a byte")),
        _ => DescribedPlace::Virtual(random.number()),
    }
}

/// Registers in stretches of one kind, tagged ones mostly side by side,
/// as a frame's are, up to the last register there is.
fn random_registers(random: &mut Random) -> Vec<(u16, DescribedPlace)> {
    let mut registers = Vec::new();
    let mut next = u64::from(if random.one_in(8) {
        u16::MAX - 6
    } else {
        random.number()
    });
    for _ in 0..random.below(6) {
        next += random.below(300);
        let kind = random.below(KINDS);
        let mut place = random_place(random, kind);
        for _ in 0..random.below(20) {
            let Ok(register) = u16::try_from(next) else {
                return registers;
            };
            registers.push((register, place));
            place = match place {
                DescribedPlace::Tagged(FrameSlot(slot)) if slot < u16::MAX && !random.one_in(8) => {
                    DescribedPlace::Tagged(FrameSlot(slot + 1))
                }
                _ => random_place(random, kind),
            };
            next += 1;
        }
    }
    registers
}

fn random_protected(random: &mut Random) -> ProtectedScope {
    let marker = match random.below(3) {
        0 => UnwindMarker::Handler {
            class_register: random.number(),
            block_register: random.number(),
            active_register: random.number(),
        },
        1 => UnwindMarker::Ensure {
            block_register: random.number(),
            complete_register: random.number(),
        },
        _ => UnwindMarker::IfCurtailed {
            block_register: random.number(),
            complete_register: random.number(),
        },
    };
    ProtectedScope {
        scope: random.number(),
        marker,
        registers: (0..random.below(4))
            .map(|_| (random.number(), FrameSlot(random.number())))
            .collect(),
    }
}

fn random_scope(random: &mut Random) -> ScopeDescription {
    let kind = random.below(KINDS);
    ScopeDescription {
        scope: random.number(),
        program_counter: u32::try_from(random.below(1 << 32)).expect("below 2^32"),
        resumes: if random.one_in(2) {
            Resumes::Deliver
        } else {
            Resumes::Reexecute
        },
        receiver: random_place(random, kind),
        guard: random.one_in(2).then(|| FrameSlot(random.number())),
        runs: random.one_in(3).then(|| random.number()),
        protected: (0..random.below(3))
            .map(|_| random_protected(random))
            .collect(),
        registers: random_registers(random),
    }
}

/// A point inside `callers`, innermost first.
fn random_point(random: &mut Random, callers: &[ScopeDescription]) -> Point {
    let mut scopes = vec![random_scope(random)];
    scopes.extend_from_slice(callers);
    Point {
        result: if random.one_in(2) {
            ResultKind::None
        } else {
            ResultKind::Tagged(random.number())
        },
        scopes,
        objects: (0..random.below(4))
            .map(|_| VirtualObject::Block {
                code_id: CodeId::from_raw(u32::try_from(random.below(1 << 32)).expect("an id")),
                home: random.number(),
                copied: (0..random.below(5))
                    .map(|_| {
                        let kind = random.below(KINDS);
                        random_place(random, kind)
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The tagged words `point` names and `current_class`, found by walking
/// the point's values, apart from `Point::tagged_slots`.
fn tagged_words(point: &Point, current_class: FrameSlot) -> BTreeSet<FrameSlot> {
    let mut places: Vec<DescribedPlace> = Vec::new();
    let mut slots = BTreeSet::from([current_class]);
    for scope in &point.scopes {
        places.push(scope.receiver);
        places.extend(scope.registers.iter().map(|(_, place)| *place));
        for protected in &scope.protected {
            slots.extend(protected.registers.iter().map(|(_, slot)| *slot));
        }
    }
    for VirtualObject::Block { copied, .. } in &point.objects {
        places.extend(copied);
    }
    for place in places {
        if let DescribedPlace::Tagged(slot) | DescribedPlace::ShadowOrRaw { tagged: slot, .. } =
            place
        {
            slots.insert(slot);
        }
    }
    slots
}

/// Points of every kind of place, scope, marker and object, written
/// together, read back through the addresses they were given exactly as
/// they were, each call's both ways, and their maps hold the tagged words
/// they name and no other; an address in between has no description.
#[test]
fn a_description_reads_back_as_it_was_written() {
    let mut random = Random::seeded();
    for _ in 0..300 {
        let mut writer = DescriptionWriter::default();
        let mut written = Vec::new();
        let mut callers: Vec<ScopeDescription> = Vec::new();
        for _ in 0..random.below(24) {
            match random.below(4) {
                0 => callers.insert(0, random_scope(&mut random)),
                1 if !callers.is_empty() => {
                    callers.remove(0);
                }
                _ => {}
            }
            let current_class = FrameSlot(random.number());
            let again = random_point(&mut random, &callers);
            let delivered = random
                .one_in(2)
                .then(|| random_point(&mut random, &callers));
            writer.add(&again, delivered.as_ref(), current_class);
            written.push((again, delivered, current_class));
        }
        let mut sites = Vec::new();
        let mut returns = Vec::new();
        let mut offset = 0;
        let mut expected = Vec::new();
        for (number, (again, delivered, current_class)) in written.iter().enumerate() {
            let number = u32::try_from(number).expect("few");
            for way in [None, delivered.as_ref()] {
                offset += 1 + u32::try_from(random.below(1000)).expect("small");
                sites.push((offset, number));
                if way.is_some() {
                    returns.push(offset);
                }
                expected.push((
                    offset,
                    way.unwrap_or(again),
                    way.map(|_| again),
                    *current_class,
                ));
            }
        }
        // The code hands its addresses over in the order it was emitted.
        sites.reverse();
        let descriptions = Descriptions::of_code(writer.finish(), &sites, &returns);
        for (offset, here, refused, current_class) in expected {
            assert_eq!(descriptions.point(offset).as_ref(), Some(here));
            assert_eq!(descriptions.refused(offset).as_ref(), refused);
            let map = descriptions.tagged_slots(offset).expect("a map");
            assert!(map.slots().eq(tagged_words(here, current_class)));
            if sites.iter().all(|(other, _)| *other != offset + 1) {
                assert_eq!(descriptions.point(offset + 1), None);
                assert_eq!(descriptions.tagged_slots(offset + 1), None);
                assert_eq!(descriptions.refused(offset + 1), None);
            }
        }
    }
}

/// Two points inside one send name one record of the scope that sends,
/// whatever the callee's registers are, and an equal map is one map.
#[test]
fn a_caller_s_record_is_stored_once() {
    let caller = ScopeDescription {
        scope: 0,
        program_counter: 7,
        resumes: Resumes::Deliver,
        receiver: DescribedPlace::Tagged(FrameSlot(0)),
        guard: None,
        runs: None,
        protected: Vec::new(),
        registers: (13..400)
            .step_by(2)
            .map(|register| (register, DescribedPlace::Tagged(FrameSlot(register))))
            .collect(),
    };
    let inside = |program_counter| Point {
        result: ResultKind::None,
        scopes: vec![
            ScopeDescription {
                scope: 1,
                program_counter,
                resumes: Resumes::Reexecute,
                registers: Vec::new(),
                ..caller.clone()
            },
            caller.clone(),
        ],
        objects: Vec::new(),
    };
    let lengths = |points: &[Point]| {
        let mut writer = DescriptionWriter::default();
        for point in points {
            writer.add(point, None, FrameSlot(1));
        }
        let written = writer.finish();
        for (number, point) in points.iter().enumerate() {
            assert_eq!(written.point(number, Way::Again).as_ref(), Some(point));
        }
        (written.stream.len(), written.maps.len())
    };
    let (one, one_map) = lengths(&[inside(1)]);
    let (two, two_maps) = lengths(&[inside(1), inside(2)]);
    assert!(one > 300, "the caller's record is long: {one} bytes");
    assert!(two - one < 20, "the second point took {} bytes", two - one);
    assert_eq!(one_map, two_maps, "both name the same tagged words");
    assert_eq!(lengths(&[inside(1), inside(1)]), (one, one_map));
}

fn role_of(snapshot: &Snapshot) -> BodyRole {
    match snapshot.facts.kind {
        CodeKind::Method => BodyRole::Method,
        CodeKind::Block => BodyRole::Block,
        CodeKind::Initializer => BodyRole::Initializer,
        CodeKind::SuperclassClause => BodyRole::EnteredOnly,
    }
}

/// `tree` compiled with an exit counted down to at every interrupt point
/// and at the entry, as the deopt stress mode compiles, so that every
/// point has an exit; `None` where the compile is refused.
fn compiled(tree: &SnapshotTree, abi: Abi, speculation: Speculation) -> Option<OptimizedBody> {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.set_deoptimize_by_countdown(true);
    macro_assembler.set_count_down_at_entry(true);
    crate::jit::optimizing::compile_tree(
        tree,
        macro_assembler,
        role_of(&tree.root),
        false,
        speculation,
    )
    .ok()
}

/// How many addresses of each kind a test met.
#[derive(Debug, Default)]
struct Met {
    calls: usize,
    polls: usize,
    exits: usize,
    inlined: usize,
}

/// Holds every address of `optimized` to a description of the point it
/// belongs to, and every point to an address.
fn every_address_is_described(optimized: &OptimizedBody, met: &mut Met) {
    let descriptions = &optimized.descriptions;
    let points = &optimized.metadata.points;
    let mut returns = HashMap::new();
    for (label, program_counter) in &optimized.returns {
        let offset = optimized.code.label_offsets[label.index()].expect("bound");
        returns.insert(offset, *program_counter);
        let delivered = descriptions.point(offset).expect("a call is described");
        assert_eq!(delivered.scopes[0].program_counter, *program_counter);
        assert_eq!(delivered.scopes[0].resumes, Resumes::Deliver);
        assert!(matches!(delivered.result, ResultKind::Tagged(_)));
        let refused = descriptions
            .refused(offset)
            .expect("a refused call is described");
        assert_eq!(refused.scopes[0].program_counter, *program_counter);
        assert_eq!(refused.scopes[0].resumes, Resumes::Reexecute);
        assert_eq!(refused.scopes[1..], delivered.scopes[1..]);
        met.calls += 1;
    }
    for poll in &optimized.polls {
        let point = descriptions.point(poll.exit).expect("a poll is described");
        assert_eq!(point.scopes[0].resumes, Resumes::Reexecute);
        met.polls += 1;
    }
    let mut addressed = vec![false; points.len() + 1];
    for (offset, number) in &optimized.sites {
        let number = *number as usize;
        addressed[number] = true;
        let point = descriptions.point(*offset).expect("described");
        assert!(descriptions.tagged_slots(*offset).is_some());
        for (index, scope) in point.scopes.iter().enumerate() {
            let resumes = if index > 0 || returns.contains_key(offset) {
                Resumes::Deliver
            } else {
                Resumes::Reexecute
            };
            assert_eq!(scope.resumes, resumes);
        }
        if returns.contains_key(offset) {
            continue;
        }
        met.exits += 1;
        assert_eq!(point.result, ResultKind::None);
        if let Some(stopped) = points.get(number) {
            assert_eq!(point.scopes.len(), stopped.scopes.len());
            for (scope, stopped) in point.scopes.iter().zip(&stopped.scopes) {
                assert_eq!(u32::from(scope.scope), stopped.scope.0);
                assert_eq!(scope.program_counter, stopped.program_counter);
            }
            met.inlined += usize::from(point.scopes.len() > 1);
        }
    }
    assert!(
        addressed.iter().all(|addressed| *addressed),
        "a point without an address: {addressed:?}"
    );
}

/// Both ways a body is compiled: a send that never ran a trap, and a call.
const SPECULATIONS: [Speculation; 2] = [Speculation::Traps, Speculation::None];

/// Every return address of a call and every address handed to an exit --
/// a poll's, a trap's, a declining template's, the entry's -- in the
/// optimized code of every body of the goldens and the core library, and
/// of the trees of the inlining corpus, has a description that stands at
/// its point.
// spec: vm.machine.observers-after-exit
#[test]
fn every_call_poll_trap_and_exit_of_every_golden_body_has_a_description() {
    let mut met = Met::default();
    let mut bodies = 0;
    crate::Interpreter::bootstrap_with(Lowering::Optimized).enter(|mutator| {
        for (code, _) in crate::jit::cross_assembly_tests::golden_bodies(Lowering::Optimized) {
            let snapshot = Snapshot::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                FeedbackBase::from_raw(0),
                None,
                &mut RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted");
            let tree = SnapshotTree::alone(snapshot);
            for speculation in SPECULATIONS {
                if let Some(optimized) = compiled(&tree, Abi::host(), speculation) {
                    every_address_is_described(&optimized, &mut met);
                    bodies += 1;
                }
            }
        }
    });
    println!("{bodies} bodies alone: {met:?}");
    assert!(bodies > 6_000, "only {bodies} bodies");
    assert!(met.calls > 5_000 && met.polls > 100 && met.exits > 50_000);
    let mut met = Met::default();
    for tree in crate::jit::optimizing::inlining_corpus() {
        for abi in [Abi::host(), Abi::Aapcs64] {
            let optimized =
                compiled(&tree, abi, Speculation::Traps).expect("a tree of the corpus compiles");
            every_address_is_described(&optimized, &mut met);
        }
    }
    println!("inlining trees: {met:?}");
    assert!(met.inlined > 10_000 && met.calls > 100 && met.polls > 1_000);
}

/// A body alone lists at every point the registers `leftovers` answers it
/// still needs there -- before its instruction runs, or while its callee
/// does -- and no other, the temporaries of an inlined block whose stretch
/// has ended left out as the collector's pre-pass drops them.
// spec: vm.activation.dead-registers-nilled
#[test]
fn a_description_lists_the_registers_the_rule_keeps_and_no_other() {
    let mut points = 0;
    let mut fewer_in_a_call = 0;
    crate::Interpreter::bootstrap_with(Lowering::Optimized).enter(|mutator| {
        for (code, _) in crate::jit::cross_assembly_tests::golden_bodies(Lowering::Optimized) {
            let retaining = code.instructions().iter().any(|instruction| {
                matches!(instruction,
                    crate::bytecode::Instruction::MakeClosure { code: block, .. }
                        if block.outer_reach > 0)
            });
            let snapshot = Snapshot::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                FeedbackBase::from_raw(0),
                None,
                &mut RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted");
            let register_count =
                u16::try_from(snapshot.register_count()).expect("a register count");
            let tree = SnapshotTree::alone(snapshot);
            let copies: Vec<OptimizedBody> = SPECULATIONS
                .into_iter()
                .filter_map(|speculation| compiled(&tree, Abi::host(), speculation))
                .collect();
            let header = code.argument_count..code.argument_count + HEADER_REGISTERS;
            let kept = |program_counter: u32, asked: Asked| -> Vec<u16> {
                let answers = code
                    .answer_registers_at(&[(program_counter, asked)], u64::MAX)
                    .expect("a golden body's answers are few");
                let dead = leftovers::with_ended_temporaries(
                    answers[0].clone(),
                    &code.inlined_lifetimes,
                    program_counter,
                );
                (0..register_count)
                    .filter(|register| !header.contains(register))
                    .filter(|register| !leftovers::holds(&dead, *register))
                    .collect()
            };
            let listed = |point: &Point| -> Vec<u16> {
                let [scope] = &point.scopes[..] else {
                    panic!("a body alone is one scope");
                };
                assert!(point.objects.is_empty());
                scope
                    .registers
                    .iter()
                    .map(|(register, _)| *register)
                    .collect()
            };
            let sites = copies.iter().flat_map(|optimized| {
                let descriptions = &optimized.descriptions;
                optimized
                    .sites
                    .iter()
                    .map(move |(offset, _)| (descriptions, *offset))
            });
            for (descriptions, offset) in sites {
                let point = descriptions.point(offset).expect("described");
                let program_counter = point.scopes[0].program_counter;
                let before = kept(program_counter, Asked::Before { retaining });
                match descriptions.refused(offset) {
                    None => assert_eq!(listed(&point), before),
                    Some(refused) => {
                        assert_eq!(listed(&refused), before);
                        let within = kept(program_counter, Asked::InSend { retaining });
                        assert_eq!(listed(&point), within);
                        fewer_in_a_call += usize::from(within.len() < before.len());
                    }
                }
                points += 1;
            }
        }
    });
    assert!(points > 10_000, "only {points} points");
    assert!(fewer_in_a_call > 100, "{fewer_in_a_call} calls drop one");
}

/// `apply:` inlined, and the block it is handed, which is never made:
/// while the block runs, its home keeps `offset`, which no instruction of
/// the home reads any more, and the block is an object over that register.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_running_block_s_captured_values_are_listed_at_its_home() {
    const CAPTURES: &str = indoc! {"
        class Captures = () (
          public apply: aBlock = (
            ^aBlock value: 3
          )
          public run = (
            | offset |
            offset:: self apply: [:each | each + 1].
            ^self apply: [:each | each + offset]
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(CAPTURES, "run");
    let optimized = compiled(&tree, Abi::host(), Speculation::Traps).expect("compiles");
    assert_eq!(optimized.eliminated.len(), 2);
    let mut found = 0;
    for (offset, _) in &optimized.sites {
        let point = optimized.descriptions.point(*offset).expect("described");
        let Some(number) = point.scopes[0].runs else {
            continue;
        };
        let VirtualObject::Block {
            code_id,
            home,
            copied,
        } = &point.objects[usize::from(number)];
        let eliminated = optimized
            .eliminated
            .iter()
            .find(|block| block.code_id == *code_id)
            .expect("an eliminated block");
        assert_eq!(u32::from(*home), eliminated.home.0);
        assert_eq!(copied.len(), eliminated.copied.len());
        let [captured] = eliminated.copied[..] else {
            continue;
        };
        let at_home = point
            .scopes
            .iter()
            .find(|scope| scope.scope == *home)
            .expect("the home stands at the point");
        let dead = tree.root.dead.in_send(at_home.program_counter);
        assert!(
            leftovers::holds(dead, captured),
            "the home reads it no more: {dead:?}"
        );
        let (_, place) = at_home
            .registers
            .iter()
            .find(|(register, _)| *register == captured)
            .expect("the captured value is listed");
        assert_eq!(*place, copied[0]);
        found += 1;
    }
    assert!(found > 0, "no point inside the block");
}

/// A slot counts from the frame's register 0, wherever the frame stands.
#[test]
fn a_slot_lies_where_its_register_does() {
    crate::Interpreter::bootstrap_with(Lowering::Optimized).enter(|mutator| {
        let base = mutator.heap.activation_stack_top();
        assert_eq!(FrameSlot(20).position(base.header(3), 3), base.register(20));
    });
}

/// An installed copy keeps its descriptions, each call's by the offset its
/// return address is found by.
#[test]
fn an_installed_copy_carries_its_descriptions() {
    use crate::{HostResult, HostSignal, Interpreter, Root, SourceOrigin, Symbol};

    fn expect_ok(result: HostResult) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("a non-local return escaped"),
            Err(HostSignal::Error(error)) => panic!("{}", error.message),
        }
    }

    const CALLS: &str = indoc! {"
        class Calls = () (
          count: number = (
            number < 2 ifTrue: [^1].
            ^(self count: number - 1) + (self count: number - 2)
          )
          public run = (
            ^self count: 15
          )
        )
    "};
    if !crate::jit::available() {
        return;
    }
    let module = ns_syntax::parse(CALLS).expect("parses");
    let resolved = crate::resolve(module, CALLS.into(), SourceOrigin::File("calls.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    interpreter.set_optimize_stress(true);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]));
    for _ in 0..3 {
        expect_ok(interpreter.send(&instance, Symbol::intern("run"), &[]));
    }
    interpreter.enter(|mutator| {
        let mut calls = 0;
        for body in &mutator.jit.bodies {
            let Some(metadata) = &body.metadata else {
                continue;
            };
            for call in &body.map.returns {
                let point = metadata
                    .descriptions
                    .point(call.machine_offset)
                    .expect("described");
                assert_eq!(point.scopes[0].program_counter, call.program_counter);
                calls += 1;
            }
        }
        assert!(calls > 0, "no installed copy makes a call");
    });
}

/// The replay reads every description back and refuses one that lists a
/// register too few, a value in another's word, another program counter or
/// another way to go on, that leaves the current class out of its map, or
/// that is missing where a call returns.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn the_replay_refuses_a_description_that_is_not_the_frame_s() {
    use crate::jit::macro_assembler::Roles;
    use crate::jit::optimizing::liveness::{block_order, intervals_knowing};
    use crate::jit::optimizing::metadata::{Metadata, metadata, verify_allocation};
    use crate::jit::optimizing::verify::VerifyError;

    let snapshot = crate::jit::optimizing::corpus_of_bodies()
        .into_iter()
        .find(|snapshot| {
            snapshot
                .instructions
                .iter()
                .any(|instruction| instruction.calls())
        })
        .expect("a body that sends");
    let graph = crate::jit::optimizing::build::build(&snapshot, Speculation::None);
    let lives = intervals_knowing(&graph, &block_order(&graph));
    let allocation =
        crate::jit::optimizing::allocate::allocate(&graph, &lives, &Roles::of_abi(Abi::host()));
    let right = metadata(&graph, &allocation);
    let count = right.points.len() + 1;
    let class = graph
        .scope(crate::jit::optimizing::graph::ScopeId::ROOT)
        .header_register(crate::jit::optimizing::graph::HeaderBinding::CurrentClass);
    // The descriptions written again, one of them changed.
    let verified =
        |changed: usize, change: &dyn Fn(&mut Point, &mut Option<Point>), current_class: u16| {
            let mut writer = DescriptionWriter::default();
            for number in 0..count {
                let mut again = right
                    .descriptions
                    .point(number, Way::Again)
                    .expect("a point");
                let mut delivered = right.descriptions.point(number, Way::Delivered);
                let mut class_word = class;
                if number == changed {
                    change(&mut again, &mut delivered);
                    class_word = current_class;
                }
                writer.add(&again, delivered.as_ref(), FrameSlot(class_word));
            }
            let wrong = Metadata {
                points: right.points.clone(),
                descriptions: writer.finish(),
            };
            verify_allocation(&graph, &allocation, &wrong, &lives)
        };
    let refused = |changed, change: &dyn Fn(&mut Point, &mut Option<Point>), current_class| {
        let result = verified(changed, change, current_class);
        assert!(
            matches!(result, Err(VerifyError::DescriptionDisagrees { .. })),
            "{changed}: {result:?}"
        );
    };
    let mut calls = 0;
    for number in 0..count {
        assert_eq!(verified(number, &|_, _| {}, class), Ok(()));
        refused(
            number,
            &|again, _| again.scopes[0].program_counter += 1,
            class,
        );
        refused(
            number,
            &|again, _| again.scopes[0].resumes = Resumes::Deliver,
            class,
        );
        refused(
            number,
            &|again, _| again.scopes[0].receiver = DescribedPlace::Tagged(FrameSlot(class)),
            class,
        );
        // The receiver's word, which the map holds in any case.
        refused(number, &|_, _| {}, class - 1);
        let listed = right
            .descriptions
            .point(number, Way::Again)
            .expect("a point");
        if !listed.scopes[0].registers.is_empty() {
            refused(
                number,
                &|again, _| {
                    again.scopes[0].registers.pop();
                },
                class,
            );
        }
        if right.descriptions.point(number, Way::Delivered).is_some() {
            calls += 1;
            refused(number, &|_, delivered| *delivered = None, class);
            refused(
                number,
                &|_, delivered| {
                    delivered.as_mut().expect("a call").result = ResultKind::None;
                },
                class,
            );
        }
    }
    assert!(calls > 0, "the body sends");
}
