//! What the descriptions say, held to the points they were written from,
//! to the leftover analysis and to the code of every body of the goldens.

use crate::StressMode;
use std::collections::{BTreeSet, HashMap};

use indoc::indoc;

use super::*;
use crate::Lowering;
use crate::bytecode::leftovers::{self, Asked};
use crate::bytecode::{CodeKind, HEADER_REGISTERS};
use crate::heap::Heap;
use crate::interpreter::inline_cache::FeedbackBase;
use crate::jit::baseline::BodyRole;
use crate::jit::macro_assembler::{Abi, MacroAssembler, Roles};
use crate::jit::optimizing::Speculation;
use crate::jit::optimizing::allocate::{Allocation, Location, allocate};
use crate::jit::optimizing::emit::OptimizedBody;
use crate::jit::optimizing::graph::{Graph, Node, OwnClass, ScopeId};
use crate::jit::optimizing::liveness::{Intervals, block_order, intervals};
use crate::jit::optimizing::metadata::{Metadata, metadata, verify_allocation};
use crate::jit::optimizing::plan::EliminatedId;
use crate::jit::optimizing::snapshot::{RangesLeft, Snapshot, SnapshotInstruction};
use crate::jit::optimizing::tree::SnapshotTree;
use crate::jit::optimizing::verify::VerifyError;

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

const KINDS: u64 = 6;

/// How many objects a random point has at least, any of which a place of
/// it may name.
const OBJECTS: u16 = 3;

fn random_place(random: &mut Random, kind: u64) -> DescribedPlace {
    match kind {
        0 => DescribedPlace::Tagged(FrameSlot(random.number())),
        1 => DescribedPlace::Raw(RawSlot(random.number())),
        2 => DescribedPlace::Constant(if random.one_in(4) {
            u64::MAX
        } else {
            random.next() >> random.below(64)
        }),
        3 => DescribedPlace::Register(u8::try_from(random.below(256)).expect("a byte")),
        4 => DescribedPlace::FloatRegister(u8::try_from(random.below(256)).expect("a byte")),
        _ => DescribedPlace::Virtual(random.number() % OBJECTS),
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
        runs: random.one_in(3).then(|| {
            let kind = random.below(KINDS);
            random_place(random, kind)
        }),
        protected: (0..random.below(3))
            .map(|_| random_protected(random))
            .collect(),
        registers: random_registers(random),
        retains: random.one_in(3),
        retained: random.one_in(3).then(|| RetainedRegisters {
            noted: NotedWord {
                slot: FrameSlot(random.number()),
                bit: u8::try_from(random.below(64)).expect("a bit"),
            },
            registers: random_registers(random),
        }),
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
        objects: (0..u64::from(OBJECTS) + random.below(4))
            .map(|_| VirtualObject::Block {
                code_id: CodeId::from_raw(u32::try_from(random.below(1 << 32)).expect("an id")),
                home: random.number(),
                copied: (0..random.below(5))
                    .map(|_| {
                        let kind = random.below(KINDS);
                        (random.number(), random_place(random, kind))
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The tagged words of `places` and of each object of `point` they reach.
fn reached(point: &Point, places: &[DescribedPlace]) -> BTreeSet<FrameSlot> {
    let mut objects = BTreeSet::new();
    let mut slots = BTreeSet::new();
    let mut pending = places.to_vec();
    while let Some(place) = pending.pop() {
        match place {
            DescribedPlace::Tagged(slot) => {
                slots.insert(slot);
            }
            DescribedPlace::Virtual(number) if objects.insert(number) => {
                let VirtualObject::Block { copied, .. } = &point.objects[usize::from(number)];
                pending.extend(copied.iter().map(|(_, place)| *place));
            }
            _ => {}
        }
    }
    slots
}

/// The tagged words `point` names always, and `header`, and those it names
/// for each scope that may retain its registers beside them, found by
/// walking the point's values, apart from `Point::tagged_slots`.
fn tagged_words(
    point: &Point,
    header: &[FrameSlot],
) -> (BTreeSet<FrameSlot>, Vec<(NotedWord, BTreeSet<FrameSlot>)>) {
    let mut places: Vec<DescribedPlace> = Vec::new();
    for scope in &point.scopes {
        places.push(scope.receiver);
        places.extend(scope.runs);
        places.extend(scope.registers.iter().map(|(_, place)| *place));
        for protected in &scope.protected {
            let slots = protected.registers.iter();
            places.extend(slots.map(|(_, slot)| DescribedPlace::Tagged(*slot)));
        }
    }
    let mut always = reached(point, &places);
    always.extend(header);
    let retained = point
        .scopes
        .iter()
        .filter_map(|scope| scope.retained.as_ref())
        .map(|retained| {
            let places: Vec<DescribedPlace> =
                retained.registers.iter().map(|(_, place)| *place).collect();
            let words = reached(point, &places);
            (retained.noted, words.difference(&always).copied().collect())
        })
        .filter(|(_, words): &(_, BTreeSet<FrameSlot>)| !words.is_empty())
        .collect();
    (always, retained)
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
            let header: Vec<FrameSlot> = (0..1 + random.below(2))
                .map(|_| FrameSlot(random.number()))
                .collect();
            let again = random_point(&mut random, &callers);
            let delivered = random
                .one_in(2)
                .then(|| random_point(&mut random, &callers));
            writer.add(&again, delivered.as_ref(), &header);
            written.push((again, delivered, header));
        }
        let mut sites = Vec::new();
        let mut returns = Vec::new();
        let mut offset = 0;
        let mut expected = Vec::new();
        for (number, (again, delivered, header)) in written.iter().enumerate() {
            let number = u32::try_from(number).expect("few");
            for way in [None, delivered.as_ref()] {
                offset += 1 + u32::try_from(random.below(1000)).expect("small");
                sites.push((offset, number));
                if way.is_some() {
                    returns.push(offset);
                }
                expected.push((offset, way.unwrap_or(again), way.map(|_| again), header));
            }
        }
        // The code hands its addresses over in the order it was emitted.
        sites.reverse();
        let descriptions = Descriptions::of_code(writer.finish(), &sites, &returns);
        for (offset, here, refused, header) in expected {
            assert_eq!(descriptions.point(offset).as_ref(), Some(here));
            assert_eq!(descriptions.refused(offset).as_ref(), refused);
            let (always, retained) = tagged_words(here, header);
            assert_eq!(always_tagged(&descriptions, offset), always);
            assert_eq!(conditionally_tagged(&descriptions, offset), retained);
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
        retained: None,
        retains: false,
        registers: (14..400)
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
            writer.add(point, None, &[FrameSlot(1)]);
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
/// and at the entry, as the stress mode `FORCE_DEOPTS` compiles, so that every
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
        let at_entry = points.get(number).is_none();
        assert_eq!(point.result == ResultKind::Entered, at_entry);
        assert!(at_entry || point.result == ResultKind::None);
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
/// still needs there where it made no block naming its registers by
/// reference -- before its instruction runs, or while its callee does --
/// and no other, the temporaries of an inlined block whose stretch has
/// ended left out as the collector's pre-pass drops them. A copy that makes
/// no such block lists no more; one that does, whose run decides, lists
/// beside them exactly those the other answer keeps too; and one whose ways
/// are kept apart lists those of its way's answer.
// spec: vm.activation.dead-registers-nilled
// spec: runtime.memory.variable-lifetime
#[test]
fn a_description_lists_the_registers_the_rule_keeps_and_no_other() {
    let mut points = 0;
    let mut fewer_in_a_call = 0;
    let mut kept_for_a_block = 0;
    let mut retaining_points = 0;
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
            let makes_by_reference = snapshot
                .instructions
                .iter()
                .any(crate::jit::optimizing::snapshot::SnapshotInstruction::retains);
            let register_count =
                u16::try_from(snapshot.register_count()).expect("a register count");
            let tree = SnapshotTree::alone(snapshot);
            let copies: Vec<OptimizedBody> = (SPECULATIONS.into_iter())
                .flat_map(|speculation| [(speculation, 0), (speculation, 2_000)])
                .filter_map(|(speculation, limit)| {
                    let _limit = crate::jit::optimizing::plan::SplitUpTo::new(limit);
                    compiled(&tree, Abi::host(), speculation)
                })
                .collect();
            let header = code.argument_count..code.argument_count + HEADER_REGISTERS;
            let kept = |program_counter: u32, asked: Asked| -> Vec<u16> {
                let answers = code
                    .answer_registers_at(
                        &code.instructions(),
                        &[(program_counter, asked)],
                        u64::MAX,
                    )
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
            let numbers = |registers: &[(u16, DescribedPlace)]| -> Vec<u16> {
                registers.iter().map(|(register, _)| *register).collect()
            };
            let mut held = |point: &Point, asked: &dyn Fn(bool) -> Asked| {
                let [scope] = &point.scopes[..] else {
                    panic!("a body alone is one scope");
                };
                assert!(point.objects.is_empty());
                // At its entry the exit fills the registers past the header.
                let is_named = |register: &u16| {
                    point.result != ResultKind::Entered || *register < header.start
                };
                assert!(!scope.retains || makes_by_reference);
                assert!(!(scope.retains && scope.retained.is_some()));
                retaining_points += usize::from(scope.retains);
                let mut without = kept(scope.program_counter, asked(scope.retains));
                without.retain(is_named);
                assert_eq!(numbers(&scope.registers), without);
                if let Some(retained) = &scope.retained {
                    let mut only = kept(scope.program_counter, asked(true));
                    only.retain(|register| is_named(register) && !without.contains(register));
                    assert_eq!(numbers(&retained.registers), only);
                    kept_for_a_block += only.len();
                }
                without.len()
            };
            for optimized in &copies {
                // Every point of the copy says the same: whether its run
                // decides which registers a block keeps.
                let decides = |offset: u32| {
                    let point = optimized.descriptions.point(offset);
                    point.expect("described").scopes[0].retained.is_some()
                };
                let first = optimized
                    .sites
                    .first()
                    .is_some_and(|(offset, _)| decides(*offset));
                assert!(!first || (optimized.reifies && makes_by_reference));
                assert!((optimized.sites.iter()).all(|(offset, _)| decides(*offset) == first));
                for (offset, _) in &optimized.sites {
                    let descriptions = &optimized.descriptions;
                    let point = descriptions.point(*offset).expect("described");
                    let before = |retaining| Asked::Before { retaining };
                    match descriptions.refused(*offset) {
                        None => {
                            held(&point, &before);
                        }
                        Some(refused) => {
                            let before = held(&refused, &before);
                            let within = held(&point, &|retaining| Asked::InSend { retaining });
                            fewer_in_a_call += usize::from(within < before);
                        }
                    }
                    points += 1;
                }
            }
        }
    });
    assert!(points > 10_000, "only {points} points");
    assert!(fewer_in_a_call > 100, "{fewer_in_a_call} calls drop one");
    assert!(kept_for_a_block > 100, "only {kept_for_a_block} registers");
    assert!(retaining_points > 100, "only {retaining_points} points");
}

/// `run` hands `apply:` a block that copies nothing, then one that copies
/// `offset`.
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

/// `apply:` inlined, and the block it is handed, which is never made:
/// while the block runs, its home keeps `offset`, which no instruction of
/// the home reads any more, and the block is an object over that register.
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_running_block_s_captured_values_are_listed_at_its_home() {
    let tree = crate::jit::optimizing::tree_of_run(CAPTURES, "run");
    let optimized = compiled(&tree, Abi::host(), Speculation::Traps).expect("compiles");
    assert_eq!(optimized.eliminated.len(), 2);
    let mut found = 0;
    for (offset, _) in &optimized.sites {
        let point = optimized.descriptions.point(*offset).expect("described");
        let Some(DescribedPlace::Virtual(number)) = point.scopes[0].runs else {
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
        // Both blocks are `run`'s, the body's own scope's.
        let captures = tree
            .root
            .instructions
            .iter()
            .find_map(|instruction| match instruction {
                SnapshotInstruction::MakeClosure { block, copied, .. } if block == code_id => {
                    Some(copied)
                }
                _ => None,
            })
            .expect("the home makes the block");
        assert_eq!(copied.len(), captures.len());
        let [captured] = captures[..] else {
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
        assert_eq!((captured, *place), copied[0]);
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
    // A body the stress mode `PATCH_STATEMENTS` or `STEP_DEBUGGER` patched is
    // not optimized.
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
    }
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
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

/// A tree's graph and what the compile says of it, for descriptions
/// written again with one of them changed.
struct Replayed {
    graph: Graph,
    lives: Intervals,
    allocation: Allocation,
    right: Metadata,
    /// The words the map holds beside those the places name.
    header: Vec<FrameSlot>,
}

/// One point as it is written: the point run again, the point its call
/// returns to, and the header's words.
type Written = (Point, Option<Point>, Vec<FrameSlot>);

impl Replayed {
    fn of_tree(tree: &SnapshotTree) -> Replayed {
        let speculation = Speculation::Traps;
        let plan = crate::jit::optimizing::plan::plan(tree, speculation);
        let mut graph = crate::jit::optimizing::build::build_inlined_copy(tree, &plan, speculation)
            .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        crate::jit::optimizing::represent::choose_representations(&mut graph, speculation);
        assert!(graph.scopes.iter().all(|scope| scope.evidence.is_some()));
        let lives = intervals(&graph, &block_order(&graph));
        let allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::host()));
        let right = metadata(&graph, &allocation);
        let argument_count = tree.root.facts.argument_count;
        let mut header = Vec::new();
        if graph.own_class == OwnClass::Held {
            header.push(FrameSlot(Heap::current_class_register(argument_count)));
        }
        if graph.reifying {
            let reified = Heap::machine_divorce(argument_count).reified_register;
            header.push(FrameSlot(reified));
        }
        Replayed {
            graph,
            lives,
            allocation,
            right,
            header,
        }
    }

    /// What the replay says once the plan names `register` of `scope`,
    /// before the instruction at `program_counter`, as holding `block`,
    /// everything the compile writes from that written again.
    fn verified_naming(
        &self,
        (scope, program_counter): (ScopeId, u32),
        register: u16,
        block: EliminatedId,
    ) -> Result<(), VerifyError> {
        let mut graph = self.graph.clone();
        let tables = &mut graph.scopes[scope.0 as usize].by_counter;
        tables.name_block(program_counter, register, block);
        let lives = intervals(&graph, &block_order(&graph));
        let allocation = allocate(&graph, &lives, &Roles::of_abi(Abi::host()));
        let wrong = metadata(&graph, &allocation);
        verify_allocation(&graph, &allocation, &wrong, &lives)
    }

    /// The number of each description, the entry's last.
    fn numbers(&self) -> std::ops::Range<usize> {
        0..self.right.points.len() + 1
    }

    fn written(&self, number: usize) -> Written {
        let mut unplaced = self.header.clone();
        if let Some(point) = self.allocation.points.get(number) {
            unplaced.extend(&point.word_slots);
        }
        let point = |way| self.right.descriptions.point(number, way);
        (
            point(Way::Again).expect("a point"),
            point(Way::Delivered),
            unplaced,
        )
    }

    /// What the replay says of the descriptions with the one numbered
    /// `changed` as `change` leaves it.
    fn verified(&self, changed: usize, change: &dyn Fn(&mut Written)) -> Result<(), VerifyError> {
        let mut writer = DescriptionWriter::default();
        for number in self.numbers() {
            let mut written = self.written(number);
            if number == changed {
                change(&mut written);
            }
            let (again, delivered, header) = written;
            writer.add(&again, delivered.as_ref(), &header);
        }
        let wrong = Metadata {
            points: self.right.points.clone(),
            descriptions: writer.finish(),
        };
        verify_allocation(&self.graph, &self.allocation, &wrong, &self.lives)
    }

    /// Holds the replay to refusing `change` wherever it changes the
    /// description, and answers where that was.
    fn refuses(&self, what: &str, change: &dyn Fn(&mut Written)) -> usize {
        let (refused, taken) = self.held_to(what, change);
        assert_eq!(taken, 0, "{what} is taken");
        refused
    }

    /// How many of the descriptions `change` changes the replay refuses,
    /// and how many it takes.
    fn held_to(&self, what: &str, change: &dyn Fn(&mut Written)) -> (usize, usize) {
        let (mut refused, mut taken) = (0, 0);
        for number in self.numbers() {
            let right = self.written(number);
            let mut wrong = right.clone();
            change(&mut wrong);
            if wrong == right {
                continue;
            }
            match self.verified(number, change) {
                Ok(()) => taken += 1,
                Err(VerifyError::DescriptionDisagrees { .. }) => refused += 1,
                Err(other) => panic!("{what} at {number}: {other:?}"),
            }
        }
        assert!(refused > 0, "{what} is refused nowhere");
        (refused, taken)
    }
}

/// The replay reads every description back and refuses one that lists a
/// register too few, a value in another's word, another program counter or
/// another way to go on, that leaves a header word out of its map, or
/// that is missing where a call returns.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn the_replay_refuses_a_description_that_is_not_the_frame_s() {
    let sends = SnapshotTree::alone(
        crate::jit::optimizing::corpus_of_bodies()
            .into_iter()
            .find(|snapshot| {
                snapshot
                    .instructions
                    .iter()
                    .any(|instruction| instruction.calls())
            })
            .expect("a body that sends"),
    );
    let replayed = Replayed::of_tree(&sends);
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let class = replayed.header[0];
    let everywhere = replayed.numbers().len();
    let refuses = |what, change: &dyn Fn(&mut Written)| replayed.refuses(what, change);
    let count = refuses("a program counter", &|(again, _, _)| {
        again.scopes[0].program_counter += 1;
    });
    assert_eq!(count, everywhere);
    let count = refuses("a way to go on", &|(again, _, _)| {
        again.scopes[0].resumes = Resumes::Deliver;
    });
    assert_eq!(count, everywhere);
    let count = refuses("a receiver", &|(again, _, _)| {
        again.scopes[0].receiver = DescribedPlace::Tagged(class);
    });
    assert_eq!(count, everywhere);
    let count = refuses("a map without the class", &|(_, _, header)| header.clear());
    assert_eq!(count, everywhere);
    refuses("a register too few", &|(again, _, _)| {
        again.scopes[0].registers.pop();
    });
    refuses("a call's return left out", &|(_, delivered, _)| {
        *delivered = None;
    });
    refuses("a call's value nowhere", &|(_, delivered, _)| {
        if let Some(delivered) = delivered {
            delivered.result = ResultKind::None;
        }
    });
    // A frame's object, of a copy that makes a block, and a block's closure.
    let reifying = Replayed::of_tree(&SnapshotTree::alone(
        crate::jit::optimizing::tree_of_run(COUNTS, "run").root,
    ));
    assert_eq!(reifying.verified(0, &|_| {}), Ok(()));
    let count = reifying.refuses("a map without the frame object", &|(_, _, header)| {
        header.truncate(1);
    });
    assert_eq!(count, reifying.numbers().len());
    let block = crate::jit::optimizing::tree_of_run(COUNTS, "run")
        .blocks
        .into_values()
        .next()
        .expect("a block");
    let block = Replayed::of_tree(&SnapshotTree::alone(block));
    assert_eq!(block.verified(0, &|_| {}), Ok(()));
    let count = block.refuses("a block without its closure", &|(again, _, _)| {
        again.scopes[0].runs = None;
    });
    assert_eq!(count, block.numbers().len());
}

/// Moves the first of `from` to `into`, both ascending.
fn move_register(from: &mut Vec<(u16, DescribedPlace)>, into: &mut Vec<(u16, DescribedPlace)>) {
    if !from.is_empty() {
        into.push(from.remove(0));
        into.sort_unstable_by_key(|(register, _)| *register);
    }
}

/// Of an inlining tree with a block the compile eliminated and never
/// makes, it refuses another number or home for the block, another value
/// copied, two scopes in each other's place, and a register only the block
/// keeps listed as if the frame kept it always, or the other way round.
// spec: vm.machine.optimized-frame-is-interpreters
// spec: runtime.memory.variable-lifetime
#[test]
fn the_replay_refuses_a_description_of_scopes_that_are_not_the_frame_s() {
    let _limit = crate::jit::optimizing::plan::SplitUpTo::new(0);
    let replayed = Replayed::of_tree(&crate::jit::optimizing::tree_of_run(COUNTS, "run"));
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let refuses = |what, change: &dyn Fn(&mut Written)| replayed.refuses(what, change);
    refuses("a block's scope without its closure", &|(again, _, _)| {
        again.scopes[0].runs = None;
    });
    refuses("a closure in a scope of no block", &|(again, _, _)| {
        let own = again.scopes.last_mut().expect("a scope");
        own.runs = Some(own.receiver);
    });
    refuses("a home that is no home", &|(again, _, _)| {
        let innermost = again.scopes[0].scope;
        for VirtualObject::Block { home, .. } in &mut again.objects {
            *home = innermost;
        }
    });
    refuses("two scopes swapped", &|(again, _, _)| {
        if again.scopes.len() > 1 {
            again.scopes.swap(0, 1);
        }
    });
    refuses("a block's register kept always", &|(again, _, _)| {
        for scope in &mut again.scopes {
            if let Some(retained) = &mut scope.retained {
                move_register(&mut retained.registers, &mut scope.registers);
            }
        }
    });
    refuses("a register kept for a block alone", &|(again, _, _)| {
        for scope in &mut again.scopes {
            if let Some(retained) = &mut scope.retained {
                move_register(&mut scope.registers, &mut retained.registers);
            }
        }
    });
    refuses("a block's register left out", &|(again, _, _)| {
        for scope in &mut again.scopes {
            if let Some(retained) = &mut scope.retained {
                retained.registers.clear();
            }
        }
    });
    refuses("another word for the block", &|(again, _, _)| {
        for scope in &mut again.scopes {
            if let Some(retained) = &mut scope.retained {
                retained.noted.slot.0 += 1;
            }
        }
    });
    refuses("another bit for the block", &|(again, _, _)| {
        for scope in &mut again.scopes {
            if let Some(retained) = &mut scope.retained {
                retained.noted.bit += 1;
            }
        }
    });
    refuses("a scope that says nothing of its block", &|(
        again,
        _,
        _,
    )| {
        for scope in &mut again.scopes {
            scope.retained = None;
        }
    });
    let captures = Replayed::of_tree(&crate::jit::optimizing::tree_of_run(CAPTURES, "run"));
    assert_eq!(captures.verified(0, &|_| {}), Ok(()));
    captures.refuses("another value copied", &|(again, _, _)| {
        let own = again.scopes[again.scopes.len() - 1].receiver;
        for VirtualObject::Block { copied, .. } in &mut again.objects {
            for (_, place) in copied {
                *place = own;
            }
        }
    });
    captures.refuses("a value copied from another register", &|(again, _, _)| {
        for VirtualObject::Block { copied, .. } in &mut again.objects {
            for (register, _) in copied {
                *register += 1;
            }
        }
    });
    captures.refuses("no value copied", &|(again, _, _)| {
        for VirtualObject::Block { copied, .. } in &mut again.objects {
            copied.clear();
        }
    });
}

/// A description names the word a scope notes its block in only where the
/// code has written it: of a graph whose inlined scope never clears its,
/// which no push wrote, the replay refuses the scope's first point.
// spec: runtime.memory.variable-lifetime
#[test]
fn the_replay_refuses_a_word_no_way_there_wrote() {
    let _limit = crate::jit::optimizing::plan::SplitUpTo::new(0);
    const NESTED: &str = indoc! {"
        class Nested = (
          | keeper = Keeper new. |
        ) (
          class Keeper = () (
            public ifTrue: block = (
              ^block value
            )
          )
          public counts = (
            | count |
            count:: 1.
            keeper ifTrue: [count:: count + 1].
            ^3
          )
          public run = (
            ^self counts
          )
        )
    "};
    let mut replayed = Replayed::of_tree(&crate::jit::optimizing::tree_of_run(NESTED, "run"));
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let mut cleared = 0;
    for node in replayed
        .graph
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.nodes)
    {
        if let Node::NoteRetained { retained, .. } = node
            && !*retained
        {
            *retained = true;
            cleared += 1;
        }
    }
    assert_eq!(cleared, 1, "the inlined scope alone clears its word");
    assert!(matches!(
        replayed.verified(0, &|_| {}),
        Err(VerifyError::DescriptionDisagrees { .. })
    ));
}

/// A register the plan names as a block the compile eliminated, where the
/// replay knows the value it holds for another, is refused: an exit would
/// make a block there, in the place of the program's value.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn the_replay_refuses_a_value_described_as_an_eliminated_block() {
    const BESIDE: &str = indoc! {"
        class Beside = () (
          public apply: block = (
            ^block value
          )
          public run = (
            | count |
            count:: 5.
            ^(self apply: [1]) + count
          )
        )
    "};
    let replayed = Replayed::of_tree(&crate::jit::optimizing::tree_of_run(BESIDE, "run"));
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let mut named = BTreeSet::new();
    for scope in replayed.right.points.iter().flat_map(|point| &point.scopes) {
        for (register, location) in &scope.locations {
            let holds_a_block = matches!(location, Location::EliminatedBlock(_));
            if *register >= HEADER_REGISTERS && !holds_a_block {
                named.insert((scope.scope.0, scope.program_counter, *register));
            }
        }
    }
    let refused = named
        .iter()
        .filter(|(scope, program_counter, register)| {
            let said = replayed.verified_naming(
                (ScopeId(*scope), *program_counter),
                *register,
                EliminatedId(0),
            );
            match said {
                Ok(()) => false,
                Err(VerifyError::DescriptionDisagrees { .. }) => true,
                Err(other) => panic!("{scope} {program_counter} {register}: {other:?}"),
            }
        })
        .count();
    assert!(refused > 0, "of {named:?} none is refused");
    assert_eq!(refused, named.len(), "of {named:?}");
}

/// Of a graph whose loop keeps `Float64`s in raw slots across its calls,
/// it refuses a value in another's raw slot and one named by its word.
// spec: vm.machine.optimized-frame-is-interpreters
#[test]
fn the_replay_refuses_a_description_of_floats_that_are_not_the_frame_s() {
    const FLOATS: &str = indoc! {"
        class Floats = () (
          public seen: value at: index = (
            ^index
          )
          public run = (
            | sum step index |
            sum:: 0.5.
            step:: 0.25.
            index:: 0.
            [index < 40] whileTrue: [
              sum:: sum + step.
              step:: step * 1.5.
              self seen: sum at: index.
              index:: index + 1.
            ].
            ^sum + step
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(FLOATS, "run");
    let replayed = Replayed::of_tree(&tree);
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let each = |point: &mut Point, change: &dyn Fn(&mut DescribedPlace)| {
        for scope in &mut point.scopes {
            for (_, place) in &mut scope.registers {
                change(place);
            }
        }
    };
    replayed.refuses("another raw slot", &|(again, _, _)| {
        each(again, &|place| {
            if let DescribedPlace::Raw(raw) = place {
                raw.0 ^= 1;
            }
        });
    });
    replayed.refuses("a word for a raw slot", &|(again, _, _)| {
        let scope = again.scopes.last_mut().expect("the frame's own scope");
        for (register, place) in &mut scope.registers {
            if let DescribedPlace::Raw(_) = place {
                *place = DescribedPlace::Tagged(FrameSlot(*register));
            }
        }
    });
}

/// A loop that stores an unchanged `Float64` across a call.
const STORED: &str = indoc! {"
    class Stored = Object new () (
      public down: count = (
        count = 0 ifTrue: [^count].
        ^self down: count - 1
      )
      public run = (
        | store = Array new: 1. large = 1.0e200 * 1.0e100. index ::= 0. |
        [index < 40] whileTrue: [
          self down: 9.
          store at: 1 put: large.
          index:: index + 1.
        ].
        ^store at: 1
      )
    )
"};

/// Of a graph whose loop stores an unchanged `Float64` across a call, it
/// refuses a map that leaves out the slot the value's cached word lies in,
/// which a collection the frame stands through would leave stale.
// spec: vm.machine.float-shadow
// spec: vm.machine.standing-frames
#[test]
fn the_replay_refuses_a_map_without_a_cached_word() {
    let tree = crate::jit::optimizing::tree_of_run(STORED, "run");
    let replayed = Replayed::of_tree(&tree);
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let header = &replayed.header;
    // A slot a place names too is in the map all the same.
    replayed.refuses("a cached word's slot", &|(again, delivered, unplaced)| {
        let named: Vec<FrameSlot> = (std::iter::once(&*again).chain(&*delivered))
            .flat_map(|point| &point.scopes)
            .flat_map(|scope| {
                let registers = scope.registers.iter().map(|(_, place)| place);
                registers.chain([&scope.receiver])
            })
            .filter_map(|place| match place {
                DescribedPlace::Tagged(slot) => Some(*slot),
                _ => None,
            })
            .collect();
        unplaced.retain(|slot| header.contains(slot) || named.contains(slot));
    });
    // The allocation says it first, of a call, a poll and a trap alike.
    let refused = |change: &dyn Fn(&mut crate::jit::optimizing::allocate::Allocation) -> bool| {
        let mut allocation = replayed.allocation.clone();
        assert!(change(&mut allocation), "a slot holds a cached word");
        let described = metadata(&replayed.graph, &allocation);
        let checked = verify_allocation(&replayed.graph, &allocation, &described, &replayed.lives);
        assert!(
            matches!(checked, Err(VerifyError::Misplaced { .. })),
            "{checked:?}"
        );
    };
    refused(&|allocation| {
        let mut points = allocation.points.iter_mut();
        let point = points.find(|point| !point.word_slots.is_empty());
        point.is_some_and(|point| point.word_slots.pop().is_some())
    });
    refused(&|allocation| {
        let mut stops = allocation.standing_at.values_mut();
        let stop = stops.find(|stop| !stop.words.is_empty());
        stop.is_some_and(|stop| stop.words.pop().is_some())
    });
}

/// It refuses a call, a poll and a trap that name to the collector a raw
/// slot that holds a `Float64`'s bits, or nothing: the collector would trace
/// whatever they are.
// spec: vm.machine.float-shadow
// spec: vm.machine.raw-area
// spec: vm.machine.standing-frames
#[test]
fn the_replay_refuses_a_slot_named_without_a_word() {
    use crate::jit::optimizing::liveness::PointKind;

    let tree = crate::jit::optimizing::tree_of_run(STORED, "run");
    let replayed = Replayed::of_tree(&tree);
    let allocation = &replayed.allocation;
    let area = u16::try_from(allocation.area).expect("a small frame");
    let doubles: Vec<FrameSlot> = (0..)
        .map(crate::jit::optimizing::graph::ValueId)
        .zip(&allocation.slot_of)
        .filter(|(value, _)| replayed.graph.is_float(*value))
        .filter_map(|(_, slot)| slot.map(|slot| FrameSlot(area + slot)))
        .collect();
    assert!(!doubles.is_empty(), "a Float64 lies in the raw area");
    // Past the area's last slot nothing is ever stored.
    let empty = FrameSlot(area + allocation.slots);
    let mut refused = [0; 3];
    for (index, point) in allocation.points.iter().enumerate() {
        for slot in doubles.iter().copied().chain([empty]) {
            let mut changed = allocation.clone();
            let (kind, named) = match point.kind {
                PointKind::Frame { .. } => (0, &mut changed.points[index].word_slots),
                PointKind::Poll | PointKind::Trap { .. } => {
                    let standing = changed.standing_at.get_mut(&point.position);
                    let named = &mut standing.expect("the point's words").words;
                    (if point.kind == PointKind::Poll { 1 } else { 2 }, named)
                }
            };
            if named.contains(&slot) {
                continue;
            }
            named.push(slot);
            let described = metadata(&replayed.graph, &changed);
            let checked = verify_allocation(&replayed.graph, &changed, &described, &replayed.lives);
            assert_eq!(
                checked,
                Err(VerifyError::NamedWithoutWord {
                    slot: slot.0,
                    position: point.position
                })
            );
            refused[kind] += 1;
        }
    }
    assert!(
        refused.iter().all(|count| *count > 0),
        "a call, a poll and a trap: {refused:?}"
    );
}

/// Of a trap that leaves values in machine registers, it refuses a
/// register that is another's, of either kind, and a word where the value
/// lies in a register alone.
// spec: vm.machine.optimized-frame-is-interpreters
// spec: vm.machine.registers-held-between-frame-nodes
#[test]
fn the_replay_refuses_a_register_that_is_not_the_value_s() {
    const COUNTS_AND_SUMS: &str = indoc! {"
        class Counts = () (
          public run = (
            | sum index total |
            sum:: 0.5.
            index:: 0.
            total:: 0.
            [index < 40] whileTrue: [
              sum:: sum * 1.5.
              total:: total + index.
              index:: index + 1.
            ].
            ^sum + total
          )
        )
    "};
    let tree = crate::jit::optimizing::tree_of_run(COUNTS_AND_SUMS, "run");
    let replayed = Replayed::of_tree(&tree);
    assert_eq!(replayed.verified(0, &|_| {}), Ok(()));
    let each = |point: &mut Point, change: &dyn Fn(u16, &mut DescribedPlace)| {
        for (register, place) in &mut point.scopes[0].registers {
            change(*register, place);
        }
    };
    replayed.refuses("another machine register", &|(again, _, _)| {
        each(again, &|_, place| {
            if let DescribedPlace::Register(number) = place {
                *number ^= 1;
            }
        });
    });
    replayed.refuses("another float register", &|(again, _, _)| {
        each(again, &|_, place| {
            if let DescribedPlace::FloatRegister(number) = place {
                *number ^= 1;
            }
        });
    });
    replayed.refuses("the word of a value in a register", &|(again, _, _)| {
        each(again, &|register, place| {
            if matches!(
                place,
                DescribedPlace::Register(_) | DescribedPlace::FloatRegister(_)
            ) {
                *place = DescribedPlace::Tagged(FrameSlot(register));
            }
        });
    });
}

/// The words the map at `offset` holds whichever blocks the frame made.
fn always_tagged(descriptions: &Descriptions, offset: u32) -> BTreeSet<FrameSlot> {
    descriptions
        .tagged_slots(offset)
        .expect("a map")
        .always
        .slots()
        .collect()
}

/// The words the map at `offset` holds only where a scope's word says so.
fn conditionally_tagged(
    descriptions: &Descriptions,
    offset: u32,
) -> Vec<(NotedWord, BTreeSet<FrameSlot>)> {
    descriptions
        .tagged_slots(offset)
        .expect("a map")
        .retained()
        .map(|(noted, words)| (noted, words.slots().collect()))
        .collect()
}

/// The bodies of blocks of `run` in `source` that `picks` one instruction
/// of, each compiled alone, as the block it is.
fn blocks_with(
    source: &str,
    picks: impl Fn(&crate::jit::optimizing::snapshot::SnapshotInstruction) -> bool,
) -> Vec<(u16, OptimizedBody)> {
    crate::jit::optimizing::tree_of_run(source, "run")
        .blocks
        .into_values()
        .filter(|block| block.instructions.iter().any(&picks))
        .map(|block| {
            assert_eq!(block.facts.kind, CodeKind::Block);
            let argument_count = block.facts.argument_count;
            let tree = SnapshotTree::alone(block);
            let optimized = compiled(&tree, Abi::host(), Speculation::None).expect("compiles");
            (argument_count, optimized)
        })
        .collect()
}

/// The offsets of `optimized`'s calls, each a send whose value is awaited.
fn calls_of(optimized: &OptimizedBody) -> Vec<u32> {
    optimized
        .returns
        .iter()
        .map(|(label, _)| optimized.code.label_offsets[label.index()].expect("bound"))
        .collect()
}

/// Holds every point of a block's own copy to saying where its closure
/// lies.
fn its_closure_is_listed(argument_count: u16, optimized: &OptimizedBody) {
    let operand = FrameSlot(Heap::operand_register(argument_count));
    assert!(!calls_of(optimized).is_empty(), "the block sends");
    for (offset, _) in &optimized.sites {
        assert!(
            always_tagged(&optimized.descriptions, *offset).contains(&operand),
            "the closure is not traced at {offset}"
        );
        let point = optimized.descriptions.point(*offset).expect("described");
        let own = point.scopes.last().expect("the body's own scope");
        assert_eq!(own.runs, Some(DescribedPlace::Tagged(operand)));
    }
}

/// A block that sends and then reads a local of its home finds the home by
/// its closure, after the call: the closure's word is traced and named.
// spec: vm.machine.observers-after-exit
#[test]
fn a_block_that_reads_an_outer_local_after_a_send_lists_its_closure() {
    const READS: &str = indoc! {"
        class Reads = (
          | keeper = Keeper new. |
        ) (
          class Keeper = () (
            public ifTrue: block = (
              ^block value
            )
          )
          public nothing = (
            ^nil
          )
          public run = (
            | count |
            count:: 1.
            keeper ifTrue: [
              self nothing.
              count:: count + 1
            ].
            ^count
          )
        )
    "};
    let blocks = blocks_with(READS, |instruction| {
        matches!(
            instruction,
            crate::jit::optimizing::snapshot::SnapshotInstruction::LoadOuterLocal { .. }
        )
    });
    assert_eq!(blocks.len(), 1);
    for (argument_count, optimized) in &blocks {
        its_closure_is_listed(*argument_count, optimized);
    }
}

/// A block that sends and then returns from its home finds the home by its
/// closure too.
// spec: vm.machine.observers-after-exit
#[test]
fn a_block_that_returns_non_locally_after_a_send_lists_its_closure() {
    const RETURNS: &str = indoc! {"
        class Returns = () (
          public nothing = (
            ^nil
          )
          public run = (
            | leaver |
            leaver:: [
              self nothing.
              ^7
            ].
            leaver value.
            ^8
          )
        )
    "};
    let blocks = blocks_with(RETURNS, |instruction| {
        matches!(
            instruction,
            crate::jit::optimizing::snapshot::SnapshotInstruction::NonLocalReturn { .. }
        )
    });
    assert_eq!(blocks.len(), 1);
    for (argument_count, optimized) in &blocks {
        its_closure_is_listed(*argument_count, optimized);
    }
}

/// `tree`'s copy, which makes a block over its frame, with an exit at every
/// point.
fn reifying_copy_of(tree: &SnapshotTree) -> OptimizedBody {
    let mut macro_assembler = MacroAssembler::new(Abi::host());
    macro_assembler.set_deoptimize_by_countdown(true);
    macro_assembler.set_count_down_at_entry(true);
    let copy = crate::jit::optimizing::compile_tree_explained(
        tree,
        macro_assembler,
        role_of(&tree.root),
        false,
        Speculation::Traps,
    )
    .0
    .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
    assert!(copy.reifies, "it makes a block");
    copy
}

/// `count` is read by nothing past the block that assigns it but by that
/// block, which `keeper`, no Boolean, is handed.
const COUNTS: &str = indoc! {"
    class Counts = (
      | keeper = Keeper new. |
    ) (
      class Keeper = () (
        public ifTrue: block = (
          ^block value
        )
      )
      public nothing = (
        ^nil
      )
      public run = (
        | count turn |
        count:: 1.
        turn:: 0.
        [turn < 3] whileTrue: [turn:: turn + 1].
        self nothing.
        keeper ifTrue: [count:: count + 1].
        self nothing.
        turn:: 0.
        [turn < 3] whileTrue: [turn:: turn + 1].
        ^turn
      )
    )
"};

/// A copy that makes a block over its frame reads the frame's object at its
/// return, after whatever it called: the reified word is traced in it, and
/// in no other copy, whose word holds what the stack held.
// spec: vm.activation.divorce-on-pop
#[test]
fn a_copy_that_makes_a_block_lists_its_frame_object_and_no_other_does() {
    let tree = SnapshotTree::alone(crate::jit::optimizing::tree_of_run(COUNTS, "run").root);
    let reified = FrameSlot(Heap::machine_divorce(0).reified_register);
    let reifying = reifying_copy_of(&tree);
    assert!(!calls_of(&reifying).is_empty());
    for (offset, _) in &reifying.sites {
        assert!(always_tagged(&reifying.descriptions, *offset).contains(&reified));
    }
    // Inlined, the send that takes the block eliminates it.
    let tree = crate::jit::optimizing::tree_of_run(COUNTS, "run");
    let lean = compiled(&tree, Abi::host(), Speculation::Traps).expect("compiles");
    assert!(!lean.reifies);
    for (offset, _) in &lean.sites {
        assert!(!always_tagged(&lean.descriptions, *offset).contains(&reified));
    }
}

/// The register of `run`'s local that is its `number`th.
const fn local(number: u16) -> u16 {
    HEADER_REGISTERS + number
}

/// The run of a copy that makes a block over its frame decides whether its
/// frame made the block that names `count` by reference, so its points say
/// both: the register is kept only where the flags word says a block was made,
/// before the block is made and after.
// spec: runtime.memory.variable-lifetime
#[test]
fn a_copy_keeps_a_block_s_register_only_where_its_frame_made_the_block() {
    let _limit = crate::jit::optimizing::plan::SplitUpTo::new(0);
    let tree = SnapshotTree::alone(crate::jit::optimizing::tree_of_run(COUNTS, "run").root);
    let made_at = tree
        .root
        .instructions
        .iter()
        .position(|instruction| instruction.retains())
        .expect("a block by reference");
    let reifying = reifying_copy_of(&tree);
    let divorce = Heap::machine_divorce(0);
    let noted = NotedWord {
        slot: FrameSlot(divorce.flags_register),
        bit: u8::try_from(divorce.retains_registers_bit.trailing_zeros()).expect("a bit"),
    };
    let count = (local(0), DescribedPlace::Tagged(FrameSlot(local(0))));
    let mut after = 0;
    for (offset, _) in &reifying.sites {
        let point = reifying.descriptions.point(*offset).expect("described");
        let [scope] = &point.scopes[..] else {
            panic!("one scope");
        };
        let retained = scope.retained.as_ref().expect("the run decides");
        assert_eq!(retained.noted, noted);
        if scope.program_counter as usize > made_at {
            assert!(!scope.registers.contains(&count), "{scope:?}");
            assert!(retained.registers.contains(&count), "{scope:?}");
            assert!(!always_tagged(&reifying.descriptions, *offset).contains(&FrameSlot(local(0))));
            assert!(
                conditionally_tagged(&reifying.descriptions, *offset)
                    .iter()
                    .any(|(said, words)| *said == noted && words.contains(&FrameSlot(local(0))))
            );
            after += 1;
        }
    }
    assert!(after > 0);
}

/// A scope whose block the compile eliminated notes at run time whether it
/// made it: a point before it made it and one after name the same word and
/// the registers only that block reads.
// spec: runtime.memory.variable-lifetime
#[test]
fn a_scope_that_notes_a_block_lists_what_only_the_block_keeps_apart() {
    let _limit = crate::jit::optimizing::plan::SplitUpTo::new(0);
    let tree = crate::jit::optimizing::tree_of_run(COUNTS, "run");
    let made_at = tree
        .root
        .instructions
        .iter()
        .position(|instruction| instruction.retains())
        .expect("a block by reference");
    let optimized = compiled(&tree, Abi::host(), Speculation::Traps).expect("compiles");
    assert_eq!(optimized.eliminated.len(), 1);
    let divorce = Heap::machine_divorce(0);
    let noted = FrameSlot(divorce.flags_register);
    let (mut before, mut after) = (0, 0);
    for (offset, _) in &optimized.sites {
        let point = optimized.descriptions.point(*offset).expect("described");
        let own = point.scopes.last().expect("the body's own scope");
        let retained = own.retained.as_ref().expect("the scope notes");
        assert_eq!(retained.noted.slot, noted);
        if (own.program_counter as usize) < made_at {
            before += 1;
        } else if point.scopes.len() == 1 && own.program_counter as usize > made_at + 2 {
            let listed = |registers: &[(u16, DescribedPlace)]| {
                registers.iter().any(|(register, _)| *register == local(0))
            };
            assert!(!listed(&own.registers), "{own:?}");
            assert!(listed(&retained.registers), "{own:?}");
            after += 1;
        }
    }
    assert!(before > 0 && after > 0, "{before} before, {after} after");
}

/// A conditional whose receiver is a Boolean makes none of the blocks its
/// text writes: a copy whose code could make one keeps the local it names
/// past its last read only where the frame's run made it.
// spec: runtime.memory.variable-lifetime
#[test]
fn a_copy_lists_apart_the_register_a_conditional_s_block_would_keep() {
    let _limit = crate::jit::optimizing::plan::SplitUpTo::new(0);
    const CHOOSES: &str = indoc! {"
        class Chooses = () (
          public nothing = (
            ^nil
          )
          public run = (
            | kept |
            kept:: Object new.
            1 < 2 ifTrue: [kept:: Object new].
            self nothing.
            ^3
          )
        )
    "};
    let tree = SnapshotTree::alone(crate::jit::optimizing::tree_of_run(CHOOSES, "run").root);
    assert!(
        tree.root
            .instructions
            .iter()
            .any(|instruction| instruction.retains()),
        "the fallback makes a block by reference"
    );
    let optimized = compiled(&tree, Abi::host(), Speculation::None).expect("compiles");
    let last = calls_of(&optimized)
        .into_iter()
        .map(|offset| optimized.descriptions.point(offset).expect("described"))
        .max_by_key(|point| point.scopes[0].program_counter)
        .expect("the body sends");
    assert_eq!(last.scopes[0].registers, Vec::new());
    let retained = last.scopes[0].retained.as_ref().expect("the run decides");
    assert_eq!(
        retained.registers,
        vec![(local(0), DescribedPlace::Tagged(FrameSlot(local(0))))]
    );
}

/// Records of one hash that differ each keep a place of their own, whatever
/// their order, and one equal to the last written under its hash shares its
/// place: a record found by its hash alone would describe a point by
/// another's.
// spec: vm.machine.exit-writes-every-scope
#[test]
fn records_of_one_hash_are_told_apart() {
    const HASH: u64 = 7;
    let records: [&[u8]; 4] = [&[1, 2, 3], &[1, 2], &[4], &[1, 2, 3, 4]];
    let mut random = Random(HASH);
    let (mut written, mut starts) = (vec![9u8], IdentityMap::default());
    for step in 0..100 {
        let record = records[usize::from(random.number()) % records.len()];
        let length = written.len();
        let start = shared_or_added_under(HASH, &mut written, &mut starts, record) as usize;
        assert!(written[start..].starts_with(record), "step {step}");
        let shared = shared_or_added_under(HASH, &mut written, &mut starts, record) as usize;
        assert_eq!(shared, start, "step {step}: an equal one follows");
        assert!(written.len() <= length + record.len(), "step {step}");
    }
    // Under hashes of their own each is written once.
    let (mut written, mut starts) = (Vec::new(), IdentityMap::default());
    for _ in 0..3 {
        for record in records {
            shared_or_added(&mut written, &mut starts, record);
        }
    }
    assert_eq!(written.len(), records.concat().len());
}

/// Two maps that differ in which word holds its topmost slot, as those of a
/// frame of many registers do, have hashes of their own: with one between
/// them, a map that takes turns with the other would be written every time.
#[test]
fn maps_that_differ_in_a_topmost_slot_are_each_stored_once() {
    let (mut written, mut starts) = (Vec::new(), IdentityMap::default());
    let map_of = |slots: &[u16]| {
        let mut words = Vec::new();
        for slot in slots {
            add_slot(&mut words, FrameSlot(*slot));
        }
        words
    };
    let maps = [map_of(&[63, 200]), map_of(&[127, 200]), map_of(&[191, 200])];
    assert!(maps.iter().all(|map| map.len() == maps[0].len()));
    for _ in 0..3 {
        for map in &maps {
            let start = shared_or_added(&mut written, &mut starts, map) as usize;
            assert!(written[start..].starts_with(map));
        }
    }
    assert_eq!(written.len(), maps.concat().len());
}
