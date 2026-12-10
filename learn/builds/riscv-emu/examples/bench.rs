//! How fast is the emulator? Run it with
//!
//! ```text
//! cargo run --release --example bench
//! ```
//!
//! It runs a counting loop of three instructions a turn and prints how
//! many million instructions the emulator executed each second. Without
//! `--release` the figure means nothing.

use std::time::Instant;

use riscv_emu::Cpu;

/// Turns of the loop for one measurement.
const TURNS: u32 = 30_000_000;
/// The measurement is repeated and the best one kept: the others were
/// disturbed by something else on the machine.
const REPEATS: usize = 5;

/// The sum 1 + 2 + … + n, with n in a0 (x10). Exits with the sum.
const SUM: [u32; 7] = [
    0x00000293, // addi t0, x0, 0         # sum = 0
    0x00a282b3, // add t0, t0, a0         # loop: sum += n
    0xfff50513, // addi a0, a0, -1        # n -= 1
    0xfe051ce3, // bne a0, x0, -8         # to 4
    0x00028513, // addi a0, t0, 0
    0x05d00893, // addi a7, x0, 93
    0x00000073, // ecall
];

fn main() {
    let expected = (u64::from(TURNS) * (u64::from(TURNS) + 1) / 2) as u32;
    let mut best = 0.0_f64;
    for _ in 0..REPEATS {
        let mut cpu = Cpu::new(4096);
        cpu.load_program(0, &SUM).expect("the program fits");
        cpu.set_reg(10, TURNS);
        let start = Instant::now();
        let code = cpu.run(u64::MAX).expect("the program exits");
        let seconds = start.elapsed().as_secs_f64();
        assert_eq!(code, expected, "the emulator computed a wrong sum");
        let mips = cpu.executed() as f64 / seconds / 1e6;
        println!(
            "{} instructions in {seconds:.3} s: {mips:.1} million instructions a second",
            cpu.executed()
        );
        best = best.max(mips);
    }
    println!("best of {REPEATS}: {best:.1} million instructions a second");
}
