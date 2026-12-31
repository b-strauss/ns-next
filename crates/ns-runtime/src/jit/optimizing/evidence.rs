//! What a body's own code says of a frame running it, which the replay
//! holds a compile's descriptions to (`metadata::verify_allocation`):
//! taken from the instructions and the leftover analysis when the body is
//! snapshotted, beside what the compile reads and by none of it, so that
//! a register, a value or a header word the passes leave out by mistake is
//! not left out of the check as well.

use std::ops::Range;
use std::sync::Arc;

use crate::bytecode::leftovers::{self, ANSWER_LIMIT, Asked, SortedRanges};
use crate::bytecode::{CodeKind, CompiledCode, Instruction, register_written};
use crate::heap::Heap;

/// A header word that may hold a pointer and that code of a frame reads,
/// beside the receiver, which every description places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderWord {
    CurrentClass,
    /// The operand, which in a block's frame is its closure.
    Closure,
    /// The frame object.
    Reified,
}

/// The header words the template of `instruction`, or the routine it
/// calls, reads of the frame running it, `Reified` only where the frame is
/// reified. No `_` arm, so that a new instruction must decide.
fn header_words_read(instruction: &Instruction, kind: CodeKind) -> &'static [HeaderWord] {
    match instruction {
        // The class the walk out starts at, or the superclass is taken of.
        Instruction::LoadEnclosingObject { .. }
        | Instruction::SendLexical { .. }
        | Instruction::SendSuper { .. }
        | Instruction::CheckAppliedClause { .. }
        | Instruction::InitializeSuperclass { .. }
        | Instruction::InitializeAppliedLevel { .. } => &[HeaderWord::CurrentClass],
        // The frame object it captures, where the frame has one. Otherwise
        // it makes one, which names the class and what the frame runs: a
        // block's closure, and an initializer's, a factory's and a
        // superclass clause's class, the current class once more, never
        // read off the operand (`kind_tag::runs_for_its_current_class`).
        Instruction::MakeClosure { .. } if kind == CodeKind::Block => &[
            HeaderWord::CurrentClass,
            HeaderWord::Closure,
            HeaderWord::Reified,
        ],
        Instruction::MakeClosure { .. } => &[HeaderWord::CurrentClass, HeaderWord::Reified],
        // The home's frame is the closure's captured one; a `^` whose own
        // body is no block exits, and its frame is its own home.
        Instruction::NonLocalReturn { .. } if kind != CodeKind::Block => &[],
        Instruction::LoadOuterLocal { .. }
        | Instruction::StoreOuterLocal { .. }
        | Instruction::NonLocalReturn { .. } => &[HeaderWord::Closure],
        // The divorce.
        Instruction::Return { .. } | Instruction::ImplicitReturn { .. } => &[HeaderWord::Reified],
        Instruction::LoadLiteral { .. }
        | Instruction::LoadSelf { .. }
        | Instruction::Move { .. }
        | Instruction::StoreLocal { .. }
        | Instruction::SendPublic { .. }
        | Instruction::SendInlinable { .. }
        | Instruction::SendMirror { .. }
        | Instruction::MakeArray { .. }
        | Instruction::MakeVector { .. }
        | Instruction::LoadVector { .. }
        | Instruction::StoreVector { .. }
        | Instruction::InitializeSlot { .. }
        | Instruction::ReturnSlotIfFilled { .. }
        | Instruction::MakeFuture { .. }
        | Instruction::ResolveFuture { .. }
        | Instruction::LoadOwnSlot { .. }
        | Instruction::InitializeSlotProvisionally { .. }
        | Instruction::SignalNonBoolean { .. }
        | Instruction::Jump { .. }
        | Instruction::JumpIfNotBoolean { .. }
        | Instruction::BranchIfFalse { .. }
        | Instruction::BranchIfTrue { .. }
        | Instruction::IntegerBinary { .. }
        | Instruction::AllocateInstance { .. }
        | Instruction::InitializeInstance { .. }
        | Instruction::CompleteInstance { .. } => &[],
    }
}

/// The registers a frame needs no more itself at each instruction, before it
/// and in its send.
#[derive(Debug, Clone, PartialEq, Default)]
struct Dead {
    before: Vec<Vec<Range<u16>>>,
    in_send: Vec<Vec<Range<u16>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BodyEvidence {
    argument_count: u16,
    kind: CodeKind,
    dead: Dead,
    /// The register each instruction writes.
    written: Vec<Option<u16>>,
    closures: Vec<Making>,
    /// Which registers' stretches have ended before each instruction
    /// (`leftovers::with_ended_temporaries`).
    ended: Vec<Vec<Range<u16>>>,
    /// Whether a frame needs every variable to its end, for a debugger.
    keeps_every_variable: bool,
}

/// What a `MakeClosure` takes of its frame.
#[derive(Debug, Clone, PartialEq)]
struct Making {
    /// The registers its closure copies.
    copied: Vec<u16>,
    /// Whether its block names registers by reference, and which of this
    /// frame's.
    retains: bool,
    named: Arc<SortedRanges>,
}

impl BodyEvidence {
    /// What `code` says; `keeps_every_variable` as the heap does
    /// (`dead_sets_of`). `None` for a crafted body whose answers are more
    /// than a compile may hold.
    pub(crate) fn of_code(code: &CompiledCode, keeps_every_variable: bool) -> Option<BodyEvidence> {
        let instructions = code.instructions();
        let count = u32::try_from(instructions.len()).ok()?;
        // Asked at every instruction, whichever push a callee.
        let asks: Vec<(u32, Asked)> = (0..count)
            .flat_map(|program_counter| {
                let asked = if keeps_every_variable {
                    vec![Asked::Tainted]
                } else {
                    vec![
                        Asked::Before { retaining: false },
                        Asked::InSend { retaining: false },
                    ]
                };
                asked.into_iter().map(move |asked| (program_counter, asked))
            })
            .collect();
        let answers = code.answer_registers_at(&instructions, &asks, ANSWER_LIMIT)?;
        let mut dead = Dead::default();
        for ((program_counter, asked), registers) in asks.iter().zip(answers) {
            let registers = leftovers::with_ended_temporaries(
                registers,
                &code.inlined_lifetimes,
                *program_counter,
            );
            match asked {
                Asked::Before { .. } => dead.before.push(registers),
                Asked::InSend { .. } => dead.in_send.push(registers),
                Asked::Tainted | Asked::Returned => {
                    let in_send = leftovers::tainted_in_send(
                        &registers,
                        &instructions[*program_counter as usize],
                        code.local_count,
                        code.register_count,
                    );
                    let in_send = in_send.unwrap_or_else(|| registers.clone());
                    dead.before.push(registers);
                    dead.in_send.push(in_send);
                }
            }
        }
        let names = leftovers::names_of_blocks(code);
        let ended = |program_counter| {
            leftovers::with_ended_temporaries(Vec::new(), &code.inlined_lifetimes, program_counter)
        };
        let evidence = BodyEvidence {
            argument_count: code.argument_count,
            kind: code.kind,
            dead,
            written: instructions.iter().map(register_written).collect(),
            closures: instructions
                .iter()
                .filter_map(|instruction| match instruction {
                    Instruction::MakeClosure {
                        code: block,
                        copied,
                        ..
                    } => Some(Making {
                        copied: copied.clone(),
                        retains: code.retains_for(block),
                        named: if code.retains_for(block) {
                            Arc::clone(names.named_by(block))
                        } else {
                            Arc::default()
                        },
                    }),
                    _ => None,
                })
                .collect(),
            ended: (0..count).map(ended).collect(),
            keeps_every_variable,
        };
        let kept = evidence.header_words(true, true);
        for word in instructions
            .iter()
            .flat_map(|instruction| header_words_read(instruction, code.kind))
        {
            assert!(
                kept.contains(&evidence.register_of(*word)),
                "internal: {word:?} is read in a {} and kept in none",
                code.kind.word()
            );
        }
        Some(evidence)
    }

    fn register_of(&self, word: HeaderWord) -> u16 {
        match word {
            HeaderWord::CurrentClass => Heap::current_class_register(self.argument_count),
            HeaderWord::Closure => Heap::operand_register(self.argument_count),
            HeaderWord::Reified => Heap::machine_divorce(self.argument_count).reified_register,
        }
    }

    /// The registers of the header words, beside the receiver's, that a frame
    /// of the body's own keeps for its code and for whoever rebuilds it: its
    /// class where it `holds_its_class`, a block's closure, and the frame
    /// object of one that is `reified`, whose word holds anything in every
    /// other. The operand of one that is no block's is none of them: it is a
    /// number or `nil`, or the class again, which whoever rebuilds the frame
    /// writes from the current class (`Heap::write_machine_frame`) or has
    /// waiting beside the stack (`Heap::take_over`). That nothing reads a word
    /// left out is held to the code itself by filling it after every call
    /// (`MacroAssembler::set_unlisted_words`).
    pub(crate) fn header_words(&self, holds_its_class: bool, reified: bool) -> Vec<u16> {
        let mut words = Vec::with_capacity(3);
        if holds_its_class {
            words.push(HeaderWord::CurrentClass);
        }
        if self.kind == CodeKind::Block {
            words.push(HeaderWord::Closure);
        }
        if reified {
            words.push(HeaderWord::Reified);
        }
        words
            .into_iter()
            .map(|word| self.register_of(word))
            .collect()
    }

    /// Whether the body's activation holds a closure.
    pub(crate) fn runs_a_block(&self) -> bool {
        self.kind == CodeKind::Block
    }

    /// Whether a frame still needs `register` itself before the instruction at
    /// `program_counter`, or, `in_send`, while its callee runs: what a block it
    /// made names is the block's.
    pub(crate) fn keeps(&self, program_counter: u32, in_send: bool, register: u16) -> bool {
        let sets = if in_send {
            &self.dead.in_send
        } else {
            &self.dead.before
        };
        !leftovers::holds(&sets[program_counter as usize], register)
    }

    /// Whether a block the body makes names `register`, and no stretch of an
    /// inlined block's temporary has ended there before the instruction at
    /// `program_counter`: memory a block the frame made may still read. A frame
    /// that needs every variable leaves none to a block.
    pub(crate) fn may_be_named(&self, program_counter: u32, register: u16) -> bool {
        !self.keeps_every_variable
            && !self.has_ended(program_counter, register)
            && (self.closures.iter()).any(|made| leftovers::holds(&made.named, register))
    }

    /// Whether a stretch of an inlined block's temporary has ended in `register`
    /// before the instruction at `program_counter`.
    pub(crate) fn has_ended(&self, program_counter: u32, register: u16) -> bool {
        leftovers::holds(&self.ended[program_counter as usize], register)
    }

    /// The register the instruction at `program_counter` writes.
    pub(crate) fn written(&self, program_counter: u32) -> Option<u16> {
        self.written[program_counter as usize]
    }

    /// Whether the body makes a block over `copied`, naming the registers
    /// `named` by reference if it `retains`.
    pub(crate) fn makes(&self, copied: &[u16], retains: bool, named: &SortedRanges) -> bool {
        self.closures
            .iter()
            .any(|made| made.copied == copied && made.retains == retains && *made.named == *named)
    }

    /// Whether the body makes a block naming registers by reference.
    pub(crate) fn makes_retaining_block(&self) -> bool {
        self.closures.iter().any(|made| made.retains)
    }
}
