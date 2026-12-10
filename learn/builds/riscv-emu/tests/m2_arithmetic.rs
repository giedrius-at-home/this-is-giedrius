//! Milestone 2: registers, the ALU, and the integer operations.
//!
//! Run with `cargo test --test m2_arithmetic`.
//!
//! These programs are straight lines: no jumps, no memory. Each word is
//! decoded and handed to `Cpu::execute`, so nothing is fetched yet.

use riscv_emu::{AluOp, Cpu, Status, alu, decode};

/// Execute `words` one after another on a fresh processor whose
/// registers start as `regs` says (pairs of register number and value).
fn exec(regs: &[(u8, u32)], words: &[u32]) -> Cpu {
    let mut cpu = Cpu::new(64);
    for &(r, value) in regs {
        cpu.set_reg(r, value);
    }
    for &word in words {
        let instr = decode(word).expect("a legal instruction");
        assert_eq!(cpu.execute(instr), Ok(Status::Running));
    }
    cpu
}

// The ALU by itself.

#[test]
fn the_alu_adds_and_subtracts_modulo_two_to_the_32() {
    assert_eq!(alu(AluOp::Add, 2, 3), 5);
    assert_eq!(alu(AluOp::Add, 0xffff_ffff, 1), 0);
    assert_eq!(alu(AluOp::Add, 0x7fff_ffff, 1), 0x8000_0000);
    assert_eq!(alu(AluOp::Sub, 5, 3), 2);
    assert_eq!(alu(AluOp::Sub, 0, 1), 0xffff_ffff);
    assert_eq!(alu(AluOp::Sub, 0x8000_0000, 1), 0x7fff_ffff);
}

#[test]
fn the_alu_shifts_by_the_low_five_bits() {
    assert_eq!(alu(AluOp::Sll, 1, 4), 16);
    assert_eq!(alu(AluOp::Sll, 1, 31), 0x8000_0000);
    assert_eq!(alu(AluOp::Sll, 1, 32), 1);
    assert_eq!(alu(AluOp::Sll, 1, 33), 2);
    assert_eq!(alu(AluOp::Sll, 0xffff_ffff, 4), 0xffff_fff0);
    assert_eq!(alu(AluOp::Srl, 0x8000_0000, 31), 1);
    assert_eq!(alu(AluOp::Srl, 0xf000_0000, 4), 0x0f00_0000);
    assert_eq!(alu(AluOp::Srl, 0xf000_0000, 36), 0x0f00_0000);
    assert_eq!(alu(AluOp::Sra, 0xf000_0000, 4), 0xff00_0000);
    assert_eq!(alu(AluOp::Sra, 0x8000_0000, 31), 0xffff_ffff);
    assert_eq!(alu(AluOp::Sra, 0x7000_0000, 4), 0x0700_0000);
    assert_eq!(alu(AluOp::Sra, 0x8000_0000, 0xffff_ffe1), 0xc000_0000);
}

#[test]
fn the_alu_compares_signed_and_unsigned() {
    // 0xffff_ffff is −1 when signed and the largest number when not.
    assert_eq!(alu(AluOp::Slt, 0xffff_ffff, 1), 1);
    assert_eq!(alu(AluOp::Sltu, 0xffff_ffff, 1), 0);
    assert_eq!(alu(AluOp::Slt, 1, 0xffff_ffff), 0);
    assert_eq!(alu(AluOp::Sltu, 1, 0xffff_ffff), 1);
    assert_eq!(alu(AluOp::Slt, 3, 3), 0);
    assert_eq!(alu(AluOp::Sltu, 3, 3), 0);
    // The most negative number is below the most positive one.
    assert_eq!(alu(AluOp::Slt, 0x8000_0000, 0x7fff_ffff), 1);
    assert_eq!(alu(AluOp::Sltu, 0x8000_0000, 0x7fff_ffff), 0);
}

#[test]
fn the_alu_does_bitwise_logic() {
    assert_eq!(alu(AluOp::And, 0b1100, 0b1010), 0b1000);
    assert_eq!(alu(AluOp::Or, 0b1100, 0b1010), 0b1110);
    assert_eq!(alu(AluOp::Xor, 0b1100, 0b1010), 0b0110);
    assert_eq!(alu(AluOp::Xor, 0x1234_5678, 0xffff_ffff), 0xedcb_a987);
}

// The processor's state.

#[test]
fn a_new_processor_is_all_zeros() {
    let cpu = Cpu::new(64);
    for r in 0..32 {
        assert_eq!(cpu.reg(r), 0, "x{r}");
    }
    assert_eq!(cpu.pc(), 0);
}

#[test]
fn registers_keep_what_is_written() {
    let mut cpu = Cpu::new(64);
    for r in 1..32 {
        cpu.set_reg(r, 1000 + u32::from(r));
    }
    for r in 1..32 {
        assert_eq!(cpu.reg(r), 1000 + u32::from(r), "x{r}");
    }
    cpu.set_pc(0x40);
    assert_eq!(cpu.pc(), 0x40);
}

#[test]
fn register_zero_cannot_be_written() {
    let mut cpu = Cpu::new(64);
    cpu.set_reg(0, 7);
    assert_eq!(cpu.reg(0), 0);
}

// Instructions.

#[test]
fn addi_then_add_and_sub() {
    let cpu = exec(
        &[],
        &[
            0x00500093, // addi x1, x0, 5
            0x00700113, // addi x2, x0, 7
            0x002081b3, // add x3, x1, x2
            0x40208233, // sub x4, x1, x2
            0x401102b3, // sub x5, x2, x1
        ],
    );
    assert_eq!(cpu.reg(1), 5);
    assert_eq!(cpu.reg(2), 7);
    assert_eq!(cpu.reg(3), 12);
    assert_eq!(cpu.reg(4), 0xffff_fffe, "5 − 7 = −2");
    assert_eq!(cpu.reg(5), 2);
}

#[test]
fn each_instruction_moves_the_pc_four_bytes_on() {
    let mut cpu = Cpu::new(64);
    cpu.set_pc(0x20);
    let nop = decode(0x00000013).expect("a legal instruction"); // addi x0, x0, 0
    assert_eq!(cpu.execute(nop), Ok(Status::Running));
    assert_eq!(cpu.pc(), 0x24);
    assert_eq!(cpu.execute(nop), Ok(Status::Running));
    assert_eq!(cpu.pc(), 0x28);
}

#[test]
fn a_negative_immediate_is_sign_extended() {
    let cpu = exec(
        &[],
        &[
            0xfff00093, // addi x1, x0, -1
            0x80000113, // addi x2, x0, -2048
            0x00108193, // addi x3, x1, 1
        ],
    );
    assert_eq!(cpu.reg(1), 0xffff_ffff);
    assert_eq!(cpu.reg(2), 0xffff_f800);
    assert_eq!(cpu.reg(3), 0);
}

#[test]
fn addition_wraps_around() {
    let cpu = exec(
        &[(1, 0x7fff_ffff), (2, 0xffff_ffff), (3, 0x8000_0000)],
        &[
            0x00108213, // addi x4, x1, 1
            0x002102b3, // add x5, x2, x2
            0x40118333, // sub x6, x3, x1
            0x003183b3, // add x7, x3, x3
        ],
    );
    assert_eq!(cpu.reg(4), 0x8000_0000, "the largest positive plus one");
    assert_eq!(cpu.reg(5), 0xffff_fffe, "−1 + −1 = −2");
    assert_eq!(cpu.reg(6), 1);
    assert_eq!(cpu.reg(7), 0);
}

#[test]
fn x0_stays_zero_whatever_is_written_to_it() {
    let cpu = exec(
        &[(1, 9)],
        &[
            0x00500013, // addi x0, x0, 5
            0x00108033, // add x0, x1, x1
            0xfff0e013, // ori x0, x1, -1
            0x00000133, // add x2, x0, x0
            0x401001b3, // sub x3, x0, x1
        ],
    );
    assert_eq!(cpu.reg(0), 0);
    assert_eq!(cpu.reg(2), 0);
    assert_eq!(cpu.reg(3), 0xffff_fff7, "0 − 9");
    assert_eq!(cpu.pc(), 20);
}

#[test]
fn a_register_may_be_source_and_destination() {
    let cpu = exec(
        &[(1, 21)],
        &[
            0x001080b3, // add x1, x1, x1
            0xffe08093, // addi x1, x1, -2
            0x401080b3, // sub x1, x1, x1
            0x00308093, // addi x1, x1, 3
        ],
    );
    assert_eq!(cpu.reg(1), 3);
}

#[test]
fn bitwise_operations_between_registers() {
    let cpu = exec(
        &[(1, 0xff00_ff00), (2, 0x0ff0_0ff0)],
        &[
            0x0020f1b3, // and x3, x1, x2
            0x0020e233, // or x4, x1, x2
            0x0020c2b3, // xor x5, x1, x2
        ],
    );
    assert_eq!(cpu.reg(3), 0x0f00_0f00);
    assert_eq!(cpu.reg(4), 0xfff0_fff0);
    assert_eq!(cpu.reg(5), 0xf0f0_f0f0);
}

#[test]
fn bitwise_operations_with_an_immediate() {
    let cpu = exec(
        &[(1, 0x1234_5678)],
        &[
            0x0ff0f113, // andi x2, x1, 255
            0xf000f193, // andi x3, x1, -256
            0x00f0e213, // ori x4, x1, 15
            0xfff0e293, // ori x5, x1, -1
            0x0ff0c313, // xori x6, x1, 255
            0xfff0c393, // xori x7, x1, -1
        ],
    );
    assert_eq!(cpu.reg(2), 0x0000_0078);
    assert_eq!(cpu.reg(3), 0x1234_5600, "the immediate is 0xffff_ff00");
    assert_eq!(cpu.reg(4), 0x1234_567f);
    assert_eq!(cpu.reg(5), 0xffff_ffff);
    assert_eq!(cpu.reg(6), 0x1234_5687);
    assert_eq!(cpu.reg(7), 0xedcb_a987, "xori with −1 is NOT");
}

#[test]
fn shifts_between_registers() {
    let cpu = exec(
        &[(1, 0x8000_00f0), (2, 4), (3, 36)],
        &[
            0x00209233, // sll x4, x1, x2
            0x0020d2b3, // srl x5, x1, x2
            0x4020d333, // sra x6, x1, x2
            0x003093b3, // sll x7, x1, x3
            0x0030d433, // srl x8, x1, x3
            0x4030d4b3, // sra x9, x1, x3
        ],
    );
    assert_eq!(cpu.reg(4), 0x0000_0f00, "the top bit is shifted out");
    assert_eq!(cpu.reg(5), 0x0800_000f, "zeros come in");
    assert_eq!(cpu.reg(6), 0xf800_000f, "the sign comes in");
    assert_eq!(
        cpu.reg(7),
        0x0000_0f00,
        "36 shifts by 4: only five bits count"
    );
    assert_eq!(cpu.reg(8), 0x0800_000f);
    assert_eq!(cpu.reg(9), 0xf800_000f);
}

#[test]
fn shifts_by_an_immediate() {
    let cpu = exec(
        &[(1, 0x8000_00f0)],
        &[
            0x00409113, // slli x2, x1, 4
            0x0040d193, // srli x3, x1, 4
            0x4040d213, // srai x4, x1, 4
            0x01f09293, // slli x5, x1, 31
            0x01f0d313, // srli x6, x1, 31
            0x41f0d393, // srai x7, x1, 31
            0x4000d413, // srai x8, x1, 0
        ],
    );
    assert_eq!(cpu.reg(2), 0x0000_0f00);
    assert_eq!(cpu.reg(3), 0x0800_000f);
    assert_eq!(cpu.reg(4), 0xf800_000f);
    assert_eq!(cpu.reg(5), 0);
    assert_eq!(cpu.reg(6), 1);
    assert_eq!(cpu.reg(7), 0xffff_ffff);
    assert_eq!(cpu.reg(8), 0x8000_00f0);
}

#[test]
fn set_less_than_between_registers() {
    let cpu = exec(
        &[(1, 0xffff_ffff), (2, 1)],
        &[
            0x0020a1b3, // slt x3, x1, x2
            0x0020b233, // sltu x4, x1, x2
            0x001122b3, // slt x5, x2, x1
            0x00113333, // sltu x6, x2, x1
            0x0010a3b3, // slt x7, x1, x1
            0x00203433, // sltu x8, x0, x2
        ],
    );
    assert_eq!(cpu.reg(3), 1, "−1 < 1 signed");
    assert_eq!(cpu.reg(4), 0, "4 294 967 295 is not below 1 unsigned");
    assert_eq!(cpu.reg(5), 0);
    assert_eq!(cpu.reg(6), 1);
    assert_eq!(cpu.reg(7), 0);
    assert_eq!(cpu.reg(8), 1, "sltu rd, x0, rs is 1 when rs is not zero");
}

#[test]
fn set_less_than_an_immediate() {
    let cpu = exec(
        &[(1, 0xffff_fffb), (2, 5)],
        &[
            0xffc0a193, // slti x3, x1, -4
            0xffb0a213, // slti x4, x1, -5
            0x00612293, // slti x5, x2, 6
            0x00613313, // sltiu x6, x2, 6
            0xfff13393, // sltiu x7, x2, -1
            0x0060b413, // sltiu x8, x1, 6
            0x00103493, // sltiu x9, x0, 1
        ],
    );
    assert_eq!(cpu.reg(3), 1, "−5 < −4");
    assert_eq!(cpu.reg(4), 0, "−5 is not below −5");
    assert_eq!(cpu.reg(5), 1);
    assert_eq!(cpu.reg(6), 1);
    // The immediate is sign-extended first, then compared unsigned:
    // −1 becomes the largest unsigned number.
    assert_eq!(cpu.reg(7), 1);
    assert_eq!(cpu.reg(8), 0);
    assert_eq!(cpu.reg(9), 1, "sltiu rd, rs, 1 is 1 when rs is zero");
}
