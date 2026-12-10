//! Milestone 1: a 32-bit word becomes an instruction.
//!
//! Run with `cargo test --test m1_decode`.
//!
//! Every instruction word here has its assembly beside it. A branch or
//! jump target is written as its offset from the instruction, in bytes.

use riscv_emu::{
    AluOp, BranchOp, Instr, LoadOp, StoreOp, decode, funct3, funct7, imm_b, imm_i, imm_j, imm_s,
    imm_u, opcode, rd, rs1, rs2,
};

fn op(op: AluOp, rd: u8, rs1: u8, rs2: u8) -> Option<Instr> {
    Some(Instr::Op { op, rd, rs1, rs2 })
}

fn op_imm(op: AluOp, rd: u8, rs1: u8, imm: i32) -> Option<Instr> {
    Some(Instr::OpImm { op, rd, rs1, imm })
}

fn load(op: LoadOp, rd: u8, rs1: u8, imm: i32) -> Option<Instr> {
    Some(Instr::Load { op, rd, rs1, imm })
}

fn store(op: StoreOp, rs1: u8, rs2: u8, imm: i32) -> Option<Instr> {
    Some(Instr::Store { op, rs1, rs2, imm })
}

fn branch(op: BranchOp, rs1: u8, rs2: u8, imm: i32) -> Option<Instr> {
    Some(Instr::Branch { op, rs1, rs2, imm })
}

// The fields every format shares.

#[test]
fn the_fields_of_an_r_type_word() {
    let word = 0x402081b3; // sub x3, x1, x2
    assert_eq!(opcode(word), 0b0110011);
    assert_eq!(rd(word), 3);
    assert_eq!(funct3(word), 0);
    assert_eq!(rs1(word), 1);
    assert_eq!(rs2(word), 2);
    assert_eq!(funct7(word), 0b0100000);
}

#[test]
fn every_bit_of_a_register_field_counts() {
    let word = 0x01ff8fb3; // add x31, x31, x31
    assert_eq!((rd(word), rs1(word), rs2(word)), (31, 31, 31));
    let word = 0x40555ab3; // sra x21, x10, x5
    assert_eq!((rd(word), rs1(word), rs2(word)), (21, 10, 5));
    assert_eq!((funct3(word), funct7(word)), (0b101, 0b0100000));
    let word = 0x01aab533; // sltu x10, x21, x26
    assert_eq!((rd(word), rs1(word), rs2(word)), (10, 21, 26));
    assert_eq!((funct3(word), funct7(word)), (0b011, 0));
}

#[test]
fn the_opcode_is_the_low_seven_bits() {
    assert_eq!(opcode(0x00500093), 0b0010011); // addi x1, x0, 5
    assert_eq!(opcode(0x00812283), 0b0000011); // lw x5, 8(x2)
    assert_eq!(opcode(0x00512423), 0b0100011); // sw x5, 8(x2)
    assert_eq!(opcode(0x00208463), 0b1100011); // beq x1, x2, +8
    assert_eq!(opcode(0x123452b7), 0b0110111); // lui x5, 0x12345
    assert_eq!(opcode(0x12345297), 0b0010111); // auipc x5, 0x12345
    assert_eq!(opcode(0x008000ef), 0b1101111); // jal x1, +8
    assert_eq!(opcode(0x00008067), 0b1100111); // jalr x0, 0(x1)
    assert_eq!(opcode(0x00000073), 0b1110011); // ecall
}

// The immediates, one format at a time.

#[test]
fn the_i_immediate() {
    assert_eq!(imm_i(0x00500093), 5); // addi x1, x0, 5
    assert_eq!(imm_i(0x00812283), 8); // lw x5, 8(x2)
    assert_eq!(imm_i(0x7ff00093), 2047); // addi x1, x0, 2047
    assert_eq!(imm_i(0x55506093), 0x555); // ori x1, x0, 1365
}

#[test]
fn the_i_immediate_is_sign_extended() {
    assert_eq!(imm_i(0xfff00093), -1); // addi x1, x0, -1
    assert_eq!(imm_i(0x80000093), -2048); // addi x1, x0, -2048
    assert_eq!(imm_i(0xffc08067), -4); // jalr x0, -4(x1)
    assert_eq!(imm_i(0xaaa06093), -1366); // ori x1, x0, -1366
}

#[test]
fn the_s_immediate_is_in_two_pieces() {
    assert_eq!(imm_s(0x00512423), 8); // sw x5, 8(x2)
    assert_eq!(imm_s(0x7e110fa3), 2047); // sb x1, 2047(x2)
    assert_eq!(imm_s(0x55ffaaa3), 0x555); // sw x31, 1365(x31)
    assert_eq!(imm_s(0x02001023), 32); // sh x0, 32(x0)
}

#[test]
fn the_s_immediate_is_sign_extended() {
    assert_eq!(imm_s(0xfe512e23), -4); // sw x5, -4(x2)
    assert_eq!(imm_s(0x80111023), -2048); // sh x1, -2048(x2)
    assert_eq!(imm_s(0xaa002523), -1366); // sw x0, -1366(x0)
    assert_eq!(imm_s(0xffff8fa3), -1); // sb x31, -1(x31)
}

#[test]
fn the_b_immediate_is_scrambled() {
    assert_eq!(imm_b(0x00208463), 8); // beq x1, x2, +8
    assert_eq!(imm_b(0x7e004fe3), 4094); // blt x0, x0, +4094
    // Bit 11 of the offset alone: it sits in bit 7 of the word.
    assert_eq!(imm_b(0x000060e3), 2048); // bltu x0, x0, +2048
    assert_eq!(imm_b(0x54007a63), 0x554); // bgeu x0, x0, +1364
    assert_eq!(imm_b(0x2a0005e3), 0xaaa); // beq x0, x0, +2730
    assert_eq!(imm_b(0x03ff9063), 32); // bne x31, x31, +32
}

#[test]
fn the_b_immediate_is_sign_extended() {
    assert_eq!(imm_b(0xfe209ee3), -4); // bne x1, x2, -4
    assert_eq!(imm_b(0x80005063), -4096); // bge x0, x0, -4096
    assert_eq!(imm_b(0xffff8fe3), -2); // beq x31, x31, -2
    assert_eq!(imm_b(0xfe001f63), -2050); // bne x0, x0, -2050
}

#[test]
fn the_u_immediate_keeps_its_place() {
    assert_eq!(imm_u(0x123452b7), 0x12345000); // lui x5, 0x12345
    assert_eq!(imm_u(0x000010b7), 4096); // lui x1, 1
    assert_eq!(imm_u(0x00000fb7), 0); // lui x31, 0
    assert_eq!(imm_u(0xfffff2b7), -4096); // lui x5, 0xfffff
    assert_eq!(imm_u(0x80000297), i32::MIN); // auipc x5, 0x80000
}

#[test]
fn the_j_immediate_is_scrambled() {
    assert_eq!(imm_j(0x008000ef), 8); // jal x1, +8
    assert_eq!(imm_j(0x7ffff06f), 1_048_574); // jal x0, +1048574
    // Bit 11 of the offset alone: it sits in bit 20 of the word.
    assert_eq!(imm_j(0x0010006f), 2048); // jal x0, +2048
    // Bit 12 alone: the lowest of the eight bits that stay in place.
    assert_eq!(imm_j(0x0000106f), 4096); // jal x0, +4096
    assert_eq!(imm_j(0x5545506f), 0x55554); // jal x0, +349524
    assert_eq!(imm_j(0x2abaa06f), 0xaaaaa); // jal x0, +699050
}

#[test]
fn the_j_immediate_is_sign_extended() {
    assert_eq!(imm_j(0xffdff06f), -4); // jal x0, -4
    assert_eq!(imm_j(0x8000006f), -1_048_576); // jal x0, -1048576
    assert_eq!(imm_j(0xffffffef), -2); // jal x31, -2
    assert_eq!(imm_j(0xffffe06f), -4098); // jal x0, -4098
}

// Whole instructions.

#[test]
fn decodes_register_register_operations() {
    assert_eq!(decode(0x002081b3), op(AluOp::Add, 3, 1, 2)); // add x3, x1, x2
    assert_eq!(decode(0x402081b3), op(AluOp::Sub, 3, 1, 2)); // sub x3, x1, x2
    assert_eq!(decode(0x007312b3), op(AluOp::Sll, 5, 6, 7)); // sll x5, x6, x7
    assert_eq!(decode(0x00a4a433), op(AluOp::Slt, 8, 9, 10)); // slt x8, x9, x10
    assert_eq!(decode(0x00d635b3), op(AluOp::Sltu, 11, 12, 13)); // sltu x11, x12, x13
    assert_eq!(decode(0x0107c733), op(AluOp::Xor, 14, 15, 16)); // xor x14, x15, x16
    assert_eq!(decode(0x013958b3), op(AluOp::Srl, 17, 18, 19)); // srl x17, x18, x19
    assert_eq!(decode(0x416ada33), op(AluOp::Sra, 20, 21, 22)); // sra x20, x21, x22
    assert_eq!(decode(0x019c6bb3), op(AluOp::Or, 23, 24, 25)); // or x23, x24, x25
    assert_eq!(decode(0x01cdfd33), op(AluOp::And, 26, 27, 28)); // and x26, x27, x28
}

#[test]
fn decodes_register_immediate_operations() {
    assert_eq!(decode(0x00500093), op_imm(AluOp::Add, 1, 0, 5)); // addi x1, x0, 5
    assert_eq!(decode(0xff010113), op_imm(AluOp::Add, 2, 2, -16)); // addi x2, x2, -16
    assert_eq!(decode(0x00000013), op_imm(AluOp::Add, 0, 0, 0)); // addi x0, x0, 0
    assert_eq!(decode(0xfff22193), op_imm(AluOp::Slt, 3, 4, -1)); // slti x3, x4, -1
    assert_eq!(decode(0x00133293), op_imm(AluOp::Sltu, 5, 6, 1)); // sltiu x5, x6, 1
    assert_eq!(decode(0xfff44393), op_imm(AluOp::Xor, 7, 8, -1)); // xori x7, x8, -1
    assert_eq!(decode(0x0ff56493), op_imm(AluOp::Or, 9, 10, 255)); // ori x9, x10, 255
    assert_eq!(decode(0xf0067593), op_imm(AluOp::And, 11, 12, -256)); // andi x11, x12, -256
}

#[test]
fn a_shift_by_an_immediate_carries_only_its_amount() {
    assert_eq!(decode(0x00171693), op_imm(AluOp::Sll, 13, 14, 1)); // slli x13, x14, 1
    assert_eq!(decode(0x01f71693), op_imm(AluOp::Sll, 13, 14, 31)); // slli x13, x14, 31
    assert_eq!(decode(0x01f85793), op_imm(AluOp::Srl, 15, 16, 31)); // srli x15, x16, 31
    assert_eq!(decode(0x00085793), op_imm(AluOp::Srl, 15, 16, 0)); // srli x15, x16, 0
    // The bit that tells srai from srli is not part of the amount.
    assert_eq!(decode(0x41f95893), op_imm(AluOp::Sra, 17, 18, 31)); // srai x17, x18, 31
    assert_eq!(decode(0x40495893), op_imm(AluOp::Sra, 17, 18, 4)); // srai x17, x18, 4
}

#[test]
fn decodes_loads() {
    assert_eq!(decode(0x00010083), load(LoadOp::Lb, 1, 2, 0)); // lb x1, 0(x2)
    assert_eq!(decode(0x00221183), load(LoadOp::Lh, 3, 4, 2)); // lh x3, 2(x4)
    assert_eq!(decode(0x00812283), load(LoadOp::Lw, 5, 2, 8)); // lw x5, 8(x2)
    assert_eq!(decode(0xfff3c303), load(LoadOp::Lbu, 6, 7, -1)); // lbu x6, -1(x7)
    assert_eq!(decode(0x8004d403), load(LoadOp::Lhu, 8, 9, -2048)); // lhu x8, -2048(x9)
}

#[test]
fn decodes_stores() {
    // In `sw x5, 8(x2)` the value is rs2 = x5 and the base is rs1 = x2.
    assert_eq!(decode(0x00512423), store(StoreOp::Sw, 2, 5, 8)); // sw x5, 8(x2)
    assert_eq!(decode(0x00110023), store(StoreOp::Sb, 2, 1, 0)); // sb x1, 0(x2)
    assert_eq!(decode(0xfe321f23), store(StoreOp::Sh, 4, 3, -2)); // sh x3, -2(x4)
    assert_eq!(decode(0x7fefafa3), store(StoreOp::Sw, 31, 30, 2047)); // sw x30, 2047(x31)
}

#[test]
fn decodes_branches() {
    assert_eq!(decode(0x00208463), branch(BranchOp::Beq, 1, 2, 8)); // beq x1, x2, +8
    assert_eq!(decode(0xfe419ee3), branch(BranchOp::Bne, 3, 4, -4)); // bne x3, x4, -4
    assert_eq!(decode(0x0062c863), branch(BranchOp::Blt, 5, 6, 16)); // blt x5, x6, +16
    assert_eq!(decode(0xfe83d8e3), branch(BranchOp::Bge, 7, 8, -16)); // bge x7, x8, -16
    assert_eq!(decode(0x7ea4efe3), branch(BranchOp::Bltu, 9, 10, 4094)); // bltu x9, x10, +4094
    assert_eq!(decode(0x80c5f063), branch(BranchOp::Bgeu, 11, 12, -4096)); // bgeu x11, x12, -4096
}

#[test]
fn decodes_upper_immediates_and_jumps() {
    let lui = |rd, imm| Some(Instr::Lui { rd, imm });
    let auipc = |rd, imm| Some(Instr::Auipc { rd, imm });
    let jal = |rd, imm| Some(Instr::Jal { rd, imm });
    let jalr = |rd, rs1, imm| Some(Instr::Jalr { rd, rs1, imm });
    assert_eq!(decode(0x123452b7), lui(5, 0x12345000)); // lui x5, 0x12345
    assert_eq!(decode(0xfffff337), lui(6, -4096)); // lui x6, 0xfffff
    assert_eq!(decode(0x00001397), auipc(7, 4096)); // auipc x7, 0x1
    assert_eq!(decode(0x001000ef), jal(1, 2048)); // jal x1, +2048
    assert_eq!(decode(0xff9ff06f), jal(0, -8)); // jal x0, -8
    assert_eq!(decode(0x00008067), jalr(0, 1, 0)); // jalr x0, 0(x1)
    assert_eq!(decode(0xffc280e7), jalr(1, 5, -4)); // jalr x1, -4(x5)
}

#[test]
fn decodes_the_environment_instructions() {
    assert_eq!(decode(0x00000073), Some(Instr::Ecall)); // ecall
    assert_eq!(decode(0x00100073), Some(Instr::Ebreak)); // ebreak
    assert_eq!(decode(0x0ff0000f), Some(Instr::Fence)); // fence
}

// What is not RV32I.

#[test]
fn zeros_and_ones_are_illegal() {
    assert_eq!(decode(0x00000000), None); // illegal: all zeros
    assert_eq!(decode(0xffffffff), None); // illegal: all ones
}

#[test]
fn an_unknown_opcode_is_illegal() {
    assert_eq!(decode(0x00000001), None); // illegal: a 16-bit compressed instruction
    assert_eq!(decode(0x0000007f), None); // illegal: opcode 1111111
    assert_eq!(decode(0x0020803b), None); // illegal: addw x0, x1, x2 is RV64
    assert_eq!(decode(0x00002007), None); // illegal: flw f0, 0(x0) is the F extension
}

#[test]
fn an_unknown_funct7_is_illegal() {
    assert_eq!(decode(0x022081b3), None); // illegal: mul x3, x1, x2 is the M extension
    assert_eq!(decode(0x4020c1b3), None); // illegal: xor with the funct7 of sub
    assert_eq!(decode(0x802081b3), None); // illegal: add with bit 31 set
    assert_eq!(decode(0x40109093), None); // illegal: slli with the funct7 of srai
    assert_eq!(decode(0x0210d093), None); // illegal: srli by 33 is RV64
}

#[test]
fn an_unknown_funct3_is_illegal() {
    assert_eq!(decode(0x00013083), None); // illegal: ld x1, 0(x2) is RV64
    assert_eq!(decode(0x00016083), None); // illegal: lwu x1, 0(x2) is RV64
    assert_eq!(decode(0x00017083), None); // illegal: a load with funct3 111
    assert_eq!(decode(0x00113023), None); // illegal: sd x1, 0(x2) is RV64
    assert_eq!(decode(0x00002063), None); // illegal: a branch with funct3 010
    assert_eq!(decode(0x00003063), None); // illegal: a branch with funct3 011
    assert_eq!(decode(0x00009067), None); // illegal: jalr with funct3 001
    assert_eq!(decode(0x0000100f), None); // illegal: fence.i is the Zifencei extension
}

#[test]
fn other_system_instructions_are_illegal() {
    assert_eq!(decode(0x30529073), None); // illegal: csrrw x0, mtvec, x5 is Zicsr
    assert_eq!(decode(0x30200073), None); // illegal: mret is privileged
    assert_eq!(decode(0x10500073), None); // illegal: wfi is privileged
    assert_eq!(decode(0x000000f3), None); // illegal: ecall with rd = 1
}
