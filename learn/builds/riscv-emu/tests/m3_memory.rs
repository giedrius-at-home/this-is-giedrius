//! Milestone 3: byte-addressed little-endian memory, loads and stores.
//!
//! Run with `cargo test --test m3_memory`.

use riscv_emu::{Cpu, Error, Memory, Status, decode};

/// A processor with 64 bytes of memory and registers set as `regs` says.
fn cpu_with(regs: &[(u8, u32)]) -> Cpu {
    let mut cpu = Cpu::new(64);
    for &(r, value) in regs {
        cpu.set_reg(r, value);
    }
    cpu
}

/// Execute `words` one after another; every one must succeed.
fn exec(cpu: &mut Cpu, words: &[u32]) {
    for &word in words {
        let instr = decode(word).expect("a legal instruction");
        assert_eq!(cpu.execute(instr), Ok(Status::Running));
    }
}

/// Execute one word and answer what came of it.
fn exec_one(cpu: &mut Cpu, word: u32) -> Result<Status, Error> {
    cpu.execute(decode(word).expect("a legal instruction"))
}

// The memory by itself.

#[test]
fn new_memory_is_zeroed() {
    let mem = Memory::new(16);
    assert_eq!(mem.size(), 16);
    assert_eq!(mem.read_bytes(0, 16), Ok(&[0u8; 16][..]));
    assert_eq!(mem.read32(12), Ok(0));
}

#[test]
fn a_word_is_stored_least_significant_byte_first() {
    let mut mem = Memory::new(16);
    assert_eq!(mem.write32(4, 0x1122_3344), Ok(()));
    assert_eq!(mem.read8(4), Ok(0x44));
    assert_eq!(mem.read8(5), Ok(0x33));
    assert_eq!(mem.read8(6), Ok(0x22));
    assert_eq!(mem.read8(7), Ok(0x11));
    assert_eq!(mem.read16(4), Ok(0x3344));
    assert_eq!(mem.read16(6), Ok(0x1122));
    assert_eq!(mem.read32(4), Ok(0x1122_3344));
    // Its neighbours are untouched.
    assert_eq!(mem.read8(3), Ok(0));
    assert_eq!(mem.read8(8), Ok(0));
}

#[test]
fn bytes_make_up_a_little_endian_number() {
    let mut mem = Memory::new(16);
    assert_eq!(mem.write8(8, 0xef), Ok(()));
    assert_eq!(mem.write8(9, 0xbe), Ok(()));
    assert_eq!(mem.write8(10, 0xad), Ok(()));
    assert_eq!(mem.write8(11, 0xde), Ok(()));
    assert_eq!(mem.read32(8), Ok(0xdead_beef));
    assert_eq!(mem.read16(8), Ok(0xbeef));
    assert_eq!(mem.read16(9), Ok(0xadbe));
    assert_eq!(mem.write16(0, 0xcafe), Ok(()));
    assert_eq!(mem.read_bytes(0, 2), Ok(&[0xfe, 0xca][..]));
}

#[test]
fn nothing_needs_to_be_aligned() {
    let mut mem = Memory::new(16);
    assert_eq!(mem.write32(1, 0xa1b2_c3d4), Ok(()));
    assert_eq!(mem.read32(1), Ok(0xa1b2_c3d4));
    assert_eq!(
        mem.read_bytes(0, 6),
        Ok(&[0, 0xd4, 0xc3, 0xb2, 0xa1, 0][..])
    );
    assert_eq!(mem.write16(7, 0x0102), Ok(()));
    assert_eq!(mem.read16(7), Ok(0x0102));
}

#[test]
fn slices_go_in_and_come_out() {
    let mut mem = Memory::new(16);
    assert_eq!(mem.write_bytes(3, b"RISC-V"), Ok(()));
    assert_eq!(mem.read_bytes(3, 6), Ok(&b"RISC-V"[..]));
    assert_eq!(mem.read8(2), Ok(0));
    assert_eq!(mem.read8(9), Ok(0));
    // Right up to the last byte.
    assert_eq!(mem.write_bytes(12, &[1, 2, 3, 4]), Ok(()));
    assert_eq!(mem.read32(12), Ok(0x0403_0201));
}

#[test]
fn an_access_must_lie_wholly_inside() {
    let mem = Memory::new(16);
    assert_eq!(mem.read8(15), Ok(0));
    assert_eq!(mem.read8(16), Err(Error::BadAccess { addr: 16, len: 1 }));
    assert_eq!(mem.read16(14), Ok(0));
    assert_eq!(mem.read16(15), Err(Error::BadAccess { addr: 15, len: 2 }));
    assert_eq!(mem.read32(12), Ok(0));
    assert_eq!(mem.read32(13), Err(Error::BadAccess { addr: 13, len: 4 }));
    assert_eq!(
        mem.read_bytes(8, 9),
        Err(Error::BadAccess { addr: 8, len: 9 })
    );
    assert_eq!(
        mem.read32(0x8000_0000),
        Err(Error::BadAccess {
            addr: 0x8000_0000,
            len: 4
        })
    );
}

#[test]
fn a_write_that_fails_changes_nothing() {
    let mut mem = Memory::new(16);
    assert_eq!(
        mem.write32(14, 0xffff_ffff),
        Err(Error::BadAccess { addr: 14, len: 4 })
    );
    assert_eq!(
        mem.write16(15, 0xffff),
        Err(Error::BadAccess { addr: 15, len: 2 })
    );
    assert_eq!(
        mem.write8(16, 0xff),
        Err(Error::BadAccess { addr: 16, len: 1 })
    );
    assert_eq!(
        mem.write_bytes(10, &[0xff; 7]),
        Err(Error::BadAccess { addr: 10, len: 7 })
    );
    assert_eq!(mem.read_bytes(0, 16), Ok(&[0u8; 16][..]));
}

#[test]
fn an_address_near_the_top_does_not_wrap_around() {
    // 0xffff_fffe + 4 passes 2³². It must be an error, not address 2,
    // and not a panic.
    let mut mem = Memory::new(16);
    let bad = Error::BadAccess {
        addr: 0xffff_fffe,
        len: 4,
    };
    assert_eq!(mem.read32(0xffff_fffe), Err(bad.clone()));
    assert_eq!(mem.write32(0xffff_fffe, 1), Err(bad));
    assert_eq!(
        mem.read16(0xffff_ffff),
        Err(Error::BadAccess {
            addr: 0xffff_ffff,
            len: 2
        })
    );
    assert_eq!(mem.read_bytes(0, 16), Ok(&[0u8; 16][..]));
}

// Loads and stores.

#[test]
fn a_word_goes_to_memory_and_comes_back() {
    let mut cpu = cpu_with(&[(2, 16), (5, 0xdead_beef)]);
    exec(
        &mut cpu,
        &[
            0x00512423, // sw x5, 8(x2)
            0x00812303, // lw x6, 8(x2)
        ],
    );
    assert_eq!(cpu.reg(6), 0xdead_beef);
    assert_eq!(
        cpu.mem().read_bytes(24, 4),
        Ok(&[0xef, 0xbe, 0xad, 0xde][..])
    );
    assert_eq!(cpu.pc(), 8);
}

#[test]
fn the_offset_may_be_negative() {
    let mut cpu = cpu_with(&[(2, 32), (5, 0x0bad_cafe)]);
    exec(
        &mut cpu,
        &[
            0xfe512e23, // sw x5, -4(x2)
            0xffc12303, // lw x6, -4(x2)
            0x01c02383, // lw x7, 28(x0)
        ],
    );
    assert_eq!(cpu.mem().read32(28), Ok(0x0bad_cafe));
    assert_eq!(cpu.reg(6), 0x0bad_cafe);
    assert_eq!(cpu.reg(7), 0x0bad_cafe);
}

#[test]
fn the_address_wraps_around_like_any_addition() {
    // x2 holds −4 as an address; plus 12 that is address 8.
    let mut cpu = cpu_with(&[(2, 0xffff_fffc), (5, 77)]);
    exec(
        &mut cpu,
        &[
            0x00512623, // sw x5, 12(x2)
        ],
    );
    assert_eq!(cpu.mem().read32(8), Ok(77));
}

#[test]
fn sb_and_sh_store_only_the_low_bytes() {
    let mut cpu = cpu_with(&[(1, 0x1234_5678), (2, 16)]);
    cpu.mem_mut()
        .write_bytes(16, &[0xff; 12])
        .expect("inside memory");
    exec(
        &mut cpu,
        &[
            0x001100a3, // sb x1, 1(x2)
            0x00111323, // sh x1, 6(x2)
        ],
    );
    assert_eq!(
        cpu.mem().read_bytes(16, 12),
        Ok(&[
            0xff, 0x78, 0xff, 0xff, 0xff, 0xff, 0x78, 0x56, 0xff, 0xff, 0xff, 0xff
        ][..])
    );
}

#[test]
fn lb_extends_the_sign_and_lbu_does_not() {
    let mut cpu = cpu_with(&[(2, 16)]);
    cpu.mem_mut()
        .write_bytes(16, &[0x7f, 0x80, 0xff])
        .expect("inside memory");
    exec(
        &mut cpu,
        &[
            0x00010183, // lb x3, 0(x2)
            0x00110203, // lb x4, 1(x2)
            0x00114283, // lbu x5, 1(x2)
            0x00210303, // lb x6, 2(x2)
            0x00214383, // lbu x7, 2(x2)
        ],
    );
    assert_eq!(cpu.reg(3), 0x7f);
    assert_eq!(cpu.reg(4), 0xffff_ff80, "0x80 is −128 as a signed byte");
    assert_eq!(cpu.reg(5), 0x80);
    assert_eq!(cpu.reg(6), 0xffff_ffff);
    assert_eq!(cpu.reg(7), 0xff);
}

#[test]
fn lh_extends_the_sign_and_lhu_does_not() {
    let mut cpu = cpu_with(&[(2, 16)]);
    cpu.mem_mut()
        .write_bytes(16, &[0xff, 0x7f, 0x00, 0x80, 0x34, 0x12])
        .expect("inside memory");
    exec(
        &mut cpu,
        &[
            0x00011183, // lh x3, 0(x2)
            0x00211203, // lh x4, 2(x2)
            0x00215283, // lhu x5, 2(x2)
            0x00415303, // lhu x6, 4(x2)
            0x00311383, // lh x7, 3(x2)
        ],
    );
    assert_eq!(cpu.reg(3), 0x7fff);
    assert_eq!(cpu.reg(4), 0xffff_8000, "0x8000 is −32 768 as 16 bits");
    assert_eq!(cpu.reg(5), 0x8000);
    assert_eq!(cpu.reg(6), 0x1234);
    assert_eq!(cpu.reg(7), 0x3480, "an odd address is allowed");
}

#[test]
fn a_load_replaces_the_whole_register() {
    let mut cpu = cpu_with(&[(2, 16), (3, 0xffff_ffff), (4, 0xffff_ffff)]);
    cpu.mem_mut().write8(16, 0x05).expect("inside memory");
    exec(
        &mut cpu,
        &[
            0x00014183, // lbu x3, 0(x2)
            0x00015203, // lhu x4, 0(x2)
            0x00012003, // lw x0, 0(x2)
        ],
    );
    assert_eq!(cpu.reg(3), 5);
    assert_eq!(cpu.reg(4), 5);
    assert_eq!(cpu.reg(0), 0, "x0 stays zero even when loaded into");
}

#[test]
fn memory_is_shared_between_widths() {
    // Store four bytes one at a time, read them as one word.
    let mut cpu = cpu_with(&[(1, 0x0a), (2, 0x0b), (3, 0x0c), (4, 0x0d), (5, 32)]);
    exec(
        &mut cpu,
        &[
            0x00128023, // sb x1, 0(x5)
            0x002280a3, // sb x2, 1(x5)
            0x00328123, // sb x3, 2(x5)
            0x004281a3, // sb x4, 3(x5)
            0x0002a303, // lw x6, 0(x5)
            0x0012d383, // lhu x7, 1(x5)
        ],
    );
    assert_eq!(cpu.reg(6), 0x0d0c_0b0a);
    assert_eq!(cpu.reg(7), 0x0c0b);
}

#[test]
fn a_load_outside_memory_is_an_error_and_changes_nothing() {
    let mut cpu = cpu_with(&[(1, 5), (2, 64)]);
    cpu.set_pc(8);
    assert_eq!(
        exec_one(&mut cpu, 0x00012083), // lw x1, 0(x2)
        Err(Error::BadAccess { addr: 64, len: 4 })
    );
    assert_eq!(cpu.reg(1), 5);
    assert_eq!(cpu.pc(), 8, "the PC stays on the instruction that failed");
    // A word that starts inside and ends outside.
    assert_eq!(
        exec_one(&mut cpu, 0xffe12083), // lw x1, -2(x2)
        Err(Error::BadAccess { addr: 62, len: 4 })
    );
    assert_eq!(
        exec_one(&mut cpu, 0xfff11083), // lh x1, -1(x2)
        Err(Error::BadAccess { addr: 63, len: 2 })
    );
    // The last byte is still inside.
    assert_eq!(
        exec_one(&mut cpu, 0xfff14083), // lbu x1, -1(x2)
        Ok(Status::Running)
    );
    assert_eq!(cpu.reg(1), 0);
    assert_eq!(cpu.pc(), 12);
}

#[test]
fn a_store_outside_memory_is_an_error_and_changes_nothing() {
    let mut cpu = cpu_with(&[(1, 0xffff_ffff), (2, 64)]);
    assert_eq!(
        exec_one(&mut cpu, 0xfe112ea3), // sw x1, -3(x2)
        Err(Error::BadAccess { addr: 61, len: 4 })
    );
    assert_eq!(
        exec_one(&mut cpu, 0xfe111fa3), // sh x1, -1(x2)
        Err(Error::BadAccess { addr: 63, len: 2 })
    );
    assert_eq!(
        exec_one(&mut cpu, 0x00110023), // sb x1, 0(x2)
        Err(Error::BadAccess { addr: 64, len: 1 })
    );
    assert_eq!(cpu.mem().read_bytes(56, 8), Ok(&[0u8; 8][..]));
    assert_eq!(cpu.pc(), 0);
}

#[test]
fn an_address_below_zero_is_far_outside() {
    let mut cpu = cpu_with(&[]);
    assert_eq!(
        exec_one(&mut cpu, 0xffe02083), // lw x1, -2(x0)
        Err(Error::BadAccess {
            addr: 0xffff_fffe,
            len: 4
        })
    );
    assert_eq!(
        exec_one(&mut cpu, 0xfe100fa3), // sb x1, -1(x0)
        Err(Error::BadAccess {
            addr: 0xffff_ffff,
            len: 1
        })
    );
}
