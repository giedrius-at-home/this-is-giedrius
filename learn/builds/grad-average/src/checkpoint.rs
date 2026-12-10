//! Milestone 6: a checkpoint, written so that no crash can tear it, and a
//! resume that is exact to the bit.
//!
//! *Checkpoints, restarts and preemption*: a resume continues the run you
//! would have had only if everything that decides the next step is saved,
//! and a crash during the save must leave the last good checkpoint, never
//! half of a new one. This run's state is `config::State`, all of it.
//!
//! **The file** `DIR/ckpt`, all numbers little-endian:
//!
//! | bytes | what |
//! | --- | --- |
//! | 4 | the magic `GAVG` |
//! | 4 | the version, 1 (`u32`) |
//! | 8 | the payload's length in bytes (`u64`) |
//! | payload | `epoch`, `next`, `step` (`u64` each), `scale` (the `f32`'s bits), `good_steps` (`u32`), n (`u64`), then n `f32` of `params` and n of `velocity` |
//! | 8 | FNV-1a (64-bit) of the payload's bytes (`u64`) |
//!
//! So a payload is 40 + 8n bytes, and n is 9 352. FNV-1a starts from
//! 0xcbf2_9ce4_8422_2325 and, for every byte, xors it in and multiplies by
//! 0x0100_0000_01b3 (wrapping).
//!
//! **Refusals**, checked in this order, each a [`CheckpointError`]:
//!
//! 1. fewer than 4 bytes, or not the magic: `NotACheckpoint`;
//! 2. fewer than the 16 bytes of the header: `Truncated` with no length
//!    expected;
//! 3. another version: `Version`;
//! 4. not exactly 16 + payload + 8 bytes: `Truncated` (fewer) or `TooLong`
//!    (more), with `len` the file's length and `expected` the whole
//!    file's length that the header promises, 16 + payload + 8 (not the
//!    payload's length it stores): 74 880 for a whole checkpoint;
//! 5. the payload's FNV-1a is not the one stored: `Checksum`;
//! 6. a payload whose layout is wrong (shorter than 40 bytes, n not
//!    9 352, or not 40 + 8n bytes): `Malformed`.
//!
//! **Writing it** ([`save`]): to `DIR/ckpt.tmp` (created afresh, so a
//! leftover from a crash is overwritten), `sync_all` (fsync), rename over
//! `DIR/ckpt`, then fsync the directory (open it as a `File` and
//! `sync_all`), so the rename itself survives a power cut. The rename
//! replaces the name in one step: whoever opens `DIR/ckpt` gets the old
//! file or the new one, whole; and a file opened before the save keeps
//! reading the old one. Writing into `DIR/ckpt` itself would let a crash
//! leave half a file, and change what an open reader reads.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::thread;

use crate::config::{Config, State};
use crate::ddp::{Finished, Rank};
use crate::model::{DataSet, PARAMS};
use crate::transport::Transport;

/// The first 4 bytes of a checkpoint.
pub const MAGIC: [u8; 4] = *b"GAVG";
/// The format's version.
pub const VERSION: u32 = 1;
/// The checkpoint's name in its directory.
pub const FILE: &str = "ckpt";
/// The name it is written under before the rename.
pub const TEMP: &str = "ckpt.tmp";

/// Why a checkpoint was refused.
#[derive(Debug)]
pub enum CheckpointError {
    /// The file could not be read or written.
    Io(io::Error),
    /// It does not start with the magic.
    NotACheckpoint,
    /// It is of another version.
    Version(u32),
    /// It is shorter than its header (`expected` None), or than the whole
    /// file its header promises (`expected` 16 + payload + 8). `len` is
    /// the file's length.
    Truncated { len: u64, expected: Option<u64> },
    /// It is longer than the whole file its header promises: `expected`
    /// is 16 + payload + 8, `len` the file's length.
    TooLong { len: u64, expected: u64 },
    /// Its payload is not the one its checksum was made from.
    Checksum,
    /// Its payload is whole but not laid out as a state.
    Malformed(String),
}

impl fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for CheckpointError {}

impl From<io::Error> for CheckpointError {
    fn from(e: io::Error) -> CheckpointError {
        todo!()
    }
}

/// FNV-1a, 64 bits, over `bytes`.
pub fn checksum(bytes: &[u8]) -> u64 {
    todo!()
}

/// The bytes of a checkpoint of `state`, as the module lays them out.
pub fn encode(state: &State) -> Vec<u8> {
    todo!()
}

/// The state in `bytes`, or why not, checked in the module's order.
pub fn decode(bytes: &[u8]) -> Result<State, CheckpointError> {
    todo!()
}

/// Writes `state` to `DIR/ckpt` as the module says: temporary file,
/// fsync, rename, fsync of the directory.
pub fn save(dir: &Path, state: &State) -> io::Result<()> {
    todo!()
}

/// The state in `DIR/ckpt`: `Ok(None)` when there is no such file (a run
/// that has not saved yet), a refusal when it is not a whole checkpoint.
/// A leftover `DIR/ckpt.tmp` is never read.
pub fn load(dir: &Path) -> Result<Option<State>, CheckpointError> {
    todo!()
}

/// A run that saves and resumes, on the ranks of `transports` (one
/// transport, from `transport::in_memory(1)`, for a single process).
///
/// 1. The state is [`load`]ed once, before any rank starts, or is
///    `State::new(&config)` when there is no checkpoint; every rank starts
///    from it. (No rank reads the file while rank 0 may be writing it.)
/// 2. Each rank takes steps while its `state.step` is below `until`.
/// 3. After a step whose `state.step` is a multiple of `every`, rank 0
///    saves its state (all ranks hold the same).
/// 4. With `stop_after` = Some(k), every rank stops after step k, after
///    that step's save if it has one, as if the run were killed there.
///
/// Returns every rank's end, in rank order.
pub fn train_resumable<T: Transport>(
    transports: Vec<T>,
    data: &DataSet,
    config: Config,
    dir: &Path,
    every: u64,
    until: u64,
    stop_after: Option<u64>,
) -> Result<Vec<Finished>, CheckpointError> {
    todo!()
}
