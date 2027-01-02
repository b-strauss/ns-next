//! The VM's idioms, written once in `ns-assembler`'s operations: what a
//! template, a stub and every later tier emit to touch a frame, call a
//! Rust leaf, poll or leave machine code, so that none of them reaches an
//! encoder and none can drift from another (`docs/design/execution.md`,
//! "The foundation and the one extension point"). Which machine register
//! plays which role is decided here, per ABI ("Fixed registers and the
//! calling convention").

use ns_assembler::aarch64::{
    D0, D1, D2, D3, D4, D5, D6, D7, D8, D9, D10, D11, D12, D13, D14, D15, D16, D17, D18, D19, D20,
    D21, D22, D23, D24, D25, D26, D27, D28, D29, D30, D31, SP, X0, X1, X2, X3, X4, X5, X6, X7, X8,
    X9, X15, X19, X20, X21, X22, X23, X24, X25, X26, X27, X28, X29,
};
use ns_assembler::x64::{
    DIVIDEND, R8, R9, R10, R11, R12, R13, R14, R15, RAX, RBP, RBX, RCX, RDI, RDX, REMAINDER, RSI,
    RSP, SHIFT_COUNT, XMM0, XMM1, XMM2, XMM3, XMM4, XMM5, XMM6, XMM7, XMM8, XMM9, XMM10, XMM11,
    XMM12, XMM13, XMM14, XMM15,
};
use ns_assembler::{
    Aarch64, Assembled, Assembler, AssemblyError, BranchForm, BranchKind, Condition, Encoder,
    FloatRegister, Label, LabelReference, Memory, Operation, Register, Rewritable, Width, X64,
};

use super::FrameLayout;
use super::integer_operations::{IntegerRowOperation, SmallIntegerOperation};
use super::leaves::Leaf;
use super::site_places::{self, SitePlace, SitePlaceKind};
use super::stubs::{BlockWord, ExitKind, SavedRegisters};
use crate::bytecode::IntegerOperation;
use crate::heap::machine_words::{LEAF_OPERAND_COUNT, MachineWord, MachineWords};
use crate::interpreter::FeedbackBase;
use crate::jit::optimizing::description::FrameSlot;
use crate::trace_events::{Annotation, Architecture};
use crate::types::BuiltinClass;

/// How far a display's depth is shifted to be its entry's byte offset:
/// an entry is one word (`mixin::Display::primary`).
const DISPLAY_ENTRY_SHIFT: u8 = 3;

/// The bytes of one display entry.
const DISPLAY_ENTRY_BYTES: i32 = 1 << DISPLAY_ENTRY_SHIFT;

/// The mask that strips `Heap::CLAUSES_VERIFIED` from the kind word an
/// initializer is handed, every other bit kept: an immediate a 32-bit
/// operand sign-extends to the whole word.
const CLAUSES_KEPT_MASK: i32 = !1;
const _: () = assert!(crate::heap::Heap::CLAUSES_VERIFIED == 1);

/// The platform calling convention the stubs and leaf calls cross.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Abi {
    /// Microsoft's x64 convention.
    Windows64,
    /// The System V AMD64 convention of Linux and macOS.
    SystemV,
    /// The Arm 64-bit procedure call standard, AAPCS64, of Linux and of
    /// Apple's platforms, which differ in nothing the JIT relies on: the
    /// encoder never names `x18`, the register Apple reserves.
    Aapcs64,
}

/// `length` bytes that stop the program wherever execution enters them:
/// what a compaction of the code zone writes over the room a moved or
/// freed body left (`jit::zone`), so that an address into it something
/// failed to remap traps at once rather than running stale code, as Cog
/// fills its freed method zone with stop instructions (`stopsFromto`).
pub(crate) fn stop_bytes(abi: Abi, length: usize) -> Vec<u8> {
    let mut code = Vec::with_capacity(length);
    abi.encoding().fill_with_stops(length, &mut code);
    code
}

/// Where each load of the site cells' address in `code` ends
/// (`BlockWord::Cells`), into whichever register: found by its bytes among
/// the code's `operations` (`Assembled::operation_starts`), for a debug
/// build's check of the places that follow one (`site_places::check`).
#[cfg(debug_assertions)]
pub(crate) fn loads_of_the_cells(abi: Abi, code: &[u8], operations: &[u32]) -> Vec<u32> {
    let cells = Memory {
        base: Roles::of_abi(abi).context,
        displacement: BlockWord::Cells.displacement(),
    };
    let loads: Vec<Vec<u8>> = abi
        .registers_of_values()
        .0
        .into_iter()
        .map(|number| {
            encoded(abi, |assembler| {
                assembler.load(Width::Word64, Register(number), cells);
            })
        })
        .collect();
    let length = u32::try_from(loads[0].len()).expect("internal: a load is a few bytes");
    operations_matching(&loads, code, operations)
        .into_iter()
        .map(|operation| operations[operation] + length)
        .collect()
}

/// The bytes of what `emit` emits.
#[cfg(debug_assertions)]
pub(crate) fn encoded(abi: Abi, emit: impl FnOnce(&mut Assembler<Encoding>)) -> Vec<u8> {
    let mut assembler = Assembler::with_encoder(abi.encoding());
    emit(&mut assembler);
    match assembler.finish() {
        Ok(assembled) => assembled.bytes,
        Err(error) => panic!("internal: straight-line code did not assemble: {error:?}"),
    }
}

/// The operations of `code`, by their index in `operations`, where each
/// starts (`Assembled::operation_starts`), that begin with one of
/// `patterns`, all of one length. Only the starts are tried, so that no
/// operand -- a program's constant is one -- is taken for an operation.
/// The bytes are compared with every pattern only where they hold those the
/// patterns all share, so the search is one pass over the operations.
#[cfg(debug_assertions)]
pub(crate) fn operations_matching(
    patterns: &[Vec<u8>],
    code: &[u8],
    operations: &[u32],
) -> Vec<usize> {
    let Some(first) = patterns.first() else {
        return Vec::new();
    };
    debug_assert!(patterns.iter().all(|pattern| pattern.len() == first.len()));
    let shared: Vec<usize> = (0..first.len())
        .filter(|index| {
            patterns
                .iter()
                .all(|pattern| pattern[*index] == first[*index])
        })
        .collect();
    let begins_with_one = |start: u32| {
        let start = start as usize;
        code.get(start..start + first.len()).is_some_and(|window| {
            shared.iter().all(|index| window[*index] == first[*index])
                && patterns.iter().any(|pattern| pattern == window)
        })
    };
    operations
        .iter()
        .enumerate()
        .filter(|(_, start)| begins_with_one(**start))
        .map(|(operation, _)| operation)
        .collect()
}

/// The encoder of an ABI's architecture, which the macro assembler
/// assembles through: one type over every encoder, so that the idioms,
/// the templates and the stubs are written once and the ABI alone decides
/// which machine code they become.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Encoding {
    X64(X64),
    Aarch64(Aarch64),
}

impl Encoder for Encoding {
    fn encode(&self, operation: Operation, code: &mut Vec<u8>) {
        match self {
            Encoding::X64(encoder) => encoder.encode(operation, code),
            Encoding::Aarch64(encoder) => encoder.encode(operation, code),
        }
    }

    fn encode_branch(
        &self,
        kind: BranchKind,
        form: BranchForm,
        distance: i64,
        code: &mut Vec<u8>,
    ) -> bool {
        match self {
            Encoding::X64(encoder) => encoder.encode_branch(kind, form, distance, code),
            Encoding::Aarch64(encoder) => encoder.encode_branch(kind, form, distance, code),
        }
    }

    fn encode_label_reference(
        &self,
        reference: LabelReference,
        distance: i64,
        code: &mut Vec<u8>,
    ) -> bool {
        match self {
            Encoding::X64(encoder) => encoder.encode_label_reference(reference, distance, code),
            Encoding::Aarch64(encoder) => encoder.encode_label_reference(reference, distance, code),
        }
    }

    fn fill_with_stops(&self, length: usize, code: &mut Vec<u8>) {
        match self {
            Encoding::X64(encoder) => encoder.fill_with_stops(length, code),
            Encoding::Aarch64(encoder) => encoder.fill_with_stops(length, code),
        }
    }

    fn stack_slot_bytes(&self) -> i32 {
        match self {
            Encoding::X64(encoder) => encoder.stack_slot_bytes(),
            Encoding::Aarch64(encoder) => encoder.stack_slot_bytes(),
        }
    }

    fn rewritable_value(&self, rewritable: Rewritable, code: &[u8]) -> Option<u32> {
        match self {
            Encoding::X64(encoder) => encoder.rewritable_value(rewritable, code),
            Encoding::Aarch64(encoder) => encoder.rewritable_value(rewritable, code),
        }
    }

    fn rewrite(&self, rewritable: Rewritable, code: &mut [u8], value: u32) -> bool {
        match self {
            Encoding::X64(encoder) => encoder.rewrite(rewritable, code, value),
            Encoding::Aarch64(encoder) => encoder.rewrite(rewritable, code, value),
        }
    }

    fn instruction_alignment(&self) -> u32 {
        match self {
            Encoding::X64(encoder) => encoder.instruction_alignment(),
            Encoding::Aarch64(encoder) => encoder.instruction_alignment(),
        }
    }
}

impl Abi {
    /// The convention of the platform this build runs on.
    pub(crate) const fn host() -> Abi {
        if cfg!(target_arch = "aarch64") {
            Abi::Aapcs64
        } else if cfg!(windows) {
            Abi::Windows64
        } else {
            Abi::SystemV
        }
    }

    /// The architecture of this convention, as a listing names it.
    pub(crate) fn architecture(self) -> Architecture {
        match self {
            Abi::Windows64 | Abi::SystemV => Architecture::X64,
            Abi::Aapcs64 => Architecture::Aarch64,
        }
    }

    /// The encoder of this convention's architecture.
    pub(crate) fn encoding(self) -> Encoding {
        match self {
            Abi::Windows64 | Abi::SystemV => Encoding::X64(X64),
            Abi::Aapcs64 => Encoding::Aarch64(Aarch64),
        }
    }

    /// The bytes a return address, or a pushed register, takes on the
    /// native stack under this convention: its encoder's stack slot
    /// (`Encoder::stack_slot_bytes`), as a constant, since the room an
    /// entry into machine code checks for is one (`jit::NATIVE_STACK_NEED`).
    pub(crate) const fn stack_slot_bytes(self) -> i32 {
        match self {
            Abi::Windows64 | Abi::SystemV => 8,
            Abi::Aapcs64 => 16,
        }
    }

    /// The registers a callee of this convention preserves, in the order
    /// the entry stub pushes them. Under AAPCS64 `x29`, the frame pointer,
    /// is among them though no role takes it: Apple requires it to address
    /// a valid frame record at all times, so machine code never writes it
    /// and the save is only the convention's due.
    pub(crate) fn callee_saved(self) -> &'static [Register] {
        match self {
            Abi::Windows64 => &[RBX, RBP, RDI, RSI, R12, R13, R14, R15],
            Abi::SystemV => &[RBX, RBP, R12, R13, R14, R15],
            Abi::Aapcs64 => &[X19, X20, X21, X22, X23, X24, X25, X26, X27, X28, X29],
        }
    }

    /// The numbers of the general-purpose and of the float registers
    /// machine code may hold a value in: every one but the native stack
    /// pointer and, on AArch64, those the encoder keeps for itself, `x16`
    /// to `x18` and `x30`.
    pub(super) fn registers_of_values(self) -> (Vec<u8>, std::ops::Range<u8>) {
        match self {
            Abi::Windows64 | Abi::SystemV => {
                let every = RAX.0..=R15.0;
                (every.filter(|number| *number != RSP.0).collect(), {
                    XMM0.0..XMM15.0 + 1
                })
            }
            Abi::Aapcs64 => ((X0.0..=X15.0).chain(X19.0..=X29.0).collect(), {
                D0.0..D31.0 + 1
            }),
        }
    }

    /// Whether the architecture's calls push their return address below the
    /// stack pointer, so that machine code's stack pointer stands on the
    /// activation stack and a call writes the address into the callee's
    /// frame (`MacroAssembler::stand_at_call`); elsewhere a call leaves it
    /// in a register, which the callee keeps there itself, and the stack
    /// pointer stays on the thread's stack.
    pub(crate) fn calls_push(self) -> bool {
        match self {
            Abi::Windows64 | Abi::SystemV => true,
            Abi::Aapcs64 => false,
        }
    }

    /// The register a function of this convention takes its first
    /// argument in.
    pub(crate) fn first_argument(self) -> Register {
        match self {
            Abi::Windows64 => RCX,
            Abi::SystemV => RDI,
            Abi::Aapcs64 => X0,
        }
    }
}

/// The roles machine registers play while a body runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Roles {
    /// The absolute address of the frame's register 0.
    pub(crate) frame: Register,
    /// The entry block's address.
    pub(crate) context: Register,
    /// The object space's base address.
    pub(crate) object_space: Register,
    /// The idioms' own scratch register, which no template keeps a value
    /// in across an idiom.
    pub(crate) idiom_scratch: Register,
    /// Where a leaf call leaves the leaf's answer.
    pub(crate) leaf_result: Register,
    /// The registers templates, stubs and prologues may use freely; none
    /// survives a leaf call or an exit, and none holds an operand
    /// (`takes_operand`).
    pub(crate) scratch: &'static [Register],
    /// The scratch register a division divides and leaves its quotient
    /// in, where the encoder fixes it (`Assembler::divide_signed`).
    pub(crate) dividend: Register,
    /// The scratch register a division leaves its remainder in.
    pub(crate) remainder: Register,
    /// The scratch register a shift by a register takes its count in,
    /// where the encoder fixes it (`Assembler::shift_left_by_register`):
    /// neither the division's dividend nor its remainder.
    pub(crate) shift_count: Register,
    /// The registers a send's argument placement holds the moved values
    /// in, every source loaded before any slot is stored; the first is
    /// also the one a placement made move after move goes through. None
    /// is `callee_receiver` or `callee_class`, which hold the send's
    /// receiver, and a `super` send's S, across the placement, nor one an
    /// operand may lie in (`takes_operand`), which a refused call leaves as
    /// it was.
    pub(crate) placement: [Register; 6],
    /// A send's cells' address (`BlockWord::Cells`), from its load before
    /// the guard's compare to the load of the cell's entry, across
    /// `load_guard`, `load_class`, `load_lexical_class` and
    /// `walk_superclasses`; then its site's own cell's address, which a
    /// hit enters the callee with and a miss the polymorphic stub; in the
    /// stubs the block cell or the global row they read -- a row's
    /// address moved on its hit, so that its chain start word lies where a
    /// cell's does -- and 0 after the miss leaf. A private or `super` slot
    /// accessor's stub reads the recorded guard there, and the leaf stub hands
    /// it to its leaf, which runs a slot accessor straight from the site's
    /// entry when it is a site's cell. The refusing stub and the closure
    /// stubs, which refuse the call of a callee without machine code, hand it
    /// over in `BlockWord::RefusedCell`, and the callee pushed is the one the
    /// entry beside it names (`interpreted_calls::call`).
    ///
    /// So whatever jumps to one of these stubs leaves here the address of the
    /// cell or the row whose entry decided this very send, or 0 where none did:
    /// another address calls another callee.
    pub(crate) send_cells: Register,
    /// The guard a send compares with its cell's: the receiver's, or a
    /// class object's application word; kept into the stubs, which compare
    /// it with a block's cells, and in the megamorphic stub the dispatch
    /// id it keys the global cache with.
    pub(crate) send_guard: Register,
    /// A lexical send's cell's chain start, then the cell's level, which
    /// `walk_superclasses` counts down.
    pub(crate) send_level: Register,
    /// On a send's miss, its key past the guard, which the stubs are
    /// entered with: the selector's index above the rule's two-bit tag,
    /// the tag of `inline_cache::rule_word`; in the megamorphic stub the
    /// selector alone, once the tag is split off. The stubs' hit then
    /// counts the level down in it, as `send_level`.
    pub(crate) send_key: Register,
    /// The address a send calls: the polymorphic stub's on a miss, the
    /// cell's entry on a hit, from its load to the call; in the stubs the
    /// multiplier of the megamorphic stub's hash, then the entry it jumps
    /// to.
    pub(crate) send_entry: Register,
    /// The stubs' rule word, as a global row holds it
    /// (`inline_cache::rule_word`): the tag the stubs are entered with in
    /// `send_key`'s low two bits, and for a lexical rule N's dispatch id
    /// above it.
    pub(crate) lookup_rule: Register,
    /// The megamorphic stub's hash of its key, then the group it picks.
    pub(crate) lookup_hash: Register,
    /// An initializer invocation's walk of its cell
    /// (`compare_initializer_walk`): the level read again, the walk's
    /// address, and a word read off a class object. Free there: the
    /// invocation placed its arguments before, a hit's callee, its
    /// receiver and class are in registers no other role takes, and the
    /// last, `send_cells`, is read no more once the walk's address is
    /// computed from it. None is one an operand may lie in, which the leaf
    /// a miss calls reads after.
    pub(crate) initializer_walk: [Register; 3],
    /// In the getter stub, the field its entry names, from the entry to
    /// the field's load: entered after the send, whose level and key it
    /// shares a register with, is done with both.
    pub(crate) accessor_field: Register,
    /// The activation count (`MachineWord::DepthCount`) while a prologue,
    /// a return or the entry stub counts it.
    pub(crate) depth_count: Register,
    /// The end of the frame the prologue pushes: the address of the first
    /// word past it, the frame's extent below its register 0, which the
    /// ordinary stack's end bounds from below.
    pub(crate) frame_extent: Register,
    /// A further scratch register of a prologue, a return and a placement
    /// above the window.
    pub(crate) stack_end: Register,
    /// The dead register's word a debug build stores into the registers a
    /// frame does not read before it writes them.
    pub(crate) poison: Register,
    /// The return address a stub was called with, which it hands a leaf as
    /// its argument (`MacroAssembler::load_return_address`), or which a
    /// closure stub moves; free once either is done.
    pub(crate) return_address: Register,
    /// The stack pointer: the thread's, which the entry stub saves and the
    /// exit stub resets, and, where a call pushes (`Abi::calls_push`),
    /// machine code's own on the activation stack in between.
    pub(crate) stack_pointer: Register,
    /// The registers optimized code keeps its values in between two interrupt
    /// points (`jit::optimizing::allocate`), those a leaf call preserves first.
    /// Every one but the first two is a scratch register some role above takes,
    /// which is sound because a role is played only inside a frame node's
    /// template, and every frame node clobbers every allocatable register: what
    /// the code goes on with lies in a slot of the frame by then, and it reads
    /// it there after. So nothing optimized code emits between two frame nodes
    /// -- a simple node's code, a store, a reload, a phi's move -- may take one
    /// of them as a temporary: only `idiom_scratch`, `dividend`, `remainder`,
    /// `leaf_result` and the other registers no value is allocated to.
    /// `MacroAssembler::hold_values` lets a debug build refuse a temporary or a
    /// leaf call that breaks it.
    pub(crate) allocatable: &'static [Register],
    /// How many of `allocatable`'s first registers keep their values
    /// across a leaf call (`MacroAssembler::call_leaf`): those the
    /// convention has its callee preserve and the call passes no argument
    /// in. Windows64 preserves `rsi` and `rdi` and SystemV passes the
    /// shim's block and leaf index in them, so the count differs.
    pub(crate) survive_leaf_calls: usize,
    /// The floating-point registers a `Float` operation computes in
    /// (`jit::floats`): three every convention has its callee clobber, in
    /// which no floating-point value lives across a leaf call, an exit or
    /// a node boundary.
    pub(crate) float_scratch: [FloatRegister; 3],
    /// The floating-point registers optimized code may keep its `Float64`
    /// values in: every one but `float_scratch`, those the host convention
    /// has its callee preserve last, so that an allocator that takes a
    /// register a value must keep across a leaf call from the end finds
    /// one a leaf call preserves. Machine code may clobber every one of
    /// them, since the entry stub saves `host_preserved_floats` for the
    /// host (`r[vm.machine.host-float-registers-preserved]`).
    pub(crate) float_allocatable: &'static [FloatRegister],
    /// How many of `float_allocatable`'s last registers keep their values
    /// across a leaf call (`MacroAssembler::call_leaf`), a Rust function
    /// of the host convention: Win64's `xmm6` to `xmm15` and AAPCS64's
    /// `d8` to `d15`, the low halves that hold a double; System V
    /// preserves none.
    pub(crate) float_survive_leaf_calls: usize,
    /// The floating-point registers the host convention has its callee
    /// preserve, which the entry, call and closure call stubs save at
    /// their start and restore on every way out of machine code, so that
    /// machine code owes the host none of them.
    pub(crate) host_preserved_floats: &'static [FloatRegister],
    /// The registers a stub or a call is entered with, which the methods
    /// below name.
    entered_with: EnteredWith,
}

/// The registers the exit stub and a compiled call's callee are entered
/// with (`Roles::exit_program_counter` and its neighbours).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct EnteredWith {
    exit_program_counter: Register,
    exit_code_address: Register,
    callee_receiver: Register,
    callee_class: Register,
    callee_closure: Register,
    callee_counted: Register,
}

impl Roles {
    /// The roles under `abi`. They are the same under both x64
    /// conventions: the pinned roles sit in registers both have their
    /// callees preserve, so a leaf call keeps them, and the entry stub
    /// saves every general-purpose register either convention preserves,
    /// so a body may use the rest of them freely. Their float registers
    /// differ: Win64 has its callee preserve `xmm6` to `xmm15`, which the
    /// entry stub saves, and System V none, so a leaf call keeps a float
    /// only under Win64.
    ///
    /// Three registers play no role and are no scratch registers, `r13`,
    /// `rbp` and `r12`: preserved by both conventions and saved by the entry
    /// stub, they are the free registers a value survives a leaf call in.
    /// The baseline keeps no frame register in a machine register
    /// (`docs/design/execution.md`, "The register cache").
    ///
    /// Under AAPCS64 each role takes the register x64's does, one to one
    /// (`rax` `x0`, `rcx` `x1`, `rdx` `x2`, `rsi` `x3`, `rdi` `x4`, `r8`
    /// to `r10` `x5` to `x7`, `r11` `x9`, the pinned `rbx`, `r14` and `r15`
    /// the preserved `x19` to `x21`, and `r13`, `rbp` and `r12`'s place `x22`
    /// to `x24`), so that every register two roles share under x64 they share
    /// here, and no other. `x8` and `x25` to `x29` take no role; the encoder
    /// keeps `x16` to `x18` and `x30` for itself.
    pub(crate) fn of_abi(abi: Abi) -> Roles {
        // Every machine code a test builds takes its roles here, mostly
        // the host's convention's: code that differs by platform.
        crate::reach::record(crate::reach::Reach::Platform);
        match abi {
            Abi::Windows64 | Abi::SystemV => Roles {
                frame: RBX,
                context: R14,
                object_space: R15,
                idiom_scratch: R11,
                leaf_result: RAX,
                scratch: &[RAX, RCX, RDX, RSI, RDI, R8, R9, R10],
                dividend: DIVIDEND,
                remainder: REMAINDER,
                shift_count: SHIFT_COUNT,
                placement: [RAX, RDX, R8, R9, R10, RCX],
                send_cells: R8,
                send_guard: R9,
                send_level: R10,
                send_key: R10,
                send_entry: RCX,
                lookup_rule: RDX,
                lookup_hash: RAX,
                accessor_field: R10,
                initializer_walk: [RAX, RDX, R8],
                depth_count: RCX,
                frame_extent: RAX,
                stack_end: RDX,
                poison: RDX,
                return_address: RSI,
                stack_pointer: RSP,
                allocatable: &[R13, RBP, R12, RSI, RDI, R8, R9, R10],
                survive_leaf_calls: if abi == Abi::Windows64 { 5 } else { 3 },
                float_scratch: [XMM0, XMM1, XMM2],
                float_allocatable: &[
                    XMM3, XMM4, XMM5, XMM6, XMM7, XMM8, XMM9, XMM10, XMM11, XMM12, XMM13, XMM14,
                    XMM15,
                ],
                float_survive_leaf_calls: if abi == Abi::Windows64 { 10 } else { 0 },
                host_preserved_floats: if abi == Abi::Windows64 {
                    &[
                        XMM6, XMM7, XMM8, XMM9, XMM10, XMM11, XMM12, XMM13, XMM14, XMM15,
                    ]
                } else {
                    &[]
                },
                entered_with: EnteredWith {
                    exit_program_counter: RCX,
                    exit_code_address: RDX,
                    callee_receiver: RSI,
                    callee_class: RDI,
                    callee_closure: R9,
                    callee_counted: R10,
                },
            },
            Abi::Aapcs64 => Roles {
                frame: X19,
                context: X20,
                object_space: X21,
                idiom_scratch: X9,
                leaf_result: X0,
                scratch: &[X0, X1, X2, X3, X4, X5, X6, X7],
                dividend: X0,
                remainder: X2,
                shift_count: X1,
                placement: [X0, X2, X5, X6, X7, X1],
                send_cells: X5,
                send_guard: X6,
                send_level: X7,
                send_key: X7,
                send_entry: X1,
                lookup_rule: X2,
                lookup_hash: X0,
                accessor_field: X7,
                initializer_walk: [X0, X2, X5],
                depth_count: X1,
                frame_extent: X0,
                stack_end: X2,
                poison: X2,
                return_address: X3,
                stack_pointer: SP,
                allocatable: &[X22, X23, X24, X25, X26, X27, X28, X3, X4, X5, X6, X7, X8],
                survive_leaf_calls: 7,
                float_scratch: [D0, D1, D2],
                float_allocatable: &[
                    D3, D4, D5, D6, D7, D16, D17, D18, D19, D20, D21, D22, D23, D24, D25, D26, D27,
                    D28, D29, D30, D31, D8, D9, D10, D11, D12, D13, D14, D15,
                ],
                float_survive_leaf_calls: 8,
                host_preserved_floats: &[D8, D9, D10, D11, D12, D13, D14, D15],
                entered_with: EnteredWith {
                    exit_program_counter: X1,
                    exit_code_address: X2,
                    callee_receiver: X3,
                    callee_class: X4,
                    callee_closure: X6,
                    callee_counted: X7,
                },
            },
        }
    }

    /// The register the exit stub takes the exit's kind in: the stub's
    /// own answer, so it needs no move.
    pub(crate) fn exit_kind(self) -> Register {
        self.leaf_result
    }

    /// The register the exit stub takes the exit's program counter in.
    pub(crate) fn exit_program_counter(self) -> Register {
        self.entered_with.exit_program_counter
    }

    /// The register the exit stub takes an address inside the exiting code
    /// in, which names the body an exit leaves (`jit::materialize`).
    pub(crate) fn exit_code_address(self) -> Register {
        self.entered_with.exit_code_address
    }

    /// The register a compiled call hands its callee's receiver in, as the
    /// word its header place 0 stores. The call writes nothing into the
    /// callee's frame: the callee's machine entry stores it there once its
    /// checks have passed (`jit::sends::prologue`), so that a refused call
    /// leaves the sender's registers -- a source of the send among them --
    /// as they were. A scratch register everywhere else.
    pub(crate) fn callee_receiver(self) -> Register {
        self.entered_with.callee_receiver
    }

    /// The register a compiled call hands its callee's current class in,
    /// as the word its header place 1 stores, under `callee_receiver`'s
    /// rule. A scratch register everywhere else.
    pub(crate) fn callee_class(self) -> Register {
        self.entered_with.callee_class
    }

    /// The register a call of a block's body hands the closure in, which
    /// its prologue stores as the frame's operand (`jit::sends::prologue`):
    /// a closure stub's (`jit::targets`) or the closure call stub's, the
    /// only ways into a block's prologue. A scratch register everywhere
    /// else -- the send's guard while a send compares it -- since no cell
    /// names a block's body.
    pub(crate) fn callee_closure(self) -> Register {
        self.entered_with.callee_closure
    }

    /// The register a call of a block's body hands 1 in when the block's
    /// activation counts against the depth limit and 0 when the control
    /// flow exempts it, which its prologue writes into the frame's flags
    /// word, under `callee_closure`'s rule.
    pub(crate) fn callee_counted(self) -> Register {
        self.entered_with.callee_counted
    }

    /// The register a body's dispatching entry hands the shared
    /// dispatching stub the address of the body's dispatching rows in
    /// (`targets::assemble_dispatching_stub`): the send's guard, which the
    /// cell's compare is done with once the call is made.
    pub(crate) fn dispatching_rows(self) -> Register {
        self.send_guard
    }

    /// The register a body's dispatching entry hands the shared
    /// dispatching stub the body's machine entry in, where the stub goes
    /// on when no row matches: the send's key, which only a miss reads.
    pub(crate) fn dispatching_baseline(self) -> Register {
        self.send_key
    }

    /// What a prologue reads after its checks, of what the call handed it
    /// and of what it counted: the machine words' address it stores the
    /// count through, the depth count it is about to store, the receiver,
    /// the current class, and a block's closure and `counted` word. None is
    /// pinned, so the stack's growth from a prologue
    /// (`MacroAssembler::grow_stack_if`) keeps them in the entry block
    /// across its leaf call.
    pub(crate) fn call_handover(self) -> [Register; 6] {
        [
            self.idiom_scratch,
            self.depth_count,
            self.callee_receiver(),
            self.callee_class(),
            self.callee_closure(),
            self.callee_counted(),
        ]
    }

    /// The registers optimized code computes a `SmallInteger` fast path in
    /// (`MacroAssembler::small_integer_operation`): the four that no value
    /// is allocated to and no pinned role takes -- the division's two, the
    /// shift's count, the one scratch register besides them that is not
    /// allocatable, and the idioms' own -- so that the operands, which stay
    /// in their allocated registers for the fallback, are copied in and
    /// nothing a value is held in is written before the fast path is sure
    /// to apply.
    pub(crate) fn integer_temporaries(self) -> IntegerRegisters {
        debug_assert!(
            self.scratch.contains(&self.shift_count)
                && !self.allocatable.contains(&self.shift_count)
                && self.shift_count != self.dividend
                && self.shift_count != self.remainder,
            "internal: the shift's count is a scratch register no value is allocated to"
        );
        IntegerRegisters {
            left: self.dividend,
            right: self.shift_count,
            remainder: self.remainder,
            first_spare: self.idiom_scratch,
            second_spare: self.remainder,
        }
    }

    /// The scratch registers a template of `jit::baseline` computes in, by
    /// role: the division's two first, then three more.
    pub(crate) fn template_registers(self) -> [Register; 5] {
        let mut others = self
            .scratch
            .iter()
            .copied()
            .filter(|register| *register != self.dividend && *register != self.remainder);
        let mut next = || {
            others
                .next()
                .expect("internal: the roles leave a template three scratch registers")
        };
        [self.dividend, self.remainder, next(), next(), next()]
    }

    /// Whether an operand may lie in `register` (`Operand::Register`): one a
    /// value is allocated to that a leaf call preserves, since a template may
    /// read an operand past its leaf's call, and that plays no role. A template
    /// that declines, and a call its callee refuses, runs its instruction again
    /// with the operands where they lay, and by then the template, the stubs
    /// the call went through and the callee's prologue have written whatever
    /// they compute in and hand on. Each role but the pinned ones, the idioms'
    /// scratch and a leaf's result takes one of `scratch`, so a role added
    /// there takes its register from the operands.
    pub(crate) fn takes_operand(self, register: Register) -> bool {
        self.allocatable[..self.survive_leaf_calls].contains(&register)
            && !self.scratch.contains(&register)
    }

    /// The registers under `abi` that play no role and are no scratch
    /// registers (`of`): preserved by the convention and saved by the
    /// entry stub, the free registers a value survives a leaf call in,
    /// which the tests that run machine code hold to that.
    #[cfg(test)]
    pub(crate) fn free_survivors(abi: Abi) -> [Register; 3] {
        match abi {
            Abi::Windows64 | Abi::SystemV => [R13, RBP, R12],
            Abi::Aapcs64 => [X22, X23, X24],
        }
    }
}

/// An index into the leaf table `CodeZone::enter` is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LeafIndex(pub(crate) u32);

/// Where a spend of a body's optimization budget stands
/// (`MacroAssembler::spend_budget`): which leaf its run-out calls, so that
/// the leaf knows whether the frame stands at a loop's head, where a
/// switch into an optimized copy could follow
/// (`jit::budget_spent`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Spend {
    /// The prologue's spend of the body's length, where the frame stands
    /// at no backward jump (`sends`).
    Entry,
    /// A backward jump's spend of the loop's length, before the jump's
    /// poll, at the loop's head.
    BackJump,
}

/// What an address inside the code being emitted -- one it hands a leaf or
/// an exit, or a call's return address -- is recorded with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Site {
    /// Nothing: baseline code's, whose addresses name the body alone, and
    /// optimized code's where no frame is yet or any more.
    Unrecorded,
    /// Optimized code between its interrupt points, which hands over no
    /// address: one would leave a frame nobody could read
    /// (`optimizing::description`), so the compile fails there.
    Undescribed,
    /// The interrupt point of this number, by which whoever is handed the
    /// address finds the scopes the frame stands for.
    Point(u32),
}

/// An argument of a leaf call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeafArgument {
    /// The word a register holds.
    Register(Register),
    /// A constant word.
    Immediate(u64),
    /// A word of the entry block: what differs from one entry to the
    /// next, as the running activation does.
    Block(BlockWord),
    /// An address inside the code making the call, which names its body
    /// to the leaf (`JitState::body_at`) without the code holding an
    /// absolute address.
    CodeAddress,
    /// The address of the body's data word at this index
    /// (`MacroAssembler::take_body_words`).
    BodyWord(usize),
    /// Nothing: an argument the leaf does not read. Its place keeps what it
    /// held, which costs no instruction.
    Unread,
}

/// Where a value an instruction reads, or the place its result goes to,
/// lies: what a template takes instead of the number of an interpreter's
/// register, so that the same template serves baseline code, whose values
/// lie in the frame's registers, and optimized code, which may hold a value
/// elsewhere (`docs/design/execution.md`, "A template's operands").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Operand {
    /// A word of the physical frame.
    Slot(FrameSlot),
    /// A machine register, one of those `Roles::takes_operand` names. No
    /// template writes one but as its result, so that an exit past a
    /// decline finds the value where the point's description says it is.
    Register(Register),
    /// Nowhere: the word the value is, made where the template reads it. No
    /// result's place.
    Constant(u64),
}

/// The operands of the instruction a template lowers: the values it reads,
/// in the order the template states, and where its result goes, which the
/// template writes only after its last decline or exit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Operands<'operands> {
    pub(crate) reads: &'operands [Operand],
    pub(crate) result: Option<Operand>,
}

impl Operands<'_> {
    /// The operands read, as many as the template takes.
    pub(crate) fn read<const COUNT: usize>(&self) -> [Operand; COUNT] {
        self.reads
            .try_into()
            .expect("internal: a template is handed the operands it takes")
    }

    /// Where the result goes, of an instruction that has one.
    pub(crate) fn destination(&self) -> Operand {
        self.result
            .expect("internal: a template with a result is handed its place")
    }
}

/// A word a template hands an instruction's leaf in the machine words,
/// beside the operand the call's own argument carries
/// (`MacroAssembler::hand_leaf_operand`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HandedOperand {
    /// The word a register holds.
    Register(Register),
    /// The level the frame was entered at, loaded through `through`.
    EnteredLevel { word: Memory, through: Register },
}

/// The call of an instruction's leaf: its arguments, the operand among
/// them, and the further operands handed over before it
/// (`MacroAssembler::hand_leaf_operand`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct InstructionLeaf {
    pub(crate) leaf: LeafIndex,
    pub(crate) arguments: [LeafArgument; 3],
    pub(crate) handed: [Option<HandedOperand>; LEAF_OPERAND_COUNT],
}

/// Where the answer of an instruction's leaf goes
/// (`MacroAssembler::call_instruction_leaf_out_of_line`), for a leaf that
/// answers a word or `Word::NO_VALUE_BITS` where it refuses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeafAnswer {
    /// Into a register, from which the straight line goes on.
    Register(Register),
    /// Into the frame's recorded own-slot guard.
    RecordedGuard(Memory),
}

/// Where a frame keeps what its own-slot instructions compare the receiver
/// with and address its slots by (`MacroAssembler::own_slot_words`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct OwnSlotWords {
    /// The guard of the receiver last found to have the level's slots.
    pub(crate) guard: Memory,
    /// The application the frame was entered at.
    pub(crate) entered_level: Memory,
}

/// The size of an object `bump_allocate` places.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ObjectSize {
    /// An object of this many words after its header, a constant: the
    /// block is the header, those words and, when the header cannot hold
    /// the count, an overflow word before it (`Heap::machine_block`).
    Constant(usize),
    /// The bytes of the block, its header included, in a register, for an
    /// object whose header holds its count -- fewer than 255 words after
    /// it -- and that lies below the large-object threshold: what the
    /// caller has checked before.
    Register(Register),
}

/// What an operand of a `Float` operation may be (`MacroAssembler::load_float`):
/// a `SmallFloat64` or a boxed `Float` always, a `SmallInteger` where the
/// operation takes one -- a `Float` receiver's argument of an arithmetic,
/// as `tower::arithmetic_double` takes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FloatOperand {
    Float,
    FloatOrSmallInteger,
}

pub(crate) use crate::jit::optimizing::snapshot::KnownLevel;

/// The word no value is (`Word::NO_VALUE_BITS`), as an immediate operand.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the word is a tag over a payload of 0, asserted below"
)]
pub(crate) const NO_VALUE_IMMEDIATE: i32 = crate::heap::Word::NO_VALUE_BITS as i32;

const _: () = assert!(crate::heap::Word::NO_VALUE_BITS < 8);

/// The mirror leaf's answer for a row that declined
/// (`Word::ROW_DECLINED_BITS`), as an immediate operand.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the word is a tag over a payload of 2, asserted below"
)]
pub(crate) const ROW_DECLINED_IMMEDIATE: i32 = crate::heap::Word::ROW_DECLINED_BITS as i32;

const _: () = assert!(crate::heap::Word::ROW_DECLINED_BITS < 32);

/// Code placed after the body's last instruction, out of the straight
/// line: the paths a check takes only when it fails.
#[derive(Clone, Copy, Debug)]
enum ColdPath {
    Exit {
        label: Label,
        kind: ExitKind,
        program_counter: u32,
    },
    /// A leaf's call (`call_leaf_out_of_line`), its answer moved into
    /// `result`, then back into the straight line at `rejoin`.
    LeafCall {
        label: Label,
        leaf: LeafIndex,
        arguments: [LeafArgument; 3],
        result: Register,
        rejoin: Label,
    },
    /// A leaf's call (`call_leaf_out_of_line_or_exit`), then back into the
    /// straight line at `rejoin` when it answered 0, and the exit `kind`
    /// at `program_counter` otherwise: one that re-executes the
    /// instruction there, or the budget's run-out (`spend_budget`).
    CheckedLeafCall {
        label: Label,
        call: InstructionLeaf,
        kind: ExitKind,
        program_counter: u32,
        rejoin: Label,
    },
    /// The call of an instruction's leaf that answers a word
    /// (`call_instruction_leaf_out_of_line`), its further operands handed
    /// over first, then back into the straight line at `rejoin` with the
    /// answer where `answer` says; the exit that re-executes the
    /// instruction at `program_counter` when the leaf refused.
    InstructionLeafCall {
        label: Label,
        call: InstructionLeaf,
        answer: LeafAnswer,
        program_counter: u32,
        rejoin: Label,
    },
    /// The call of a leaf that decides a callee
    /// (`call_deciding_leaf_out_of_line`), handed `operands` besides, then
    /// back into the straight line at `rejoin` with the callee it decided
    /// (`load_decided_callee`); the exit that re-executes the instruction
    /// at `program_counter` when it decided none.
    DecidingLeafCall {
        label: Label,
        leaf: LeafIndex,
        operands: [Operand; LEAF_OPERAND_COUNT],
        program_counter: u32,
        rejoin: Label,
    },
    /// The store of the receiver of an initializer that runs no code
    /// (`answer_callee_receiver_out_of_line`), then back into the straight
    /// line at `rejoin`.
    CalleeReceiverAnswer {
        label: Label,
        destination: Operand,
        stands_at_extent: bool,
        rejoin: Label,
    },
    /// A prologue's growth of the activation stack (`grow_stack_if`): the
    /// call's handover kept in the entry block across the growth leaf's
    /// call, then back into the straight line at `rejoin` when it made the
    /// room, and the exit `kind` otherwise.
    StackGrowth {
        label: Label,
        leaf: LeafIndex,
        extent: Register,
        kind: ExitKind,
        rejoin: Label,
    },
    #[cfg(debug_assertions)]
    /// `register` is the physical frame's (`load_frame_slot`).
    DeadRegister {
        label: Label,
        register: u16,
        program_counter: u32,
    },
}

/// The words of its frame optimized code fills after each call, by the point,
/// and the count its code keeps of them, `None` until the code is emitted
/// (`MacroAssembler::set_unlisted_words`).
#[cfg(test)]
pub(crate) type UnlistedWords = (Vec<Vec<u16>>, Option<&'static std::sync::atomic::AtomicU64>);

/// The assembler of one piece of machine code, speaking in the VM's idioms.
///
/// A template reaches the frame's registers, the entry block, a leaf, the
/// poll and an exit only through the idioms below, never by emitting their
/// operations again through `assembler()`, which is for what no idiom
/// covers: an idiom is the one place its layout, its debug check and its
/// calling sequence are decided, so a copy would drift from it.
pub(crate) struct MacroAssembler {
    assembler: Assembler<Encoding>,
    roles: Roles,
    abi: Abi,
    /// The instruction the code being emitted lowers, at which a debug
    /// build's refusal of a dead register exits.
    #[cfg(debug_assertions)]
    program_counter: u32,
    cold_paths: Vec<ColdPath>,
    /// Whether a poll takes its exit unconditionally, as under
    /// `NS_NEXT_STRESS_EXIT_LOOPS`: a safepoint is always requested.
    exit_at_every_poll: bool,
    /// Whether optimized code gives no poll an entry, for a test
    /// (`set_refuse_poll_entries`).
    #[cfg(test)]
    refuse_poll_entries: bool,
    /// For each interrupt point of optimized code, the words of the frame its
    /// description leaves out, which a test fills after the point's call
    /// (`set_unlisted_words`); `None` where none asks.
    #[cfg(test)]
    unlisted_words: Option<UnlistedWords>,
    /// Whether optimized code counts its interrupt points down to a
    /// forced exit (`count_down_to_deoptimize`), as under
    /// `NS_NEXT_STRESS_FORCE_DEOPTS` -- and under
    /// `NS_NEXT_STRESS_DISCARD_OPTIMIZED`, whose forced exit leaves for the
    /// safepoint that runs its round.
    deoptimize_by_countdown: bool,
    /// Whether optimized code's push entry is an interrupt point of the
    /// countdown too (`count_down_at_entry`), as under
    /// `NS_NEXT_STRESS_FORCE_DEOPTS` and `NS_NEXT_STRESS_DISCARD_OPTIMIZED`.
    count_down_at_entry: bool,
    /// Whether a back edge counts itself (`count_back_edge`).
    count_back_edges: bool,
    /// The body's data words, which `finish` places after its code, and
    /// the label they start at (`take_body_words`).
    body_words: usize,
    body_words_label: Option<Label>,
    /// The allocatable registers optimized code holds values in where the
    /// code being emitted runs (`hold_values`), which a debug build
    /// refuses as a temporary and across a leaf call that clobbers them.
    #[cfg(debug_assertions)]
    values_held: Vec<Register>,
    /// The float registers optimized code holds `Float64`s in where the
    /// code being emitted runs (`hold_values`), which a debug build
    /// refuses across a leaf call that clobbers them.
    #[cfg(debug_assertions)]
    floats_held: Vec<FloatRegister>,
    /// For each cold path, by its index, the registers and float registers
    /// values were held in where the straight line branches off to it,
    /// which its code is checked against when `finish` emits it after the
    /// straight line.
    #[cfg(debug_assertions)]
    cold_path_holds: Vec<(Vec<Register>, Vec<FloatRegister>)>,
    /// What the code being emitted records its addresses with (`Site`):
    /// every address inside the code it hands a leaf or an exit, and every
    /// return address of its calls.
    site: Site,
    /// Each address recorded so (`site`): a label bound at it, and its
    /// point.
    site_addresses: Vec<(Label, u32)>,
    /// Each place emitted that names a feedback site (`load_site_cell`,
    /// `move_feedback_base`): a label bound where its instructions start.
    site_places: Vec<(Label, SitePlaceKind)>,
    /// For each cold path, by its index, the site it was queued in, which
    /// `finish` emits it in.
    cold_path_sites: Vec<Site>,
    /// How far the frame of the code being emitted reaches, and where its
    /// raw area begins (`set_frame_layout`).
    frame_layout: FrameLayout,
    /// Whether the code is a stub's, whose caller's return address lies
    /// where the call left it (`begin_called_stub`).
    is_called_stub: bool,
    /// Whether the code stands on the thread's stack until it ends
    /// (`leave_the_activation_stack`).
    has_left_the_activation_stack: bool,
    /// Where register 0 of the scope whose instructions are lowered is
    /// numbered in the frame (`set_scope_offset`): 0 but in an inlined scope
    /// of optimized code.
    scope_offset: u16,
    /// Where that scope keeps its guard and its entered level, if not where the
    /// interpreter's frame has them (`set_scope`).
    scope_own_slots: Option<(u16, u16)>,
    /// The `SmallInteger` tag tests emitted, which the optimizing
    /// compiler's tests count to see a known operand's left out.
    #[cfg(test)]
    small_integer_tag_tests: usize,
    /// What each call or jump out of the code reaches, at a label bound
    /// where its instruction starts (`annotate`), and where code out of
    /// the straight line starts (`mark_out_of_line`): what a listing of
    /// the code shows (`docs/design/developer-tool.md`, decision 4).
    /// `None` unless a listing is printed, so that a compile nothing
    /// prints records nothing; a label emits no byte either way.
    annotations: Option<Annotations>,
}

/// A count of a frame's registers as the `i32` a displacement is computed
/// in: a frame is as long as the registers its scopes number in 16 bits, and
/// a raw area's words, come to.
pub(crate) fn register_count(count: u32) -> i32 {
    i32::try_from(count).expect("internal: a frame's registers are far fewer")
}

/// The annotations a macro assembler records (`MacroAssembler::annotate`).
#[derive(Default)]
struct Annotations {
    calls: Vec<(Label, Annotation)>,
    out_of_line: Vec<Label>,
}

/// A macro assembler's code laid out (`MacroAssembler::finish_annotated`):
/// the code, every address recorded with its site, the offset past its
/// last instruction, and, when it was annotating, its annotations and the
/// starts of its code out of the straight line as offsets from its start,
/// ascending.
pub(crate) struct Finished {
    pub(crate) assembled: Assembled,
    pub(crate) sites: Vec<(Label, u32)>,
    /// Every place of the code that names a feedback site, ascending, which
    /// a slide of the sites rewrites.
    pub(crate) site_places: Vec<SitePlace>,
    /// Where the instructions end: the alignment of the data words, which
    /// no instruction is, starts there, so that a listing decodes no
    /// padding as code.
    pub(crate) instructions_end: u32,
    pub(crate) annotations: Vec<(u32, Annotation)>,
    pub(crate) out_of_line: Vec<u32>,
}

/// The alignment of a body's data words, a cache line's, which they share
/// with no instruction: a store into a line the processor is executing
/// from costs it a self-modifying-code clear on x64, and a refill of a
/// word is such a store (Intel SDM Vol. 3A, 11.6 Self-Modifying Code).
pub(crate) const BODY_WORDS_ALIGNMENT: u32 = 64;

/// The most elements an `Array` machine code allocates inline of a size
/// known only at run time may have (`MacroAssembler::allocate_nil_array`):
/// one whose header holds its count -- its elements and its class word,
/// below the overflow mark -- so that its block has no overflow word and
/// lies below the large-object threshold, as `ObjectSize::Register`
/// requires.
pub(crate) const MAX_INLINE_ARRAY_ELEMENTS: usize = crate::heap::Heap::MAX_INLINE_ARRAY_ELEMENTS;

/// The most field words a `String` machine code concatenates inline may
/// have (`MacroAssembler::concatenate_strings`), as many as the largest
/// `Array` allocated inline has elements, for the same reason: 2,024 byte
/// units or 506 wide ones.
pub(crate) const MAX_INLINE_STRING_WORDS: usize = MAX_INLINE_ARRAY_ELEMENTS;

impl MacroAssembler {
    pub(crate) fn new(abi: Abi) -> MacroAssembler {
        MacroAssembler {
            assembler: Assembler::with_encoder(abi.encoding()),
            roles: Roles::of_abi(abi),
            abi,
            #[cfg(debug_assertions)]
            program_counter: 0,
            cold_paths: Vec::new(),
            exit_at_every_poll: crate::stress::StressMode::ExitLoops.is_on_in_environment(),
            #[cfg(test)]
            refuse_poll_entries: false,
            #[cfg(test)]
            unlisted_words: None,
            deoptimize_by_countdown: false,
            count_down_at_entry: false,
            count_back_edges: false,
            body_words: 0,
            body_words_label: None,
            #[cfg(debug_assertions)]
            values_held: Vec::new(),
            #[cfg(debug_assertions)]
            floats_held: Vec::new(),
            #[cfg(debug_assertions)]
            cold_path_holds: Vec::new(),
            site: Site::Unrecorded,
            site_addresses: Vec::new(),
            site_places: Vec::new(),
            cold_path_sites: Vec::new(),
            frame_layout: FrameLayout::default(),
            is_called_stub: false,
            has_left_the_activation_stack: false,
            scope_offset: 0,
            scope_own_slots: None,
            #[cfg(test)]
            small_integer_tag_tests: 0,
            annotations: None,
        }
    }

    /// Makes the code emitted from now on record its annotations
    /// (`annotate`, `mark_out_of_line`) or not, for a listing of it.
    pub(crate) fn set_annotating(&mut self, annotating: bool) {
        self.annotations = annotating.then(Annotations::default);
    }

    /// Whether the code records its annotations (`set_annotating`).
    pub(crate) fn is_annotating(&self) -> bool {
        self.annotations.is_some()
    }

    /// Records that the instruction emitted next calls or jumps where
    /// `annotation` says, when annotating; nothing otherwise.
    pub(crate) fn annotate(&mut self, annotation: Annotation) {
        if let Some(annotations) = self.annotations.as_mut() {
            let label = self.assembler.label();
            self.assembler.bind(label);
            annotations.calls.push((label, annotation));
        }
    }

    /// Records that code out of the straight line starts here -- the
    /// paths a failed check takes, a backward jump's tail, a dispatching
    /// entry -- when annotating; nothing otherwise.
    pub(crate) fn mark_out_of_line(&mut self) {
        if let Some(annotations) = self.annotations.as_mut() {
            let label = self.assembler.label();
            self.assembler.bind(label);
            annotations.out_of_line.push(label);
        }
    }

    /// Says what the code emitted next records its addresses with
    /// (`finish_with_sites`).
    pub(crate) fn set_site(&mut self, site: Site) {
        self.site = site;
    }

    /// The interrupt point an address of the code being emitted belongs
    /// to; `None` for code that records none.
    fn point_of_address(&self) -> Option<u32> {
        match self.site {
            Site::Unrecorded => None,
            Site::Undescribed => {
                panic!("internal: optimized code hands over an address no point describes")
            }
            Site::Point(point) => Some(point),
        }
    }

    /// Records the address the code has reached, if it belongs to a site.
    fn record_site_address(&mut self) {
        if let Some(point) = self.point_of_address() {
            let label = self.assembler.label();
            self.assembler.bind(label);
            self.site_addresses.push((label, point));
        }
    }

    /// `target :=` the address of the next instruction, recorded with the
    /// site the code belongs to.
    fn load_code_address(&mut self, target: Register) {
        self.assembler.load_code_address(target);
        self.record_site_address();
    }

    /// Numbers the registers of the instructions lowered next from `offset`
    /// of the frame on, as those of an inlined scope of optimized code, whose
    /// every operand and result is found by its number in the frame
    /// (`docs/design/execution.md`, "Inlining"). Emits nothing: the frame
    /// register stands at the frame's own register 0 throughout.
    pub(crate) fn set_scope_offset(&mut self, offset: u16) {
        self.scope_offset = offset;
        self.scope_own_slots = None;
    }

    /// `set_scope_offset` for a scope that keeps the guard and the entered
    /// level its own-slot instructions read in the words `own_slots` of the
    /// frame, if it has any (`optimizing::graph::ScopeWords`).
    pub(crate) fn set_scope(&mut self, offset: u16, own_slots: Option<(u16, u16)>) {
        self.scope_offset = offset;
        self.scope_own_slots = own_slots;
    }

    /// The number in the frame of the register `register` of the scope whose
    /// instructions are lowered (`set_scope_offset`).
    pub(crate) fn frame_operand_slot(&self, register: u16) -> FrameSlot {
        let Some(physical) = register.checked_add(self.scope_offset) else {
            unreachable!("internal: a scope's registers are numbered in its frame's");
        };
        FrameSlot(physical)
    }

    /// The physical frame's register `physical`.
    fn physical_slot(&self, physical: u16) -> Memory {
        Memory {
            base: self.roles.frame,
            displacement: register_displacement(i32::from(physical)),
        }
    }

    /// `load_frame_register` of the physical frame's register `physical`.
    pub(crate) fn load_physical_register(&mut self, target: Register, physical: u16) {
        let slot = self.physical_slot(physical);
        self.load_frame_slot(target, slot, physical);
    }

    /// `target :=` `operand`: a slot's word, refused in a debug build when
    /// it is a dead register's, as `load_frame_register` refuses it, or a
    /// register's. The operand's register is kept. Clobbers the flags and
    /// the idiom scratch register.
    pub(crate) fn load_operand(&mut self, target: Register, operand: Operand) {
        match operand {
            Operand::Slot(slot) => self.load_physical_register(target, slot.0),
            Operand::Register(register) => {
                self.check_operand_register(register);
                self.assembler.move_register(target, register);
            }
            Operand::Constant(word) => self.load_immediate_word(target, word),
        }
    }

    /// The register `operand` is in: its own, or `through`, into which a slot's
    /// word or a constant is loaded (`load_operand`). For a template that keeps
    /// the register as it is, since the operand's own must outlast every
    /// decline (`Operand::Register`).
    pub(crate) fn operand_in_register(&mut self, operand: Operand, through: Register) -> Register {
        match operand {
            Operand::Slot(_) | Operand::Constant(_) => {
                self.load_operand(through, operand);
                through
            }
            Operand::Register(register) => {
                self.check_operand_register(register);
                register
            }
        }
    }

    /// `operand :=` `source`: an instruction's result into its place, after
    /// the template's last decline or exit. Keeps the flags.
    pub(crate) fn store_operand(&mut self, operand: Operand, source: Register) {
        match operand {
            Operand::Slot(slot) => self.store_physical_register(slot.0, source),
            Operand::Register(register) => {
                self.check_operand_register(register);
                self.assembler.move_register(register, source);
            }
            Operand::Constant(_) => unreachable!("internal: a constant is no result's place"),
        }
    }

    /// `operand :=` `nil`, as `store_operand` stores a register's word.
    pub(crate) fn store_nil(&mut self, operand: Operand) {
        match operand {
            Operand::Slot(slot) => {
                let slot = self.physical_slot(slot.0);
                self.assembler
                    .store_immediate32(slot, crate::heap::Heap::machine_layout().nil_word);
            }
            Operand::Register(register) => {
                self.check_operand_register(register);
                self.assembler
                    .move_immediate(register, crate::heap::Immediate::NIL.bits());
            }
            Operand::Constant(_) => unreachable!("internal: a constant is no result's place"),
        }
    }

    /// `target :=` the address of the physical frame's word `slot`: what a
    /// leaf that reads consecutive operands is handed. Clobbers the flags.
    pub(crate) fn load_slot_address(&mut self, target: Register, slot: FrameSlot) {
        let slot = self.physical_slot(slot.0);
        self.assembler.move_register(target, slot.base);
        self.assembler.add_immediate(target, slot.displacement);
    }

    fn check_operand_register(&self, register: Register) {
        debug_assert!(
            self.roles.takes_operand(register),
            "internal: {register:?} is no register an operand may lie in"
        );
    }

    /// `store_frame_register` into the physical frame's register
    /// `physical`. Keeps the flags.
    pub(crate) fn store_physical_register(&mut self, physical: u16, source: Register) {
        #[cfg(test)]
        frame_stores::record(physical);
        let slot = self.physical_slot(physical);
        self.assembler.store(Width::Word64, slot, source);
    }

    /// `load_physical_register` of the interpreter's frame a loop's head is
    /// entered from, whose words the run loop copied past the room the frame
    /// has (`jit::switched_into_optimized`).
    pub(crate) fn load_entering_register(&mut self, target: Register, register: u16) {
        let slot = self.entering_slot(register);
        self.load_frame_slot(target, slot, register);
    }

    /// `load_entering_register` of a word that is no value: a guard or a level
    /// (`optimizing::metadata::head_scope_words`). Keeps the flags and every
    /// scratch register.
    pub(crate) fn load_entering_word(&mut self, target: Register, register: u16) {
        let slot = self.entering_slot(register);
        self.assembler.load(Width::Word64, target, slot);
    }

    fn entering_slot(&self, register: u16) -> Memory {
        let copied = register_count(self.frame_layout.room()) + i32::from(register);
        Memory {
            base: self.roles.frame,
            displacement: register_displacement(copied),
        }
    }

    /// `target :=` the frame word of the physical frame's register
    /// `physical`, which is read while the idiom scratch register, which the check of
    /// `load_physical_register` computes in, holds the value a cycle of moves
    /// saved. Keeps the flags and every scratch register.
    pub(crate) fn load_physical_unchecked_word(&mut self, target: Register, physical: u16) {
        let slot = self.physical_slot(physical);
        self.assembler.load(Width::Word64, target, slot);
    }

    /// `target :=` the 64 bits of the frame word of the physical frame's
    /// register `physical`, unchanged: a tagged word on its way into another
    /// where no general register is free for it. The word is never a dead
    /// register's: the allocation's replay holds every move to reading a word
    /// that holds its value. Keeps the flags.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    pub(crate) fn load_physical_raw(&mut self, target: FloatRegister, physical: u16) {
        let slot = self.physical_slot(physical);
        self.assembler.load_float(target, slot);
    }

    /// The physical frame's word `physical :=` the 64 bits in `source`, as
    /// `load_physical_raw` read them. Keeps the flags.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    pub(crate) fn store_physical_raw(&mut self, physical: u16, source: FloatRegister) {
        let slot = self.physical_slot(physical);
        self.assembler.store_float(slot, source);
    }

    /// The physical frame's word `physical := word`, any word. Clobbers the
    /// idiom scratch register. Keeps the flags.
    pub(crate) fn store_physical_word(&mut self, physical: u16, word: u64) {
        if let Ok(word) = i32::try_from(word) {
            return self.store_physical_immediate(physical, word);
        }
        let scratch = self.roles.idiom_scratch;
        self.assembler.move_immediate(scratch, word);
        self.store_physical_register(physical, scratch);
    }

    /// `target :=` the physical frame's header word `physical`, which is
    /// never dead. Keeps the flags.
    pub(crate) fn load_physical_header(&mut self, target: Register, physical: u16) {
        let slot = self.physical_slot(physical);
        self.assembler.load(Width::Word64, target, slot);
    }

    /// The physical frame's word `physical := word`, a word that fits a
    /// sign-extended 32-bit immediate. Keeps the flags.
    pub(crate) fn store_physical_immediate(&mut self, physical: u16, word: i32) {
        #[cfg(test)]
        frame_stores::record(physical);
        let slot = self.physical_slot(physical);
        self.assembler.store_immediate32(slot, word);
    }

    /// Adds `delta` to the depth count (`MachineWord::DepthCount`): what a
    /// real send `delta` inlined scopes deep adds before its call and takes
    /// off after it, so that the callee's push counts the activations an
    /// exit would materialize there (`docs/design/execution.md`,
    /// "Safepoints and the depth limit"). Clobbers the flags and the idiom
    /// scratch register.
    pub(crate) fn adjust_depth_count(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        let machine_words = self.roles.idiom_scratch;
        self.load_machine_words(machine_words);
        self.assembler.subtract_from_memory(
            MacroAssembler::machine_word(machine_words, MachineWord::DepthCount),
            -delta,
        );
    }

    /// How many `SmallInteger` tag tests the code emitted so far holds.
    #[cfg(test)]
    pub(crate) fn small_integer_tag_tests(&self) -> usize {
        self.small_integer_tag_tests
    }

    /// Queues `cold_path` for `finish`, with the registers values are
    /// held in here, where the straight line branches off to it.
    fn push_cold_path(&mut self, cold_path: ColdPath) {
        #[cfg(debug_assertions)]
        self.cold_path_holds
            .push((self.values_held.clone(), self.floats_held.clone()));
        self.cold_path_sites.push(self.site);
        self.cold_paths.push(cold_path);
    }

    /// Records that optimized code holds values in `registers`, all of them
    /// `Roles::allocatable`, and `Float64`s in `floats`, all of them
    /// `Roles::float_allocatable`, where the code emitted next runs, until the
    /// next `hold_values`; the baseline holds none, and a frame node's template
    /// is emitted after `hold_values(&[], &[])`, since every value the code
    /// goes on with lies in the frame by then. A cold path queued meanwhile
    /// keeps the set held where it was queued. Only a debug build keeps it, to
    /// refuse what would clobber one of them -- and only at the entry points
    /// that check it: `temporary`, `call_leaf`, and the out-of-line leaf calls
    /// (`call_leaf_out_of_line`, `call_leaf_out_of_line_or_exit`), whose result
    /// register is taken as a temporary. An idiom that writes a register
    /// through `assembler()`, or a scratch register a template names through
    /// its roles, is not checked: every idiom optimized code emits between two
    /// frame nodes takes each register it writes, other than the one its own
    /// value is allocated to, through `temporary`.
    pub(crate) fn hold_values(&mut self, registers: &[Register], floats: &[FloatRegister]) {
        debug_assert!(
            registers
                .iter()
                .all(|register| self.roles.allocatable.contains(register))
                && floats
                    .iter()
                    .all(|register| self.roles.float_allocatable.contains(register)),
            "internal: values are held only in allocatable registers"
        );
        #[cfg(debug_assertions)]
        {
            self.values_held = registers.to_vec();
            self.floats_held = floats.to_vec();
        }
    }

    /// `register`, which the code about to be emitted writes as a
    /// temporary: every idiom optimized code emits between two frame
    /// nodes takes its temporaries through here, so that a debug build
    /// refuses one that holds a value (`Roles::allocatable`).
    pub(crate) fn temporary(&self, register: Register) -> Register {
        #[cfg(debug_assertions)]
        assert!(
            !self.values_held.contains(&register),
            "internal: {register:?} holds a value and cannot be a temporary"
        );
        register
    }

    /// Takes `count` more of the body's data words -- words the body reads
    /// between leaf calls and a leaf writes, kept with its code, so that
    /// they live and move with it -- and answers the index of the first.
    /// `finish` places them after the code, zeroed, on a cache line of
    /// their own (`BODY_WORDS_ALIGNMENT`), each reached relative to the
    /// instruction that reads it, so the code holds no absolute address.
    pub(crate) fn take_body_words(&mut self, count: usize) -> usize {
        if self.body_words_label.is_none() {
            self.body_words_label = Some(self.assembler.label());
        }
        let first = self.body_words;
        self.body_words += count;
        first
    }

    /// The label the body's data words start at, and word `index`'s byte
    /// offset from it.
    fn body_word(&self, index: usize) -> (Label, i32) {
        let Some(label) = self.body_words_label else {
            panic!("internal: a body word is read before any is taken");
        };
        assert!(
            index < self.body_words,
            "internal: body word {index} was never taken"
        );
        let displacement = i32::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(WORD_BYTES))
            .expect("internal: a body's data words lie within 2 GiB of their start");
        (label, displacement)
    }

    /// The label the body's data words start at, which `finish` binds, if
    /// any was taken.
    pub(crate) fn body_words_label(&self) -> Option<Label> {
        self.body_words_label
    }

    /// How many data words the body has taken.
    pub(crate) fn body_word_count(&self) -> usize {
        self.body_words
    }

    /// `target :=` the body's data word `index`. Keeps the flags.
    pub(crate) fn load_body_word(&mut self, target: Register, index: usize) {
        let (label, displacement) = self.body_word(index);
        self.assembler.load_labelled(target, label, displacement);
    }

    /// Makes `count_back_edge` emit its count (`true`) or nothing, so that
    /// code compiled while nobody counts pays nothing for the count.
    pub(crate) fn set_count_back_edges(&mut self, count_back_edges: bool) {
        self.count_back_edges = count_back_edges;
    }

    /// Makes every poll emitted from now on exit at once (`true`) or only
    /// on a requested safepoint, whatever `NS_NEXT_STRESS_EXIT_LOOPS` says.
    #[cfg(test)]
    pub(crate) fn set_exit_at_every_poll(&mut self, exit_at_every_poll: bool) {
        self.exit_at_every_poll = exit_at_every_poll;
    }

    /// Makes optimized code compiled from now on give no poll an entry
    /// (`true`), so that a test reaches the exit a poll without one takes.
    #[cfg(test)]
    pub(crate) fn set_refuse_poll_entries(&mut self, refuse: bool) {
        self.refuse_poll_entries = refuse;
    }

    /// Makes optimized code fill, after each call, the words of its
    /// frame that the call's description leaves out -- `words`, by the
    /// point -- with a word no reader of them can take for its own: what
    /// code goes on to read there, a collection under the call would have
    /// left stale. The code counts each word it fills.
    #[cfg(test)]
    pub(crate) fn set_unlisted_words(&mut self, words: Option<UnlistedWords>) {
        self.unlisted_words = words;
    }

    /// Whether `set_unlisted_words` asked for the words to be filled.
    #[cfg(test)]
    pub(crate) fn fills_unlisted_words(&self) -> bool {
        self.unlisted_words.is_some()
    }

    /// Fills the words `set_unlisted_words` gave the call just returned
    /// from, once the frame register is the sender's again. The word is
    /// `true`, an object the collector may trace and no class, closure or
    /// frame object.
    #[cfg(test)]
    pub(crate) fn fill_unlisted_words(&mut self) {
        let Site::Point(point) = self.site else {
            return;
        };
        let Some((words, Some(count))) = &self.unlisted_words else {
            return;
        };
        let count = count.as_ptr().expose_provenance() as u64;
        let words = words.get(point as usize).cloned().unwrap_or_default();
        let filler = i32::try_from(crate::heap::Immediate::boolean(true).bits())
            .expect("internal: a Boolean is a small word");
        for word in words {
            self.store_physical_immediate(word, filler);
            let base = self.roles.idiom_scratch;
            self.assembler.move_immediate(base, count);
            let count = Memory {
                base,
                displacement: 0,
            };
            self.assembler.subtract_from_memory(count, -1);
        }
    }

    /// Whether `set_refuse_poll_entries` asked for no poll entries.
    #[cfg(test)]
    pub(crate) fn refuses_poll_entries(&self) -> bool {
        self.refuse_poll_entries
    }

    /// Makes every interrupt point of the optimized code emitted from now
    /// on count down to a forced exit (`true`), as under the stress mode
    /// `FORCE_DEOPTS`, or emits nothing for the count
    /// (`count_down_to_deoptimize`).
    pub(crate) fn set_deoptimize_by_countdown(&mut self, deoptimize_by_countdown: bool) {
        self.deoptimize_by_countdown = deoptimize_by_countdown;
    }

    /// Makes the entry of the optimized code emitted from now on an
    /// interrupt point of the countdown (`true`), as under the stress modes
    /// `FORCE_DEOPTS` and `DISCARD_OPTIMIZED`, whose countdown would otherwise
    /// never move in a copy without a send or a loop -- one whose every callee
    /// is inlined -- or emits nothing there
    /// (`count_down_at_entry`). Effective only with the countdown on
    /// (`set_deoptimize_by_countdown`).
    pub(crate) fn set_count_down_at_entry(&mut self, count_down_at_entry: bool) {
        self.count_down_at_entry = count_down_at_entry;
    }

    pub(crate) fn roles(&self) -> Roles {
        self.roles
    }

    /// The abstract operations, for what no idiom covers.
    pub(crate) fn assembler(&mut self) -> &mut Assembler<Encoding> {
        &mut self.assembler
    }

    /// Says which instruction the code emitted next lowers, so that an
    /// idiom's own exit -- a debug build's refusal of a dead register --
    /// resumes the interpreter there.
    pub(crate) fn set_program_counter(&mut self, program_counter: u32) {
        #[cfg(debug_assertions)]
        {
            self.program_counter = program_counter;
        }
        #[cfg(not(debug_assertions))]
        let _ = program_counter;
    }

    /// `target :=` the word of row `row` of the literal table
    /// (`heap/literal_rows.rs`), found from the entry block's
    /// `BlockWord::LiteralRows` and the row's offset, never an address the
    /// code holds; a jump to `empty` when the row is not filled, its word
    /// 0, which no value is. Clobbers the flags.
    pub(crate) fn load_literal_row(&mut self, target: Register, row: u32, empty: Label) {
        let rows = self.block_word(BlockWord::LiteralRows);
        let displacement = i32::try_from(u64::from(row) * 8)
            .expect("internal: the literal table's rows lie within a displacement");
        let assembler = &mut self.assembler;
        assembler.load(Width::Word64, target, rows);
        assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement,
            },
        );
        assembler.compare_immediate(target, 0);
        assembler.jump_if(Condition::Equal, empty);
    }

    /// The address of `word` of the entry block.
    pub(crate) fn block_word(&self, word: BlockWord) -> Memory {
        Memory {
            base: self.roles.context,
            displacement: word.displacement(),
        }
    }

    /// Tells apart, where the frame register stands at a compiled frame's
    /// register 0, the frame the stub that made the entry called from
    /// every frame machine code pushed: jumps to `above` when the frame
    /// lies above the entry's, and to `entered_at_push` when it is the
    /// entry stub's -- the run loop's entry frame, whose header its push
    /// wrote -- and falls through for a call stub's callee, a frame its
    /// prologue pushed. It compares the address of the frame's register 0
    /// with the one every stub that makes an entry gave the frame register,
    /// the block's `StackOrigin` less its `RegisterBase` in words: the
    /// register 0 of a frame machine code pushed lies past its caller's
    /// receiver (`FrameLayout::callee_register`), so no other frame of the
    /// stretch has the entry's (`materialize::entry_registers` reads the
    /// same words). The one test of which frame began the stretch,
    /// shared by the exit stub (`stubs::assemble_exit_stub`) and a lean
    /// body's transfer (`closures::transfer_to_twin`), so that the two
    /// cannot drift. Clobbers the flags and `scratch`.
    pub(crate) fn branch_on_stretch_entry(
        &mut self,
        scratch: Register,
        above: Label,
        entered_at_push: Label,
    ) {
        let register_base = self.block_word(BlockWord::RegisterBase);
        let stack_origin = self.block_word(BlockWord::StackOrigin);
        let entered_by_call = self.block_word(BlockWord::EnteredByCall);
        let frame = self.roles.frame;
        let assembler = &mut self.assembler;
        // The stack grows down: a frame's address and its distance from
        // the origin add up to the origin for the entry's alone.
        assembler.load(Width::Word64, scratch, register_base);
        assembler.shift_left(scratch, WORD_SHIFT);
        assembler.add(scratch, frame);
        assembler.compare_memory(scratch, stack_origin);
        assembler.jump_if(Condition::NotEqual, above);
        assembler.load(Width::Word64, scratch, entered_by_call);
        assembler.compare_immediate(scratch, 0);
        assembler.jump_if(Condition::Equal, entered_at_push);
    }

    /// Says how the frame of the body whose code is emitted is laid out,
    /// before its prologue.
    pub(crate) fn set_frame_layout(&mut self, layout: FrameLayout) {
        self.frame_layout = layout;
    }

    /// How the frame of the body whose code is emitted is laid out.
    pub(crate) fn frame_layout(&self) -> FrameLayout {
        self.frame_layout
    }

    /// Puts the stack pointer of an architecture whose calls push at the
    /// frame's extent: at its last word, so that nothing pushed or written below the stack pointer --
    /// a call's return address, what the operating system writes there at
    /// a fault or a signal -- touches the frame. Where a body's code
    /// begins, and after every call, which moved it. Keeps the flags.
    pub(crate) fn stand_at_extent(&mut self) {
        self.stand_after(register_count(self.frame_layout.extent));
    }

    /// Puts the stack pointer of an architecture whose calls push where a
    /// call of the callee whose register 0 the frame register stands at
    /// pushes its return address into the word it belongs in, the first
    /// after the callee's `argument_count` arguments
    /// (`frame_header::RETURN_ADDRESS`): at the last argument, which with
    /// every word the caller still needs lies above it. Keeps the flags.
    pub(crate) fn stand_at_call(&mut self, argument_count: u16) {
        self.stand_after(i32::from(argument_count));
    }

    /// Puts the stack pointer of an architecture whose calls push at the last
    /// of `count` words from the frame register's on. Keeps the flags.
    pub(crate) fn stand_after(&mut self, count: i32) {
        if self.abi.calls_push() {
            let last = Memory {
                base: self.roles.frame,
                displacement: register_displacement(count - 1),
            };
            self.assembler.load_address(self.roles.stack_pointer, last);
        }
    }

    /// Begins a stub a call reaches, which writes no frame of its own: the
    /// return address stays where the call left it, and a leaf's call, which
    /// takes the link register an architecture has, puts it back there
    /// (`call_leaf`), so that the stub returns, refuses the call or goes on
    /// in the callee as though it had been called itself.
    pub(crate) fn begin_called_stub(&mut self) {
        self.is_called_stub = true;
    }

    /// `target :=` the return address a stub was called with
    /// (`begin_called_stub`), or a prologue before it keeps its own.
    pub(crate) fn load_return_address(&mut self, target: Register) {
        self.assembler.load_return_address(target);
    }

    /// Makes the frame of a call that reached a body, once nothing refuses
    /// it any more and before anything is written past its arguments: its
    /// return address in the word it belongs in, past its `argument_count`
    /// arguments, and the stack pointer of an architecture whose calls push
    /// at the frame's extent. Where a call pushes, the address lies in its
    /// word already, unless the call was laid `on_other_slots`, on more
    /// arguments than the body takes: an initializer the decision passed on
    /// to from a level that takes some. It is then moved, and `nil` written
    /// over the word it lay in, which nothing of the frame is in yet: one of
    /// its header's or of its registers', or one past its extent, where the
    /// frame is shorter than the arguments it was called with. Clobbers
    /// `scratch`; keeps the flags.
    pub(crate) fn begin_frame(
        &mut self,
        argument_count: u16,
        on_other_slots: bool,
        scratch: Register,
    ) {
        let place = self.physical_slot(argument_count);
        if self.abi.calls_push() {
            if on_other_slots {
                self.assembler.load_return_address(scratch);
                self.forget_pushed_return_address();
            }
            self.stand_at_extent();
            if on_other_slots {
                self.assembler.store(Width::Word64, place, scratch);
            }
        } else {
            self.assembler.enter_called(place);
        }
    }

    /// Moves the return address a stub was called with, and the stack
    /// pointer of an architecture whose calls push with it, into the word at
    /// `place`, for a stub that lays the frame it goes on in otherwise than
    /// the call did; the word it lay in holds `nil`. Elsewhere it lies in no
    /// frame yet, and nothing moves. Keeps `place` and the flags; clobbers
    /// `scratch`.
    pub(crate) fn move_return_address(&mut self, place: Register, scratch: Register) {
        if self.abi.calls_push() {
            self.assembler.load_return_address(scratch);
            self.forget_pushed_return_address();
            self.assembler
                .move_register(self.roles.stack_pointer, place);
            let place = self.host_return_address();
            self.assembler.store(Width::Word64, place, scratch);
        }
    }

    /// `nil` over the return address a call pushed, the stack pointer still
    /// at it: an address of machine code lies in no word of a frame but the
    /// one for it (`r[vm.machine.no-return-address-at-safepoint]`).
    fn forget_pushed_return_address(&mut self) {
        let nil = i32::try_from(crate::heap::Immediate::NIL.bits())
            .expect("internal: nil is a small word");
        let place = self.host_return_address();
        self.assembler.store_immediate32(place, nil);
    }

    /// Takes the return address of the frame out of its word, past its
    /// `argument_count` arguments, to where a `return_` finds it: the stack
    /// pointer of an architecture whose calls push goes to it, so that every
    /// word of the frame the return still needs is read before. Keeps the
    /// flags.
    pub(crate) fn restore_return_address(&mut self, argument_count: u16) {
        let place = self.physical_slot(argument_count);
        self.assembler.restore_return_address(place);
    }

    /// The word the return address of a function machine code is entered
    /// at from Rust is kept in, on an architecture whose call leaves it in
    /// a register: on top of the thread's stack, where any other's call
    /// pushes it.
    fn host_return_address(&self) -> Memory {
        Memory {
            base: self.roles.stack_pointer,
            displacement: 0,
        }
    }

    /// The first act of a stub Rust calls: its return address on the
    /// thread's stack.
    pub(crate) fn enter_from_rust(&mut self) {
        if !self.abi.calls_push() {
            self.assembler.add_stack(-self.abi.stack_slot_bytes());
            let place = self.host_return_address();
            self.assembler.enter_called(place);
        }
    }

    /// The last act of a stub Rust called, the stack pointer where
    /// `enter_from_rust` left it.
    pub(crate) fn return_to_rust(&mut self) {
        if !self.abi.calls_push() {
            let place = self.host_return_address();
            self.assembler.restore_return_address(place);
            self.assembler.add_stack(self.abi.stack_slot_bytes());
        }
        self.assembler.return_();
    }

    /// Fixes where on the thread's stack every leaf call until the entry's
    /// end lays its arguments, right below the entry stub's frame and
    /// aligned as the host convention wants it (`BlockWord::LeafFrame`):
    /// once an entry, since no entry of this thread nests in another
    /// (`r[vm.machine.leaf-contract]`). Where no call pushes, the stack
    /// pointer goes there for the whole entry. Clobbers the flags and the
    /// idiom scratch register.
    pub(crate) fn fix_leaf_frame(&mut self) {
        let (stack_pointer, scratch) = (self.roles.stack_pointer, self.roles.idiom_scratch);
        let leaf_frame = self.block_word(BlockWord::LeafFrame);
        let frame_bytes = LeafCallLayout::of_abi(self.abi).frame_bytes;
        self.assembler.move_register(scratch, stack_pointer);
        self.assembler.and_immediate(scratch, -16);
        self.assembler.add_immediate(scratch, -frame_bytes);
        self.assembler.store(Width::Word64, leaf_frame, scratch);
        if !self.abi.calls_push() {
            self.assembler.move_register(stack_pointer, scratch);
        }
    }

    /// Takes a refused call's return address (`ExitKind::PushRefused`) into
    /// the entry block for the exit's walk, and, where the call pushed it
    /// into the caller's window, `nil` into the word that held it, so that
    /// no word of a frame goes on holding an address of machine code
    /// (`r[vm.machine.no-return-address-at-safepoint]`): the one place that
    /// ends a refused call's address. Keeps every register but `scratch`.
    pub(crate) fn take_refused_return_address(&mut self, scratch: Register) {
        let refused = self.block_word(BlockWord::RefusedReturnAddress);
        self.assembler.load_return_address(scratch);
        self.assembler.store(Width::Word64, refused, scratch);
        self.end_the_call_for_the_return_predictor(scratch);
        if self.abi.calls_push() {
            self.forget_pushed_return_address();
        }
    }

    /// Returns to the next operation instead of to the caller of the call that
    /// reached the code, which nothing returns from any more, the stack pointer
    /// where it stood. The processor predicts where a return goes by the calls
    /// it saw; one that no return ends leaves every later return, all those of
    /// the Rust functions the run loop called machine code through, a place
    /// off, each mispredicted. This one is, and they are not.
    fn end_the_call_for_the_return_predictor(&mut self, scratch: Register) {
        // Where a return takes its address from: the word the call pushed, or
        // the cursor of a walk that has not begun.
        let place = if self.abi.calls_push() {
            self.host_return_address()
        } else {
            self.block_word(BlockWord::WalkCursor)
        };
        let next = self.assembler.label();
        self.assembler.load_label_address(scratch, next, 0);
        self.assembler.store(Width::Word64, place, scratch);
        self.assembler.restore_return_address(place);
        self.assembler.return_();
        self.assembler.bind(next);
        if self.abi.calls_push() {
            self.assembler.add_stack(-self.abi.stack_slot_bytes());
        }
    }

    /// Saves the float registers the host convention has its callee
    /// preserve (`Roles::host_preserved_floats`) in room it reserves on the
    /// native stack, right below the registers `Abi::callee_saved` an entry
    /// stub has just pushed: each register's preserved bits
    /// (`Assembler::store_preserved_float`), the room's base aligned to 16
    /// bytes. Nothing under System V. So machine code may clobber every
    /// float register (`r[vm.machine.host-float-registers-preserved]`).
    /// Keeps the flags.
    pub(crate) fn save_host_preserved_floats(&mut self) {
        let (each, reserved) = self.host_preserved_floats_room();
        if reserved == 0 {
            return;
        }
        self.assembler.add_stack(-reserved);
        let mut displacement = 0;
        for register in self.roles.host_preserved_floats {
            let slot = Memory {
                base: self.roles.stack_pointer,
                displacement,
            };
            self.assembler.store_preserved_float(slot, *register);
            displacement += each;
        }
    }

    /// Stores every register machine code may hold a value in into the
    /// entry block's word for it (`stubs::SavedRegisters`), whole, as it is
    /// where this stands: the exit stub's first act, before any leaf it
    /// calls clobbers one. The registers left out hold no value of the
    /// code's: the stack pointer, and those AArch64's encoder keeps
    /// for itself. Keeps the flags and every register.
    pub(crate) fn save_registers(&mut self) {
        let (registers, floats) = self.abi.registers_of_values();
        for number in registers {
            let word = self.saved_register(SavedRegisters::word_of(number));
            self.assembler.store(Width::Word64, word, Register(number));
        }
        for number in floats {
            let word = self.saved_register(SavedRegisters::word_of_float(number));
            self.assembler.store_float(word, FloatRegister(number));
        }
        // Which `load_registers` takes up again, and by which a debug build
        // holds it to the frame's extent (`jit::verify_stands_at_extent`).
        if self.abi.calls_push() {
            let stack_pointer = self.roles.stack_pointer;
            let word = self.saved_register(SavedRegisters::word_of(stack_pointer.0));
            self.assembler.store(Width::Word64, word, stack_pointer);
        }
    }

    /// Loads every register `save_registers` stored back, but for the
    /// context register, which holds the block's address already, and the
    /// idiom scratch register, which holds nothing at an exit; then the
    /// stack pointer of an architecture whose calls push, and, on any other,
    /// what a refused call left in the link register
    /// (`BlockWord::RefusedReturnAddress`), which is no value where no call
    /// was refused. Keeps the flags.
    pub(crate) fn load_registers(&mut self) {
        let (registers, floats) = self.abi.registers_of_values();
        for number in floats {
            let word = self.saved_register(SavedRegisters::word_of_float(number));
            self.assembler.load_float(FloatRegister(number), word);
        }
        let apart = [self.roles.context, self.roles.idiom_scratch];
        for number in registers {
            if !apart.contains(&Register(number)) {
                let word = self.saved_register(SavedRegisters::word_of(number));
                self.assembler.load(Width::Word64, Register(number), word);
            }
        }
        if self.abi.calls_push() {
            let stack_pointer = self.roles.stack_pointer;
            let word = self.saved_register(SavedRegisters::word_of(stack_pointer.0));
            self.assembler.load(Width::Word64, stack_pointer, word);
        } else {
            let refused = self.block_word(BlockWord::RefusedReturnAddress);
            self.assembler.restore_return_address(refused);
        }
    }

    fn saved_register(&self, word: usize) -> Memory {
        Memory {
            base: self.roles.context,
            displacement: i32::try_from(word * 8)
                .expect("internal: the entry block is smaller than a page"),
        }
    }

    /// Restores what `save_host_preserved_floats` saved and gives its room
    /// back, the stack pointer where the save left it: on the entry
    /// stubs' return and in the exit stub, once it reset the stack
    /// pointer to the saved one. Keeps the flags.
    pub(crate) fn restore_host_preserved_floats(&mut self) {
        let (each, reserved) = self.host_preserved_floats_room();
        if reserved == 0 {
            return;
        }
        let mut displacement = 0;
        for register in self.roles.host_preserved_floats {
            let slot = Memory {
                base: self.roles.stack_pointer,
                displacement,
            };
            self.assembler.load_preserved_float(*register, slot);
            displacement += each;
        }
        self.assembler.add_stack(reserved);
    }

    /// The bytes each host-preserved float register takes in the save's
    /// room -- the whole `xmm` register on x64, the `d` view on AArch64 --
    /// and the room's size, padded so that its base is 16-byte aligned:
    /// the stub's caller called it with the stack aligned to 16, and the
    /// return address and each register pushed since took a stack slot.
    fn host_preserved_floats_room(&self) -> (i32, i32) {
        /// The stack's alignment at a call under every convention the JIT
        /// crosses, and the room's.
        const STACK_ALIGNMENT: i32 = 16;
        let each = match self.abi {
            Abi::Windows64 | Abi::SystemV => 16,
            Abi::Aapcs64 => 8,
        };
        let count = self.roles.host_preserved_floats.len();
        let pushed = 1 + self.abi.callee_saved().len();
        let (Ok(count), Ok(pushed)) = (i32::try_from(count), i32::try_from(pushed)) else {
            unreachable!("internal: a convention preserves a few registers");
        };
        let saved = count * each;
        if saved == 0 {
            return (each, 0);
        }
        let misaligned = (pushed * self.abi.stack_slot_bytes()) % STACK_ALIGNMENT;
        let padding = (STACK_ALIGNMENT - (misaligned + saved) % STACK_ALIGNMENT) % STACK_ALIGNMENT;
        (each, saved + padding)
    }

    /// The address of the register `register` of the scope whose
    /// instructions are lowered (`set_scope_offset`).
    fn frame_slot(&self, register: u16) -> Memory {
        self.physical_slot(self.frame_operand_slot(register).0)
    }

    /// `target :=` the frame's register `register`. Clobbers the flags
    /// and the idiom scratch register in every build, though only a debug
    /// build uses them: there it refuses a dead register as the
    /// interpreter's read does (`heap.rs`'s `assert_live_register`), with
    /// an exit of its own at the current program counter. So a template
    /// never relies on the flags across it, in either build.
    pub(crate) fn load_frame_register(&mut self, target: Register, register: u16) {
        let slot = self.frame_slot(register);
        self.load_frame_slot(target, slot, self.frame_operand_slot(register).0);
    }

    /// `target :=` the frame word at `slot`, the physical frame's register
    /// `physical`, refused in a debug build as `load_frame_register`
    /// refuses a dead one. The refusal names the register by its number in
    /// the physical frame, from which the exit finds it in the scope it
    /// lies in (`jit::resumption_after_exit`): a template in an inlined
    /// scope names its register in the scope's frame, a simple node in the
    /// physical one, and the exit knows neither.
    fn load_frame_slot(&mut self, target: Register, slot: Memory, physical: u16) {
        debug_assert_ne!(
            target, self.roles.idiom_scratch,
            "the check of a dead register needs the idiom scratch register"
        );
        self.assembler.load(Width::Word64, target, slot);
        #[cfg(debug_assertions)]
        {
            let label = self.assembler.label();
            let scratch = self.roles.idiom_scratch;
            self.assembler
                .move_immediate(scratch, crate::heap::Word::DEAD_REGISTER_BITS);
            self.assembler.compare(target, scratch);
            self.assembler.jump_if(Condition::Equal, label);
            self.push_cold_path(ColdPath::DeadRegister {
                label,
                register: physical,
                program_counter: self.program_counter,
            });
        }
        #[cfg(not(debug_assertions))]
        let _ = physical;
    }

    /// `target :=` field `index` of the object `object` names, with no
    /// check: for a customized copy, whose receiver's application, verified
    /// at its entry, has the field (`Node::OwnSlotLoad`). `object` is kept
    /// unless it is `target`; clobbers the flags.
    pub(crate) fn load_field(&mut self, target: Register, object: Register, index: u32) {
        let displacement = i32::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(WORD_BYTES))
            .and_then(|offset| {
                offset.checked_add(crate::heap::Heap::machine_layout().fields_displacement)
            })
            .expect("internal: a fixed field's displacement fits a load's");
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(target, object);
        assembler.add(target, object_space);
        assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement,
            },
        );
    }

    /// Stores `value` into field `index` of the object `holder` names,
    /// through the write barrier (`store_with_barrier`), with no check:
    /// for optimized code's setter, whose receiver's application, which
    /// its type-case or its scope vouches for, has the field
    /// (`Node::FieldStore`). Clobbers what `store_with_barrier` does.
    pub(crate) fn store_field_with_barrier(
        &mut self,
        holder: Register,
        index: u32,
        value: Register,
        scratch: Register,
    ) {
        let displacement = i32::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(WORD_BYTES))
            .and_then(|offset| {
                offset.checked_add(crate::heap::Heap::machine_layout().fields_displacement)
            })
            .expect("internal: a fixed field's displacement fits a store's");
        self.store_with_barrier(holder, displacement, value, scratch);
    }

    /// The frame's register `register := source`. Keeps the flags.
    pub(crate) fn store_frame_register(&mut self, register: u16, source: Register) {
        self.store_physical_register(self.frame_operand_slot(register).0, source);
    }

    /// `target := word`. Keeps the flags.
    pub(crate) fn load_immediate_word(&mut self, target: Register, word: u64) {
        self.assembler.move_immediate(target, word);
    }

    /// `target := source`. Keeps the flags.
    pub(crate) fn move_register(&mut self, target: Register, source: Register) {
        self.assembler.move_register(target, source);
    }

    /// `register :=` the integer the `SmallInteger` in it holds, its tag
    /// shifted out.
    pub(crate) fn untag_small_integer(&mut self, register: Register) {
        self.assembler
            .shift_right_arithmetic(register, small_integer_tag_bits());
    }

    /// `register :=` the `SmallInteger` of an integer already shifted into
    /// place above its tag: the tag set.
    pub(crate) fn tag_small_integer(&mut self, register: Register) {
        self.assembler
            .or_immediate(register, small_integer_tag_word());
    }

    /// `decline`s with `Condition::Equal` unless `left` holds a
    /// `SmallInteger`, then likewise for `right`: `integer_into`'s decline
    /// of any other operand. Each decline is its own branch, so that a
    /// baseline body's backward one polls on its own way. An operand
    /// `known` to be a `SmallInteger` is not tested.
    pub(crate) fn test_small_integer_tags(
        &mut self,
        left: Register,
        right: Register,
        known: KnownSmallIntegers,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) {
        let tag = small_integer_tag_word();
        for (register, known) in [(left, known.left), (right, known.right)] {
            if known {
                continue;
            }
            self.assembler.test_immediate(register, tag);
            #[cfg(test)]
            {
                self.small_integer_tag_tests += 1;
            }
            decline(self, Condition::Equal);
        }
    }

    /// A `SmallInteger` operation on the words in `registers.left` and
    /// `registers.right` -- `IntegerBinary`'s fast path, `integer_into`'s,
    /// or a row's (`IntegerRowOperation`), whose unary `abs` reads no
    /// `right` -- answering the register the result is left in: every case
    /// it does not compute -- an operand that is no `SmallInteger`, an
    /// overflow, a zero divisor, a shift count the row's leaf takes another
    /// way -- calls `decline` with the condition under which the code
    /// branches away, before any register but `registers`' own is written.
    /// The baseline, the row stubs and optimized code all emit it, each
    /// with its own registers and its own way to decline, so they make the
    /// same choice of instructions. An operand `known` to be a
    /// `SmallInteger` is not tested. Clobbers the flags and every register
    /// of `registers`, the operands' included.
    pub(crate) fn small_integer_operation(
        &mut self,
        operation: SmallIntegerOperation,
        registers: IntegerRegisters,
        known: KnownSmallIntegers,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) -> Register {
        debug_assert!(
            distinct(&[
                registers.left,
                registers.right,
                registers.remainder,
                registers.first_spare
            ]) && distinct(&[
                registers.left,
                registers.right,
                registers.first_spare,
                registers.second_spare
            ]),
            "internal: a fast path's registers are distinct"
        );
        let operation = match operation {
            SmallIntegerOperation::Instruction(operation) => operation,
            SmallIntegerOperation::Row(operation) => {
                return self.small_integer_row_operation(operation, registers, known, decline);
            }
        };
        self.test_small_integer_tags(registers.left, registers.right, known, decline);
        let tag = small_integer_tag_word();
        let (left, right) = (registers.left, registers.right);
        match operation {
            // `(a << 3 | 1) + ((b << 3 | 1) - 1)` is `(a + b) << 3 | 1`,
            // and overflows exactly when `a + b` leaves 61 bits:
            // `Value::small_integer_sum`. The difference likewise.
            IntegerOperation::Add | IntegerOperation::Subtract => {
                let untagged = registers.first_spare;
                let assembler = &mut self.assembler;
                assembler.move_register(untagged, right);
                assembler.add_immediate(untagged, -tag);
                if operation == IntegerOperation::Add {
                    assembler.add(left, untagged);
                } else {
                    assembler.subtract(left, untagged);
                }
                decline(self, Condition::Overflow);
                left
            }
            // `a * (b << 3)` is `(a * b) << 3`, overflowing exactly when
            // `a * b` leaves 61 bits: `Value::small_integer_product`.
            IntegerOperation::Multiply => {
                let untagged = registers.first_spare;
                self.untag_small_integer(left);
                let assembler = &mut self.assembler;
                assembler.move_register(untagged, right);
                assembler.add_immediate(untagged, -tag);
                assembler.multiply_checked(left, untagged);
                decline(self, Condition::Overflow);
                self.tag_small_integer(left);
                left
            }
            IntegerOperation::FloorDivide => self.small_integer_floor_quotient(registers, decline),
            // Tagging keeps the order, so the words compare as the
            // integers do: `Value::small_integer_order`.
            IntegerOperation::Less => self.small_integer_compare(registers, Condition::Less),
            IntegerOperation::Greater => self.small_integer_compare(registers, Condition::Greater),
            IntegerOperation::LessOrEqual => {
                self.small_integer_compare(registers, Condition::LessOrEqual)
            }
            IntegerOperation::GreaterOrEqual => {
                self.small_integer_compare(registers, Condition::GreaterOrEqual)
            }
            IntegerOperation::Equal => self.small_integer_compare(registers, Condition::Equal),
        }
    }

    /// A row's `SmallInteger` operation, `small_integer_operation`'s, as
    /// `builtins::numbers::integer` computes it for two `SmallInteger`s
    /// -- for `abs`, the receiver alone -- declining every case whose
    /// answer is no `SmallInteger` or that the leaf decides another way.
    fn small_integer_row_operation(
        &mut self,
        operation: IntegerRowOperation,
        registers: IntegerRegisters,
        known: KnownSmallIntegers,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) -> Register {
        // `abs` reads no argument, whose register holds none.
        let known = match operation {
            IntegerRowOperation::Absolute => KnownSmallIntegers {
                right: true,
                ..known
            },
            _ => known,
        };
        self.test_small_integer_tags(registers.left, registers.right, known, decline);
        let tag = small_integer_tag_word();
        let (left, right) = (registers.left, registers.right);
        match operation {
            // `a << 3 | 1` and `b << 3 | 1` and'ed or or'ed are `(a & b) << 3
            // | 1` and `(a | b) << 3 | 1`, the tag kept; exclusively or'ed,
            // the tag cancels and is set again. None leaves 61 bits.
            IntegerRowOperation::BitAnd => {
                self.assembler.and(left, right);
                left
            }
            IntegerRowOperation::BitOr => {
                self.assembler.or_register(left, right);
                left
            }
            IntegerRowOperation::BitXor => {
                self.assembler.xor(left, right);
                self.tag_small_integer(left);
                left
            }
            IntegerRowOperation::ShiftLeft => self.small_integer_shift_left(registers, decline),
            IntegerRowOperation::ShiftRight => self.small_integer_shift_right(registers, decline),
            IntegerRowOperation::Modulo => self.small_integer_modulo(registers, decline),
            // `abs` of `a << 3`, the tag taken off, is `|a| << 3`; its
            // negation overflows exactly for the smallest `SmallInteger`,
            // whose `|a|` leaves 61 bits: `checked_abs` and
            // `fits_small_integer` together.
            IntegerRowOperation::Absolute => {
                let negated = registers.first_spare;
                let assembler = &mut self.assembler;
                assembler.add_immediate(left, -tag);
                assembler.move_immediate(negated, 0);
                assembler.subtract(negated, left);
                decline(self, Condition::Overflow);
                let assembler = &mut self.assembler;
                assembler.compare_immediate(left, 0);
                assembler.move_if(Condition::Less, left, negated);
                self.tag_small_integer(left);
                left
            }
        }
    }

    /// `<<` of the `SmallInteger` in `registers.left` by the one in
    /// `registers.right`, tagged, in the register it answers, for a count
    /// from 0 to 63 whose result stays a `SmallInteger`; every other count
    /// -- a negative one, which the leaf refuses, and one of 64 or more --
    /// and a result that leaves 61 bits, which the leaf answers as a
    /// `LargeInteger`, decline. `registers.right` is the shift's count,
    /// where the encoder fixes it.
    fn small_integer_shift_left(
        &mut self,
        registers: IntegerRegisters,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) -> Register {
        let (value, count) = (registers.left, registers.right);
        let (shifted, back) = (registers.first_spare, registers.second_spare);
        debug_assert_eq!(
            count, self.roles.shift_count,
            "internal: a shift's count is in the register the encoder fixes"
        );
        self.untag_small_integer(count);
        // Unsigned, a negative count is above 63 too.
        self.assembler
            .compare_immediate(count, i32::from(WIDEST_SHIFT));
        decline(self, Condition::Above);
        // `a << 3` shifted by the count and back again is itself exactly
        // when no bit was lost and the sign kept: when `a << count` fits
        // 61 bits, as `i64::try_from` and `fits_small_integer` decide it.
        let assembler = &mut self.assembler;
        assembler.add_immediate(value, -small_integer_tag_word());
        assembler.move_register(shifted, value);
        assembler.shift_left_by_register(shifted, count);
        assembler.move_register(back, shifted);
        assembler.shift_right_arithmetic_by_register(back, count);
        assembler.compare(back, value);
        decline(self, Condition::NotEqual);
        self.tag_small_integer(shifted);
        shifted
    }

    /// `>>` of the `SmallInteger` in `registers.left` by the one in
    /// `registers.right`, tagged, in the register it answers: the
    /// arithmetic shift, a count past 63 shifting as 63 does, every bit
    /// shifted out as the leaf's `shift_right` shifts it for a count past
    /// the width; a negative count, which the leaf refuses, declines.
    /// `registers.right` is the shift's count, where the encoder fixes it.
    fn small_integer_shift_right(
        &mut self,
        registers: IntegerRegisters,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) -> Register {
        let (value, count, widest) = (registers.left, registers.right, registers.first_spare);
        debug_assert_eq!(
            count, self.roles.shift_count,
            "internal: a shift's count is in the register the encoder fixes"
        );
        self.untag_small_integer(count);
        self.assembler.compare_immediate(count, 0);
        decline(self, Condition::Less);
        let assembler = &mut self.assembler;
        assembler.move_immediate(widest, u64::from(WIDEST_SHIFT));
        assembler.compare(count, widest);
        assembler.move_if(Condition::Above, count, widest);
        self.untag_small_integer(value);
        let assembler = &mut self.assembler;
        assembler.shift_right_arithmetic_by_register(value, count);
        assembler.shift_left(value, small_integer_tag_bits());
        self.tag_small_integer(value);
        value
    }

    /// `\\` of the `SmallInteger`s in `registers.left` and
    /// `registers.right`, tagged, in the register it answers:
    /// `floor_modulo`, the remainder taking the divisor's sign, which never
    /// leaves 61 bits; a zero divisor declines. `registers.left` is the
    /// division's dividend and `registers.remainder` its remainder, where
    /// the encoder fixes them.
    fn small_integer_modulo(
        &mut self,
        registers: IntegerRegisters,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) -> Register {
        let (dividend, divisor, remainder) = (registers.left, registers.right, registers.remainder);
        self.untag_small_integer(dividend);
        self.untag_small_integer(divisor);
        self.assembler.compare_immediate(divisor, 0);
        decline(self, Condition::Equal);
        // Both are 61-bit integers, so the division cannot fault.
        let assembler = &mut self.assembler;
        assembler.divide_signed(dividend, remainder, divisor);
        // A remainder of a sign other than the divisor's -- their exclusive
        // or negative, which a zero remainder's never is -- takes the
        // divisor on, as `floor_modulo` corrects it.
        let signs = registers.first_spare;
        let corrected = assembler.label();
        assembler.move_register(signs, remainder);
        assembler.xor(signs, divisor);
        assembler.compare_immediate(signs, 0);
        assembler.jump_if(Condition::GreaterOrEqual, corrected);
        assembler.compare_immediate(remainder, 0);
        assembler.jump_if(Condition::Equal, corrected);
        assembler.add(remainder, divisor);
        assembler.bind(corrected);
        assembler.shift_left(remainder, small_integer_tag_bits());
        self.tag_small_integer(remainder);
        remainder
    }

    /// The Boolean of comparing the `SmallInteger`s in `registers.left`
    /// and `registers.right` by `condition`, in the register it answers.
    fn small_integer_compare(
        &mut self,
        registers: IntegerRegisters,
        condition: Condition,
    ) -> Register {
        let (answer, truth) = (registers.first_spare, registers.second_spare);
        let assembler = &mut self.assembler;
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(false).bits());
        assembler.move_immediate(truth, crate::heap::Immediate::boolean(true).bits());
        assembler.compare(registers.left, registers.right);
        assembler.move_if(condition, answer, truth);
        answer
    }

    /// The floor quotient of the `SmallInteger`s in `registers.left` and
    /// `registers.right`, tagged, in the register it answers:
    /// `Value::small_integer_floor_quotient`, declining for a zero divisor
    /// and for the one quotient that leaves 61 bits, the smallest
    /// `SmallInteger` over -1. `registers.left` is the division's dividend
    /// and `registers.remainder` its remainder, where the encoder fixes
    /// them.
    fn small_integer_floor_quotient(
        &mut self,
        registers: IntegerRegisters,
        decline: &mut dyn FnMut(&mut MacroAssembler, Condition),
    ) -> Register {
        let (dividend, divisor) = (registers.left, registers.right);
        self.untag_small_integer(dividend);
        self.untag_small_integer(divisor);
        self.assembler.compare_immediate(divisor, 0);
        decline(self, Condition::Equal);
        // Both are 61-bit integers, so the division cannot fault.
        let assembler = &mut self.assembler;
        assembler.divide_signed(dividend, registers.remainder, divisor);
        // `checked_floor_divide`: no remainder, or one of the divisor's
        // sign, leaves the truncated quotient; any other rounds it down.
        // The second spare may be the remainder's register, which is read
        // before it is written.
        let (remainder_sign, divisor_sign) = (registers.first_spare, registers.second_spare);
        let floored = assembler.label();
        assembler.compare_immediate(registers.remainder, 0);
        assembler.jump_if(Condition::Equal, floored);
        assembler.move_register(remainder_sign, registers.remainder);
        assembler.shift_right_arithmetic(remainder_sign, SIGN_SHIFT);
        assembler.move_register(divisor_sign, divisor);
        assembler.shift_right_arithmetic(divisor_sign, SIGN_SHIFT);
        assembler.compare(remainder_sign, divisor_sign);
        assembler.jump_if(Condition::Equal, floored);
        assembler.add_immediate(dividend, -1);
        assembler.bind(floored);
        // Tagged, the quotient comes back unchanged from its shift unless
        // it leaves 61 bits.
        let (tagged, untagged) = (registers.first_spare, registers.second_spare);
        assembler.move_register(tagged, dividend);
        assembler.shift_left(tagged, small_integer_tag_bits());
        assembler.move_register(untagged, tagged);
        self.untag_small_integer(untagged);
        self.assembler.compare(untagged, dividend);
        decline(self, Condition::NotEqual);
        self.tag_small_integer(tagged);
        tagged
    }

    /// Leaves the activation stack for good: the stack pointer of an
    /// architecture whose calls push goes to where the leaves run, and every
    /// leaf called from here on finds it there and leaves it there. The exit
    /// stub's, whose leaves push and rewrite frames that may end past where the
    /// code left stood (`r[vm.machine.no-frame-below-stack-pointer]`). Elsewhere
    /// it stands there all along. Keeps the flags and every register.
    pub(crate) fn leave_the_activation_stack(&mut self) {
        if self.abi.calls_push() {
            let stack_pointer = self.roles.stack_pointer;
            let leaf_frame = self.block_word(BlockWord::LeafFrame);
            let saved = self.block_word(BlockWord::LeafStackPointer);
            self.assembler
                .load(Width::Word64, stack_pointer, leaf_frame);
            // What a leaf may ask where the code goes on.
            self.assembler.store(Width::Word64, saved, stack_pointer);
            self.has_left_the_activation_stack = true;
        }
    }

    /// Calls `leaf` through the shim with `arguments`, leaving its answer
    /// in the roles' `leaf_result`. Only the pinned roles survive it: the
    /// caller has flushed every value it caches in a scratch register.
    /// Clobbers the flags.
    ///
    /// The leaf runs on the thread's stack, never on the activation stack Rust
    /// reaches as memory of its own (`r[vm.machine.leaf-contract]`): where
    /// machine code's calls push, the stack pointer goes to the block's
    /// `LeafFrame`, aligned once at the entry (`fix_leaf_frame`), and back
    /// after the call to where it stood, which waits in the block's
    /// `LeafStackPointer`, so that no register is pinned for it: a leaf never
    /// enters machine code, so no second leaf call overwrites the word before
    /// the first restores it. Once the code has left the activation stack for
    /// good (`leave_the_activation_stack`), nothing of that is done. Elsewhere
    /// it stands at `LeafFrame` all along, and a stub's return address, which
    /// the call takes the register of, waits in the block instead
    /// (`begin_called_stub`). Every operand held in a register is copied to the
    /// stack before any argument register is written, so an operand may sit in
    /// any register, an argument register included; a block word is read
    /// through the context register, which no argument overwrites.
    ///
    /// # Panics
    ///
    /// On an operand in the stack pointer, which the call moves before the
    /// operand is read.
    pub(crate) fn call_leaf(&mut self, leaf: LeafIndex, arguments: [LeafArgument; 3]) {
        let roles = self.roles;
        // A value held past the survivors would be clobbered by the call
        // or by its arguments' placement.
        #[cfg(debug_assertions)]
        if let Some(register) = self
            .values_held
            .iter()
            .find(|register| !roles.allocatable[..roles.survive_leaf_calls].contains(register))
        {
            panic!("internal: a leaf call clobbers {register:?}, which holds a value");
        }
        // The float registers a leaf call keeps are the last of the
        // allocatable ones: the convention's callee-saved ones.
        #[cfg(debug_assertions)]
        if let Some(register) = self.floats_held.iter().find(|register| {
            !roles.float_allocatable
                [roles.float_allocatable.len() - roles.float_survive_leaf_calls..]
                .contains(register)
        }) {
            panic!("internal: a leaf call clobbers {register:?}, which holds a value");
        }
        let stack_pointer = roles.stack_pointer;
        let layout = LeafCallLayout::of_abi(self.abi);
        for argument in arguments {
            assert!(
                argument != LeafArgument::Register(stack_pointer),
                "a leaf call's operand cannot be the stack pointer it moves"
            );
        }
        // A byte offset into the leaf frame, whatever the architecture's
        // stack slot.
        let stack_slot = |displacement| Memory {
            base: stack_pointer,
            displacement,
        };
        let saved_stack_pointer = self.block_word(BlockWord::LeafStackPointer);
        let kept_return_address = self.block_word(BlockWord::StubReturnAddress);
        let calls_push = self.abi.calls_push();
        let on_activation_stack = calls_push && !self.has_left_the_activation_stack;
        if on_activation_stack {
            let leaf_frame = self.block_word(BlockWord::LeafFrame);
            self.assembler
                .store(Width::Word64, saved_stack_pointer, stack_pointer);
            self.assembler
                .load(Width::Word64, stack_pointer, leaf_frame);
        } else if !calls_push && self.is_called_stub {
            self.assembler.enter_called(kept_return_address);
        }
        let assignments = arguments.into_iter().zip(layout.places).zip(layout.copies);
        for ((argument, place), copy) in assignments.clone() {
            if let LeafArgument::Register(source) = argument {
                let displacement = match place {
                    Place::Register(_) => copy,
                    Place::Stack(displacement) => displacement,
                };
                self.assembler
                    .store(Width::Word64, stack_slot(displacement), source);
            }
        }
        for ((argument, place), copy) in assignments {
            match (argument, place) {
                (LeafArgument::Unread, _) | (LeafArgument::Register(_), Place::Stack(_)) => {}
                (LeafArgument::Register(_), Place::Register(target)) => {
                    self.assembler.load(Width::Word64, target, stack_slot(copy));
                }
                (LeafArgument::Block(word), Place::Register(target)) => {
                    let address = self.block_word(word);
                    self.assembler.load(Width::Word64, target, address);
                }
                (LeafArgument::Block(word), Place::Stack(displacement)) => {
                    let address = self.block_word(word);
                    self.assembler
                        .load(Width::Word64, roles.idiom_scratch, address);
                    self.assembler.store(
                        Width::Word64,
                        stack_slot(displacement),
                        roles.idiom_scratch,
                    );
                }
                (LeafArgument::CodeAddress, Place::Register(target)) => {
                    self.load_code_address(target);
                }
                (LeafArgument::BodyWord(index), Place::Register(target)) => {
                    let (label, displacement) = self.body_word(index);
                    self.assembler
                        .load_label_address(target, label, displacement);
                }
                (LeafArgument::BodyWord(index), Place::Stack(displacement)) => {
                    let (label, word) = self.body_word(index);
                    self.assembler
                        .load_label_address(roles.idiom_scratch, label, word);
                    self.assembler.store(
                        Width::Word64,
                        stack_slot(displacement),
                        roles.idiom_scratch,
                    );
                }
                (LeafArgument::CodeAddress, Place::Stack(displacement)) => {
                    self.load_code_address(roles.idiom_scratch);
                    self.assembler.store(
                        Width::Word64,
                        stack_slot(displacement),
                        roles.idiom_scratch,
                    );
                }
                (LeafArgument::Immediate(word), Place::Register(target)) => {
                    self.assembler.move_immediate(target, word);
                }
                (LeafArgument::Immediate(word), Place::Stack(displacement)) => {
                    if let Ok(value) = i32::try_from(word.cast_signed()) {
                        self.assembler
                            .store_immediate32(stack_slot(displacement), value);
                    } else {
                        self.assembler.move_immediate(roles.idiom_scratch, word);
                        self.assembler.store(
                            Width::Word64,
                            stack_slot(displacement),
                            roles.idiom_scratch,
                        );
                    }
                }
            }
        }
        self.assembler.move_register(layout.block, roles.context);
        self.assembler
            .move_immediate(layout.leaf, u64::from(leaf.0));
        let shim = self.block_word(BlockWord::Shim);
        self.assembler
            .load(Width::Word64, roles.idiom_scratch, shim);
        self.annotate(Annotation::Leaf(Leaf::name_of(leaf)));
        self.assembler.call_register(roles.idiom_scratch);
        if on_activation_stack {
            self.assembler
                .load(Width::Word64, stack_pointer, saved_stack_pointer);
        } else if !calls_push && self.is_called_stub {
            self.assembler.restore_return_address(kept_return_address);
        }
    }

    /// Calls the code at the address in `target`, and answers a label
    /// bound right after the `call` instruction: its return address, the
    /// address the callee's frame keeps, with nothing emitted between the
    /// two. A send's call goes through here so that the exit's walk can map
    /// the return address it finds in a frame back to the send.
    pub(crate) fn call_returning(
        &mut self,
        target: Register,
        annotation: Option<Annotation>,
    ) -> Label {
        if let Some(annotation) = annotation {
            self.annotate(annotation);
        }
        self.assembler.call_register(target);
        let return_address = self.assembler.label();
        self.assembler.bind(return_address);
        if let Some(point) = self.point_of_address() {
            self.site_addresses.push((return_address, point));
        }
        return_address
    }

    /// Leaves machine code through the exit stub, which writes `kind`,
    /// `program_counter` and an address inside this code -- naming the
    /// body the exit leaves, the innermost frame's -- into the block,
    /// materializes every compiled frame and returns to `enter`'s caller.
    /// A jump rather than a call: the stub never returns here, and a call
    /// that never returns would leave the processor's return-address
    /// predictor unbalanced on every exit.
    pub(crate) fn exit(&mut self, kind: ExitKind, program_counter: u32) {
        let roles = self.roles;
        self.load_code_address(roles.exit_code_address());
        self.jump_to_the_exit_stub(kind, program_counter);
    }

    /// `exit`, answering a label bound at the address it hands over: what
    /// names a poll's exit in optimized code, by which the poll is found
    /// (`optimizing::emit::PollEntry`).
    pub(crate) fn exit_naming_its_address(
        &mut self,
        kind: ExitKind,
        program_counter: u32,
    ) -> Label {
        let roles = self.roles;
        self.load_code_address(roles.exit_code_address());
        // Bound where `load_code_address` left the code: the address it
        // loaded, which its own label records with the site, if any.
        let address = self.assembler.label();
        self.assembler.bind(address);
        self.jump_to_the_exit_stub(kind, program_counter);
        address
    }

    /// The rest of an exit once the code address is loaded: the kind and the
    /// program counter, and the jump into the exit stub.
    fn jump_to_the_exit_stub(&mut self, kind: ExitKind, program_counter: u32) {
        let roles = self.roles;
        self.assembler
            .move_immediate(roles.exit_kind(), kind as u64);
        self.assembler
            .move_immediate(roles.exit_program_counter(), u64::from(program_counter));
        let stub = self.block_word(BlockWord::ExitStub);
        self.assembler
            .load(Width::Word64, roles.idiom_scratch, stub);
        self.annotate(Annotation::Exit {
            kind: kind.name(),
            program_counter,
        });
        self.assembler.jump_register(roles.idiom_scratch);
    }

    /// A trap (`docs/design/execution.md`, "Speculation", "Guards and traps"):
    /// the exit that runs the instruction at `program_counter` again in
    /// the interpreter, as `ExitKind::Reexecute` does, named as a trap of
    /// a speculation resting on `site`, which it leaves in the block's
    /// `ExitTrapSite` for the run loop that counts it. Nothing is stored
    /// into the frame on the way: the exit reads each value where the
    /// point's description says it lies (`optimizing::description`). The
    /// caller has bound the label a failed guard jumps to before it.
    pub(crate) fn trap(&mut self, program_counter: u32, site: u32) {
        let scratch = self.roles.idiom_scratch;
        let trap_site = self.block_word(BlockWord::ExitTrapSite);
        self.assembler.move_immediate(scratch, u64::from(site));
        self.assembler.store(Width::Word64, trap_site, scratch);
        self.exit(ExitKind::Trap, program_counter);
    }

    /// Takes `exit(kind, program_counter)` when `condition` holds, out of
    /// line, and falls through otherwise. Keeps the flags on the path
    /// that falls through.
    pub(crate) fn exit_if(&mut self, condition: Condition, kind: ExitKind, program_counter: u32) {
        let label = self.assembler.label();
        self.assembler.jump_if(condition, label);
        self.push_cold_path(ColdPath::Exit {
            label,
            kind,
            program_counter,
        });
    }

    /// Calls `leaf` with `arguments` out of line, at `label`, which the
    /// straight line jumps to, then moves its answer into `result` and
    /// jumps back to `rejoin`: a slow path that rejoins the fast one, as
    /// an allocation's leaf does once the inline bump found no room. The
    /// call keeps only the pinned roles, as every leaf call does
    /// (`call_leaf`), so the code at `rejoin` reads no other scratch
    /// register the straight line set before the jump.
    pub(crate) fn call_leaf_out_of_line(
        &mut self,
        label: Label,
        leaf: LeafIndex,
        arguments: [LeafArgument; 3],
        result: Register,
        rejoin: Label,
    ) {
        self.push_cold_path(ColdPath::LeafCall {
            label,
            leaf,
            arguments,
            result,
            rejoin,
        });
    }

    /// Calls `leaf` with `arguments` out of line, at `label`, which the
    /// straight line jumps to; on its answer 0 jumps back to `rejoin`, and
    /// on any other takes the exit that re-executes the instruction at
    /// `program_counter`: a cold check that either vouches for what the
    /// straight line does next or, having changed nothing, hands the
    /// instruction to the interpreter. The call keeps only the pinned
    /// roles (`call_leaf_out_of_line`).
    pub(crate) fn call_leaf_out_of_line_or_exit(
        &mut self,
        label: Label,
        leaf: LeafIndex,
        arguments: [LeafArgument; 3],
        program_counter: u32,
        rejoin: Label,
    ) {
        self.call_checking_leaf_out_of_line(
            label,
            InstructionLeaf {
                leaf,
                arguments,
                handed: [None; LEAF_OPERAND_COUNT],
            },
            program_counter,
            rejoin,
        );
    }

    /// `call_leaf_out_of_line_or_exit` of an instruction's leaf that takes
    /// more operands than its call's argument.
    pub(crate) fn call_checking_leaf_out_of_line(
        &mut self,
        label: Label,
        call: InstructionLeaf,
        program_counter: u32,
        rejoin: Label,
    ) {
        self.push_cold_path(ColdPath::CheckedLeafCall {
            label,
            call,
            kind: ExitKind::Reexecute,
            program_counter,
            rejoin,
        });
    }

    /// Makes `call`, of the leaf of the instruction at `program_counter`, out
    /// of line at `label`; puts the word it answers where `answer` says and
    /// jumps back to `rejoin`, or, where it refused
    /// (`Word::NO_VALUE_BITS`), having changed nothing, takes the exit that
    /// re-executes the instruction. The leaf reads and writes no register of
    /// the frame, so the operands are as they were at that exit. The call
    /// keeps only the pinned roles and the registers `Roles::takes_operand`
    /// names.
    pub(crate) fn call_instruction_leaf_out_of_line(
        &mut self,
        label: Label,
        call: InstructionLeaf,
        answer: LeafAnswer,
        program_counter: u32,
        rejoin: Label,
    ) {
        self.push_cold_path(ColdPath::InstructionLeafCall {
            label,
            call,
            answer,
            program_counter,
            rejoin,
        });
    }

    /// Calls `leaf`, which decides the callee of the instruction at
    /// `program_counter` and answers its entry, handed `operands` besides.
    pub(crate) fn call_deciding_leaf(
        &mut self,
        leaf: LeafIndex,
        operands: [Operand; LEAF_OPERAND_COUNT],
        program_counter: u32,
    ) {
        let through = [self.roles.callee_receiver(), self.roles.callee_class()];
        let [first, second] = operands;
        let handed = [
            self.operand_in_register(first, through[0]),
            self.operand_in_register(second, through[1]),
        ];
        self.call_instruction_leaf(InstructionLeaf {
            leaf,
            arguments: [
                LeafArgument::Unread,
                LeafArgument::Immediate(u64::from(program_counter)),
                LeafArgument::CodeAddress,
            ],
            handed: handed.map(|register| Some(HandedOperand::Register(register))),
        });
    }

    /// `call_deciding_leaf` out of line at `label`, then back at `rejoin`
    /// with the callee decided (`load_decided_callee`), or, where the leaf
    /// decided none, the exit that re-executes the instruction: the slow
    /// path of a decision a call site's cell records, whose call the
    /// straight line falls into on a hit, no jump before it.
    pub(crate) fn call_deciding_leaf_out_of_line(
        &mut self,
        label: Label,
        leaf: LeafIndex,
        operands: [Operand; LEAF_OPERAND_COUNT],
        program_counter: u32,
        rejoin: Label,
    ) {
        self.push_cold_path(ColdPath::DecidingLeafCall {
            label,
            leaf,
            operands,
            program_counter,
            rejoin,
        });
    }

    /// The callee a leaf decided and answered the entry of: the entry in
    /// `send_entry`, its receiver and its class, which the leaf left in the
    /// machine words, in the callee's roles; or, where it answered 0, the
    /// exit that re-executes the instruction at `program_counter`.
    pub(crate) fn load_decided_callee(&mut self, program_counter: u32) {
        self.assembler.compare_immediate(self.roles.leaf_result, 0);
        self.exit_if(Condition::Equal, ExitKind::Reexecute, program_counter);
        let machine_words = self.roles.idiom_scratch;
        self.load_machine_words(machine_words);
        self.assembler
            .move_register(self.roles.send_entry, self.roles.leaf_result);
        self.assembler.load(
            Width::Word64,
            self.roles.callee_receiver(),
            Self::machine_word(machine_words, MachineWord::CalleeReceiver),
        );
        self.assembler.load(
            Width::Word64,
            self.roles.callee_class(),
            Self::machine_word(machine_words, MachineWord::CalleeClass),
        );
    }

    /// At `label`, out of line, answers the callee's receiver into
    /// `destination` without a call and goes on at `rejoin`, the stack
    /// pointer put back at the frame's extent first where
    /// `stands_at_extent`, for a call that was to be laid above it. Out of
    /// line so that a call that is made returns into the code after it with
    /// no jump over this store: a jump there costs a chain of initializers
    /// up to a tenth of its time, by where the code happens to lie
    /// (`docs/design/execution.md`, "The one stack, measured 2026-12-25").
    pub(crate) fn answer_callee_receiver_out_of_line(
        &mut self,
        label: Label,
        destination: Operand,
        stands_at_extent: bool,
        rejoin: Label,
    ) {
        self.push_cold_path(ColdPath::CalleeReceiverAnswer {
            label,
            destination,
            stands_at_extent,
            rejoin,
        });
    }

    /// Hands a leaf called next the operand `index` past the one its call
    /// carries (`MachineWord::LeafOperand`), outside the activation, whose
    /// registers no leaf of an instruction with operands reads. Clobbers the
    /// idiom scratch register.
    fn hand_leaf_operand(&mut self, index: usize, operand: HandedOperand) {
        let source = match operand {
            HandedOperand::Register(register) => register,
            HandedOperand::EnteredLevel { word, through } => {
                self.assembler.load(Width::Word64, through, word);
                through
            }
        };
        let machine_words = self.roles.idiom_scratch;
        debug_assert_ne!(
            source, machine_words,
            "internal: an operand handed over is not in the idioms' scratch register"
        );
        self.load_machine_words(machine_words);
        self.assembler.store(
            Width::Word64,
            Self::machine_word(machine_words, MachineWord::LeafOperand(index)),
            source,
        );
    }

    /// Hands a leaf called next the words `operands` hold as its further
    /// operands, as `hand_leaf_operand` hands one: for a template that places
    /// something else between them and the call. Clobbers the idiom scratch
    /// register.
    pub(crate) fn hand_leaf_operands(&mut self, operands: [Register; LEAF_OPERAND_COUNT]) {
        let machine_words = self.roles.idiom_scratch;
        self.load_machine_words(machine_words);
        for (index, source) in operands.into_iter().enumerate() {
            debug_assert_ne!(
                source, machine_words,
                "internal: an operand handed over is not in the idioms' scratch register"
            );
            self.assembler.store(
                Width::Word64,
                Self::machine_word(machine_words, MachineWord::LeafOperand(index)),
                source,
            );
        }
    }

    /// `call_leaf` of an instruction's leaf, its further operands handed
    /// over first. The call's own operand is kept meanwhile, since a level is
    /// loaded through a register that holds none.
    pub(crate) fn call_instruction_leaf(&mut self, call: InstructionLeaf) {
        for (index, operand) in call.handed.into_iter().enumerate() {
            if let Some(operand) = operand {
                self.hand_leaf_operand(index, operand);
            }
        }
        self.call_leaf(call.leaf, call.arguments);
    }

    /// When `condition` holds -- the frame a prologue pushes, whose first
    /// word past it has the address in `extent`, ends past the ordinary
    /// end, below its address -- calls `leaf`, the growth leaf
    /// (`jit::leaves::grow_stack`), out of line with `extent`, keeping the
    /// call's handover (`Roles::call_handover`) in the entry block across
    /// it: back here when it made the room, so that the push goes on in
    /// machine code, and the exit `kind` when the ordinary room cannot hold
    /// the frame, nothing changed. Falls through otherwise.
    pub(crate) fn grow_stack_if(
        &mut self,
        condition: Condition,
        leaf: LeafIndex,
        extent: Register,
        kind: ExitKind,
    ) {
        let label = self.assembler.label();
        let rejoin = self.assembler.label();
        self.assembler.jump_if(condition, label);
        self.assembler.bind(rejoin);
        self.push_cold_path(ColdPath::StackGrowth {
            label,
            leaf,
            extent,
            kind,
            rejoin,
        });
    }

    /// `header :=` the header word of an `Array` of `word_count` words
    /// after its header (`MachineWord::ArrayHeader`, the count's bits
    /// added), and `class_word :=` the `Array` class's word
    /// (`MachineWord::BuiltinClassWord`): what `MakeVector`'s allocation writes,
    /// as `Heap::allocate_nil_array` writes it. Clobbers the flags and the
    /// idiom scratch register.
    pub(crate) fn load_array_header_and_class(
        &mut self,
        header: Register,
        class_word: Register,
        word_count: usize,
    ) {
        self.load_header_and_class(
            (header, MachineWord::ArrayHeader),
            (
                class_word,
                MachineWord::BuiltinClassWord(BuiltinClass::Array),
            ),
            word_count,
        );
    }

    /// `header.0 :=` the machine word `header.1`, the header word of an
    /// object of no words, with the bits of `word_count` words after it
    /// added, and `class_word.0 :=` the machine word `class_word.1`, its
    /// class's word: `load_array_header_and_class` for any class whose
    /// header and class word the machine words hold -- a closure's and a
    /// frame object's (`jit::closures`). Clobbers the flags and the idiom
    /// scratch register.
    pub(crate) fn load_header_and_class(
        &mut self,
        header: (Register, MachineWord),
        class_word: (Register, MachineWord),
        word_count: usize,
    ) {
        let machine_words = self.roles.idiom_scratch;
        self.load_machine_words(machine_words);
        let count_bits = crate::heap::Heap::machine_word_count_bits(word_count);
        let assembler = &mut self.assembler;
        assembler.move_immediate(class_word.0, count_bits);
        assembler.load(
            Width::Word64,
            header.0,
            Self::machine_word(machine_words, header.1),
        );
        // The machine word's count is 0, so the addition sets the count.
        assembler.add(header.0, class_word.0);
        assembler.load(
            Width::Word64,
            class_word.0,
            Self::machine_word(machine_words, class_word.1),
        );
    }

    /// Bumps eden's cursor (`BlockWord::EdenCursor`) in place by the
    /// block of an object of `size`, as `Space::bump_object` bumps it:
    /// jumps to `slow`, nothing written, when the block would end past the
    /// cursor's limit -- below which no allocation reaches eden's
    /// scavenge threshold, so the slow path's leaf decides every request
    /// of a scavenge -- or when the inline bump may not place it at all;
    /// otherwise stores the new top, writes the overflow word if the
    /// block has one, `header` and `class_word`, and counts the object
    /// (`MachineWord::MachineAllocations`). `object :=` the object's
    /// offset, which is its word, as `Value::object` makes it; its fields
    /// hold whatever eden held, which the caller writes before anything
    /// reads them. Clobbers the flags, the idiom scratch register and,
    /// past the jump to `slow`, `header`, which the slow path still finds
    /// as it was.
    pub(crate) fn bump_allocate(
        &mut self,
        object: Register,
        size: ObjectSize,
        header: Register,
        class_word: Register,
        slow: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let (scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        debug_assert!(
            object != header
                && object != class_word
                && header != class_word
                && ![object, header, class_word].contains(&scratch),
            "internal: an allocation's registers are distinct and none is the idiom scratch register"
        );
        let Some(overflow_word) = self.bump_eden(object, size, slow) else {
            return;
        };
        let assembler = &mut self.assembler;
        if let Some(overflow_word) = overflow_word {
            assembler.move_immediate(scratch, overflow_word);
            assembler.store(
                Width::Word64,
                Memory {
                    base: object,
                    displacement: 0,
                },
                scratch,
            );
            assembler.add_immediate(object, WORD_BYTES);
        }
        assembler.store(
            Width::Word64,
            Memory {
                base: object,
                displacement: layout.header_displacement,
            },
            header,
        );
        assembler.store(
            Width::Word64,
            Memory {
                base: object,
                displacement: layout.class_word_displacement,
            },
            class_word,
        );
        assembler.subtract(object, object_space);
        self.count_machine_allocation(header);
    }

    /// `bump_allocate`'s bump: moves eden's top past the block of an
    /// object of `size`, or jumps to `slow` with nothing written, and
    /// leaves `object` the block's absolute address -- its overflow word's,
    /// when it has one. Answers `None` when the inline bump may not place
    /// the block at all and only the jump was emitted, else the overflow
    /// word the block starts with, if any. Clobbers the flags and the
    /// idiom scratch register.
    fn bump_eden(
        &mut self,
        object: Register,
        size: ObjectSize,
        slow: Label,
    ) -> Option<Option<u64>> {
        let (scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        let (bytes, overflow_word) = match size {
            ObjectSize::Constant(word_count) => {
                let block = crate::heap::Heap::machine_block(word_count);
                if !block.inline {
                    self.assembler.jump(slow);
                    return None;
                }
                (Some(block.bytes), block.overflow_word)
            }
            ObjectSize::Register(_) => (None, None),
        };
        let cursor = self.block_word(BlockWord::EdenCursor);
        let top = Memory {
            base: scratch,
            displacement: 0,
        };
        let limit = Memory {
            base: scratch,
            displacement: EDEN_LIMIT_DISPLACEMENT,
        };
        let assembler = &mut self.assembler;
        assembler.load(Width::Word64, scratch, cursor);
        assembler.load(Width::Word64, object, top);
        match (size, bytes) {
            (ObjectSize::Register(bytes), _) => assembler.add(object, bytes),
            (ObjectSize::Constant(_), Some(bytes)) => assembler.add_immediate(object, bytes),
            (ObjectSize::Constant(_), None) => unreachable!("internal: a constant block's bytes"),
        }
        // The end against the limit, unsigned: a limit below the top, as
        // while the decoder allocates old, refuses every bump, as
        // `Reservation::bump`'s saturating subtraction does.
        assembler.compare_memory(object, limit);
        assembler.jump_if(Condition::Above, slow);
        assembler.store(Width::Word64, top, object);
        match (size, bytes) {
            (ObjectSize::Register(bytes), _) => assembler.subtract(object, bytes),
            (_, Some(bytes)) => assembler.add_immediate(object, -bytes),
            (ObjectSize::Constant(_), None) => unreachable!("internal: a constant block's bytes"),
        }
        assembler.add(object, object_space);
        Some(overflow_word)
    }

    /// Counts one object machine code placed in eden
    /// (`MachineWord::MachineAllocations`), through `temporary`. Clobbers
    /// the flags and the idiom scratch register.
    fn count_machine_allocation(&mut self, temporary: Register) {
        let scratch = self.roles.idiom_scratch;
        self.load_machine_words(scratch);
        let count = Self::machine_word(scratch, MachineWord::MachineAllocations);
        let assembler = &mut self.assembler;
        assembler.load(Width::Word64, temporary, count);
        assembler.add_immediate(temporary, 1);
        assembler.store(Width::Word64, count, temporary);
    }

    /// `target :=` the double the value in `value` names, as
    /// `Heap::float_value` reads it -- a `SmallFloat64` decoded, a boxed
    /// `Float`'s field loaded -- or, where `accepted` takes one, a
    /// `SmallInteger` converted to the nearest double, ties to even, as
    /// `tower::arithmetic_double` converts it; jumps to `decline` for
    /// anything else. A boxed `Float` is recognised as `float_value`
    /// recognises it: an object whose header guards on `Float`'s
    /// instances (`MachineWord::ImmediateGuard` at the float's index,
    /// which `Heap::allocate_float` writes) and whose format is
    /// `SixtyFourBit`; only `allocate_float` makes such an object, always
    /// with its one field. `value` is kept; clobbers the flags, `scratch`
    /// and the idiom scratch register.
    pub(crate) fn load_float(
        &mut self,
        value: Register,
        target: FloatRegister,
        scratch: Register,
        accepted: FloatOperand,
        decline: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let (idiom_scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        debug_assert!(
            distinct(&[value, scratch, idiom_scratch]),
            "internal: a float's load keeps its value in a register of its own"
        );
        let float_guard = MachineWord::ImmediateGuard(
            usize::try_from(layout.small_float_index)
                .expect("internal: an immediate's index is below five"),
        );
        let assembler = &mut self.assembler;
        let (small_integer, small_float, done) =
            (assembler.label(), assembler.label(), assembler.label());
        if accepted == FloatOperand::FloatOrSmallInteger {
            assembler.test_immediate(value, layout.small_integer_tag);
            assembler.jump_if(Condition::NotEqual, small_integer);
        }
        assembler.test_immediate(value, layout.small_float_tag);
        assembler.jump_if(Condition::NotEqual, small_float);
        // A boxed `Float`, or nothing this takes.
        self.jump_unless_object_word(value, decline);
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, value);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.header_displacement,
            },
        );
        self.jump_unless_format(scratch, layout.sixty_four_bit_format, decline);
        self.load_machine_words(idiom_scratch);
        let assembler = &mut self.assembler;
        assembler.and_immediate(scratch, layout.guard_mask);
        assembler.compare_memory(scratch, Self::machine_word(idiom_scratch, float_guard));
        assembler.jump_if(Condition::NotEqual, decline);
        assembler.move_register(scratch, value);
        assembler.add(scratch, object_space);
        assembler.load_float(
            target,
            Memory {
                base: scratch,
                displacement: layout.fields_displacement,
            },
        );
        assembler.jump(done);
        // A `SmallFloat64`, decoded as `Value::kind` decodes it: the tag
        // shifted out, the exponent's offset added back unless the bits
        // are ±0.0's, the sign rotated back to the top.
        assembler.bind(small_float);
        let rotate = assembler.label();
        assembler.move_register(scratch, value);
        assembler.shift_right_logical(scratch, layout.tag_bits);
        assembler.compare_immediate(scratch, 1);
        assembler.jump_if(Condition::BelowOrEqual, rotate);
        assembler.move_immediate(idiom_scratch, layout.small_float_exponent_offset);
        assembler.add(scratch, idiom_scratch);
        assembler.bind(rotate);
        assembler.rotate_right(scratch, 1);
        assembler.move_to_float(target, scratch);
        if accepted == FloatOperand::FloatOrSmallInteger {
            assembler.jump(done);
            assembler.bind(small_integer);
            assembler.move_register(scratch, value);
            assembler.shift_right_arithmetic(scratch, layout.tag_bits);
            assembler.integer_to_float(target, scratch);
        }
        assembler.bind(done);
    }

    /// `target :=` the `SmallFloat64` word of the double in `source`, as
    /// `Value::small_float` encodes it, or a jump to `out_of_range`, with
    /// `target` clobbered, where `is_small_float_bits` refuses the bits.
    /// Rotated left by one, the sign at the bottom, ±0.0's bits are 0 and
    /// 1 and are tagged as they are; with the exponent's offset taken
    /// off, every other's are 2 or more and below 2^61 exactly when the
    /// exponent is 897 to 1151, or 896 with a mantissa. `source` is kept;
    /// clobbers the flags and the idiom scratch register.
    pub(crate) fn tag_float(
        &mut self,
        source: FloatRegister,
        target: Register,
        out_of_range: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let idiom_scratch = self.roles.idiom_scratch;
        debug_assert!(
            target != idiom_scratch,
            "internal: a float's tag is not left in the idiom scratch register"
        );
        // How many bits the tag's shift keeps: the offset bits must fit.
        let kept_bits = u8::try_from(u64::BITS)
            .ok()
            .and_then(|bits| bits.checked_sub(layout.tag_bits))
            .expect("internal: the tag takes a few of a word's bits");
        let assembler = &mut self.assembler;
        let tag = assembler.label();
        assembler.move_from_float(target, source);
        assembler.rotate_left(target, 1);
        assembler.compare_immediate(target, 1);
        assembler.jump_if(Condition::BelowOrEqual, tag);
        assembler.move_immediate(idiom_scratch, layout.small_float_exponent_offset);
        assembler.subtract(target, idiom_scratch);
        // 0 and 1: the exponent 896 with no mantissa, ±2^-127, is boxed.
        assembler.compare_immediate(target, 1);
        assembler.jump_if(Condition::BelowOrEqual, out_of_range);
        // At or past 2^61: an exponent below 896, wrapped, or past 1151.
        assembler.move_register(idiom_scratch, target);
        assembler.shift_right_logical(idiom_scratch, kept_bits);
        assembler.compare_immediate(idiom_scratch, 0);
        assembler.jump_if(Condition::NotEqual, out_of_range);
        assembler.bind(tag);
        assembler.shift_left(target, layout.tag_bits);
        assembler.or_immediate(target, layout.small_float_tag);
    }

    /// `object :=` a new boxed `Float` holding the double in `source`, in
    /// eden through `bump_allocate`'s bump and count, its header the
    /// `FloatHeader` word and its class word the `Float` class's
    /// `BuiltinClassWord`, as
    /// `Heap::allocate_float` writes it, a NaN as the canonical NaN
    /// (`canonical_nan_bits`); or a jump to `slow`, nothing
    /// written, when eden has no room under its limit. The object is new,
    /// so its stores need no barrier. `source` is kept; clobbers the
    /// flags, `scratch` and the idiom scratch register.
    pub(crate) fn box_float(
        &mut self,
        source: FloatRegister,
        object: Register,
        scratch: Register,
        slow: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let (idiom_scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        debug_assert!(
            distinct(&[object, scratch, idiom_scratch]),
            "internal: a box's registers are distinct and none is the idiom scratch register"
        );
        let size = ObjectSize::Constant(layout.boxed_float_words);
        let Some(overflow_word) = self.bump_eden(object, size, slow) else {
            unreachable!("internal: a boxed Float lies far below the large-object threshold");
        };
        debug_assert!(
            overflow_word.is_none(),
            "internal: a boxed Float's header holds its count"
        );
        self.load_machine_words(idiom_scratch);
        let assembler = &mut self.assembler;
        for (displacement, word) in [
            (layout.header_displacement, MachineWord::FloatHeader),
            (
                layout.class_word_displacement,
                MachineWord::BuiltinClassWord(BuiltinClass::Float),
            ),
        ] {
            assembler.load(
                Width::Word64,
                scratch,
                Self::machine_word(idiom_scratch, word),
            );
            assembler.store(
                Width::Word64,
                Memory {
                    base: object,
                    displacement,
                },
                scratch,
            );
        }
        // A NaN is boxed as the canonical NaN, as `allocate_float` boxes
        // it: the payload an operation leaves differs by tier and platform.
        let field = Memory {
            base: object,
            displacement: layout.fields_displacement,
        };
        let (ordered, stored) = (assembler.label(), assembler.label());
        assembler.float_compare(source, source);
        assembler.jump_if(Condition::Ordered, ordered);
        assembler.move_immediate(scratch, layout.canonical_nan_bits);
        assembler.store(Width::Word64, field, scratch);
        assembler.jump(stored);
        assembler.bind(ordered);
        assembler.store_float(field, source);
        assembler.bind(stored);
        assembler.subtract(object, object_space);
        self.count_machine_allocation(scratch);
    }

    /// `target :=` the value of the double in `source`, as
    /// `Mutator::new_float` makes it: its `SmallFloat64` word
    /// (`tag_float`), else a new boxed `Float` (`box_float`), else a jump
    /// to `decline` with nothing written but `target` and `scratch`.
    /// `source` is kept; clobbers the flags, `scratch` and the idiom
    /// scratch register.
    pub(crate) fn float_result(
        &mut self,
        source: FloatRegister,
        target: Register,
        scratch: Register,
        decline: Label,
    ) {
        let (boxed, done) = (self.assembler.label(), self.assembler.label());
        self.tag_float(source, target, boxed);
        self.assembler.jump(done);
        self.assembler.bind(boxed);
        self.box_float(source, target, scratch, decline);
        self.assembler.bind(done);
    }

    /// `target :=` the double in `source`; nothing where the two are one
    /// register, so that an operation may name its working register
    /// whether or not the double is already there. Keeps the flags.
    pub(crate) fn move_float(&mut self, target: FloatRegister, source: FloatRegister) {
        if target != source {
            self.assembler.move_float(target, source);
        }
    }

    /// The raw area's word `slot` := the double in `source`, its 64 bits
    /// unchanged: a raw double kept in memory the collector never reads
    /// (`r[vm.machine.raw-area]`), across code that needs its register.
    /// `source` is kept; keeps the flags.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    pub(crate) fn store_float(&mut self, slot: u16, source: FloatRegister) {
        let slot = self.raw_slot(slot);
        self.assembler.store_float(slot, source);
    }

    /// `target :=` the double `store_float` stored in the raw area's word
    /// `slot`, its 64 bits unchanged. Keeps the flags.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    pub(crate) fn load_float_raw(&mut self, target: FloatRegister, slot: u16) {
        let slot = self.raw_slot(slot);
        self.assembler.load_float(target, slot);
    }

    /// The raw area's word `slot`.
    #[cfg_attr(
        not(any(ns_jit, test)),
        expect(
            dead_code,
            reason = "without a JIT only the optimizing compiler's tests build a graph"
        )
    )]
    fn raw_slot(&self, slot: u16) -> Memory {
        let register = register_count(self.frame_layout.raw_start) + i32::from(slot);
        Memory {
            base: self.roles.frame,
            displacement: register_displacement(register),
        }
    }

    /// Writes `nil` into `count` fields of the object whose word is in
    /// `object`, from field `from` on, as `allocate_object` fills a new
    /// object's: a straight line of stores for a few, a loop for more.
    /// `object` is kept. Clobbers the flags and the idiom scratch
    /// register.
    pub(crate) fn nil_fill(&mut self, object: Register, from: usize, count: usize) {
        if count == 0 {
            return;
        }
        let layout = crate::heap::Heap::machine_layout();
        let (scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        let nil = layout.nil_word;
        let first = from
            .checked_mul(8)
            .and_then(|bytes| i32::try_from(bytes).ok())
            .and_then(|bytes| bytes.checked_add(layout.fields_displacement))
            .expect("internal: an object's fields lie within 2 GiB of its start");
        let bytes = count
            .checked_mul(8)
            .and_then(|bytes| i32::try_from(bytes).ok())
            .and_then(|bytes| bytes.checked_add(first).map(|_| bytes))
            .expect("internal: an object's fields lie within 2 GiB of its start");
        let assembler = &mut self.assembler;
        if count <= NIL_STORES_IN_LINE {
            assembler.move_register(scratch, object);
            assembler.add(scratch, object_space);
            for index in 0..count {
                let index = i32::try_from(index).expect("internal: a few stores");
                let displacement = first + index * WORD_BYTES;
                assembler.store_immediate32(
                    Memory {
                        base: scratch,
                        displacement,
                    },
                    nil,
                );
            }
            return;
        }
        // The end, then `object` walked up to it field by field and back.
        assembler.move_register(scratch, object);
        assembler.add(scratch, object_space);
        assembler.add_immediate(scratch, first + bytes);
        assembler.add(object, object_space);
        assembler.add_immediate(object, first);
        let step = assembler.label();
        assembler.bind(step);
        assembler.store_immediate32(
            Memory {
                base: object,
                displacement: 0,
            },
            nil,
        );
        assembler.add_immediate(object, WORD_BYTES);
        assembler.compare(object, scratch);
        assembler.jump_if(Condition::Below, step);
        assembler.subtract(object, object_space);
        assembler.add_immediate(object, -(first + bytes));
    }

    /// Writes `nil` into every field of the object whose word is in
    /// `object` and whose block, its header included, takes the bytes in
    /// `bytes`, a header that holds its count: `nil_fill` for a count
    /// known only at run time, a loop that writes nothing for an object of
    /// no fields. `object` and `bytes` are kept. Clobbers the flags,
    /// `end` and the idiom scratch register.
    pub(crate) fn nil_fill_block(&mut self, object: Register, bytes: Register, end: Register) {
        debug_assert!(
            distinct(&[object, bytes, end, self.roles.idiom_scratch]),
            "internal: the fill's registers are distinct"
        );
        let layout = crate::heap::Heap::machine_layout();
        let (field, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        let assembler = &mut self.assembler;
        let (step, done) = (assembler.label(), assembler.label());
        assembler.move_register(end, object);
        assembler.add(end, object_space);
        assembler.move_register(field, end);
        assembler.add(end, bytes);
        assembler.add_immediate(field, layout.fields_displacement);
        assembler.bind(step);
        assembler.compare(field, end);
        assembler.jump_if(Condition::AboveOrEqual, done);
        assembler.store_immediate32(
            Memory {
                base: field,
                displacement: 0,
            },
            layout.nil_word,
        );
        assembler.add_immediate(field, WORD_BYTES);
        assembler.jump(step);
        assembler.bind(done);
    }

    /// `result :=` a new `Array` of `size` `nil`s, as
    /// `collections::allocate` answers `Array new: size` with
    /// `Heap::allocate_nil_array`: bumped in eden through
    /// `bump_allocate`, which counts it, its header the `ArrayHeader` word
    /// with the count of its elements and its class word added, its class
    /// word `class`, and every element `nil`. Jumps to `decline`, nothing
    /// written but `result` and `scratch`, unless `class` is the kernel's
    /// `Array` class object (`MachineWord::BuiltinClassWord`) -- a compare
    /// of words that equals the leaf's test of the class object's builtin
    /// field only because the kernel's `Array` is the one class object
    /// whose builtin is `Array`'s -- and `size` a `SmallInteger` from 0
    /// to `MAX_INLINE_ARRAY_ELEMENTS`; and to `eden_full`, likewise, when
    /// eden has no room under its limit -- `decline` again for a row's
    /// stub, the exit that is no trap for optimized code's node.
    /// Every other case is the leaf's. The object is new, so its stores
    /// need no barrier. `class` and `size` are kept; clobbers the flags,
    /// `scratch` and the idiom scratch register.
    pub(crate) fn allocate_nil_array(
        &mut self,
        class: Register,
        size: Register,
        result: Register,
        scratch: [Register; 2],
        (decline, eden_full): (Label, Label),
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let [header, bytes] = scratch;
        debug_assert!(
            distinct(&[class, size, result, header, bytes, self.roles.idiom_scratch]),
            "internal: an Array's allocation's registers are distinct and none is the idiom scratch register"
        );
        debug_assert!(
            crate::heap::Heap::machine_block(MAX_INLINE_ARRAY_ELEMENTS + 1).inline
                && crate::heap::Heap::machine_block(MAX_INLINE_ARRAY_ELEMENTS + 1)
                    .overflow_word
                    .is_none(),
            "internal: the largest Array allocated inline is bumped without an overflow word"
        );
        debug_assert_eq!(
            crate::heap::Heap::machine_word_count_bits(1),
            1 << layout.word_count_shift,
            "internal: a header's count lies at the count's shift"
        );
        let largest = i32::try_from(MAX_INLINE_ARRAY_ELEMENTS)
            .expect("internal: the inline bound is a small count");
        // The machine words' address, read once for the class and the
        // header.
        self.load_machine_words(header);
        let assembler = &mut self.assembler;
        assembler.load(
            Width::Word64,
            result,
            Self::machine_word(header, MachineWord::BuiltinClassWord(BuiltinClass::Array)),
        );
        assembler.compare(class, result);
        assembler.jump_if(Condition::NotEqual, decline);
        // A `SmallInteger` from 0 to the bound: tagged, and its word at
        // most the bound's, unsigned, which a negative one's is not.
        assembler.test_immediate(size, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, decline);
        assembler.compare_immediate(
            size,
            (largest << layout.tag_bits) | layout.small_integer_tag,
        );
        assembler.jump_if(Condition::Above, decline);
        // The header: the `ArrayHeader` word, whose count is 0, with the
        // count of the words after it, the class word first, added; and
        // the block's bytes, the header and the class word included.
        assembler.move_register(bytes, size);
        assembler.shift_right_logical(bytes, layout.tag_bits);
        assembler.move_register(result, bytes);
        assembler.add_immediate(result, 1);
        assembler.shift_left(result, layout.word_count_shift);
        assembler.load(
            Width::Word64,
            header,
            Self::machine_word(header, MachineWord::ArrayHeader),
        );
        assembler.add(header, result);
        assembler.add_immediate(bytes, 2);
        assembler.shift_left(bytes, WORD_SHIFT);
        self.bump_allocate(
            result,
            ObjectSize::Register(bytes),
            header,
            class,
            eden_full,
        );
        self.nil_fill_block(result, bytes, header);
    }

    /// Jumps to `refused` unless the object `class` names -- an object,
    /// which the caller has checked -- is a class object whose instances
    /// `Heap::allocate_instance_with` makes as an ordinary instance would
    /// be made: its format a class object's, its builtin field and its
    /// value class refusal nil, both read afresh, as
    /// `allocate_for_factory` reads them at every instantiation; then
    /// `header :=` the instance header word the application id table
    /// records for its application (`heap/application_ids.rs`), and a jump
    /// to `refused` for an application the table does not record or whose
    /// word is 0. Clobbers the flags and the idiom scratch register.
    pub(crate) fn load_instance_header(
        &mut self,
        class: Register,
        header: Register,
        refused: Label,
    ) {
        debug_assert!(
            distinct(&[class, header, self.roles.idiom_scratch]),
            "internal: the instance header's registers are distinct"
        );
        let layout = crate::heap::Heap::machine_layout();
        let (object_space, scratch) = (self.roles.object_space, self.roles.idiom_scratch);
        let field = |displacement| Memory {
            base: header,
            displacement,
        };
        let assembler = &mut self.assembler;
        assembler.move_register(header, class);
        assembler.add(header, object_space);
        // The format first: only a class object has the fields read next.
        assembler.load(Width::Word64, scratch, field(layout.header_displacement));
        assembler.and_immediate(scratch, layout.instance_format_bits);
        assembler.compare_immediate(scratch, layout.class_format);
        assembler.jump_if(Condition::NotEqual, refused);
        for displacement in [
            layout.builtin_displacement,
            layout.value_class_refusal_displacement,
        ] {
            assembler.load(Width::Word64, scratch, field(displacement));
            assembler.compare_immediate(scratch, layout.nil_word);
            assembler.jump_if(Condition::NotEqual, refused);
        }
        self.load_application_word(header, class);
        let assembler = &mut self.assembler;
        assembler.test_immediate(header, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, refused);
        assembler.shift_right_arithmetic(header, layout.tag_bits);
        self.load_application_row(header, refused);
        let assembler = &mut self.assembler;
        assembler.load(
            Width::Word64,
            header,
            Memory {
                base: header,
                displacement: layout.application_instance_header_displacement,
            },
        );
        assembler.compare_immediate(header, 0);
        assembler.jump_if(Condition::Equal, refused);
    }

    /// Stores `value` into the word at `displacement` from the offset of
    /// the object `holder` names, an object machine code did not just
    /// allocate, then applies the write barrier as `Heap::write_barrier`
    /// does (`barrier`). Clobbers the flags, `scratch` and, on the path
    /// that calls the leaf, every scratch register but `holder`, as every
    /// leaf call does.
    pub(crate) fn store_with_barrier(
        &mut self,
        holder: Register,
        displacement: i32,
        value: Register,
        scratch: Register,
    ) {
        debug_assert!(
            holder != value && holder != scratch && value != scratch,
            "internal: a barrier's registers are distinct"
        );
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, holder);
        assembler.add(scratch, object_space);
        assembler.store(
            Width::Word64,
            Memory {
                base: scratch,
                displacement,
            },
            value,
        );
        self.barrier(holder, value, scratch, true);
    }

    /// `store_with_barrier`, into the word at `target`, an address inside
    /// the object `holder` names that the caller computed -- an element
    /// or a field at an index known only at run time. `target`'s base is
    /// kept on the straight line; clobbers what `store_with_barrier` does.
    pub(crate) fn store_with_barrier_at(
        &mut self,
        holder: Register,
        target: Memory,
        value: Register,
        scratch: Register,
    ) {
        debug_assert!(
            holder != value
                && holder != scratch
                && value != scratch
                && target.base != scratch
                && target.base != value,
            "internal: a barrier's registers are distinct"
        );
        self.assembler.store(Width::Word64, target, value);
        self.barrier(holder, value, scratch, false);
    }

    /// The write barrier after `value` was stored into the object
    /// `holder` names, with Cog's early outs in its order
    /// (`genStoreCheckReceiverReg:valueReg:scratchReg:inFrame:`): a
    /// `value` that names no object -- an immediate, `nil` among the
    /// constants, or the word 0 -- a young `holder`, an old `value`, and a
    /// `holder` whose remembered bit is set already. Only a store that
    /// passes all four calls the leaf that remembers `holder`
    /// (`Leaf::Remember`, `Heap::remember`), out of line, which answers
    /// `holder` again, so that `holder` is kept on both paths and `value`
    /// on the straight line. `scratch` holds `holder`'s address when
    /// `holds_holder_address` says so, and is computed afresh otherwise,
    /// past the three early outs that need no header.
    fn barrier(
        &mut self,
        holder: Register,
        value: Register,
        scratch: Register,
        holds_holder_address: bool,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        let (remember, done) = (assembler.label(), assembler.label());
        assembler.test_immediate(value, layout.tag_mask);
        assembler.jump_if(Condition::NotEqual, done);
        assembler.compare_immediate(value, 0);
        assembler.jump_if(Condition::Equal, done);
        assembler.compare_immediate(holder, layout.nursery_end);
        assembler.jump_if(Condition::Below, done);
        assembler.compare_immediate(value, layout.nursery_end);
        assembler.jump_if(Condition::AboveOrEqual, done);
        if !holds_holder_address {
            assembler.move_register(scratch, holder);
            assembler.add(scratch, object_space);
        }
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.header_displacement,
            },
        );
        assembler.test_immediate_with_width(Width::Word32, scratch, layout.remembered_bit);
        assembler.jump_if(Condition::Equal, remember);
        assembler.bind(done);
        self.call_leaf_out_of_line(
            remember,
            super::leaves::Leaf::Remember.index(),
            [
                LeafArgument::Register(holder),
                LeafArgument::Immediate(0),
                LeafArgument::Immediate(0),
            ],
            holder,
            done,
        );
    }

    /// Jumps to `failed` unless `object` holds an object of an `Array`'s
    /// format (`Format::IndexablePointers`) with an element `index`, as
    /// `Heap::array_element` and `Heap::array_set_element` find it: what
    /// `interpreter::locals::load_vector` and `store_vector` check of an
    /// indirection vector before they read or write it. The count is the
    /// header's, or the overflow word's when the header says it is there.
    /// `object` is kept; clobbers the flags and `scratch`.
    pub(crate) fn check_array_index(
        &mut self,
        object: Register,
        index: u16,
        scratch: Register,
        failed: Label,
    ) {
        debug_assert!(object != scratch, "internal: the check keeps its object");
        let object_space = self.roles.object_space;
        let layout = crate::heap::Heap::machine_layout();
        // The words after the header an element `index` needs: the class
        // word and the elements up to it.
        let needed = i32::from(index) + 2;
        self.jump_unless_object_word(object, failed);
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, object);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.header_displacement,
            },
        );
        self.jump_unless_format(scratch, layout.indexable_pointers_format, failed);
        self.assembler
            .shift_right_logical(scratch, layout.word_count_shift);
        // A count in the overflow word is at least the header's mark, so
        // when that is past `needed` the header's alone decides.
        if needed >= layout.word_count_overflow {
            self.load_overflow_count(object, scratch);
        }
        let assembler = &mut self.assembler;
        assembler.compare_immediate(scratch, needed);
        assembler.jump_if(Condition::Below, failed);
    }

    /// Jumps to `failed` unless the header word in `header` is of exactly
    /// the format whose bits are `format`, one bit of the format's five
    /// set: two tests, which keep `header`, where a mask would clobber it.
    /// Clobbers the flags.
    fn jump_unless_format(&mut self, header: Register, format: i32, failed: Label) {
        let layout = crate::heap::Heap::machine_layout();
        debug_assert!(
            format.count_ones() == 1 && format & !layout.instance_format_bits == 0,
            "internal: the format tested is one bit of the format's"
        );
        let assembler = &mut self.assembler;
        assembler.test_immediate(header, layout.instance_format_bits & !format);
        assembler.jump_if(Condition::NotEqual, failed);
        assembler.test_immediate(header, format);
        assembler.jump_if(Condition::Equal, failed);
    }

    /// Jumps to `failed` unless the word in `value` names an object whose
    /// header's format bits are `format`'s, as `Heap::object_frame` and
    /// the closure accessors tell a frame object and a closure: an
    /// immediate, `nil` among them, jumps too. `value` is kept; clobbers
    /// the flags and `scratch`.
    pub(crate) fn jump_unless_object_of_format(
        &mut self,
        value: Register,
        format: i32,
        scratch: Register,
        failed: Label,
    ) {
        debug_assert!(value != scratch, "internal: the check keeps its value");
        let layout = crate::heap::Heap::machine_layout();
        self.jump_unless_object_word(value, failed);
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, value);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.header_displacement,
            },
        );
        assembler.and_immediate(scratch, layout.instance_format_bits);
        assembler.compare_immediate(scratch, format);
        assembler.jump_if(Condition::NotEqual, failed);
    }

    /// Jumps to `undecided` where `left == right`, two different words,
    /// is not `false` by the words alone, as `future::declines_for_a_future`
    /// decides it: where either names a future, for which the leaf
    /// declines. `object_class::identical` answers `true` for two different
    /// words only for two boxed floats of the same bits, and no float
    /// reaches this row's `==` on its left: every number is a `Value`, whose
    /// `==` is `=` (`Kernel.ns`; pinned by `builtin_object_inheritance.rs`'s
    /// `every_number_and_string_compares_identity_by_values_equality`).
    /// Two different immediates are never identical. `left` and `right`
    /// are kept; clobbers the flags, `scratch` and `machine_words`.
    pub(crate) fn jump_if_identity_undecided(
        &mut self,
        (left, right): (Register, Register),
        (scratch, machine_words): (Register, Register),
        undecided: Label,
    ) {
        debug_assert!(
            distinct(&[left, right, scratch, machine_words]),
            "internal: an identity's registers are distinct"
        );
        let (right_checked, decided) = (self.assembler.label(), self.assembler.label());
        self.load_machine_words(machine_words);
        let future_class = MacroAssembler::machine_word(machine_words, MachineWord::FutureClass);
        self.jump_unless_object_word(left, right_checked);
        self.jump_if_future(left, scratch, future_class, undecided);
        self.assembler.bind(right_checked);
        self.jump_unless_object_word(right, decided);
        self.jump_if_future(right, scratch, future_class, undecided);
        self.assembler.bind(decided);
    }

    /// `answer :=` whether the receiver in `receiver` equals the argument
    /// in `argument` by `Value>>=`, for a receiver that is `nil`, `true`
    /// or `false`, as `builtins::value`'s `constant_identity` and
    /// `future::declines_for_a_future` decide it together: `true` for the
    /// same word, `false` for any other immediate and for an object of
    /// another application. Jumps to `undecided` for every other receiver,
    /// and for an argument the leaf decides otherwise -- a future, which
    /// may stand for the receiver, and an object whose dispatch id is the
    /// receiver's, an instance of the constant's own class (`UndefinedObject
    /// new`), which the leaf's walk compares by its state -- having
    /// written nothing but `answer`, the flags, `scratch`, `machine_words`
    /// and the idiom scratch register. `receiver` and `argument` are kept.
    pub(crate) fn constant_identity(
        &mut self,
        (receiver, argument, answer): (Register, Register, Register),
        (scratch, machine_words): (Register, Register),
        undecided: Label,
    ) {
        debug_assert!(
            distinct(&[
                receiver,
                argument,
                answer,
                scratch,
                machine_words,
                self.roles.idiom_scratch
            ]),
            "internal: a constant identity's registers are distinct"
        );
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        self.jump_unless_constant(receiver, undecided);
        let assembler = &mut self.assembler;
        let done = assembler.label();
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(true).bits());
        assembler.compare(argument, receiver);
        assembler.jump_if(Condition::Equal, done);
        // An identical argument is the same word: what is left is unequal
        // unless it is an object the leaf has to see.
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(false).bits());
        self.jump_unless_object_word(argument, done);
        self.load_machine_words(machine_words);
        let future_class = MacroAssembler::machine_word(machine_words, MachineWord::FutureClass);
        self.jump_if_future(argument, scratch, future_class, undecided);
        // The receiver's dispatch id, an immediate's machine word, against
        // the argument's header guard.
        self.load_guard(machine_words, receiver);
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, argument);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.header_displacement,
            },
        );
        assembler.and_immediate(scratch, layout.guard_mask);
        assembler.compare(scratch, machine_words);
        assembler.jump_if(Condition::Equal, undecided);
        assembler.bind(done);
    }

    /// `answer :=` whether the receiver in `receiver` is identical to the
    /// argument in `argument` by `Object>>==`, as `object_class::identical`
    /// and `future::declines_for_a_future` decide it together: `true` for
    /// the same word, `false` for two different words neither of which
    /// names a future (`jump_if_identity_undecided`, which says why two
    /// boxed floats never reach it). Jumps to `undecided` for a future on
    /// either side, which may stand for the other, having written nothing
    /// but `answer`, the flags, `scratch` and `machine_words`. `receiver`
    /// and `argument` are kept.
    pub(crate) fn object_identity(
        &mut self,
        (receiver, argument, answer): (Register, Register, Register),
        (scratch, machine_words): (Register, Register),
        undecided: Label,
    ) {
        debug_assert!(
            distinct(&[receiver, argument, answer, scratch, machine_words]),
            "internal: an identity's registers are distinct"
        );
        let assembler = &mut self.assembler;
        let done = assembler.label();
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(true).bits());
        assembler.compare(argument, receiver);
        assembler.jump_if(Condition::Equal, done);
        self.jump_if_identity_undecided((receiver, argument), (scratch, machine_words), undecided);
        let assembler = &mut self.assembler;
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(false).bits());
        assembler.bind(done);
    }

    /// `answer :=` whether the receiver in `receiver` equals the argument
    /// in `argument` by `Symbol>>=`, as `builtins::text`'s `Equal` arm and
    /// `future::declines_for_a_future` decide it together, for a receiver
    /// that is a Symbol as `Heap::is_symbol` tells one -- a String's format
    /// and the class whose builtin field is `Symbol`'s: `true` for the same
    /// word, `false` for any other word that names no future, a String of
    /// the same text included, since a Symbol is canonical. Jumps to
    /// `undecided` for every other receiver, which the leaf declines, and
    /// for a future argument, which may stand for the receiver, having
    /// written nothing but `answer`, the flags, `scratch` and
    /// `machine_words`. `receiver` and `argument` are kept.
    pub(crate) fn symbol_equality(
        &mut self,
        (receiver, argument, answer): (Register, Register, Register),
        (scratch, machine_words): (Register, Register),
        undecided: Label,
    ) {
        debug_assert!(
            distinct(&[receiver, argument, answer, scratch, machine_words]),
            "internal: a symbol equality's registers are distinct"
        );
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        self.jump_unless_object_word(receiver, undecided);
        let assembler = &mut self.assembler;
        let (string, done) = (assembler.label(), assembler.label());
        assembler.move_register(scratch, receiver);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.header_displacement,
            },
        );
        let [(wide_mask, wide_format), (narrow_mask, narrow_format)] = layout.string_formats;
        assembler.move_register(answer, scratch);
        assembler.and_immediate(answer, wide_mask);
        assembler.compare_immediate(answer, wide_format);
        assembler.jump_if(Condition::Equal, string);
        assembler.and_immediate(scratch, narrow_mask);
        assembler.compare_immediate(scratch, narrow_format);
        assembler.jump_if(Condition::NotEqual, undecided);
        assembler.bind(string);
        // The class's builtin field, read afresh as every send reads it.
        assembler.move_register(scratch, receiver);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.class_word_displacement,
            },
        );
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.builtin_displacement,
            },
        );
        assembler.compare_immediate(scratch, layout.symbol_builtin_word);
        assembler.jump_if(Condition::NotEqual, undecided);
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(true).bits());
        assembler.compare(argument, receiver);
        assembler.jump_if(Condition::Equal, done);
        // A Symbol is canonical: another word is another Symbol, or no
        // Symbol, unless it is a future the leaf has to see through.
        assembler.move_immediate(answer, crate::heap::Immediate::boolean(false).bits());
        self.jump_unless_object_word(argument, done);
        self.load_machine_words(machine_words);
        let future_class = MacroAssembler::machine_word(machine_words, MachineWord::FutureClass);
        self.jump_if_future(argument, scratch, future_class, undecided);
        self.assembler.bind(done);
    }

    /// Jumps to `otherwise` unless the word in `value` is `nil`, `true` or
    /// `false`. `value` is kept; clobbers the flags.
    pub(crate) fn jump_unless_constant(&mut self, value: Register, otherwise: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let [false_word, true_word] = [false, true].map(|boolean| {
            i32::try_from(crate::heap::Immediate::boolean(boolean).bits())
                .expect("internal: a Boolean's word is a small immediate")
        });
        let assembler = &mut self.assembler;
        let constant = assembler.label();
        assembler.compare_immediate(value, layout.nil_word);
        assembler.jump_if(Condition::Equal, constant);
        assembler.compare_immediate(value, false_word);
        assembler.jump_if(Condition::Equal, constant);
        assembler.compare_immediate(value, true_word);
        assembler.jump_if(Condition::NotEqual, otherwise);
        assembler.bind(constant);
    }

    /// Jumps to `future` if the object `object` names is a future: its
    /// class word `FutureImplementation`'s, `future_class`, which no
    /// program can subclass. `object` is kept; clobbers the flags and
    /// `scratch`.
    fn jump_if_future(
        &mut self,
        object: Register,
        scratch: Register,
        future_class: Memory,
        future: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, object);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.class_word_displacement,
            },
        );
        assembler.compare_memory(scratch, future_class);
        assembler.jump_if(Condition::Equal, future);
    }

    /// `count :=` the count of the words after the header of the object
    /// `object` names -- its class word and its fields -- the header's,
    /// or the overflow word's when the header says it is there. `object`
    /// is kept; clobbers the flags.
    pub(crate) fn load_word_count(&mut self, object: Register, count: Register) {
        debug_assert!(object != count, "internal: the count keeps its object");
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(count, object);
        assembler.add(count, object_space);
        assembler.load(
            Width::Word64,
            count,
            Memory {
                base: count,
                displacement: layout.header_displacement,
            },
        );
        assembler.shift_right_logical(count, layout.word_count_shift);
        self.load_overflow_count(object, count);
    }

    /// `count :=` the count of the words after the header of the object
    /// `object` names, `count` holding the header's count when called:
    /// the overflow word's, below its mark, when the header's says it is
    /// there, and the header's otherwise. Clobbers the flags.
    fn load_overflow_count(&mut self, object: Register, count: Register) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        let in_header = assembler.label();
        assembler.compare_immediate(count, layout.word_count_overflow);
        assembler.jump_if(Condition::NotEqual, in_header);
        assembler.move_register(count, object);
        assembler.add(count, object_space);
        assembler.load(
            Width::Word64,
            count,
            Memory {
                base: count,
                displacement: layout.header_displacement - WORD_BYTES,
            },
        );
        // The overflow word's count lies below its mark.
        let mark_bits = 64 - layout.word_count_shift;
        assembler.shift_left(count, mark_bits);
        assembler.shift_right_logical(count, mark_bits);
        assembler.bind(in_header);
    }

    /// `address :=` the address of the element the one-based `index`
    /// names of the `Array` `object` names, as `collections::element_at`
    /// and `element_at_put` find it: jumps to `failed`, nothing written,
    /// unless `object` names an object of an `Array`'s format
    /// (`Format::IndexablePointers`) and `index` holds a `SmallInteger`
    /// from 1 to its element count -- the header's count, or the overflow
    /// word's, less its class word. `object` is kept; clobbers the flags,
    /// `index` and the idiom scratch register.
    pub(crate) fn load_element_address(
        &mut self,
        object: Register,
        index: Register,
        address: Register,
        failed: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let (scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        debug_assert!(
            distinct(&[object, index, address, scratch]),
            "internal: an element's registers are distinct and none is the idiom scratch register"
        );
        self.jump_unless_object_word(object, failed);
        let assembler = &mut self.assembler;
        assembler.test_immediate(index, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, failed);
        assembler.move_register(address, object);
        assembler.add(address, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: address,
                displacement: layout.header_displacement,
            },
        );
        self.jump_unless_format(scratch, layout.indexable_pointers_format, failed);
        self.assembler
            .shift_right_logical(scratch, layout.word_count_shift);
        self.load_overflow_count(object, scratch);
        // The elements' bytes, the class word's taken off the count, and
        // the index's byte offset from the first element: a
        // `SmallInteger`'s word is its value times eight plus its tag, so
        // the word less eight and the tag is the offset, negative -- past
        // every offset, unsigned -- for an index below 1.
        let assembler = &mut self.assembler;
        assembler.shift_left(scratch, WORD_SHIFT);
        assembler.add_immediate(scratch, -WORD_BYTES);
        assembler.add_immediate(index, -(WORD_BYTES + layout.small_integer_tag));
        assembler.compare(index, scratch);
        assembler.jump_if(Condition::AboveOrEqual, failed);
        assembler.add(address, index);
        assembler.add_immediate(address, layout.fields_displacement);
    }

    /// `address :=` the address of the byte the one-based `index` names
    /// of the `ByteArray` `object` names, as `bytes::element_at` and
    /// `element_at_put` find it: jumps to `failed`, nothing written,
    /// unless `object` names an object of a ByteArray's format
    /// (`Format::AlignedBytes`) and `index` holds a `SmallInteger` from 1
    /// to its size -- its data words' bytes, counted from the header's
    /// count or the overflow word's, less the unused bytes of the last.
    /// The data begin at the first `byte_data_alignment` offset at or
    /// after field 0's, computed from the object's offset as
    /// `object::aligned_data_start` computes it, never stored, which is
    /// why every mover realigns them. `object` is kept; clobbers the
    /// flags, `index`, `size` and the idiom scratch register.
    pub(crate) fn load_byte_address(
        &mut self,
        object: Register,
        index: Register,
        address: Register,
        size: Register,
        failed: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let (scratch, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        debug_assert!(
            distinct(&[object, index, address, size, scratch]),
            "internal: a byte's registers are distinct and none is the idiom scratch register"
        );
        self.jump_unless_object_word(object, failed);
        let assembler = &mut self.assembler;
        assembler.test_immediate(index, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, failed);
        assembler.move_register(address, object);
        assembler.add(address, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: address,
                displacement: layout.header_displacement,
            },
        );
        // Each bit of the format's code a ByteArray's codes share, tested
        // alone, so that the header is kept.
        let format = layout.aligned_bytes_format;
        let low_bit = format.isolate_lowest_one();
        for bit in [low_bit, format & !low_bit] {
            assembler.test_immediate(scratch, bit);
            assembler.jump_if(Condition::Equal, failed);
        }
        assembler.move_register(size, scratch);
        assembler.shift_right_logical(size, layout.unused_bytes_shift);
        assembler.and_immediate(size, layout.unused_bytes_mask);
        assembler.shift_right_logical(scratch, layout.word_count_shift);
        self.load_overflow_count(object, scratch);
        // The size: the data words' bytes less the unused ones; and the
        // index's position, below 0 -- past every size, unsigned -- for an
        // index below 1.
        let assembler = &mut self.assembler;
        assembler.shift_left(scratch, WORD_SHIFT);
        assembler.add_immediate(scratch, -layout.byte_data_reserve_bytes);
        assembler.subtract(scratch, size);
        assembler.shift_right_arithmetic(index, layout.tag_bits);
        assembler.add_immediate(index, -1);
        assembler.compare(index, scratch);
        assembler.jump_if(Condition::AboveOrEqual, failed);
        // The data's offset: field 0's rounded up to the alignment.
        let alignment = layout.byte_data_alignment;
        assembler.move_register(address, object);
        assembler.add_immediate(address, layout.fields_displacement + alignment - 1);
        assembler.and_immediate(address, -alignment);
        assembler.add(address, object_space);
        assembler.add(address, index);
    }

    /// `size :=` the element count of the `Array` `object` names, as the
    /// `SmallInteger` `collections::size` answers it: jumps to `failed`,
    /// nothing written, unless `object` names an object of an `Array`'s
    /// format (`Format::IndexablePointers`), which is all the leaf asks --
    /// the header's count, or the overflow word's, less its class word.
    /// `object` is kept; clobbers the flags and the idiom scratch
    /// register.
    pub(crate) fn load_array_size(&mut self, object: Register, size: Register, failed: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let scratch = self.roles.idiom_scratch;
        debug_assert!(
            distinct(&[object, size, scratch]),
            "internal: a size's registers are distinct and none is the idiom scratch register"
        );
        self.load_object_header(object, scratch, failed);
        self.jump_unless_format(scratch, layout.indexable_pointers_format, failed);
        self.assembler
            .shift_right_logical(scratch, layout.word_count_shift);
        self.load_overflow_count(object, scratch);
        let assembler = &mut self.assembler;
        assembler.move_register(size, scratch);
        assembler.add_immediate(size, -1);
        assembler.shift_left(size, layout.tag_bits);
        self.tag_small_integer(size);
    }

    /// `size :=` the code points of the String or Symbol `object` names,
    /// a byte string or a wide one, as the `SmallInteger`
    /// `builtins::text`'s `Size` arm answers it: jumps to `failed`,
    /// having written nothing but `size`, unless `object` names an object
    /// of a string's format, which is all the leaf asks
    /// (`Heap::string_size`). `object` is kept; clobbers the flags and
    /// the idiom scratch register.
    pub(crate) fn load_string_size(&mut self, object: Register, size: Register, failed: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let scratch = self.roles.idiom_scratch;
        debug_assert!(
            distinct(&[object, size, scratch]),
            "internal: a size's registers are distinct and none is the idiom scratch register"
        );
        self.load_object_header(object, scratch, failed);
        let (wide, counted) = (self.assembler.label(), self.assembler.label());
        self.branch_on_string_format(scratch, size, wide, failed);
        let [wide_units, byte_units] = layout.string_units;
        self.count_code_points(object, scratch, size, byte_units);
        self.assembler.jump(counted);
        self.assembler.bind(wide);
        self.count_code_points(object, scratch, size, wide_units);
        let assembler = &mut self.assembler;
        assembler.bind(counted);
        assembler.move_register(size, scratch);
        assembler.shift_left(size, layout.tag_bits);
        self.tag_small_integer(size);
    }

    /// `code_point :=` the code point the one-based `index` names of the
    /// String or Symbol `object` names, as the `SmallInteger`
    /// `builtins::text`'s `ElementAt` arm answers it: jumps to `failed`,
    /// having written nothing but `index`, `address` and `code_point`,
    /// unless `object` names an object of a string's format and `index`
    /// holds a `SmallInteger` from 1 to its size, as the leaf, which
    /// raises for every other index, finds it. A byte string's unit is its
    /// byte, a wide one's a 32-bit half of a word, the low half first, as
    /// `PackedString::code_point_at` reads them, at the addresses a
    /// little-endian machine -- every target with a JIT -- holds them at.
    /// `object` is kept; clobbers the flags, `index`, `address` and the
    /// idiom scratch register.
    pub(crate) fn load_code_point(
        &mut self,
        object: Register,
        index: Register,
        (address, code_point): (Register, Register),
        failed: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let scratch = self.roles.idiom_scratch;
        debug_assert!(
            distinct(&[object, index, address, code_point, scratch]),
            "internal: a code point's registers are distinct and none is the idiom scratch register"
        );
        self.load_object_header(object, scratch, failed);
        let assembler = &mut self.assembler;
        assembler.test_immediate(index, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, failed);
        let (wide, read) = (assembler.label(), assembler.label());
        self.branch_on_string_format(scratch, code_point, wide, failed);
        let [wide_units, byte_units] = layout.string_units;
        for (units, width) in [(byte_units, Width::Byte), (wide_units, Width::Word32)] {
            if width == Width::Word32 {
                self.assembler.bind(wide);
            }
            self.count_code_points(object, scratch, code_point, units);
            // The index's position, below 0 -- past every size, unsigned --
            // for an index below 1, and its unit's byte offset: a word's
            // bytes over the units it holds.
            let assembler = &mut self.assembler;
            assembler.shift_right_arithmetic(index, layout.tag_bits);
            assembler.add_immediate(index, -1);
            assembler.compare(index, scratch);
            assembler.jump_if(Condition::AboveOrEqual, failed);
            let unit_bytes_shift = WORD_SHIFT - units.0;
            if unit_bytes_shift > 0 {
                assembler.shift_left(index, unit_bytes_shift);
            }
            assembler.move_register(address, object);
            assembler.add(address, self.roles.object_space);
            assembler.add(address, index);
            assembler.load(
                width,
                code_point,
                Memory {
                    base: address,
                    displacement: layout.fields_displacement,
                },
            );
            if width == Width::Byte {
                assembler.jump(read);
            }
        }
        let assembler = &mut self.assembler;
        assembler.bind(read);
        assembler.shift_left(code_point, layout.tag_bits);
        self.tag_small_integer(code_point);
    }

    /// `result :=` a new `String` of the code points of the String or
    /// Symbol `receiver` names followed by those of the one `argument`
    /// names, as `builtins::text`'s `Concatenate` arm answers it with
    /// `CodePoints::concatenate` and `Heap::allocate_string`: wide exactly
    /// when either operand is, which keeps the width canonical without a
    /// scan, since only a string holding a code point past U+00FF is wide;
    /// bumped in eden through `bump_allocate`, which counts it, its header
    /// the `ByteStringHeader` or `WideStringHeader` word with its word
    /// count and the unused units of its last word added, its class word
    /// the `String` class's (`MachineWord::BuiltinClassWord`), so that a
    /// Symbol's `,` answers a String as the leaf's does. Every field word
    /// is written and the last word's unused units are zero, which
    /// `PackedString::same_text`'s comparison of the words relies on.
    /// Jumps to `decline`, nothing written but `result`, `scratch` and the
    /// idiom scratch register, unless both name objects of a string's
    /// format -- all the leaf asks of them, their classes unread -- and the
    /// result needs at most `MAX_INLINE_STRING_WORDS` words, a String
    /// whose header holds its count; it also jumps there when eden has no
    /// room under its limit. Every other case is the leaf's, which
    /// allocates, raises or declines. The object is new, so its stores need
    /// no barrier. `receiver` and `argument` are kept; clobbers the flags,
    /// `scratch` and the idiom scratch register.
    pub(crate) fn concatenate_strings(
        &mut self,
        (receiver, argument, result): (Register, Register, Register),
        scratch: [Register; 5],
        decline: Label,
    ) {
        let [receiver_units, argument_units, spare, ..] = scratch;
        debug_assert!(
            crate::heap::Heap::machine_block(MAX_INLINE_STRING_WORDS + 1).inline
                && crate::heap::Heap::machine_block(MAX_INLINE_STRING_WORDS + 1)
                    .overflow_word
                    .is_none(),
            "internal: the largest String concatenated inline is bumped without an overflow word"
        );
        debug_assert!(
            distinct(&[
                receiver,
                argument,
                result,
                scratch[0],
                scratch[1],
                scratch[2],
                scratch[3],
                scratch[4],
                self.roles.idiom_scratch,
            ]),
            "internal: a concatenation's registers are distinct and none is the idiom scratch register"
        );
        // A path per pair of widths, so that each copies its units at
        // widths it knows: the receiver's units counted and its width
        // branched on, then the argument's.
        let (receiver_wide, done) = (self.assembler.label(), self.assembler.label());
        self.load_object_header(receiver, receiver_units, decline);
        self.branch_on_string_format(receiver_units, spare, receiver_wide, decline);
        for receiver_width in [StringWidth::Byte, StringWidth::Wide] {
            if receiver_width == StringWidth::Wide {
                self.assembler.bind(receiver_wide);
            }
            self.count_code_points(receiver, receiver_units, spare, receiver_width.units());
            let argument_wide = self.assembler.label();
            self.load_object_header(argument, argument_units, decline);
            self.branch_on_string_format(argument_units, spare, argument_wide, decline);
            for argument_width in [StringWidth::Byte, StringWidth::Wide] {
                if argument_width == StringWidth::Wide {
                    self.assembler.bind(argument_wide);
                }
                self.count_code_points(argument, argument_units, spare, argument_width.units());
                self.join_strings(
                    [(receiver, receiver_width), (argument, argument_width)],
                    result,
                    scratch,
                    decline,
                );
                self.assembler.jump(done);
            }
        }
        self.assembler.bind(done);
    }

    /// `concatenate_strings`' path for one pair of widths: `operands` the
    /// receiver's and the argument's words and widths, the counts of their
    /// code points in `scratch`'s first two registers. The receiver's words
    /// are copied word by word when the result has its width, its last
    /// word's unused units zero; every other unit -- the argument's, and
    /// each of a byte receiver's widened into a wide result -- unit by
    /// unit, loaded at its width and stored at the result's; and the
    /// result's last word is zeroed before either copy, so that whatever
    /// no unit is stored over in it is zero.
    fn join_strings(
        &mut self,
        operands: [(Register, StringWidth); 2],
        result: Register,
        scratch: [Register; 5],
        decline: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let [(receiver, receiver_width), (argument, argument_width)] = operands;
        let [receiver_units, argument_units, bytes, header, class_word] = scratch;
        let (unit, object_space) = (self.roles.idiom_scratch, self.roles.object_space);
        let width = if receiver_width == StringWidth::Wide || argument_width == StringWidth::Wide {
            StringWidth::Wide
        } else {
            StringWidth::Byte
        };
        let (units_shift, _) = width.units();
        let last_unit = (1 << units_shift) - 1;
        let largest = i32::try_from(MAX_INLINE_STRING_WORDS << units_shift)
            .expect("internal: the inline bound is a small count");
        let assembler = &mut self.assembler;
        // The result's code points, at most what the inline bound's words
        // hold, unsigned.
        assembler.move_register(bytes, receiver_units);
        assembler.add(bytes, argument_units);
        assembler.compare_immediate(bytes, largest);
        assembler.jump_if(Condition::Above, decline);
        // Its words, the code points rounded up to a word's; and the units
        // its last word leaves unused, the last unit's index less the
        // rounded count's remainder, at the unused units' shift.
        assembler.add_immediate(bytes, last_unit);
        assembler.move_register(header, bytes);
        assembler.and_immediate(header, last_unit);
        assembler.xor_immediate(header, last_unit);
        assembler.shift_left(header, layout.unused_bytes_shift);
        assembler.shift_right_logical(bytes, units_shift);
        // The header: the width's header word, whose count is 0 and whose
        // unused units are none, with the unused units and the count of the
        // words after it, the class word first, added; and the block's
        // bytes, the header and the class word included.
        assembler.add_immediate(bytes, 1);
        assembler.move_register(class_word, bytes);
        assembler.shift_left(class_word, layout.word_count_shift);
        assembler.add(header, class_word);
        assembler.add_immediate(bytes, 1);
        assembler.shift_left(bytes, WORD_SHIFT);
        self.load_machine_words(class_word);
        let assembler = &mut self.assembler;
        assembler.load(
            Width::Word64,
            unit,
            Self::machine_word(class_word, width.header_word()),
        );
        assembler.add(header, unit);
        assembler.load(
            Width::Word64,
            class_word,
            Self::machine_word(
                class_word,
                MachineWord::BuiltinClassWord(BuiltinClass::String),
            ),
        );
        self.bump_allocate(
            result,
            ObjectSize::Register(bytes),
            header,
            class_word,
            decline,
        );
        // The last word zeroed, unless the result has no words: its block
        // is then the header and the class word alone.
        let assembler = &mut self.assembler;
        let zeroed = assembler.label();
        assembler.compare_immediate(bytes, 2 * WORD_BYTES);
        assembler.jump_if(Condition::Equal, zeroed);
        assembler.move_register(header, result);
        assembler.add(header, object_space);
        assembler.add(header, bytes);
        assembler.add_immediate(header, -WORD_BYTES);
        assembler.store_immediate32(word_at(header), 0);
        assembler.bind(zeroed);
        // The receiver's units from the result's field 0: its words, or
        // each byte widened.
        let fields = layout.fields_displacement;
        let (source, destination, end) = (header, class_word, bytes);
        for (register, object) in [(source, receiver), (destination, result)] {
            assembler.move_register(register, object);
            assembler.add(register, object_space);
            assembler.add_immediate(register, fields);
        }
        assembler.move_register(end, receiver_units);
        shift_left_by(assembler, end, receiver_width.unit_bytes_shift());
        let widths = if receiver_width == width {
            assembler.add_immediate(end, WORD_BYTES - 1);
            assembler.and_immediate(end, -WORD_BYTES);
            (Width::Word64, Width::Word64)
        } else {
            (receiver_width.unit(), width.unit())
        };
        assembler.add(end, source);
        self.copy_units((source, destination, end), unit, widths);
        // The argument's units from the result's unit at the receiver's
        // size, which a copy by words has passed.
        let assembler = &mut self.assembler;
        assembler.move_register(destination, receiver_units);
        shift_left_by(assembler, destination, width.unit_bytes_shift());
        assembler.add(destination, result);
        assembler.add(destination, object_space);
        assembler.add_immediate(destination, fields);
        assembler.move_register(source, argument);
        assembler.add(source, object_space);
        assembler.add_immediate(source, fields);
        assembler.move_register(end, argument_units);
        shift_left_by(assembler, end, argument_width.unit_bytes_shift());
        assembler.add(end, source);
        self.copy_units(
            (source, destination, end),
            unit,
            (argument_width.unit(), width.unit()),
        );
    }

    /// Copies the units from the address in `source` up to the one in
    /// `end` to the address in `destination` on, one at a time: each
    /// loaded at `widths.0`, zero-extended, and stored at `widths.1` -- a
    /// unit or a word as it is, or a byte widened to a wide string's unit.
    /// Copies nothing when `source` is at `end` or past it. `end` is kept;
    /// advances `source` and `destination` past what it copied; clobbers
    /// the flags and `unit`.
    fn copy_units(
        &mut self,
        (source, destination, end): (Register, Register, Register),
        unit: Register,
        (load, store): (Width, Width),
    ) {
        debug_assert!(
            distinct(&[source, destination, end, unit]),
            "internal: a copy's registers are distinct"
        );
        let assembler = &mut self.assembler;
        let (step, done) = (assembler.label(), assembler.label());
        assembler.bind(step);
        assembler.compare(source, end);
        assembler.jump_if(Condition::AboveOrEqual, done);
        assembler.load(load, unit, word_at(source));
        assembler.store(store, word_at(destination), unit);
        assembler.add_immediate(source, width_bytes(load));
        assembler.add_immediate(destination, width_bytes(store));
        assembler.jump(step);
        assembler.bind(done);
    }

    /// `header :=` the header word of the object the word in `object`
    /// names; jumps to `failed`, nothing written, unless `object` holds an
    /// object's word. `object` is kept; clobbers the flags.
    fn load_object_header(&mut self, object: Register, header: Register, failed: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        self.jump_unless_object_word(object, failed);
        let assembler = &mut self.assembler;
        assembler.move_register(header, object);
        assembler.add(header, object_space);
        assembler.load(
            Width::Word64,
            header,
            Memory {
                base: header,
                displacement: layout.header_displacement,
            },
        );
    }

    /// Jumps to `wide` if the header word in `header` is a wide string's
    /// (`Format::ThirtyTwoBit`), goes on if it is a byte string's
    /// (`Format::Bytes`), and jumps to `failed` for every other format,
    /// as `PackedString::new` tells them (`MachineLayout::string_formats`).
    /// `header` is kept; clobbers the flags and `scratch`.
    fn branch_on_string_format(
        &mut self,
        header: Register,
        scratch: Register,
        wide: Label,
        failed: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let [(wide_mask, wide_format), (byte_mask, byte_format)] = layout.string_formats;
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, header);
        assembler.and_immediate(scratch, wide_mask);
        assembler.compare_immediate(scratch, wide_format);
        assembler.jump_if(Condition::Equal, wide);
        assembler.move_register(scratch, header);
        assembler.and_immediate(scratch, byte_mask);
        assembler.compare_immediate(scratch, byte_format);
        assembler.jump_if(Condition::NotEqual, failed);
    }

    /// `header :=` the code points of the string `object` names, its
    /// header word in `header` when called and `units` its format's
    /// (`MachineLayout::string_units`): its data words -- the header's
    /// count, or the overflow word's, less its class word -- times the
    /// units a word holds, less the unused units of the last, as
    /// `PackedString::new` counts them. Clobbers the flags and `unused`.
    fn count_code_points(
        &mut self,
        object: Register,
        header: Register,
        unused: Register,
        (units_shift, unused_mask): (u8, i32),
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let assembler = &mut self.assembler;
        assembler.move_register(unused, header);
        assembler.shift_right_logical(unused, layout.unused_bytes_shift);
        assembler.and_immediate(unused, unused_mask);
        assembler.shift_right_logical(header, layout.word_count_shift);
        self.load_overflow_count(object, header);
        let assembler = &mut self.assembler;
        assembler.add_immediate(header, -1);
        assembler.shift_left(header, units_shift);
        assembler.subtract(header, unused);
    }

    /// Jumps to `failed` unless `value` holds the word of an object: an
    /// object's tag, and not the word 0, which `Word::object_offset`
    /// refuses. Clobbers the flags.
    fn jump_unless_object_word(&mut self, value: Register, failed: Label) {
        self.jump_unless_object(value, failed);
        let assembler = &mut self.assembler;
        assembler.compare_immediate(value, 0);
        assembler.jump_if(Condition::Equal, failed);
    }

    /// Takes `exit(kind, program_counter)` at `label`, out of line: the
    /// target of a check's jump to `failed`.
    pub(crate) fn exit_at(&mut self, label: Label, kind: ExitKind, program_counter: u32) {
        self.push_cold_path(ColdPath::Exit {
            label,
            kind,
            program_counter,
        });
    }

    /// Adds one to the entry block's `BackEdges` when the code counts its
    /// back edges (`set_count_back_edges`), and emits nothing otherwise.
    /// Clobbers the flags and the idiom scratch register.
    pub(crate) fn count_back_edge(&mut self) {
        self.count(BlockWord::BackEdges);
    }

    /// Spends `amount` of the body's optimization budget
    /// (`heap/optimization_budgets.rs`): subtracts it from the word whose
    /// address the body's data word `word` holds, and out of line, when
    /// the word fell below zero, calls `Leaf::Budget` -- `Leaf::EntryBudget`
    /// for the spend at the body's entry, `spend` -- with the address,
    /// the frame's -- whose header names the key a method's body is
    /// optimized for (`jit::budget_spent`) -- and the code's own address,
    /// then goes on where the spend ends, since the leaf changes nothing
    /// the code reads, unless the leaf found an optimization due: then it
    /// takes the exit `ExitKind::BudgetSpent` at `program_counter`, where
    /// the interpreter goes on once the run loop has walked the stack for
    /// the frame to request (`jit::find_recompilee`) -- the walk no leaf
    /// may make. The spend comes before the instruction at
    /// `program_counter` and after every store of the one before it, so
    /// that the exit re-applies nothing. Clobbers the flags and the idiom
    /// scratch register.
    ///
    /// The data word names the row rather than the code holding a code
    /// id, since a full collection may free a code id and mint it again
    /// for another body: the JIT points the word at the body's row, and
    /// afresh after every full collection. Until it is pointed the word
    /// names the unpointed budget (`MachineWord::UnpointedBudget`), which
    /// is negative, so that the hot path is the load of the address, the
    /// subtract and one branch, with no test for a word naming none.
    ///
    /// # Panics
    ///
    /// On an amount past `i32::MAX`, which no body's length reaches: the
    /// compile refuses a body past `u16::MAX` instructions.
    pub(crate) fn spend_budget(
        &mut self,
        word: usize,
        amount: u32,
        program_counter: u32,
        spend: Spend,
    ) {
        let scratch = self.roles.idiom_scratch;
        let amount = i32::try_from(amount).expect("internal: a body's length fits an immediate");
        let (cold, rejoin) = (self.assembler.label(), self.assembler.label());
        self.load_body_word(scratch, word);
        self.assembler.subtract_from_memory(
            Memory {
                base: scratch,
                displacement: 0,
            },
            amount,
        );
        self.assembler.jump_if(Condition::Less, cold);
        self.assembler.bind(rejoin);
        self.push_cold_path(ColdPath::CheckedLeafCall {
            label: cold,
            call: InstructionLeaf {
                leaf: match spend {
                    Spend::Entry => super::leaves::Leaf::EntryBudget.index(),
                    Spend::BackJump => super::leaves::Leaf::Budget.index(),
                },
                arguments: [
                    LeafArgument::Register(scratch),
                    LeafArgument::Register(self.roles.frame),
                    LeafArgument::CodeAddress,
                ],
                handed: [None; LEAF_OPERAND_COUNT],
            },
            kind: ExitKind::BudgetSpent,
            program_counter,
            rejoin,
        });
    }

    /// Adds one to the entry block's `CompiledCalls` when the code counts
    /// (`set_count_back_edges`), and emits nothing otherwise. Clobbers the
    /// flags and the idiom scratch register.
    pub(crate) fn count_compiled_call(&mut self) {
        self.count(BlockWord::CompiledCalls);
    }

    /// Adds one to the entry block's `DispatchedCalls` when the code
    /// counts, and emits nothing otherwise. Clobbers the flags and the
    /// idiom scratch register.
    pub(crate) fn count_dispatched_call(&mut self) {
        self.count(BlockWord::DispatchedCalls);
    }

    /// Adds one to the block's `word` when the code counts.
    fn count(&mut self, word: BlockWord) {
        if !self.count_back_edges {
            return;
        }
        let scratch = self.roles.idiom_scratch;
        let count = self.block_word(word);
        self.assembler.load(Width::Word64, scratch, count);
        self.assembler.add_immediate(scratch, 1);
        self.assembler.store(Width::Word64, count, scratch);
    }

    /// `target :=` the machine words' address (`BlockWord::MachineWords`).
    /// Keeps the flags.
    pub(crate) fn load_machine_words(&mut self, target: Register) {
        let machine_words = self.block_word(BlockWord::MachineWords);
        self.assembler.load(Width::Word64, target, machine_words);
    }

    /// `destination :=` the class object of the builtin `class`, as the
    /// class word of an object stores it (`MachineWord::BuiltinClassWord`):
    /// what a builtin class's accessor answers. Keeps the flags.
    pub(crate) fn load_builtin_class(&mut self, destination: Register, class: BuiltinClass) {
        self.load_machine_words(destination);
        let word = Self::machine_word(destination, MachineWord::BuiltinClassWord(class));
        self.assembler.load(Width::Word64, destination, word);
    }

    /// The machine word `word`, given the machine words' address in
    /// `machine_words`.
    pub(crate) fn machine_word(machine_words: Register, word: MachineWord) -> Memory {
        Memory {
            base: machine_words,
            displacement: MachineWords::offset(word),
        }
    }

    /// `target :=` the guard a cell is compared with for the value in
    /// `value` (`interpreter::inline_cache::cells::Cell`), as
    /// `Heap::dispatch_id` finds it: an object's header word's low 22
    /// bits, an immediate's `MachineWord::ImmediateGuard`. Clobbers the
    /// flags and the idiom scratch register; `value` is kept.
    pub(crate) fn load_guard(&mut self, target: Register, value: Register) {
        let layout = crate::heap::Heap::machine_layout();
        self.load_by_tag(
            target,
            value,
            layout.header_displacement,
            MachineWord::ImmediateGuard(0),
            Some(layout.guard_mask),
        );
    }

    /// `target :=` the class object of the value in `value`, as the word
    /// a header place stores it (`Heap::store`), as `Mutator::class_of`
    /// finds it: an object's class word, an immediate's
    /// `MachineWord::ImmediateClass`. Clobbers the flags and the idiom
    /// scratch register; `value` is kept.
    pub(crate) fn load_class(&mut self, target: Register, value: Register) {
        let layout = crate::heap::Heap::machine_layout();
        self.load_by_tag(
            target,
            value,
            layout.class_word_displacement,
            MachineWord::ImmediateClass(0),
            None,
        );
    }

    /// `target :=` the word at `object_displacement` of the object `value`
    /// names, masked by `mask` when one is given; or, for an immediate,
    /// the machine word `first_immediate` is the first of a family of, at
    /// the immediate's index (`Value::immediate_index`).
    fn load_by_tag(
        &mut self,
        target: Register,
        value: Register,
        object_displacement: i32,
        first_immediate: MachineWord,
        mask: Option<i32>,
    ) {
        debug_assert!(
            target != value
                && target != self.roles.idiom_scratch
                && value != self.roles.idiom_scratch,
            "internal: the guard and class idioms keep their value and use the idiom scratch register"
        );
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let scratch = self.roles.idiom_scratch;
        let machine_words = self.block_word(BlockWord::MachineWords);
        let assembler = &mut self.assembler;
        let (immediate, have_index, done) =
            (assembler.label(), assembler.label(), assembler.label());
        assembler.test_immediate(value, layout.tag_mask);
        assembler.jump_if(Condition::NotEqual, immediate);
        assembler.move_register(target, value);
        assembler.add(target, object_space);
        assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement: object_displacement,
            },
        );
        if let Some(mask) = mask {
            assembler.and_immediate(target, mask);
        }
        assembler.jump(done);
        assembler.bind(immediate);
        // The immediate's index: a `SmallInteger`'s, a float's, else the
        // constant's payload.
        assembler.move_immediate(target, layout.small_integer_index);
        assembler.test_immediate(value, layout.small_integer_tag);
        assembler.jump_if(Condition::NotEqual, have_index);
        assembler.move_immediate(target, layout.small_float_index);
        assembler.test_immediate(value, layout.small_float_tag);
        assembler.jump_if(Condition::NotEqual, have_index);
        assembler.move_register(target, value);
        assembler.shift_right_arithmetic(target, layout.tag_bits);
        assembler.bind(have_index);
        assembler.shift_left(target, WORD_SHIFT);
        assembler.load(Width::Word64, scratch, machine_words);
        assembler.add(target, scratch);
        assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement: MachineWords::offset(first_immediate),
            },
        );
        assembler.bind(done);
    }

    /// Steps the class object in `class` up its superclass chain as many
    /// times as `level` says, counting `level` down to 0, as
    /// `inline_cache::level_above` steps it; jumps to `failed` when a
    /// superclass is missing before the level is reached, which makes the
    /// send a miss as it makes the interpreter's. Clobbers the flags.
    pub(crate) fn walk_superclasses(&mut self, class: Register, level: Register, failed: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        let (step, done) = (assembler.label(), assembler.label());
        assembler.bind(step);
        assembler.compare_immediate(level, 0);
        assembler.jump_if(Condition::Equal, done);
        assembler.add(class, object_space);
        assembler.load(
            Width::Word64,
            class,
            Memory {
                base: class,
                displacement: layout.superclass_displacement,
            },
        );
        assembler.test_immediate(class, layout.tag_mask);
        assembler.jump_if(Condition::NotEqual, failed);
        assembler.add_immediate(level, -1);
        assembler.jump(step);
        assembler.bind(done);
    }

    /// `target :=` §3.3's enclosing object at lexical `depth` of code that
    /// runs for `receiver` with `current_class` as its current class, as
    /// `dispatch::kth_enclosing_object` finds it from
    /// `LexicalOrigin::Class`, instruction for instruction: the receiver at
    /// depth 0; otherwise the walk out from the current class along the
    /// declaring-class fields, each level's enclosing-object field the
    /// object one step out, and `nil` where a level, or the object, is
    /// missing -- a top-level activation's, a module root's. Only the
    /// operand the depth asks for is read. Clobbers the flags and the idiom
    /// scratch register.
    pub(crate) fn load_enclosing_object(
        &mut self,
        target: Register,
        receiver: Operand,
        current_class: Operand,
        depth: u16,
    ) {
        if depth == 0 {
            self.load_operand(target, receiver);
            return;
        }
        self.load_operand(target, current_class);
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let scratch = self.roles.idiom_scratch;
        let assembler = &mut self.assembler;
        let (missing, done) = (assembler.label(), assembler.label());
        for step in 1..=depth {
            // The level: the current class, then each declaring class.
            assembler.test_immediate(target, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, missing);
            assembler.move_register(scratch, target);
            assembler.add(scratch, object_space);
            assembler.load(
                Width::Word64,
                target,
                Memory {
                    base: scratch,
                    displacement: layout.enclosing_displacement,
                },
            );
            assembler.test_immediate(target, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, missing);
            if step < depth {
                assembler.load(
                    Width::Word64,
                    target,
                    Memory {
                        base: scratch,
                        displacement: layout.declaring_class_displacement,
                    },
                );
            }
        }
        assembler.jump(done);
        assembler.bind(missing);
        assembler.move_immediate(target, crate::heap::Immediate::NIL.bits());
        assembler.bind(done);
    }

    /// `target :=` §5.9's N at lexical `depth` of code that runs with
    /// `current_class` as its current class, as
    /// `dispatch::kth_lexical_class` finds it from `LexicalOrigin::Class`,
    /// instruction for instruction: the class, then `depth` steps out along the
    /// declaring-class fields; a jump to `missing` where the chain is
    /// shorter, where the Rust answers `None`, with `target` then holding
    /// no class -- the word that ended the walk -- which the code at
    /// `missing` must not read. Clobbers the flags and, for a class in a
    /// slot, the idiom scratch register.
    pub(crate) fn load_lexical_class(
        &mut self,
        target: Register,
        current_class: Operand,
        depth: u16,
        missing: Label,
    ) {
        self.load_operand(target, current_class);
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        for _ in 0..depth {
            assembler.test_immediate(target, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, missing);
            assembler.add(target, object_space);
            assembler.load(
                Width::Word64,
                target,
                Memory {
                    base: target,
                    displacement: layout.declaring_class_displacement,
                },
            );
        }
        assembler.test_immediate(target, layout.tag_mask);
        assembler.jump_if(Condition::NotEqual, missing);
    }

    /// `target :=` S, the superclass of `current_class`, the current class
    /// of the code the send is in, as `interpreter::sends::super_start`
    /// finds it, exiting at the send, `program_counter`, where there is no
    /// current class or no superclass, so that the interpreter raises the
    /// error the uncached `super` send raises. Clobbers the flags and, for
    /// a class in a slot, the idiom scratch register.
    pub(crate) fn load_superclass(
        &mut self,
        target: Register,
        current_class: Operand,
        program_counter: u32,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        self.load_operand(target, current_class);
        self.assembler.test_immediate(target, layout.tag_mask);
        self.exit_if(Condition::NotEqual, ExitKind::Reexecute, program_counter);
        self.assembler.add(target, object_space);
        self.assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement: layout.superclass_displacement,
            },
        );
        self.assembler.test_immediate(target, layout.tag_mask);
        self.exit_if(Condition::NotEqual, ExitKind::Reexecute, program_counter);
    }

    /// Jumps to `missed` unless the guard of the value in `value`
    /// (`load_guard`) is the word at `cell_guard`, `guard` its register.
    /// Clobbers the flags and the idiom scratch register; `value` is kept.
    pub(crate) fn compare_receiver_guard(
        &mut self,
        guard: Register,
        value: Register,
        cell_guard: Memory,
        missed: Label,
    ) {
        self.load_guard(guard, value);
        self.assembler.compare_memory(guard, cell_guard);
        self.assembler.jump_if(Condition::NotEqual, missed);
    }

    /// `cell :=` the address of a site's cell, `offset` bytes past the site
    /// cells, whose address `cells` takes; both may be one register. The one
    /// way machine code names a site's cell: a slide of the sites rewrites
    /// the offset in place (`SitePlaceKind::Cell`). Keeps the flags.
    pub(crate) fn load_site_cell(&mut self, cell: Register, cells: Register, offset: u32) {
        let word = self.block_word(BlockWord::Cells);
        self.assembler.load(Width::Word64, cells, word);
        self.note_site_place(SitePlaceKind::Cell);
        self.assembler.add_rewritable(cell, cells, offset);
    }

    /// `target :=` `base` as a closure holds it, which a slide of the sites
    /// rewrites in place (`SitePlaceKind::ClosureBase`), but for
    /// `NOT_ASSIGNED`, which none moves.
    pub(crate) fn move_feedback_base(&mut self, target: Register, base: FeedbackBase) {
        match site_places::closure_base_word(base) {
            Some(word) => {
                self.note_site_place(SitePlaceKind::ClosureBase);
                self.assembler.move_rewritable(target, word);
            }
            None => self.assembler.move_immediate(
                target,
                crate::heap::Heap::machine_count_word(base.raw() as usize),
            ),
        }
    }

    /// Records the operation emitted next as a place a slide of the sites
    /// rewrites.
    fn note_site_place(&mut self, kind: SitePlaceKind) {
        let label = self.assembler.label();
        self.assembler.bind(label);
        self.site_places.push((label, kind));
    }

    /// `cell :=` the address of the initializer cell whose guard is the
    /// application word of the class object in `start`, which `guard`
    /// takes (`Heap::class_application_word`): the site's own cell, whose
    /// address `cell` holds before, where its guard is that word; else,
    /// where the site's cell names the cells of a site that holds several
    /// records (`initializers::SEVERAL_RECORDS`), `cells` the site cells'
    /// address, the first of them whose guard is, in their order, as
    /// `Mutator::initializer_hit` finds the record; a jump to `missed`
    /// otherwise. `start` and `cells` are kept; clobbers the flags and
    /// `level`.
    pub(crate) fn select_initializer_cell(
        &mut self,
        [cell, cells, guard, level]: [Register; 4],
        start: Register,
        missed: Label,
    ) {
        use crate::interpreter::inline_cache::{
            POLYMORPHIC_WIDTH, cells as cell_layout, initializers,
        };
        let cell_bytes = i32::try_from(cell_layout::CELL_BYTES)
            .expect("internal: a cell's size fits an immediate");
        let word = |base: Register, index: usize| Memory {
            base,
            displacement: i32::try_from(index)
                .ok()
                .and_then(|index| index.checked_mul(WORD_BYTES))
                .expect("internal: a cell's word lies within a load's reach"),
        };
        self.load_application_word(guard, start);
        let assembler = &mut self.assembler;
        let found = assembler.label();
        assembler.compare_memory(guard, word(cell, CELL_GUARD_WORD));
        assembler.jump_if(Condition::Equal, found);
        // `SEVERAL_RECORDS`, all ones, sign-extended from the immediate.
        assembler.load(Width::Word64, level, word(cell, CELL_CHAIN_START_WORD));
        assembler.compare_immediate(level, -1);
        assembler.jump_if(Condition::NotEqual, missed);
        assembler.load(Width::Word64, cell, word(cell, CELL_LEVEL_WORD));
        assembler.shift_right_logical(cell, initializers::LEVEL_ROOM_SHIFT);
        assembler.add(cell, cells);
        let slots: Vec<Label> = (0..POLYMORPHIC_WIDTH).map(|_| assembler.label()).collect();
        for (slot, label) in (0..).zip(&slots) {
            assembler.compare_memory(
                guard,
                Memory {
                    base: cell,
                    displacement: slot * cell_bytes,
                },
            );
            assembler.jump_if(Condition::Equal, *label);
        }
        assembler.jump(missed);
        for (slot, label) in (0..).zip(&slots).skip(1) {
            assembler.bind(*label);
            assembler.add_immediate(cell, slot * cell_bytes);
            assembler.jump(found);
        }
        assembler.bind(slots[0]);
        assembler.bind(found);
    }

    /// Jumps to `missed` unless every level of the initializer cell's walk
    /// reads, in the chain from the class object in `start`, as its walk
    /// holds it (`inline_cache::initializers::WalkedLevel`): `level` holds
    /// the cell's level word, whose walk's offset from the site cells in
    /// `send_cells` it reads -- 0 for a record without one -- and each
    /// level is found its steps above the one before, then its
    /// applied-clause word, the application word of the metaclass of the
    /// class its `<:` clause named -- or that field's `nil` -- its own
    /// metaclass's, and its superclass's application word --
    /// `VACANT_GUARD` for none -- compared with the walk's, until the
    /// walk's end (`cells::WALK_END`), so that a walk of any length is
    /// read in one loop. A class whose header is no metaclass of its own
    /// misses, as the walk never holds one. `start` and `level` are kept;
    /// clobbers the flags, `send_guard`, the idiom scratch register and
    /// `initializer_walk`.
    pub(crate) fn compare_initializer_walk(
        &mut self,
        start: Register,
        level: Register,
        missed: Label,
    ) {
        use crate::interpreter::inline_cache::{cells, initializers};
        let layout = crate::heap::Heap::machine_layout();
        let roles = self.roles;
        let [class, walk, word] = roles.initializer_walk;
        let (other, cells_register) = (roles.send_guard, roles.send_cells);
        let walk_word = |index: usize| Memory {
            base: walk,
            displacement: i32::try_from(index)
                .ok()
                .and_then(|index| index.checked_mul(WORD_BYTES))
                .expect("internal: a walk's word lies within a load's reach"),
        };
        let level_bytes = i32::try_from(cells::WALK_LEVEL_WORDS)
            .ok()
            .and_then(|words| words.checked_mul(WORD_BYTES))
            .expect("internal: a walked level's size fits an immediate");
        let assembler = &mut self.assembler;
        let (step, done) = (assembler.label(), assembler.label());
        assembler.move_register(walk, level);
        assembler.shift_right_logical(walk, initializers::LEVEL_ROOM_SHIFT);
        assembler.compare_immediate(walk, 0);
        assembler.jump_if(Condition::Equal, done);
        assembler.add(walk, cells_register);
        assembler.move_register(class, start);
        assembler.bind(step);
        assembler.load(Width::Word64, other, walk_word(cells::WALK_STEPS));
        // `WALK_END`, all ones, sign-extended from the immediate.
        assembler.compare_immediate(other, -1);
        assembler.jump_if(Condition::Equal, done);
        self.walk_superclasses(class, other, missed);
        self.load_class_word(word, class, layout.applied_clause_displacement);
        let assembler = &mut self.assembler;
        assembler.compare_memory(word, walk_word(cells::WALK_APPLIED));
        assembler.jump_if(Condition::NotEqual, missed);
        let named_read = assembler.label();
        self.load_class_word(word, class, layout.named_class_displacement);
        let assembler = &mut self.assembler;
        // `nil`, which the walk holds as it is where no class was named.
        assembler.test_immediate(word, layout.tag_mask);
        assembler.jump_if(Condition::NotEqual, named_read);
        self.load_metaclass_word(word, other, missed);
        let assembler = &mut self.assembler;
        assembler.bind(named_read);
        assembler.compare_memory(word, walk_word(cells::WALK_NAMED_METACLASS));
        assembler.jump_if(Condition::NotEqual, missed);
        assembler.move_register(word, class);
        self.load_metaclass_word(word, other, missed);
        let assembler = &mut self.assembler;
        assembler.compare_memory(word, walk_word(cells::WALK_METACLASS));
        assembler.jump_if(Condition::NotEqual, missed);
        let (has_superclass, superclass_read) = (assembler.label(), assembler.label());
        self.load_class_word(word, class, layout.superclass_displacement);
        let assembler = &mut self.assembler;
        assembler.test_immediate(word, layout.tag_mask);
        assembler.jump_if(Condition::Equal, has_superclass);
        assembler.move_immediate(word, cells::VACANT_GUARD);
        assembler.jump(superclass_read);
        assembler.bind(has_superclass);
        self.load_application_word(word, word);
        let assembler = &mut self.assembler;
        assembler.bind(superclass_read);
        assembler.compare_memory(word, walk_word(cells::WALK_SUPERCLASS));
        assembler.jump_if(Condition::NotEqual, missed);
        assembler.add_immediate(walk, level_bytes);
        assembler.jump(step);
        assembler.bind(done);
    }

    /// `target :=` the word at `displacement` of the class object in
    /// `class`. `target` may be `class`.
    fn load_class_word(&mut self, target: Register, class: Register, displacement: i32) {
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(target, class);
        assembler.add(target, object_space);
        assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement,
            },
        );
    }

    /// `class :=` the application word of the metaclass of the class
    /// object in `class` (`Heap::class_metaclass`): its header class, whose
    /// this-class field names it; a jump to `missed` for a class object
    /// whose header is no metaclass of its own. Clobbers the flags, `other`
    /// and the idiom scratch register.
    fn load_metaclass_word(&mut self, class: Register, other: Register, missed: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let scratch = self.roles.idiom_scratch;
        self.load_class_word(other, class, layout.class_word_displacement);
        self.load_class_word(scratch, other, layout.this_class_displacement);
        let assembler = &mut self.assembler;
        assembler.compare(scratch, class);
        assembler.jump_if(Condition::NotEqual, missed);
        self.load_application_word(class, other);
    }

    /// Jumps to `missed` unless the application field of the class object
    /// in `class` (`Heap::class_application_word`) holds the word at
    /// `cell_guard`, `guard` its register. Clobbers the flags; `class` is
    /// kept.
    pub(crate) fn compare_application_word(
        &mut self,
        guard: Register,
        class: Register,
        cell_guard: Memory,
        missed: Label,
    ) {
        self.load_application_word(guard, class);
        self.assembler.compare_memory(guard, cell_guard);
        self.assembler.jump_if(Condition::NotEqual, missed);
    }

    /// `target :=` the instances dispatch id of the application whose class
    /// objects hold `word`, the register's application word
    /// (`Heap::class_application_word`), as the application id table
    /// records it (`heap/application_ids.rs`) -- `DispatchId::NONE`'s 0 for
    /// a row that holds no application; `target` may be `word`. Jumps to
    /// `not_an_application` for a word that is no `SmallInteger`, which
    /// names no application -- `nil`, a crafted image's class -- and to
    /// `unrecorded` for an index at or past the table's bound, which no
    /// class object of the heap holds unless the table ran out of room.
    /// Clobbers the flags and the idiom scratch register.
    pub(crate) fn load_application_id(
        &mut self,
        target: Register,
        word: Register,
        not_an_application: Label,
        unrecorded: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        debug_assert!(
            target != self.roles.idiom_scratch && word != self.roles.idiom_scratch,
            "internal: the application id's idiom uses the idiom scratch register"
        );
        let assembler = &mut self.assembler;
        assembler.test_immediate(word, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, not_an_application);
        assembler.move_register(target, word);
        assembler.shift_right_arithmetic(target, layout.tag_bits);
        self.load_application_row(target, unrecorded);
        self.assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement: layout.application_dispatch_id_displacement,
            },
        );
    }

    /// Falls through when the application whose word -- the
    /// `SmallInteger` a class object's application field holds --
    /// `application` holds has the application whose word `level` holds,
    /// which `level_word` holds too, among its ancestors, itself included,
    /// and jumps to `missing` otherwise, as `Heap::receiver_has_level`
    /// decides (`mixin::Display`), in HotSpot's form
    /// (`check_klass_subtype_fast_path` over `_primary_supers`): the
    /// receiver's row read at the level's depth, the display's entry
    /// inline in it (`heap/application_ids.rs`), compared with the level's
    /// word -- an entry past the receiver's own depth, and every word of a
    /// vacant row, is 0, which no level's word is -- and, for a level past
    /// the primary display, a walk up the rows that takes the jump pointer
    /// where it lands no shallower than the level and the superclass
    /// otherwise, O(log depth) hops, kept in the straight line: out of it,
    /// as a cold path, the two taken jumps of every walk made a 40-deep
    /// chain's instantiation 2.5% slower than inline, while the straight
    /// line it saved made no measured program faster and the code no
    /// smaller.
    ///
    /// With `known`, the level a customized copy is entered at
    /// (`optimizing::snapshot::Customization`), its word and length are
    /// constants: `level` is compared with the word, a level that is not
    /// it jumps to `missing`, and the level's row is never read. Without
    /// it the level's length is read from its row, a vacant one or one
    /// past the bound jumping to `missing`.
    ///
    /// An application word that is no `SmallInteger` -- the `nil` of a
    /// class object without an application -- jumps to `missing`, as the
    /// heap's decision answers `false` for it; `level` is always one, the
    /// entered level's word or the unregistered index's, which no row
    /// holds (`Heap::machine_own_slot_words`). A word past the rows'
    /// bound jumps to `missing` before any word of it is read, and so
    /// does a row shallower than the level in the walk, so that the walk
    /// ends whatever the rows hold. Clobbers the flags, `application`,
    /// `level` and the idiom scratch register.
    pub(crate) fn jump_unless_display_holds(
        &mut self,
        application: Register,
        level: Register,
        level_word: Memory,
        known: Option<KnownLevel>,
        missing: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let word_at = |base: Register, displacement: i32| Memory { base, displacement };
        let primary_length = u32::try_from(layout.application_primary_length)
            .expect("internal: the primary display's length is positive");
        if let Some(known) = known {
            let word = i32::try_from(known.word)
                .expect("internal: an application word is a small immediate");
            self.assembler.compare_immediate(level, word);
            self.assembler.jump_if(Condition::NotEqual, missing);
        }
        self.assembler
            .test_immediate(application, layout.small_integer_tag);
        self.assembler.jump_if(Condition::Equal, missing);
        self.assembler
            .shift_right_arithmetic(application, layout.tag_bits);
        self.load_application_row(application, missing);
        if let Some(known) = known {
            if known.length == 0 {
                self.assembler.jump(missing);
            } else if known.length <= primary_length {
                // The entry at the level's depth, its length less one, a
                // displacement of the code.
                let entry = layout.application_display_displacement
                    + i32::try_from(known.length - 1).expect("internal: a short depth")
                        * DISPLAY_ENTRY_BYTES;
                self.assembler
                    .compare_memory(level, word_at(application, entry));
                self.assembler.jump_if(Condition::NotEqual, missing);
            } else {
                self.assembler
                    .move_immediate(level, u64::from(known.length));
                self.emit_display_walk(application, level, missing);
                self.assembler.compare_memory(application, level_word);
                self.assembler.jump_if(Condition::NotEqual, missing);
            }
            return;
        }
        self.assembler
            .shift_right_arithmetic(level, layout.tag_bits);
        self.load_application_row(level, missing);
        let assembler = &mut self.assembler;
        let (deep, done) = (assembler.label(), assembler.label());
        assembler.load(
            Width::Word64,
            level,
            word_at(level, layout.application_length_displacement),
        );
        assembler.compare_immediate(level, layout.application_primary_length);
        assembler.jump_if(Condition::Above, deep);
        // The entry at the level's depth, its length less one; a vacant
        // level's length 0 reads the word before the display, which no row
        // writes and so holds 0, as a level that is none.
        assembler.shift_left(level, DISPLAY_ENTRY_SHIFT);
        assembler.add(application, level);
        assembler.load(
            Width::Word64,
            application,
            word_at(
                application,
                layout.application_display_displacement - DISPLAY_ENTRY_BYTES,
            ),
        );
        assembler.compare_memory(application, level_word);
        assembler.jump_if(Condition::NotEqual, missing);
        assembler.jump(done);
        assembler.bind(deep);
        self.emit_display_walk(application, level, missing);
        let assembler = &mut self.assembler;
        assembler.compare_memory(application, level_word);
        assembler.jump_if(Condition::NotEqual, missing);
        assembler.bind(done);
    }

    /// The walk of `jump_unless_display_holds` for a level past the
    /// primary display: up the rows from `application`'s, the jump pointer
    /// taken where it lands no shallower than `level`'s length and the
    /// superclass otherwise, until the row's length is the level's --
    /// `application :=` that row's own word, falling through -- or
    /// shallower, `missing`.
    fn emit_display_walk(&mut self, application: Register, level: Register, missing: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let word_at = |base: Register, displacement: i32| Memory { base, displacement };
        let assembler = &mut self.assembler;
        let (top, parent, next, found) = (
            assembler.label(),
            assembler.label(),
            assembler.label(),
            assembler.label(),
        );
        assembler.bind(top);
        assembler.compare_memory(
            level,
            word_at(application, layout.application_length_displacement),
        );
        assembler.jump_if(Condition::Equal, found);
        assembler.jump_if(Condition::Above, missing);
        assembler.compare_memory(
            level,
            word_at(application, layout.application_jump_length_displacement),
        );
        assembler.jump_if(Condition::Above, parent);
        assembler.load(
            Width::Word64,
            application,
            word_at(application, layout.application_jump_displacement),
        );
        assembler.jump(next);
        assembler.bind(parent);
        assembler.load(
            Width::Word64,
            application,
            word_at(application, layout.application_parent_displacement),
        );
        assembler.bind(next);
        assembler.shift_right_arithmetic(application, layout.tag_bits);
        self.load_application_row(application, missing);
        let assembler = &mut self.assembler;
        assembler.jump(top);
        assembler.bind(found);
        assembler.load(
            Width::Word64,
            application,
            word_at(application, layout.application_own_word_displacement),
        );
    }

    /// `row :=` the address of the application id table's row
    /// (`heap/application_ids.rs`) of the application whose index `row`
    /// holds, untagged; jumps to `unrecorded` for an index at or past the
    /// table's bound, a negative one included. Clobbers the flags and the
    /// idiom scratch register.
    fn load_application_row(&mut self, row: Register, unrecorded: Label) {
        let layout = crate::heap::Heap::machine_layout();
        let scratch = self.roles.idiom_scratch;
        debug_assert_ne!(
            row, scratch,
            "internal: the row's idiom uses the idiom scratch register"
        );
        let machine_words = self.block_word(BlockWord::MachineWords);
        let assembler = &mut self.assembler;
        assembler.load(Width::Word64, scratch, machine_words);
        // Unsigned, so that a negative index is past the bound too.
        assembler.compare_memory(
            row,
            Memory {
                base: scratch,
                displacement: MachineWords::offset(MachineWord::ApplicationIdRows),
            },
        );
        assembler.jump_if(Condition::AboveOrEqual, unrecorded);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: MachineWords::offset(MachineWord::ApplicationIds),
            },
        );
        assembler.shift_left(row, layout.application_row_shift);
        assembler.add(row, scratch);
    }

    /// Where the frame whose code takes `argument_count` arguments keeps
    /// the guard its own-slot instructions record (`frame_header::GUARD`)
    /// and the level it was entered at (`frame_header::ENTERED_LEVEL`): no
    /// values of the program and so no operands, and found here alone by
    /// every template that reads or records one.
    pub(crate) fn own_slot_words(&self, argument_count: u16) -> OwnSlotWords {
        if let Some((guard, entered_level)) = self.scope_own_slots {
            return OwnSlotWords {
                guard: self.physical_slot(guard),
                entered_level: self.physical_slot(entered_level),
            };
        }
        let (guard, entered_level) = crate::heap::Heap::own_slot_registers(argument_count);
        OwnSlotWords {
            guard: self.frame_slot(guard),
            entered_level: self.frame_slot(entered_level),
        }
    }

    /// Jumps to `cold` unless `receiver` holds an object whose header's
    /// guard is the one the frame recorded (`own_slot_words`) and not
    /// `DispatchId::NONE`: the hot path of
    /// `interpreter::locals::check_own_slots`, one header load and one
    /// compare. `receiver` is kept; clobbers the flags and `guard`.
    pub(crate) fn check_own_slot_guard(
        &mut self,
        words: OwnSlotWords,
        receiver: Register,
        guard: Register,
        cold: Label,
    ) {
        debug_assert_ne!(
            receiver, guard,
            "internal: the guard check keeps its receiver"
        );
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        self.jump_unless_object(receiver, cold);
        let assembler = &mut self.assembler;
        assembler.move_register(guard, receiver);
        assembler.add(guard, object_space);
        assembler.load(
            Width::Word64,
            guard,
            Memory {
                base: guard,
                displacement: layout.header_displacement,
            },
        );
        // `NONE`, which a frame records when it verified nothing, is never
        // a match, whatever guard a header holds: a header's guard bits of
        // 0 are `NONE`'s (asserted below `WORD_BYTES`).
        assembler.test_immediate(guard, layout.guard_mask);
        assembler.jump_if(Condition::Equal, cold);
        // The frame holds the guard as a `SmallInteger`.
        assembler.and_immediate(guard, layout.guard_mask);
        assembler.shift_left(guard, layout.tag_bits);
        assembler.or_immediate(guard, layout.small_integer_tag);
        assembler.compare_memory(guard, words.guard);
        assembler.jump_if(Condition::NotEqual, cold);
    }

    /// `address :=` the address of the receiver's own slot `own_index` --
    /// mixin-relative, offset by the own slot base of the level the frame
    /// was entered at (`own_slot_words`), read from that
    /// level's row of the application id table, as
    /// `Heap::activation_slot_base` reads it -- for a receiver in
    /// `receiver` whose guard `check_own_slot_guard` found the frame's.
    /// Jumps to `failed`, nothing written, unless the entered level has a
    /// row and the receiver is an instance with that field
    /// (`Heap::instance_field`'s checks), the count the header's or the
    /// overflow word's. `receiver` is kept; clobbers the flags, `count`
    /// and the idiom scratch register.
    pub(crate) fn load_own_slot_address(
        &mut self,
        words: OwnSlotWords,
        own_index: i32,
        receiver: Register,
        address: Register,
        count: Register,
        failed: Label,
    ) {
        debug_assert!(
            distinct(&[receiver, address, count, self.roles.idiom_scratch]),
            "internal: the own slot's idiom takes distinct registers"
        );
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.load(Width::Word64, address, words.entered_level);
        assembler.shift_right_arithmetic(address, layout.tag_bits);
        self.load_application_row(address, failed);
        let assembler = &mut self.assembler;
        assembler.load(
            Width::Word64,
            address,
            Memory {
                base: address,
                displacement: layout.application_slot_base_displacement,
            },
        );
        assembler.add_immediate(address, own_index);
        assembler.move_register(count, receiver);
        assembler.add(count, object_space);
        assembler.load(
            Width::Word64,
            count,
            Memory {
                base: count,
                displacement: layout.header_displacement,
            },
        );
        assembler.test_immediate(count, layout.instance_format_bits);
        assembler.jump_if(Condition::NotEqual, failed);
        assembler.shift_right_logical(count, layout.word_count_shift);
        self.load_overflow_count(receiver, count);
        // The fields are the words after the header less the class word;
        // unsigned, so that a field index past them fails, however large.
        let assembler = &mut self.assembler;
        assembler.add_immediate(count, -1);
        assembler.compare(count, address);
        assembler.jump_if(Condition::BelowOrEqual, failed);
        assembler.shift_left(address, WORD_SHIFT);
        assembler.add(address, receiver);
        assembler.add(address, object_space);
    }

    /// Jumps to `checked` when the slots of the receiver, the object in
    /// `receiver`, take §3.1.1's check of what a value's slot may
    /// hold (`interpreter::instantiate::check_value_slot`): its class's
    /// application's row says so (`ROW_FLAG_VALUE_SLOTS`), or its class
    /// names no application the table records, which the check decides.
    /// `receiver` is kept; clobbers the flags, `scratch` and the idiom
    /// scratch register.
    pub(crate) fn jump_if_value_slots(
        &mut self,
        receiver: Register,
        scratch: Register,
        checked: Label,
    ) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(scratch, receiver);
        assembler.add(scratch, object_space);
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.class_word_displacement,
            },
        );
        self.load_application_word(scratch, scratch);
        let assembler = &mut self.assembler;
        assembler.test_immediate(scratch, layout.small_integer_tag);
        assembler.jump_if(Condition::Equal, checked);
        assembler.shift_right_arithmetic(scratch, layout.tag_bits);
        self.load_application_row(scratch, checked);
        let assembler = &mut self.assembler;
        assembler.load(
            Width::Word64,
            scratch,
            Memory {
                base: scratch,
                displacement: layout.application_flags_displacement,
            },
        );
        assembler.test_immediate(scratch, layout.application_value_slots_flag);
        assembler.jump_if(Condition::NotEqual, checked);
    }

    /// `CompleteInstance`'s effect, `Heap::complete_instance`'s: clears the
    /// under-construction bit in the header of the ordinary instance whose
    /// word `value` holds. An immediate and an object of any other format,
    /// whose bit is no mark -- a `LargeInteger`'s sign shares it -- are
    /// left as they are, so that a crafted body completes nothing it should
    /// not. The header holds no pointer, so the store takes no barrier.
    /// Clobbers the flags, `value`, `header` and the idiom scratch
    /// register.
    pub(crate) fn complete_instance(&mut self, value: Register, header: Register) {
        debug_assert!(
            distinct(&[value, header, self.roles.idiom_scratch]),
            "internal: the completion's registers are distinct"
        );
        let layout = crate::heap::Heap::machine_layout();
        let (object_space, mask) = (self.roles.object_space, self.roles.idiom_scratch);
        let skip = self.assembler.label();
        self.jump_unless_object_word(value, skip);
        let word = Memory {
            base: value,
            displacement: layout.header_displacement,
        };
        let assembler = &mut self.assembler;
        assembler.add(value, object_space);
        assembler.load(Width::Word64, header, word);
        assembler.test_immediate(header, layout.instance_format_bits);
        assembler.jump_if(Condition::NotEqual, skip);
        assembler.move_immediate(mask, !layout.under_construction_bit);
        assembler.and(header, mask);
        assembler.store(Width::Word64, word, header);
        assembler.bind(skip);
    }

    /// Jumps to `label` unless the word in `value` names an object -- an
    /// immediate, `nil` among them. Clobbers the flags.
    pub(crate) fn jump_unless_object(&mut self, value: Register, label: Label) {
        let layout = crate::heap::Heap::machine_layout();
        self.assembler.test_immediate(value, layout.tag_mask);
        self.assembler.jump_if(Condition::NotEqual, label);
    }

    /// `target :=` the entered level's word of a frame whose current class is
    /// the class object in `class`: its application word, or `UNREGISTERED`'s
    /// for a class that names none (`Heap::machine_own_slot_words`).
    /// Clobbers the flags; `class` is kept.
    pub(crate) fn load_level_word(&mut self, target: Register, class: Register) {
        let layout = crate::heap::Heap::machine_layout();
        let (_, unregistered_word) = crate::heap::Heap::machine_own_slot_words();
        self.load_application_word(target, class);
        let registered = self.assembler.label();
        self.assembler
            .test_immediate(target, layout.small_integer_tag);
        self.assembler.jump_if(Condition::NotEqual, registered);
        self.assembler.move_immediate(target, unregistered_word);
        self.assembler.bind(registered);
    }

    /// `target :=` the application word of the class object in `class`
    /// (`Heap::class_application_word`). Clobbers the flags; `class` is
    /// kept unless it is `target`.
    pub(crate) fn load_application_word(&mut self, target: Register, class: Register) {
        let layout = crate::heap::Heap::machine_layout();
        let object_space = self.roles.object_space;
        let assembler = &mut self.assembler;
        assembler.move_register(target, class);
        assembler.add(target, object_space);
        assembler.load(
            Width::Word64,
            target,
            Memory {
                base: target,
                displacement: layout.application_displacement,
            },
        );
    }

    /// A debug build's flags word of a frame a compiled prologue pushes,
    /// for code that takes `argument_count` arguments: the generation one
    /// past the machine words' `NextGeneration`, which it advances, as the
    /// heap's push takes it, so that a handle to a frame since returned
    /// and pushed again is refused. Clobbers the flags, the idiom scratch
    /// register, `poison` and `depth_count`, whose values are dead here.
    #[cfg(debug_assertions)]
    pub(crate) fn store_frame_generation(&mut self, argument_count: u16) {
        let (generation, constant) = crate::heap::Heap::machine_flags(argument_count);
        let (word, constant_word) = (self.roles.poison, self.roles.depth_count);
        let machine_words = self.roles.idiom_scratch;
        self.load_machine_words(machine_words);
        let next = Self::machine_word(machine_words, MachineWord::NextGeneration);
        let flags = self.physical_slot(argument_count + generation.flags_register);
        let assembler = &mut self.assembler;
        assembler.load(Width::Word64, word, next);
        assembler.add_immediate(word, 1);
        assembler.and_immediate(word, generation.mask);
        assembler.store(Width::Word64, next, word);
        assembler.shift_left(word, generation.shift);
        assembler.move_immediate(constant_word, constant);
        assembler.add(word, constant_word);
        assembler.store(Width::Word64, flags, word);
    }

    /// Writes the kind the initializer leaf handed over
    /// (`MachineWord::CalleeKind`) into the flags word of a frame whose
    /// code takes `argument_count` arguments, as the walk reads it back
    /// (`Heap::write_machine_frame`): added to the flags a debug build's
    /// generation was just written with, or to a method's constant flags
    /// -- without `Heap::CLAUSES_VERIFIED`, which the prologue reads
    /// afresh (`jit::sends::prologue`). Clobbers `kind` and the idiom
    /// scratch register.
    pub(crate) fn record_frame_kind(&mut self, argument_count: u16, kind: Register) {
        let machine_words = self.roles.idiom_scratch;
        self.load_machine_words(machine_words);
        let flags = self.physical_slot(argument_count + crate::heap::Heap::flags_register());
        let assembler = &mut self.assembler;
        assembler.load(
            Width::Word64,
            kind,
            Self::machine_word(machine_words, MachineWord::CalleeKind),
        );
        assembler.and_immediate(kind, CLAUSES_KEPT_MASK);
        #[cfg(debug_assertions)]
        assembler.load(Width::Word64, machine_words, flags);
        #[cfg(not(debug_assertions))]
        assembler.move_immediate(
            machine_words,
            crate::heap::Heap::machine_flags_word(argument_count),
        );
        assembler.add(kind, machine_words);
        assembler.store(Width::Word64, flags, kind);
    }

    /// Takes `exit(Safepoint, program_counter)` when the heap's safepoint
    /// request (`MachineWord::SafepointRequested`) is set, and falls
    /// through otherwise. Clobbers the flags and
    /// the idiom scratch register. The exit is out of line, so a poll that
    /// finds nothing costs two loads, a compare and a branch not taken.
    ///
    /// Under the stress mode `EXIT_LOOPS` the exit is unconditional, so that
    /// every poll's exit, and the interpreter's resumption after it, run under
    /// the whole suite without waiting for a safepoint to be requested.
    pub(crate) fn poll(&mut self, program_counter: u32) {
        if self.exit_at_every_poll {
            self.exit(ExitKind::Safepoint, program_counter);
            return;
        }
        let label = self.assembler.label();
        self.jump_if_safepoint_requested(label);
        self.push_cold_path(ColdPath::Exit {
            label,
            kind: ExitKind::Safepoint,
            program_counter,
        });
    }

    /// A poll whose exit is the caller's: jumps to `requested` when the
    /// heap's safepoint request is set -- always under the stress mode
    /// `EXIT_LOOPS`, as `poll` exits -- and falls through otherwise. The
    /// way out stores no value either: the exit reads each where the poll
    /// left it ("A poll writes nothing back", `execution.md`).
    /// Clobbers the flags and the idiom scratch register.
    pub(crate) fn poll_to(&mut self, requested: Label) {
        if self.exit_at_every_poll {
            self.assembler.jump(requested);
            return;
        }
        self.jump_if_safepoint_requested(requested);
    }

    /// Under the stress mode `FORCE_DEOPTS`, an interrupt point's countdown:
    /// one taken off `MachineWord::DeoptCountdown`, and the exit that
    /// re-executes the instruction at `program_counter`, out of line, when that
    /// brought it to zero, so that the frame, described there as at any of the
    /// point's own exits, goes on interpreted. Emits nothing outside the mode.
    /// Clobbers the flags and the idiom scratch register.
    pub(crate) fn count_down_to_deoptimize(&mut self, program_counter: u32) {
        if !self.deoptimize_by_countdown {
            return;
        }
        let label = self.assembler.label();
        self.count_down_to(label);
        self.push_cold_path(ColdPath::Exit {
            label,
            kind: ExitKind::Reexecute,
            program_counter,
        });
    }

    /// Under the stress modes `FORCE_DEOPTS` and `DISCARD_OPTIMIZED`, the
    /// countdown at optimized code's entry, where the frame is the
    /// interpreter's word for word and nothing is held in a register: its exit
    /// runs the body's first instruction, at `program_counter`, in the
    /// interpreter. Emits nothing outside the mode. Clobbers the flags and the
    /// idiom scratch register.
    pub(crate) fn count_down_at_entry(&mut self, program_counter: u32) {
        if self.count_down_at_entry {
            self.count_down_to_deoptimize(program_counter);
        }
    }

    /// Under the stress mode `FORCE_DEOPTS`, an interrupt point's countdown
    /// whose exit is the caller's: a jump to `exhausted` when the count reached
    /// zero, as `count_down_to_deoptimize` exits; nothing outside the
    /// mode. A back edge's poll goes to its own exit, the one way out of
    /// it. Clobbers the flags and the idiom scratch register.
    pub(crate) fn count_down_to(&mut self, exhausted: Label) {
        if !self.deoptimize_by_countdown {
            return;
        }
        let scratch = self.roles.idiom_scratch;
        self.load_machine_words(scratch);
        // The flags compare the word before the subtraction with 1: equal
        // exactly when this point brought it to zero, so that a countdown
        // already spent, negative until the safepoint sets it afresh,
        // never exits again.
        self.assembler
            .subtract_from_memory(Self::machine_word(scratch, MachineWord::DeoptCountdown), 1);
        self.assembler.jump_if(Condition::Equal, exhausted);
    }

    /// The poll's test: a jump to `label` when the safepoint request is
    /// set. Clobbers the flags and the idiom scratch register.
    fn jump_if_safepoint_requested(&mut self, label: Label) {
        let scratch = self.roles.idiom_scratch;
        let machine_words = self.block_word(BlockWord::MachineWords);
        self.assembler.load(Width::Word64, scratch, machine_words);
        let requested = Memory {
            base: scratch,
            displacement: MachineWords::offset(MachineWord::SafepointRequested),
        };
        self.assembler.load(Width::Word64, scratch, requested);
        self.assembler.compare_immediate(scratch, 0);
        self.assembler.jump_if(Condition::NotEqual, label);
    }

    /// Lays the code out, the cold paths after the straight line, so a
    /// check that passes falls through rather than jumping over its
    /// failure.
    pub(crate) fn finish(self) -> Result<Assembled, AssemblyError> {
        self.finish_with_sites().map(|(assembled, _)| assembled)
    }

    /// `finish`, answering besides the code every address recorded with
    /// its site (`set_site`), each as a label bound at it.
    pub(crate) fn finish_with_sites(self) -> Result<(Assembled, Vec<(Label, u32)>), AssemblyError> {
        self.finish_annotated()
            .map(|finished| (finished.assembled, finished.sites))
    }

    /// `finish_with_sites`, answering besides the annotations recorded
    /// (`annotate`) and the starts of the code out of the straight line
    /// (`mark_out_of_line`), the cold paths' among them, as offsets.
    pub(crate) fn finish_annotated(mut self) -> Result<Finished, AssemblyError> {
        if !self.cold_paths.is_empty() {
            self.mark_out_of_line();
        }
        // A cold path may queue others -- its own exits, a debug build's
        // checks of the registers it reads --, which are laid out after it.
        let mut index = 0;
        while let Some(&cold_path) = self.cold_paths.get(index) {
            // A cold path's addresses are those of the site it was queued
            // in.
            self.site = self.cold_path_sites[index];
            // A cold path runs where the straight line branched off to it,
            // so it is checked against the values held there.
            #[cfg(debug_assertions)]
            {
                (self.values_held, self.floats_held) = self.cold_path_holds[index].clone();
            }
            index += 1;
            match cold_path {
                ColdPath::Exit {
                    label,
                    kind,
                    program_counter,
                } => {
                    self.assembler.bind(label);
                    self.exit(kind, program_counter);
                }
                ColdPath::LeafCall {
                    label,
                    leaf,
                    arguments,
                    result,
                    rejoin,
                } => {
                    self.assembler.bind(label);
                    self.call_leaf(leaf, arguments);
                    let result = self.temporary(result);
                    self.assembler.move_register(result, self.roles.leaf_result);
                    self.assembler.jump(rejoin);
                }
                ColdPath::CheckedLeafCall {
                    label,
                    call,
                    kind,
                    program_counter,
                    rejoin,
                } => {
                    self.assembler.bind(label);
                    self.call_instruction_leaf(call);
                    self.assembler.compare_immediate(self.roles.leaf_result, 0);
                    self.assembler.jump_if(Condition::Equal, rejoin);
                    self.exit(kind, program_counter);
                }
                ColdPath::InstructionLeafCall {
                    label,
                    call,
                    answer,
                    program_counter,
                    rejoin,
                } => {
                    self.assembler.bind(label);
                    self.call_instruction_leaf(call);
                    let refused = self.assembler.label();
                    let result = self.roles.leaf_result;
                    self.assembler.compare_immediate(result, NO_VALUE_IMMEDIATE);
                    self.assembler.jump_if(Condition::Equal, refused);
                    match answer {
                        LeafAnswer::Register(target) => {
                            let target = self.temporary(target);
                            self.assembler.move_register(target, result);
                        }
                        LeafAnswer::RecordedGuard(guard) => {
                            self.assembler.store(Width::Word64, guard, result);
                        }
                    }
                    self.assembler.jump(rejoin);
                    self.assembler.bind(refused);
                    self.exit(ExitKind::Reexecute, program_counter);
                }
                ColdPath::DecidingLeafCall {
                    label,
                    leaf,
                    operands,
                    program_counter,
                    rejoin,
                } => {
                    self.assembler.bind(label);
                    self.call_deciding_leaf(leaf, operands, program_counter);
                    self.load_decided_callee(program_counter);
                    self.assembler.jump(rejoin);
                }
                ColdPath::CalleeReceiverAnswer {
                    label,
                    destination,
                    stands_at_extent,
                    rejoin,
                } => {
                    self.assembler.bind(label);
                    self.store_operand(destination, self.roles.callee_receiver());
                    if stands_at_extent {
                        self.stand_at_extent();
                    }
                    self.assembler.jump(rejoin);
                }
                ColdPath::StackGrowth {
                    label,
                    leaf,
                    extent,
                    kind,
                    rejoin,
                } => {
                    self.assembler.bind(label);
                    let handover = self.roles.call_handover();
                    // The words of an exit's registers, which none is due to
                    // read here: an exit fills them first of all.
                    for register in handover {
                        let word = self.saved_register(SavedRegisters::word_of(register.0));
                        self.assembler.store(Width::Word64, word, register);
                    }
                    // Before the body keeps its return address in its
                    // frame, which it writes nothing into yet: the address
                    // lies where a stub's does.
                    let is_called_stub = std::mem::replace(&mut self.is_called_stub, true);
                    self.call_leaf(
                        leaf,
                        [
                            LeafArgument::Register(extent),
                            LeafArgument::Immediate(0),
                            LeafArgument::Immediate(0),
                        ],
                    );
                    // A debug build's check of the handover: every scratch
                    // register it does not keep, the idioms' own among
                    // them -- but the leaf's answer,
                    // read below -- holds the dead register's word, whatever
                    // the convention's callee preserved, so that a register
                    // a prologue reads after its check and the handover
                    // misses fails at once on the growth path, as it would
                    // only by chance in a release build.
                    #[cfg(debug_assertions)]
                    for &register in self.roles.scratch.iter().chain([&self.roles.idiom_scratch]) {
                        if register != self.roles.leaf_result && !handover.contains(&register) {
                            self.assembler
                                .move_immediate(register, crate::heap::Word::DEAD_REGISTER_BITS);
                        }
                    }
                    self.is_called_stub = is_called_stub;
                    for register in handover {
                        let word = self.saved_register(SavedRegisters::word_of(register.0));
                        self.assembler.load(Width::Word64, register, word);
                    }
                    self.assembler.compare_immediate(self.roles.leaf_result, 0);
                    self.assembler.jump_if(Condition::Equal, rejoin);
                    self.exit(kind, 0);
                }
                #[cfg(debug_assertions)]
                ColdPath::DeadRegister {
                    label,
                    register,
                    program_counter,
                } => {
                    self.assembler.bind(label);
                    let word = self.block_word(BlockWord::ExitRegister);
                    self.assembler.store_immediate32(word, i32::from(register));
                    // A read between two points stops the program with a
                    // panic, so that nobody goes on in the frame.
                    if self.site == Site::Undescribed {
                        self.site = Site::Unrecorded;
                    }
                    self.exit(ExitKind::DeadRegister, program_counter);
                }
            }
        }
        let instructions_end = self.assembler.label();
        self.assembler.bind(instructions_end);
        if let Some(label) = self.body_words_label {
            let bytes = u32::try_from(self.body_words)
                .ok()
                .and_then(|words| words.checked_mul(WORD_BYTES.unsigned_abs()))
                .ok_or(AssemblyError::CodeTooLarge)?;
            self.assembler.align_data(BODY_WORDS_ALIGNMENT);
            self.assembler.bind(label);
            self.assembler.zeroed_data(bytes);
            // The line after the words holds no instruction either: the
            // next body starts at the next line.
            self.assembler.align_data(BODY_WORDS_ALIGNMENT);
        }
        let site_addresses = std::mem::take(&mut self.site_addresses);
        let site_places = std::mem::take(&mut self.site_places);
        let annotations = self.annotations.take();
        let assembled = self.assembler.finish()?;
        let offset_of = |label: Label| {
            assembled.label_offsets[label.index()].expect("internal: a recorded label is bound")
        };
        let instructions_end = offset_of(instructions_end);
        let site_places: Vec<SitePlace> = site_places
            .into_iter()
            .map(|(label, kind)| SitePlace {
                offset: offset_of(label),
                kind,
            })
            .collect();
        debug_assert!(site_places.is_sorted_by_key(|place| place.offset));
        let (annotations, out_of_line) = annotations.map_or_else(
            || (Vec::new(), Vec::new()),
            |recorded| {
                (
                    recorded
                        .calls
                        .into_iter()
                        .map(|(label, annotation)| (offset_of(label), annotation))
                        .collect(),
                    recorded.out_of_line.into_iter().map(offset_of).collect(),
                )
            },
        );
        Ok(Finished {
            assembled,
            sites: site_addresses,
            site_places,
            instructions_end,
            annotations,
            out_of_line,
        })
    }
}

/// How far an index into the machine words is shifted to be a byte
/// offset: a word is eight bytes.
const WORD_SHIFT: u8 = 3;

/// A word's bytes, as an immediate operand.
const WORD_BYTES: i32 = 8;

/// Where register `register` of a frame lies from its register 0, in bytes:
/// 8 lower for each next one, since the activation stack grows downwards.
/// Every frame word machine code names by its register is addressed through
/// this one sign, whose counterpart in Rust is
/// `heap::frames::FrameStack::address_of`.
pub(super) const fn register_displacement(register: i32) -> i32 {
    -register * WORD_BYTES
}

/// A cell's words, as `inline_cache::cells::Cell` lays them out.
const CELL_GUARD_WORD: usize = 0;
const CELL_LEVEL_WORD: usize = 2;
const CELL_CHAIN_START_WORD: usize = 3;

const _: () = assert!(
    crate::interpreter::inline_cache::initializers::SEVERAL_RECORDS == u64::MAX
        && crate::interpreter::inline_cache::cells::WALK_END == u64::MAX
);

/// The sign of a 64-bit word spread over all of it by an arithmetic
/// shift: 0 for a word of zero or more, -1 for a negative one.
const SIGN_SHIFT: u8 = 63;

/// The widest shift of a 64-bit word: `<<` declines a count past it, and
/// `>>` shifts by it for every count past it, every bit of a
/// `SmallInteger` but its sign shifted out.
const WIDEST_SHIFT: u8 = 63;

/// The `SmallInteger` tag, as an immediate operand.
fn small_integer_tag_word() -> i32 {
    i32::try_from(crate::heap::value_bits::SMALL_INTEGER_TAG)
        .expect("internal: the tag is a low bit")
}

/// How far a `SmallInteger`'s payload lies above its tag, as a shift
/// count.
fn small_integer_tag_bits() -> u8 {
    u8::try_from(crate::heap::value_bits::TAG_BITS).expect("internal: the tag takes a few bits")
}

/// Which operands of a `SmallInteger` fast path are known to be
/// `SmallInteger`s, so that their tags are not tested
/// (`MacroAssembler::small_integer_operation`): optimized code's values
/// of a known kind (`optimizing::graph::ValueKind`). The baseline knows
/// none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct KnownSmallIntegers {
    pub(crate) left: bool,
    pub(crate) right: bool,
}

/// The registers a `SmallInteger` fast path computes in
/// (`MacroAssembler::small_integer_operation`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct IntegerRegisters {
    /// The left operand; the result of a sum, a difference, a product, a
    /// bit operation, a shift right and `abs`; a division's dividend,
    /// where the encoder fixes it.
    pub(crate) left: Register,
    /// The right operand; a division's divisor; a shift's count, where the
    /// encoder fixes it.
    pub(crate) right: Register,
    /// A division's remainder, where the encoder fixes it, and the result
    /// of `\\`.
    pub(crate) remainder: Register,
    /// Every operation's first spare register, and the result of a
    /// comparison, of a division and of a shift left.
    pub(crate) first_spare: Register,
    /// A comparison's and a division's second spare register, which may
    /// be `remainder`: the division reads its remainder before it writes
    /// it.
    pub(crate) second_spare: Register,
}

// `check_own_slot_guard` takes a header's guard bits of 0 for `NONE`.
const _: () = assert!(crate::mixin::DispatchId::NONE.bits() == 0);

// `load_element_address` takes a `SmallInteger`'s word, less its tag, for
// its value's offset in words.
const _: () = assert!(1 << crate::heap::value_bits::TAG_BITS == WORD_BYTES);

/// The width of a string's units, which its format says: a byte
/// string's bytes (`Format::Bytes`) or a wide one's 32-bit halves of a
/// word (`Format::ThirtyTwoBit`), least significant first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StringWidth {
    Byte,
    Wide,
}

impl StringWidth {
    /// How far 1 is shifted to be the units a word holds, and the mask of
    /// the unused units' count (`MachineLayout::string_units`).
    fn units(self) -> (u8, i32) {
        let [wide_units, byte_units] = crate::heap::Heap::machine_layout().string_units;
        match self {
            StringWidth::Byte => byte_units,
            StringWidth::Wide => wide_units,
        }
    }

    /// How far a unit's index is shifted to be its byte offset.
    fn unit_bytes_shift(self) -> u8 {
        WORD_SHIFT - self.units().0
    }

    /// The width a unit is loaded and stored at.
    fn unit(self) -> Width {
        match self {
            StringWidth::Byte => Width::Byte,
            StringWidth::Wide => Width::Word32,
        }
    }

    /// The machine word holding the header of a `String` of this width of
    /// no words.
    fn header_word(self) -> MachineWord {
        match self {
            StringWidth::Byte => MachineWord::ByteStringHeader,
            StringWidth::Wide => MachineWord::WideStringHeader,
        }
    }
}

/// The bytes a load or a store of `width` moves.
fn width_bytes(width: Width) -> i32 {
    match width {
        Width::Byte => 1,
        Width::Half => 2,
        Width::Word32 => 4,
        Width::Word64 => WORD_BYTES,
    }
}

/// `target <<= count`, nothing emitted for a count of 0.
fn shift_left_by(assembler: &mut Assembler<Encoding>, target: Register, count: u8) {
    if count > 0 {
        assembler.shift_left(target, count);
    }
}

/// The word at the address in `address`.
fn word_at(address: Register) -> Memory {
    Memory {
        base: address,
        displacement: 0,
    }
}

/// Whether no two of `registers` are the same, for an idiom's check of
/// its operands.
fn distinct(registers: &[Register]) -> bool {
    registers
        .iter()
        .enumerate()
        .all(|(position, register)| !registers[position + 1..].contains(register))
}

/// Where eden's limit word lies past its top word
/// (`ns_memory::Reservation::bump_cursor_address`).
const EDEN_LIMIT_DISPLACEMENT: i32 = 8;

/// The most fields `nil_fill` writes in a straight line; more take a
/// loop, so that a large vector's code stays small.
const NIL_STORES_IN_LINE: usize = 8;

/// Where an argument of the leaf shim is passed.
#[derive(Clone, Copy)]
enum Place {
    Register(Register),
    /// The word at this displacement into the leaf frame.
    Stack(i32),
}

/// How a leaf call passes the shim's arguments under one ABI. The shim
/// takes five: the block, the leaf's index, then the leaf's three.
struct LeafCallLayout {
    block: Register,
    leaf: Register,
    /// Where the leaf's three arguments go.
    places: [Place; 3],
    /// Where each operand held in a register is copied before any argument
    /// register is written.
    copies: [i32; 3],
    /// The bytes of the leaf frame (`MacroAssembler::fix_leaf_frame`), a
    /// multiple of 16 so that the call is made aligned.
    frame_bytes: i32,
}

impl LeafCallLayout {
    fn of_abi(abi: Abi) -> LeafCallLayout {
        match abi {
            // The fifth argument sits above the 32 bytes of shadow space,
            // which the callee owns only once it is called, so the copies
            // may use them until then.
            Abi::Windows64 => LeafCallLayout {
                block: RCX,
                leaf: RDX,
                places: [Place::Register(R8), Place::Register(R9), Place::Stack(32)],
                copies: [0, 8, 16],
                frame_bytes: 48,
            },
            Abi::SystemV => LeafCallLayout {
                block: RDI,
                leaf: RSI,
                places: [
                    Place::Register(RDX),
                    Place::Register(RCX),
                    Place::Register(R8),
                ],
                copies: [0, 8, 16],
                frame_bytes: 32,
            },
            Abi::Aapcs64 => LeafCallLayout {
                block: X0,
                leaf: X1,
                places: [
                    Place::Register(X2),
                    Place::Register(X3),
                    Place::Register(X4),
                ],
                copies: [0, 8, 16],
                frame_bytes: 32,
            },
        }
    }
}

/// The registers a leaf call under `abi` passes the shim's arguments in
/// -- the block, the leaf's index and the leaf's arguments that go in a
/// register -- for the tests that move operands out of them.
#[cfg(test)]
pub(crate) fn leaf_call_argument_registers(abi: Abi) -> Vec<Register> {
    let layout = LeafCallLayout::of_abi(abi);
    let mut registers = vec![layout.block, layout.leaf];
    registers.extend(layout.places.iter().filter_map(|place| match place {
        Place::Register(register) => Some(*register),
        Place::Stack(_) => None,
    }));
    registers
}

/// The encoding's delegation, which holds on every host.
#[cfg(test)]
mod encoding_tests {
    use ns_assembler::aarch64::{X22, X23, X24};
    use ns_assembler::{Aarch64, Assembler, Encoder, Memory, Register, X64};

    use super::{Abi, Encoding, Roles};

    /// Every encoding encodes what its encoder does: the operations, the
    /// label references, the stops, the stack slot and the alignment.
    #[test]
    fn an_encoding_encodes_as_its_encoder() {
        fn assembled<E: Encoder>(encoder: E) -> Vec<u8> {
            let mut assembler = Assembler::with_encoder(encoder);
            let target = Register(2);
            let label = assembler.label();
            let place = Memory {
                base: Register(3),
                displacement: 8,
            };
            assembler.enter_called(place);
            assembler.bind(label);
            assembler.add_immediate(target, 1);
            assembler.jump(label);
            assembler.jump_register(target);
            assembler.load_return_address(target);
            assembler.restore_return_address(place);
            assembler.call_unentered(target, place);
            assembler.return_();
            // A word of data after the code, which a label reference
            // reaches relative to its own position.
            let data = assembler.label();
            assembler.load_labelled(target, data, 8);
            assembler.load_label_address(target, data, 0);
            assembler.return_();
            assembler.align_data(8);
            assembler.bind(data);
            assembler.zeroed_data(16);
            match assembler.finish() {
                Ok(assembled) => assembled.bytes,
                Err(error) => panic!("the code lays out: {error}"),
            }
        }
        fn stops(encoder: &impl Encoder) -> Vec<u8> {
            let mut code = Vec::new();
            encoder.fill_with_stops(16, &mut code);
            code
        }
        assert_eq!(assembled(Encoding::X64(X64)), assembled(X64));
        assert_eq!(assembled(Encoding::Aarch64(Aarch64)), assembled(Aarch64));
        assert_eq!(stops(&Encoding::X64(X64)), stops(&X64));
        assert_eq!(stops(&Encoding::Aarch64(Aarch64)), stops(&Aarch64));
        assert_eq!(
            Encoding::X64(X64).stack_slot_bytes(),
            X64.stack_slot_bytes()
        );
        assert_eq!(
            Encoding::Aarch64(Aarch64).stack_slot_bytes(),
            Aarch64.stack_slot_bytes()
        );
        assert_eq!(
            Encoding::Aarch64(Aarch64).instruction_alignment(),
            Aarch64.instruction_alignment()
        );
        assert_eq!(
            Encoding::X64(X64).instruction_alignment(),
            X64.instruction_alignment()
        );
    }

    /// The register each role of `roles` plays, in one order, then the
    /// scratch registers, the placement's and an initializer walk's. Every
    /// field is named, so that a new role does not compile until it is here.
    fn played(roles: Roles) -> Vec<Register> {
        let Roles {
            frame,
            context,
            object_space,
            idiom_scratch,
            leaf_result,
            scratch,
            dividend,
            remainder,
            shift_count,
            placement,
            send_cells,
            send_guard,
            send_level,
            send_key,
            send_entry,
            lookup_rule,
            lookup_hash,
            initializer_walk,
            accessor_field,
            depth_count,
            frame_extent,
            stack_end,
            poison,
            return_address,
            stack_pointer,
            allocatable: _,
            survive_leaf_calls: _,
            float_scratch: _,
            float_allocatable: _,
            float_survive_leaf_calls: _,
            host_preserved_floats: _,
            entered_with:
                super::EnteredWith {
                    exit_program_counter,
                    exit_code_address,
                    callee_receiver,
                    callee_class,
                    callee_closure,
                    callee_counted,
                },
        } = roles;
        let mut registers = vec![
            frame,
            context,
            object_space,
            idiom_scratch,
            leaf_result,
            dividend,
            remainder,
            shift_count,
            send_cells,
            send_guard,
            send_level,
            send_key,
            send_entry,
            lookup_rule,
            lookup_hash,
            accessor_field,
            depth_count,
            frame_extent,
            stack_end,
            poison,
            return_address,
            stack_pointer,
            exit_program_counter,
            exit_code_address,
            callee_receiver,
            callee_class,
            callee_closure,
            callee_counted,
        ];
        registers.extend(scratch);
        registers.extend(placement);
        registers.extend(initializer_walk);
        registers
    }

    /// A refused call and a declined template run their instruction again with
    /// its operands where they lay, so no role is played in a register an
    /// operand may lie in, and what each convention leaves for them is not
    /// nothing.
    // spec: vm.machine.decline-before-write
    #[test]
    fn no_role_is_played_in_a_register_an_operand_may_lie_in() {
        for (abi, expected) in [(Abi::Windows64, 3), (Abi::SystemV, 3), (Abi::Aapcs64, 7)] {
            let roles = Roles::of_abi(abi);
            for register in played(roles) {
                assert!(!roles.takes_operand(register), "{abi:?} {register:?}");
            }
            let operands = (roles.allocatable.iter())
                .filter(|register| roles.takes_operand(**register))
                .count();
            assert_eq!(operands, expected, "{abi:?}");
        }
    }

    /// The roles under AAPCS64 share a register exactly where x64's do,
    /// so that every argument about which role a value survives in carries
    /// over; each pinned role sits in a register the convention preserves,
    /// so that a leaf call keeps it; and the free survivors, `x22` to `x24`
    /// as `r13`, `rbp` and `r12` under x64, are preserved too and play no
    /// role.
    #[test]
    fn the_aapcs64_roles_alias_as_x64_s_do() {
        let mut x64 = played(Roles::of_abi(Abi::SystemV));
        let mut aarch64 = played(Roles::of_abi(Abi::Aapcs64));
        x64.extend(Roles::free_survivors(Abi::SystemV));
        aarch64.extend(Roles::free_survivors(Abi::Aapcs64));
        assert_eq!(x64.len(), aarch64.len());
        let pairs: Vec<(Register, Register)> = x64.into_iter().zip(aarch64).collect();
        for (first, (x64_first, aarch64_first)) in pairs.iter().enumerate() {
            for (second, (x64_second, aarch64_second)) in pairs.iter().enumerate() {
                assert_eq!(
                    x64_first == x64_second,
                    aarch64_first == aarch64_second,
                    "roles {first} and {second}"
                );
            }
        }
        let roles = Roles::of_abi(Abi::Aapcs64);
        for pinned in [roles.frame, roles.context, roles.object_space] {
            assert!(Abi::Aapcs64.callee_saved().contains(&pinned));
        }
        assert_eq!(Roles::free_survivors(Abi::Aapcs64), [X22, X23, X24]);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = played(Roles::of_abi(abi));
            for survivor in Roles::free_survivors(abi) {
                assert!(abi.callee_saved().contains(&survivor), "{abi:?}");
                assert!(!roles.contains(&survivor), "{abi:?}");
            }
        }
    }

    /// The stack slot an ABI states as a constant, which the room an entry
    /// checks for is computed from, is its encoder's.
    #[test]
    fn an_abi_s_stack_slot_is_its_encoder_s() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            assert_eq!(abi.stack_slot_bytes(), abi.encoding().stack_slot_bytes());
        }
    }

    /// Optimized code may keep a `Float64` in every float register but the
    /// float operations' scratch ones, each once, and the registers a leaf
    /// call keeps are exactly the last `float_survive_leaf_calls` of them:
    /// the host-preserved ones, which the entry stub saves.
    // spec: vm.machine.host-float-registers-preserved
    #[test]
    fn every_float_register_but_the_scratch_ones_is_allocatable_the_preserved_last() {
        use ns_assembler::FloatRegister;

        for (abi, registers, preserved) in [
            (Abi::Windows64, 16, 6..16),
            (Abi::SystemV, 16, 0..0),
            (Abi::Aapcs64, 32, 8..16),
        ] {
            let roles = Roles::of_abi(abi);
            let expected: Vec<FloatRegister> = (0..registers)
                .map(FloatRegister)
                .filter(|register| !roles.float_scratch.contains(register))
                .collect();
            let mut allocatable = roles.float_allocatable.to_vec();
            assert_eq!(allocatable.len(), expected.len(), "{abi:?}");
            let host_preserved: Vec<FloatRegister> = preserved.clone().map(FloatRegister).collect();
            assert_eq!(roles.host_preserved_floats, host_preserved, "{abi:?}");
            assert_eq!(
                roles.float_survive_leaf_calls,
                host_preserved.len(),
                "{abi:?}"
            );
            let survivors = allocatable.split_off(allocatable.len() - host_preserved.len());
            assert_eq!(survivors, host_preserved, "{abi:?}: the preserved last");
            for register in &allocatable {
                assert!(!preserved.contains(&register.0), "{abi:?} {register:?}");
            }
            allocatable.extend(survivors);
            allocatable.sort_by_key(|register| register.0);
            assert_eq!(allocatable, expected, "{abi:?}: every one once");
        }
    }

    /// No register a value is allocated to is one an idiom between two
    /// frame nodes needs as it is -- a pinned role, the idioms' scratch,
    /// a leaf's answer, a division's, the exit's or the encoder's own --
    /// and the survivors are exactly the first registers a leaf call
    /// leaves alone: preserved by the convention, and no argument of the
    /// call's.
    #[test]
    fn the_allocatable_registers_take_no_fixed_role_and_the_survivors_come_first() {
        use ns_assembler::aarch64::{X16, X17, X18, X29, X30};

        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let fixed = [
                roles.frame,
                roles.context,
                roles.object_space,
                roles.idiom_scratch,
                roles.leaf_result,
                roles.dividend,
                roles.remainder,
                roles.stack_pointer,
                roles.exit_kind(),
                roles.exit_program_counter(),
                roles.exit_code_address(),
            ];
            let arguments = super::leaf_call_argument_registers(abi);
            for (index, register) in roles.allocatable.iter().enumerate() {
                assert!(!fixed.contains(register), "{abi:?} {register:?}");
                assert!(
                    !roles.allocatable[..index].contains(register),
                    "{abi:?} {register:?} twice"
                );
                if abi == Abi::Aapcs64 {
                    assert!(
                        ![X16, X17, X18, X29, X30].contains(register),
                        "{abi:?} {register:?}"
                    );
                }
                let survives =
                    abi.callee_saved().contains(register) && !arguments.contains(register);
                assert_eq!(
                    survives,
                    index < roles.survive_leaf_calls,
                    "{abi:?} {register:?}"
                );
            }
            assert_eq!(roles.allocatable[..3], Roles::free_survivors(abi));
        }
        assert_eq!(Roles::of_abi(Abi::Windows64).survive_leaf_calls, 5);
        assert_eq!(Roles::of_abi(Abi::SystemV).survive_leaf_calls, 3);
        assert_eq!(Roles::of_abi(Abi::Aapcs64).survive_leaf_calls, 7);
        assert_eq!(Roles::of_abi(Abi::Windows64).allocatable.len(), 8);
        assert_eq!(Roles::of_abi(Abi::Aapcs64).allocatable.len(), 13);
    }

    /// Optimized code's fast path computes in registers no value is
    /// allocated to and no pinned role holds, the division's where the
    /// encoder fixes them.
    #[test]
    fn the_integer_temporaries_hold_no_value_and_no_pinned_role() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let temporaries = roles.integer_temporaries();
            let registers = [
                temporaries.left,
                temporaries.right,
                temporaries.remainder,
                temporaries.first_spare,
                temporaries.second_spare,
            ];
            for register in registers {
                assert!(
                    !roles.allocatable.contains(&register),
                    "{abi:?} {register:?}"
                );
                assert!(
                    ![
                        roles.frame,
                        roles.context,
                        roles.object_space,
                        roles.stack_pointer
                    ]
                    .contains(&register),
                    "{abi:?} {register:?}"
                );
            }
            assert_eq!(
                (temporaries.left, temporaries.remainder),
                (roles.dividend, roles.remainder)
            );
            assert!(super::distinct(&registers[..4]), "{abi:?}");
        }
    }

    /// The floating-point registers templates and nodes compute in are
    /// ones every convention has its callee clobber -- none of Win64's
    /// `xmm6`-`xmm15` or AAPCS64's `d8`-`d15` -- since no float value
    /// lives in a scratch register across a leaf call, so that the
    /// host-preserved registers, which survive one, stay free for the
    /// values that must.
    #[test]
    fn float_scratch_registers_are_volatile_under_every_convention() {
        use ns_assembler::aarch64::{D8, D15};
        use ns_assembler::x64::{XMM6, XMM15};

        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let float_scratch = Roles::of_abi(abi).float_scratch;
            let preserved = match abi {
                // System V preserves no vector register; Win64's range
                // holds for both, since the two x64 conventions share the
                // roles.
                Abi::Windows64 | Abi::SystemV => XMM6.0..=XMM15.0,
                Abi::Aapcs64 => D8.0..=D15.0,
            };
            for register in float_scratch {
                assert!(!preserved.contains(&register.0), "{abi:?} {register:?}");
            }
            assert!(
                float_scratch
                    .iter()
                    .enumerate()
                    .all(|(position, register)| !float_scratch[position + 1..].contains(register)),
                "{abi:?}"
            );
        }
    }

    /// Every convention's entry stub frame -- its return address into Rust,
    /// the registers it pushes, the float registers' room, the padding and
    /// the leaf frame -- fits the room an entry asks for it
    /// (`jit::ENTRY_STUB_BYTES`). The body it calls keeps its own return
    /// address in its frame on the activation stack.
    #[test]
    fn every_entry_stub_frame_fits_its_room() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let macro_assembler = super::MacroAssembler::new(abi);
            let slots = 1 + abi.callee_saved().len();
            let slot = usize::try_from(abi.stack_slot_bytes()).expect("a slot's size is positive");
            let (_, room) = macro_assembler.host_preserved_floats_room();
            let room = usize::try_from(room).expect("a room's size is positive");
            let leaf_frame = super::LeafCallLayout::of_abi(abi).frame_bytes;
            let leaf_frame = usize::try_from(leaf_frame).expect("a frame's size is positive");
            let taken = (slots * slot + room).next_multiple_of(16) + leaf_frame;
            assert!(taken <= crate::jit::ENTRY_STUB_BYTES, "{abi:?}: {taken}");
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "cannot be a temporary")]
    fn a_debug_build_refuses_a_held_register_as_a_temporary() {
        let mut macro_assembler = super::MacroAssembler::new(Abi::Windows64);
        let held = Roles::of_abi(Abi::Windows64).allocatable[3];
        macro_assembler.hold_values(&[held], &[]);
        macro_assembler.temporary(held);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "clobbers")]
    fn a_debug_build_refuses_a_leaf_call_over_a_value_past_the_survivors() {
        let roles = Roles::of_abi(Abi::SystemV);
        let mut macro_assembler = super::MacroAssembler::new(Abi::SystemV);
        macro_assembler.hold_values(&roles.allocatable[..=roles.survive_leaf_calls], &[]);
        macro_assembler.call_leaf(super::LeafIndex(0), [super::LeafArgument::Immediate(0); 3]);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "clobbers")]
    fn a_debug_build_refuses_a_leaf_call_over_a_float_past_the_survivors() {
        // System V keeps no float register across a call.
        let roles = Roles::of_abi(Abi::SystemV);
        let mut macro_assembler = super::MacroAssembler::new(Abi::SystemV);
        macro_assembler.hold_values(&[], &roles.float_allocatable[..1]);
        macro_assembler.call_leaf(super::LeafIndex(0), [super::LeafArgument::Immediate(0); 3]);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_debug_build_lets_a_float_live_across_a_leaf_call_in_a_survivor() {
        let roles = Roles::of_abi(Abi::Windows64);
        let mut macro_assembler = super::MacroAssembler::new(Abi::Windows64);
        let survivors = roles.float_allocatable.len() - roles.float_survive_leaf_calls;
        macro_assembler.hold_values(&[], &roles.float_allocatable[survivors..]);
        macro_assembler.call_leaf(super::LeafIndex(0), [super::LeafArgument::Immediate(0); 3]);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "clobbers")]
    fn a_debug_build_refuses_an_out_of_line_leaf_call_over_a_value_held_where_it_branches_off() {
        let roles = Roles::of_abi(Abi::Windows64);
        let mut macro_assembler = super::MacroAssembler::new(Abi::Windows64);
        let label = macro_assembler.assembler().label();
        let rejoin = macro_assembler.assembler().label();
        // r8, not a survivor, holds a value where the slow path branches
        // off; nothing is held by the time `finish` emits it.
        macro_assembler.hold_values(&[roles.allocatable[roles.survive_leaf_calls]], &[]);
        macro_assembler.call_leaf_out_of_line(
            label,
            super::LeafIndex(0),
            [super::LeafArgument::Immediate(0); 3],
            roles.leaf_result,
            rejoin,
        );
        macro_assembler.hold_values(&[], &[]);
        macro_assembler.assembler().bind(rejoin);
        let _ = macro_assembler.finish();
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "cannot be a temporary")]
    fn a_debug_build_refuses_an_out_of_line_leaf_call_s_result_in_a_held_register() {
        let roles = Roles::of_abi(Abi::Windows64);
        let mut macro_assembler = super::MacroAssembler::new(Abi::Windows64);
        let label = macro_assembler.assembler().label();
        let rejoin = macro_assembler.assembler().label();
        let held = roles.allocatable[0];
        macro_assembler.hold_values(&[held], &[]);
        macro_assembler.call_leaf_out_of_line(
            label,
            super::LeafIndex(0),
            [super::LeafArgument::Immediate(0); 3],
            held,
            rejoin,
        );
        macro_assembler.hold_values(&[], &[]);
        macro_assembler.assembler().bind(rejoin);
        let _ = macro_assembler.finish();
    }

    #[test]
    fn an_out_of_line_leaf_call_keeps_the_values_the_survivors_hold() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let mut macro_assembler = super::MacroAssembler::new(abi);
            let label = macro_assembler.assembler().label();
            let rejoin = macro_assembler.assembler().label();
            macro_assembler.hold_values(&roles.allocatable[..roles.survive_leaf_calls], &[]);
            macro_assembler.call_leaf_out_of_line(
                label,
                super::LeafIndex(0),
                [super::LeafArgument::Immediate(0); 3],
                roles.leaf_result,
                rejoin,
            );
            macro_assembler.assembler().bind(rejoin);
            assert!(macro_assembler.finish().is_ok(), "{abi:?}");
        }
    }

    #[test]
    fn a_leaf_call_keeps_the_values_the_survivors_hold() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let mut macro_assembler = super::MacroAssembler::new(abi);
            macro_assembler.hold_values(&roles.allocatable[..roles.survive_leaf_calls], &[]);
            macro_assembler.call_leaf(super::LeafIndex(0), [super::LeafArgument::Immediate(0); 3]);
            let unheld = roles.allocatable[roles.survive_leaf_calls];
            assert_eq!(macro_assembler.temporary(unheld), unheld);
        }
    }
}

/// The frame words this thread's code was told to store into, one a store,
/// for the tests that count them.
#[cfg(test)]
pub(crate) mod frame_stores {
    use std::cell::RefCell;

    thread_local! {
        static STORES: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    }

    /// Notes a store into the frame word `physical`.
    pub(super) fn record(physical: u16) {
        STORES.with_borrow_mut(|stores| stores.push(physical));
    }

    /// The words stored into since the last call, in the order the stores
    /// were emitted.
    #[cfg(ns_jit)]
    pub(crate) fn take() -> Vec<u16> {
        STORES.take()
    }
}

/// The idioms run as machine code, on every architecture with an encoder:
/// each register a test names is one of the host's scratch registers.
#[cfg(all(test, ns_jit))]
mod tests {
    use ns_assembler::{Memory, Register};

    use super::{Abi, KnownLevel, ObjectSize, Roles};
    use crate::jit::stubs::testing::Machine;
    use crate::jit::stubs::{ExitKind, MachineExit};

    /// The host's first `COUNT` scratch registers, in the roles' order:
    /// x64's `rax`, `rcx`, `rdx` and `rsi`, AAPCS64's `x0` to `x3`.
    fn scratch<const COUNT: usize>() -> [Register; COUNT] {
        let roles = Roles::of_abi(Abi::host());
        std::array::from_fn(|index| roles.scratch[index])
    }

    #[test]
    fn a_body_moves_one_frame_register_into_another() {
        let [first] = scratch();
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.set_program_counter(0);
            macro_assembler.load_frame_register(first, 2);
            macro_assembler.store_frame_register(5, first);
            macro_assembler.exit(ExitKind::Reexecute, 1);
        });
        let mut frame = [10, 11, 12, 13, 14, 15, 16, 17];
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 1 });
        assert_eq!(frame, [10, 11, 12, 13, 14, 12, 16, 17]);
    }

    /// A double stored into a native stack slot loads back bit for bit,
    /// a NaN's payload and a negative zero's sign included, and moves
    /// between float registers unchanged.
    #[test]
    fn a_raw_double_round_trips_through_a_native_stack_slot() {
        let [word] = scratch();
        let floats = Roles::of_abi(Abi::host()).float_allocatable;
        let (first, second, third) = (floats[0], floats[1], floats[2]);
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.load_frame_register(word, 0);
            macro_assembler.assembler().move_to_float(first, word);
            macro_assembler.assembler().add_stack(-16);
            macro_assembler.store_float(1, first);
            macro_assembler.assembler().move_immediate(word, 0);
            macro_assembler.assembler().move_to_float(first, word);
            macro_assembler.load_float_raw(second, 1);
            macro_assembler.assembler().add_stack(16);
            macro_assembler.move_float(third, second);
            macro_assembler.move_float(third, third);
            macro_assembler.assembler().move_from_float(word, third);
            macro_assembler.store_frame_register(1, word);
            macro_assembler.assembler().move_from_float(word, first);
            macro_assembler.store_frame_register(2, word);
            macro_assembler.exit(ExitKind::Reexecute, 1);
        });
        for bits in [
            (-0.0f64).to_bits(),
            1.5f64.to_bits(),
            0x7FF4_0000_0000_0001,
            0xFFF8_0000_0000_0000,
            1,
        ] {
            let mut frame = [bits, 0, 7, 0];
            let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(exit, MachineExit::Reexecute { program_counter: 1 });
            assert_eq!(frame, [bits, bits, 0, 0], "{bits:#x}");
        }
    }

    #[test]
    fn the_register_base_places_the_frame_in_the_stack() {
        let [first] = scratch();
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.load_frame_register(first, 0);
            macro_assembler.store_frame_register(1, first);
            macro_assembler.exit(ExitKind::Reexecute, 1);
        });
        let mut frame = [10, 11, 12, 13, 14, 15, 16, 17];
        machine.run(body, &mut frame, 3, false, &mut (), &[]);
        assert_eq!(frame, [10, 11, 12, 13, 13, 15, 16, 17]);
    }

    #[test]
    fn an_immediate_word_of_every_width_reaches_a_register() {
        let [first] = scratch();
        let words = [0, 7, 0xFFFF_FFFF, u64::MAX, 0x1234_5678_9ABC_DEF0];
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            for (register, word) in (0u16..).zip(words) {
                macro_assembler.load_immediate_word(first, word);
                macro_assembler.store_frame_register(register, first);
            }
            macro_assembler.exit(ExitKind::Reexecute, 0);
        });
        let mut frame = [1u64; 8];
        machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(frame[..5], words);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_register_load_traps_on_poison_in_debug() {
        let [first] = scratch();
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.set_program_counter(9);
            macro_assembler.load_frame_register(first, 3);
            macro_assembler.store_frame_register(5, first);
            macro_assembler.exit(ExitKind::Reexecute, 10);
        });
        let mut frame = [0u64; 8];
        frame[3] = crate::heap::Word::DEAD_REGISTER_BITS;
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(
            exit,
            MachineExit::DeadRegister {
                program_counter: 9,
                register: 3
            }
        );
        assert_eq!(frame[5], 0, "the read stopped the body");
    }

    /// A dead register is named by its number in the physical frame
    /// a template's read in an inlined scope and a simple node's alike, so that the exit can
    /// name it in the scope it lies in (`jit::resumption_after_exit`).
    #[cfg(debug_assertions)]
    #[test]
    fn a_dead_register_is_named_in_the_physical_frame() {
        let [first] = scratch();
        for physical_read in [false, true] {
            let mut machine = Machine::new();
            let body = machine.body(|macro_assembler| {
                macro_assembler.set_program_counter(9);
                macro_assembler.set_scope_offset(2);
                if physical_read {
                    macro_assembler.load_physical_register(first, 3);
                } else {
                    macro_assembler.load_frame_register(first, 1);
                }
                macro_assembler.exit(ExitKind::Reexecute, 10);
            });
            let mut frame = [0u64; 8];
            frame[3] = crate::heap::Word::DEAD_REGISTER_BITS;
            let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(
                exit,
                MachineExit::DeadRegister {
                    program_counter: 9,
                    register: 3
                }
            );
        }
    }

    /// A fake class object for the walks below: words the machine code
    /// reads at the layout's displacements from its handle, which is its
    /// address, since the tests' object space starts at 0.
    struct FakeClass {
        words: Vec<u64>,
    }

    impl FakeClass {
        fn new() -> FakeClass {
            FakeClass {
                words: vec![crate::heap::Immediate::NIL.bits(); 64],
            }
        }

        fn handle(&self) -> u64 {
            self.words.as_ptr().expose_provenance() as u64
        }

        fn set(&mut self, displacement: i32, word: u64) {
            let index = usize::try_from(displacement / 8).expect("a field lies after the start");
            self.words[index] = word;
        }
    }

    const NIL: u64 = crate::heap::Immediate::NIL.bits();

    /// A frame of a body taking no arguments, its receiver `receiver` and
    /// its current class `current_class`.
    fn frame_with(receiver: u64, current_class: u64) -> [u64; 16] {
        let mut frame = [0u64; 16];
        frame[usize::from(crate::heap::Heap::receiver_register(0))] = receiver;
        frame[usize::from(crate::heap::Heap::current_class_register(0))] = current_class;
        frame
    }

    /// Runs `load_enclosing_object` at `depth` on `frame`, answering what
    /// it left in register 15.
    fn enclosing_object(frame: &mut [u64; 16], depth: u16) -> u64 {
        let [first] = scratch();
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.load_enclosing_object(
                first,
                super::Operand::Slot(super::FrameSlot(crate::heap::Heap::receiver_register(0))),
                super::Operand::Slot(super::FrameSlot(crate::heap::Heap::current_class_register(
                    0,
                ))),
                depth,
            );
            macro_assembler.store_frame_register(15, first);
            macro_assembler.exit(ExitKind::Reexecute, 0);
        });
        machine.run(body, frame, 0, false, &mut (), &[]);
        frame[15]
    }

    /// `dispatch::kth_enclosing_object`'s ends: `self` at depth 0; `nil`
    /// at every positive depth for a frame with no current class, a
    /// top-level activation's; the enclosing object one level out; and
    /// `nil` where the declaring chain ends before the depth.
    #[test]
    fn the_enclosing_object_walk_answers_nil_where_the_chain_ends() {
        let layout = crate::heap::Heap::machine_layout();
        let enclosing = FakeClass::new();
        let mut class = FakeClass::new();
        class.set(layout.enclosing_displacement, enclosing.handle());
        let receiver = 0x1235;
        assert_eq!(
            enclosing_object(&mut frame_with(receiver, NIL), 0),
            receiver
        );
        assert_eq!(enclosing_object(&mut frame_with(receiver, NIL), 1), NIL);
        assert_eq!(enclosing_object(&mut frame_with(receiver, NIL), 3), NIL);
        let mut frame = frame_with(receiver, class.handle());
        assert_eq!(enclosing_object(&mut frame, 1), enclosing.handle());
        let mut frame = frame_with(receiver, class.handle());
        assert_eq!(enclosing_object(&mut frame, 2), NIL, "no declaring class");
    }

    /// The current class of a frame that takes no arguments, where its
    /// header holds it.
    fn current_class_of_no_arguments() -> super::Operand {
        super::Operand::Slot(super::FrameSlot(crate::heap::Heap::current_class_register(
            0,
        )))
    }

    /// `load_lexical_class` jumps to its `missing` label where
    /// `dispatch::kth_lexical_class` answers `None` -- no current class,
    /// a declaring chain shorter than the depth -- and answers N otherwise.
    #[test]
    fn the_lexical_class_walk_takes_its_missing_label_where_the_chain_ends() {
        let [first] = scratch();
        let layout = crate::heap::Heap::machine_layout();
        let declaring = FakeClass::new();
        let mut class = FakeClass::new();
        class.set(layout.declaring_class_displacement, declaring.handle());
        let lexical_class = |frame: &mut [u64; 16], depth: u16| {
            let mut machine = Machine::new();
            let body = machine.body(|macro_assembler| {
                let missing = macro_assembler.assembler().label();
                macro_assembler.load_lexical_class(
                    first,
                    current_class_of_no_arguments(),
                    depth,
                    missing,
                );
                macro_assembler.store_frame_register(15, first);
                macro_assembler.exit(ExitKind::Reexecute, 1);
                macro_assembler.assembler().bind(missing);
                macro_assembler.exit(ExitKind::Reexecute, 2);
            });
            let (exit, _) = machine.run(body, frame, 0, false, &mut (), &[]);
            (exit, frame[15])
        };
        let missing = MachineExit::Reexecute { program_counter: 2 };
        let found = MachineExit::Reexecute { program_counter: 1 };
        assert_eq!(lexical_class(&mut frame_with(0, NIL), 0).0, missing);
        assert_eq!(lexical_class(&mut frame_with(0, NIL), 1).0, missing);
        assert_eq!(
            lexical_class(&mut frame_with(0, class.handle()), 0),
            (found, class.handle())
        );
        assert_eq!(
            lexical_class(&mut frame_with(0, class.handle()), 1),
            (found, declaring.handle())
        );
        assert_eq!(
            lexical_class(&mut frame_with(0, class.handle()), 2).0,
            missing
        );
    }

    /// `load_superclass` exits at the send where `decide_super_send`
    /// raises its errors -- no current class, no superclass -- before it
    /// writes anything, and answers S otherwise.
    #[test]
    fn the_superclass_load_exits_where_there_is_no_current_class_or_superclass() {
        let [first] = scratch();
        let layout = crate::heap::Heap::machine_layout();
        let superclass = FakeClass::new();
        let without_superclass = FakeClass::new();
        let mut class = FakeClass::new();
        class.set(layout.superclass_displacement, superclass.handle());
        let load = |frame: &mut [u64; 16]| {
            let mut machine = Machine::new();
            let body = machine.body(|macro_assembler| {
                macro_assembler.load_superclass(first, current_class_of_no_arguments(), 7);
                macro_assembler.store_frame_register(15, first);
                macro_assembler.exit(ExitKind::Reexecute, 99);
            });
            let (exit, _) = machine.run(body, frame, 0, false, &mut (), &[]);
            (exit, frame[15])
        };
        let at_the_send = MachineExit::Reexecute { program_counter: 7 };
        assert_eq!(load(&mut frame_with(0, NIL)), (at_the_send, 0));
        assert_eq!(
            load(&mut frame_with(0, without_superclass.handle())),
            (at_the_send, 0)
        );
        assert_eq!(
            load(&mut frame_with(0, class.handle())),
            (
                MachineExit::Reexecute {
                    program_counter: 99
                },
                superclass.handle()
            )
        );
    }

    /// A fake eden for the allocation idioms: `words` of space, which the
    /// tests' object space, starting at 0, addresses by their own
    /// addresses, and a cursor over them, its top at the first word and
    /// its limit `limit_words` past it.
    struct FakeEden {
        words: Vec<u64>,
        cursor: Box<[u64; 2]>,
    }

    /// What eden held before an allocation, so that a test sees which
    /// words it wrote.
    const UNWRITTEN: u64 = 0xDEAD_BEEF;

    impl FakeEden {
        fn new(size: usize, limit_words: usize) -> FakeEden {
            let words = vec![UNWRITTEN; size];
            let start = words.as_ptr().expose_provenance() as u64;
            let cursor = Box::new([start, start + 8 * limit_words as u64]);
            FakeEden { words, cursor }
        }

        fn start(&self) -> u64 {
            self.words.as_ptr().expose_provenance() as u64
        }

        fn machine(&self) -> Machine {
            let mut machine = Machine::new();
            machine.set_block_word(
                crate::jit::stubs::BlockWord::EdenCursor,
                self.cursor.as_ptr().expose_provenance() as u64,
            );
            machine
        }

        fn top(&self) -> u64 {
            self.cursor[0]
        }
    }

    const HEADER: u64 = 0x0300_0000_0040_0005;
    const CLASS: u64 = 0x1230;

    /// Allocates an object of `size` in `eden` with `HEADER` and `CLASS`
    /// and fills `fields` of its fields with nil, the word in register 0
    /// and an exit at 1, or an exit at 2 when it takes the slow path; the
    /// register form's bytes in register 1 of the frame.
    fn allocate(eden: &FakeEden, size: ObjectSize, fields: usize) -> (MachineExit, u64) {
        let [first, second, third] = scratch();
        let mut machine = eden.machine();
        let body = machine.body(|macro_assembler| {
            let slow = macro_assembler.assembler().label();
            if let ObjectSize::Register(bytes) = size {
                macro_assembler.load_frame_register(bytes, 1);
            }
            macro_assembler.load_immediate_word(second, HEADER);
            macro_assembler.load_immediate_word(third, CLASS);
            macro_assembler.bump_allocate(first, size, second, third, slow);
            macro_assembler.nil_fill(first, 0, fields);
            macro_assembler.store_frame_register(0, first);
            macro_assembler.exit(ExitKind::Reexecute, 1);
            macro_assembler.assembler().bind(slow);
            macro_assembler.exit(ExitKind::Reexecute, 2);
        });
        let mut frame = [0u64; 4];
        if let ObjectSize::Register(_) = size {
            frame[1] = 8 * (fields as u64 + 2);
        }
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        (exit, frame[0])
    }

    const BUMPED: MachineExit = MachineExit::Reexecute { program_counter: 1 };
    const SLOW: MachineExit = MachineExit::Reexecute { program_counter: 2 };

    /// The inline bump places the block at the cursor's top, moves the
    /// top past it, and writes the header, the class word and, by
    /// `nil_fill`, the fields -- a straight line of stores for a few, a
    /// loop for more -- and nothing past them.
    #[test]
    fn an_allocation_bumps_the_cursor_and_writes_its_words() {
        for fields in [0, 2, 20] {
            let eden = FakeEden::new(64, 64);
            let (exit, object) = allocate(&eden, ObjectSize::Constant(fields + 1), fields);
            assert_eq!((exit, object), (BUMPED, eden.start()), "{fields} fields");
            assert_eq!(eden.top(), eden.start() + 8 * (fields as u64 + 2));
            assert_eq!(eden.words[..2], [HEADER, CLASS]);
            assert!(eden.words[2..2 + fields].iter().all(|word| *word == NIL));
            assert_eq!(eden.words[2 + fields], UNWRITTEN, "{fields} fields");
        }
    }

    /// The bytes in a register bump as a constant's do.
    #[test]
    fn an_allocation_of_a_size_in_a_register_bumps_as_a_constant_one() {
        let [_, _, _, fourth] = scratch();
        let eden = FakeEden::new(16, 16);
        let (exit, object) = allocate(&eden, ObjectSize::Register(fourth), 3);
        assert_eq!((exit, object), (BUMPED, eden.start()));
        assert_eq!(eden.top(), eden.start() + 8 * 5);
        assert_eq!(eden.words[..5], [HEADER, CLASS, NIL, NIL, NIL]);
        assert_eq!(eden.words[5], UNWRITTEN);
    }

    /// A count the header cannot hold puts the overflow word before the
    /// header, and the object's word is the header's.
    #[test]
    fn a_large_count_takes_an_overflow_word_before_the_header() {
        let fields = 300;
        let eden = FakeEden::new(400, 400);
        let (exit, object) = allocate(&eden, ObjectSize::Constant(fields + 1), fields);
        assert_eq!((exit, object), (BUMPED, eden.start() + 8));
        assert_eq!(eden.top(), eden.start() + 8 * (fields as u64 + 3));
        assert_eq!(eden.words[0], (0xFF << 56) | (fields as u64 + 1));
        assert_eq!(eden.words[1..3], [HEADER, CLASS]);
        assert!(eden.words[3..3 + fields].iter().all(|word| *word == NIL));
        assert_eq!(eden.words[3 + fields], UNWRITTEN);
    }

    /// A block that would end past the limit, and one at or past the
    /// large-object threshold, which the inline bump never places, take
    /// the slow path with nothing written; one that ends at the limit is
    /// placed.
    #[test]
    fn a_block_past_the_limit_or_large_takes_the_slow_path() {
        let eden = FakeEden::new(16, 3);
        assert_eq!(allocate(&eden, ObjectSize::Constant(3), 2).0, SLOW);
        assert_eq!(eden.top(), eden.start());
        assert!(eden.words.iter().all(|word| *word == UNWRITTEN));
        assert_eq!(allocate(&eden, ObjectSize::Constant(2), 1).0, BUMPED);
        let eden = FakeEden::new(16, 16);
        assert_eq!(allocate(&eden, ObjectSize::Constant(4096), 0).0, SLOW);
        assert_eq!(eden.top(), eden.start());
    }

    /// A limit below the top refuses every bump, as `Reservation::bump`'s
    /// does.
    // spec: vm.heap.bump-limit-within-committed
    #[test]
    fn a_limit_below_the_top_refuses_the_inline_bump() {
        let mut eden = FakeEden::new(16, 16);
        eden.cursor[1] = eden.start() - 8;
        assert_eq!(allocate(&eden, ObjectSize::Constant(1), 0).0, SLOW);
        assert_eq!(eden.top(), eden.start());
    }

    /// A leaf the tests' tables hold where no leaf is expected.
    fn no_leaf(_: &mut Vec<u64>, _: [u64; 3]) -> u64 {
        panic!("no leaf is called")
    }

    /// The write barrier's leaf, standing in for `Heap::remember`: records
    /// the holder it is handed, and answers it, as the leaf does.
    fn record_holder(remembered: &mut Vec<u64>, arguments: [u64; 3]) -> u64 {
        remembered.push(arguments[0]);
        arguments[0]
    }

    /// The leaves the barrier's tests run with: only `Leaf::Remember`'s
    /// records anything.
    fn barrier_leaves() -> Vec<ns_memory::Leaf<Vec<u64>>> {
        let remember = crate::jit::leaves::Leaf::Remember as usize;
        (0..=remember)
            .map(|index| {
                if index == remember {
                    record_holder as ns_memory::Leaf<Vec<u64>>
                } else {
                    no_leaf as ns_memory::Leaf<Vec<u64>>
                }
            })
            .collect()
    }

    /// Stores `value` into field 0 of a holder of the header `header` that
    /// lies `holder` bytes into the object space, through the barrier --
    /// `store_with_barrier`, or, when `computed` says so,
    /// `store_with_barrier_at` an address computed beforehand: answers
    /// the field and the holders the leaf was asked to remember, having
    /// checked that the holder's register still holds it after the store,
    /// on either path.
    fn store_through_barrier(
        holder: u64,
        header: u64,
        value: u64,
        computed: bool,
    ) -> (u64, Vec<u64>) {
        let layout = crate::heap::Heap::machine_layout();
        let [first, second, third, fourth] = scratch();
        let word_index =
            |displacement: i32| usize::try_from(displacement / 8).expect("after the start");
        let mut words = [0u64; 4];
        words[word_index(layout.header_displacement)] = header;
        let address = words.as_mut_ptr().expose_provenance() as u64;
        let mut machine = Machine::new();
        machine.set_block_word(
            crate::jit::stubs::BlockWord::ObjectSpaceBase,
            address.wrapping_sub(holder),
        );
        let body = machine.body(|macro_assembler| {
            macro_assembler.load_frame_register(first, 0);
            macro_assembler.load_frame_register(second, 1);
            if computed {
                let object_space = macro_assembler.roles().object_space;
                let assembler = macro_assembler.assembler();
                assembler.move_register(fourth, first);
                assembler.add(fourth, object_space);
                macro_assembler.store_with_barrier_at(
                    first,
                    Memory {
                        base: fourth,
                        displacement: layout.fields_displacement,
                    },
                    second,
                    third,
                );
            } else {
                macro_assembler.store_with_barrier(
                    first,
                    layout.fields_displacement,
                    second,
                    third,
                );
            }
            macro_assembler.store_frame_register(2, first);
            macro_assembler.exit(ExitKind::Reexecute, 1);
        });
        let mut frame = [holder, value, 0, 0];
        let mut remembered = Vec::new();
        let (exit, _) = machine.run(
            body,
            &mut frame,
            0,
            false,
            &mut remembered,
            &barrier_leaves(),
        );
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 1 });
        assert_eq!(frame[2], holder, "the barrier keeps its holder");
        (words[word_index(layout.fields_displacement)], remembered)
    }

    /// The barrier stores the word in every case, and calls the leaf only
    /// past its four early outs, as `Heap::write_barrier` remembers only an
    /// old holder that came to name a young object and `Heap::remember`
    /// only one whose bit is clear.
    #[test]
    fn the_barrier_remembers_only_an_old_holder_of_a_young_object_not_yet_remembered() {
        let layout = crate::heap::Heap::machine_layout();
        let nursery_end = u64::try_from(layout.nursery_end).expect("a positive offset");
        let remembered_bit = u64::from(layout.remembered_bit.cast_unsigned());
        let (old, young) = (nursery_end + 0x100, 0x100);
        let (young_value, old_value) = (0x2000, nursery_end + 0x800);
        let integer = crate::heap::Immediate::small_integer(5)
            .expect("a small integer")
            .bits();
        // A header whose bits above and below the remembered bit are set
        // -- a word count, an identity hash, the mark, the age, a guard --
        // but not that bit: only the bit decides.
        let busy_header = !remembered_bit;
        for computed in [false, true] {
            assert_eq!(
                store_through_barrier(old, 0, young_value, computed),
                (young_value, vec![old]),
                "an old holder of a young object"
            );
            assert_eq!(
                store_through_barrier(old, busy_header, young_value, computed),
                (young_value, vec![old]),
                "an old holder whose header has every other bit set"
            );
            for (holder, header, value, case) in [
                (old, 0, integer, "an immediate"),
                (old, 0, NIL, "nil"),
                (old, 0, 0, "the word 0"),
                (young, 0, young_value, "a young holder"),
                (old, 0, old_value, "an old value"),
                (old, remembered_bit, young_value, "a remembered holder"),
            ] {
                assert_eq!(
                    store_through_barrier(holder, header, value, computed),
                    (value, Vec::new()),
                    "{case}"
                );
            }
        }
    }

    /// The offset from `words`' start of the address `load_element_address`
    /// or, when `bytes` says so, `load_byte_address` computes for the
    /// `SmallInteger` word `index` of the object whose word is `object`,
    /// the object space starting at `words`; `None` where it fails.
    fn indexed_offset(words: &[u64], object: u64, index: u64, bytes: bool) -> Option<u64> {
        let [first, second, third, fourth] = scratch();
        let address = words.as_ptr().expose_provenance() as u64;
        let mut machine = Machine::new();
        machine.set_block_word(crate::jit::stubs::BlockWord::ObjectSpaceBase, address);
        let body = machine.body(|macro_assembler| {
            let failed = macro_assembler.assembler().label();
            macro_assembler.load_frame_register(first, 0);
            macro_assembler.load_frame_register(second, 1);
            if bytes {
                macro_assembler.load_byte_address(first, second, third, fourth, failed);
            } else {
                macro_assembler.load_element_address(first, second, third, failed);
            }
            macro_assembler.store_frame_register(2, third);
            macro_assembler.store_frame_register(3, first);
            macro_assembler.exit(ExitKind::Reexecute, 1);
            macro_assembler.assembler().bind(failed);
            macro_assembler.store_frame_register(3, first);
            macro_assembler.exit(ExitKind::Reexecute, 2);
        });
        let mut frame = [object, index, 0, 0];
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(frame[3], object, "the check keeps its object");
        (exit == MachineExit::Reexecute { program_counter: 1 }).then(|| frame[2] - address)
    }

    /// The word of the `SmallInteger` `value`.
    fn integer(value: i64) -> u64 {
        crate::heap::Immediate::small_integer(value)
            .expect("a small integer")
            .bits()
    }

    /// An `Array`'s element's address is its field's, for every index
    /// from 1 to its count -- its header's, or its overflow word's -- and
    /// nothing else passes: an index out of range, below 1 or not a
    /// `SmallInteger`, a receiver of another format, an immediate, `nil`.
    #[test]
    fn an_element_address_is_found_exactly_for_an_index_in_range() {
        let layout = crate::heap::Heap::machine_layout();
        let array = layout.indexable_pointers_format;
        let fields = u64::try_from(layout.fields_displacement).expect("a positive displacement");
        let mut words = vec![0u64; 4];
        // The object at offset 8, its header there, after its overflow word.
        words[1] = header_of(array, 4);
        let element = |index: i64| Some(8 + fields + (index.unsigned_abs() - 1) * 8);
        for index in 1..=3 {
            assert_eq!(
                indexed_offset(&words, 8, integer(index), false),
                element(index)
            );
        }
        for index in [0, 4, -1, i64::from(i32::MAX), -(1 << 40)] {
            assert_eq!(
                indexed_offset(&words, 8, integer(index), false),
                None,
                "{index}"
            );
        }
        assert_eq!(
            indexed_offset(&words, 8, NIL, false),
            None,
            "nil as the index"
        );
        assert_eq!(
            indexed_offset(&words, 8, 16, false),
            None,
            "an object as the index"
        );
        assert_eq!(
            indexed_offset(&words, integer(8), integer(1), false),
            None,
            "an immediate"
        );
        assert_eq!(indexed_offset(&words, NIL, integer(1), false), None, "nil");
        words[1] = header_of(0, 4);
        assert_eq!(
            indexed_offset(&words, 8, integer(1), false),
            None,
            "an instance"
        );
        words[1] = header_of(array, 255);
        words[0] = (0xFF << 56) | 301;
        assert_eq!(
            indexed_offset(&words, 8, integer(300), false),
            element(300),
            "the overflow's last"
        );
        assert_eq!(
            indexed_offset(&words, 8, integer(301), false),
            None,
            "past the overflow's count"
        );
        words[1] = header_of(array, 255) | 0xFFF_FFFF_FFC0_0000 & !(0xFF << 56) & !0x07C0_0000;
        assert_eq!(
            indexed_offset(&words, 8, integer(300), false),
            element(300),
            "a header with its hash, age and other bits set"
        );
    }

    /// A ByteArray's byte lies at its data's aligned start plus the index
    /// less 1, wherever the object lies, for every index from 1 to its
    /// size -- its data words' bytes less the unused ones, its count its
    /// header's or its overflow word's -- and nothing else passes.
    #[test]
    fn a_byte_address_is_found_exactly_for_an_index_in_range() {
        let layout = crate::heap::Heap::machine_layout();
        let format = layout.aligned_bytes_format;
        let unused = |count: u64| {
            i32::try_from(count << layout.unused_bytes_shift).expect("the unused bytes fit 32 bits")
        };
        // A ByteArray of `size` bytes: its class word, the alignment
        // reserve and its data words.
        let count = |size: u64| 4 + size.div_ceil(8);
        for object in [8u64, 16, 24, 32] {
            let mut words = vec![0u64; 512];
            let header = (object / 8) as usize;
            let data = (object + 16).next_multiple_of(32);
            for size in [1u64, 8, 13, 16] {
                let unused_bytes = (8 - size % 8) % 8;
                words[header] = header_of(format | unused(unused_bytes), count(size));
                for index in 1..=size {
                    assert_eq!(
                        indexed_offset(&words, object, integer(index as i64), true),
                        Some(data + index - 1),
                        "object {object}, size {size}, index {index}"
                    );
                }
                for index in [0, size as i64 + 1, -1] {
                    assert_eq!(
                        indexed_offset(&words, object, integer(index), true),
                        None,
                        "object {object}, size {size}, index {index}"
                    );
                }
            }
            // A size past what the header counts, from the overflow word.
            let size = 2001;
            words[header - 1] = (0xFF << 56) | count(size);
            words[header] = header_of(format | unused(7), 255);
            assert_eq!(
                indexed_offset(&words, object, integer(2001), true),
                Some(data + 2000),
                "the overflow's last byte"
            );
            assert_eq!(indexed_offset(&words, object, integer(2002), true), None);
            assert_eq!(
                indexed_offset(&words, object, NIL, true),
                None,
                "nil as the index"
            );
        }
        let mut words = vec![0u64; 8];
        for other in [
            0,
            layout.indexable_pointers_format,
            16 << layout.unused_bytes_shift,
        ] {
            words[1] = header_of(other, 6);
            assert_eq!(
                indexed_offset(&words, 8, integer(1), true),
                None,
                "format bits {other}"
            );
        }
        assert_eq!(
            indexed_offset(&words, integer(8), integer(1), true),
            None,
            "an immediate"
        );
    }

    /// Whether `check_array_index` lets element `index` of `object`
    /// through: the object whose header is `words[1]` when `object` is
    /// `None`, the word `object` otherwise.
    fn index_checked(words: &[u64], object: Option<u64>, index: u16) -> bool {
        let [first, second] = scratch();
        let address = words.as_ptr().expose_provenance() as u64;
        let mut machine = Machine::new();
        machine.set_block_word(crate::jit::stubs::BlockWord::ObjectSpaceBase, address);
        let body = machine.body(|macro_assembler| {
            let failed = macro_assembler.assembler().label();
            macro_assembler.load_frame_register(first, 0);
            macro_assembler.check_array_index(first, index, second, failed);
            macro_assembler.store_frame_register(1, first);
            macro_assembler.exit(ExitKind::Reexecute, 1);
            macro_assembler.assembler().bind(failed);
            macro_assembler.store_frame_register(1, first);
            macro_assembler.exit(ExitKind::Reexecute, 2);
        });
        let word = object.unwrap_or(8);
        let mut frame = [word, 0];
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(frame[1], word, "the check keeps its object");
        exit == MachineExit::Reexecute { program_counter: 1 }
    }

    /// The header of an object of the format bits `format` with `count`
    /// words after it.
    fn header_of(format: i32, count: u64) -> u64 {
        let layout = crate::heap::Heap::machine_layout();
        u64::try_from(format).expect("format bits") | (count << layout.word_count_shift)
    }

    /// The check lets through exactly the elements an `Array` has --
    /// counted by its header or, past 253, by its overflow word -- and
    /// refuses any other format, an immediate and `nil`.
    #[test]
    fn the_array_check_lets_through_exactly_an_arrays_elements() {
        let layout = crate::heap::Heap::machine_layout();
        let array = layout.indexable_pointers_format;
        let mut words = vec![0u64; 4];
        words[1] = header_of(array, 3);
        assert!(index_checked(&words, None, 0));
        assert!(index_checked(&words, None, 1));
        assert!(!index_checked(&words, None, 2), "past the elements");
        assert!(!index_checked(&words, None, 300), "far past the elements");
        words[1] = header_of(0, 3);
        assert!(!index_checked(&words, None, 0), "an instance's fields");
        let integer = crate::heap::Immediate::small_integer(8)
            .expect("a small integer")
            .bits();
        assert!(!index_checked(&words, Some(integer), 0), "an immediate");
        assert!(!index_checked(&words, Some(NIL), 0), "nil");
        words[1] = header_of(array, 254);
        assert!(
            index_checked(&words, None, 252),
            "the header's last element"
        );
        assert!(!index_checked(&words, None, 253), "past the header's count");
        words[1] = header_of(array, 255);
        words[0] = (0xFF << 56) | 300;
        assert!(index_checked(&words, None, 253), "below the overflow mark");
        assert!(
            index_checked(&words, None, 298),
            "the overflow's last element"
        );
        assert!(
            !index_checked(&words, None, 299),
            "past the overflow's count"
        );
    }

    /// A frame number word, as a frame's header holds its guard and its
    /// entered level.
    fn number(value: u64) -> u64 {
        let layout = crate::heap::Heap::machine_layout();
        (value << layout.tag_bits) | u64::try_from(layout.small_integer_tag).expect("a low bit")
    }

    /// An application id table of `rows`, each a slot base and flags, as
    /// `heap/application_ids.rs` lays it out, each row's other words 0.
    fn application_rows(rows: &[(u64, u64)]) -> Vec<u64> {
        let layout = crate::heap::Heap::machine_layout();
        let words = 1 << (layout.application_row_shift - 3);
        let mut table = vec![0u64; rows.len() * words];
        let word = |displacement: i32| usize::try_from(displacement / 8).expect("in the row");
        for (row, (slot_base, flags)) in rows.iter().enumerate() {
            table[row * words + word(layout.application_slot_base_displacement)] = *slot_base;
            table[row * words + word(layout.application_flags_displacement)] = *flags;
        }
        table
    }

    /// The application id table of a chain of `depth` applications, row
    /// `index` the application at depth `index`, each with its length, own
    /// word, parent, jump pointer and primary display, inline, as
    /// `Heap::display_over` makes them.
    fn chain_rows(depth: usize) -> Vec<u64> {
        let layout = crate::heap::Heap::machine_layout();
        let words = 1usize << (layout.application_row_shift - 3);
        let word = |displacement: i32| usize::try_from(displacement / 8).expect("in the row");
        let primary_length = usize::try_from(layout.application_primary_length).expect("small");
        // Myers' jump pointers: (jump, jump's length) per depth.
        let mut jumps: Vec<Option<(usize, usize)>> = Vec::with_capacity(depth);
        for index in 0..depth {
            let jump = index.checked_sub(1).map(|parent| {
                let parent_length = parent + 1;
                match jumps[parent] {
                    Some((jump, jump_length))
                        if jumps[jump].is_some()
                            && parent_length - jump_length
                                == jump_length - jumps[jump].map_or(0, |(_, length)| length) =>
                    {
                        jumps[jump].expect("checked")
                    }
                    _ => (parent, parent_length),
                }
            });
            jumps.push(jump);
        }
        let mut table = vec![0u64; depth * words];
        for index in 0..depth {
            let row = &mut table[index * words..(index + 1) * words];
            row[word(layout.application_length_displacement)] = index as u64 + 1;
            row[word(layout.application_own_word_displacement)] = number(index as u64);
            row[word(layout.application_parent_displacement)] = index
                .checked_sub(1)
                .map_or(0, |parent| number(parent as u64));
            if let Some((jump, jump_length)) = jumps[index] {
                row[word(layout.application_jump_displacement)] = number(jump as u64);
                row[word(layout.application_jump_length_displacement)] = jump_length as u64;
            }
            let display = word(layout.application_display_displacement);
            for ancestor in 0..=index.min(primary_length - 1) {
                row[display + ancestor] = number(ancestor as u64);
            }
        }
        table
    }

    /// Whether `jump_unless_display_holds` falls through for the
    /// application word `application` and the level word `level`, the
    /// level `known` to the code or read, against `table` of `rows` rows.
    fn display_holds(
        application: u64,
        level: u64,
        known: Option<KnownLevel>,
        table: &[u64],
        rows: u64,
    ) -> bool {
        let [first, second] = scratch();
        let mut machine = machine_with_rows(table, rows);
        let body = machine.body(|macro_assembler| {
            let missing = macro_assembler.assembler().label();
            macro_assembler.load_frame_register(first, 1);
            macro_assembler.load_frame_register(second, 2);
            let level_word = macro_assembler.frame_slot(2);
            macro_assembler.jump_unless_display_holds(first, second, level_word, known, missing);
            macro_assembler.exit(ExitKind::Reexecute, 1);
            macro_assembler.assembler().bind(missing);
            macro_assembler.exit(ExitKind::Reexecute, 2);
        });
        let mut frame = [0u64; 16];
        frame[1] = application;
        frame[2] = level;
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        match exit {
            MachineExit::Reexecute { program_counter: 1 } => true,
            MachineExit::Reexecute { program_counter: 2 } => false,
            other => panic!("unexpected exit {other:?}"),
        }
    }

    /// Machine code's display check answers as `Heap::receiver_has_level`
    /// over a chain deeper than the primary display, at every pair of an
    /// application and a level, through the display's entry inline in the
    /// row and the walk past it, with the level read from its row and
    /// with the level a customized copy knows; and refuses an application
    /// word that is no `SmallInteger` -- a class object's `nil` -- a level
    /// other than the known one, a vacant row and a word past the rows,
    /// without following any of them.
    // spec: vm.dispatch.class-chain-is-application-chain
    #[test]
    fn the_display_check_answers_every_level_of_a_chain_and_refuses_a_word_it_cannot_follow() {
        const DEPTH: usize = 80;
        let mut table = chain_rows(DEPTH);
        let rows = DEPTH as u64;
        let known = |level: usize| {
            Some(KnownLevel {
                word: number(level as u64),
                length: u32::try_from(level + 1).expect("small"),
            })
        };
        for application in 0..DEPTH {
            for level in 0..DEPTH {
                for knowing in [None, known(level)] {
                    assert_eq!(
                        display_holds(
                            number(application as u64),
                            number(level as u64),
                            knowing,
                            &table,
                            rows
                        ),
                        level <= application,
                        "application {application}, level {level}, known {knowing:?}"
                    );
                }
            }
        }
        for knowing in [None, known(0)] {
            assert!(!display_holds(NIL, number(0), knowing, &table, rows), "nil");
            assert!(
                !display_holds(number(rows), number(0), knowing, &table, rows),
                "an application past the rows"
            );
        }
        assert!(
            !display_holds(number(5), number(rows), None, &table, rows),
            "a level past the rows"
        );
        assert!(
            !display_holds(number(5), number(2), known(3), &table, rows),
            "a level other than the known one"
        );
        let words = 1usize << (crate::heap::Heap::machine_layout().application_row_shift - 3);
        table[3 * words..4 * words].fill(0);
        assert!(
            !display_holds(number(40), number(3), None, &table, rows),
            "a vacant level"
        );
        for knowing in [None, known(0)] {
            assert!(
                !display_holds(number(3), number(0), knowing, &table, rows),
                "a vacant application"
            );
        }
    }

    /// A machine whose application id table is `table`, of `rows` rows.
    fn machine_with_rows(table: &[u64], rows: u64) -> Machine {
        use crate::heap::machine_words::MachineWord;
        let mut machine = Machine::new();
        machine.set_machine_word(
            MachineWord::ApplicationIds,
            table.as_ptr().expose_provenance() as u64,
        );
        machine.set_machine_word(MachineWord::ApplicationIdRows, rows);
        machine
    }

    /// An object's words for the own-slot tests: an overflow word, the
    /// header and the class word `class`, then `fields` fields, field
    /// `index` holding `1000 + index`.
    fn instance_words(header: u64, overflow: u64, class: u64, fields: usize) -> Vec<u64> {
        let mut words = vec![overflow, header, class];
        words.extend((0..fields).map(|index| 1000 + index as u64));
        words
    }

    /// The handle of the object `instance_words` laid out, its header its
    /// second word, in the tests' object space, which starts at 0.
    fn instance_handle(words: &[u64]) -> u64 {
        let layout = crate::heap::Heap::machine_layout();
        let header = words.as_ptr().expose_provenance() as u64 + 8;
        header - u64::try_from(layout.header_displacement).expect("the header follows the start")
    }

    /// The header of an instance with guard `guard` and `fields` fields.
    fn instance_header(guard: u64, fields: u64) -> u64 {
        header_of(0, fields + 1) | guard
    }

    /// Runs `check_own_slot_guard` and `load_own_slot_address` for
    /// `own_index` on a frame whose receiver is `receiver` and whose guard
    /// and entered level are `recorded.0` and `recorded.1`, against
    /// `table` of `rows` rows: the field read, or the program counter of
    /// the exit taken, 2 for the guard's cold path, 3 for a field that is
    /// not there.
    fn own_slot_read(
        receiver: u64,
        recorded: (u64, u64),
        own_index: i32,
        table: &[u64],
        rows: u64,
    ) -> Result<u64, u32> {
        let layout = crate::heap::Heap::machine_layout();
        let [first, second, third, fourth] = scratch();
        let mut machine = machine_with_rows(table, rows);
        let body = machine.body(|macro_assembler| {
            let (cold, failed) = (
                macro_assembler.assembler().label(),
                macro_assembler.assembler().label(),
            );
            let words = macro_assembler.own_slot_words(0);
            macro_assembler.load_frame_register(first, crate::heap::Heap::receiver_register(0));
            macro_assembler.check_own_slot_guard(words, first, second, cold);
            macro_assembler.load_own_slot_address(words, own_index, first, third, second, failed);
            macro_assembler.assembler().load(
                ns_assembler::Width::Word64,
                fourth,
                Memory {
                    base: third,
                    displacement: layout.fields_displacement,
                },
            );
            macro_assembler.store_frame_register(15, fourth);
            macro_assembler.exit(ExitKind::Reexecute, 1);
            macro_assembler.assembler().bind(cold);
            macro_assembler.exit(ExitKind::Reexecute, 2);
            macro_assembler.assembler().bind(failed);
            macro_assembler.exit(ExitKind::Reexecute, 3);
        });
        let (guard_register, level_register) = crate::heap::Heap::own_slot_registers(0);
        let mut frame = frame_with(receiver, NIL);
        frame[usize::from(guard_register)] = number(recorded.0);
        frame[usize::from(level_register)] = number(recorded.1);
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        match exit {
            MachineExit::Reexecute { program_counter: 1 } => Ok(frame[15]),
            MachineExit::Reexecute { program_counter } => Err(program_counter),
            other => panic!("unexpected exit {other:?}"),
        }
    }

    /// The own-slot idioms read exactly the field `check_own_slots` and
    /// `Heap::activation_slot_base` address: the receiver's guard must be
    /// the frame's and not `NONE`, the entered level must have a row, and
    /// the slot base plus the index must be one of the instance's fields,
    /// counted by its header or, past 254 fields, its overflow word.
    #[test]
    fn an_own_slot_is_read_exactly_where_the_guard_and_the_level_place_it() {
        const COLD: Result<u64, u32> = Err(2);
        const MISSING: Result<u64, u32> = Err(3);
        let layout = crate::heap::Heap::machine_layout();
        let table = application_rows(&[(0, 0), (2, 0)]);
        let words = instance_words(instance_header(5, 4), 0, NIL, 4);
        let object = instance_handle(&words);
        assert_eq!(own_slot_read(object, (5, 1), 1, &table, 2), Ok(1003));
        assert_eq!(own_slot_read(object, (5, 1), 0, &table, 2), Ok(1002));
        assert_eq!(
            own_slot_read(object, (5, 0), 3, &table, 2),
            Ok(1003),
            "level 0's base"
        );
        assert_eq!(
            own_slot_read(object, (5, 1), 2, &table, 2),
            MISSING,
            "past the fields"
        );
        assert_eq!(
            own_slot_read(object, (5, 1), -3, &table, 2),
            MISSING,
            "below them"
        );
        assert_eq!(
            own_slot_read(object, (6, 1), 1, &table, 2),
            COLD,
            "another guard"
        );
        assert_eq!(
            own_slot_read(object, (5, 2), 1, &table, 2),
            MISSING,
            "no row"
        );
        assert_eq!(
            own_slot_read(object, (5, 1), 1, &table, 1),
            MISSING,
            "past the bound"
        );
        assert_eq!(
            own_slot_read(object, (5, u64::from(u32::MAX)), 1, &table, 2),
            MISSING,
            "UNREGISTERED"
        );
        assert_eq!(
            own_slot_read(number(7), (5, 1), 1, &table, 2),
            COLD,
            "an immediate"
        );
        assert_eq!(own_slot_read(NIL, (5, 1), 1, &table, 2), COLD, "nil");
        let unguarded = instance_words(instance_header(0, 4), 0, NIL, 4);
        let unguarded = instance_handle(&unguarded);
        assert_eq!(
            own_slot_read(unguarded, (0, 1), 1, &table, 2),
            COLD,
            "NONE never matches"
        );
        let array = instance_words(
            header_of(layout.indexable_pointers_format, 5) | 5,
            0,
            NIL,
            4,
        );
        let array = instance_handle(&array);
        assert_eq!(
            own_slot_read(array, (5, 1), 1, &table, 2),
            MISSING,
            "no instance"
        );
        let overflow = u64::try_from(layout.word_count_overflow).expect("a count");
        let large = instance_words(header_of(0, overflow) | 5, 301, NIL, 300);
        let large = instance_handle(&large);
        assert_eq!(
            own_slot_read(large, (5, 1), 297, &table, 2),
            Ok(1299),
            "the overflow's"
        );
        assert_eq!(
            own_slot_read(large, (5, 1), 298, &table, 2),
            MISSING,
            "past it"
        );
    }

    /// `jump_if_value_slots` jumps exactly where `check_value_slot` may
    /// refuse: for a receiver whose class's row carries the value flag,
    /// and whose class names no row the table records.
    #[test]
    fn the_value_check_is_taken_exactly_for_a_value_classs_instance() {
        let [first, second] = scratch();
        let layout = crate::heap::Heap::machine_layout();
        let flag = u64::try_from(layout.application_value_slots_flag).expect("a flag");
        let table = application_rows(&[(0, 0), (0, flag)]);
        let checked = |application_word: u64, rows: u64| {
            let mut class = FakeClass::new();
            class.set(layout.application_displacement, application_word);
            let words = instance_words(instance_header(5, 1), 0, class.handle(), 1);
            let mut machine = machine_with_rows(&table, rows);
            let body = machine.body(|macro_assembler| {
                let label = macro_assembler.assembler().label();
                macro_assembler.load_frame_register(first, 0);
                macro_assembler.jump_if_value_slots(first, second, label);
                macro_assembler.store_frame_register(1, first);
                macro_assembler.exit(ExitKind::Reexecute, 1);
                macro_assembler.assembler().bind(label);
                macro_assembler.store_frame_register(1, first);
                macro_assembler.exit(ExitKind::Reexecute, 2);
            });
            let receiver = instance_handle(&words);
            let mut frame = [receiver, 0];
            let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(frame[1], receiver, "the receiver is kept");
            exit == MachineExit::Reexecute { program_counter: 2 }
        };
        assert!(!checked(number(0), 2), "no value class");
        assert!(checked(number(1), 2), "a value class");
        assert!(checked(number(2), 2), "no row");
        assert!(checked(number(1), 1), "past the bound");
        assert!(checked(NIL, 2), "no application");
    }
}
