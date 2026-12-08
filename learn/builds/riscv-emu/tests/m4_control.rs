//! Milestone 4: the fetch-decode-execute loop, branches and jumps.
//!
//! Run with `cargo test --test m4_control`.
//!
//! From here on programs live in memory and the processor fetches them.
//! A branch or jump target is written as its offset from the instruction,
//! in bytes, with the address it lands on after `#` where that helps.

use riscv_emu::{Cpu, Error, Status};

const MEMORY: usize = 1024;

/// A processor with `words` loaded at address 0 and the PC on the first.
fn boot(words: &[u32]) -> Cpu {
    let mut cpu = Cpu::new(MEMORY);
    cpu.load_program(0, words).expect("the program fits");
    cpu
}

/// Step `n` times; every step must succeed.
fn steps(cpu: &mut Cpu, n: usize) {
    for _ in 0..n {
        assert_eq!(cpu.step(), Ok(Status::Running), "at pc {:#x}", cpu.pc());
    }
}

/// Step until the PC is `end`, at most `limit` times.
fn run_to(cpu: &mut Cpu, end: u32, limit: usize) {
    for _ in 0..limit {
        if cpu.pc() == end {
            return;
        }
        assert_eq!(cpu.step(), Ok(Status::Running), "at pc {:#x}", cpu.pc());
    }
    panic!("the PC never reached {end:#x}");
}

/// Whether the branch `word`, placed at address 0, is taken when x1 = `a`
/// and x2 = `b`. The branch must aim 8 bytes ahead.
fn taken(word: u32, a: u32, b: u32) -> bool {
    let mut cpu = boot(&[word]);
    cpu.set_reg(1, a);
    cpu.set_reg(2, b);
    assert_eq!(cpu.step(), Ok(Status::Running));
    match cpu.pc() {
        4 => false,
        8 => true,
        pc => panic!("a branch to +8 left the PC at {pc}"),
    }
}

const MINUS_ONE: u32 = 0xffff_ffff;
const MOST_NEGATIVE: u32 = 0x8000_0000;
const MOST_POSITIVE: u32 = 0x7fff_ffff;

// Fetching.

#[test]
fn a_program_is_laid_out_in_little_endian_words() {
    let mut cpu = Cpu::new(MEMORY);
    let program = [
        0x00500093, // addi x1, x0, 5
        0x002081b3, // add x3, x1, x2
    ];
    assert_eq!(cpu.load_program(0x100, &program), Ok(()));
    assert_eq!(cpu.pc(), 0x100);
    assert_eq!(
        cpu.mem().read_bytes(0x100, 8),
        Ok(&[0x93, 0x00, 0x50, 0x00, 0xb3, 0x81, 0x20, 0x00][..])
    );
    assert_eq!(cpu.mem().read32(0x104), Ok(program[1]));
}

#[test]
fn a_program_that_does_not_fit_is_an_error() {
    let mut cpu = Cpu::new(MEMORY);
    let outcome = cpu.load_program(1020, &[0, 0]);
    assert!(matches!(outcome, Err(Error::BadAccess { .. })));
}

#[test]
fn step_fetches_at_the_pc() {
    let mut cpu = boot(&[
        0x00500093, // addi x1, x0, 5
        0x00700113, // addi x2, x0, 7
        0x002081b3, // add x3, x1, x2
    ]);
    assert_eq!(cpu.executed(), 0);
    steps(&mut cpu, 1);
    assert_eq!((cpu.reg(1), cpu.reg(2), cpu.pc()), (5, 0, 4));
    steps(&mut cpu, 2);
    assert_eq!((cpu.reg(2), cpu.reg(3), cpu.pc()), (7, 12, 12));
    assert_eq!(cpu.executed(), 3);
}

#[test]
fn a_word_that_is_no_instruction_stops_the_processor() {
    // Memory after the program is zeros, and a zero word is illegal.
    let mut cpu = boot(&[
        0x00500093, // addi x1, x0, 5
    ]);
    steps(&mut cpu, 1);
    let illegal = Error::IllegalInstruction { pc: 4, word: 0 };
    assert_eq!(cpu.step(), Err(illegal.clone()));
    assert_eq!(cpu.pc(), 4, "the PC stays on the word that failed");
    assert_eq!(cpu.step(), Err(illegal));
    assert_eq!(cpu.executed(), 1);
}

#[test]
fn a_pc_outside_memory_is_a_bad_access() {
    let mut cpu = Cpu::new(MEMORY);
    cpu.set_pc(1024);
    assert_eq!(cpu.step(), Err(Error::BadAccess { addr: 1024, len: 4 }));
    cpu.set_pc(1022);
    assert_eq!(cpu.step(), Err(Error::BadAccess { addr: 1022, len: 4 }));
    assert_eq!(cpu.pc(), 1022);
}

#[test]
fn running_off_the_end_of_memory_is_a_bad_access() {
    let mut cpu = Cpu::new(MEMORY);
    let nops = [
        0x00000013, // addi x0, x0, 0
        0x00000013, // addi x0, x0, 0
    ];
    cpu.load_program(1016, &nops).expect("the program fits");
    steps(&mut cpu, 2);
    assert_eq!(cpu.step(), Err(Error::BadAccess { addr: 1024, len: 4 }));
}

#[test]
fn fence_does_nothing() {
    let mut cpu = boot(&[
        0x0ff0000f, // fence
        0x00100093, // addi x1, x0, 1
    ]);
    steps(&mut cpu, 2);
    assert_eq!((cpu.reg(1), cpu.pc()), (1, 8));
}

// Upper immediates.

#[test]
fn lui_and_addi_build_any_constant() {
    let mut cpu = boot(&[
        0x123450b7, // lui x1, 0x12345
        0x67808093, // addi x1, x1, 0x678
        0xdeadc137, // lui x2, 0xdeadc
        0xeef10113, // addi x2, x2, -273
        0xfffff1b7, // lui x3, 0xfffff
        0x12345037, // lui x0, 0x12345
    ]);
    steps(&mut cpu, 6);
    assert_eq!(cpu.reg(1), 0x1234_5678);
    // The low twelve bits 0xeef are negative as an immediate (−273), so
    // the upper part is one more than 0xdeadb to make up for it.
    assert_eq!(cpu.reg(2), 0xdead_beef);
    assert_eq!(cpu.reg(3), 0xffff_f000);
    assert_eq!(cpu.reg(0), 0);
}

#[test]
fn auipc_adds_to_the_pc_of_the_instruction_itself() {
    let mut cpu = Cpu::new(MEMORY);
    let program = [
        0x00000097, // auipc x1, 0
        0x00001117, // auipc x2, 0x1
        0xfffff197, // auipc x3, 0xfffff
    ];
    cpu.load_program(0x100, &program).expect("the program fits");
    steps(&mut cpu, 3);
    assert_eq!(cpu.reg(1), 0x100);
    assert_eq!(cpu.reg(2), 0x1104);
    assert_eq!(cpu.reg(3), 0xffff_f108, "0x108 − 0x1000 wraps around");
    assert_eq!(cpu.pc(), 0x10c);
}

// Branches.

#[test]
fn beq_and_bne() {
    let beq = 0x00208463; // beq x1, x2, +8
    let bne = 0x00209463; // bne x1, x2, +8
    assert!(taken(beq, 5, 5));
    assert!(!taken(beq, 5, 6));
    assert!(taken(beq, MINUS_ONE, MINUS_ONE));
    assert!(!taken(bne, 5, 5));
    assert!(taken(bne, 5, 6));
    assert!(taken(bne, MOST_NEGATIVE, 0));
}

#[test]
fn blt_and_bge_compare_signed_numbers() {
    let blt = 0x0020c463; // blt x1, x2, +8
    let bge = 0x0020d463; // bge x1, x2, +8
    assert!(taken(blt, MINUS_ONE, 1));
    assert!(!taken(blt, 1, MINUS_ONE));
    assert!(!taken(blt, 3, 3));
    assert!(taken(blt, MOST_NEGATIVE, MOST_POSITIVE));
    assert!(!taken(bge, MINUS_ONE, 1));
    assert!(taken(bge, 1, MINUS_ONE));
    assert!(taken(bge, 3, 3));
    assert!(taken(bge, MOST_POSITIVE, MOST_NEGATIVE));
}

#[test]
fn bltu_and_bgeu_compare_unsigned_numbers() {
    let bltu = 0x0020e463; // bltu x1, x2, +8
    let bgeu = 0x0020f463; // bgeu x1, x2, +8
    assert!(!taken(bltu, MINUS_ONE, 1));
    assert!(taken(bltu, 1, MINUS_ONE));
    assert!(!taken(bltu, 3, 3));
    assert!(!taken(bltu, MOST_NEGATIVE, MOST_POSITIVE));
    assert!(taken(bgeu, MINUS_ONE, 1));
    assert!(!taken(bgeu, 1, MINUS_ONE));
    assert!(taken(bgeu, 3, 3));
    assert!(taken(bgeu, MOST_NEGATIVE, MOST_POSITIVE));
}

#[test]
fn a_branch_writes_no_register() {
    let mut cpu = boot(&[
        0x00000463, // beq x0, x0, +8
        0x00100293, // addi x5, x0, 1
        0x00001463, // bne x0, x0, +8
        0x00100313, // addi x6, x0, 1
    ]);
    steps(&mut cpu, 3);
    assert_eq!(cpu.pc(), 16);
    assert_eq!(cpu.reg(5), 0, "skipped by the branch that was taken");
    assert_eq!(cpu.reg(6), 1, "reached: the second branch fell through");
    for r in (0..32).filter(|r| *r != 6) {
        assert_eq!(cpu.reg(r), 0, "x{r}");
    }
}

#[test]
fn a_branch_may_go_backwards() {
    let mut cpu = boot(&[
        0x0080006f, // jal x0, +8             # to 8
        0x00100293, // addi x5, x0, 1
        0xfe000ee3, // beq x0, x0, -4         # to 4
    ]);
    steps(&mut cpu, 2);
    assert_eq!(cpu.pc(), 4);
    steps(&mut cpu, 1);
    assert_eq!((cpu.reg(5), cpu.pc()), (1, 8));
}

// Jumps.

#[test]
fn jal_links_and_jumps() {
    let mut cpu = boot(&[
        0x00c000ef, // jal x1, +12            # to 12
        0x00100113, // addi x2, x0, 1
        0x00100193, // addi x3, x0, 1
        0x00100213, // addi x4, x0, 1
    ]);
    steps(&mut cpu, 1);
    assert_eq!(cpu.pc(), 12);
    assert_eq!(cpu.reg(1), 4, "the address after the jal");
    steps(&mut cpu, 1);
    assert_eq!((cpu.reg(2), cpu.reg(3), cpu.reg(4)), (0, 0, 1));
}

#[test]
fn jal_may_go_backwards_and_may_discard_the_link() {
    let mut cpu = boot(&[
        0x0080006f, // jal x0, +8             # to 8
        0x008002ef, // jal x5, +8             # to 12
        0xffdff06f, // jal x0, -4             # to 4
        0x00100313, // addi x6, x0, 1
    ]);
    steps(&mut cpu, 3);
    assert_eq!(cpu.pc(), 12);
    assert_eq!(cpu.reg(5), 8);
    assert_eq!(cpu.reg(0), 0);
    assert_eq!(cpu.executed(), 3);
}

#[test]
fn jalr_jumps_to_a_register_plus_an_offset() {
    let mut cpu = boot(&[
        0x004082e7, // jalr x5, 4(x1)
    ]);
    cpu.set_reg(1, 0x20);
    steps(&mut cpu, 1);
    assert_eq!(cpu.pc(), 0x24);
    assert_eq!(cpu.reg(5), 4);

    let mut cpu = boot(&[
        0xff808067, // jalr x0, -8(x1)
    ]);
    cpu.set_reg(1, 0x20);
    steps(&mut cpu, 1);
    assert_eq!(cpu.pc(), 0x18);
}

#[test]
fn jalr_clears_the_lowest_bit_of_its_target() {
    let mut cpu = boot(&[
        0x00408067, // jalr x0, 4(x1)
    ]);
    cpu.set_reg(1, 0x21);
    steps(&mut cpu, 1);
    assert_eq!(cpu.pc(), 0x24, "0x25 with bit 0 cleared");
}

#[test]
fn jalr_reads_its_source_before_writing_the_link() {
    let mut cpu = boot(&[
        0x000080e7, // jalr x1, 0(x1)
    ]);
    cpu.set_reg(1, 0x40);
    steps(&mut cpu, 1);
    assert_eq!(cpu.pc(), 0x40);
    assert_eq!(cpu.reg(1), 4);
}

#[test]
fn a_call_returns_to_where_it_was_made() {
    let mut cpu = boot(&[
        0x00500513, // addi x10, x0, 5
        0x010000ef, // jal x1, +16            # call double, at 20
        0x00c000ef, // jal x1, +12            # call double, at 20
        0x00050593, // addi x11, x10, 0
        0x0000006f, // jal x0, 0              # stay here
        0x00a50533, // add x10, x10, x10      # double:
        0x00008067, // jalr x0, 0(x1)         # return
    ]);
    run_to(&mut cpu, 16, 100);
    assert_eq!(cpu.reg(11), 20, "5 doubled twice");
    assert_eq!(cpu.reg(1), 12, "the link of the second call");
    assert_eq!(cpu.executed(), 8);
}

// Targets that are not instructions.

#[test]
fn a_taken_branch_to_a_misaligned_address_is_an_error() {
    let mut cpu = boot(&[
        0x00001363, // bne x0, x0, +6
        0x00000363, // beq x0, x0, +6
    ]);
    // Not taken: where it points does not matter.
    steps(&mut cpu, 1);
    assert_eq!(cpu.pc(), 4);
    assert_eq!(cpu.step(), Err(Error::MisalignedJump { pc: 4, target: 10 }));
    assert_eq!(cpu.pc(), 4);
    assert_eq!(cpu.executed(), 1);
}

#[test]
fn a_jump_to_a_misaligned_address_is_an_error_and_does_not_link() {
    let mut cpu = boot(&[
        0x006000ef, // jal x1, +6
    ]);
    assert_eq!(cpu.step(), Err(Error::MisalignedJump { pc: 0, target: 6 }));
    assert_eq!((cpu.reg(1), cpu.pc()), (0, 0));

    let mut cpu = boot(&[
        0x003100e7, // jalr x1, 3(x2)
    ]);
    cpu.set_reg(2, 0x20);
    // 0x23 with bit 0 cleared is 0x22: still not a multiple of four.
    assert_eq!(
        cpu.step(),
        Err(Error::MisalignedJump {
            pc: 0,
            target: 0x22
        })
    );
    assert_eq!((cpu.reg(1), cpu.pc()), (0, 0));
}

// Loops.

#[test]
fn a_loop_sums_ten_down_to_one() {
    let mut cpu = boot(&[
        0x00a00093, // addi x1, x0, 10        # n = 10
        0x00000113, // addi x2, x0, 0         # sum = 0
        0x00110133, // add x2, x2, x1         # loop: sum += n
        0xfff08093, // addi x1, x1, -1        # n -= 1
        0xfe009ce3, // bne x1, x0, -8         # until n == 0, to 8
    ]);
    run_to(&mut cpu, 20, 1000);
    assert_eq!(cpu.reg(2), 55);
    assert_eq!(cpu.reg(1), 0);
    assert_eq!(cpu.executed(), 32, "two to set up, then ten turns of three");
}

#[test]
fn a_loop_counts_the_one_bits_of_a_word() {
    let mut cpu = boot(&[
        0x00000113, // addi x2, x0, 0         # count = 0
        0x00008a63, // beq x1, x0, +20        # loop: done when x1 == 0, to 24
        0x0010f193, // andi x3, x1, 1         # the lowest bit
        0x00310133, // add x2, x2, x3
        0x0010d093, // srli x1, x1, 1
        0xff1ff06f, // jal x0, -16            # to 4
    ]);
    cpu.set_reg(1, 0xf0f0_00ff);
    run_to(&mut cpu, 24, 1000);
    assert_eq!(cpu.reg(2), 16);
    // One to set up, 32 turns of five (the top bit is set, so the word
    // takes 32 shifts to empty), and the last test.
    assert_eq!(cpu.executed(), 162);
}

#[test]
fn a_loop_multiplies_by_shifting_and_adding() {
    // RV32I has no multiply instruction. x3 = x1 × x2:
    let mut cpu = boot(&[
        0x00000193, // addi x3, x0, 0         # product = 0
        0x00010e63, // beq x2, x0, +28        # loop: done when x2 == 0, to 32
        0x00117213, // andi x4, x2, 1
        0x00020463, // beq x4, x0, +8         # skip the add, to 20
        0x001181b3, // add x3, x3, x1
        0x00109093, // slli x1, x1, 1
        0x00115113, // srli x2, x2, 1
        0xfe9ff06f, // jal x0, -24            # to 4
    ]);
    cpu.set_reg(1, 1234);
    cpu.set_reg(2, 5678);
    run_to(&mut cpu, 32, 1000);
    assert_eq!(cpu.reg(3), 1234 * 5678);
}
