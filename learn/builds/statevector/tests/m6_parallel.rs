//! Milestone 6: every gate on several threads.
//!
//! Run with `cargo test --test m6_parallel`.
//!
//! The pairs are computed with `pair` wherever the vector is cut, so the
//! amplitudes must be the serial ones to the last bit: for every target,
//! for 1 to 8 threads, and for vectors shorter than the threads. The
//! tests use `Threads::always`, which splits even a vector of 2, to reach
//! every edge; one test runs real sizes with `Threads::new`.
//!
//! No test depends on timing, and none on the number of cores: 8 threads
//! on a machine of 2 take turns and still give the same bits. To shake
//! out a race, run this file many times, and on one core (Linux):
//!
//!     for i in $(seq 20); do cargo test --test m6_parallel -q || break; done
//!     taskset -c 0 cargo test --test m6_parallel

mod common;

use common::{random_state, same_bits, some_unitary};
use statevector::{C, Error, Gate, MIN_PARALLEL, Plan, Threads, plan};

#[test]
fn the_threshold_and_the_two_constructors() {
    assert_eq!(MIN_PARALLEL, 1 << 14, "14 qubits, 256 KiB");
    assert_eq!(
        Threads::new(4),
        Threads {
            count: 4,
            min_len: MIN_PARALLEL
        }
    );
    assert_eq!(
        Threads::always(3),
        Threads {
            count: 3,
            min_len: 0
        }
    );
}

#[test]
fn no_thread_for_a_short_vector_or_a_single_thread() {
    for t in 0..=16 {
        for target in 0..13 {
            assert_eq!(
                plan(MIN_PARALLEL / 2, target, &Threads::new(t)),
                Plan::Serial,
                "13 qubits with {t} threads: below the threshold"
            );
        }
    }
    for len in [2, 4, MIN_PARALLEL, 1 << 20] {
        for t in [0, 1] {
            assert_eq!(plan(len, 0, &Threads::always(t)), Plan::Serial);
        }
    }
    // One pair cannot be split.
    assert_eq!(plan(2, 0, &Threads::always(8)), Plan::Serial);
    assert_ne!(plan(MIN_PARALLEL, 0, &Threads::new(2)), Plan::Serial);
    assert_ne!(plan(MIN_PARALLEL, 13, &Threads::new(2)), Plan::Serial);
    // A target above the vector's qubits is never split.
    assert_eq!(plan(16, 4, &Threads::always(4)), Plan::Serial);
    assert_eq!(plan(16, 200, &Threads::always(4)), Plan::Serial);
}

#[test]
fn plans_worked_by_hand() {
    let a = Threads::always;
    // 32 amplitudes, qubit 2: blocks of 8, four of them, one a thread.
    assert_eq!(plan(32, 2, &a(4)), Plan::Chunks { parts: 4, chunk: 8 });
    // Qubit 0 on 3 threads: 16 blocks of 2, ⌈16/3⌉ = 6 a chunk, 3 parts.
    assert_eq!(
        plan(32, 0, &a(3)),
        Plan::Chunks {
            parts: 3,
            chunk: 12
        }
    );
    // Qubit 4, the top: one block, its halves of 16 cut into 4 pieces.
    assert_eq!(plan(32, 4, &a(4)), Plan::Halves { parts: 4, piece: 4 });
    // 3 threads for the top qubit: pieces come in powers of two, so 2.
    assert_eq!(plan(32, 4, &a(3)), Plan::Halves { parts: 2, piece: 8 });
    // Qubit 3: two blocks; 8 threads cut each half into 4.
    assert_eq!(plan(32, 3, &a(8)), Plan::Halves { parts: 8, piece: 2 });
    // 8 amplitudes, 8 threads: only 4 pairs, so 4 threads at most.
    assert_eq!(plan(8, 2, &a(8)), Plan::Halves { parts: 4, piece: 1 });
    assert_eq!(plan(8, 0, &a(8)), Plan::Chunks { parts: 4, chunk: 2 });
    // The real sizes: 26 qubits on 2 threads, low and high.
    assert_eq!(
        plan(1 << 26, 0, &Threads::new(2)),
        Plan::Chunks {
            parts: 2,
            chunk: 1 << 25
        }
    );
    assert_eq!(
        plan(1 << 26, 25, &Threads::new(2)),
        Plan::Halves {
            parts: 2,
            piece: 1 << 24
        }
    );
}

#[test]
fn every_plan_covers_the_vector_with_at_most_the_threads() {
    for n in 1..=12 {
        let len = 1usize << n;
        for target in 0..n {
            let block = 2usize << target;
            for count in 0..=9 {
                let t = count.min(len / 2);
                let what = format!("len {len}, target {target}, {count} threads");
                match plan(len, target, &Threads::always(count)) {
                    Plan::Serial => assert!(t <= 1, "{what}: serial with {t} threads to use"),
                    Plan::Chunks { parts, chunk } => {
                        assert_eq!(chunk % block, 0, "{what}: a chunk of whole blocks");
                        assert_eq!(parts, len.div_ceil(chunk), "{what}");
                        assert!(parts <= t && 2 * parts > t, "{what}: {parts} parts");
                    }
                    Plan::Halves { parts, piece } => {
                        assert!(len / block < t, "{what}: halves with blocks enough");
                        assert_eq!((block / 2) % piece, 0, "{what}: whole pieces");
                        assert!(piece.is_power_of_two());
                        assert_eq!(parts, len / block * (block / 2 / piece), "{what}");
                        assert!(parts <= t && 2 * parts > t, "{what}: {parts} parts");
                    }
                }
            }
        }
    }
}

/// The gates the bits are compared on.
fn gates() -> [Gate; 4] {
    [
        Gate::H,
        Gate::Rz(0.3),
        Gate::Y,
        Gate::U(some_unitary(0.9, -1.2, 0.4)),
    ]
}

#[test]
fn every_gate_on_every_qubit_gives_the_serial_bits() {
    for n in 1..=10 {
        for target in 0..n {
            for gate in gates() {
                let start = random_state(n, (n * 31 + target) as u64);
                let mut serial = start.clone();
                serial.apply(&gate, target).unwrap();
                for count in 1..=8 {
                    let mut state = start.clone();
                    state
                        .apply_threads(&gate, target, &Threads::always(count))
                        .unwrap();
                    assert!(
                        same_bits(state.amplitudes(), serial.amplitudes()),
                        "{gate:?} on qubit {target} of {n}, {count} threads"
                    );
                }
            }
        }
    }
}

#[test]
fn controlled_gates_give_the_serial_bits() {
    for n in 2..=9 {
        for target in 0..n {
            let others: Vec<usize> = (0..n).filter(|&q| q != target).collect();
            let control_sets: Vec<Vec<usize>> = vec![
                vec![others[0]],
                vec![*others.last().unwrap()],
                others.iter().copied().step_by(2).collect(),
                others.clone(),
            ];
            for controls in &control_sets {
                for gate in [Gate::X, Gate::U(some_unitary(0.2, 0.3, 0.4))] {
                    let start = random_state(n, (n * 7 + target) as u64);
                    let mut serial = start.clone();
                    serial.controlled(&gate, controls, target).unwrap();
                    for count in 1..=8 {
                        let mut state = start.clone();
                        state
                            .controlled_threads(&gate, controls, target, &Threads::always(count))
                            .unwrap();
                        assert!(
                            same_bits(state.amplitudes(), serial.amplitudes()),
                            "{gate:?} on {target} controlled by {controls:?} of {n}, {count} threads"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn real_threads_on_a_vector_above_the_threshold() {
    // 15 qubits, 32 768 amplitudes: Threads::new splits it.
    let n = 15;
    let start = random_state(n, 15);
    for target in [0, 1, 7, 13, 14] {
        let mut serial = start.clone();
        serial.apply(&Gate::H, target).unwrap();
        serial
            .controlled(&Gate::T, &[(target + 1) % n], target)
            .unwrap();
        for count in 1..=4 {
            if count > 1 {
                assert_ne!(
                    plan(1 << n, target, &Threads::new(count)),
                    Plan::Serial,
                    "{count} threads split 15 qubits"
                );
            }
            let mut state = start.clone();
            let threads = Threads::new(count);
            state.apply_threads(&Gate::H, target, &threads).unwrap();
            state
                .controlled_threads(&Gate::T, &[(target + 1) % n], target, &threads)
                .unwrap();
            assert!(
                same_bits(state.amplitudes(), serial.amplitudes()),
                "qubit {target} of 15, {count} threads"
            );
        }
    }
}

#[test]
fn a_circuit_on_threads_is_the_circuit_on_one() {
    // A thousand gates in a row, each split, so that a mistake that
    // depends on the state left by the last gate shows.
    let n = 8;
    let mut one = random_state(n, 4);
    let mut many = one.clone();
    let mut rng = statevector::SplitMix64::new(4);
    for _ in 0..1000 {
        let target = (rng.next_u64() % n as u64) as usize;
        let control = (target + 1 + (rng.next_u64() % (n as u64 - 1)) as usize) % n;
        let count = 1 + (rng.next_u64() % 8) as usize;
        let gate = gates()[(rng.next_u64() % 4) as usize];
        if rng.next_u64().is_multiple_of(2) {
            one.apply(&gate, target).unwrap();
            many.apply_threads(&gate, target, &Threads::always(count))
                .unwrap();
        } else {
            one.controlled(&gate, &[control], target).unwrap();
            many.controlled_threads(&gate, &[control], target, &Threads::always(count))
                .unwrap();
        }
    }
    assert!(same_bits(one.amplitudes(), many.amplitudes()));
}

#[test]
fn the_errors_are_the_serial_ones() {
    let start = random_state(4, 1);
    let mut state = start.clone();
    let threads = Threads::always(4);
    assert_eq!(
        state.apply_threads(&Gate::H, 4, &threads),
        Err(Error::Qubit {
            qubit: 4,
            qubits: 4
        })
    );
    assert_eq!(
        state.controlled_threads(&Gate::X, &[2], 2, &threads),
        Err(Error::SameQubit(2))
    );
    let skew = [[C::ONE; 2], [C::ZERO, C::ONE]];
    assert_eq!(
        state.apply_threads(&Gate::U(skew), 0, &threads),
        Err(Error::NotUnitary)
    );
    assert_eq!(state, start);
    // Zero threads count as one.
    let mut zero = start.clone();
    zero.apply_threads(&Gate::H, 2, &Threads::always(0))
        .unwrap();
    let mut serial = start.clone();
    serial.apply(&Gate::H, 2).unwrap();
    assert!(same_bits(zero.amplitudes(), serial.amplitudes()));
}
