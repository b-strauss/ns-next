//! The optimizing compiler's input: a snapshot of a body, taken once at the
//! run loop's safepoint (`docs/design/execution.md`, "The
//! optimizing JIT"). Everything the compiler reads of the body is here --
//! the body's facts and its instructions, a closure's block named by its
//! code id rather than held as an `Rc` -- so the snapshot is `Send` and a
//! compile that runs beside the interpreter reads nothing the interpreter
//! can change.
//!
//! The baseline reads `BodyFacts` in `sends::prologue`; its
//! `sends::call_slots` reads the encoded body's cached send first and the
//! snapshot form (`sends::call_slots_of`) only for the instructions that
//! are not one, a test holding the two paths to the same answer.

use std::cell::OnceCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

#[cfg(ns_jit)]
use super::evidence::BodyEvidence;
#[cfg(ns_jit)]
use super::graph::OwnClass;
use crate::Symbol;
use crate::builtins::primitive::{MirrorPrimitive, mirror_entry};
use crate::bytecode::{
    CallSite, CodeKind, CompiledCode, EvaluationPart, HEADER_REGISTERS, InlinedLifetime,
    Instruction, IntegerOperation, Literal, falls_through, jump_target,
    leftovers::{self, ANSWER_LIMIT, Asked, KeptSets, NamesOfBlocks, SortedRanges},
};
use crate::heap::{CodeId, Heap};
use crate::interpreter::inline_cache::{FeedbackBase, InlineCaches};
use crate::jit::CustomizationKey;
use crate::jit::arrivals::LoopArrivals;

/// What a body says of itself apart from its instructions: the numbers
/// the push and the prologue lay a frame out by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BodyFacts {
    pub(crate) argument_count: u16,
    pub(crate) local_count: u16,
    pub(crate) register_count: u16,
    pub(crate) kind: CodeKind,
    pub(crate) family_size: u32,
    pub(crate) copied_count: u16,
    pub(crate) addresses_own_slots: bool,
    pub(crate) declaration_code: bool,
    pub(crate) unwind_marker: bool,
    /// Whether the body is a fallback closure's (`CompiledCode::stands_in`).
    pub(crate) stands_in: bool,
    /// Whether the body is a block of an evaluated expression
    /// (`EvaluationPart::Block`).
    pub(crate) evaluated_block: bool,
    pub(crate) frame_register_count: usize,
    pub(crate) instruction_count: u32,
    /// How many `CheckAppliedClause` the body opens with, which its
    /// prologue lets a verified entry skip (`sends::prologue`); 0 where a
    /// breakpoint or a step patched one of them, whose stop no entry may
    /// skip.
    pub(crate) clause_checks: u32,
}

impl BodyFacts {
    pub(crate) fn of_code(code: &CompiledCode) -> BodyFacts {
        BodyFacts {
            argument_count: code.argument_count,
            local_count: code.local_count,
            register_count: code.register_count,
            kind: code.kind,
            family_size: code.family_size,
            copied_count: code.copied_count,
            addresses_own_slots: code.addresses_own_slots,
            declaration_code: code.is_declaration_code(),
            unwind_marker: code.unwind_marker.is_some(),
            stands_in: code.stands_in(),
            evaluated_block: code.evaluation_part() == EvaluationPart::Block,
            frame_register_count: code.frame_register_count(),
            // A body past `INSTRUCTION_LIMIT` compiles to a single
            // instruction, so the count always fits.
            instruction_count: u32::try_from(code.instruction_count())
                .expect("internal: a body holds at most INSTRUCTION_LIMIT instructions"),
            clause_checks: {
                let run = crate::interpreter::instantiate::clause_check_run(code).count();
                if (0..run).any(|index| code.is_patched(index)) {
                    0
                } else {
                    u32::try_from(run).expect("internal: a run of checks is a body's instructions")
                }
            },
        }
    }

    /// The displacement of the variables frame a fallback closure ends with
    /// from the closure's offset, where the body is such a closure's
    /// (`closures::copied_value_displacement`).
    #[cfg(ns_jit)]
    pub(crate) fn variables_frame(&self) -> Option<i32> {
        self.stands_in.then(|| {
            crate::jit::closures::copied_value_displacement(usize::from(self.copied_count))
        })
    }

    /// How many registers an activation has above its header
    /// (`CompiledCode::registers_above_header`): the ones a debug build's
    /// prologue poisons.
    #[cfg(debug_assertions)]
    pub(crate) fn registers_above_header(&self) -> usize {
        usize::from(self.register_count)
            .saturating_sub(usize::from(self.argument_count) + usize::from(HEADER_REGISTERS))
    }

    /// One past the last register of a frame running the body: its
    /// window's end, above which a callee no send lays on the slots is
    /// pushed.
    pub(crate) fn window_end(&self) -> u16 {
        self.register_count
            .max(self.argument_count.saturating_add(HEADER_REGISTERS))
    }
}

/// Which header words an instruction's template reads
/// (`SnapshotInstruction::header_read`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeaderRead {
    pub(crate) receiver: bool,
    pub(crate) current_class: bool,
}

/// One instruction of a body, in the form the optimizing compiler reads:
/// an `Instruction` with the same fields but for `MakeClosure`, whose
/// block is named by its code id (and its parameters by their count, the
/// only part of them a compile reads) instead of held by `Rc`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SnapshotInstruction {
    LoadLiteral {
        destination: u16,
        literal: Literal,
    },
    LoadSelf {
        destination: u16,
    },
    LoadEnclosingObject {
        destination: u16,
        depth: u16,
    },
    Move {
        destination: u16,
        source: u16,
    },
    StoreLocal {
        source: u16,
        slot: u16,
    },
    LoadOuterLocal {
        destination: u16,
        depth: u16,
        index: u16,
    },
    StoreOuterLocal {
        source: u16,
        depth: u16,
        index: u16,
    },
    SendLexical {
        depth: u16,
        selector: Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    SendPublic {
        selector: Symbol,
        receiver_register: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    SendInlinable {
        selector: Symbol,
        receiver_register: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    SendSuper {
        selector: Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    SendMirror {
        primitive: MirrorPrimitive,
        mirror_register: u16,
        subject_register: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        failure: u32,
    },
    MakeArray {
        destination: u16,
        element_registers: Vec<u16>,
    },
    MakeVector {
        destination: u16,
        size: u16,
    },
    LoadVector {
        destination: u16,
        vector: u16,
        index: u16,
    },
    StoreVector {
        vector: u16,
        index: u16,
        source: u16,
    },
    InitializeSlot {
        source: u16,
        own_index: u32,
    },
    ReturnSlotIfFilled {
        own_index: u32,
    },
    MakeFuture {
        destination: u16,
        closure: u16,
    },
    ResolveFuture {
        destination: u16,
        source: u16,
    },
    LoadOwnSlot {
        destination: u16,
        own_index: u32,
    },
    InitializeSlotProvisionally {
        source: u16,
        own_index: u32,
    },
    Return {
        register: u16,
    },
    ImplicitReturn {
        register: u16,
    },
    NonLocalReturn {
        register: u16,
    },
    SignalNonBoolean {
        register: u16,
    },
    Jump {
        target: u32,
    },
    JumpIfNotBoolean {
        register: u16,
        target: u32,
    },
    BranchIfFalse {
        register: u16,
        target: u32,
    },
    BranchIfTrue {
        register: u16,
        target: u32,
    },
    IntegerBinary {
        operation: IntegerOperation,
        destination: u16,
        left: u16,
        right: u16,
        target: u32,
    },
    AllocateInstance {
        destination: u16,
    },
    InitializeInstance {
        instance: u16,
        destination: u16,
        call_site: CallSite,
    },
    CompleteInstance {
        instance: u16,
    },
    CheckAppliedClause {
        steps: u16,
        selector: Symbol,
    },
    InitializeSuperclass {
        steps: u16,
        selector: Symbol,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    InitializeAppliedLevel {
        steps: u16,
        argument_base: u16,
        argument_sources: Vec<u16>,
        destination: u16,
        call_site: CallSite,
    },
    MakeClosure {
        destination: u16,
        block: CodeId,
        parameter_count: u16,
        copied: Box<[u16]>,
        /// Whether the block reads its creator's registers by reference
        /// (`CompiledCode::retains_for`), so that the frame it reifies
        /// retains them past its return: what optimized code's
        /// `MakeClosure` decides by (`closures::make_closure`).
        retains: bool,
        /// Those it reads, itself or through a block inside it
        /// (`leftovers::NamesOfBlocks`): what its home keeps for one the
        /// compile eliminated, as a closure of it does.
        named: Arc<SortedRanges>,
        /// `CompiledCode::reads_by_reference` of the block.
        reads_by_reference: bool,
        /// Whether the block's body is a fallback closure's
        /// (`CompiledCode::stands_in`), whose closure names a variables
        /// frame.
        stands_in: bool,
    },
}

impl SnapshotInstruction {
    /// The snapshot form of `instruction`, one of `maker`'s. A
    /// `MakeClosure`'s block is registered with `heap` if it was not yet, which gives it the id the
    /// closure the instruction makes will carry. `names` holds what `maker`'s
    /// blocks name, once one of its instructions asked.
    pub(crate) fn of_instruction(
        instruction: &Instruction,
        maker: &Rc<CompiledCode>,
        heap: &mut Heap,
        names: &OnceCell<Rc<NamesOfBlocks>>,
    ) -> SnapshotInstruction {
        convert(instruction, |block| {
            let named = maker.retains_for(block).then(|| {
                let names = names.get_or_init(|| heap.kept_sets().names_of(maker));
                Arc::clone(names.named_by(block))
            });
            Some((heap.code_id(block), named))
        })
        .expect("internal: every block is registered when the heap is given")
    }

    /// The snapshot form of an instruction that is not a `MakeClosure`,
    /// for a reader that asks what a call lays and needs no heap: `None`
    /// for a `MakeClosure`, which calls nothing.
    pub(crate) fn of_unclosed(instruction: &Instruction) -> Option<SnapshotInstruction> {
        convert(instruction, |_| None)
    }

    /// Whether the interpreter stores the instruction's program counter on
    /// every path through it (`Instruction::stores_program_counter`), a
    /// `MakeClosure` among them.
    pub(crate) fn stores_program_counter(&self) -> bool {
        match self {
            SnapshotInstruction::MakeClosure { .. } => true,
            other => other
                .unsnapshot()
                .is_some_and(|instruction| instruction.stores_program_counter()),
        }
    }

    /// The instruction as the interpreter's own form, which the register
    /// queries of `bytecode.rs` answer for; `None` for a `MakeClosure`,
    /// whose block the snapshot holds by id only.
    pub(crate) fn unsnapshot(&self) -> Option<Instruction> {
        Some(match self {
            SnapshotInstruction::MakeClosure { .. } => return None,
            SnapshotInstruction::LoadLiteral {
                destination,
                literal,
            } => Instruction::LoadLiteral {
                destination: *destination,
                literal: literal.clone(),
            },
            SnapshotInstruction::LoadSelf { destination } => Instruction::LoadSelf {
                destination: *destination,
            },
            SnapshotInstruction::LoadEnclosingObject { destination, depth } => {
                Instruction::LoadEnclosingObject {
                    destination: *destination,
                    depth: *depth,
                }
            }
            SnapshotInstruction::Move {
                destination,
                source,
            } => Instruction::Move {
                destination: *destination,
                source: *source,
            },
            SnapshotInstruction::StoreLocal { source, slot } => Instruction::StoreLocal {
                source: *source,
                slot: *slot,
            },
            SnapshotInstruction::LoadOuterLocal {
                destination,
                depth,
                index,
            } => Instruction::LoadOuterLocal {
                destination: *destination,
                depth: *depth,
                index: *index,
            },
            SnapshotInstruction::StoreOuterLocal {
                source,
                depth,
                index,
            } => Instruction::StoreOuterLocal {
                source: *source,
                depth: *depth,
                index: *index,
            },
            SnapshotInstruction::SendLexical {
                depth,
                selector,
                argument_base,
                argument_sources,
                destination,
                call_site,
            } => Instruction::SendLexical {
                depth: *depth,
                selector: *selector,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                call_site: *call_site,
            },
            SnapshotInstruction::SendPublic {
                selector,
                receiver_register,
                argument_base,
                argument_sources,
                destination,
                call_site,
            } => Instruction::SendPublic {
                selector: *selector,
                receiver_register: *receiver_register,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                call_site: *call_site,
            },
            SnapshotInstruction::SendInlinable {
                selector,
                receiver_register,
                argument_base,
                argument_sources,
                destination,
                call_site,
            } => Instruction::SendInlinable {
                selector: *selector,
                receiver_register: *receiver_register,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                call_site: *call_site,
            },
            SnapshotInstruction::SendSuper {
                selector,
                argument_base,
                argument_sources,
                destination,
                call_site,
            } => Instruction::SendSuper {
                selector: *selector,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                call_site: *call_site,
            },
            SnapshotInstruction::SendMirror {
                primitive,
                mirror_register,
                subject_register,
                argument_base,
                argument_sources,
                destination,
                failure,
            } => Instruction::SendMirror {
                primitive: *primitive,
                mirror_register: *mirror_register,
                subject_register: *subject_register,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                failure: *failure,
            },
            SnapshotInstruction::MakeArray {
                destination,
                element_registers,
            } => Instruction::MakeArray {
                destination: *destination,
                element_registers: element_registers.clone(),
            },
            SnapshotInstruction::MakeVector { destination, size } => Instruction::MakeVector {
                destination: *destination,
                size: *size,
            },
            SnapshotInstruction::LoadVector {
                destination,
                vector,
                index,
            } => Instruction::LoadVector {
                destination: *destination,
                vector: *vector,
                index: *index,
            },
            SnapshotInstruction::StoreVector {
                vector,
                index,
                source,
            } => Instruction::StoreVector {
                vector: *vector,
                index: *index,
                source: *source,
            },
            SnapshotInstruction::InitializeSlot { source, own_index } => {
                Instruction::InitializeSlot {
                    source: *source,
                    own_index: *own_index,
                }
            }
            SnapshotInstruction::ReturnSlotIfFilled { own_index } => {
                Instruction::ReturnSlotIfFilled {
                    own_index: *own_index,
                }
            }
            SnapshotInstruction::MakeFuture {
                destination,
                closure,
            } => Instruction::MakeFuture {
                destination: *destination,
                closure: *closure,
            },
            SnapshotInstruction::ResolveFuture {
                destination,
                source,
            } => Instruction::ResolveFuture {
                destination: *destination,
                source: *source,
            },
            SnapshotInstruction::LoadOwnSlot {
                destination,
                own_index,
            } => Instruction::LoadOwnSlot {
                destination: *destination,
                own_index: *own_index,
            },
            SnapshotInstruction::InitializeSlotProvisionally { source, own_index } => {
                Instruction::InitializeSlotProvisionally {
                    source: *source,
                    own_index: *own_index,
                }
            }
            SnapshotInstruction::Return { register } => Instruction::Return {
                register: *register,
            },
            SnapshotInstruction::ImplicitReturn { register } => Instruction::ImplicitReturn {
                register: *register,
            },
            SnapshotInstruction::NonLocalReturn { register } => Instruction::NonLocalReturn {
                register: *register,
            },
            SnapshotInstruction::SignalNonBoolean { register } => Instruction::SignalNonBoolean {
                register: *register,
            },
            SnapshotInstruction::Jump { target } => Instruction::Jump { target: *target },
            SnapshotInstruction::JumpIfNotBoolean { register, target } => {
                Instruction::JumpIfNotBoolean {
                    register: *register,
                    target: *target,
                }
            }
            SnapshotInstruction::BranchIfFalse { register, target } => Instruction::BranchIfFalse {
                register: *register,
                target: *target,
            },
            SnapshotInstruction::BranchIfTrue { register, target } => Instruction::BranchIfTrue {
                register: *register,
                target: *target,
            },
            SnapshotInstruction::IntegerBinary {
                operation,
                destination,
                left,
                right,
                target,
            } => Instruction::IntegerBinary {
                operation: *operation,
                destination: *destination,
                left: *left,
                right: *right,
                target: *target,
            },
            SnapshotInstruction::AllocateInstance { destination } => {
                Instruction::AllocateInstance {
                    destination: *destination,
                }
            }
            SnapshotInstruction::InitializeInstance {
                instance,
                destination,
                call_site,
            } => Instruction::InitializeInstance {
                instance: *instance,
                destination: *destination,
                call_site: *call_site,
            },
            SnapshotInstruction::CompleteInstance { instance } => Instruction::CompleteInstance {
                instance: *instance,
            },
            SnapshotInstruction::CheckAppliedClause { steps, selector } => {
                Instruction::CheckAppliedClause {
                    steps: *steps,
                    selector: *selector,
                }
            }
            SnapshotInstruction::InitializeSuperclass {
                steps,
                selector,
                argument_base,
                argument_sources,
                destination,
                call_site,
            } => Instruction::InitializeSuperclass {
                steps: *steps,
                selector: *selector,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                call_site: *call_site,
            },
            SnapshotInstruction::InitializeAppliedLevel {
                steps,
                argument_base,
                argument_sources,
                destination,
                call_site,
            } => Instruction::InitializeAppliedLevel {
                steps: *steps,
                argument_base: *argument_base,
                argument_sources: argument_sources.clone(),
                destination: *destination,
                call_site: *call_site,
            },
        })
    }

    /// The registers the instruction reads (`bytecode::registers_read`).
    pub(crate) fn registers_read(&self) -> Vec<u16> {
        match self {
            SnapshotInstruction::MakeClosure { copied, .. } => copied.to_vec(),
            _ => crate::bytecode::registers_read(&self.unsnapshot().expect("not a closure"))
                .collect(),
        }
    }

    /// The register the instruction writes (`bytecode::register_written`).
    pub(crate) fn register_written(&self) -> Option<u16> {
        match self {
            SnapshotInstruction::MakeClosure { destination, .. } => Some(*destination),
            _ => crate::bytecode::register_written(&self.unsnapshot().expect("not a closure")),
        }
    }

    /// Where the instruction jumps to, if it jumps (`bytecode::jump_target`).
    pub(crate) fn jump_target(&self) -> Option<u32> {
        crate::bytecode::jump_target(&self.unsnapshot()?)
    }

    /// Whether control can pass to the next instruction
    /// (`bytecode::falls_through`); a closure is made and control goes on.
    pub(crate) fn falls_through(&self) -> bool {
        self.unsnapshot()
            .is_none_or(|instruction| crate::bytecode::falls_through(&instruction))
    }

    /// Whether the instruction makes a block that names registers of frames
    /// by reference, so that a frame that ran it retains its own
    /// (`Heap::retain_registers`).
    pub(crate) fn retains(&self) -> bool {
        matches!(self, SnapshotInstruction::MakeClosure { retains: true, .. })
    }

    /// The header words of its frame the instruction's template reads
    /// beside its registers (`jit::baseline::lower`), which an inlined
    /// scope's frame node is handed as operands, since no one writes them.
    /// The recorded guard and the entered level are none of these: the
    /// scope's entry writes those (`Node::EnterOwnSlotLevel`). No `_` arm, so
    /// that a new instruction cannot read a word nobody wrote.
    pub(crate) fn header_read(&self) -> HeaderRead {
        let (receiver, current_class) = match self {
            SnapshotInstruction::SendLexical { .. }
            | SnapshotInstruction::SendSuper { .. }
            | SnapshotInstruction::InitializeSuperclass { .. }
            | SnapshotInstruction::InitializeAppliedLevel { .. }
            | SnapshotInstruction::LoadEnclosingObject { .. } => (true, true),
            SnapshotInstruction::CheckAppliedClause { .. } => (false, true),
            SnapshotInstruction::LoadSelf { .. }
            | SnapshotInstruction::InitializeInstance { .. }
            | SnapshotInstruction::InitializeSlot { .. }
            | SnapshotInstruction::InitializeSlotProvisionally { .. }
            | SnapshotInstruction::LoadOwnSlot { .. }
            | SnapshotInstruction::ReturnSlotIfFilled { .. }
            | SnapshotInstruction::AllocateInstance { .. } => (true, false),
            SnapshotInstruction::SendPublic { .. }
            | SnapshotInstruction::ResolveFuture { .. }
            | SnapshotInstruction::SendInlinable { .. }
            | SnapshotInstruction::SendMirror { .. }
            | SnapshotInstruction::MakeClosure { .. }
            | SnapshotInstruction::LoadLiteral { .. }
            | SnapshotInstruction::Move { .. }
            | SnapshotInstruction::StoreLocal { .. }
            | SnapshotInstruction::LoadOuterLocal { .. }
            | SnapshotInstruction::StoreOuterLocal { .. }
            | SnapshotInstruction::MakeArray { .. }
            | SnapshotInstruction::MakeVector { .. }
            | SnapshotInstruction::LoadVector { .. }
            | SnapshotInstruction::StoreVector { .. }
            | SnapshotInstruction::MakeFuture { .. }
            | SnapshotInstruction::Return { .. }
            | SnapshotInstruction::ImplicitReturn { .. }
            | SnapshotInstruction::NonLocalReturn { .. }
            | SnapshotInstruction::SignalNonBoolean { .. }
            | SnapshotInstruction::Jump { .. }
            | SnapshotInstruction::JumpIfNotBoolean { .. }
            | SnapshotInstruction::BranchIfFalse { .. }
            | SnapshotInstruction::BranchIfTrue { .. }
            | SnapshotInstruction::IntegerBinary { .. }
            | SnapshotInstruction::CompleteInstance { .. } => (false, false),
        };
        HeaderRead {
            receiver,
            current_class,
        }
    }

    /// What the instruction lays arguments out for or pushes above the
    /// frame, which every list of the instructions that call is read off:
    /// `calls`, the call's slots (`sends::call_slots_of`) and the dead
    /// registers of a frame waiting in one (`DeadSets::of_code`). No `_`
    /// arm, so that a new instruction must decide once for all of them.
    pub(crate) fn callee(&self) -> Callee {
        match self {
            SnapshotInstruction::SendLexical { selector, .. }
            | SnapshotInstruction::SendPublic { selector, .. }
            | SnapshotInstruction::SendSuper { selector, .. }
            | SnapshotInstruction::InitializeSuperclass { selector, .. } => Callee::OnSlots {
                selector: *selector,
            },
            SnapshotInstruction::InitializeAppliedLevel { .. } => Callee::OnSlots {
                selector: Symbol::NEW,
            },
            SnapshotInstruction::InitializeInstance { .. } => Callee::AboveWindow {
                selector: Symbol::NEW,
                takes_own_arguments: true,
            },
            SnapshotInstruction::ResolveFuture { .. } => Callee::AboveWindow {
                selector: Symbol::RESOLVE,
                takes_own_arguments: false,
            },
            SnapshotInstruction::SendMirror { primitive, .. }
                if mirror_entry(*primitive).machine_call.lies_on_the_slots() =>
            {
                Callee::OnSlots {
                    selector: crate::interpreter::mirror::reported_selector(*primitive),
                }
            }
            SnapshotInstruction::SendInlinable { .. } | SnapshotInstruction::SendMirror { .. } => {
                Callee::Interpreters
            }
            SnapshotInstruction::MakeClosure { .. }
            | SnapshotInstruction::LoadLiteral { .. }
            | SnapshotInstruction::LoadSelf { .. }
            | SnapshotInstruction::LoadEnclosingObject { .. }
            | SnapshotInstruction::Move { .. }
            | SnapshotInstruction::StoreLocal { .. }
            | SnapshotInstruction::LoadOuterLocal { .. }
            | SnapshotInstruction::StoreOuterLocal { .. }
            | SnapshotInstruction::MakeArray { .. }
            | SnapshotInstruction::MakeVector { .. }
            | SnapshotInstruction::LoadVector { .. }
            | SnapshotInstruction::StoreVector { .. }
            | SnapshotInstruction::InitializeSlot { .. }
            | SnapshotInstruction::ReturnSlotIfFilled { .. }
            | SnapshotInstruction::MakeFuture { .. }
            | SnapshotInstruction::LoadOwnSlot { .. }
            | SnapshotInstruction::InitializeSlotProvisionally { .. }
            | SnapshotInstruction::Return { .. }
            | SnapshotInstruction::ImplicitReturn { .. }
            | SnapshotInstruction::NonLocalReturn { .. }
            | SnapshotInstruction::SignalNonBoolean { .. }
            | SnapshotInstruction::Jump { .. }
            | SnapshotInstruction::JumpIfNotBoolean { .. }
            | SnapshotInstruction::BranchIfFalse { .. }
            | SnapshotInstruction::BranchIfTrue { .. }
            | SnapshotInstruction::IntegerBinary { .. }
            | SnapshotInstruction::AllocateInstance { .. }
            | SnapshotInstruction::CompleteInstance { .. }
            | SnapshotInstruction::CheckAppliedClause { .. } => Callee::None,
        }
    }

    /// Whether the instruction's template calls a callee's machine code,
    /// which returns past the call.
    pub(crate) fn calls(&self) -> bool {
        match self.callee() {
            Callee::OnSlots { .. } | Callee::AboveWindow { .. } => true,
            Callee::Interpreters | Callee::None => false,
        }
    }

    /// The slots the instruction lays a callee's arguments on, as
    /// `Instruction::argument_slots` answers them. No `_` arm, so that a
    /// new instruction whose callee lies on its slots cannot be left out
    /// here, and its call described as none.
    pub(crate) fn argument_slots(&self) -> Option<(u16, &[u16])> {
        match self {
            SnapshotInstruction::SendLexical {
                argument_base,
                argument_sources,
                ..
            }
            | SnapshotInstruction::SendPublic {
                argument_base,
                argument_sources,
                ..
            }
            | SnapshotInstruction::SendInlinable {
                argument_base,
                argument_sources,
                ..
            }
            | SnapshotInstruction::SendSuper {
                argument_base,
                argument_sources,
                ..
            }
            | SnapshotInstruction::SendMirror {
                argument_base,
                argument_sources,
                ..
            }
            | SnapshotInstruction::InitializeSuperclass {
                argument_base,
                argument_sources,
                ..
            }
            | SnapshotInstruction::InitializeAppliedLevel {
                argument_base,
                argument_sources,
                ..
            } => Some((*argument_base, argument_sources)),
            SnapshotInstruction::MakeClosure { .. }
            | SnapshotInstruction::LoadLiteral { .. }
            | SnapshotInstruction::LoadSelf { .. }
            | SnapshotInstruction::LoadEnclosingObject { .. }
            | SnapshotInstruction::Move { .. }
            | SnapshotInstruction::StoreLocal { .. }
            | SnapshotInstruction::LoadOuterLocal { .. }
            | SnapshotInstruction::StoreOuterLocal { .. }
            | SnapshotInstruction::MakeArray { .. }
            | SnapshotInstruction::MakeVector { .. }
            | SnapshotInstruction::LoadVector { .. }
            | SnapshotInstruction::StoreVector { .. }
            | SnapshotInstruction::InitializeSlot { .. }
            | SnapshotInstruction::ReturnSlotIfFilled { .. }
            | SnapshotInstruction::MakeFuture { .. }
            | SnapshotInstruction::ResolveFuture { .. }
            | SnapshotInstruction::LoadOwnSlot { .. }
            | SnapshotInstruction::InitializeSlotProvisionally { .. }
            | SnapshotInstruction::Return { .. }
            | SnapshotInstruction::ImplicitReturn { .. }
            | SnapshotInstruction::NonLocalReturn { .. }
            | SnapshotInstruction::SignalNonBoolean { .. }
            | SnapshotInstruction::Jump { .. }
            | SnapshotInstruction::JumpIfNotBoolean { .. }
            | SnapshotInstruction::BranchIfFalse { .. }
            | SnapshotInstruction::BranchIfTrue { .. }
            | SnapshotInstruction::IntegerBinary { .. }
            | SnapshotInstruction::AllocateInstance { .. }
            | SnapshotInstruction::InitializeInstance { .. }
            | SnapshotInstruction::CompleteInstance { .. }
            | SnapshotInstruction::CheckAppliedClause { .. } => None,
        }
    }
}

/// What an instruction pushes (`SnapshotInstruction::callee`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Callee {
    /// Nothing.
    None,
    /// One machine code calls, on the instruction's argument slots
    /// (`SnapshotInstruction::argument_slots`), whose leaves read
    /// `selector` as the message.
    OnSlots { selector: Symbol },
    /// One machine code calls, above the frame's window, passing the
    /// frame's own arguments on or none.
    AboveWindow {
        selector: Symbol,
        takes_own_arguments: bool,
    },
    /// One on the argument slots that only the interpreter ever pushes,
    /// the template having left for it: a conditional's fallback send, and
    /// a mirror row's that sends. A row called with the frames standing is
    /// called on its slots as a send is, though what it calls is Rust's.
    Interpreters,
}

/// The registers of its maker a block names, `None` where the maker retains
/// none for it.
type Named = Option<Arc<SortedRanges>>;

/// `SnapshotInstruction::of_instruction` with a `MakeClosure`'s block id, and
/// what of its maker's registers it names, asked of `block_id`,
/// which answers `None` where there is no heap to ask.
fn convert(
    instruction: &Instruction,
    block_id: impl FnOnce(&Rc<CompiledCode>) -> Option<(CodeId, Named)>,
) -> Option<SnapshotInstruction> {
    Some(match instruction {
        Instruction::MakeClosure {
            destination,
            parameters,
            code,
            copied,
        } => {
            let (block, named) = block_id(code)?;
            SnapshotInstruction::MakeClosure {
                destination: *destination,
                block,
                parameter_count: u16::try_from(parameters.len())
                    .expect("internal: a block takes at most 255 parameters"),
                copied: copied.clone().into_boxed_slice(),
                retains: named.is_some(),
                named: named.unwrap_or_default(),
                reads_by_reference: code.reads_by_reference(),
                stands_in: code.stands_in(),
            }
        }
        Instruction::LoadLiteral {
            destination,
            literal,
        } => SnapshotInstruction::LoadLiteral {
            destination: *destination,
            literal: literal.clone(),
        },
        Instruction::LoadSelf { destination } => SnapshotInstruction::LoadSelf {
            destination: *destination,
        },
        Instruction::LoadEnclosingObject { destination, depth } => {
            SnapshotInstruction::LoadEnclosingObject {
                destination: *destination,
                depth: *depth,
            }
        }
        Instruction::Move {
            destination,
            source,
        } => SnapshotInstruction::Move {
            destination: *destination,
            source: *source,
        },
        Instruction::StoreLocal { source, slot } => SnapshotInstruction::StoreLocal {
            source: *source,
            slot: *slot,
        },
        Instruction::LoadOuterLocal {
            destination,
            depth,
            index,
        } => SnapshotInstruction::LoadOuterLocal {
            destination: *destination,
            depth: *depth,
            index: *index,
        },
        Instruction::StoreOuterLocal {
            source,
            depth,
            index,
        } => SnapshotInstruction::StoreOuterLocal {
            source: *source,
            depth: *depth,
            index: *index,
        },
        Instruction::SendLexical {
            depth,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendLexical {
            depth: *depth,
            selector: *selector,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            call_site: *call_site,
        },
        Instruction::SendPublic {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendPublic {
            selector: *selector,
            receiver_register: *receiver_register,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            call_site: *call_site,
        },
        Instruction::SendInlinable {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendInlinable {
            selector: *selector,
            receiver_register: *receiver_register,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            call_site: *call_site,
        },
        Instruction::SendSuper {
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::SendSuper {
            selector: *selector,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            call_site: *call_site,
        },
        Instruction::SendMirror {
            primitive,
            mirror_register,
            subject_register,
            argument_base,
            argument_sources,
            destination,
            failure,
        } => SnapshotInstruction::SendMirror {
            primitive: *primitive,
            mirror_register: *mirror_register,
            subject_register: *subject_register,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            failure: *failure,
        },
        Instruction::MakeArray {
            destination,
            element_registers,
        } => SnapshotInstruction::MakeArray {
            destination: *destination,
            element_registers: element_registers.clone(),
        },
        Instruction::MakeVector { destination, size } => SnapshotInstruction::MakeVector {
            destination: *destination,
            size: *size,
        },
        Instruction::LoadVector {
            destination,
            vector,
            index,
        } => SnapshotInstruction::LoadVector {
            destination: *destination,
            vector: *vector,
            index: *index,
        },
        Instruction::StoreVector {
            vector,
            index,
            source,
        } => SnapshotInstruction::StoreVector {
            vector: *vector,
            index: *index,
            source: *source,
        },
        Instruction::InitializeSlot { source, own_index } => SnapshotInstruction::InitializeSlot {
            source: *source,
            own_index: *own_index,
        },
        Instruction::ReturnSlotIfFilled { own_index } => SnapshotInstruction::ReturnSlotIfFilled {
            own_index: *own_index,
        },
        Instruction::MakeFuture {
            destination,
            closure,
        } => SnapshotInstruction::MakeFuture {
            destination: *destination,
            closure: *closure,
        },
        Instruction::ResolveFuture {
            destination,
            source,
        } => SnapshotInstruction::ResolveFuture {
            destination: *destination,
            source: *source,
        },
        Instruction::LoadOwnSlot {
            destination,
            own_index,
        } => SnapshotInstruction::LoadOwnSlot {
            destination: *destination,
            own_index: *own_index,
        },
        Instruction::InitializeSlotProvisionally { source, own_index } => {
            SnapshotInstruction::InitializeSlotProvisionally {
                source: *source,
                own_index: *own_index,
            }
        }
        Instruction::Return { register } => SnapshotInstruction::Return {
            register: *register,
        },
        Instruction::ImplicitReturn { register } => SnapshotInstruction::ImplicitReturn {
            register: *register,
        },
        Instruction::NonLocalReturn { register } => SnapshotInstruction::NonLocalReturn {
            register: *register,
        },
        Instruction::SignalNonBoolean { register } => SnapshotInstruction::SignalNonBoolean {
            register: *register,
        },
        Instruction::Jump { target } => SnapshotInstruction::Jump { target: *target },
        Instruction::JumpIfNotBoolean { register, target } => {
            SnapshotInstruction::JumpIfNotBoolean {
                register: *register,
                target: *target,
            }
        }
        Instruction::BranchIfFalse { register, target } => SnapshotInstruction::BranchIfFalse {
            register: *register,
            target: *target,
        },
        Instruction::BranchIfTrue { register, target } => SnapshotInstruction::BranchIfTrue {
            register: *register,
            target: *target,
        },
        Instruction::IntegerBinary {
            operation,
            destination,
            left,
            right,
            target,
        } => SnapshotInstruction::IntegerBinary {
            operation: *operation,
            destination: *destination,
            left: *left,
            right: *right,
            target: *target,
        },
        Instruction::AllocateInstance { destination } => SnapshotInstruction::AllocateInstance {
            destination: *destination,
        },
        Instruction::InitializeInstance {
            instance,
            destination,
            call_site,
        } => SnapshotInstruction::InitializeInstance {
            instance: *instance,
            destination: *destination,
            call_site: *call_site,
        },
        Instruction::CompleteInstance { instance } => SnapshotInstruction::CompleteInstance {
            instance: *instance,
        },
        Instruction::CheckAppliedClause { steps, selector } => {
            SnapshotInstruction::CheckAppliedClause {
                steps: *steps,
                selector: *selector,
            }
        }
        Instruction::InitializeSuperclass {
            steps,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::InitializeSuperclass {
            steps: *steps,
            selector: *selector,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            call_site: *call_site,
        },
        Instruction::InitializeAppliedLevel {
            steps,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => SnapshotInstruction::InitializeAppliedLevel {
            steps: *steps,
            argument_base: *argument_base,
            argument_sources: argument_sources.clone(),
            destination: *destination,
            call_site: *call_site,
        },
    })
}

/// The call site a speculation of one instruction rests on, and what the
/// caches recorded of it when the snapshot was taken: whether a send ever
/// filled its cache (`InlineCaches::site_executed`) and whether a
/// speculation on it trapped before (`InlineCaches::site_trapped`). The
/// executed bit records a recorded entry, not every run: a send
/// `inline_cache::record` records nothing for -- a `super` send that a slot
/// named `doesNotUnderstand` answers, never one a method of that name does
/// -- fills no cache, so a site that ran so reads as never executed,
/// and only its trapped bit, which the trap sets, says it ran. A site
/// speculates only when neither is set (`build::build`). Its declined bit
/// says whether a cold path saw its send take a case `Array new:`'s
/// inlined allocation does not take (`InlineCaches::site_declined`): the
/// plan sends `new:` there (`plan::Planner::classify_at`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SiteFacts {
    pub(crate) site: u32,
    pub(crate) executed: bool,
    pub(crate) trapped: bool,
    pub(crate) declined: bool,
}

/// The level a customized copy is entered at, whose word and display
/// length its prologue's check of the receiver's display takes as
/// constants (`MacroAssembler::jump_unless_display_holds`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct KnownLevel {
    /// The application word, as a class object's application field holds
    /// it.
    pub(crate) word: u64,
    /// The display's length, the application's depth plus one.
    pub(crate) length: u32,
}

/// What a customized copy is compiled for (`docs/design/execution.md`,
/// "Speculation", "Own slots at fixed offsets"): its key, and of the
/// application the key enters at the own slot base, which fixes the
/// absolute index of every own slot the body addresses, and the
/// application word and display length, which make the level the
/// prologue's check of the receiver's display reads a constant
/// (`MacroAssembler::jump_unless_display_holds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Customization {
    pub(crate) key: CustomizationKey,
    pub(crate) own_slot_base: u32,
    /// How many superclasses above the receiver's own the key's entered
    /// application lies.
    pub(crate) levels_above: u16,
    pub(crate) entered_level: KnownLevel,
}

impl Customization {
    /// The customization of a copy for `key`, entered at `entered`;
    /// `None` where its slot base fits no field, which no application of this
    /// heap has, or the receiver's application is gone.
    pub(crate) fn entered_at(
        heap: &Heap,
        key: CustomizationKey,
        entered: &crate::mixin::MixinApplication,
    ) -> Option<Customization> {
        let receiver = heap.application(heap.application_of_dispatch_id(key.receiver)?)?;
        let levels_above = (receiver.display.length).checked_sub(entered.display.length)?;
        Some(Customization {
            key,
            own_slot_base: u32::try_from(entered.own_slot_base).ok()?,
            levels_above: levels_above.try_into().ok()?,
            entered_level: KnownLevel {
                word: crate::heap::Heap::application_word_of(entered),
                length: entered.display.length,
            },
        })
    }
}

/// A body as the optimizing compiler reads it, taken at a safepoint.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) code_id: CodeId,
    pub(crate) facts: BodyFacts,
    pub(crate) feedback_base: FeedbackBase,
    pub(crate) instructions: Vec<SnapshotInstruction>,
    /// For each instruction, the registers a frame stopped there needs no
    /// more itself (`DeadSets`): what a block it made names is the block's
    /// (`r[vm.heap.shared-registers-traced-through-closures]`), and a
    /// description owes every other register its value
    /// (`metadata::verify_allocation`).
    pub(crate) dead: Arc<DeadSets>,
    /// What the body's code says of its frames, read by no pass, for the
    /// replay to check the compile's descriptions by; `None` where the
    /// compile replays nothing (`internal_failures::replays_allocation`).
    #[cfg(ns_jit)]
    pub(crate) evidence: Option<Arc<BodyEvidence>>,
    /// The stretches of the body's inlined blocks' registers
    /// (`CompiledCode::inlined_lifetimes`): outside them the collector's
    /// pre-pass drops those registers too, so a frame keeps no word of
    /// theirs there (`metadata::kept_at`).
    pub(crate) inlined_lifetimes: Box<[InlinedLifetime]>,
    /// The program counters of the loop heads whose entry check trapped
    /// in an earlier copy (`JitSlot::entries_trapped`): the compile leaves
    /// those loops' phis tagged (`represent::converted_at_entry`).
    pub(crate) entries_trapped: Vec<u32>,
    /// What the frames an earlier copy of the compile's key refused at the
    /// body's loop heads brought there (`JitSlot::arrivals`): empty for a body
    /// inlined, whose caller's copy takes no frame for it, and for a key no
    /// copy of which refused a frame.
    pub(crate) arrivals: Vec<LoopArrivals>,
    /// For each instruction, whether it is an `IntegerBinary` whose
    /// fallback send's site has cached `Float` receivers and no other
    /// (`InlineCaches::saw_only_receivers_of`): float arithmetic, which
    /// fails the fast path at every pass, so the graph lowers it to its
    /// fallback alone (`build`). A site that saw another receiver -- a
    /// `nil` at the end of an input, beside the `SmallInteger`s the fast
    /// path answers without reaching the site -- keeps its fast path:
    /// without counts the site cannot say which way the program takes.
    /// Feedback read as layout only: the send answers a `SmallInteger`'s
    /// operation too.
    pub(crate) fallback_taken: Vec<bool>,
    /// For each instruction, the site a speculation of it rests on: a
    /// send's own, an `IntegerBinary`'s fallback send's and a
    /// `JumpIfNotBoolean`'s first send at its not-Boolean target
    /// (`first_sends`) -- the send that runs where the speculation
    /// fails, so that the site's executed bit says whether a send there
    /// ever filled its cache, which one that ran unrecorded did not
    /// (`SiteFacts` says which), and its trapped bit whether a
    /// speculation on it trapped (`SiteFacts`). `None` for every other
    /// instruction.
    pub(crate) sites: Vec<Option<SiteFacts>>,
    /// The copy's key and entered level, for a customized copy; `None`
    /// for a body's one uncustomized copy, whose own-slot instructions
    /// keep their templates, which find the slot base and check the guard.
    pub(crate) customization: Option<Customization>,
    /// Where a frame of the body finds its current class if it holds no word of
    /// it (`Graph::lay_out`).
    #[cfg(ns_jit)]
    pub(crate) own_class: OwnClass,
    /// For each instruction, the row of the literal table a `LoadLiteral`
    /// of a literal made once reads its object from (`Heap::literal_base`,
    /// `EncodedBody::literal_row`), which its template takes as the
    /// baseline's does; `None` for every other instruction, and for every
    /// instruction of a body the table has no range for. A test's
    /// snapshot may leave it empty, every instruction then without one.
    pub(crate) literal_rows: Vec<Option<u32>>,
}

#[cfg(test)]
thread_local! {
    /// Makes every snapshot read a `super` send's site as never executed,
    /// its trapped bit as the caches hold it: for a test of a way only a
    /// receiver of one application ever takes -- `Array`'s `do:` handing
    /// its block to `super do:` for an instance of a subclass, which holds
    /// no elements -- trapping in a copy compiled for that application,
    /// which no program makes deterministically: the arm is filled at the
    /// outer send, and the way's `super` send follows it with no poll in
    /// between unless `do:` runs interpreted, whose push polls.
    pub(crate) static SUPER_SENDS_READ_AS_NEVER_RUN: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// Whether a test asked every snapshot to read a `super` send's site as
/// never executed.
fn super_sends_read_as_never_run() -> bool {
    #[cfg(test)]
    {
        SUPER_SENDS_READ_AS_NEVER_RUN.get()
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// For each instruction of a body, the registers a frame needs no more
/// before it, and in its send (`leftovers::Asked`), from one pass: what the
/// snapshots of a body share (`dead_sets_of`). Not the
/// inlined blocks' ended temporaries (`leftovers::Ended`): the allocation's
/// check holds every edge to the dead set at its successor's top, which a
/// stretch does not follow; the collector's pre-pass drops those registers
/// in the frame all the same (`ways::FrameAt::unneeded`).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DeadSets {
    /// Every set's ranges, one set after another: for each instruction the
    /// one before it and then the one in its send, which is empty for an
    /// instruction that pushes no callee, and where nothing is dead.
    ranges: Box<[Range<u16>]>,
    /// Where each of them ends in `ranges`, two an instruction.
    ends: Box<[u32]>,
}

/// How many ranges of dead registers one optimizing compile may still take:
/// its snapshots, and what its passes copy of them for each step of the
/// graph (`build::Flat::of_plan`), together hold no more than one body may
/// (`leftovers::ANSWER_LIMIT`), however many bodies a crafted image has the
/// compile look at and however often it has one inlined. A body that finds
/// too few takes none of them.
#[derive(Debug, Clone)]
pub(crate) struct RangesLeft(u64);

impl RangesLeft {
    /// What a compile starts with.
    pub(crate) fn of_a_compile() -> RangesLeft {
        RangesLeft(ANSWER_LIMIT)
    }

    /// `ranges`, for a test of a compile with less.
    #[cfg(test)]
    pub(crate) fn with(ranges: u64) -> RangesLeft {
        RangesLeft(ranges)
    }

    /// Takes `ranges`; false, and nothing taken, where fewer are left.
    pub(crate) fn take(&mut self, ranges: u64) -> bool {
        let left = self.0.checked_sub(ranges);
        self.0 = left.unwrap_or(self.0);
        left.is_some()
    }
}

impl DeadSets {
    /// The sets of a body of `instruction_count` instructions, from the
    /// answers found for each, ascending by program counter and, for one,
    /// by what was asked.
    fn of_answers<'answers>(
        instruction_count: usize,
        answers: impl Iterator<Item = (u32, Asked, &'answers [Range<u16>])>,
    ) -> DeadSets {
        let mut ranges: Vec<Range<u16>> = Vec::new();
        let mut ends: Vec<u32> = Vec::with_capacity(instruction_count * 2);
        let end_of = |ranges: &Vec<Range<u16>>| {
            u32::try_from(ranges.len()).expect("internal: ANSWER_LIMIT is below 4 Gi")
        };
        for (program_counter, asked, registers) in answers {
            let set =
                program_counter as usize * 2 + usize::from(matches!(asked, Asked::InSend { .. }));
            // The sets nothing was asked for since the last are empty.
            ends.resize(set, end_of(&ranges));
            ranges.extend_from_slice(registers);
            ends.push(end_of(&ranges));
        }
        ends.resize(instruction_count * 2, end_of(&ranges));
        DeadSets {
            ranges: ranges.into(),
            ends: ends.into(),
        }
    }

    /// `registers` before each instruction of a body, for a test.
    #[cfg(test)]
    pub(crate) fn of_each(registers: &[Vec<Range<u16>>]) -> DeadSets {
        let answers = (0u32..).zip(registers).map(|(program_counter, registers)| {
            let asked = Asked::Before { retaining: false };
            (program_counter, asked, registers.as_slice())
        });
        DeadSets::of_answers(registers.len(), answers)
    }

    /// `registers` before the instruction at `program_counter` in place of
    /// what the sets say, for a test.
    #[cfg(test)]
    pub(crate) fn set_before(&mut self, program_counter: u32, registers: Vec<Range<u16>>) {
        let set = program_counter as usize * 2;
        let end = self.ends[set] as usize;
        let start = set
            .checked_sub(1)
            .map_or(0, |before| self.ends[before] as usize);
        let (more, fewer) = (registers.len(), end - start);
        let mut ranges = std::mem::take(&mut self.ranges).into_vec();
        ranges.splice(start..end, registers);
        self.ranges = ranges.into();
        for end in &mut self.ends[set..] {
            *end = u32::try_from(*end as usize + more - fewer).expect("a test's ranges are few");
        }
    }

    /// How many ranges the sets hold together.
    pub(crate) fn range_count(&self) -> u64 {
        self.ranges.len() as u64
    }

    /// How much memory the sets take, in ranges: where each of them ends
    /// takes as much as a range.
    pub(crate) fn room(&self) -> u64 {
        const { assert!(size_of::<u32>() == size_of::<Range<u16>>()) };
        self.range_count() + self.ends.len() as u64
    }

    /// The set at `index` of `ends`; none for one a test's sets do not have.
    fn set(&self, index: usize) -> &[Range<u16>] {
        let Some(end) = self.ends.get(index) else {
            return &[];
        };
        let start = index.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.ranges[start as usize..*end as usize]
    }

    /// The registers needed no more before the instruction at
    /// `program_counter`; none for one a test's sets do not name.
    pub(crate) fn before(&self, program_counter: u32) -> &[Range<u16>] {
        self.set(program_counter as usize * 2)
    }

    /// Those needed no more once the callee of the instruction at
    /// `program_counter` runs, never fewer than before it.
    pub(crate) fn in_send(&self, program_counter: u32) -> &[Range<u16>] {
        match self.set(program_counter as usize * 2 + 1) {
            [] => self.before(program_counter),
            registers => registers,
        }
    }
}

/// How many ranges an instruction a body's dead registers may come to for
/// the body to keep them (`KeptSets::keep_dead_sets`), so
/// that no crafted body takes the room of every other. Every compiled body
/// the tests know stays below it (`every_body_there_is_fits_one_compile`).
pub(crate) const KEPT_RANGES_AN_INSTRUCTION: u64 = 64;

/// `Snapshot::dead` of `code`; `keeps_every_variable`
/// as the heap says, whose every change frees all optimized code
/// (`Interpreter::attach_debugger`), so that no code meets a pre-pass that
/// follows the other rule. What they hold is taken off `left`;
/// `None`, and nothing taken, for a body whose sets are too many to hold at
/// once, or too many for what is `left` (`leftovers::RegisterSets::answer`).
///
/// The body keeps them for the next compile that looks at it: a compile
/// takes a snapshot of every body it may inline, the same ones again and
/// again, and finding their sets afresh took a sixth of the optimizer's
/// time. It keeps them where `kept`, the heap's, has room for them, and has
/// them found afresh each time where it has none.
pub(crate) fn dead_sets_of(
    code: &CompiledCode,
    keeps_every_variable: bool,
    kept: &KeptSets,
    left: &mut RangesLeft,
) -> Option<Arc<DeadSets>> {
    let sets = match code.jit.kept_dead_sets(keeps_every_variable) {
        Some(sets) => sets,
        None => {
            let sets = Arc::new(found_dead_sets(code, keeps_every_variable, left)?);
            let most = code.instruction_count() as u64 * KEPT_RANGES_AN_INSTRUCTION;
            if sets.range_count() <= most {
                kept.keep_dead_sets(code, keeps_every_variable, &sets);
            }
            sets
        }
    };
    left.take(sets.range_count()).then_some(sets)
}

/// `dead_sets_of`, from a pass over the body each way, taking nothing off
/// `left`.
fn found_dead_sets(
    code: &CompiledCode,
    keeps_every_variable: bool,
    left: &RangesLeft,
) -> Option<DeadSets> {
    let instructions = code.instructions();
    let count = instructions.len();
    let mut asks = Vec::with_capacity(count * 2);
    for (program_counter, instruction) in (0u32..).zip(&instructions) {
        // While every variable is kept, the tainted registers alone
        // (`Heap::keeps_every_variable`).
        if keeps_every_variable {
            asks.push((program_counter, Asked::Tainted));
            continue;
        }
        asks.push((program_counter, Asked::Before { retaining: false }));
        // A closure's creation, the one instruction without this form,
        // pushes nothing.
        let pushes = SnapshotInstruction::of_unclosed(instruction)
            .is_some_and(|instruction| instruction.callee() != Callee::None);
        if pushes {
            asks.push((program_counter, Asked::InSend { retaining: false }));
        }
    }
    let mut answers = code.answer_registers_at(&instructions, &asks, left.0)?;
    if keeps_every_variable {
        let found = std::mem::take(&mut answers);
        let asked = std::mem::take(&mut asks);
        for ((question, tainted), instruction) in asked.into_iter().zip(found).zip(&instructions) {
            let in_send = leftovers::tainted_in_send(
                &tainted,
                instruction,
                code.local_count,
                code.register_count,
            );
            asks.push(question);
            answers.push(tainted);
            if let Some(in_send) = in_send {
                asks.push((question.0, Asked::InSend { retaining: false }));
                answers.push(in_send);
            }
        }
    }
    let answers = asks.iter().zip(&answers);
    Some(DeadSets::of_answers(
        count,
        answers.map(|((program_counter, asked), registers)| {
            (*program_counter, *asked, registers.as_slice())
        }),
    ))
}

/// `Snapshot::evidence` of `code`, taken in a unit test in every build,
/// since one may replay an allocation itself.
#[cfg(ns_jit)]
pub(crate) fn evidence_of(
    code: &CompiledCode,
    keeps_every_variable: bool,
) -> Option<Arc<BodyEvidence>> {
    if cfg!(test) || super::internal_failures::replays_allocation() {
        return BodyEvidence::of_code(code, keeps_every_variable).map(Arc::new);
    }
    None
}

impl Snapshot {
    /// How many registers the body names: one past the highest an
    /// instruction reads or writes, and at least its window.
    pub(crate) fn register_count(&self) -> usize {
        let named = self
            .instructions
            .iter()
            .flat_map(|instruction| {
                let mut registers = instruction.registers_read();
                registers.extend(instruction.register_written());
                registers
            })
            .map(|register| usize::from(register) + 1)
            .max()
            .unwrap_or(0);
        named.max(usize::from(self.facts.window_end()))
    }

    /// The snapshot of `code`, its sends' cells found from
    /// `feedback_base`, for the copy `customization` names; the body and
    /// its blocks are registered with `heap` if they were not yet. `None`
    /// for a body whose dead registers are too many, on their own or for what
    /// the compile has `left` (`dead_sets_of`), which is neither optimized
    /// nor inlined.
    pub(crate) fn take(
        code: &Rc<CompiledCode>,
        heap: &mut Heap,
        caches: &InlineCaches,
        feedback_base: FeedbackBase,
        customization: Option<Customization>,
        left: &mut RangesLeft,
    ) -> Option<Snapshot> {
        let mut snapshot =
            Snapshot::without_dead_sets(code, heap, caches, feedback_base, customization);
        snapshot
            .take_dead_sets(code, heap, left)
            .then_some(snapshot)
    }

    /// Gives the snapshot of `code` its dead registers, and answers whether
    /// they were few enough (`dead_sets_of`).
    pub(crate) fn take_dead_sets(
        &mut self,
        code: &CompiledCode,
        heap: &Heap,
        left: &mut RangesLeft,
    ) -> bool {
        let found = dead_sets_of(code, heap.keeps_every_variable(), heap.kept_sets(), left);
        let Some(dead) = found else {
            return false;
        };
        self.dead = dead;
        #[cfg(ns_jit)]
        {
            self.evidence = evidence_of(code, heap.keeps_every_variable());
        }
        true
    }

    /// `take` before its dead registers are known, which is all a weight
    /// reads: a body too heavy to inline is asked for none
    /// (`tree::Walk::method`).
    pub(crate) fn without_dead_sets(
        code: &Rc<CompiledCode>,
        heap: &mut Heap,
        caches: &InlineCaches,
        feedback_base: FeedbackBase,
        customization: Option<Customization>,
    ) -> Snapshot {
        let instructions = code.instructions();
        let names = OnceCell::new();
        let float = heap.float_dispatch_id();
        let fallback_taken = instructions
            .iter()
            .map(|instruction| match instruction {
                Instruction::IntegerBinary { target, .. } => usize::try_from(*target)
                    .ok()
                    .and_then(|target| instructions.get(target))
                    .and_then(Instruction::call_site)
                    .is_some_and(|site| {
                        caches.saw_only_receivers_of(feedback_base, code.family_size, site, float)
                    }),
                _ => false,
            })
            .collect();
        Snapshot {
            code_id: heap.code_id(code),
            facts: BodyFacts::of_code(code),
            feedback_base,
            instructions: instructions
                .iter()
                .map(|instruction| {
                    SnapshotInstruction::of_instruction(instruction, code, heap, &names)
                })
                .collect(),
            dead: Arc::default(),
            #[cfg(ns_jit)]
            evidence: None,
            inlined_lifetimes: code.inlined_lifetimes.clone(),
            entries_trapped: code.jit.entries_trapped(),
            arrivals: Vec::new(),
            fallback_taken,
            sites: Self::sites_of(&instructions, code.family_size, caches, feedback_base),
            customization,
            #[cfg(ns_jit)]
            own_class: match (code.kind, customization) {
                (CodeKind::Block, _) => OwnClass::OfClosure,
                (_, Some(customization)) => OwnClass::Above(customization.levels_above),
                (_, None) => OwnClass::Held,
            },
            literal_rows: Self::literal_rows_of(code, heap),
        }
    }

    /// Each instruction's row of the literal table (`literal_rows`), the
    /// body's range given if it has none yet.
    fn literal_rows_of(code: &Rc<CompiledCode>, heap: &mut Heap) -> Vec<Option<u32>> {
        let base = heap.literal_base(code);
        (0..code.body().len())
            .map(|program_counter| {
                let row = code.body().literal_row(program_counter)?;
                base?.checked_add(u32::try_from(row).ok()?)
            })
            .collect()
    }

    /// The site each instruction's speculation rests on, with what the
    /// caches recorded of it (`sites`). A site past the family, which runs
    /// uncached and so leaves no record, reads as executed, trapped and
    /// declined,
    /// as one of a family without a range does, so that nothing is
    /// speculated on it.
    fn sites_of(
        instructions: &[Instruction],
        family_size: u32,
        caches: &InlineCaches,
        feedback_base: FeedbackBase,
    ) -> Vec<Option<SiteFacts>> {
        let first_sends = first_sends(instructions, |instruction| {
            if instruction.call_site().is_some() {
                WayOn::Sends
            } else if let Instruction::Jump { target } = instruction {
                WayOn::Jumps(*target)
            } else if jump_target(instruction).is_none() && falls_through(instruction) {
                WayOn::Next
            } else {
                WayOn::Ends
            }
        });
        let fallback_site = |target: u32| {
            let send = (*first_sends.get(target as usize)?)?;
            Some(instructions[send as usize].call_site()?.number)
        };
        instructions
            .iter()
            .map(|instruction| {
                let site = match instruction {
                    Instruction::IntegerBinary { target, .. }
                    | Instruction::JumpIfNotBoolean { target, .. } => fallback_site(*target),
                    _ => instruction.call_site().map(|site| site.number),
                }?;
                let recorded = site < family_size;
                let executed = !recorded || caches.site_executed(feedback_base, site);
                Some(SiteFacts {
                    site,
                    executed: executed
                        && !(super_sends_read_as_never_run()
                            && matches!(instruction, Instruction::SendSuper { .. })),
                    trapped: !recorded || caches.site_trapped(feedback_base, site),
                    declined: !recorded || caches.site_declined(feedback_base, site),
                })
            })
            .collect()
    }
}

/// Where control goes on from an instruction, as a way with one end is followed
/// (`first_sends`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WayOn {
    /// It is a send with a call site.
    Sends,
    /// To the next instruction alone.
    Next,
    /// To this one alone.
    Jumps(u32),
    /// Nowhere, or to one of several.
    Ends,
}

/// For each of `instructions`, the first send the way from it on runs whatever
/// it finds, itself included, as an index: what a fallback path runs -- an
/// `IntegerBinary`'s at its target, a conditional's past the closures and moves
/// its not-Boolean path lowers first, and, where the path makes the vector of a
/// block split at it, past the jump into the block's second copy. `None` where
/// the way branches, ends or jumps back before it. One pass from the last
/// instruction, whatever the number of paths that share an end.
pub(crate) fn first_sends<I>(instructions: &[I], way_on: impl Fn(&I) -> WayOn) -> Vec<Option<u32>> {
    let mut first = vec![None; instructions.len()];
    for (index, instruction) in instructions.iter().enumerate().rev() {
        let after = |target: usize| {
            (target > index)
                .then(|| first.get(target).copied().flatten())
                .flatten()
        };
        first[index] = match way_on(instruction) {
            WayOn::Sends => u32::try_from(index).ok(),
            WayOn::Next => after(index + 1),
            WayOn::Jumps(target) => after(target as usize),
            WayOn::Ends => None,
        };
    }
    first
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use ns_syntax::Span;

    use super::{RangesLeft, Snapshot, SnapshotInstruction};
    use crate::bytecode::{CodeKind, CompiledCode, Instruction, IntegerOperation};
    use crate::interpreter::Interpreter;
    use crate::interpreter::inline_cache::FeedbackBase;
    use crate::{Lowering, Symbol};

    /// A body of `instructions`, which nothing runs: its registers are
    /// numbers alone, the header's among them.
    fn body(kind: CodeKind, instructions: Vec<Instruction>, arguments: u16) -> Rc<CompiledCode> {
        Rc::new(CompiledCode::new(
            kind,
            instructions,
            arguments,
            arguments + 20,
            0,
            Vec::new(),
            Span::new(0, 0),
        ))
    }

    #[test]
    fn a_snapshot_crosses_threads() {
        fn assert_send<T: Send + 'static>() {}
        assert_send::<Snapshot>();
    }

    #[test]
    fn a_snapshot_holds_the_body_s_instructions_in_order() {
        let code = body(
            CodeKind::Method,
            vec![
                Instruction::LoadSelf { destination: 15 },
                Instruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    destination: 15,
                    left: 15,
                    right: 15,
                    target: 3,
                },
                Instruction::Return { register: 15 },
            ],
            0,
        );
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        interpreter.enter(|mutator| {
            let heap = &mut mutator.heap;
            let snapshot = Snapshot::take(
                &code,
                heap,
                &mutator.caches,
                FeedbackBase::NOT_ASSIGNED,
                None,
                &mut RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted");
            assert_eq!(snapshot.instructions.len(), code.instruction_count());
            assert!(matches!(
                snapshot.instructions[1],
                SnapshotInstruction::IntegerBinary {
                    operation: IntegerOperation::Add,
                    ..
                }
            ));
            assert_eq!(snapshot.facts.local_count, code.local_count);
            assert_eq!(snapshot.facts.instruction_count, 3);
            assert_eq!(snapshot.code_id, heap.code_id(&code));
        });
    }

    #[test]
    fn a_snapshot_names_a_closure_s_block_by_its_code_id() {
        let block = body(
            CodeKind::Block,
            vec![Instruction::ImplicitReturn { register: 0 }],
            1,
        );
        let code = body(
            CodeKind::Method,
            vec![
                Instruction::LoadSelf { destination: 15 },
                Instruction::MakeClosure {
                    destination: 16,
                    parameters: Rc::new(vec![Symbol::NEW]),
                    code: block.clone(),
                    copied: vec![15],
                },
                Instruction::Return { register: 16 },
            ],
            0,
        );
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        interpreter.enter(|mutator| {
            let heap = &mut mutator.heap;
            let snapshot = Snapshot::take(
                &code,
                heap,
                &mutator.caches,
                FeedbackBase::NOT_ASSIGNED,
                None,
                &mut RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted");
            let SnapshotInstruction::MakeClosure {
                block: block_id,
                parameter_count,
                copied,
                ..
            } = &snapshot.instructions[1]
            else {
                panic!("the second instruction makes a closure");
            };
            assert_eq!(*block_id, heap.code_id(&block));
            assert_eq!(*parameter_count, 1);
            assert_eq!(copied[..], [15]);
        });
    }

    /// A body with a send, an integer operation whose fallback is a send,
    /// and an inlined `ifTrue:ifFalse:` whose not-Boolean fallback reaches
    /// its send past a move: each names the site its speculation rests on.
    fn a_body_of_three_speculations() -> Vec<Instruction> {
        use crate::bytecode::CallSite;
        vec![
            Instruction::LoadSelf { destination: 15 },
            Instruction::SendPublic {
                selector: Symbol::intern("count"),
                receiver_register: 15,
                argument_base: 16,
                argument_sources: Vec::new(),
                destination: 16,
                call_site: CallSite { number: 0 },
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Add,
                destination: 17,
                left: 16,
                right: 16,
                target: 4,
            },
            Instruction::Jump { target: 5 },
            Instruction::SendPublic {
                selector: Symbol::intern("+"),
                receiver_register: 16,
                argument_base: 18,
                argument_sources: vec![16],
                destination: 17,
                call_site: CallSite { number: 1 },
            },
            Instruction::JumpIfNotBoolean {
                register: 17,
                target: 9,
            },
            Instruction::BranchIfFalse {
                register: 17,
                target: 8,
            },
            Instruction::Jump { target: 11 },
            Instruction::Jump { target: 11 },
            Instruction::Move {
                destination: 18,
                source: 17,
            },
            Instruction::SendInlinable {
                selector: Symbol::intern("ifTrue:ifFalse:"),
                receiver_register: 18,
                argument_base: 19,
                argument_sources: vec![15, 15],
                destination: 17,
                call_site: CallSite { number: 2 },
            },
            Instruction::Return { register: 17 },
        ]
    }

    #[test]
    fn a_snapshot_names_the_site_each_speculation_rests_on() {
        let (load_self_index, send_index, integer_index, jump_if_not_boolean_index) = (0, 1, 2, 5);
        let (send_site, fallback_send_site, conditional_fallback_site) = (0, 1, 2);
        let code = body(CodeKind::Method, a_body_of_three_speculations(), 0);
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        interpreter.enter(|mutator| {
            let base = mutator.caches.base_for(&code);
            assert!(!mutator.caches.note_trap(base, fallback_send_site));
            let snapshot = Snapshot::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &mut RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted");
            assert_eq!(snapshot.sites.len(), code.instruction_count());
            assert_eq!(
                snapshot.sites[send_index].map(|facts| facts.site),
                Some(send_site)
            );
            assert_eq!(
                snapshot.sites[integer_index].map(|facts| facts.site),
                Some(fallback_send_site)
            );
            assert_eq!(
                snapshot.sites[jump_if_not_boolean_index].map(|facts| facts.site),
                Some(conditional_fallback_site)
            );
            assert!(snapshot.sites[load_self_index].is_none());
            let facts = |index: usize| snapshot.sites[index].expect("a speculation's site");
            // Nothing has run the body: no send at all has filled a site.
            assert!(!facts(send_index).executed);
            assert!(!facts(integer_index).executed);
            assert!(facts(integer_index).trapped);
            assert!(!facts(jump_if_not_boolean_index).trapped);
            // Every instruction that is no speculation's names no site.
            for (index, facts) in snapshot.sites.iter().enumerate() {
                let speculates = [send_index, integer_index, 4, jump_if_not_boolean_index, 10];
                assert_eq!(facts.is_some(), speculates.contains(&index), "{index}");
            }
        });
    }

    /// A body without a range keeps no record of its sites: every one
    /// reads as executed and trapped, so that nothing is speculated on.
    #[test]
    fn a_body_without_a_range_speculates_on_no_site() {
        let code = body(CodeKind::Method, a_body_of_three_speculations(), 0);
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        interpreter.enter(|mutator| {
            let snapshot = Snapshot::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                FeedbackBase::NOT_ASSIGNED,
                None,
                &mut RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted");
            for facts in snapshot.sites.iter().flatten() {
                assert!(facts.executed && facts.trapped, "site {}", facts.site);
            }
        });
    }

    /// The site a conditional whose not-Boolean path begins at `target` of
    /// `instructions` rests on, the conditional appended to them.
    fn fallback_site(instructions: &[Instruction], target: u32) -> Option<u32> {
        let mut instructions = instructions.to_vec();
        instructions.push(Instruction::JumpIfNotBoolean {
            register: 17,
            target,
        });
        let caches = crate::interpreter::inline_cache::InlineCaches::new();
        let sites = Snapshot::sites_of(&instructions, 0, &caches, FeedbackBase::NOT_ASSIGNED);
        sites.last().copied().flatten().map(|facts| facts.site)
    }

    /// The fallback's send is the first the way from the target runs; a branch
    /// or a return before any send leaves it without one.
    // spec: vm.machine.fallback-closure-as-interpreter
    #[test]
    fn the_fallback_site_is_the_first_send_of_the_way() {
        let instructions = a_body_of_three_speculations();
        assert_eq!(fallback_site(&instructions, 9), Some(2));
        assert_eq!(fallback_site(&instructions, 4), Some(1));
        assert_eq!(fallback_site(&instructions, 2), None);
        assert_eq!(fallback_site(&instructions, 7), None);
        assert_eq!(fallback_site(&instructions, 11), None);
        assert_eq!(fallback_site(&instructions, 12), None);
        assert_eq!(fallback_site(&instructions, 40), None);
        // A jump on is followed.
        let mut jumping = instructions;
        jumping[6] = Instruction::Jump { target: 9 };
        assert_eq!(fallback_site(&jumping, 6), Some(2));
    }

    // spec: vm.machine.fallback-closure-as-interpreter
    #[test]
    fn the_walk_ends_on_a_jump_back() {
        let mut instructions = a_body_of_three_speculations();
        instructions[11] = Instruction::Jump { target: 1 };
        assert_eq!(fallback_site(&instructions, 11), None);
        instructions[11] = Instruction::Jump { target: 11 };
        assert_eq!(fallback_site(&instructions, 11), None);
    }

    /// One of every `Instruction`, each field a distinct number, so that a
    /// swap of two same-typed fields shows.
    fn every_instruction() -> Vec<Instruction> {
        use crate::builtins::primitive::MirrorPrimitive;
        use crate::bytecode::{CallSite, Literal};
        let site = CallSite { number: 3 };
        vec![
            Instruction::LoadLiteral {
                destination: 21,
                literal: Literal::SmallInteger(7),
            },
            Instruction::LoadSelf { destination: 22 },
            Instruction::LoadEnclosingObject {
                destination: 23,
                depth: 2,
            },
            Instruction::Move {
                destination: 24,
                source: 25,
            },
            Instruction::StoreLocal {
                source: 26,
                slot: 27,
            },
            Instruction::LoadOuterLocal {
                destination: 28,
                depth: 1,
                index: 29,
            },
            Instruction::StoreOuterLocal {
                source: 30,
                depth: 1,
                index: 31,
            },
            Instruction::SendLexical {
                depth: 2,
                selector: Symbol::NEW,
                argument_base: 32,
                argument_sources: vec![33, 34],
                destination: 35,
                call_site: site,
            },
            Instruction::SendPublic {
                selector: Symbol::RESOLVE,
                receiver_register: 36,
                argument_base: 37,
                argument_sources: vec![38],
                destination: 39,
                call_site: site,
            },
            Instruction::SendInlinable {
                selector: Symbol::NEW,
                receiver_register: 40,
                argument_base: 41,
                argument_sources: vec![42],
                destination: 43,
                call_site: site,
            },
            Instruction::SendSuper {
                selector: Symbol::RESOLVE,
                argument_base: 44,
                argument_sources: vec![45, 46],
                destination: 47,
                call_site: site,
            },
            Instruction::SendMirror {
                primitive: MirrorPrimitive::from_index(0),
                mirror_register: 48,
                subject_register: 49,
                argument_base: 50,
                argument_sources: vec![51],
                destination: 52,
                failure: 9,
            },
            Instruction::MakeArray {
                destination: 53,
                element_registers: vec![54, 55],
            },
            Instruction::MakeVector {
                destination: 56,
                size: 4,
            },
            Instruction::LoadVector {
                destination: 57,
                vector: 58,
                index: 59,
            },
            Instruction::StoreVector {
                vector: 60,
                index: 61,
                source: 62,
            },
            Instruction::InitializeSlot {
                source: 63,
                own_index: 5,
            },
            Instruction::ReturnSlotIfFilled { own_index: 6 },
            Instruction::MakeFuture {
                destination: 64,
                closure: 65,
            },
            Instruction::ResolveFuture {
                destination: 66,
                source: 67,
            },
            Instruction::LoadOwnSlot {
                destination: 68,
                own_index: 7,
            },
            Instruction::InitializeSlotProvisionally {
                source: 69,
                own_index: 8,
            },
            Instruction::Return { register: 70 },
            Instruction::ImplicitReturn { register: 71 },
            Instruction::NonLocalReturn { register: 72 },
            Instruction::SignalNonBoolean { register: 73 },
            Instruction::Jump { target: 10 },
            Instruction::JumpIfNotBoolean {
                register: 74,
                target: 11,
            },
            Instruction::BranchIfFalse {
                register: 75,
                target: 12,
            },
            Instruction::BranchIfTrue {
                register: 76,
                target: 13,
            },
            Instruction::IntegerBinary {
                operation: IntegerOperation::Subtract,
                destination: 77,
                left: 78,
                right: 79,
                target: 14,
            },
            Instruction::AllocateInstance { destination: 80 },
            Instruction::InitializeInstance {
                instance: 81,
                destination: 82,
                call_site: CallSite { number: 0 },
            },
            Instruction::CheckAppliedClause {
                steps: 3,
                selector: Symbol::NEW,
            },
            Instruction::InitializeSuperclass {
                steps: 2,
                selector: Symbol::RESOLVE,
                argument_base: 83,
                argument_sources: vec![84, 85],
                destination: 86,
                call_site: CallSite { number: 0 },
            },
            Instruction::InitializeAppliedLevel {
                steps: 1,
                argument_base: 87,
                argument_sources: vec![88],
                destination: 89,
                call_site: CallSite { number: 0 },
            },
            Instruction::MakeClosure {
                destination: 90,
                parameters: Rc::new(vec![Symbol::NEW, Symbol::RESOLVE]),
                code: body(
                    CodeKind::Block,
                    vec![Instruction::ImplicitReturn { register: 0 }],
                    2,
                ),
                copied: vec![91, 92],
            },
            Instruction::CompleteInstance { instance: 93 },
        ]
    }

    #[test]
    fn the_list_holds_every_instruction_once() {
        let kinds: std::collections::HashSet<_> = every_instruction()
            .iter()
            .map(std::mem::discriminant)
            .collect();
        assert_eq!(
            kinds.len(),
            38,
            "the list names each variant of Instruction"
        );
    }

    #[test]
    fn a_snapshot_instruction_answers_what_its_instruction_does() {
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        let maker = body(
            CodeKind::Method,
            vec![Instruction::Return { register: 0 }],
            0,
        );
        let facts = super::BodyFacts::of_code(&maker);
        let names = std::cell::OnceCell::new();
        interpreter.enter(|mutator| {
            for instruction in every_instruction() {
                let snapshot = SnapshotInstruction::of_instruction(
                    &instruction,
                    &maker,
                    &mut mutator.heap,
                    &names,
                );
                assert_eq!(
                    snapshot.registers_read(),
                    crate::bytecode::registers_read(&instruction).collect::<Vec<_>>(),
                    "{instruction:?}"
                );
                assert_eq!(
                    snapshot.register_written(),
                    crate::bytecode::register_written(&instruction),
                    "{instruction:?}"
                );
                assert_eq!(
                    snapshot.jump_target(),
                    crate::bytecode::jump_target(&instruction),
                    "{instruction:?}"
                );
                assert_eq!(
                    snapshot.falls_through(),
                    crate::bytecode::falls_through(&instruction),
                    "{instruction:?}"
                );
                assert_eq!(
                    snapshot.argument_slots(),
                    instruction.argument_slots(),
                    "{instruction:?}"
                );
                // What a callee leaves is asked of both forms, but for one
                // pushed above the window, which leaves nothing in it.
                if !matches!(snapshot.callee(), super::Callee::AboveWindow { .. }) {
                    assert_eq!(
                        crate::jit::optimizing::plan::callee_covers_from(&facts, &snapshot),
                        crate::bytecode::leftovers::taint_start(&instruction, 0, u16::MAX),
                        "{instruction:?}"
                    );
                }
                // The conversion loses nothing: back in the interpreter's
                // form it is the instruction, but for a closure's block.
                match snapshot.unsnapshot() {
                    Some(back) => assert_eq!(back, instruction),
                    None => assert!(matches!(instruction, Instruction::MakeClosure { .. })),
                }
            }
        });
    }

    // The baseline's `sends`, whose two paths this holds together, is
    // built only where a JIT is.
    #[cfg(ns_jit)]
    #[test]
    fn the_two_ways_to_a_call_s_slots_agree() {
        use crate::bytecode::CallSite;
        use crate::jit::sends::{call_slots, call_slots_of};
        // A register past a byte takes the wide form of a send.
        let wide = |register: u16| register + 300;
        let mut instructions = every_instruction();
        instructions.push(Instruction::SendPublic {
            selector: Symbol::NEW,
            receiver_register: wide(1),
            argument_base: wide(2),
            argument_sources: vec![wide(3), wide(4)],
            destination: wide(5),
            call_site: CallSite { number: 4 },
        });
        instructions.push(Instruction::SendLexical {
            depth: 1,
            selector: Symbol::RESOLVE,
            argument_base: wide(6),
            argument_sources: Vec::new(),
            destination: wide(7),
            call_site: CallSite { number: 5 },
        });
        instructions.push(Instruction::SendSuper {
            selector: Symbol::NEW,
            argument_base: wide(8),
            argument_sources: vec![wide(9)],
            destination: wide(10),
            call_site: CallSite { number: 6 },
        });
        let (mut seen_wide, mut seen_narrow) = (false, false);
        for instruction in instructions {
            // Built as the instruction's own form asks, whatever
            // `NS_NEXT_STRESS_WIDEN_INSTRUCTIONS` says, which would make every
            // send wide and leave the narrow form's path untested.
            let mut builder = crate::bytecode::CodeBuilder::never_widened_by_stress();
            builder.emit(instruction.clone());
            let code = CompiledCode::from_builder(
                CodeKind::Method,
                builder,
                2,
                500,
                0,
                2 + crate::bytecode::HEADER_REGISTERS,
                Vec::new(),
                Span::new(0, 0),
            );
            if code.cached_send(0).is_some() {
                if code.is_wide(0) {
                    seen_wide = true;
                } else {
                    seen_narrow = true;
                }
            }
            // `call_slots` reads a cached send off its slot and decodes
            // anything else; the snapshot form must name the same call.
            let encoded = call_slots(&code, 0)
                .map(|slots| (slots.argument_base, slots.argument_count, slots.selector));
            let snapshot = SnapshotInstruction::of_unclosed(&instruction).and_then(|snapshot| {
                call_slots_of(&super::BodyFacts::of_code(&code), &snapshot)
                    .map(|slots| (slots.argument_base, slots.argument_count, slots.selector))
            });
            assert_eq!(encoded, snapshot, "{instruction:?}");
        }
        assert!(
            seen_wide && seen_narrow,
            "a send of each form is among them"
        );
    }
}
