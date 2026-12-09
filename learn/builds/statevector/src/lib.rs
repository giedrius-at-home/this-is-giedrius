//! A parallel statevector simulator: the state of n qubits as a vector of
//! 2ⁿ complex amplitudes, every gate one pass over it, in place, on as
//! many threads as you give it, until the memory stops you.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`complex`] and [`state`]: an amplitude of two `f64`, and the
//!    vector, refused with an error where it would not fit.
//! 2. [`gates`]: one-qubit gates by the pair loop.
//! 3. [`gates`] again: controlled gates, with any number of controls.
//! 4. [`known`]: Bell, GHZ, the uniform state and the quantum Fourier
//!    transform, built from gates.
//! 5. [`measure`]: probabilities, samples from a fixed generator, and a
//!    measurement that collapses the state.
//! 6. [`parallel`]: every gate on several threads, with the same bits as
//!    on one.
//! 7. [`circuit`] and [`qasm`]: circuits as data, read from a subset of
//!    OpenQASM 3, and run by the program `qsim`.
//!
//! [`rng`] and [`error`] are given: a seeded generator, so that every
//! sample is the same on every run, and the errors.
//!
//! # Conventions
//!
//! Qubit q is bit q of the index, and qubit 0 is the least significant
//! bit; a ket is written with qubit 0 on the right, so |110⟩ is index 6.
//! An amplitude is two `f64`, 16 bytes: n qubits take 16 × 2ⁿ bytes.
//! Gates and their matrices are those of Nielsen and Chuang.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). The parallel kernel hands each
//! thread its own `&mut [C]` with `chunks_mut` and `split_at_mut`, inside
//! `std::thread::scope`, and the compiler checks that no two threads
//! write one amplitude.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod circuit;
pub mod complex;
pub mod error;
pub mod gates;
pub mod known;
pub mod measure;
pub mod parallel;
pub mod qasm;
pub mod rng;
pub mod state;

pub use circuit::{Circuit, Op};
pub use complex::C;
pub use error::Error;
pub use gates::{Gate, Matrix, is_unitary, pair};
pub use parallel::{MIN_PARALLEL, Plan, Threads, plan};
pub use qasm::{ErrorKind, ParseError, angle, parse};
pub use rng::SplitMix64;
pub use state::{MAX_QUBITS, State, ket, vector_bytes};
