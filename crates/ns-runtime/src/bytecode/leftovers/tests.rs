#![expect(
    clippy::cast_possible_truncation,
    reason = "a test's values are small literals and lengths it built"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::*;
use crate::builtins::primitive::MirrorPrimitive;
use crate::bytecode::{CallSite, CompiledCode, Literal, jump_target, register_written, successors};
use crate::{Lowering, Symbol};

thread_local! {
    /// Lets the bodies that share room keep this many sets and no more
    /// (`KeptSets::shared_room`), for a test of a walk over more questions than a body has room for.
    pub(crate) static MOST_SETS_KEPT: Cell<Option<usize>> = const { Cell::new(None) };
    /// Answers a snapshot this many ranges of tainted registers and no more
    /// (`RegisterSets::answer`), for a test of a compile it refuses.
    pub(crate) static MOST_ANSWERED: Cell<Option<u64>> = const { Cell::new(None) };
    /// How many times this thread filled a body's sets.
    pub(crate) static FILLS: Cell<usize> = const { Cell::new(0) };
    /// How many frames this thread looked at for what a fill asks
    /// (`heap::fill_missing_sets`).
    pub(crate) static LOOKED_AT: Cell<usize> = const { Cell::new(0) };
    /// How many ranges and registers this thread compared to find one among
    /// many (`super::holds`, `super::ranges_without`).
    pub(crate) static COMPARED: Cell<u64> = const { Cell::new(0) };
    /// How many instructions of blocks this thread read to find what they
    /// name (`super::named_by_blocks`).
    pub(crate) static BLOCKS_READ: Cell<usize> = const { Cell::new(0) };
    /// How many ranges of registers this thread wrote out for what blocks
    /// name (`super::named_by_blocks`), all kept until the answer is found.
    pub(crate) static NAMES_KEPT: Cell<usize> = const { Cell::new(0) };
    /// How many bodies this thread worked out the names of for a marking
    /// (`super::KeptSets::names_of`).
    pub(crate) static NAMES_FOUND: Cell<usize> = const { Cell::new(0) };
    /// How many of them it went over, each time it did
    /// (`super::NamedByBlocks`).
    pub(crate) static NAMES_WALKED: Cell<u64> = const { Cell::new(0) };
}

/// `super::tainted_at` without a limit.
fn tainted_at(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
    program_counters: &[u32],
) -> Vec<Vec<Range<u16>>> {
    super::tainted_at(
        instructions,
        local_count,
        register_count,
        program_counters,
        &[],
        u64::MAX,
    )
    .expect("no limit was given")
    .0
}

/// `super::answer_all` without a limit.
fn answer_all(
    code: &CompiledCode,
    asks: &[(u32, Asked)],
    ended: Ended,
    past_the_bound: &Cell<bool>,
) -> Answers {
    let instructions = code.instructions();
    super::answer_all(
        code,
        &instructions,
        asks,
        ended,
        past_the_bound,
        MostRanges::ANY,
    )
    .expect("no limit was given")
}

fn send(argument_base: u16, argument_sources: Vec<u16>, destination: u16) -> Instruction {
    Instruction::SendPublic {
        selector: Symbol::intern("m"),
        receiver_register: 0,
        argument_base,
        argument_sources,
        destination,
        call_site: CallSite::UNCACHED,
    }
}

fn load(destination: u16) -> Instruction {
    Instruction::LoadLiteral {
        destination,
        literal: Literal::Nil,
    }
}

/// Loads into every register of `registers`, which cleans them.
fn loads(registers: std::ops::Range<u16>) -> Vec<Instruction> {
    registers.map(load).collect()
}

fn branch_if_false(target: u32) -> Instruction {
    Instruction::BranchIfFalse {
        register: 0,
        target,
    }
}

/// The registers of `ranges`, one by one.
fn flattened(ranges: &[std::ops::Range<u16>]) -> Vec<u16> {
    ranges.iter().flat_map(|range| range.clone()).collect()
}

/// Ranges of registers, each `(start, end)`.
fn spans(pairs: &[(u16, u16)]) -> Vec<std::ops::Range<u16>> {
    pairs.iter().map(|&(start, end)| start..end).collect()
}

/// The registers tainted before `program_counter` of a body `check`
/// accepts.
fn tainted(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
    program_counter: u32,
) -> Vec<u16> {
    if let Err(refusal) = check(instructions, local_count, register_count, &[]) {
        panic!("refused: {refusal:?}");
    }
    let answers = tainted_at(
        instructions,
        local_count,
        register_count,
        &[program_counter],
    );
    assert_eq!(answers.len(), 1);
    flattened(&answers[0])
}

// spec: vm.compiler.register-effects-declared
#[test]
fn scratch_is_tainted_at_entry() {
    let body = [Instruction::Return { register: 7 }];
    assert_eq!(
        check(&body, 6, 10, &[]),
        Err(LeftoverRefusal::Read {
            instruction: 0,
            register: 7
        })
    );
    let mut body = loads(6..10);
    body.push(Instruction::Return { register: 7 });
    assert_eq!(tainted(&body, 6, 10, 0), vec![6, 7, 8, 9]);
    assert_eq!(tainted(&body, 6, 10, 2), vec![8, 9]);
    assert_eq!(tainted(&body, 6, 10, 4), Vec::<u16>::new());
}

// spec: vm.compiler.register-effects-declared
#[test]
fn a_send_taints_from_its_slot_end_and_writes_none_of_its_slots() {
    let mut body = loads(10..14);
    // Its slot is r10, so it taints r11 and up; its destination is r10.
    body.push(send(10, vec![10], 10));
    // Consecutive named sources are read where they stand, and a primitive
    // answers without a push: slots r10 and r11 are never written, so r10
    // stays clean and r11 tainted.
    body.push(send(10, vec![0, 1], 12));
    body.push(Instruction::Return { register: 10 });
    assert_eq!(tainted(&body, 5, 14, 4), vec![5, 6, 7, 8, 9]);
    assert_eq!(tainted(&body, 5, 14, 5), vec![5, 6, 7, 8, 9, 11, 12, 13]);
    assert_eq!(tainted(&body, 5, 14, 6), vec![5, 6, 7, 8, 9, 11, 13]);
    let mut refused = body.clone();
    refused[6] = Instruction::Return { register: 11 };
    assert_eq!(
        check(&refused, 5, 14, &[]),
        Err(LeftoverRefusal::Read {
            instruction: 6,
            register: 11
        })
    );
}

/// The invocations of an initializer that name slots, on the slots from
/// `argument_base`.
fn initializer_invocations(
    argument_base: u16,
    argument_sources: &[u16],
    destination: u16,
) -> [Instruction; 2] {
    [
        Instruction::InitializeSuperclass {
            steps: 1,
            selector: Symbol::intern("m"),
            argument_base,
            argument_sources: argument_sources.to_vec(),
            destination,
            call_site: CallSite::UNCACHED,
        },
        Instruction::InitializeAppliedLevel {
            steps: 1,
            argument_base,
            argument_sources: argument_sources.to_vec(),
            destination,
            call_site: CallSite::UNCACHED,
        },
    ]
}

// spec: bytecode.register.leftovers
#[test]
fn an_initializers_invocation_taints_its_slots() {
    for which in 0..2 {
        let mut body = loads(5..14);
        body.push(initializer_invocations(10, &[10, 11], 13)[which].clone());
        body.push(Instruction::Return { register: 9 });
        assert_eq!(tainted(&body, 5, 14, 10), vec![10, 11, 12]);
        for slot in [10, 11] {
            body[10] = Instruction::Return { register: slot };
            assert_eq!(
                check(&body, 5, 14, &[]),
                Err(LeftoverRefusal::Read {
                    instruction: 10,
                    register: slot
                })
            );
        }
        // In a loop, its head's floor is the slots' first register.
        body.truncate(10);
        body.push(branch_if_false(9));
        body.push(Instruction::Return { register: 9 });
        body[9] = initializer_invocations(10, &[0, 1], 13)[which].clone();
        assert_eq!(tainted(&body, 5, 14, 9), vec![10, 11, 12, 13]);
    }
}

#[test]
fn a_mirror_send_taints_nothing() {
    let mut body = loads(5..10);
    body.push(Instruction::SendMirror {
        primitive: MirrorPrimitive::from_index(0),
        mirror_register: 0,
        subject_register: 1,
        argument_base: 5,
        argument_sources: vec![5],
        destination: 5,
        failure: 7,
    });
    body.push(Instruction::Return { register: 5 });
    body.push(Instruction::Return { register: 6 });
    assert_eq!(tainted(&body, 5, 10, 6), Vec::<u16>::new());
    assert_eq!(tainted(&body, 5, 10, 7), Vec::<u16>::new());
}

#[test]
fn named_locals_are_never_tainted() {
    let mut body = loads(6..9);
    body.push(send(2, vec![2], 2));
    body.push(Instruction::Return { register: 2 });
    assert_eq!(tainted(&body, 6, 9, 0), vec![6, 7, 8]);
    assert_eq!(tainted(&body, 6, 9, 3), Vec::<u16>::new());
    assert_eq!(tainted(&body, 6, 9, 4), vec![6, 7, 8]);
}

#[test]
fn a_join_is_tainted_where_either_arm_is() {
    let mut body = loads(5..10);
    body.extend([
        // Taints r6 and up, cleans r5.
        send(5, vec![5], 5),
        Instruction::BranchIfFalse {
            register: 5,
            target: 9,
        },
        // One arm sends with its slot at r6, so taints r7 and up and
        // cleans r6.
        send(6, vec![0], 6),
        Instruction::Jump { target: 10 },
        // The other writes r7, which the first send had tainted.
        load(7),
        Instruction::Return { register: 5 },
    ]);
    assert_eq!(tainted(&body, 5, 10, 8), vec![7, 8, 9]);
    assert_eq!(tainted(&body, 5, 10, 9), vec![6, 7, 8, 9]);
    assert_eq!(tainted(&body, 5, 10, 10), vec![6, 7, 8, 9]);
}

#[test]
fn a_read_a_join_brings_back_is_refused() {
    // Tainted on one arm only: the join keeps it tainted.
    let mut body = loads(5..10);
    body.extend([
        branch_if_false(7),
        send(5, vec![0], 5),
        Instruction::Return { register: 7 },
    ]);
    assert_eq!(
        check(&body, 5, 10, &[]),
        Err(LeftoverRefusal::Read {
            instruction: 7,
            register: 7
        })
    );
}

#[test]
fn crossing_forward_jumps_join_exactly() {
    let mut body = loads(4..8);
    body.extend([
        // 4: carries the clean state to 8.
        branch_if_false(8),
        // 5: taints r5 to r7.
        send(4, vec![0], 4),
        // 6: carries r5 to r7 over 8, to 10.
        branch_if_false(10),
        // 7
        load(5),
        // 8: the clean state joins r6 and r7.
        load(6),
        // 9
        load(7),
        // 10: r5 to r7 join the clean state.
        Instruction::Move {
            destination: 4,
            source: 1,
        },
        Instruction::Return { register: 0 },
    ]);
    assert_eq!(tainted(&body, 4, 8, 8), vec![6, 7]);
    assert_eq!(tainted(&body, 4, 8, 9), vec![7]);
    assert_eq!(tainted(&body, 4, 8, 10), vec![5, 6, 7]);
    assert_eq!(tainted(&body, 4, 8, 11), vec![5, 6, 7]);
    if let Err(message) = agrees_with_the_oracle(&body, 4, 8) {
        panic!("{message}");
    }
}

#[test]
fn a_loop_head_takes_the_floor() {
    let body = [
        load(5),
        load(7),
        load(8),
        load(9),
        // 4: the head; r6 is tainted since entry.
        branch_if_false(8),
        // 5: the least register the loop taints is r8.
        send(7, vec![0], 7),
        load(8),
        // 7: the back edge.
        Instruction::Jump { target: 4 },
        Instruction::Return { register: 0 },
    ];
    assert_eq!(tainted(&body, 5, 10, 4), vec![6, 8, 9]);
    assert_eq!(tainted(&body, 5, 10, 7), vec![6, 9]);
    assert_eq!(tainted(&body, 5, 10, 8), vec![6, 8, 9]);
    // A loop without a send adds nothing at its head.
    let body = [
        load(5),
        branch_if_false(4),
        load(6),
        Instruction::Jump { target: 1 },
        Instruction::Return { register: 5 },
    ];
    assert_eq!(tainted(&body, 5, 8, 1), vec![6, 7]);
}

#[test]
fn a_jump_into_a_loop_past_its_head_is_past_the_bound() {
    let body = [
        branch_if_false(2),
        load(5),
        send(6, vec![0], 6),
        Instruction::BranchIfTrue {
            register: 0,
            target: 1,
        },
        Instruction::Return { register: 0 },
    ];
    assert_eq!(
        check(&body, 5, 10, &[]),
        Err(LeftoverRefusal::PastTheBound { instruction: 0 })
    );
    // Into the inner of two nested loops, from inside the outer one.
    let body = [
        load(5),
        // 1: the outer head.
        load(6),
        branch_if_false(4),
        // 3: the inner head.
        load(7),
        // 4: past the inner head, from 2.
        load(8),
        Instruction::BranchIfTrue {
            register: 0,
            target: 3,
        },
        Instruction::BranchIfTrue {
            register: 0,
            target: 1,
        },
        Instruction::Return { register: 0 },
    ];
    assert_eq!(
        check(&body, 5, 10, &[]),
        Err(LeftoverRefusal::PastTheBound { instruction: 2 })
    );
}

#[test]
fn crossing_loops_are_past_the_bound() {
    let body = [
        load(5),
        load(6),
        Instruction::BranchIfTrue {
            register: 0,
            target: 0,
        },
        Instruction::BranchIfTrue {
            register: 0,
            target: 1,
        },
        Instruction::Return { register: 0 },
    ];
    assert!(matches!(
        check(&body, 5, 10, &[]),
        Err(LeftoverRefusal::PastTheBound { .. })
    ));
}

/// `count` forward branches, each to a target of its own, nested, then the
/// targets.
fn nested_branches(count: u32) -> Vec<Instruction> {
    let mut body: Vec<Instruction> = (0..count)
        .map(|index| branch_if_false(2 * count - 1 - index))
        .collect();
    body.extend((0..count).map(|_| load(1)));
    body.push(Instruction::Return { register: 0 });
    body
}

#[test]
fn more_than_257_pending_targets_are_past_the_bound() {
    assert_eq!(PENDING_LIMIT, 257);
    let limit = PENDING_LIMIT as u32;
    assert_eq!(
        check(&nested_branches(limit + 1), 5, 10, &[]),
        Err(LeftoverRefusal::PastTheBound { instruction: limit })
    );
    assert_eq!(check(&nested_branches(limit), 5, 10, &[]), Ok(()));
    // Jumps to one target share its pending state.
    let mut body: Vec<Instruction> = (0..2 * limit).map(|_| branch_if_false(2 * limit)).collect();
    body.push(Instruction::Return { register: 0 });
    assert_eq!(check(&body, 5, 10, &[]), Ok(()));
}

#[test]
fn a_load_that_raises_ends_its_path() {
    // The body a body past a limit compiles to: its load raises, so its
    // return, which reads a scratch register nothing wrote, never runs.
    let body = [
        Instruction::LoadLiteral {
            destination: 15,
            literal: Literal::BodyTooLarge(crate::bytecode::BodyLimit::Arguments),
        },
        Instruction::ImplicitReturn { register: 15 },
    ];
    assert_eq!(tainted(&body, 15, 16, 0), vec![15]);
    assert_eq!(tainted(&body, 15, 16, 1), Vec::<u16>::new());
}

#[test]
fn the_most_a_body_holds_is_258_bitsets_of_the_widest_register_file() {
    let analysis = match analyze(
        &nested_branches(PENDING_LIMIT as u32),
        5,
        u16::MAX,
        &[],
        &[],
    ) {
        Ok(analysis) => analysis,
        Err(refusal) => panic!("refused: {refusal:?}"),
    };
    let spent = analysis.spent;
    eprintln!(
        "{} bitsets, {} bytes, {} word operations per instruction",
        spent.peak_bitsets, spent.peak_bytes, spent.most_word_operations
    );
    assert_eq!(spent.words, 1024);
    assert_eq!(spent.peak_pending, PENDING_LIMIT);
    assert_eq!(spent.peak_bitsets, PENDING_LIMIT + 1);
    assert_eq!(spent.peak_bytes, 258 * 1024 * 8);
    assert!(spent.peak_bytes as f64 <= 2.02 * f64::from(1u32 << 20));
    assert!(spent.most_word_operations <= 3 * spent.words as u64);
}

#[test]
fn a_body_past_the_instruction_limit_is_past_the_bound() {
    let body = vec![Instruction::Return { register: 0 }; INSTRUCTION_LIMIT as usize + 1];
    assert_eq!(
        check(&body, 5, 10, &[]),
        Err(LeftoverRefusal::PastTheBound {
            instruction: INSTRUCTION_LIMIT
        })
    );
}

#[test]
fn tainted_at_answers_each_program_counter() {
    let mut body = loads(5..9);
    body.extend([
        // 4
        send(6, vec![0], 6),
        // 5
        Instruction::Jump { target: 7 },
        // 6: unreachable.
        load(5),
        // 7
        load(8),
        Instruction::Return { register: 5 },
    ]);
    assert_eq!(check(&body, 5, 9, &[]), Ok(()));
    let answers = tainted_at(&body, 5, 9, &[0, 4, 5, 5, 6, 7, 8]);
    assert_eq!(
        answers,
        vec![
            spans(&[(5, 9)]),
            spans(&[]),
            spans(&[(7, 9)]),
            spans(&[(7, 9)]),
            spans(&[]),
            spans(&[(7, 9)]),
            spans(&[(7, 8)]),
        ]
    );
    for (program_counter, answer) in [0u32, 4, 5, 6, 7, 8].into_iter().zip([
        spans(&[(5, 9)]),
        spans(&[]),
        spans(&[(7, 9)]),
        spans(&[]),
        spans(&[(7, 9)]),
        spans(&[(7, 8)]),
    ]) {
        assert_eq!(tainted_at(&body, 5, 9, &[program_counter]), vec![answer]);
    }
    assert_eq!(tainted_at(&body, 5, 9, &[]), Vec::<Vec<_>>::new());
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a program counter past a body")]
fn a_program_counter_past_the_body_is_refused() {
    let body = [Instruction::Return { register: 0 }];
    tainted_at(&body, 5, 9, &[1]);
}

/// `count` loops, each nested in the one after it: the heads first, then
/// the back edges, innermost first.
fn nested_loops(count: u32) -> Vec<Instruction> {
    let mut body: Vec<Instruction> = (0..count).map(|_| load(1)).collect();
    body.extend((0..count).map(|index| Instruction::BranchIfTrue {
        register: 0,
        target: count - 1 - index,
    }));
    body.push(Instruction::Return { register: 0 });
    body
}

#[test]
fn more_than_128_open_loops_are_past_the_bound() {
    assert_eq!(LOOP_LIMIT, 128);
    let limit = LOOP_LIMIT as u32;
    assert_eq!(
        check(&nested_loops(limit + 1), 5, 10, &[]),
        Err(LeftoverRefusal::PastTheBound { instruction: limit })
    );
    match analyze(&nested_loops(limit), 5, 10, &[], &[]) {
        Ok(analysis) => assert_eq!(analysis.spent.peak_open_loops, LOOP_LIMIT),
        Err(refusal) => panic!("refused: {refusal:?}"),
    }
}

#[test]
fn the_bitsets_cross_word_boundaries() {
    let mut body = loads(3..200);
    // Taints r63 to r199 in a body of 200 registers.
    body.push(send(62, vec![0], 62));
    body.push(load(64));
    body.push(load(127));
    body.push(load(128));
    body.push(Instruction::Return { register: 0 });
    let answers = tainted_at(&body, 3, 200, &[198, 200, 201]);
    assert_eq!(answers[0], spans(&[(63, 200)]));
    assert_eq!(answers[1], spans(&[(63, 64), (65, 127), (128, 200)]));
    assert_eq!(answers[2], spans(&[(63, 64), (65, 127), (129, 200)]));
}

/// The analysis as a plain fixpoint over one explicit set of tainted
/// registers per instruction: quadratic, and obviously what the bitsets
/// stand for. A loop's head is where the analysis may say more than this;
/// everywhere else the two agree.
fn oracle(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
) -> Vec<Option<BTreeSet<u16>>> {
    let local_count = local_count.min(register_count);
    let count = instructions.len();
    let mut states: Vec<Option<BTreeSet<u16>>> = vec![None; count];
    if count == 0 {
        return states;
    }
    states[0] = Some((local_count..register_count).collect());
    let mut worklist = vec![0usize];
    while let Some(index) = worklist.pop() {
        let instruction = &instructions[index];
        let mut state = states[index].clone().expect("a visited state");
        if let Some((base, sources)) = instruction.argument_slots() {
            // An initializer that takes none of the arguments lies on them.
            let taken = match instruction {
                Instruction::InitializeSuperclass { .. }
                | Instruction::InitializeAppliedLevel { .. } => 0,
                _ => sources.len(),
            };
            let start = (usize::from(base) + taken).min(usize::from(register_count)) as u16;
            if !matches!(instruction, Instruction::SendMirror { .. }) {
                for register in start.max(local_count)..register_count {
                    state.insert(register);
                }
            }
        }
        let edge = state.clone();
        if let Some(destination) = register_written(instruction) {
            state.remove(&destination);
        }
        let mut flow = |target: usize, incoming: &BTreeSet<u16>, worklist: &mut Vec<usize>| {
            if target >= count {
                return;
            }
            let changed = match &mut states[target] {
                Some(existing) => {
                    let before = existing.len();
                    existing.extend(incoming.iter().copied());
                    existing.len() != before
                }
                slot @ None => {
                    *slot = Some(incoming.clone());
                    true
                }
            };
            if changed {
                worklist.push(target);
            }
        };
        if falls_through(instruction) {
            flow(index + 1, &state, &mut worklist);
        }
        if let Some(target) = jump_target(instruction) {
            flow(target as usize, &edge, &mut worklist);
        }
    }
    states
}

/// The first instruction a backward jump targets; past the body for none.
/// Before it, no state depends on a loop.
fn first_loop_head(instructions: &[Instruction]) -> usize {
    instructions
        .iter()
        .enumerate()
        .flat_map(|(index, instruction)| {
            successors(index as u32, instruction)
                .map(|target| target as usize)
                .filter(move |target| *target <= index)
        })
        .min()
        .unwrap_or(instructions.len())
}

/// Holds the analysis to the oracle at every instruction of `instructions`,
/// a body `check` accepted: equal before the first loop head, never less
/// from there.
fn agrees_with_the_oracle(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
) -> Result<(), String> {
    let expected = oracle(instructions, local_count, register_count);
    let first_head = first_loop_head(instructions);
    // Every program counter from one pass; the last one asked alone as
    // well.
    let program_counters: Vec<u32> = (0..instructions.len() as u32).collect();
    let every = tainted_at(instructions, local_count, register_count, &program_counters);
    if let Some(&last) = program_counters.last() {
        let single = tainted_at(instructions, local_count, register_count, &[last]);
        if every.last() != single.first() {
            return Err(format!(
                "at {last}: one query answers {single:?}, the pass {:?}",
                every.last()
            ));
        }
    }
    for (index, expected) in expected.iter().enumerate() {
        let ranges = &every[index];
        let sorted_and_disjoint = ranges.windows(2).all(|pair| pair[0].end < pair[1].start)
            && ranges.iter().all(|range| range.start < range.end);
        if !sorted_and_disjoint {
            return Err(format!("at {index}: ranges {ranges:?} overlap or touch"));
        }
        let found: BTreeSet<u16> = flattened(ranges).into_iter().collect();
        let expected = expected.clone().unwrap_or_default();
        let agrees = if index >= first_head {
            found.is_superset(&expected)
        } else {
            found == expected
        };
        if !agrees {
            return Err(format!(
                "at {index}: found {found:?}, the oracle {expected:?}"
            ));
        }
    }
    Ok(())
}

/// A small deterministic generator for crafted bodies.
struct Generator(u64);

impl Generator {
    fn next(&mut self, bound: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(bound)) as u32
    }
}

/// A crafted body that reads only named registers, so that it is never
/// refused for a read and the states can be compared: sends, writes and
/// forward jumps that cross as they please, and now and then a loop.
fn crafted_body(generator: &mut Generator, length: u32, register_count: u16) -> Vec<Instruction> {
    let local_count = 4u16;
    let scratch = |generator: &mut Generator| {
        local_count + generator.next(u32::from(register_count - local_count)) as u16
    };
    let mut body = Vec::new();
    let mut index = 0u32;
    while index + 1 < length {
        let instruction = match generator.next(9) {
            0 | 1 => {
                let base = scratch(generator);
                let arguments = generator.next(3) as u16;
                let arguments = arguments.min(register_count - base);
                let sources: Vec<u16> = (0..arguments).map(|offset| offset % local_count).collect();
                let destination = scratch(generator);
                match generator.next(4) {
                    0 | 1 => send(base, sources, destination),
                    kind => initializer_invocations(base, &sources, destination)[kind as usize - 2]
                        .clone(),
                }
            }
            2 | 3 => load(scratch(generator)),
            4 | 5 => branch_if_false(index + 1 + generator.next(length - index - 1)),
            6 => Instruction::Jump {
                target: index + 1 + generator.next(length - index - 1),
            },
            7 => Instruction::BranchIfTrue {
                register: 0,
                target: index.saturating_sub(generator.next(4)),
            },
            _ => Instruction::Move {
                destination: scratch(generator),
                source: 1,
            },
        };
        body.push(instruction);
        index += 1;
    }
    body.push(Instruction::Return { register: 0 });
    body
}

#[test]
fn crafted_bodies_agree_with_the_oracle() {
    let mut generator = Generator(0x5EAD_5EAD);
    let mut accepted = 0;
    for round in 0..4000 {
        let length = 4 + generator.next(40);
        let register_count = 6 + generator.next(10) as u16;
        let body = crafted_body(&mut generator, length, register_count);
        match check(&body, 4, register_count, &[]) {
            Ok(()) => {
                accepted += 1;
                if let Err(message) = agrees_with_the_oracle(&body, 4, register_count) {
                    panic!("round {round}: {message}\n{body:#?}");
                }
            }
            Err(LeftoverRefusal::PastTheBound { .. }) => {}
            Err(refusal) => panic!("round {round}: {refusal:?}"),
        }
    }
    assert!(accepted > 1000, "only {accepted} accepted");
}

#[test]
fn crafted_bodies_of_many_registers_agree_with_the_oracle() {
    // Wider than a word, so that every bitset operation crosses words.
    let mut generator = Generator(0x00B1_75E7);
    for round in 0..300 {
        let length = 4 + generator.next(60);
        let register_count = 60 + generator.next(200) as u16;
        let body = crafted_body(&mut generator, length, register_count);
        if check(&body, 4, register_count, &[]).is_ok()
            && let Err(message) = agrees_with_the_oracle(&body, 4, register_count)
        {
            panic!("round {round}: {message}\n{body:#?}");
        }
    }
}

fn compile_first_method(source: &str, lowering: Lowering) -> CompiledCode {
    let module = match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("does not parse: {:?}", diagnostics.first()),
    };
    let resolved = match crate::resolve(
        module,
        Rc::from(source),
        crate::SourceOrigin::File(PathBuf::from("t.ns")),
    ) {
        Ok(resolved) => resolved,
        Err(_) => panic!("does not resolve"),
    };
    let method = resolved
        .module
        .root_class
        .instance_side
        .methods()
        .next()
        .expect("a method");
    crate::compiler::compile_method(method, &resolved.bindings, lowering, None)
}

/// The code `code` and every block it creates, blocks first, each once
/// however many bodies make it.
fn collect(code: &Rc<CompiledCode>, into: &mut Vec<Rc<CompiledCode>>) {
    if into.iter().any(|collected| Rc::ptr_eq(collected, code)) {
        return;
    }
    for instruction in code.instructions() {
        if let Instruction::MakeClosure { code: block, .. } = instruction {
            collect(&block, into);
        }
    }
    into.push(Rc::clone(code));
}

fn collect_mixin(mixin: &Rc<crate::Mixin>, into: &mut Vec<Rc<CompiledCode>>) {
    for entry in mixin.methods.values() {
        match entry {
            crate::mixin::MethodEntry::Compiled(method) => collect(&method.code, into),
            crate::mixin::MethodEntry::Factory(factory) => collect(&factory.code, into),
            crate::mixin::MethodEntry::SlotAccessor(_)
            | crate::mixin::MethodEntry::Primitive(_) => {}
        }
    }
    for code in [
        &mixin.initializer_code,
        &mixin.own_initializer_code,
        &mixin.standalone_initializer_code,
    ]
    .into_iter()
    .flatten()
    .chain(&mixin.clause_codes)
    {
        collect(code, into);
    }
    if let Some(class_side) = &mixin.class_side {
        collect_mixin(class_side, into);
    }
    for nested in mixin.declared_nested().iter() {
        collect_mixin(nested, into);
    }
}

pub(crate) fn sources_under(directory: &Path, into: &mut Vec<PathBuf>) {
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

/// The largest figures the pass reached over a set of bodies, each with the
/// body it was reached on.
#[derive(Default)]
struct Largest {
    bytes: (u64, String),
    bitsets: (usize, String),
    pending: (usize, String),
    open_loops: (usize, String),
    word_operations: (u64, String),
    /// Word operations per instruction against the words of a bitset.
    operations_per_word: (f64, String),
}

impl Largest {
    fn record(&mut self, spent: &Spent, label: &str) {
        if spent.peak_bytes > self.bytes.0 {
            self.bytes = (spent.peak_bytes, label.to_string());
        }
        if spent.peak_bitsets > self.bitsets.0 {
            self.bitsets = (spent.peak_bitsets, label.to_string());
        }
        if spent.peak_pending > self.pending.0 {
            self.pending = (spent.peak_pending, label.to_string());
        }
        if spent.peak_open_loops > self.open_loops.0 {
            self.open_loops = (spent.peak_open_loops, label.to_string());
        }
        if spent.most_word_operations > self.word_operations.0 {
            self.word_operations = (spent.most_word_operations, label.to_string());
        }
        let per_word = spent.most_word_operations as f64 / spent.words.max(1) as f64;
        if per_word > self.operations_per_word.0 {
            self.operations_per_word = (per_word, label.to_string());
        }
    }

    fn report(&self, what: &str) {
        eprintln!(
            "{what}: largest memory {} bytes ({}), most bitsets {} ({}), most pending {} ({}), most open loops {} ({}), most word operations per instruction {} ({}), per word of a bitset {:.2} ({})",
            self.bytes.0,
            self.bytes.1,
            self.bitsets.0,
            self.bitsets.1,
            self.pending.0,
            self.pending.1,
            self.open_loops.0,
            self.open_loops.1,
            self.word_operations.0,
            self.word_operations.1,
            self.operations_per_word.0,
            self.operations_per_word.1,
        );
    }
}

/// Runs the pass over `code`, held to its inlined lifetimes, and holds it
/// to the bound: at most `PENDING_LIMIT + 2` bitsets -- the pending ones,
/// the current one and the one of the blocks outside their stretches --
/// and at most eight bitset operations per instruction
/// (`docs/design/compiler.md`, "What a callee leaves").
fn measure(code: &CompiledCode) -> Result<Spent, String> {
    let instructions = code.instructions();
    let spent = analyze(
        &instructions,
        code.local_count,
        code.register_count,
        &[],
        &code.inlined_lifetimes,
    )
    .map(|analysis| analysis.spent)
    .map_err(|refusal| format!("{refusal:?}"))?;
    assert!(spent.peak_pending <= PENDING_LIMIT);
    assert!(spent.peak_open_loops <= LOOP_LIMIT);
    assert!(spent.peak_bitsets <= PENDING_LIMIT + 2);
    assert!(spent.peak_bytes <= ((PENDING_LIMIT + 2) * spent.words * 8) as u64);
    assert!(spent.most_word_operations <= 8 * spent.words as u64);
    Ok(spent)
}

/// Hands `visit` every body, blocks included, of every golden, benchmark and
/// shipped module under both lowerings, with a label that says which it is.
pub(crate) fn for_each_compiled_body(visit: impl FnMut(&str, &CompiledCode)) {
    for_each_body_below(&["goldens", "benchmarks"], visit);
}

/// `for_each_compiled_body` for the sources below `directories`.
fn for_each_body_below(directories: &[&str], mut visit: impl FnMut(&str, &CompiledCode)) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for directory in directories {
        sources_under(&root.join(directory), &mut files);
    }
    let mut skipped: Vec<PathBuf> = Vec::new();
    for lowering in [Lowering::Optimized, Lowering::Reference] {
        let mut resolved_modules: Vec<(String, Rc<crate::ResolvedModule>)> = Vec::new();
        for file in &files {
            let source = std::fs::read_to_string(file).expect("readable");
            let resolved = ns_syntax::parse(&source).ok().and_then(|module| {
                crate::resolve(
                    module,
                    Rc::from(source.as_str()),
                    crate::SourceOrigin::File(file.clone()),
                )
                .ok()
            });
            match resolved {
                Some(resolved) => {
                    resolved_modules.push((file.display().to_string(), Rc::new(resolved)))
                }
                None => {
                    if lowering == Lowering::Optimized {
                        skipped.push(file.clone());
                    }
                }
            }
        }
        resolved_modules.push((
            "Kernel".to_string(),
            crate::interpreter::kernel::resolved_kernel(),
        ));
        for shipped in crate::interpreter::core_library::SHIPPED_MODULES {
            resolved_modules.push((
                shipped.name.to_string(),
                crate::interpreter::core_library::resolved_shipped_module(shipped.name),
            ));
        }
        for (name, resolved) in &resolved_modules {
            let mixin = crate::Interpreter::bootstrap_with(lowering).compile_module(resolved);
            let mut codes = Vec::new();
            collect_mixin(&mixin, &mut codes);
            for code in codes {
                let label = format!(
                    "{name} {lowering:?} ({} instructions, {} registers)",
                    code.instruction_count(),
                    code.register_count
                );
                visit(&label, &code);
            }
        }
    }
    // A source that does not parse or resolve is a golden that records
    // that error or a corpus module, never a benchmark.
    let corpus = root.join("corpus");
    for file in skipped.iter().filter(|file| !file.starts_with(&corpus)) {
        let outcome = std::fs::read_to_string(file.with_extension("toml")).unwrap_or_default();
        assert!(
            outcome.contains("status = 1")
                && (outcome.contains("parse error") || outcome.contains("resolve error")),
            "{} neither compiles nor records a parse or resolve error",
            file.display()
        );
    }
    eprintln!("{} sources skipped, none of which compiles", skipped.len());
}

#[test]
fn every_golden_body_stays_within_the_bound() {
    let mut bodies = 0usize;
    let mut largest = Largest::default();
    let mut failures = Vec::new();
    for_each_compiled_body(|label, code| {
        bodies += 1;
        // No collection asks a compiled body one question twice.
        assert!(!KeptSets::shares_room(code), "{label}");
        let instructions = code.instructions();
        match measure(code) {
            Ok(spent) => {
                largest.record(&spent, label);
                if instructions.len() <= 400
                    && let Err(message) =
                        agrees_with_the_oracle(&instructions, code.local_count, code.register_count)
                {
                    failures.push(format!("{label}: {message}"));
                }
            }
            Err(refusal) => failures.push(format!(
                "{label}: {refusal}\n{}",
                crate::bytecode::disassemble(code, "body")
            )),
        }
    });
    eprintln!("{bodies} bodies");
    largest.report("every compiled body");
    for failure in failures.iter().take(3) {
        eprintln!("{failure}");
    }
    assert!(failures.is_empty(), "{} bodies failed", failures.len());
    assert!(bodies > 10_000, "only {bodies} bodies");
}

fn method_source(body: &str) -> String {
    format!("class Shapes = () (\n  run: a with: b = (\n    {body}\n  )\n) : ()\n")
}

/// The flat worst case of a state stored per jump target: one tuple of
/// `width` elements, each an inlined conditional over a value an inner send
/// left a tainted register beside. A tuple, since a send passes no more
/// than `ARGUMENT_LIMIT` arguments.
fn flat(width: usize) -> String {
    let element = "((a f: (b g: a)) ifTrue: [a] ifFalse: [b])";
    let elements = vec![element; width].join(". ");
    method_source(&format!("^{{b. {elements}}}"))
}

/// Compiles `source`'s method under both lowerings and holds it, and every
/// block it creates, to the bound; answers the most pending targets.
fn assert_within_the_bound(source: &str, what: &str) -> usize {
    let mut most_pending = 0;
    for lowering in [Lowering::Optimized, Lowering::Reference] {
        let mut codes = Vec::new();
        collect(&Rc::new(compile_first_method(source, lowering)), &mut codes);
        let mut largest = Largest::default();
        let mut instructions = 0;
        for code in &codes {
            instructions += code.instruction_count();
            let spent = match measure(code) {
                Ok(spent) => spent,
                Err(refusal) => panic!(
                    "{what} {lowering:?}: {refusal}
{}",
                    crate::bytecode::disassemble(code, "body")
                ),
            };
            largest.record(
                &spent,
                &format!("{} instructions", code.instruction_count()),
            );
        }
        largest.report(&format!(
            "{what} {lowering:?}, {} bodies, {instructions} instructions",
            codes.len()
        ));
        most_pending = most_pending.max(largest.pending.0);
    }
    most_pending
}

#[test]
fn the_flat_worst_case_stays_within_the_bound() {
    for width in [500, 2000] {
        let source = flat(width);
        for lowering in [Lowering::Optimized, Lowering::Reference] {
            let code = compile_first_method(&source, lowering);
            assert!(
                code.instruction_count() > width,
                "flat {width} {lowering:?} compiled to {} instructions",
                code.instruction_count()
            );
        }
        assert_within_the_bound(&source, &format!("flat {width}"));
    }
}

/// `depth` inlined forms of `shape`, each nested in the block of the one
/// around it, `innermost` at the bottom; `shape` writes `{inner}` where the
/// nested one goes.
fn nested(depth: usize, shape: &str, innermost: &str) -> String {
    let mut expression = innermost.to_string();
    for _ in 0..depth {
        expression = shape.replace("{inner}", &expression);
    }
    method_source(&format!("^{expression}"))
}

/// The deepest nesting of `shape` the parser accepts.
fn deepest(shape: &str, innermost: &str) -> usize {
    let (mut low, mut high) = (1usize, 4 * PARSER_NESTING_LIMIT);
    while low < high {
        let middle = (low + high).div_ceil(2);
        if ns_syntax::parse(&nested(middle, shape, innermost)).is_ok() {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

/// Each shape, and whether the parser's limit is the depth to build it at.
/// An inlined conditional's fallback closure holds its blocks compiled
/// again, so the code of nested conditionals doubles with each level and
/// they are built only a dozen deep; a loop and an integer operation have
/// no fallback closure, and are built at the parser's limit.
const SHAPES: &[(&str, bool)] = &[
    ("[a f: b] whileTrue: [b g: a. {inner}]", true),
    ("([a f: b] whileTrue: [b g: a. {inner}])", true),
    ("([a f: b] whileTrue: [b g: (a f: {inner})])", true),
    ("((a f: b) + ({inner}))", true),
    ("((b g: a) + ([a] whileFalse: [{inner}]))", true),
    (
        "(a ifTrue: [b g: (a f: {inner})] ifFalse: [a f: (b g: {inner})])",
        false,
    ),
    ("(a ifTrue: [b g: a. {inner}])", false),
    ("(a and: [(b g: a) or: [{inner}]])", false),
    (
        "([a f: b] whileTrue: [a ifTrue: [{inner}] ifFalse: [b g: a]])",
        false,
    ),
];

#[test]
fn the_deepest_nesting_stays_within_the_bound() {
    let innermost = "(a f: (b g: a))";
    for &(shape, at_the_limit) in SHAPES {
        let depth = if at_the_limit {
            deepest(shape, innermost)
        } else {
            8 / shape.matches("{inner}").count().max(1) + 2
        };
        let pending = assert_within_the_bound(
            &nested(depth, shape, innermost),
            &format!("{shape} x{depth}"),
        );
        assert!(pending <= PENDING_LIMIT, "{shape}: {pending} pending");
    }
}

#[test]
fn the_parser_accepts_no_deeper_nesting() {
    // A block nested in a block: each is one of the parser's guarded
    // productions, which is what `PARSER_NESTING_LIMIT` counts.
    let blocks =
        |depth: usize| method_source(&format!("^{}a{}", "[".repeat(depth), "]".repeat(depth)));
    let mut deepest = 0;
    for depth in 1..=4 * PARSER_NESTING_LIMIT {
        if ns_syntax::parse(&blocks(depth)).is_ok() {
            deepest = depth;
        }
    }
    assert!(deepest > 0);
    assert!(
        deepest <= PARSER_NESTING_LIMIT,
        "the parser accepts {deepest} nested blocks; raise PARSER_NESTING_LIMIT and re-derive the bound"
    );
}

fn lifetime(registers: Range<u16>, instructions: Range<u32>) -> InlinedLifetime {
    InlinedLifetime {
        registers,
        instructions,
    }
}

// spec: bytecode.register.inlined-lifetimes
// spec: vm.compiler.inlined-temporaries-fresh
#[test]
fn an_inlined_blocks_registers_are_dead_outside_every_stretch_of_theirs() {
    // Two blocks: r15..r17 over two stretches, r17 over one.
    let lifetimes = [
        lifetime(15..17, 2..5),
        lifetime(15..17, 8..10),
        lifetime(17..18, 4..9),
    ];
    // Inside a stretch of each, nothing is added.
    assert_eq!(
        with_ended_temporaries(spans(&[(21, 23)]), &lifetimes, 4),
        spans(&[(21, 23)])
    );
    // Past the first block's first stretch, before its second, inside the
    // second block's: only the first block's registers are dead.
    assert_eq!(
        with_ended_temporaries(spans(&[(21, 23)]), &lifetimes, 6),
        vec![15..17, 21..23]
    );
    // A stretch's end is past it, and both blocks' registers join into
    // one range, as does a leftover that touches them.
    assert_eq!(
        with_ended_temporaries(spans(&[(18, 19)]), &lifetimes, 10),
        spans(&[(15, 19)])
    );
    assert_eq!(
        with_ended_temporaries(Vec::new(), &lifetimes, 0),
        spans(&[(15, 18)])
    );
    // A body without inlined lifetimes keeps its leftovers as they are.
    assert_eq!(
        with_ended_temporaries(spans(&[(21, 23)]), &[], 6),
        spans(&[(21, 23)])
    );
}

// spec: bytecode.register.inlined-lifetimes
// spec: vm.compiler.inlined-temporaries-fresh
#[test]
fn the_tainted_set_of_a_body_holds_its_ended_inlined_temporaries() {
    // What the collector's pre-pass, a frame object's copy and the
    // debugger read: a frame standing outside a block's stretches finds
    // its temporaries among the registers it may not read, and one standing
    // where the evaluation begins does too, until the first is written.
    let mut code = CompiledCode::new(
        crate::bytecode::CodeKind::Method,
        vec![
            load(15),
            send(17, vec![15], 17),
            load(16),
            Instruction::Return { register: 16 },
        ],
        1,
        19,
        0,
        vec![(0, 0..4)],
        ns_syntax::Span::new(0, 0),
    );
    code.local_count = 17;
    code.inlined_lifetimes = vec![lifetime(15..16, 0..2)].into_boxed_slice();
    let (code, kept) = (Rc::new(code), KeptSets::default());
    let tainted = |program_counter| {
        kept.registers_at(&code, program_counter, Asked::Tainted)
            .iter()
            .any(|range| range.contains(&15))
    };
    assert!(tainted(0));
    assert!(!tainted(1));
    assert!(tainted(2));
}

// ---------------------------------------------------------------------
// What a body still needs (`answer_all`).
// ---------------------------------------------------------------------

/// The first register past the header of a body taking `arguments`.
fn first_named(arguments: u16) -> u16 {
    arguments + HEADER_REGISTERS
}

/// A body of `instructions` taking `argument_count` arguments, with
/// `named` registers past its header below the scratch and `scratch` above.
fn body_of(
    kind: CodeKind,
    argument_count: u16,
    named: u16,
    scratch: u16,
    instructions: Vec<Instruction>,
) -> CompiledCode {
    let local_count = first_named(argument_count) + named;
    let mut code = CompiledCode::new(
        kind,
        instructions,
        argument_count,
        local_count + scratch,
        0,
        Vec::new(),
        ns_syntax::Span::new(0, 0),
    );
    code.local_count = local_count;
    code
}

fn method(
    argument_count: u16,
    named: u16,
    scratch: u16,
    instructions: Vec<Instruction>,
) -> CompiledCode {
    body_of(
        CodeKind::Method,
        argument_count,
        named,
        scratch,
        instructions,
    )
}

/// A block of no argument over `instructions`.
fn block(instructions: Vec<Instruction>) -> Rc<CompiledCode> {
    Rc::new(body_of(CodeKind::Block, 0, 4, 4, instructions))
}

fn make_closure(destination: u16, code: Rc<CompiledCode>, copied: Vec<u16>) -> Instruction {
    Instruction::MakeClosure {
        destination,
        parameters: Rc::new(Vec::new()),
        code,
        copied,
    }
}

fn copy(destination: u16, source: u16) -> Instruction {
    Instruction::Move {
        destination,
        source,
    }
}

fn give(register: u16) -> Instruction {
    Instruction::Return { register }
}

/// What `asked` answers of `code` before each of `program_counters`, and
/// what the backward pass spent.
fn answers(
    code: &CompiledCode,
    asked: Asked,
    program_counters: &[u32],
) -> (Vec<Vec<Range<u16>>>, Option<Spent>) {
    let asks: Vec<(u32, Asked)> = program_counters
        .iter()
        .map(|program_counter| (*program_counter, asked))
        .collect();
    let (answers, spent) = answer_all(code, &asks, Ended::Added, &Cell::new(false));
    (
        answers.into_iter().map(|answer| answer.dead).collect(),
        spent,
    )
}

/// The registers dead before each instruction of `code`, from one ask.
fn every_dead_set(code: &CompiledCode, retaining: bool) -> Vec<BTreeSet<u16>> {
    let program_counters: Vec<u32> = (0..code.instruction_count() as u32).collect();
    answers(code, Asked::Before { retaining }, &program_counters)
        .0
        .iter()
        .map(|ranges| {
            assert!(
                ranges.windows(2).all(|pair| pair[0].end < pair[1].start)
                    && ranges.iter().all(|range| range.start < range.end),
                "ranges {ranges:?} overlap or touch"
            );
            flattened(ranges).into_iter().collect()
        })
        .collect()
}

/// At which instructions of `code` `register` is dead.
fn dead_at(code: &CompiledCode, retaining: bool, register: u16) -> Vec<usize> {
    every_dead_set(code, retaining)
        .iter()
        .enumerate()
        .filter(|(_, dead)| dead.contains(&register))
        .map(|(index, _)| index)
        .collect()
}

/// The registers of `code`'s frame that the blocks `instruction` makes, and
/// the blocks those make, name by reference: `level` frames in, an access
/// `level` frames out, or further where `code` is no block and the walk out
/// ends at it. A fallback closure's body, `stands_in`, is no frame on the
/// way out, so the blocks it makes are as many frames in as it is, and
/// where `code` is one itself they name nothing of its frame.
fn named_from_blocks(
    instructions: &[Instruction],
    stands_in: bool,
    level: u16,
    outermost: bool,
    into: &mut BTreeSet<u16>,
) {
    for instruction in instructions {
        match instruction {
            Instruction::LoadOuterLocal { depth, index, .. }
            | Instruction::StoreOuterLocal { depth, index, .. }
                if *depth == level || (outermost && *depth > level) =>
            {
                into.insert(*index);
            }
            Instruction::MakeClosure { code, .. } if level > 0 || !stands_in => {
                named_from_blocks(
                    &code.instructions(),
                    code.stands_in(),
                    level + u16::from(!stands_in),
                    outermost,
                    into,
                );
            }
            _ => {}
        }
    }
}

/// Which of `instructions` a path from the entry reaches.
fn reached_instructions(instructions: &[Instruction]) -> Vec<bool> {
    let mut reached = vec![false; instructions.len()];
    let mut worklist = vec![0usize];
    while let Some(index) = worklist.pop() {
        if index < reached.len() && !std::mem::replace(&mut reached[index], true) {
            worklist
                .extend(successors(index as u32, &instructions[index]).map(|next| next as usize));
        }
    }
    reached
}

/// The registers each of `instructions`, `code`'s, reads, those it hands on
/// or a block it makes names among them, and the registers needed
/// throughout: the readers the register effects and `answer_all`'s list
/// name, and no other.
fn what_reads(
    code: &CompiledCode,
    instructions: &[Instruction],
    retaining: bool,
) -> (Vec<BTreeSet<u16>>, BTreeSet<u16>) {
    let outermost = code.kind != CodeKind::Block;
    let mut readers: Vec<BTreeSet<u16>> = Vec::new();
    let mut always: BTreeSet<u16> = BTreeSet::new();
    for instruction in instructions {
        let mut read: BTreeSet<u16> = registers_read(instruction).collect();
        match instruction {
            Instruction::InitializeInstance { .. } => read.extend(0..code.argument_count),
            Instruction::LoadOuterLocal {
                depth, index: own, ..
            } if outermost || *depth == 0 => {
                read.insert(*own);
            }
            Instruction::MakeClosure { code: made, .. } if !code.stands_in() => {
                let mut named = BTreeSet::new();
                named_from_blocks(
                    &made.instructions(),
                    made.stands_in(),
                    1,
                    outermost,
                    &mut named,
                );
                read.extend(named.iter().copied());
                if retaining {
                    always.extend(named);
                }
            }
            _ => {}
        }
        readers.push(read);
    }
    match code.unwind_marker {
        Some(UnwindMarker::Handler {
            active_register, ..
        }) => {
            always.extend(0..code.argument_count);
            always.insert(active_register);
        }
        Some(
            UnwindMarker::Ensure {
                complete_register, ..
            }
            | UnwindMarker::IfCurtailed {
                complete_register, ..
            },
        ) => {
            always.extend(0..code.argument_count);
            always.insert(complete_register);
        }
        None => {}
    }
    if code.is_kernel_does_not_understand {
        always.insert(0);
    }
    (readers, always)
}

/// Checks `dead`, the registers called dead before each instruction of
/// `code`, against the equations of the rule, calling a register needed
/// where it is not dead. At each instruction a path reaches, in one pass:
///
/// - what the instruction reads is needed before it;
/// - what is needed before a successor is needed before the instruction,
///   unless the instruction writes it on the way there, which it does only
///   where it falls through;
/// - what is needed throughout is needed.
///
/// Sets that satisfy this at every instruction call no register dead that a
/// path still reads, whatever its loops: along the path the need is handed
/// back from the read, edge by edge. So the check walks no path, finds no
/// fixpoint, and rests on no order the pass or the oracle walks in.
///
/// It is one-sided: it proves that nothing called dead is needed, not that
/// everything dead is found, which the oracle's exact comparison is for
/// (`dead_sets_agree`). And it knows only the readers the register effects
/// and the exemptions name (`what_reads`), as the oracle does.
///
/// Answers each register that breaks an equation, and how.
fn broken_equations(
    code: &CompiledCode,
    retaining: bool,
    dead: &[BTreeSet<u16>],
) -> Vec<(u16, String)> {
    let instructions = code.instructions();
    let reached = reached_instructions(&instructions);
    let (readers, always) = what_reads(code, &instructions, retaining);
    let mut broken = Vec::new();
    for (index, instruction) in instructions.iter().enumerate() {
        if !reached[index] {
            continue;
        }
        let mut refuse = |register: u16, why: &str| {
            broken.push((
                register,
                format!("retaining {retaining}: r{register} is dead before {index}, {why}"),
            ));
        };
        for &register in &dead[index] {
            if readers[index].contains(&register) {
                refuse(register, "which reads it");
            }
            if always.contains(&register) {
                refuse(register, "and is needed throughout");
            }
            if falls_through(instruction)
                && index + 1 < instructions.len()
                && register_written(instruction) != Some(register)
                && !dead[index + 1].contains(&register)
            {
                refuse(register, "and needed before the next");
            }
            if let Some(target) = jump_target(instruction)
                && !dead[target as usize].contains(&register)
            {
                refuse(register, &format!("and needed before {target}"));
            }
        }
    }
    broken
}

/// Holds what `answer_all` answers of `code`, in both forms, to the oracle
/// and to the equations.
fn holds(code: &CompiledCode) -> Result<(), String> {
    for retaining in [false, true] {
        dead_sets_agree(code, retaining)?;
        let broken = broken_equations(code, retaining, &every_dead_set(code, retaining));
        if let Some((_, message)) = broken.into_iter().next() {
            return Err(message);
        }
        dead_in_send_agrees(code, retaining)?;
    }
    shared_agree(code)?;
    returned_agrees(code)
}

/// Holds what only blocks may still read of a frame (`Answer::shared`) to
/// what its two forms call dead, which the walk has checked: what the frame
/// needs no more is dead or a block's, never both.
fn shared_agree(code: &CompiledCode) -> Result<(), String> {
    let question = |in_send, retaining| match in_send {
        true => Asked::InSend { retaining },
        false => Asked::Before { retaining },
    };
    for in_send in [false, true] {
        let ask = |retaining| {
            let asks: Vec<(u32, Asked)> = (0..code.instruction_count() as u32)
                .map(|program_counter| (program_counter, question(in_send, retaining)))
                .collect();
            answer_all(code, &asks, Ended::Added, &Cell::new(false)).0
        };
        for (index, (alone, retaining)) in ask(false).iter().zip(ask(true)).enumerate() {
            if !alone.shared.is_empty() {
                return Err(format!("at {index}, no block is said to read a register"));
            }
            let mut both = [flattened(&retaining.dead), flattened(&retaining.shared)].concat();
            both.sort_unstable();
            if both != flattened(&alone.dead) {
                return Err(format!(
                    "at {index}, {:?} are dead and {:?} a block's of {:?}",
                    retaining.dead, retaining.shared, alone.dead
                ));
            }
        }
    }
    Ok(())
}

/// Holds what is dead while an instruction's callee runs
/// (`Asked::InSend`) to the walk, at every instruction: what a path needs
/// after the instruction, whose destination the callee's answer overwrites,
/// or, where nothing is delivered to the frame, what it needs before it.
/// The ended temporaries are left out, which are another list's.
fn dead_in_send_agrees(code: &CompiledCode, retaining: bool) -> Result<(), String> {
    let ask = |asked: Asked| {
        let asks: Vec<(u32, Asked)> = (0..code.instruction_count() as u32)
            .map(|program_counter| (program_counter, asked))
            .collect();
        let sets = answer_all(code, &asks, Ended::LeftOut, &Cell::new(false)).0;
        sets.iter()
            .map(|answer| flattened(&answer.dead).into_iter().collect())
            .collect::<Vec<BTreeSet<u16>>>()
    };
    let dead = ask(Asked::InSend { retaining });
    let tainted = ask(Asked::Tainted);
    let needed = needed_by_walking(code, retaining);
    let needed_at = |index: usize| needed.get(index).cloned().flatten().unwrap_or_default();
    let instructions = code.instructions();
    let (_, always) = what_reads(code, &instructions, retaining);
    for (index, instruction) in instructions.iter().enumerate() {
        if needed[index].is_none() {
            continue;
        }
        let mut after = BTreeSet::new();
        if falls_through(instruction) {
            after = needed_at(index + 1);
            if let Some(written) = register_written(instruction) {
                after.remove(&written);
            }
        }
        if let Some(target) = jump_target(instruction) {
            after.extend(needed_at(target as usize));
        }
        if !falls_through(instruction) && jump_target(instruction).is_none() {
            after = needed_at(index);
        }
        after.extend(&always);
        let expected: BTreeSet<u16> = (0..code.argument_count)
            .chain(first_named(code.argument_count)..code.register_count)
            .filter(|register| !after.contains(register) || tainted[index].contains(register))
            .collect();
        if dead[index] != expected {
            let difference: Vec<&u16> = dead[index].symmetric_difference(&expected).collect();
            return Err(format!(
                "retaining {retaining}: in the send at {index}, {difference:?} differ"
            ));
        }
    }
    Ok(())
}

/// Holds what a returned frame keeps (`Asked::Returned`) to what the blocks
/// of `code` name by reference in it, but for scratch and the inlined
/// blocks' registers, whose words are no variable's.
fn returned_agrees(code: &CompiledCode) -> Result<(), String> {
    // What the body itself reads of its frame, no block does after it.
    let blocks: Vec<Instruction> = code
        .instructions()
        .iter()
        .filter(|instruction| matches!(instruction, Instruction::MakeClosure { .. }))
        .cloned()
        .collect();
    let mut named = BTreeSet::new();
    named_from_blocks(
        &blocks,
        code.stands_in(),
        0,
        code.kind != CodeKind::Block,
        &mut named,
    );
    let marker = code.unwind_marker.is_some() || code.is_kernel_does_not_understand;
    let (sets, _) = answers(code, Asked::Returned, &[0]);
    let dead: BTreeSet<u16> = flattened(&sets[0]).into_iter().collect();
    for register in
        (0..code.argument_count).chain(first_named(code.argument_count)..code.register_count)
    {
        let variable = register < code.local_count
            && !code
                .inlined_lifetimes
                .iter()
                .any(|lifetime| lifetime.registers.contains(&register));
        let kept = variable && named.contains(&register);
        if dead.contains(&register) == kept && !(marker && variable) {
            return Err(format!("returned: r{register} is kept: {kept}"));
        }
    }
    Ok(())
}

/// The inlined blocks' registers a block of `code`, or `code` itself, names
/// by reference in `code`'s frame. The decoder refuses a body with any
/// (`DecodeError::OuterLocalInlined`), which `check` alone does not.
fn inlined_temporaries_named_by_reference(code: &CompiledCode) -> BTreeSet<u16> {
    let mut named = BTreeSet::new();
    // One level out from a block is this frame, none from the body itself.
    named_from_blocks(
        &code.instructions(),
        code.stands_in(),
        0,
        code.kind != CodeKind::Block,
        &mut named,
    );
    named.retain(|register| {
        code.inlined_lifetimes
            .iter()
            .any(|lifetime| lifetime.registers.contains(register))
    });
    named
}

/// What the rule says of `code`, found by walking its paths backwards from
/// every read: register by register, a read is reached from each
/// instruction before it that falls into it without writing the register,
/// or jumps to it. Shares with the pass only the instructions' own effects.
/// `None` where no path from the entry leads.
///
/// It restates what is needed although no instruction reads it -- what the
/// unwinder reads, a factory's arguments, what a block names by reference
/// -- from the same list the pass was written to. So it finds a mistake in
/// how the pass treats one of them, but not a reader in the runtime's Rust
/// code that is missing from both: such a one shows only where a register
/// called dead is read, by the runtime's own checks.
fn needed_by_walking(code: &CompiledCode, retaining: bool) -> Vec<Option<BTreeSet<u16>>> {
    let instructions = code.instructions();
    let count = instructions.len();
    let reached = reached_instructions(&instructions);
    let (readers, always) = what_reads(code, &instructions, retaining);
    let mut before: Vec<Vec<(usize, Option<u16>)>> = vec![Vec::new(); count];
    for (index, instruction) in instructions.iter().enumerate() {
        if falls_through(instruction) && index + 1 < count {
            before[index + 1].push((index, register_written(instruction)));
        }
        if let Some(target) = jump_target(instruction) {
            before[target as usize].push((index, None));
        }
    }
    let mut needed: Vec<Option<BTreeSet<u16>>> = reached
        .iter()
        .map(|reached| reached.then(|| always.clone()))
        .collect();
    let registers: BTreeSet<u16> = readers.iter().flatten().copied().collect();
    for register in registers {
        let mut visited = vec![false; count];
        let mut worklist: Vec<usize> = (0..count)
            .filter(|index| readers[*index].contains(&register))
            .collect();
        while let Some(index) = worklist.pop() {
            if std::mem::replace(&mut visited[index], true) {
                continue;
            }
            if let Some(needed) = &mut needed[index] {
                needed.insert(register);
            }
            worklist.extend(
                before[index]
                    .iter()
                    .filter(|(_, written)| *written != Some(register))
                    .map(|(earlier, _)| *earlier),
            );
        }
    }
    needed
}

/// Holds `answer_all` to the oracle at every instruction of `code`: dead is
/// every register but the header's that no path reads before writing it,
/// and every one the forward pass says holds nothing.
fn dead_sets_agree(code: &CompiledCode, retaining: bool) -> Result<(), String> {
    let instructions = code.instructions();
    let program_counters: Vec<u32> = (0..instructions.len() as u32).collect();
    let header = code.argument_count..first_named(code.argument_count);
    let forward = tainted_at(
        &instructions,
        code.local_count,
        code.register_count,
        &program_counters,
    );
    let found = every_dead_set(code, retaining);
    let needed = needed_by_walking(code, retaining);
    for (index, needed) in needed.iter().enumerate() {
        let left: BTreeSet<u16> = flattened(&with_ended_temporaries(
            forward[index].clone(),
            &code.inlined_lifetimes,
            index as u32,
        ))
        .into_iter()
        .filter(|register| *register >= header.end)
        .collect();
        let expected: BTreeSet<u16> = match needed {
            None => left,
            Some(needed) => (0..code.register_count)
                .filter(|register| !header.contains(register))
                .filter(|register| !needed.contains(register) || left.contains(register))
                .collect(),
        };
        if found[index] != expected {
            return Err(format!(
                "retaining {retaining}, before {index}: found dead {:?}, the oracle {expected:?}",
                found[index]
            ));
        }
    }
    // One ask of one program counter answers what the ask of all does.
    if let Some(&last) = program_counters.last() {
        let middle = last / 2;
        let single = answers(code, Asked::Before { retaining }, &[middle]).0;
        if flattened(&single[0])
            .into_iter()
            .ne(found[middle as usize].iter().copied())
        {
            return Err(format!("before {middle}: one ask answers {single:?}"));
        }
    }
    Ok(())
}

// spec: bytecode.register-effects
#[test]
fn a_named_register_is_needed_up_to_its_last_read() {
    // One argument, r15 named, scratch from r16.
    let code = method(
        1,
        1,
        4,
        vec![copy(15, 0), send(16, vec![15], 17), load(17), give(17)],
    );
    // The argument is last read by the send, as its receiver, and the
    // variable by the send too, but it is written before that.
    assert_eq!(dead_at(&code, false, 0), vec![2, 3]);
    assert_eq!(dead_at(&code, false, 15), vec![0, 2, 3]);
    // The header's numbers name no register a body reads, and are no
    // register to drop.
    for register in 1..14 {
        assert_eq!(dead_at(&code, false, register), Vec::<usize>::new());
    }
}

#[test]
fn a_loops_variable_is_needed_all_round_the_loop() {
    // r15 is read at the loop's head alone, r16 written in every turn
    // before it is read, r17 read after the loop.
    let code = method(
        1,
        3,
        4,
        vec![
            load(15),
            load(17),
            // 2: the head.
            copy(19, 15),
            load(16),
            copy(19, 16),
            load(19),
            // 6: the back edge.
            Instruction::BranchIfTrue {
                register: 0,
                target: 2,
            },
            give(17),
        ],
    );
    assert_eq!(dead_at(&code, false, 15), vec![0, 7]);
    assert_eq!(dead_at(&code, false, 16), vec![0, 1, 2, 3, 5, 6, 7]);
    assert_eq!(dead_at(&code, false, 17), vec![0, 1]);
    assert_eq!(dead_at(&code, false, 0), vec![7]);
}

#[test]
fn an_outer_loops_variable_is_needed_all_round_an_inner_loop() {
    // r15 is read at the outer head alone, which the inner loop reaches
    // through its own exit and the outer back edge only: a pass that took
    // to the inner back edge what the inner head reads in its first turn
    // would drop it inside. r16 is read there too, but written between the
    // two loops' ends, so the inner loop does not need it.
    let code = method(
        1,
        2,
        3,
        vec![
            load(15),
            load(16),
            // 2: the outer head.
            copy(17, 15),
            copy(17, 16),
            // 4: the inner head, and its exit.
            branch_if_false(7),
            load(17),
            Instruction::Jump { target: 4 },
            // 7
            load(16),
            Instruction::BranchIfTrue {
                register: 0,
                target: 2,
            },
            give(0),
        ],
    );
    assert_eq!(dead_at(&code, false, 15), vec![0, 9]);
    assert_eq!(dead_at(&code, false, 16), vec![0, 1, 4, 5, 6, 7, 9]);
    assert_eq!(dead_sets_agree(&code, false), Ok(()));
}

#[test]
fn a_setters_value_is_needed_through_the_send_that_answers_nothing_of_it() {
    // An assignment through a setter answers the value it passed, which
    // stays in the send's slot: r16, read after the send.
    let code = method(
        1,
        0,
        5,
        vec![copy(16, 0), send(16, vec![16], 17), copy(18, 16), give(18)],
    );
    assert_eq!(dead_at(&code, false, 16), vec![0, 3]);
    // The callee writes no slot for certain, so one the body reads after
    // the send is needed before it as well, whatever its source.
    let from_elsewhere = method(
        1,
        0,
        5,
        vec![copy(16, 0), send(16, vec![0], 17), copy(18, 16), give(18)],
    );
    assert_eq!(dead_at(&from_elsewhere, false, 16), vec![0, 3]);
}

#[test]
fn a_copied_variable_is_read_where_its_closure_is_made() {
    let code = method(
        1,
        1,
        4,
        vec![
            load(15),
            make_closure(16, block(vec![give(14)]), vec![15]),
            send(17, vec![16], 17),
            give(17),
        ],
    );
    for retaining in [false, true] {
        assert_eq!(dead_at(&code, retaining, 15), vec![0, 2, 3]);
    }
}

#[test]
fn a_vector_is_needed_as_long_as_one_of_its_variables() {
    let code = method(
        1,
        1,
        4,
        vec![
            Instruction::MakeVector {
                destination: 15,
                size: 2,
            },
            Instruction::StoreVector {
                vector: 15,
                index: 0,
                source: 0,
            },
            Instruction::LoadVector {
                destination: 16,
                vector: 15,
                index: 1,
            },
            give(16),
        ],
    );
    assert_eq!(dead_at(&code, false, 15), vec![0, 3]);
    assert_eq!(dead_at(&code, false, 0), vec![2, 3]);
}

// spec: bytecode.register.inlined-lifetimes
#[test]
fn an_inlined_blocks_temporary_is_dead_past_its_read_and_past_its_stretch() {
    let mut code = method(
        1,
        1,
        4,
        vec![
            load(15),
            send(16, vec![15], 16),
            load(16),
            load(16),
            give(16),
        ],
    );
    code.inlined_lifetimes = vec![lifetime(15..16, 0..3)].into_boxed_slice();
    assert_eq!(dead_at(&code, false, 15), vec![0, 2, 3, 4]);
    assert_eq!(dead_sets_agree(&code, false), Ok(()));
}

#[test]
fn an_unwind_marker_keeps_what_the_unwinder_reads() {
    // Two arguments, r16 the marker's local, r17 another variable, none of
    // them read by the body.
    let marked = |marker| {
        let mut code = method(
            2,
            2,
            4,
            vec![load(16), load(17), send(18, Vec::new(), 18), give(18)],
        );
        code.unwind_marker = Some(marker);
        code
    };
    for marker in [
        UnwindMarker::Handler {
            class_register: 0,
            block_register: 1,
            active_register: 16,
        },
        UnwindMarker::Ensure {
            block_register: 0,
            complete_register: 16,
        },
        UnwindMarker::IfCurtailed {
            block_register: 0,
            complete_register: 16,
        },
    ] {
        let code = marked(marker);
        for retaining in [false, true] {
            for register in [0, 1, 16] {
                assert_eq!(
                    dead_at(&code, retaining, register),
                    Vec::<usize>::new(),
                    "r{register} of {marker:?}"
                );
            }
            assert_eq!(dead_at(&code, retaining, 17), vec![0, 1, 2, 3]);
        }
    }
}

#[test]
fn a_factory_keeps_its_arguments_until_it_hands_them_on() {
    let code = crate::compiler::factory_body(2);
    assert_eq!(
        dead_at(&code, false, 0),
        vec![2, 3],
        "{}",
        crate::bytecode::disassemble(&code, "factory")
    );
    assert_eq!(dead_at(&code, false, 1), vec![2, 3]);
    // The instance is needed until it is answered.
    assert_eq!(dead_at(&code, false, 16), vec![0]);
}

#[test]
fn the_kernels_does_not_understand_keeps_its_message() {
    let marked = |is_kernel_does_not_understand| {
        let mut code = method(1, 0, 4, vec![copy(15, 0), send(15, vec![15], 15), give(15)]);
        code.is_kernel_does_not_understand = is_kernel_does_not_understand;
        code
    };
    for retaining in [false, true] {
        assert_eq!(dead_at(&marked(true), retaining, 0), Vec::<usize>::new());
        // The send reads it last, as its receiver.
        assert_eq!(dead_at(&marked(false), retaining, 0), vec![2]);
    }
}

// spec: vm.compiler.fallback-closure-by-reference
#[test]
fn a_block_that_reads_by_reference_needs_what_it_names_until_it_is_made() {
    // r16 and r17 are named by the blocks alone, r17 from two frames in;
    // r18 by none. r16 is read where the block is made, or the collector
    // would take it before the block could.
    let inner = block(vec![
        Instruction::StoreOuterLocal {
            source: 14,
            depth: 2,
            index: 17,
        },
        give(14),
    ]);
    let outer = block(vec![
        Instruction::LoadOuterLocal {
            destination: 18,
            depth: 1,
            index: 16,
        },
        make_closure(19, inner, Vec::new()),
        give(18),
    ]);
    let code = method(
        2,
        3,
        4,
        vec![
            load(16),
            load(17),
            load(18),
            make_closure(19, outer, Vec::new()),
            send(20, vec![19], 19),
            give(19),
        ],
    );
    assert_eq!(dead_at(&code, false, 16), vec![0, 4, 5]);
    assert_eq!(dead_at(&code, false, 17), vec![0, 1, 4, 5]);
    assert_eq!(dead_at(&code, false, 18), vec![0, 1, 2, 3, 4, 5]);
    // Once such a block may be made, they are never dead but the block's.
    assert_eq!(dead_at(&code, true, 16), Vec::<usize>::new());
    assert_eq!(dead_at(&code, true, 17), Vec::<usize>::new());
    assert_eq!(dead_at(&code, true, 18), vec![0, 1, 2, 3, 4, 5]);
}

/// What a stretch that ended left in an inlined block's register is no
/// block's, though one names the register, as only a body the decoder
/// refuses can have it: a collection would trace what may be a stale handle.
// spec: vm.heap.shared-registers-traced-through-closures
// spec: vm.activation.dead-registers-nilled
#[test]
fn a_register_whose_stretch_has_ended_is_left_to_no_block() {
    let named = block(vec![
        Instruction::LoadOuterLocal {
            destination: 14,
            depth: 1,
            index: 16,
        },
        give(14),
    ]);
    let mut code = method(
        2,
        2,
        4,
        vec![
            load(16),
            make_closure(18, named, Vec::new()),
            load(17),
            give(18),
        ],
    );
    let shared_at = |code: &CompiledCode, program_counter| {
        let asked = (program_counter, Asked::Before { retaining: true });
        let answer = answer_all(code, &[asked], Ended::Added, &Cell::new(false)).0;
        (flattened(&answer[0].dead), flattened(&answer[0].shared))
    };
    let (dead, shared) = shared_at(&code, 2);
    assert!(!dead.contains(&16));
    assert_eq!(shared, [16]);
    code.inlined_lifetimes = [InlinedLifetime {
        registers: 16..17,
        instructions: 0..2,
    }]
    .into();
    let (dead, shared) = shared_at(&code, 2);
    assert!(dead.contains(&16));
    assert_eq!(shared, Vec::<u16>::new());
}

#[test]
fn an_outer_access_that_ends_at_its_own_frame_reads_it() {
    // Only a crafted image makes one: a depth of none, or one past a
    // method, which no frame lies outside of.
    for (kind, depth, reads) in [
        (CodeKind::Method, 0, true),
        (CodeKind::Method, 3, true),
        (CodeKind::Block, 0, true),
        (CodeKind::Block, 1, false),
    ] {
        let code = body_of(
            kind,
            1,
            1,
            4,
            vec![
                load(15),
                load(17),
                Instruction::LoadOuterLocal {
                    destination: 16,
                    depth,
                    index: 15,
                },
                give(16),
            ],
        );
        let expected = if reads { vec![0, 3] } else { vec![0, 1, 2, 3] };
        assert_eq!(dead_at(&code, false, 15), expected, "{kind:?} at {depth}");
        assert_eq!(dead_sets_agree(&code, false), Ok(()));
    }
}

/// A crafted body whose named registers are read and written as they come,
/// with forward jumps that cross and loops that nest as they please; its
/// blocks name its registers by reference from one and two frames in. Among
/// the rest are vectors, accesses by reference that end at the body's own
/// frame, mirror sends and an initializer's call. With `lifetimes`, the
/// last named register is an inlined block's, live over one or two
/// stretches, each of which writes it first.
fn crafted_needs(
    generator: &mut Generator,
    length: u32,
    named: u16,
    scratch: u16,
    lifetimes: bool,
) -> CompiledCode {
    let argument_count = 2u16;
    let first = first_named(argument_count);
    let temporary = first + named - 1;
    let stretches: Vec<Range<u32>> = if lifetimes {
        let start = generator.next(length / 2);
        let end = start + 2 + generator.next(length / 2);
        let again = end + 1 + generator.next(4);
        std::iter::once(start..end)
            .chain(
                (again + 2 < length).then(|| again..again + 2 + generator.next(length - again - 2)),
            )
            .collect()
    } else {
        Vec::new()
    };
    let hidden = std::cell::Cell::new(false);
    let any_named = |generator: &mut Generator| {
        let choices = argument_count + named - u16::from(hidden.get());
        let register = generator.next(u32::from(choices)) as u16;
        if register < argument_count {
            register
        } else {
            register - argument_count + first
        }
    };
    let written = |generator: &mut Generator| first + generator.next(u32::from(named)) as u16;
    let any_scratch =
        |generator: &mut Generator| first + named + generator.next(u32::from(scratch)) as u16;
    let mut body = Vec::new();
    for index in 0..length {
        if stretches.iter().any(|stretch| stretch.start == index) {
            body.push(load(temporary));
            continue;
        }
        hidden.set(lifetimes && !stretches.iter().any(|stretch| stretch.contains(&index)));
        let instruction = match generator.next(21) {
            0 | 1 => load(written(generator)),
            2..=4 => copy(written(generator), any_named(generator)),
            5 => copy(any_scratch(generator), any_named(generator)),
            6 => {
                let source = any_named(generator);
                send(any_scratch(generator), vec![source], written(generator))
            }
            7 | 8 => Instruction::BranchIfFalse {
                register: any_named(generator),
                target: index + 1 + generator.next(length - index),
            },
            9 => Instruction::IntegerBinary {
                operation: crate::bytecode::IntegerOperation::Add,
                destination: written(generator),
                left: any_named(generator),
                right: any_named(generator),
                target: index + 1 + generator.next(length - index),
            },
            10 => Instruction::Jump {
                target: index + 1 + generator.next((length - index).min(4)),
            },
            11 | 12 => Instruction::BranchIfTrue {
                register: any_named(generator),
                target: index.saturating_sub(generator.next(12)),
            },
            14 => Instruction::MakeVector {
                destination: written(generator),
                size: 2,
            },
            15 => Instruction::StoreVector {
                vector: any_named(generator),
                index: 0,
                source: any_named(generator),
            },
            16 => Instruction::LoadVector {
                destination: written(generator),
                vector: any_named(generator),
                index: 1,
            },
            17 => Instruction::StoreOuterLocal {
                source: any_named(generator),
                depth: generator.next(3) as u16,
                index: any_named(generator),
            },
            18 => Instruction::LoadOuterLocal {
                destination: written(generator),
                depth: generator.next(3) as u16,
                index: any_named(generator),
            },
            19 => Instruction::SendMirror {
                primitive: MirrorPrimitive::from_index(0),
                mirror_register: any_named(generator),
                subject_register: any_named(generator),
                argument_base: first + named,
                argument_sources: vec![any_named(generator)],
                destination: written(generator),
                failure: index + 1 + generator.next(length - index),
            },
            20 => Instruction::InitializeInstance {
                instance: any_named(generator),
                destination: written(generator),
                call_site: CallSite::UNCACHED,
            },
            _ => {
                let named = any_named(generator);
                let deeper = any_named(generator);
                let inner = block(vec![
                    Instruction::LoadOuterLocal {
                        destination: 14,
                        depth: 2,
                        index: deeper,
                    },
                    give(14),
                ]);
                make_closure(
                    written(generator),
                    block(vec![
                        Instruction::LoadOuterLocal {
                            destination: 14,
                            depth: 1,
                            index: named,
                        },
                        make_closure(15, inner, Vec::new()),
                        give(14),
                    ]),
                    vec![any_named(generator)],
                )
            }
        };
        body.push(instruction);
    }
    hidden.set(lifetimes && !stretches.iter().any(|stretch| stretch.contains(&length)));
    body.push(give(any_named(generator)));
    let mut code = method(argument_count, named, scratch, body);
    code.inlined_lifetimes = stretches
        .into_iter()
        .map(|stretch| lifetime(temporary..temporary + 1, stretch))
        .collect();
    code
}

/// How many of the crafted bodies held to the oracle had what.
#[derive(Debug, Default)]
struct Crafted {
    accepted: u32,
    deepest: usize,
    vectors: u32,
    own_stores: u32,
    mirror_sends: u32,
    initializers: u32,
    two_stretches: u32,
    /// Those `check` accepts and the decoder refuses, since they name an
    /// inlined block's temporary by reference; none of the accepted.
    named_temporaries: u32,
}

/// Holds every accepted one of `rounds` crafted bodies to the oracle in both
/// forms.
fn crafted_needs_agree(
    seed: u64,
    rounds: u32,
    longest: u32,
    widest: u32,
    lifetimes: bool,
) -> Crafted {
    let mut generator = Generator(seed);
    let mut crafted = Crafted::default();
    for round in 0..rounds {
        let length = 4 + generator.next(longest);
        let named = 2 + generator.next(widest) as u16;
        let scratch = 2 + generator.next(6) as u16;
        let code = crafted_needs(&mut generator, length, named, scratch, lifetimes);
        if check_code(&code).is_err() {
            continue;
        }
        if !inlined_temporaries_named_by_reference(&code).is_empty() {
            crafted.named_temporaries += 1;
            continue;
        }
        crafted.accepted += 1;
        let instructions = code.instructions();
        let has = |wanted: fn(&Instruction) -> bool| u32::from(instructions.iter().any(wanted));
        crafted.vectors += has(|one| matches!(one, Instruction::LoadVector { .. }));
        crafted.own_stores += has(|one| matches!(one, Instruction::StoreOuterLocal { .. }));
        crafted.mirror_sends += has(|one| matches!(one, Instruction::SendMirror { .. }));
        crafted.initializers += has(|one| matches!(one, Instruction::InitializeInstance { .. }));
        crafted.two_stretches += u32::from(code.inlined_lifetimes.len() == 2);
        let (_, spent) = answers(&code, Asked::Before { retaining: false }, &[0]);
        crafted.deepest = crafted.deepest.max(
            spent
                .expect("a small body is within the bound")
                .peak_open_loops,
        );
        if let Err(message) = holds(&code) {
            panic!(
                "round {round}: {message}\n{:?}\n{}",
                code.inlined_lifetimes,
                crate::bytecode::disassemble(&code, "body")
            );
        }
    }
    eprintln!("{crafted:?}");
    crafted
}

/// As many loops as may be open at once, each head and each back edge
/// reading and writing registers of its own choice, over few registers.
fn deepest_loops_over_few_registers(generator: &mut Generator) -> CompiledCode {
    let depth = LOOP_LIMIT as u32;
    let named = 24;
    let any = |generator: &mut Generator| first_named(1) + generator.next(named) as u16;
    let mut body = Vec::new();
    for _ in 0..depth {
        body.push(if generator.next(4) == 0 {
            load(any(generator))
        } else {
            copy(any(generator), any(generator))
        });
    }
    for index in 0..depth {
        body.push(copy(any(generator), any(generator)));
        body.push(Instruction::BranchIfTrue {
            register: any(generator),
            target: depth - 1 - index,
        });
    }
    body.push(give(any(generator)));
    method(1, named as u16, 2, body)
}

#[test]
fn the_equations_find_a_register_dropped_across_a_back_edge() {
    // r15 is read at the loop's head alone, so what needs it at the back
    // edge is the next turn.
    let code = method(
        1,
        1,
        3,
        vec![
            load(15),
            // 1: the head.
            copy(16, 15),
            load(17),
            Instruction::BranchIfTrue {
                register: 0,
                target: 1,
            },
            give(0),
        ],
    );
    let mut dead = every_dead_set(&code, false);
    assert_eq!(broken_equations(&code, false, &dead), Vec::new());
    // Dropped in the whole of the loop past the read, so that only the edge
    // back tells.
    dead[2].insert(15);
    dead[3].insert(15);
    assert_eq!(
        broken_equations(&code, false, &dead),
        vec![(
            15,
            "retaining false: r15 is dead before 3, and needed before 1".to_string()
        )]
    );
}

#[test]
fn an_inlined_temporary_named_by_reference_breaks_an_equation() {
    // r15 is an inlined block's, live at 1 and 2 alone, and a block names it
    // by reference. `check` holds only the registers an instruction names in
    // its own frame to the lifetimes, so it accepts the body, but the
    // collector drops r15 outside the stretch whatever a block may still
    // read. The leftover wins in `answer_all` too, as the frame holds
    // nothing there to keep. So the decoder refuses the name itself.
    let naming = block(vec![
        Instruction::LoadOuterLocal {
            destination: 14,
            depth: 1,
            index: 15,
        },
        give(14),
    ]);
    let mut code = method(
        1,
        1,
        3,
        vec![
            load(16),
            load(15),
            make_closure(16, naming, Vec::new()),
            give(16),
        ],
    );
    code.inlined_lifetimes = vec![lifetime(15..16, 1..3)].into_boxed_slice();
    assert_eq!(check_code(&code), Ok(()));
    assert_eq!(
        inlined_temporaries_named_by_reference(&code),
        BTreeSet::from([15])
    );
    assert_eq!(dead_at(&code, true, 15), vec![0, 3]);
    let broken = broken_equations(&code, true, &every_dead_set(&code, true));
    assert_eq!(
        broken,
        [
            "0, and is needed throughout",
            "0, and needed before the next",
            "3, and is needed throughout",
        ]
        .map(|how| (15, format!("retaining true: r15 is dead before {how}")))
    );
}

/// What crafted bodies need, before an instruction, in a send and at a
/// return, is what the oracle walks and breaks no equation.
// spec: bytecode.register-effects
#[test]
fn what_crafted_bodies_need_agrees_with_the_oracle() {
    let crafted = crafted_needs_agree(0x5EAD_5EAD, 12_000, 30, 10, false);
    assert!(crafted.accepted > 2000 && crafted.deepest >= 3);
    for each in [
        crafted.vectors,
        crafted.own_stores,
        crafted.mirror_sends,
        crafted.initializers,
    ] {
        assert!(each > 500, "{crafted:?}");
    }
    // Wider than a word, so that every bitset operation crosses words.
    let crafted = crafted_needs_agree(0x00B1_75E7, 2000, 30, 200, false);
    assert!(crafted.accepted > 300, "{crafted:?}");
    let crafted = crafted_needs_agree(0x11FE_71ED, 12_000, 30, 6, true);
    assert!(
        crafted.accepted > 1000 && crafted.two_stretches > 200 && crafted.deepest >= 2,
        "{crafted:?}"
    );
    let mut generator = Generator(0xDEE9_1009);
    for _ in 0..20 {
        let code = deepest_loops_over_few_registers(&mut generator);
        assert_eq!(measure_needs(&code, "deep").peak_open_loops, LOOP_LIMIT);
        assert_eq!(holds(&code), Ok(()));
    }
}

/// The same of every compiled body, a test of its own since it is by far
/// the longer: the commit gate runs the crafted bodies locally and leaves
/// this walk to GitHub (`xtask/src/commit_choice.rs`).
// spec: bytecode.register-effects
#[test]
fn what_every_compiled_body_needs_agrees_with_the_oracle() {
    let mut bodies = 0usize;
    let mut kept_by_reference = 0usize;
    let mut with_lifetimes = 0usize;
    let mut most_work = (0u64, String::new());
    let mut largest = Largest::default();
    for_each_compiled_body(|label, code| {
        bodies += 1;
        with_lifetimes += usize::from(!code.inlined_lifetimes.is_empty());
        // What the decoder refuses of an image, no declaration compiles to.
        assert_eq!(
            inlined_temporaries_named_by_reference(code),
            BTreeSet::new(),
            "{label}"
        );
        let held = holds(code);
        assert!(
            held == Ok(()),
            "{label}: {held:?}\n{}",
            crate::bytecode::disassemble(code, "body")
        );
        let spent = measure_needs(code, label);
        assert!(
            spent.work < NEEDS_WORK_LIMIT / 100,
            "{label}: {} of the work limit",
            spent.work
        );
        largest.record(&spent, label);
        if spent.work > most_work.0 {
            most_work = (spent.work, label.to_string());
        }
        kept_by_reference += usize::from(
            code.outer_reach == 0 && every_dead_set(code, true) != every_dead_set(code, false),
        );
    });
    largest.report("what every compiled body needs");
    eprintln!("most work of an ask {} ({})", most_work.0, most_work.1);
    assert!(bodies > 10_000, "only {bodies} bodies");
    assert!(kept_by_reference > 0, "no body makes a block by reference");
    assert!(
        with_lifetimes > 50,
        "only {with_lifetimes} bodies with lifetimes"
    );
}

/// Asks what `code` needs at every instruction and holds the backward pass
/// to its bound: at most the pending targets, each open loop's set, the
/// current one and the one kept across a loop's first walk at once; at most
/// eight bitset operations each time it walks an instruction, one walk and
/// one more for each loop around it; and at most two an answer. The body is
/// within the bound.
fn measure_needs(code: &CompiledCode, label: &str) -> Spent {
    let program_counters: Vec<u32> = (0..code.instruction_count() as u32).collect();
    let spent = match answers(code, Asked::Before { retaining: true }, &program_counters) {
        (_, Some(spent)) => spent,
        (_, None) => panic!("{label}: past the bound"),
    };
    assert!(spent.peak_pending <= PENDING_LIMIT);
    assert!(spent.peak_open_loops <= LOOP_LIMIT);
    assert!(spent.peak_bitsets <= PENDING_LIMIT + LOOP_LIMIT + 2);
    assert!(
        spent.most_word_operations <= 8 * spent.words as u64,
        "{label}: {} word operations",
        spent.most_word_operations
    );
    assert!(spent.most_answer_operations <= 2 * spent.words as u64);
    assert!(
        spent.walked <= (spent.peak_open_loops as u64 + 1) * code.instruction_count() as u64,
        "{label}: {} walks",
        spent.walked
    );
    spent
}

/// Loops nested `depth` deep around `inside`, then an instruction for each
/// jump that may leave them, in a body whose register file is as wide as
/// one can be.
fn deep_loops(depth: u32, inside: &[Instruction]) -> CompiledCode {
    let mut body: Vec<Instruction> = (0..depth).map(|_| load(20)).collect();
    let first = depth;
    for instruction in inside {
        let mut instruction = instruction.clone();
        if let Some(target) = jump_target(&instruction) {
            instruction.set_target(first + target);
        }
        body.push(instruction);
    }
    body.extend((0..depth).map(|index| Instruction::BranchIfTrue {
        register: 0,
        target: depth - 1 - index,
    }));
    body.extend((0..PENDING_LIMIT).map(|_| load(20)));
    body.push(give(0));
    let mut code = CompiledCode::new(
        CodeKind::Method,
        body,
        1,
        u16::MAX,
        0,
        Vec::new(),
        ns_syntax::Span::new(0, 0),
    );
    code.local_count = 30;
    code
}

#[test]
fn a_crafted_body_s_cost_stays_within_the_bound() {
    // The most targets and the most loops at once, over the widest register
    // file: 257 jumps inside 128 loops, each out of them all, so that their
    // targets are walked once.
    let targets = PENDING_LIMIT as u32;
    let depth = LOOP_LIMIT as u32;
    let branches: Vec<Instruction> = (0..targets)
        .map(|index| branch_if_false(targets + depth + index))
        .collect();
    let code = deep_loops(depth, &branches);
    let spent = measure_needs(&code, "the widest");
    eprintln!(
        "{} bitsets, {} bytes, {} walks of {} instructions, {} word operations at most, work {}",
        spent.peak_bitsets,
        spent.peak_bytes,
        spent.walked,
        code.instruction_count(),
        spent.most_word_operations,
        spent.work
    );
    assert_eq!(spent.words, 1024);
    assert_eq!(spent.peak_pending, PENDING_LIMIT);
    assert_eq!(spent.peak_open_loops, LOOP_LIMIT);
    assert_eq!(dead_sets_agree_with_forward(&code), Ok(false));

    // A long body at the bottom of as many loops would be walked 129 times:
    // past the bound, decided before the walk, nothing is dead but what the
    // forward pass says.
    let long = deep_loops(LOOP_LIMIT as u32, &vec![load(20); 40_000]);
    assert_eq!(check_code(&long), Ok(()));
    assert!(
        answers(&long, Asked::Before { retaining: false }, &[0])
            .1
            .is_none()
    );
    assert_eq!(dead_sets_agree_with_forward(&long), Ok(true));
    // A body without a loop is walked once. The bound counts every question
    // of every one of its instructions, whichever are asked.
    let flat = deep_loops(0, &vec![load(20); 4_600]);
    assert_eq!(
        measure_needs(&flat, "flat").walked,
        flat.instruction_count() as u64
    );

    // Every compiled form the parser lets nest, at its deepest.
    for &(shape, at_the_limit) in SHAPES {
        let depth = if at_the_limit {
            deepest(shape, "(a f: (b g: a))")
        } else {
            6
        };
        let source = nested(depth, shape, "(a f: (b g: a))");
        for lowering in [Lowering::Optimized, Lowering::Reference] {
            let mut codes = Vec::new();
            collect(
                &Rc::new(compile_first_method(&source, lowering)),
                &mut codes,
            );
            for code in codes {
                measure_needs(&code, shape);
            }
        }
    }
}

fn check_code(code: &CompiledCode) -> Result<(), LeftoverRefusal> {
    check(
        &code.instructions(),
        code.local_count,
        code.register_count,
        &code.inlined_lifetimes,
    )
}

/// Whether what is dead in `code` is what the forward pass says and no
/// more, at a few of its instructions; an error if it is ever less.
fn dead_sets_agree_with_forward(code: &CompiledCode) -> Result<bool, String> {
    let last = code.instruction_count() as u32 - 1;
    let program_counters = [0, last / 2, last];
    let forward = tainted_at(
        &code.instructions(),
        code.local_count,
        code.register_count,
        &program_counters,
    );
    let dead = answers(code, Asked::Before { retaining: false }, &program_counters).0;
    for (left, dead) in forward.iter().zip(&dead) {
        let dead: BTreeSet<u16> = flattened(dead).into_iter().collect();
        if let Some(missing) = flattened(left).iter().find(|left| !dead.contains(left)) {
            return Err(format!("r{missing} holds a leftover and is not dead"));
        }
    }
    Ok(forward == dead)
}

#[test]
fn many_blocks_cost_an_answer_no_more_than_one() {
    // 2^12 blocks, each naming one register: a program counter's answer in
    // the retaining form takes what they name together as one bitset.
    let named = 1900u16;
    let naming = |index: u16| {
        block(vec![
            Instruction::LoadOuterLocal {
                destination: 14,
                depth: 1,
                index,
            },
            give(14),
        ])
    };
    // Every other register, so that no two of them join.
    let blocks: Vec<_> = (0..named / 2)
        .map(|index| naming(first_named(1) + 2 * index))
        .collect();
    let mut body: Vec<Instruction> = (0..1usize << 12)
        .map(|index| {
            make_closure(
                first_named(1) + named,
                Rc::clone(&blocks[index % blocks.len()]),
                Vec::new(),
            )
        })
        .collect();
    body.push(give(0));
    let code = method(1, named, 2, body);
    let program_counters: Vec<u32> = (0..code.instruction_count() as u32).step_by(4).collect();
    let (dead, spent) = answers(&code, Asked::Before { retaining: true }, &program_counters);
    let spent = spent.expect("within the bound");
    eprintln!(
        "{} word operations an answer, {} words, work {}",
        spent.most_answer_operations, spent.words, spent.work
    );
    assert!(spent.most_answer_operations <= 2 * spent.words as u64);
    let first: BTreeSet<u16> = flattened(&dead[0]).into_iter().collect();
    assert!(!first.contains(&first_named(1)) && first.contains(&(first_named(1) + 1)));

    // Blocks past what is read of them name every named register, 1,024
    // words each: that is counted, and is past the bound here.
    let long = {
        let mut instructions = vec![load(14); 1 << 19];
        instructions.push(Instruction::LoadOuterLocal {
            destination: 14,
            depth: 1,
            index: 15,
        });
        instructions.push(give(14));
        block(instructions)
    };
    let mut body = vec![make_closure(u16::MAX - 1, long, Vec::new()); 40_000];
    body.push(give(0));
    let code = method(1, u16::MAX - 17, 2, body);
    assert_eq!(check_code(&code), Ok(()));
    assert!(
        answers(&code, Asked::Before { retaining: true }, &[0])
            .1
            .is_none()
    );
}

#[test]
fn a_block_shared_thirty_times_over_is_read_once() {
    // A block made twice by one that is made twice, thirty times over: the
    // walk of what blocks name reads each once, not once for each of the
    // 2^30 ways to it.
    let mut code = block(vec![
        Instruction::LoadOuterLocal {
            destination: 14,
            depth: 31,
            index: 16,
        },
        give(14),
    ]);
    for _ in 0..30 {
        code = block(vec![
            make_closure(14, Rc::clone(&code), Vec::new()),
            make_closure(15, code, Vec::new()),
            give(14),
        ]);
    }
    let body = method(
        2,
        2,
        3,
        vec![
            load(16),
            load(17),
            make_closure(18, code, Vec::new()),
            give(18),
        ],
    );
    assert_eq!(dead_at(&body, false, 16), vec![0, 3]);
    assert_eq!(dead_at(&body, false, 17), vec![0, 1, 2, 3]);
    assert_eq!(dead_at(&body, true, 16), Vec::<usize>::new());
    assert_eq!(dead_at(&body, true, 17), vec![0, 1, 2, 3]);
}

/// A method that sends its first temporary once and then runs `and:` and
/// `or:` nested in each other `levels` times (issue 380's program).
fn read_before_nested_conditionals(levels: usize) -> CompiledCode {
    let mut nested = String::from("1");
    for _ in 0..levels {
        nested = format!("a and: [(b g: a) or: [{nested}]]");
    }
    compile_first_method(
        &format!(
            "class X = Object new () (\n  run: a with: b = (\n    | early |\n    early:: a g: b.\n    b g: early.\n    ^{nested}\n  )\n) : ()\n"
        ),
        Lowering::Optimized,
    )
}

/// What the blocks of a body name is found by reading each of them once a
/// level, however many of the blocks around it make it: twice the levels
/// are twice the bodies, each twice as long.
// spec: runtime.memory.variable-lifetime
#[test]
fn nested_blocks_are_read_once_for_what_they_name() {
    let read = |levels: usize| {
        let code = Rc::new(read_before_nested_conditionals(levels));
        let mut bodies = Vec::new();
        collect(&code, &mut bodies);
        bodies.pop();
        let instructions: usize = bodies.iter().map(|body| body.instruction_count()).sum();
        let before = BLOCKS_READ.get();
        super::named_by_blocks(&code, &code.instructions());
        let read = BLOCKS_READ.get() - before;
        eprintln!("{levels} levels: {read} instructions read of {instructions}");
        // The innermost block names nothing and is not read.
        assert!(read <= instructions, "{read} read of {instructions}");
        assert!(read > instructions - 10, "{read} read of {instructions}");
        read
    };
    let (once, twice) = (read(20), read(40));
    assert!(twice <= once * 4 + once / 4, "{once} at 20, {twice} at 40");
}

/// A variable past its last read is dead at every closure made after it,
/// however deep the conditionals that make them nest.
// spec: runtime.memory.variable-lifetime
#[test]
fn a_variable_is_dead_past_its_last_read_before_sixty_nested_conditionals() {
    let code = read_before_nested_conditionals(60);
    let early = first_named(code.argument_count);
    let dead: BTreeSet<usize> = dead_at(&code, false, early).into_iter().collect();
    let instructions = code.instructions();
    let last_read = instructions
        .iter()
        .rposition(|instruction| registers_read(instruction).any(|read| read == early))
        .expect("`early` is read");
    let reached = reached_instructions(&instructions);
    let kept: Vec<usize> = (last_read + 1..instructions.len())
        .filter(|index| reached[*index] && !dead.contains(index))
        .collect();
    assert_eq!(kept, Vec::<usize>::new(), "kept past {last_read}");
}

#[test]
fn blocks_past_the_bound_keep_every_named_register() {
    // Three blocks of half the bound each, none of which names r16 or r17:
    // the third is not read, and taken to name both.
    let long = |register| {
        let mut instructions = vec![load(14); (INSTRUCTION_LIMIT / 2) as usize - 2];
        instructions.push(Instruction::LoadOuterLocal {
            destination: 14,
            depth: 1,
            index: register,
        });
        instructions.push(give(14));
        make_closure(18, block(instructions), Vec::new())
    };
    let body = |blocks: Vec<Instruction>| {
        let mut instructions = vec![load(16), load(17)];
        instructions.extend(blocks);
        instructions.push(give(18));
        method(2, 2, 3, instructions)
    };
    let within = body(vec![long(0), long(0)]);
    assert_eq!(dead_at(&within, false, 17), vec![0, 1, 2, 3, 4]);
    let past = body(vec![long(0), long(0), long(0)]);
    assert_eq!(dead_at(&past, false, 16), vec![0, 5]);
    assert_eq!(dead_at(&past, false, 17), vec![0, 1, 5]);
    for register in [0, 1, 16, 17] {
        assert_eq!(dead_at(&past, true, register), Vec::<usize>::new());
    }
}

/// A block naming every other of `names` registers, made as many times by
/// one method, which only a crafted image holds: what is kept of its names
/// follows the block and not its makers, and the ranges gone over have a
/// limit. Past it the block is taken to name every named register.
// spec: vm.activation.dead-registers-nilled
// spec: image.untrusted
#[test]
fn a_block_of_many_names_made_many_times_costs_a_bounded_answer() {
    let first = first_named(0);
    let ask = |names: u16| {
        let mut instructions: Vec<Instruction> = (0..names)
            .map(|name| Instruction::LoadOuterLocal {
                destination: 14,
                depth: 1,
                index: first + 2 * name,
            })
            .collect();
        instructions.push(give(14));
        let named = 2 * names;
        let making = make_closure(first + named, block(instructions), Vec::new());
        let mut instructions = vec![making; usize::from(names)];
        instructions.push(give(first + named));
        let code = method(0, named, 2, instructions);
        assert_eq!(check_code(&code), Ok(()));
        let (kept, walked) = (NAMES_KEPT.get(), NAMES_WALKED.get());
        let (dead, spent) = answers(&code, Asked::Before { retaining: true }, &[0]);
        let cost = (NAMES_KEPT.get() - kept, NAMES_WALKED.get() - walked);
        eprintln!(
            "{names} names and makers: {} kept, {} walked",
            cost.0, cost.1
        );
        let dead: BTreeSet<u16> = flattened(&dead[0]).into_iter().collect();
        assert!((0..names).all(|name| !dead.contains(&(first + 2 * name))));
        // Exact where the whole question is within the pass's limits.
        assert_eq!(dead.contains(&(first + 1)), spent.is_some());
        assert_eq!(spent.is_some(), names <= 2_000, "{names}");
        // The answers' limit goes over them once, and in a body it lets
        // through the work's limit, the form that keeps them and the walk.
        (cost.0, cost.1, if spent.is_some() { 4 } else { 1 })
    };
    for names in [1_000, 2_000, 4_000, 8_000] {
        let (kept, walked, times) = ask(names);
        // The block's own ranges, and the one of every named register.
        assert!(kept <= usize::from(names) + 1, "{names}: {kept} kept");
        assert!(
            walked <= times * (MADE_LIMIT + u64::from(names)),
            "{names}: {walked} walked"
        );
    }
}

/// A body that taints every other of its 8,002 scratch registers for all of
/// `moves` instructions: a load into each of the others first, which the
/// moves then read in turn, or none but the first.
fn tainted_in_stripes(moves: u16, reading_each: bool) -> CompiledCode {
    let scratch = 8_002;
    let first = first_named(0);
    let loaded = || (first..first + scratch).step_by(2);
    let mut instructions: Vec<Instruction> = loaded().map(load).collect();
    let sources = loaded().take(if reading_each { usize::MAX } else { 1 });
    instructions.extend(
        sources
            .cycle()
            .take(usize::from(moves))
            .map(|source| Instruction::Move {
                destination: first,
                source,
            }),
    );
    instructions.push(Instruction::Return { register: first });
    method(0, 0, scratch, instructions)
}

/// Two bodies `check` accepts whose tainted registers come to 262,069,502
/// and 40,014,002 ranges over their instructions, since each load but the
/// first splits what is tainted once more. A snapshot, which takes them all
/// at once, is refused after `ANSWER_LIMIT` of them. The collector, which
/// has to have each, keeps no more than that of them at any time, however
/// many it asks, and answers one it asks again as it did. The backward pass
/// refuses the first body and takes the second, whose own answers are few.
// spec: vm.activation.dead-registers-nilled
#[test]
fn what_a_crafted_body_keeps_of_its_dead_registers_is_bounded() {
    for (moves, reading_each) in [(63_500, true), (8_000, false)] {
        let code = Rc::new(tainted_in_stripes(moves, reading_each));
        assert_eq!(
            check(
                &code.instructions(),
                code.local_count,
                code.register_count,
                &[]
            ),
            Ok(())
        );
        let asked = Asked::Before { retaining: false };
        let every: Vec<(u32, Asked)> = (0..code.instruction_count() as u32)
            .map(|program_counter| (program_counter, asked))
            .collect();
        let sets = RegisterSets::default();
        assert!(
            sets.answer(&code, &code.instructions(), &every, u64::MAX)
                .is_none(),
            "{moves} moves"
        );
        let within = answer_all(&code, &every[..1], Ended::Added, &Cell::new(false)).1;
        assert_eq!(within.is_none(), reading_each, "{moves} moves");
        assert!(KeptSets::shares_room(&code));

        let kept = KeptSets::default();
        let first_answer = kept.registers_at(&code, 5_000, asked).to_vec();
        let last: Vec<(u32, Asked)> = every[every.len() - 4_000..].to_vec();
        let room = (KeptSets::shared_room() / KeptSets::room_of_a_set(&code)) as usize;
        assert!((1_000..4_000).contains(&room), "room for {room}");
        kept.keep_sharing(&[(&code, last[..room].to_vec())]);
        assert!(code.register_sets.ranges() <= ANSWER_LIMIT);
        assert!(
            code.kept_registers_at(5_000, asked).is_none(),
            "it made room"
        );
        assert_eq!(*kept.registers_at(&code, 5_000, asked), *first_answer);
        assert!(code.register_sets.ranges() <= ANSWER_LIMIT);
    }
}

/// What the bodies of one heap keep is bounded over all of them: those whose
/// questions do not all have room share one limit, and those whose do keep
/// theirs only while they hold no more than one limit together, and share the
/// other's room past it, however many there are.
// spec: vm.activation.dead-registers-nilled
// spec: image.untrusted
#[test]
fn what_crafted_bodies_keep_of_their_dead_registers_is_bounded_together() {
    let held = |codes: &[Rc<CompiledCode>]| -> u64 {
        codes.iter().map(|code| code.register_sets.ranges()).sum()
    };
    let asks_of = |code: &CompiledCode| -> Vec<(u32, Asked)> {
        (0..code.instruction_count() as u32)
            .flat_map(|program_counter| {
                [false, true].map(|retaining| (program_counter, Asked::Before { retaining }))
            })
            .collect()
    };

    // Each would fill the limit alone.
    let kept = KeptSets::default();
    let codes: Vec<Rc<CompiledCode>> = (0..3)
        .map(|_| Rc::new(tainted_in_stripes(4_000, false)))
        .collect();
    for code in &codes {
        assert!(KeptSets::shares_room(code));
        let room = (KeptSets::shared_room() / KeptSets::room_of_a_set(code)) as usize;
        let end = code.instruction_count() as u32;
        let last = (end - room as u32..end)
            .map(|program_counter| (program_counter, Asked::Tainted))
            .collect();
        kept.keep_sharing(&[(code, last)]);
        // Its answers have one list of the two the room counts, and every
        // other register in it.
        assert!(code.register_sets.ranges() > ANSWER_LIMIT / 4);
        assert!(held(&codes) <= ANSWER_LIMIT, "{} held", held(&codes));
    }

    let kept = KeptSets::default();
    let codes: Vec<Rc<CompiledCode>> = (0..32)
        .map(|_| Rc::new(dead_in_stripes(CodeKind::Method, 600)))
        .collect();
    let mut one = 0;
    for code in &codes {
        assert!(!KeptSets::shares_room(code), "every question has room");
        let asks = asks_of(code);
        if !kept.keep_for_good(code, &asks) {
            assert!(KeptSets::shares_room(code), "it shares from now on");
            kept.keep_sharing(&[(code, asks)]);
        }
        one = code.register_sets.ranges();
        assert!(held(&codes) <= 2 * ANSWER_LIMIT, "{} held", held(&codes));
    }
    assert!(one * codes.len() as u64 > 2 * ANSWER_LIMIT, "{one} each");
    assert!(codes[0].register_sets.len() > 0, "kept for good");
}

/// How many ranges of tainted registers `code` has at its instructions
/// together, what `RegisterSets::answer` holds to `MOST_ANSWERED`.
#[cfg(ns_jit)]
pub(crate) fn tainted_ranges(code: &CompiledCode) -> u64 {
    let program_counters: Vec<u32> = (0..code.instruction_count() as u32).collect();
    tainted_at(
        &code.instructions(),
        code.local_count,
        code.register_count,
        &program_counters,
    )
    .iter()
    .map(|ranges| ranges.len() as u64)
    .sum()
}

/// A body like `tainted_in_stripes`' whose dead registers stay in as many
/// ranges as its `stripes` registers divide them into: each is loaded, one in
/// two of the registers, and then read once, so that the last is needed
/// longest.
pub(crate) fn dead_in_stripes(kind: CodeKind, stripes: u16) -> CompiledCode {
    dead_in_stripes_after(kind, stripes, Vec::new())
}

/// `dead_in_stripes`' block, which first makes a block that reads one of its
/// registers by reference, so that it asks for its registers both as an
/// activation that made that block and as one that has not
/// (`Snapshot::nilled`).
pub(crate) fn retaining_in_stripes(stripes: u16) -> CompiledCode {
    let first = first_named(0);
    let reading = block(vec![
        Instruction::LoadOuterLocal {
            destination: first,
            depth: 1,
            index: 0,
        },
        give(first),
    ]);
    assert!(reading.outer_reach > 0);
    let makes = make_closure(first, reading, Vec::new());
    dead_in_stripes_after(CodeKind::Block, stripes, vec![makes])
}

fn dead_in_stripes_after(
    kind: CodeKind,
    stripes: u16,
    mut instructions: Vec<Instruction>,
) -> CompiledCode {
    let first = first_named(0);
    let striped = || (0..stripes).map(move |index| first + 1 + 2 * index);
    instructions.extend(striped().map(load));
    instructions.extend(striped().map(|source| Instruction::Move {
        destination: first,
        source,
    }));
    instructions.push(Instruction::Return { register: first });
    body_of(kind, 0, 0, 2 * stripes + 1, instructions)
}

/// A block whose passes read far more ranges than its answers hold: one
/// register in two of 8,002 loaded, and `moves` moves of the first.
pub(crate) fn a_block_tainted_in_stripes(moves: u16) -> CompiledCode {
    let mut code = tainted_in_stripes(moves, false);
    code.kind = CodeKind::Block;
    code
}

/// `blocks`, each made by one method.
pub(crate) fn a_method_making(blocks: Vec<Rc<CompiledCode>>) -> CompiledCode {
    let first = first_named(0);
    let mut instructions: Vec<Instruction> = blocks
        .into_iter()
        .map(|block| make_closure(first, block, Vec::new()))
        .collect();
    instructions.push(Instruction::Return { register: first });
    method(0, 0, 1, instructions)
}

/// No program's compile comes near what its snapshots may hold together: a
/// tree takes each body once, but for a root that calls itself, which it
/// takes again as its callee, and every body of every golden, benchmark,
/// corpus and shipped module under both lowerings, all in one, comes to less
/// than half of what one compile may hold, so that taking one twice fits as
/// well. What the forward pass says of any one is less than its limit.
#[cfg(ns_jit)]
// spec: image.untrusted
#[test]
fn every_body_there_is_fits_one_compile() {
    use crate::jit::optimizing::snapshot::{KEPT_RANGES_AN_INSTRUCTION, RangesLeft, dead_sets_of};
    let mut left = RangesLeft::of_a_compile();
    let kept = KeptSets::default();
    let (mut bodies, mut held, mut most_tainted) = (0usize, 0u64, 0u64);
    let mut most_an_instruction = 0u64;
    for_each_body_below(
        &["goldens", "benchmarks", "corpus/modules"],
        |label, code| {
            bodies += 1;
            most_tainted = most_tainted.max(tainted_ranges(code));
            let Some(dead) = dead_sets_of(code, false, &kept, &mut left) else {
                panic!("{label} is refused after {bodies} bodies");
            };
            let ranges = dead.range_count();
            held += ranges;
            let count = code.instruction_count() as u64;
            most_an_instruction = most_an_instruction.max(ranges.div_ceil(count.max(1)));
            assert!(
                code.jit.kept_dead_sets(false).is_some(),
                "{label} keeps no sets"
            );
        },
    );
    eprintln!(
        "{bodies} bodies hold {held} ranges, at most {most_tainted} tainted in one, \
         {most_an_instruction} an instruction; kept, they take the room of {}",
        kept.held_for_good()
    );
    assert!(most_an_instruction <= KEPT_RANGES_AN_INSTRUCTION);
    assert!(held <= ANSWER_LIMIT / 2);
    assert!(bodies > 20_000, "only {bodies} bodies");
}

/// A body keeps its dead registers for the next compile, and never answers
/// one that keeps every variable with those of one that does not: that
/// compile's code would read a register the pre-pass has dropped. A kept
/// answer is taken off what the compile may hold as a found one is, or a
/// body met before would pass its bound.
#[cfg(ns_jit)]
// spec: image.untrusted
// spec: vm.activation.debugger-reads-no-dead-register
#[test]
fn a_body_keeps_its_dead_registers_apart_by_what_is_kept() {
    use crate::jit::optimizing::snapshot::{RangesLeft, dead_sets_of};
    let code = retaining_in_stripes(40);
    let kept = KeptSets::default();
    let found = |code: &CompiledCode, keeps_every_variable| {
        let mut left = RangesLeft::of_a_compile();
        dead_sets_of(code, keeps_every_variable, &kept, &mut left).expect("a small body")
    };
    let needed = found(&code.clone(), false);
    let every = found(&code.clone(), true);
    assert_ne!(needed, every, "the body has registers it needs no more");
    for keeps_every_variable in [false, true, true, false, false] {
        let wanted = if keeps_every_variable {
            &every
        } else {
            &needed
        };
        assert_eq!(&found(&code, keeps_every_variable), wanted);
    }
    let held = needed.range_count();
    assert!(code.jit.kept_dead_sets(false).is_some());
    assert!(dead_sets_of(&code, false, &kept, &mut RangesLeft::with(held)).is_some());
    assert!(dead_sets_of(&code, false, &kept, &mut RangesLeft::with(held - 1)).is_none());
}

/// What the bodies keep for the optimizing compiles is counted in the room
/// a heap's kept answers have, so that a crafted image's many bodies, each
/// of which may keep its own, hold no more together. A body that finds no
/// room left keeps none, and is described as one that does: its registers
/// are found afresh at every compile.
#[cfg(ns_jit)]
// spec: image.untrusted
#[test]
fn a_full_room_keeps_no_dead_registers_and_changes_none() {
    use crate::jit::optimizing::snapshot::{RangesLeft, dead_sets_of};
    let found = |code: &CompiledCode, kept: &KeptSets| {
        dead_sets_of(code, false, kept, &mut RangesLeft::of_a_compile()).expect("a small body")
    };
    let first = retaining_in_stripes(40);
    let kept = KeptSets::default();
    let wanted = found(&first, &kept);
    let room = wanted.room();
    assert!(first.jit.kept_dead_sets(false).is_some());
    assert_eq!(kept.held_for_good(), room, "what is kept is counted");

    // Room for two more and not for a third.
    kept.hold_for_good(ANSWER_LIMIT - 2 * room - 1);
    for (another, keeps) in [true, true, false, false].into_iter().enumerate() {
        let code = first.clone();
        for compile in 0..2 {
            assert_eq!(found(&code, &kept), wanted, "{another}, compile {compile}");
            assert_eq!(
                code.jit.kept_dead_sets(false).is_some(),
                keeps,
                "{another}, compile {compile}"
            );
            assert!(kept.held_for_good() <= ANSWER_LIMIT);
        }
    }

    // The sets of the other rule take the place of those kept, and a body
    // that forgets its own gives their room back.
    let kept = KeptSets::default();
    let code = first.clone();
    for _ in 0..3 {
        let every = dead_sets_of(&code, true, &kept, &mut RangesLeft::of_a_compile())
            .expect("a small body");
        assert_eq!(kept.held_for_good(), every.room());
        found(&code, &kept);
        assert_eq!(kept.held_for_good(), room);
    }
    kept.forget(&code);
    assert_eq!(kept.held_for_good(), 0);
    assert!(code.jit.kept_dead_sets(false).is_none());
}

/// `join_into` answers what the sort would, whatever of two sorted lists
/// overlap, touch, contain one another or are alone, and leaves nothing of
/// what the buffer held.
#[test]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "a set of one range of registers"
)]
fn a_join_of_two_sorted_lists_is_the_sorted_one() {
    type Registers<'a> = &'a [Range<u16>];
    let cases: [(Registers, Registers, Registers); 9] = [
        (&[], &[], &[]),
        (&[3..5], &[], &[3..5]),
        (&[], &[3..5], &[3..5]),
        // Apart, adjacent either way, overlapping, one inside the other.
        (&[1..2], &[3..4], &[1..2, 3..4]),
        (&[1..3], &[3..4], &[1..4]),
        (&[3..4], &[1..3], &[1..4]),
        (&[1..4], &[2..6], &[1..6]),
        (&[1..9], &[2..3, 5..6], &[1..9]),
        // One that joins two of the other list, and one past the end.
        (&[1..2, 5..6], &[2..5, 7..8], &[1..6, 7..8]),
    ];
    let mut into = vec![40..50];
    for (first, second, wanted) in cases {
        join_into(&mut into, first, second.iter().cloned());
        assert_eq!(into, wanted, "{first:?} and {second:?}");
    }

    // Every pair of sets of six registers.
    let ranges_of = |set: u8| {
        joined(
            (0..6u16)
                .filter(|register| set >> register & 1 == 1)
                .map(|register| register..register + 1)
                .collect(),
        )
    };
    for first in 0..64 {
        for second in 0..64 {
            join_into(&mut into, &ranges_of(first), ranges_of(second).into_iter());
            assert_eq!(into, ranges_of(first | second), "{first:b} and {second:b}");
        }
    }
}

/// `SortedRanges::outside` names the registers of the window no range holds:
/// for ranges at and across its edges, adjacent, past it, and for a window
/// that is empty or lies inside a range.
#[test]
fn the_registers_outside_the_ranges_are_those_none_holds() {
    let ranges = SortedRanges::from_ranges(vec![2..4, 4..6, 9..10, 14..20, 30..31]);
    assert_eq!(ranges.len(), 4, "the adjacent ones are one");
    let outside = |within: Range<u16>| ranges.outside(within).collect::<Vec<u16>>();
    assert_eq!(outside(0..12), [0, 1, 6, 7, 8, 10, 11]);
    assert_eq!(
        outside(3..9),
        [6, 7, 8],
        "one ends in it, one begins past it"
    );
    assert_eq!(outside(15..18), [], "inside a range");
    assert_eq!(outside(7..7), [], "empty");
    assert_eq!(outside(3..3), [], "empty inside a range");
    for start in 0..35 {
        for end in start..35 {
            let wanted: Vec<u16> = (start..end)
                .filter(|register| !ranges.contains(*register))
                .collect();
            assert_eq!(outside(start..end), wanted, "{start}..{end}");
        }
    }
    let none = SortedRanges::default();
    assert_eq!(none.outside(3..6).collect::<Vec<u16>>(), [3, 4, 5]);
    let last = u16::MAX - 2..u16::MAX;
    assert_eq!(
        none.outside(last.clone()).collect::<Vec<u16>>(),
        [u16::MAX - 2, u16::MAX - 1]
    );
    assert_eq!(
        SortedRanges::from_ranges(vec![last.clone()])
            .outside(last)
            .count(),
        0
    );
}
