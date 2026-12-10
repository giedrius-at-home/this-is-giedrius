//! A reliable transport over UDP.
//!
//! A byte stream from one end to the other over datagrams that may be
//! lost, duplicated, reordered, delayed or damaged: sequence numbers that
//! count bytes, cumulative and selective acknowledgements, a
//! retransmission timer by RFC 6298, a receive window with zero-window
//! probes, and congestion control by RFC 5681 (Reno) and RFC 9438
//! (CUBIC). The sender and the receiver are state machines that take
//! datagrams and the time and give datagrams and timers; they never read
//! a clock or touch a socket. That is what lets every test run in virtual
//! time over a simulated link, the same on every machine.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`wire`]: the datagram's format, its checksum, and decoding that
//!    never panics.
//! 2. [`sender`] and [`receiver`]: a sliding window and cumulative ACKs,
//!    go-back-N; and [`cc::Fixed`], the window before congestion control.
//!    The sender needs a timer from the start: a fixed RTO is enough here.
//! 3. SACK in both.
//! 4. [`rto`]: the retransmission timer, and Karn's rule in the sender.
//! 5. Flow control: the receiver's window, the zero window and its probe.
//! 6. Reno, by RFC 5681, in [`cc`].
//! 7. [`cubic`]: CUBIC, behind the same trait.
//! 8. [`net`]: the same state machines over a real UDP socket.
//!
//! Six modules come finished, marked GIVEN at their top: [`time`] (time
//! as a value), [`rng`] (a seeded generator), [`config`] (what both ends
//! share), [`link`] (a simulated link), [`sim`] (the driver that runs
//! both ends over two links in virtual time) and [`digest`] (FNV-1a, to
//! compare files). Read them; do not change them. `src/main.rs` is given
//! too.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`).

// The starter: unfinished code is not an error yet.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod cc;
pub mod config;
pub mod cubic;
pub mod digest;
pub mod link;
pub mod net;
pub mod receiver;
pub mod rng;
pub mod rto;
pub mod sender;
pub mod sim;
pub mod time;
pub mod wire;

pub use cc::{CongestionControl, Fixed, Reno, controller, initial_window};
pub use config::{Algorithm, Config};
pub use cubic::Cubic;
pub use link::{Link, LinkConfig, LinkStats, Spike};
pub use net::{Injector, TransferReport, linger, recv_file, send_file};
pub use receiver::{Receiver, ReceiverStats};
pub use rng::Rng;
pub use rto::RtoEstimator;
pub use sender::{Sender, SenderStats};
pub use sim::{FlowReport, FlowSpec, Outcome, Reader, Sim, transfer};
pub use time::Time;
pub use wire::{DecodeError, Packet, SackBlock, checksum, ones_complement_sum, seq_le, seq_lt};
