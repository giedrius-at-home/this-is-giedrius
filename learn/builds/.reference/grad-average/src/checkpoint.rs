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
        match self {
            CheckpointError::Io(e) => write!(f, "checkpoint: {e}"),
            CheckpointError::NotACheckpoint => write!(f, "not a checkpoint"),
            CheckpointError::Version(v) => write!(f, "a checkpoint of version {v}"),
            CheckpointError::Truncated { len, expected } => match expected {
                Some(e) => write!(f, "{len} bytes, the header promises {e}"),
                None => write!(f, "{len} bytes, shorter than the header"),
            },
            CheckpointError::TooLong { len, expected } => {
                write!(f, "{len} bytes, the header promises {expected}")
            }
            CheckpointError::Checksum => write!(f, "checksum differs"),
            CheckpointError::Malformed(why) => write!(f, "malformed: {why}"),
        }
    }
}

impl std::error::Error for CheckpointError {}

impl From<io::Error> for CheckpointError {
    fn from(e: io::Error) -> CheckpointError {
        CheckpointError::Io(e)
    }
}

/// FNV-1a, 64 bits, over `bytes`.
pub fn checksum(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The bytes of a checkpoint of `state`, as the module lays them out.
pub fn encode(state: &State) -> Vec<u8> {
    let n = state.params.len();
    assert_eq!(state.velocity.len(), n, "a velocity for every weight");
    let mut payload = Vec::with_capacity(40 + 8 * n);
    payload.extend_from_slice(&state.epoch.to_le_bytes());
    payload.extend_from_slice(&state.next.to_le_bytes());
    payload.extend_from_slice(&state.step.to_le_bytes());
    payload.extend_from_slice(&state.scale.to_bits().to_le_bytes());
    payload.extend_from_slice(&state.good_steps.to_le_bytes());
    payload.extend_from_slice(&(n as u64).to_le_bytes());
    for v in state.params.iter().chain(&state.velocity) {
        payload.extend_from_slice(&v.to_le_bytes());
    }
    let mut out = Vec::with_capacity(24 + payload.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&checksum(&payload).to_le_bytes());
    out
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("8 bytes"))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"))
}

/// The state in `bytes`, or why not, checked in the module's order.
pub fn decode(bytes: &[u8]) -> Result<State, CheckpointError> {
    let len = bytes.len() as u64;
    if bytes.len() < 4 || bytes[..4] != MAGIC {
        return Err(CheckpointError::NotACheckpoint);
    }
    if bytes.len() < 16 {
        return Err(CheckpointError::Truncated {
            len,
            expected: None,
        });
    }
    let version = u32_at(bytes, 4);
    if version != VERSION {
        return Err(CheckpointError::Version(version));
    }
    let expected = u64_at(bytes, 8).saturating_add(24);
    if len < expected {
        return Err(CheckpointError::Truncated {
            len,
            expected: Some(expected),
        });
    }
    if len > expected {
        return Err(CheckpointError::TooLong { len, expected });
    }
    let payload = &bytes[16..bytes.len() - 8];
    if checksum(payload) != u64_at(bytes, bytes.len() - 8) {
        return Err(CheckpointError::Checksum);
    }
    if payload.len() < 40 {
        return Err(CheckpointError::Malformed(format!(
            "a payload of {} bytes",
            payload.len()
        )));
    }
    let n = u64_at(payload, 32);
    if n != PARAMS as u64 {
        return Err(CheckpointError::Malformed(format!("{n} weights")));
    }
    let n = PARAMS;
    if payload.len() != 40 + 8 * n {
        return Err(CheckpointError::Malformed(format!(
            "a payload of {} bytes for {n} weights",
            payload.len()
        )));
    }
    let floats: Vec<f32> = payload[40..]
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    Ok(State {
        epoch: u64_at(payload, 0),
        next: u64_at(payload, 8),
        step: u64_at(payload, 16),
        scale: f32::from_bits(u32_at(payload, 24)),
        good_steps: u32_at(payload, 28),
        params: floats[..n].to_vec(),
        velocity: floats[n..].to_vec(),
    })
}

/// Writes `state` to `DIR/ckpt` as the module says: temporary file,
/// fsync, rename, fsync of the directory.
pub fn save(dir: &Path, state: &State) -> io::Result<()> {
    let temp = dir.join(TEMP);
    let mut file = File::create(&temp)?;
    file.write_all(&encode(state))?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, dir.join(FILE))?;
    File::open(dir)?.sync_all()
}

/// The state in `DIR/ckpt`: `Ok(None)` when there is no such file (a run
/// that has not saved yet), a refusal when it is not a whole checkpoint.
/// A leftover `DIR/ckpt.tmp` is never read.
pub fn load(dir: &Path) -> Result<Option<State>, CheckpointError> {
    match fs::read(dir.join(FILE)) {
        Ok(bytes) => decode(&bytes).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CheckpointError::Io(e)),
    }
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
    assert!(every > 0, "a checkpoint every 0 steps");
    let start = load(dir)?.unwrap_or_else(|| State::new(&config));
    let results: Vec<Result<Finished, CheckpointError>> = thread::scope(|s| {
        let handles: Vec<_> = transports
            .into_iter()
            .map(|t| {
                let state = start.clone();
                s.spawn(move || {
                    let mut rank = Rank::new(t, data.len(), config, state);
                    let mut losses = Vec::new();
                    while rank.state.step < until {
                        losses.push(rank.step(data)?);
                        let step = rank.state.step;
                        if rank.transport.rank() == 0 && step % every == 0 {
                            save(dir, &rank.state)?;
                        }
                        if stop_after == Some(step) {
                            break;
                        }
                    }
                    Ok(Finished {
                        counters: rank.transport.counters(),
                        state: rank.state,
                        losses,
                    })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a rank panicked"))
            .collect()
    });
    results.into_iter().collect()
}
