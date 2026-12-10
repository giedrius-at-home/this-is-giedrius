//! A parallel filesystem of your own.
//!
//! One metadata server keeps the names; storage servers keep the bytes,
//! each file cut into stripes over several of them, mirrored or
//! erasure-coded; clients ask the metadata server once for a file's layout
//! and then read and write the storage servers directly and in parallel.
//! The servers and the client are state machines that take messages and
//! the time and give messages and the time they are ready: they never read
//! a clock or touch a socket. That is what lets every test run a whole
//! cluster in virtual time over a simulated network, the same on every
//! machine, and lets the benchmark measure your design rather than the
//! computer it runs on.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`crc`] and [`wire`]: CRC-32, and every message as a frame of bytes,
//!    decoded without ever panicking.
//! 2. [`namespace`]: directories, inodes, lookup, readdir, unlink and an
//!    atomic rename; and the metadata server, [`mds`].
//! 3. [`layout`]: stripe size, stripe count and targets, and which bytes
//!    of a file are on which target.
//! 4. [`storage`] and [`client`]: data, written and read in parallel,
//!    holes, sizes at close and the glimpse.
//! 5. Mirrors in the client: reads that go on when a target drops, and the
//!    resync when it comes back.
//! 6. [`erasure`]: Reed-Solomon over GF(2⁸), degraded reads and rebuilds.
//! 7. [`bench`]: IOR and mdtest in small.
//!
//! Part two, optional and not graded: [`tcp`], the same servers and
//! client over real sockets.
//!
//! Six modules come finished, marked GIVEN at their top: [`time`]
//! (virtual time), [`rng`] (a seeded generator), [`network`] (the
//! simulated network), [`disk`] (the simulated disk of each storage
//! server), [`cluster`] (the driver that runs a whole cluster) and
//! `src/main.rs` (the program). Read them; do not change them. In your
//! modules too, some items come finished, each marked `// GIVEN` above it:
//! the plumbing (a body's fields read and written one by one, a client's
//! dispatch of each operation, the benchmark's running of a phase) so
//! that what you write is the design. Each module's documentation says
//! which.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`).

// Until you write them, the bodies are `todo!()` and leave their arguments
// and imports unused.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod bench;
pub mod client;
pub mod cluster;
pub mod crc;
pub mod disk;
pub mod erasure;
pub mod layout;
pub mod mds;
pub mod namespace;
pub mod network;
pub mod rng;
pub mod storage;
pub mod tcp;
pub mod time;
pub mod wire;

pub use client::{Answer, Client, Op, Rebuilt, Reply, Request, Step, TargetState, version_of};
pub use cluster::{Cluster, ClusterConfig, Fault, Finished, OpId, Stats};
pub use crc::crc32;
pub use disk::{BLOCK, BlockKey, Disk, DiskConfig};
pub use erasure::Code;
pub use layout::{Layout, LayoutSpec, Piece, Redundancy};
pub use mds::Mds;
pub use namespace::{Attr, Kind, Namespace};
pub use network::{Addr, NetConfig, Network};
pub use rng::Rng;
pub use storage::Storage;
pub use time::Time;
pub use wire::{DecodeError, FsError, Msg, decode, encode};
