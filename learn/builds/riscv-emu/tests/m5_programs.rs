//! Milestone 5: whole programs, run until they exit.
//!
//! Run with `cargo test --test m5_programs`.
//!
//! The programs use the registers' usual names. The ones that matter:
//! `a0` to `a7` are x10 to x17 (arguments, results, and the `ecall`
//! number in `a7`), `t0` to `t2` are x5 to x7 and `t3` is x28 (scratch),
//! `s0` is x8 (kept across calls), `ra` is x1 (the return address) and
//! `sp` is x2 (the stack pointer).
//!
//! The `ecall` convention: `a7` = 93 exits with the code in `a0`;
//! `a7` = 64 writes the `a2` bytes at `a1` to the output and answers
//! their number in `a0`.

use riscv_emu::{Cpu, Error, Status};

const MEMORY: usize = 64 * 1024;
const SP: u8 = 2;
const A0: u8 = 10;
const A1: u8 = 11;

/// A processor with `words` loaded at address 0 and the PC on the first.
fn boot(words: &[u32]) -> Cpu {
    let mut cpu = Cpu::new(MEMORY);
    cpu.load_program(0, words).expect("the program fits");
    cpu
}

/// Write `values` as consecutive 32-bit words starting at `addr`.
fn put_words(cpu: &mut Cpu, addr: u32, values: &[i32]) {
    for (i, value) in values.iter().enumerate() {
        cpu.mem_mut()
            .write32(addr + 4 * i as u32, *value as u32)
            .expect("inside memory");
    }
}

/// Read `count` consecutive 32-bit words starting at `addr`.
fn get_words(cpu: &Cpu, addr: u32, count: usize) -> Vec<i32> {
    (0..count)
        .map(|i| {
            cpu.mem()
                .read32(addr + 4 * i as u32)
                .expect("inside memory") as i32
        })
        .collect()
}

// Leaving.

#[test]
fn exit_answers_the_code_in_a0() {
    let mut cpu = boot(&[
        0x02a00513, // addi a0, x0, 42
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ]);
    assert_eq!(cpu.run(100), Ok(42));
    assert_eq!(cpu.executed(), 3, "the ecall counts");
    assert_eq!(cpu.pc(), 8, "the PC stays on the ecall that exited");
    assert_eq!(cpu.output(), b"");
}

#[test]
fn step_reports_the_exit() {
    let mut cpu = boot(&[
        0xfff00513, // addi a0, x0, -1
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ]);
    assert_eq!(cpu.step(), Ok(Status::Running));
    assert_eq!(cpu.step(), Ok(Status::Running));
    assert_eq!(cpu.step(), Ok(Status::Exited(0xffff_ffff)));
}

#[test]
fn run_stops_at_its_limit() {
    let mut cpu = boot(&[
        0x0000006f, // jal x0, 0              # for ever
    ]);
    assert_eq!(cpu.run(1000), Err(Error::StepLimit));
    assert_eq!(cpu.executed(), 1000);
    assert_eq!(cpu.run(0), Err(Error::StepLimit));
}

#[test]
fn the_limit_is_enough_when_the_last_step_exits() {
    let mut cpu = boot(&[
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ]);
    assert_eq!(cpu.run(2), Ok(0));
}

#[test]
fn run_passes_an_error_on() {
    let mut cpu = boot(&[
        0x00100513, // addi a0, x0, 1
    ]);
    assert_eq!(
        cpu.run(100),
        Err(Error::IllegalInstruction { pc: 4, word: 0 })
    );

    let mut cpu = boot(&[
        0xffc02503, // lw a0, -4(x0)
    ]);
    assert_eq!(
        cpu.run(100),
        Err(Error::BadAccess {
            addr: 0xffff_fffc,
            len: 4
        })
    );
}

#[test]
fn an_unknown_ecall_is_an_error() {
    let mut cpu = boot(&[
        0x00100893, // addi a7, x0, 1
        0x00000073, // ecall
    ]);
    assert_eq!(cpu.run(100), Err(Error::UnknownEcall { pc: 4, number: 1 }));
    assert_eq!(cpu.pc(), 4);
    assert_eq!(cpu.executed(), 1);
}

#[test]
fn ebreak_is_a_breakpoint() {
    let mut cpu = boot(&[
        0x00100513, // addi a0, x0, 1
        0x00100073, // ebreak
    ]);
    assert_eq!(cpu.run(100), Err(Error::Breakpoint { pc: 4 }));
    assert_eq!(cpu.pc(), 4);
}

// Writing.

#[test]
fn write_appends_to_the_output() {
    let mut cpu = boot(&[
        0x00100513, // addi a0, x0, 1         # file descriptor 1: standard output
        0x10000593, // addi a1, x0, 256       # where the text is
        0x00f00613, // addi a2, x0, 15        # how long it is
        0x04000893, // addi a7, x0, 64        # write
        0x00000073, // ecall
        0x05d00893, // addi a7, x0, 93        # exit with what write answered
        0x00000073, // ecall
    ]);
    cpu.mem_mut()
        .write_bytes(256, b"Hello, RISC-V!\n")
        .expect("inside memory");
    assert_eq!(cpu.run(100), Ok(15), "write answers the number of bytes");
    assert_eq!(cpu.output(), b"Hello, RISC-V!\n");
}

#[test]
fn writes_add_up_in_order() {
    let mut cpu = boot(&[
        0x10500593, // addi a1, x0, 261       # "V\n"
        0x00200613, // addi a2, x0, 2
        0x04000893, // addi a7, x0, 64
        0x00000073, // ecall
        0x10000593, // addi a1, x0, 256       # "RISC-"
        0x00500613, // addi a2, x0, 5
        0x00000073, // ecall
        0x00000613, // addi a2, x0, 0         # nothing
        0x00000073, // ecall
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ]);
    cpu.mem_mut()
        .write_bytes(256, b"RISC-V\n")
        .expect("inside memory");
    assert_eq!(cpu.run(100), Ok(0), "the empty write answered 0");
    assert_eq!(cpu.output(), b"V\nRISC-");
}

#[test]
fn a_write_from_outside_memory_is_an_error() {
    let mut cpu = boot(&[
        0x000105b7, // lui a1, 0x10           # 0x10000: one past the end
        0xffc58593, // addi a1, a1, -4
        0x00800613, // addi a2, x0, 8
        0x04000893, // addi a7, x0, 64
        0x00000073, // ecall
    ]);
    assert_eq!(
        cpu.run(100),
        Err(Error::BadAccess {
            addr: 0xfffc,
            len: 8
        })
    );
    assert_eq!(cpu.output(), b"");
    assert_eq!(cpu.pc(), 16);
}

#[test]
fn a_program_writes_the_alphabet() {
    let mut cpu = boot(&[
        0x04100293, // addi t0, x0, 65        # the letter, from 'A'
        0x20000313, // addi t1, x0, 512       # where it goes
        0x05b00393, // addi t2, x0, 91        # one past 'Z'
        0x00530023, // sb t0, 0(t1)           # loop:
        0x00128293, // addi t0, t0, 1
        0x00130313, // addi t1, t1, 1
        0xfe729ae3, // bne t0, t2, -12        # to 12
        0x00100513, // addi a0, x0, 1
        0x20000593, // addi a1, x0, 512
        0x01a00613, // addi a2, x0, 26
        0x04000893, // addi a7, x0, 64
        0x00000073, // ecall
        0x00000513, // addi a0, x0, 0
        0x05d00893, // addi a7, x0, 93
        0x00000073, // ecall
    ]);
    assert_eq!(cpu.run(1000), Ok(0));
    assert_eq!(cpu.output(), b"ABCDEFGHIJKLMNOPQRSTUVWXYZ");
}

// Computing.

/// The sum 1 + 2 + … + n, with n in a0. Exits with the sum.
const SUM: [u32; 8] = [
    0x00000293, // addi t0, x0, 0         # sum = 0
    0x00050863, // beq a0, x0, +16        # nothing to add, to 20
    0x00a282b3, // add t0, t0, a0         # loop: sum += n
    0xfff50513, // addi a0, a0, -1        # n -= 1
    0xfe051ce3, // bne a0, x0, -8         # to 8
    0x00028513, // addi a0, t0, 0         # done:
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

fn sum_to(n: u32) -> u32 {
    let mut cpu = boot(&SUM);
    cpu.set_reg(A0, n);
    cpu.run(1_000_000).expect("the program exits")
}

#[test]
fn sums_one_to_n() {
    assert_eq!(sum_to(0), 0);
    assert_eq!(sum_to(1), 1);
    assert_eq!(sum_to(10), 55);
    assert_eq!(sum_to(100), 5050);
    assert_eq!(sum_to(65_535), 2_147_450_880);
}

#[test]
fn a_sum_too_large_for_32_bits_wraps_around() {
    // 100 000 × 100 001 / 2 = 5 000 050 000, which is 705 082 704 more
    // than 2³².
    assert_eq!(sum_to(100_000), 705_082_704);
}

#[test]
fn the_sum_takes_three_instructions_a_turn() {
    let mut cpu = boot(&SUM);
    cpu.set_reg(A0, 1000);
    assert_eq!(cpu.run(10_000), Ok(500_500));
    assert_eq!(cpu.executed(), 2 + 3 * 1000 + 3);
}

/// The nth Fibonacci number, with n in a0: 0, 1, 1, 2, 3, 5, …
const FIBONACCI: [u32; 11] = [
    0x00000293, // addi t0, x0, 0         # a = fib(0)
    0x00100313, // addi t1, x0, 1         # b = fib(1)
    0x00050c63, // beq a0, x0, +24        # to 32
    0x006283b3, // add t2, t0, t1         # loop: next = a + b
    0x00030293, // addi t0, t1, 0         # a = b
    0x00038313, // addi t1, t2, 0         # b = next
    0xfff50513, // addi a0, a0, -1
    0xfe0518e3, // bne a0, x0, -16        # to 12
    0x00028513, // addi a0, t0, 0         # done:
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

fn fibonacci(n: u32) -> u32 {
    let mut cpu = boot(&FIBONACCI);
    cpu.set_reg(A0, n);
    cpu.run(10_000).expect("the program exits")
}

#[test]
fn computes_fibonacci_numbers() {
    let first: Vec<u32> = (0..10).map(fibonacci).collect();
    assert_eq!(first, [0, 1, 1, 2, 3, 5, 8, 13, 21, 34]);
    assert_eq!(fibonacci(30), 832_040);
    assert_eq!(
        fibonacci(47),
        2_971_215_073,
        "the last that fits in 32 bits"
    );
    assert_eq!(fibonacci(48), 512_559_680, "4 807 526 976 wrapped around");
}

/// The largest of the a1 signed words at a0 (a1 ≥ 1). Exits with it.
const MAXIMUM: [u32; 12] = [
    0x00052283, // lw t0, 0(a0)           # max = the first
    0xfff58593, // addi a1, a1, -1
    0x00058e63, // beq a1, x0, +28        # to 36
    0x00450513, // addi a0, a0, 4         # loop: the next word
    0x00052303, // lw t1, 0(a0)
    0x0062d463, // bge t0, t1, +8         # not larger, to 28
    0x00030293, // addi t0, t1, 0         # max = it
    0xfff58593, // addi a1, a1, -1
    0xfe0596e3, // bne a1, x0, -20        # to 12
    0x00028513, // addi a0, t0, 0         # done:
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

fn maximum(values: &[i32]) -> i32 {
    let mut cpu = boot(&MAXIMUM);
    put_words(&mut cpu, 0x1000, values);
    cpu.set_reg(A0, 0x1000);
    cpu.set_reg(A1, values.len() as u32);
    cpu.run(10_000).expect("the program exits") as i32
}

#[test]
fn finds_the_maximum_of_an_array() {
    assert_eq!(maximum(&[7]), 7);
    assert_eq!(maximum(&[3, 9, 2]), 9);
    assert_eq!(maximum(&[9, 3, 2]), 9);
    assert_eq!(maximum(&[2, 3, 9]), 9);
    assert_eq!(maximum(&[3, -7, 42, 0, -1, 17, 42, 5]), 42);
}

#[test]
fn the_maximum_compares_signed_numbers() {
    // Compared unsigned, −2 would beat every positive number.
    assert_eq!(maximum(&[-5, -2, -9]), -2);
    assert_eq!(maximum(&[-1, 1]), 1);
    assert_eq!(maximum(&[i32::MIN, i32::MAX, 0]), i32::MAX);
    assert_eq!(maximum(&[i32::MIN, i32::MIN]), i32::MIN);
}

/// Bubble sort: the a1 signed words at a0, into ascending order, in
/// place. Exits with 0.
const BUBBLE_SORT: [u32; 16] = [
    0xfff58593, // addi a1, a1, -1        # outer: one pair fewer each pass
    0x02b05863, // bge x0, a1, +48        # no pair left, to 52
    0x00050293, // addi t0, a0, 0         # p = the first word
    0x00058313, // addi t1, a1, 0         # pairs left in this pass
    0x0002a383, // lw t2, 0(t0)           # inner:
    0x0042ae03, // lw t3, 4(t0)
    0x007e5663, // bge t3, t2, +12        # in order already, to 36
    0x01c2a023, // sw t3, 0(t0)           # swap
    0x0072a223, // sw t2, 4(t0)
    0x00428293, // addi t0, t0, 4         # the next pair
    0xfff30313, // addi t1, t1, -1
    0xfe0312e3, // bne t1, x0, -28        # to 16
    0xfd1ff06f, // jal x0, -48            # to 0
    0x00000513, // addi a0, x0, 0         # done:
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

/// Sort `values` with the program, with a guard word on each side that
/// it must not touch.
fn bubble_sort(values: &[i32]) -> Vec<i32> {
    const GUARD: i32 = 0x5a5a_5a5a;
    let mut cpu = boot(&BUBBLE_SORT);
    let mut laid_out = vec![GUARD];
    laid_out.extend_from_slice(values);
    laid_out.push(GUARD);
    put_words(&mut cpu, 0x1000, &laid_out);
    cpu.set_reg(A0, 0x1004);
    cpu.set_reg(A1, values.len() as u32);
    assert_eq!(cpu.run(100_000), Ok(0));
    let after = get_words(&cpu, 0x1000, laid_out.len());
    assert_eq!(after[0], GUARD, "the word before the array");
    assert_eq!(after[after.len() - 1], GUARD, "the word after the array");
    after[1..after.len() - 1].to_vec()
}

#[test]
fn sorts_an_array_in_memory() {
    assert_eq!(bubble_sort(&[5, 1, 4, 2, 8]), [1, 2, 4, 5, 8]);
    assert_eq!(
        bubble_sort(&[8, 7, 6, 5, 4, 3, 2, 1]),
        [1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(bubble_sort(&[1, 2, 3]), [1, 2, 3]);
    assert_eq!(bubble_sort(&[2, 1]), [1, 2]);
    assert_eq!(bubble_sort(&[3, 3, 1, 3, 1]), [1, 1, 3, 3, 3]);
}

#[test]
fn sorts_signed_numbers() {
    assert_eq!(
        bubble_sort(&[5, -3, 9, 0, -3, i32::MAX, i32::MIN, 1]),
        [i32::MIN, -3, -3, 0, 1, 5, 9, i32::MAX]
    );
}

#[test]
fn sorting_one_word_or_none_changes_nothing() {
    assert_eq!(bubble_sort(&[7]), [7]);
    assert_eq!(bubble_sort(&[]), [] as [i32; 0]);
}

#[test]
fn sorts_a_hundred_words() {
    // A fixed scramble of 0 to 99: 37 has no factor in common with 100.
    let scrambled: Vec<i32> = (0..100).map(|i| (i * 37 + 11) % 100).collect();
    let sorted: Vec<i32> = (0..100).collect();
    assert_eq!(bubble_sort(&scrambled), sorted);
}

// Calling.

/// Fibonacci again, this time by recursion: fib(n) = fib(n − 1) +
/// fib(n − 2). Each call keeps its return address and its n on the stack.
const RECURSIVE_FIBONACCI: [u32; 20] = [
    0x00c000ef, // jal ra, +12            # call fib, at 12
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
    0x00200293, // addi t0, x0, 2         # fib:
    0x02554e63, // blt a0, t0, +60        # fib(0) = 0 and fib(1) = 1, to 76
    0xff010113, // addi sp, sp, -16       # room for three words
    0x00112623, // sw ra, 12(sp)
    0x00812423, // sw s0, 8(sp)
    0x00050413, // addi s0, a0, 0         # keep n
    0xfff50513, // addi a0, a0, -1
    0xfe5ff0ef, // jal ra, -28            # fib(n − 1), at 12
    0x00a12223, // sw a0, 4(sp)
    0xffe40513, // addi a0, s0, -2
    0xfd9ff0ef, // jal ra, -40            # fib(n − 2), at 12
    0x00412283, // lw t0, 4(sp)
    0x00550533, // add a0, a0, t0
    0x00c12083, // lw ra, 12(sp)
    0x00812403, // lw s0, 8(sp)
    0x01010113, // addi sp, sp, 16
    0x00008067, // jalr x0, 0(ra)         # return
];

#[test]
fn a_recursive_function_uses_the_stack() {
    let mut cpu = boot(&RECURSIVE_FIBONACCI);
    cpu.set_reg(SP, MEMORY as u32);
    cpu.set_reg(A0, 15);
    assert_eq!(cpu.run(1_000_000), Ok(610));
    assert_eq!(
        cpu.reg(SP),
        MEMORY as u32,
        "the stack is back where it began"
    );
    assert_eq!(cpu.output(), b"");
}

#[test]
fn recursion_without_a_stack_runs_out_of_memory() {
    // With the stack pointer at 0, the first push goes below address 0.
    let mut cpu = boot(&RECURSIVE_FIBONACCI);
    cpu.set_reg(A0, 15);
    assert_eq!(
        cpu.run(1_000_000),
        Err(Error::BadAccess {
            addr: 0xffff_fffc,
            len: 4
        })
    );
}
