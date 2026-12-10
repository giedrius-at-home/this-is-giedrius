//! qsim: runs a circuit written in the subset of OpenQASM 3 that
//! `src/qasm.rs` reads, and prints its counts or its amplitudes.
//!
//! This program comes with the starter and needs no changes: it stands on
//! your library and works once milestone 7 passes.
//!
//!     qsim run FILE [--shots N] [--seed S] [--threads T] [--amplitudes]
//!
//! A circuit that measures prints the counts of its bit register over N
//! shots (1 000 by default), drawn from seed S (1 by default), one line
//! for each bit string that came out, bit 0 on the right. A circuit that
//! measures nothing, or `--amplitudes`, prints the amplitudes that are
//! not 0, the first 64 of them, each with its ket (qubit 0 on the right)
//! and its probability. T threads (1 by default) apply each gate.

use std::process::ExitCode;

use statevector::{SplitMix64, Threads, ket, parse};

const USAGE: &str = "usage: qsim run FILE [--shots N] [--seed S] [--threads T] [--amplitudes]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The whole number after `name`, or `default` when the flag is absent.
fn flag(args: &[String], name: &str, default: u64) -> Result<u64, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(at) => args
            .get(at + 1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("{name} needs a whole number\n{USAGE}")),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (Some("run"), Some(file)) = (args.first().map(String::as_str), args.get(1)) else {
        return Err(USAGE.to_owned());
    };
    let shots = flag(args, "--shots", 1000)? as usize;
    let seed = flag(args, "--seed", 1)?;
    let threads = Threads::new(flag(args, "--threads", 1)? as usize);
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let circuit = parse(&text).map_err(|e| format!("{file}: {e}"))?;
    let state = circuit.run(&threads).map_err(|e| format!("{file}: {e}"))?;
    println!(
        "{} qubits, {} gates, {} bytes of amplitudes",
        circuit.qubits,
        circuit.ops.len(),
        state.bytes()
    );
    if circuit.measures.is_empty() || args.iter().any(|a| a == "--amplitudes") {
        let mut shown = 0;
        let mut more = 0;
        for (i, a) in state.amplitudes().iter().enumerate() {
            let p = a.norm_sqr();
            if p == 0.0 {
                continue;
            }
            if shown == 64 {
                more += 1;
                continue;
            }
            println!(
                "{}  {:+.6} {:+.6}i  p = {:.6}",
                ket(i, circuit.qubits),
                a.re,
                a.im,
                p
            );
            shown += 1;
        }
        if more > 0 {
            println!("and {more} more amplitudes that are not 0");
        }
    } else {
        println!("{shots} shots from seed {seed}");
        let mut rng = SplitMix64::new(seed);
        for (bits, count) in circuit.counts(&state, shots, &mut rng) {
            println!("{bits}  {count}");
        }
    }
    Ok(())
}
