//! Every x64 operation, over every register and the displacements and
//! immediates at the edges of each encoding's forms, held to the text an
//! independent disassembler reads back from its bytes.

use iced_x86::{Code, Decoder, DecoderOptions, Formatter, Instruction, IntelFormatter, Mnemonic};
use ns_assembler::{
    Assembled, Assembler, AssemblyError, Condition, Encoder, FloatArithmetic, FloatRegister, Label,
    Memory, Register, Rewritable, Rounding, Width, X64, x64,
};

const QUADWORD_NAMES: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];
const DOUBLEWORD_NAMES: [&str; 16] = [
    "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d",
    "r13d", "r14d", "r15d",
];
const WORD_NAMES: [&str; 16] = [
    "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w", "r12w", "r13w",
    "r14w", "r15w",
];
const BYTE_NAMES: [&str; 16] = [
    "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b", "r12b",
    "r13b", "r14b", "r15b",
];

/// The displacements at the edges of the forms: none, a byte, a doubleword.
const DISPLACEMENTS: [i32; 8] = [0, 1, -1, 127, 128, -128, -129, i32::MAX];

/// The immediates at the edges of the sign-extended byte and doubleword forms.
const IMMEDIATES: [i32; 9] = [0, 1, -1, 127, 128, -128, -129, i32::MAX, i32::MIN];

fn registers() -> impl Iterator<Item = Register> {
    (0..16).map(Register)
}

fn name(register: Register) -> &'static str {
    QUADWORD_NAMES[usize::from(register.0)]
}

fn float_registers() -> impl Iterator<Item = FloatRegister> {
    (0..16).map(FloatRegister)
}

fn float_name(register: FloatRegister) -> String {
    format!("xmm{}", register.0)
}

/// A number as the Intel formatter writes it: nine and below in decimal,
/// the rest in upper-case hexadecimal with an `h`, and a leading zero
/// before a letter.
fn number(value: u64) -> String {
    if value <= 9 {
        return value.to_string();
    }
    let digits = format!("{value:X}");
    if digits.starts_with(|digit: char| digit.is_ascii_alphabetic()) {
        format!("0{digits}h")
    } else {
        format!("{digits}h")
    }
}

/// A 32-bit immediate sign-extended to a 64-bit operand.
fn immediate(value: i32) -> String {
    number(i64::from(value).cast_unsigned())
}

fn memory_text(memory: Memory) -> String {
    let base = name(memory.base);
    let displacement = i64::from(memory.displacement);
    match displacement.cmp(&0) {
        std::cmp::Ordering::Equal => format!("[{base}]"),
        std::cmp::Ordering::Greater => format!("[{base}+{}]", number(displacement.cast_unsigned())),
        std::cmp::Ordering::Less => format!("[{base}-{}]", number(displacement.unsigned_abs())),
    }
}

fn memories() -> impl Iterator<Item = Memory> {
    registers().flat_map(|base| {
        DISPLACEMENTS
            .into_iter()
            .map(move |displacement| Memory { base, displacement })
    })
}

fn decode(bytes: &[u8]) -> Vec<Instruction> {
    let mut decoder = Decoder::with_ip(64, bytes, 0, DecoderOptions::NONE);
    let mut instructions = Vec::new();
    while decoder.can_decode() {
        let instruction = decoder.decode();
        assert_ne!(
            instruction.code(),
            Code::INVALID,
            "{bytes:02X?} does not decode"
        );
        instructions.push(instruction);
    }
    instructions
}

fn disassemble(bytes: &[u8]) -> String {
    let mut formatter = IntelFormatter::new();
    let lines: Vec<String> = decode(bytes)
        .iter()
        .map(|instruction| {
            let mut text = String::new();
            formatter.format(instruction, &mut text);
            text
        })
        .collect();
    lines.join("\n")
}

fn assembled(build: impl FnOnce(&mut Assembler<X64>)) -> Assembled {
    let mut assembler = Assembler::<X64>::new();
    build(&mut assembler);
    match assembler.finish() {
        Ok(assembled) => assembled,
        Err(error) => panic!("assembly failed: {error}"),
    }
}

fn bytes(build: impl FnOnce(&mut Assembler<X64>)) -> Vec<u8> {
    assembled(build).bytes
}

fn text(build: impl FnOnce(&mut Assembler<X64>)) -> String {
    disassemble(&bytes(build))
}

#[test]
fn the_register_constants_are_the_machine_numbers() {
    let constants = [
        x64::RAX,
        x64::RCX,
        x64::RDX,
        x64::RBX,
        x64::RSP,
        x64::RBP,
        x64::RSI,
        x64::RDI,
        x64::R8,
        x64::R9,
        x64::R10,
        x64::R11,
        x64::R12,
        x64::R13,
        x64::R14,
        x64::R15,
    ];
    for (number, constant) in constants.into_iter().enumerate() {
        assert_eq!(usize::from(constant.0), number);
    }
}

#[test]
fn move_register() {
    for target in registers() {
        for source in registers() {
            assert_eq!(
                text(|assembler| assembler.move_register(target, source)),
                format!("mov {},{}", name(target), name(source))
            );
        }
    }
}

#[test]
fn move_immediate_takes_the_shortest_form() {
    let values: [u64; 9] = [
        0,
        1,
        0x7FFF_FFFF,
        0x8000_0000,
        0xFFFF_FFFF,
        0x1_0000_0000,
        u64::MAX,
        i64::from(i32::MIN).cast_unsigned(),
        0x1234_5678_9ABC_DEF0,
    ];
    for target in registers() {
        let extension = usize::from(target.0 >= 8);
        for value in values {
            let code = bytes(|assembler| assembler.move_immediate(target, value));
            let (expected, length) = if u32::try_from(value).is_ok() {
                // A 32-bit move clears the upper half.
                (
                    format!(
                        "mov {},{}",
                        DOUBLEWORD_NAMES[usize::from(target.0)],
                        number(value)
                    ),
                    5 + extension,
                )
            } else if i32::try_from(value.cast_signed()).is_ok() {
                (format!("mov {},{}", name(target), number(value)), 7)
            } else {
                (format!("mov {},{}", name(target), number(value)), 10)
            };
            assert_eq!(disassemble(&code), expected);
            assert_eq!(code.len(), length, "{expected}");
        }
    }
}

#[test]
fn load_of_every_width() {
    for target in registers() {
        for memory in memories() {
            let operand = memory_text(memory);
            let index = usize::from(target.0);
            let cases = [
                (
                    Width::Byte,
                    format!("movzx {},byte ptr {operand}", DOUBLEWORD_NAMES[index]),
                ),
                (
                    Width::Half,
                    format!("movzx {},word ptr {operand}", DOUBLEWORD_NAMES[index]),
                ),
                (
                    Width::Word32,
                    format!("mov {},{operand}", DOUBLEWORD_NAMES[index]),
                ),
                (
                    Width::Word64,
                    format!("mov {},{operand}", QUADWORD_NAMES[index]),
                ),
            ];
            for (width, expected) in cases {
                assert_eq!(
                    text(|assembler| assembler.load(width, target, memory)),
                    expected
                );
            }
        }
    }
}

#[test]
fn store_of_every_width() {
    for source in registers() {
        for memory in memories() {
            let operand = memory_text(memory);
            let index = usize::from(source.0);
            let cases = [
                (Width::Byte, format!("mov {operand},{}", BYTE_NAMES[index])),
                (Width::Half, format!("mov {operand},{}", WORD_NAMES[index])),
                (
                    Width::Word32,
                    format!("mov {operand},{}", DOUBLEWORD_NAMES[index]),
                ),
                (
                    Width::Word64,
                    format!("mov {operand},{}", QUADWORD_NAMES[index]),
                ),
            ];
            for (width, expected) in cases {
                assert_eq!(
                    text(|assembler| assembler.store(width, memory, source)),
                    expected
                );
            }
        }
    }
}

#[test]
fn store_immediate32_writes_a_sign_extended_word() {
    for memory in memories() {
        for value in IMMEDIATES {
            assert_eq!(
                text(|assembler| assembler.store_immediate32(memory, value)),
                format!("mov qword ptr {},{}", memory_text(memory), immediate(value))
            );
        }
    }
}

#[test]
fn subtract_from_memory_subtracts_a_sign_extended_word_in_place() {
    for memory in memories() {
        for value in IMMEDIATES {
            assert_eq!(
                text(|assembler| assembler.subtract_from_memory(memory, value)),
                format!("sub qword ptr {},{}", memory_text(memory), immediate(value))
            );
        }
    }
}

#[test]
fn register_arithmetic() {
    for target in registers() {
        for source in registers() {
            let (left, right) = (name(target), name(source));
            assert_eq!(
                text(|assembler| assembler.add(target, source)),
                format!("add {left},{right}")
            );
            assert_eq!(
                text(|assembler| assembler.subtract(target, source)),
                format!("sub {left},{right}")
            );
            assert_eq!(
                text(|assembler| assembler.multiply_checked(target, source)),
                format!("imul {left},{right}")
            );
            assert_eq!(
                text(|assembler| assembler.and(target, source)),
                format!("and {left},{right}")
            );
            assert_eq!(
                text(|assembler| assembler.or_register(target, source)),
                format!("or {left},{right}")
            );
            assert_eq!(
                text(|assembler| assembler.xor(target, source)),
                format!("xor {left},{right}")
            );
            assert_eq!(
                text(|assembler| assembler.compare(target, source)),
                format!("cmp {left},{right}")
            );
        }
    }
}

#[test]
fn immediate_operations() {
    for target in registers() {
        let register = name(target);
        for value in IMMEDIATES {
            let operand = immediate(value);
            assert_eq!(
                text(|assembler| assembler.and_immediate(target, value)),
                format!("and {register},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.or_immediate(target, value)),
                format!("or {register},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.xor_immediate(target, value)),
                format!("xor {register},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.add_immediate(target, value)),
                format!("add {register},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.compare_immediate(target, value)),
                format!("cmp {register},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.test_immediate(target, value)),
                format!("test {register},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.test_immediate_with_width(Width::Word32, target, value)),
                format!(
                    "test {},{}",
                    DOUBLEWORD_NAMES[usize::from(target.0)],
                    number(u64::from(value.cast_unsigned()))
                )
            );
        }
    }
}

#[test]
fn an_immediate_that_fits_a_byte_takes_the_short_form() {
    let length = |value: i32| bytes(|assembler| assembler.and_immediate(x64::RCX, value)).len();
    assert_eq!(length(127), 4);
    assert_eq!(length(-128), 4);
    assert_eq!(length(128), 7);
    assert_eq!(length(-129), 7);
}

#[test]
fn shifts() {
    for target in registers() {
        for count in [1_u8, 3, 63] {
            assert_eq!(
                text(|assembler| assembler.shift_left(target, count)),
                format!("shl {},{}", name(target), number(u64::from(count)))
            );
            assert_eq!(
                text(|assembler| assembler.shift_right_arithmetic(target, count)),
                format!("sar {},{}", name(target), number(u64::from(count)))
            );
            assert_eq!(
                text(|assembler| assembler.shift_right_logical(target, count)),
                format!("shr {},{}", name(target), number(u64::from(count)))
            );
            assert_eq!(
                text(|assembler| assembler.rotate_left(target, count)),
                format!("rol {},{}", name(target), number(u64::from(count)))
            );
            assert_eq!(
                text(|assembler| assembler.rotate_right(target, count)),
                format!("ror {},{}", name(target), number(u64::from(count)))
            );
        }
    }
}

#[test]
fn shifts_by_cl() {
    for target in registers().filter(|register| *register != x64::SHIFT_COUNT) {
        assert_eq!(
            text(|assembler| assembler.shift_left_by_register(target, x64::SHIFT_COUNT)),
            format!("shl {},cl", name(target))
        );
        assert_eq!(
            text(|assembler| {
                assembler.shift_right_arithmetic_by_register(target, x64::SHIFT_COUNT);
            }),
            format!("sar {},cl", name(target))
        );
    }
}

#[test]
#[should_panic(expected = "x64 shifts by cl")]
fn a_shift_by_another_register_is_refused() {
    let _ = bytes(|assembler| assembler.shift_left_by_register(x64::RAX, x64::RDX));
}

#[test]
#[should_panic(expected = "which the shift's target cannot be")]
fn a_shift_of_the_count_s_register_is_refused() {
    let _ = bytes(|assembler| {
        assembler.shift_right_arithmetic_by_register(x64::SHIFT_COUNT, x64::SHIFT_COUNT);
    });
}

#[test]
#[should_panic(expected = "shift by 64")]
fn a_rotation_by_sixty_four_is_refused() {
    let _ = bytes(|assembler| assembler.rotate_left(x64::RAX, 64));
}

#[test]
fn the_float_register_constants_are_the_machine_numbers() {
    let constants = [
        x64::XMM0,
        x64::XMM1,
        x64::XMM2,
        x64::XMM3,
        x64::XMM4,
        x64::XMM5,
        x64::XMM6,
        x64::XMM7,
        x64::XMM8,
        x64::XMM9,
        x64::XMM10,
        x64::XMM11,
        x64::XMM12,
        x64::XMM13,
        x64::XMM14,
        x64::XMM15,
    ];
    for (number, constant) in constants.into_iter().enumerate() {
        assert_eq!(usize::from(constant.0), number);
    }
}

#[test]
fn moves_and_conversions_between_general_and_float_registers() {
    for float in float_registers() {
        for general in registers() {
            let (float_text, general_text) = (float_name(float), name(general));
            assert_eq!(
                text(|assembler| assembler.move_to_float(float, general)),
                format!("movq {float_text},{general_text}")
            );
            assert_eq!(
                text(|assembler| assembler.move_from_float(general, float)),
                format!("movq {general_text},{float_text}")
            );
            // The `xorps` breaks the dependency on the target's upper half,
            // which `cvtsi2sd` keeps.
            assert_eq!(
                text(|assembler| assembler.integer_to_float(float, general)),
                format!("xorps {float_text},{float_text}\ncvtsi2sd {float_text},{general_text}")
            );
            assert_eq!(
                text(|assembler| assembler.float_to_integer_truncated(general, float)),
                format!("cvttsd2si {general_text},{float_text}")
            );
        }
    }
}

#[test]
fn float_register_operations() {
    let arithmetic = [
        (FloatArithmetic::Add, "addsd"),
        (FloatArithmetic::Subtract, "subsd"),
        (FloatArithmetic::Multiply, "mulsd"),
        (FloatArithmetic::Divide, "divsd"),
    ];
    // `roundsd`'s immediate: the rounding mode, and bit 3, which
    // suppresses the precision exception.
    let roundings = [
        (Rounding::TowardNegative, "9"),
        (Rounding::TowardPositive, "0Ah"),
        (Rounding::TowardZero, "0Bh"),
    ];
    for target in float_registers() {
        for source in float_registers() {
            let (left, right) = (float_name(target), float_name(source));
            assert_eq!(
                text(|assembler| assembler.move_float(target, source)),
                format!("movaps {left},{right}")
            );
            for (operation, mnemonic) in arithmetic {
                assert_eq!(
                    text(|assembler| assembler.float_arithmetic(operation, target, source)),
                    format!("{mnemonic} {left},{right}")
                );
            }
            assert_eq!(
                text(|assembler| assembler.float_square_root(target, source)),
                format!("sqrtsd {left},{right}")
            );
            for (rounding, immediate) in roundings {
                assert_eq!(
                    text(|assembler| assembler.float_round(rounding, target, source)),
                    format!("roundsd {left},{right},{immediate}")
                );
            }
            assert_eq!(
                text(|assembler| assembler.float_compare(target, source)),
                format!("ucomisd {left},{right}")
            );
        }
    }
    assert_eq!(
        text(|assembler| assembler.float_arithmetic(FloatArithmetic::Add, x64::XMM9, x64::XMM3)),
        "addsd xmm9,xmm3"
    );
    assert_eq!(
        text(|assembler| assembler.float_round(Rounding::TowardZero, x64::XMM2, x64::XMM2)),
        "roundsd xmm2,xmm2,0Bh"
    );
}

#[test]
fn a_float_load_and_store_take_every_displacement_form() {
    for register in float_registers() {
        for memory in memories() {
            let (float_text, operand) = (float_name(register), memory_text(memory));
            assert_eq!(
                text(|assembler| assembler.load_float(register, memory)),
                format!("movsd {float_text},{operand}")
            );
            assert_eq!(
                text(|assembler| assembler.store_float(memory, register)),
                format!("movsd {operand},{float_text}")
            );
        }
    }
}

#[test]
fn a_preserved_float_is_stored_and_loaded_whole() {
    for register in float_registers() {
        for memory in memories() {
            let (float_text, operand) = (float_name(register), memory_text(memory));
            assert_eq!(
                text(|assembler| assembler.store_preserved_float(memory, register)),
                format!("movups {operand},{float_text}")
            );
            assert_eq!(
                text(|assembler| assembler.load_preserved_float(register, memory)),
                format!("movups {float_text},{operand}")
            );
        }
    }
}

#[test]
#[should_panic(expected = "no float register 16")]
fn a_float_register_beyond_xmm15_is_refused() {
    let _ = bytes(|assembler| assembler.move_float(x64::XMM0, FloatRegister(16)));
}

#[test]
fn compare_memory() {
    for left in registers() {
        for memory in memories() {
            assert_eq!(
                text(|assembler| assembler.compare_memory(left, memory)),
                format!("cmp {},{}", name(left), memory_text(memory))
            );
        }
    }
}

#[test]
fn calls_and_the_stack() {
    for register in registers() {
        assert_eq!(
            text(|assembler| assembler.call_register(register)),
            format!("call {}", name(register))
        );
        assert_eq!(
            text(|assembler| assembler.jump_register(register)),
            format!("jmp {}", name(register))
        );
        assert_eq!(
            text(|assembler| assembler.push(register)),
            format!("push {}", name(register))
        );
        assert_eq!(
            text(|assembler| assembler.pop(register)),
            format!("pop {}", name(register))
        );
    }
    for amount in DISPLACEMENTS.into_iter().chain([i32::MIN]) {
        assert_eq!(
            text(|assembler| assembler.add_stack(amount)),
            format!(
                "lea rsp,{}",
                memory_text(Memory {
                    base: x64::RSP,
                    displacement: amount
                })
            )
        );
    }
    for register in registers() {
        // Seven bytes from address 0: the next instruction is at 7.
        assert_eq!(
            text(|assembler| assembler.load_code_address(register)),
            format!("lea {},[7]", name(register))
        );
    }
    assert_eq!(text(Assembler::return_), "ret");
    assert_eq!(text(Assembler::trap), "ud2");
}

const CONDITIONS: [(Condition, Mnemonic); 16] = [
    (Condition::Equal, Mnemonic::Je),
    (Condition::NotEqual, Mnemonic::Jne),
    (Condition::Less, Mnemonic::Jl),
    (Condition::LessOrEqual, Mnemonic::Jle),
    (Condition::Greater, Mnemonic::Jg),
    (Condition::GreaterOrEqual, Mnemonic::Jge),
    (Condition::Below, Mnemonic::Jb),
    (Condition::BelowOrEqual, Mnemonic::Jbe),
    (Condition::Above, Mnemonic::Ja),
    (Condition::AboveOrEqual, Mnemonic::Jae),
    (Condition::Overflow, Mnemonic::Jo),
    (Condition::NoOverflow, Mnemonic::Jno),
    (Condition::Unordered, Mnemonic::Jp),
    (Condition::Ordered, Mnemonic::Jnp),
    (Condition::FloatGreater, Mnemonic::Ja),
    (Condition::FloatGreaterOrEqual, Mnemonic::Jae),
];

/// The last instruction of `bytes`: a branch, its length and its target.
fn last_branch(bytes: &[u8]) -> (Mnemonic, usize, u64) {
    let instructions = decode(bytes);
    let Some(branch) = instructions.last() else {
        panic!("no instruction");
    };
    (branch.mnemonic(), branch.len(), branch.near_branch_target())
}

#[test]
fn a_backward_branch_within_reach_is_short() {
    let code = bytes(|assembler| {
        let label = assembler.label();
        assembler.bind(label);
        assembler.return_();
        assembler.trap();
        assembler.jump(label);
    });
    assert_eq!(code.len(), 5);
    assert_eq!(last_branch(&code), (Mnemonic::Jmp, 2, 0));
    for (condition, mnemonic) in CONDITIONS {
        let code = bytes(|assembler| {
            let label = assembler.label();
            assembler.bind(label);
            assembler.return_();
            assembler.trap();
            assembler.jump_if(condition, label);
        });
        assert_eq!(last_branch(&code), (mnemonic, 2, 0));
    }
}

#[test]
fn a_backward_branch_reaches_short_exactly_as_far_as_a_byte_does() {
    // Sixty-three traps put the branch's end 128 bytes past the label, the
    // farthest a signed byte reaches; sixty-four put it 130 bytes past.
    for (traps, length) in [(63, 2), (64, 5)] {
        let code = bytes(|assembler| {
            let label = assembler.label();
            assembler.bind(label);
            for _ in 0..traps {
                assembler.trap();
            }
            assembler.jump(label);
        });
        assert_eq!(last_branch(&code), (Mnemonic::Jmp, length, 0));
    }
    for (traps, length) in [(63, 2), (64, 6)] {
        let code = bytes(|assembler| {
            let label = assembler.label();
            assembler.bind(label);
            for _ in 0..traps {
                assembler.trap();
            }
            assembler.jump_if(Condition::Overflow, label);
        });
        assert_eq!(last_branch(&code), (Mnemonic::Jo, length, 0));
    }
}

#[test]
fn a_forward_branch_is_long() {
    let code = bytes(|assembler| {
        let label = assembler.label();
        assembler.jump(label);
        assembler.trap();
        assembler.bind(label);
        assembler.return_();
    });
    assert_eq!(disassemble(&code).lines().count(), 3);
    assert_eq!(decode(&code)[0].len(), 5);
    assert_eq!(decode(&code)[0].near_branch_target(), 7);
    for (condition, mnemonic) in CONDITIONS {
        let code = bytes(|assembler| {
            let label = assembler.label();
            assembler.jump_if(condition, label);
            assembler.trap();
            assembler.bind(label);
            assembler.return_();
        });
        let first = decode(&code)[0];
        assert_eq!(
            (first.mnemonic(), first.len(), first.near_branch_target()),
            (mnemonic, 6, 8)
        );
    }
}

#[test]
fn branches_in_both_directions_land_on_their_labels() {
    let result = assembled(|assembler| {
        let top = assembler.label();
        let bottom = assembler.label();
        // A label never bound and never branched to is no error.
        assembler.label();
        assembler.bind(top);
        assembler.compare_immediate(x64::RAX, 0);
        assembler.jump_if(Condition::Equal, bottom);
        assembler.add(x64::RAX, x64::RCX);
        assembler.jump(top);
        assembler.bind(bottom);
        assembler.return_();
    });
    let instructions = decode(&result.bytes);
    let offsets: Vec<u64> = instructions.iter().map(Instruction::ip).collect();
    assert_eq!(instructions[1].near_branch_target(), offsets[4]);
    assert_eq!(instructions[3].near_branch_target(), 0);
    let bottom = u32::try_from(offsets[4]).unwrap();
    assert_eq!(result.label_offsets, vec![Some(0), Some(bottom), None]);
}

#[test]
fn an_unbound_label_is_an_error() {
    let mut assembler = Assembler::<X64>::new();
    let bound = assembler.label();
    let unbound = assembler.label();
    assembler.bind(bound);
    assembler.jump(unbound);
    assert!(matches!(
        assembler.finish(),
        Err(AssemblyError::UnboundLabel(label)) if label == unbound
    ));
}

#[test]
#[should_panic(expected = "bound twice")]
fn a_label_bound_twice_is_refused() {
    let mut assembler = Assembler::<X64>::new();
    let label: Label = assembler.label();
    assembler.bind(label);
    assembler.bind(label);
}

#[test]
fn a_forward_branch_is_patched_past_a_byte_s_reach() {
    let code = bytes(|assembler| {
        let label = assembler.label();
        assembler.jump_if(Condition::NotEqual, label);
        for _ in 0..1000 {
            assembler.trap();
        }
        assembler.bind(label);
        assembler.return_();
    });
    let first = decode(&code)[0];
    assert_eq!(
        (first.mnemonic(), first.len(), first.near_branch_target()),
        (Mnemonic::Jne, 6, 2006)
    );
}

#[test]
fn an_assembler_over_a_configured_encoder() {
    let mut assembler = Assembler::with_encoder(X64);
    assembler.return_();
    let Ok(assembled) = assembler.finish() else {
        panic!("assembly failed");
    };
    assert_eq!(disassemble(&assembled.bytes), "ret");
}

/// The conditional move's mnemonic suffix of each condition, as the
/// Intel formatter writes it.
const MOVE_SUFFIXES: [(Condition, &str); 16] = [
    (Condition::Equal, "e"),
    (Condition::NotEqual, "ne"),
    (Condition::Less, "l"),
    (Condition::LessOrEqual, "le"),
    (Condition::Greater, "g"),
    (Condition::GreaterOrEqual, "ge"),
    (Condition::Below, "b"),
    (Condition::BelowOrEqual, "be"),
    (Condition::Above, "a"),
    (Condition::AboveOrEqual, "ae"),
    (Condition::Overflow, "o"),
    (Condition::NoOverflow, "no"),
    (Condition::Unordered, "p"),
    (Condition::Ordered, "np"),
    (Condition::FloatGreater, "a"),
    (Condition::FloatGreaterOrEqual, "ae"),
];

#[test]
fn a_conditional_move_of_every_condition() {
    for (condition, suffix) in MOVE_SUFFIXES {
        for target in registers() {
            for source in registers() {
                assert_eq!(
                    text(|assembler| assembler.move_if(condition, target, source)),
                    format!("cmov{suffix} {},{}", name(target), name(source))
                );
            }
        }
    }
}

#[test]
fn a_signed_division_sign_extends_rax_then_divides() {
    for divisor in registers().filter(|register| *register != x64::RAX && *register != x64::RDX) {
        assert_eq!(
            text(|assembler| assembler.divide_signed(x64::RAX, x64::RDX, divisor)),
            format!(
                "cqo
idiv {}",
                name(divisor)
            )
        );
    }
}

#[test]
#[should_panic(expected = "x64 divides rax")]
fn a_division_of_another_register_is_refused() {
    let _ = bytes(|assembler| assembler.divide_signed(x64::RCX, x64::RDX, x64::RSI));
}

#[test]
#[should_panic(expected = "divisor cannot be rax or rdx")]
fn a_division_by_rdx_is_refused() {
    let _ = bytes(|assembler| assembler.divide_signed(x64::RAX, x64::RDX, x64::RDX));
}

/// The bytes of the first instruction of `code`, a label reference, whose
/// size is a RIP-relative load's.
const LABEL_REFERENCE_BYTES: usize = 7;

#[test]
fn a_label_reference_reaches_its_label_in_both_directions() {
    for register in registers() {
        // Forward: the reference names data after the code.
        let forward = assembled(|assembler| {
            let data = assembler.label();
            assembler.load_labelled(register, data, 8);
            assembler.load_label_address(register, data, 16);
            assembler.return_();
            assembler.align_data(64);
            assembler.bind(data);
            assembler.zeroed_data(24);
        });
        let data = u64::from(forward.label_offsets[0].expect("bound"));
        assert_eq!(data, 64);
        assert_eq!(
            disassemble(&forward.bytes[..2 * LABEL_REFERENCE_BYTES]),
            format!(
                "mov {name},[{}]\nlea {name},[{}]",
                number(data + 8),
                number(data + 16),
                name = name(register)
            )
        );
        // Backward: the label lies before the reference.
        let backward = bytes(|assembler| {
            let top = assembler.label();
            assembler.bind(top);
            assembler.trap();
            assembler.load_labelled(register, top, -8);
            assembler.load_label_address(register, top, 0);
        });
        let instructions = decode(&backward);
        assert_eq!(instructions.len(), 3);
        assert_eq!(
            instructions[1].ip_rel_memory_address(),
            0u64.wrapping_sub(8)
        );
        assert_eq!(instructions[2].ip_rel_memory_address(), 0);
        assert_eq!(instructions[1].len(), LABEL_REFERENCE_BYTES);
        assert_eq!(instructions[2].len(), LABEL_REFERENCE_BYTES);
    }
}

#[test]
fn data_is_aligned_from_the_code_s_start_and_zeroed() {
    let result = assembled(|assembler| {
        let data = assembler.label();
        assembler.return_();
        assembler.align_data(16);
        assembler.zeroed_data(3);
        assembler.align_data(64);
        assembler.bind(data);
        assembler.zeroed_data(40);
        assembler.align_data(64);
    });
    assert_eq!(result.label_offsets, vec![Some(64)]);
    assert_eq!(result.bytes.len(), 128);
    assert_eq!(result.alignment, 64);
    assert!(result.bytes[1..].iter().all(|byte| *byte == 0));
    assert_eq!(assembled(Assembler::return_).alignment, 1);
}

#[test]
fn a_label_reference_to_a_label_never_bound_is_an_error() {
    let mut assembler = Assembler::<X64>::new();
    let unbound = assembler.label();
    assembler.load_labelled(x64::RAX, unbound, 0);
    assert!(matches!(
        assembler.finish(),
        Err(AssemblyError::UnboundLabel(label)) if label == unbound
    ));
}

#[test]
#[should_panic(expected = "power of two")]
fn an_alignment_that_is_no_power_of_two_is_refused() {
    let _ = bytes(|assembler| assembler.align_data(48));
}

/// A run of stops is a breakpoint at every byte, so that a jump into any
/// byte of the room a moved or freed body left traps at once.
#[test]
fn every_byte_of_a_fill_with_stops_is_a_breakpoint() {
    use ns_assembler::Encoder;
    let mut code = vec![0x90];
    X64.fill_with_stops(3, &mut code);
    assert_eq!(code.len(), 4, "appended, the bytes before kept");
    for start in 1..code.len() {
        let instructions = decode(&code[start..]);
        assert!(
            instructions
                .iter()
                .all(|instruction| instruction.mnemonic() == Mnemonic::Int3)
        );
        assert_eq!(instructions.len(), code.len() - start);
    }
}

fn assemble(build: impl FnOnce(&mut Assembler<X64>)) -> Assembled {
    let mut assembler = Assembler::<X64>::new();
    build(&mut assembler);
    assembler.finish().expect("the code assembles")
}

/// The word of a frame its return address lies in.
const PLACE: Memory = Memory {
    base: x64::RBX,
    displacement: -24,
};

#[test]
fn entering_a_called_address_emits_nothing() {
    let assembled = assemble(|assembler| {
        assembler.enter_called(PLACE);
        assembler.return_();
    });
    assert_eq!(assembled.bytes, [0xC3]);
}

/// A call into a body pushes where the stack pointer stands and moves the
/// return address into its place from there, the callee returning to the
/// jump over both.
#[test]
fn a_call_into_a_body_keeps_the_stack_pointer_where_it_stands() {
    for register in registers().filter(|register| ![x64::RBX, x64::RSP].contains(register)) {
        let unentered = assemble(|assembler| assembler.call_unentered(register, PLACE));
        let instructions = decode(&unentered.bytes);
        let mnemonics: Vec<_> = instructions.iter().map(Instruction::mnemonic).collect();
        assert_eq!(
            mnemonics,
            [Mnemonic::Call, Mnemonic::Jmp, Mnemonic::Pop, Mnemonic::Jmp]
        );
        let [call, skip, save, jump] = instructions[..] else {
            panic!("four instructions");
        };
        assert_eq!(call.near_branch_target(), save.ip());
        assert_eq!(skip.near_branch_target(), jump.next_ip());
        assert_eq!(save.memory_base(), iced_x86::Register::RBX);
        assert_eq!(
            save.memory_displacement64().cast_signed(),
            i64::from(PLACE.displacement)
        );
        assert_eq!(save.memory_size(), iced_x86::MemorySize::UInt64);
        let expected = assemble(|assembler| assembler.jump_register(register));
        assert!(unentered.bytes.ends_with(&expected.bytes));
    }
}

/// Restoring a return address moves the stack pointer to its word, from
/// which `ret` returns; an address is a `lea`, which keeps the flags.
#[test]
fn a_restored_return_address_has_the_stack_pointer_at_its_word() {
    let returned = assemble(|assembler| {
        assembler.restore_return_address(PLACE);
        assembler.return_();
    });
    // `lea rsp, [rbx-24]` and `ret`.
    assert_eq!(returned.bytes, [0x48, 0x8D, 0x63, 0xE8, 0xC3]);
    let loaded = assemble(|assembler| assembler.load_return_address(x64::RAX));
    // `mov rax, [rsp]`.
    assert_eq!(loaded.bytes, [0x48, 0x8B, 0x04, 0x24]);
}

#[test]
fn x64_has_eight_byte_slots_and_no_instruction_alignment() {
    assert_eq!(X64.stack_slot_bytes(), 8);
    assert_eq!(X64.instruction_alignment(), 1);
    assert_eq!(assemble(|assembler| assembler.return_()).alignment, 1);
}

/// The offsets and values at the edges of each architecture's forms.
const REWRITABLE_NUMBERS: [u32; 10] = [
    0,
    1,
    0xFFF,
    0x1000,
    0xFFFF,
    0x1_0000,
    0xFF_FFFF,
    0x100_0000,
    0x1234_5678,
    0x7FFF_FFFF,
];

#[test]
fn a_rewritable_add_has_the_doubleword_displacement_of_any_offset() {
    for target in registers() {
        for base in registers() {
            for offset in REWRITABLE_NUMBERS {
                let code = bytes(|assembler| assembler.add_rewritable(target, base, offset));
                // REX, opcode, ModRM and displacement, and a SIB byte
                // after a base that takes one.
                let sib = usize::from(matches!(base, x64::RSP | x64::R12));
                assert_eq!(code.len(), 7 + sib);
                assert_eq!(X64.rewritable_value(Rewritable::Add, &code), Some(offset));
                let memory = Memory {
                    base,
                    displacement: offset.cast_signed(),
                };
                assert_eq!(
                    disassemble(&code),
                    format!("lea {},{}", name(target), memory_text(memory))
                );
            }
        }
    }
}

#[test]
fn a_rewritable_move_has_the_doubleword_immediate_of_any_value() {
    for target in registers() {
        for value in REWRITABLE_NUMBERS.into_iter().chain([u32::MAX]) {
            let code = bytes(|assembler| assembler.move_rewritable(target, value));
            assert_eq!(code.len(), 5 + usize::from(target.0 > 7));
            assert_eq!(X64.rewritable_value(Rewritable::Move, &code), Some(value));
            assert_eq!(
                disassemble(&code),
                format!(
                    "mov {},{}",
                    DOUBLEWORD_NAMES[usize::from(target.0)],
                    number(value.into())
                )
            );
        }
    }
}

/// Rewritten code is the code assembled with the new number, in what
/// follows it too.
#[test]
fn a_rewritten_operation_is_the_one_assembled_with_the_number() {
    for old in REWRITABLE_NUMBERS {
        for new in REWRITABLE_NUMBERS {
            let add = |offset| {
                bytes(|assembler| {
                    assembler.add_rewritable(x64::R12, x64::R12, offset);
                    assembler.add_immediate(x64::RAX, 1);
                })
            };
            let mut code = add(old);
            assert!(X64.rewrite(Rewritable::Add, &mut code, new));
            assert_eq!(code, add(new), "{old:#x} to {new:#x}");
            let moved = |value| {
                bytes(|assembler| {
                    assembler.move_rewritable(x64::R9, value);
                    assembler.add_immediate(x64::RAX, 1);
                })
            };
            let mut code = moved(old);
            assert!(X64.rewrite(Rewritable::Move, &mut code, new));
            assert_eq!(code, moved(new), "{old:#x} to {new:#x}");
        }
    }
}

#[test]
fn no_other_operation_is_taken_for_a_rewritable_one() {
    let memory = Memory {
        base: x64::RBX,
        displacement: 0x1234,
    };
    let others = [
        bytes(|assembler| assembler.load(Width::Word64, x64::RAX, memory)),
        bytes(|assembler| {
            assembler.load_address(
                x64::RAX,
                Memory {
                    displacement: 8,
                    ..memory
                },
            )
        }),
        bytes(|assembler| assembler.add_immediate(x64::RAX, 0x1234)),
        bytes(|assembler| assembler.move_immediate(x64::RAX, u64::MAX >> 1)),
        Vec::new(),
        bytes(|assembler| assembler.add_rewritable(x64::RAX, x64::RBX, 5))[..6].to_vec(),
    ];
    for mut code in others {
        for rewritable in [Rewritable::Add, Rewritable::Move] {
            let before = code.clone();
            assert_eq!(X64.rewritable_value(rewritable, &code), None, "{code:x?}");
            assert!(!X64.rewrite(rewritable, &mut code, 0));
            assert_eq!(code, before);
        }
    }
    let mut add = bytes(|assembler| assembler.add_rewritable(x64::RAX, x64::RBX, 5));
    assert!(
        !X64.rewrite(Rewritable::Add, &mut add, 1 << 31),
        "it would be negative"
    );
}

/// The code says where each operation but a branch starts, past branches,
/// whose length only the layout decides, and past an alignment, so that a
/// constant holding an instruction's bytes is told from the instruction.
#[cfg(debug_assertions)]
#[test]
fn the_code_says_where_its_operations_start() {
    let register = Register(0);
    let copy = |assembler: &mut Assembler<X64>| assembler.move_register(register, Register(1));
    let copied = bytes(copy);
    let mut word = [0; 8];
    word[..copied.len()].copy_from_slice(&copied);
    word[7] = 1;
    let constant = |assembler: &mut Assembler<X64>| {
        assembler.move_immediate(register, u64::from_le_bytes(word))
    };
    let assembled = assembled(|assembler| {
        let (behind, ahead) = (assembler.label(), assembler.label());
        assembler.bind(behind);
        constant(assembler);
        assembler.jump_if(Condition::Equal, behind);
        copy(assembler);
        copy(assembler);
        assembler.jump(ahead);
        assembler.align_data(64);
        constant(assembler);
        assembler.bind(ahead);
        copy(assembler);
    });
    let starts: Vec<usize> = assembled
        .operation_starts
        .iter()
        .map(|start| *start as usize)
        .collect();
    let expected = [
        bytes(constant),
        copied.clone(),
        copied.clone(),
        bytes(constant),
        copied.clone(),
    ];
    assert_eq!(starts.len(), expected.len());
    assert!(starts.is_sorted());
    assert_eq!(starts[3], 64, "past the alignment");
    for (start, operation) in starts.iter().zip(&expected) {
        assert!(
            assembled.bytes[*start..].starts_with(operation),
            "at {start}"
        );
    }
    let found = assembled.bytes.windows(copied.len());
    let found = found.filter(|window| *window == copied).count();
    assert_eq!(found, 5, "three moves and two constants that hold one");
}
