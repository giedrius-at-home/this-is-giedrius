//! Milestones 4 and 5: a storage server, the keeper of one target's
//! objects.
//!
//! It knows nothing of files, layouts or names: an object is an inode
//! number and an object number, and its bytes are kept on the server's
//! [`Disk`] in blocks of [`BLOCK`] bytes, block `b` holding the object's
//! bytes `b × BLOCK` to `(b + 1) × BLOCK`.
//!
//! # A block's blob and its version
//!
//! The blob of a block is the block's bytes, up to and including the last
//! byte ever written in it (so between 1 and [`BLOCK`] bytes), followed
//! by the CRC-32 of those bytes, 4 bytes big-endian. A block never written
//! has no blob: it reads as zeros. Every blob read is checked against its
//! CRC before its bytes are used, and a block that fails is
//! [`FsError::Corrupt`]: a storage server never hands out bytes it cannot
//! vouch for. Beside the blob the disk keeps the block's **version**
//! (milestone 5): the version of the write that last changed it, 0 for a
//! block never written.
//!
//! # Requests
//!
//! | request | what it does | reply |
//! |---------|--------------|-------|
//! | `Write { inode, object, offset, version, data }` | puts `data` at `offset` in the object | `Ok` |
//! | `Read { inode, object, offset, len }` | the object's bytes there, holes and anything past the end as zeros | `Data`, exactly `len` bytes |
//! | `ObjectSize { inode, object }` | one past the object's last byte, 0 for none | `Size` |
//!
//! A request may come from anyone, so its range is checked first: a range
//! whose end, `offset` plus its length, does not fit in a `u64` or lies in
//! the last [`BLOCK`] bytes below 2⁶⁴, or a `Read` of more than
//! [`MAX_BODY`] bytes (its reply would not fit in a frame), is
//! `Error(Invalid)` at once, touching no disk. Then a `Write` of no bytes
//! and a `Read` of none answer at once, touching no disk. Otherwise:
//!
//! - **Write.** If a block the write covers already holds `version` or a
//!   newer one, nothing is written: the reply is `Stale` with the newest
//!   version among them, at once. Otherwise the blocks the write covers
//!   are written in **one** disk write, consecutive blocks from the
//!   first, each with `version`. A block the write covers only in part is
//!   read first (one disk read for the first block, one for the last, if
//!   partly covered and not the same block), its new bytes put in, and
//!   written back whole: a read-modify-write. The reply is `Ok`, at the
//!   time the disk write is done, and not before: that is when the bytes
//!   are durable.
//! - **Read.** The blocks the range covers are read in one disk read; the
//!   reply is ready when it is done.
//! - **ObjectSize.** One [`Disk::last_block`]: block `b` with a blob of
//!   `n` bytes of data makes the object `b × BLOCK + n` long.
//!
//! A block that fails its CRC (on a read, or when a write reads it first)
//! makes the reply `Error(Corrupt)`, at the time that read is done. Any
//! message that is not one of these, or of the resync's below, is
//! `Error(Invalid)`, at once.
//!
//! # After a fault (milestone 5)
//!
//! A server the driver starts again after a fault ([`Storage::back`])
//! cannot know which of its objects are current: writes went on while it
//! was down. Until a rebuild **confirms** an object, the object is not
//! served: a `Read` or `ObjectSize` of it is `Error(Unavailable)`. Writes
//! to it go on:
//!
//! - The `Stale` check counts, beside each block's version, the newest
//!   version of a write the block **refused** (below): a write not newer
//!   than both is `Stale`, so a later write always carries a higher
//!   version than any this copy has seen.
//! - A write is taken at once, as above, if each block it covers is
//!   **based** (a `Put` brought it to the newest version), or covered whole
//!   on a disk that vouches for the object (not blank, or a rebuild
//!   confirmed the object on it since: [`Disk::vouches`]); and no block
//!   it covers in part refused a write newer than the block. A whole block needs no old bytes; a part
//!   of a block put over old bytes that may be stale, or that lack a write
//!   another copy may have taken, would make a block that never existed
//!   anywhere.
//! - Otherwise nothing is written and the reply is `Error(Unavailable)`:
//!   the write does not count on this copy. The server keeps only the
//!   write's version, as refused, for each block it covers: another copy
//!   may take the write after a rebuild read it, and the rebuild must
//!   then look again before it confirms the object.
//!
//! The resync's requests (the rebuild sends them; they are served whatever
//! the server's state). "Not confirmed", for a blank disk, means neither
//! confirmed by this rebuild nor vouched for by the disk
//! ([`Disk::vouches`]):
//!
//! | request | what it does | reply |
//! |---------|--------------|-------|
//! | `Versions { inode, object }` | each block's version, from block 0; on a blank disk, for an object not confirmed, `u64::MAX` for a block it does not hold, and one `u64::MAX` after the last | `Held`; `Error(NotFound)` from a blank disk that holds none of the object |
//! | `Get { inode, object, first, count }` | the blocks as they stand, in one disk read | `Got`: each block's version and bytes; `Error(Unavailable)` if a blank disk does not hold one of them, for an object not confirmed |
//! | `Put { inode, object, first, blocks }` | writes each block whose version is newer than the block's, and, for an object not confirmed, each block no client wrote since the fault; bases them | `Ok` |
//! | `Confirm { inode, object, versions }` | two versions for each block: the one it must reach, and the newest the metadata server had seen reported. `Stale` if a block is below the first, or refused a write newer than it and than the second; otherwise the object is confirmed | `Ok` |
//!
//! A `Put` writes the blocks it changes in one disk write for each run of
//! consecutive blocks; the reply is ready when the last write is done. A
//! `Versions` costs no I/O: the server keeps the versions in memory
//! ([`Disk::versions`]).
//!
//! A `Put` block with a version and no bytes marks the block **lost**: no
//! copy holds its newest acknowledged version. A lost block reads as
//! `Error(Unavailable)`, a write of part of it fails so, `Get` gives it as
//! its version and no bytes, and a write that covers it whole replaces it.
//!
//! An object becomes **planned** when a `Versions` asks for it: only then
//! does a `Put` base its blocks, and a `Confirm` of an object never
//! planned is `Stale(0)`. So a rebuild that asked the server for its
//! versions before the server went down and came back again cannot
//! confirm it: the server missed the writes made while it was down.
//!
//! # Given and yours
//!
//! Given, marked GIVEN: the server's fields, what it keeps after a fault
//! (`Resync`), the two constructors, the raw `Get`, and the versions a
//! blank disk can vouch for (`held`). Yours: everything
//! that decides, the `Stale` check, when a write is taken or refused, when
//! a `Put` applies and bases a block, when a `Confirm` succeeds, and
//! [`Storage::current`].

use std::collections::{BTreeMap, BTreeSet};

use crate::crc::crc32;
use crate::disk::{BLOCK, BlockKey, Disk, Stored};
use crate::time::Time;
use crate::wire::{FsError, MAX_BODY, Msg};

// GIVEN: the server's fields.
/// A storage server.
#[derive(Clone, Debug)]
pub struct Storage {
    id: u16,
    /// Since the server came back from a fault; `None` if it never went
    /// down.
    resync: Option<Resync>,
}

// GIVEN
/// What a server back from a fault keeps in memory.
#[derive(Clone, Debug, Default)]
struct Resync {
    /// The disk was replaced: what it holds proves nothing.
    blank: bool,
    /// Objects a rebuild confirmed: served as usual.
    confirmed: BTreeSet<(u64, u16)>,
    /// Objects whose versions this server gave a rebuild: only their
    /// rebuild may base their blocks and confirm them.
    planned: BTreeSet<(u64, u16)>,
    /// Blocks of objects not confirmed that a `Put` brought to the newest
    /// version.
    based: BTreeSet<BlockKey>,
    /// Blocks of objects not confirmed that a client's write changed since
    /// the server came back: their bytes are not suspect.
    written: BTreeSet<BlockKey>,
    /// The newest version of a write refused, for each block not yet based.
    refused: BTreeMap<BlockKey, u64>,
}

// GIVEN
/// The blob of a block a rebuild found lost: no copy holds its newest
/// acknowledged version. Not a valid blob (the CRC of no bytes is 0): it
/// reads as `Unavailable`, and `Get` gives it as its version and no bytes.
const LOST: [u8; 4] = *b"lost";

/// A block's bytes, if its blob passes its CRC.
fn unseal(blob: &[u8]) -> Result<&[u8], FsError> {
    todo!()
}

// GIVEN
/// The bytes a block holds, read at `*at` (which moves on to when the
/// read is done): empty for a block never written.
fn old_block(disk: &mut Disk, key: BlockKey, at: &mut Time) -> Result<Vec<u8>, (FsError, Time)> {
    let (mut blobs, done) = disk.read(key.inode, key.object, key.block, 1, *at);
    *at = done;
    match blobs.pop().flatten() {
        Some((blob, _)) => Ok(unseal(&blob).map_err(|e| (e, done))?.to_vec()),
        None => Ok(Vec::new()),
    }
}

/// A block's bytes and their CRC.
fn seal(mut data: Vec<u8>) -> Vec<u8> {
    todo!()
}

// GIVEN
/// `bytes` put into `block` at `at`, the block grown with zeros to fit.
fn patch(block: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    if block.len() < at + bytes.len() {
        block.resize(at + bytes.len(), 0);
    }
    block[at..at + bytes.len()].copy_from_slice(bytes);
}

impl Storage {
    // GIVEN
    /// The server of target `id`, as the cluster starts: everything it
    /// keeps is on its disk, and current.
    pub fn new(id: u16) -> Storage {
        Storage { id, resync: None }
    }

    // GIVEN
    /// The server of target `id`, started again after a fault, on a disk
    /// that is `blank` if it was replaced.
    pub fn back(id: u16, blank: bool) -> Storage {
        Storage {
            id,
            resync: Some(Resync {
                blank,
                ..Resync::default()
            }),
        }
    }

    pub fn id(&self) -> u16 {
        todo!()
    }

    /// Whether an object is served: always, unless the server came back
    /// from a fault and no rebuild has confirmed it yet.
    pub fn current(&self, inode: u64, object: u16) -> bool {
        todo!()
    }

    /// The reply to one request arriving at `now`, and the time it is
    /// ready to be sent.
    pub fn handle(&mut self, msg: Msg, now: Time, disk: &mut Disk) -> (Msg, Time) {
        todo!()
    }

    // GIVEN
    /// The versions of an object from block 0; on a blank disk, for an
    /// object not confirmed, `u64::MAX` for a block it does not hold and
    /// one after the last, or none if it holds no block of it.
    fn held(&self, inode: u64, object: u16, disk: &Disk) -> Option<Vec<u64>> {
        let mut versions = disk.versions(inode, object);
        if self.unknown(inode, object, disk) {
            for v in versions.iter_mut().filter(|v| **v == 0) {
                *v = u64::MAX;
            }
            versions.push(u64::MAX);
        }
        (versions != [u64::MAX]).then_some(versions)
    }

    // GIVEN
    /// `Get`: the blocks as they are, each with its version (0 and no
    /// bytes for one never written), every one checked against its CRC;
    /// `Unavailable` if a blank disk does not hold one of them, for an
    /// object not confirmed: it cannot say the block was never written.
    fn get(
        &mut self,
        inode: u64,
        object: u16,
        first: u64,
        count: u64,
        now: Time,
        disk: &mut Disk,
    ) -> Result<(Msg, Time), (FsError, Time)> {
        if first
            .checked_add(count)
            .is_none_or(|end| end > u64::MAX / BLOCK)
            || count > u64::from(MAX_BODY) / (BLOCK + 12)
        {
            return Err((FsError::Invalid, now));
        }
        let key = |block| BlockKey {
            inode,
            object,
            block,
        };
        if self.unknown(inode, object, disk)
            && (first..first + count).any(|b| disk.version(key(b)) == 0)
        {
            return Err((FsError::Unavailable, now));
        }
        let (blobs, done) = disk.read(inode, object, first, count, now);
        let mut out = Vec::new();
        for blob in blobs {
            out.push(match blob {
                None => (0, Vec::new()),
                Some((blob, version)) if blob == LOST => (version, Vec::new()),
                Some((blob, version)) => (version, unseal(&blob).map_err(|e| (e, done))?.to_vec()),
            });
        }
        Ok((Msg::Got(out), done))
    }

    // GIVEN
    /// Whether the server can say nothing of an object: its disk was
    /// replaced and no rebuild has confirmed the object on it, in this
    /// server's life or before ([`Disk::vouches`]).
    fn unknown(&self, inode: u64, object: u16, disk: &Disk) -> bool {
        self.resync.as_ref().is_some_and(|rs| {
            rs.blank && !rs.confirmed.contains(&(inode, object)) && !disk.vouches(inode, object)
        })
    }
}

// GIVEN
/// Writes sealed blocks of an object, in one disk write for each run of
/// consecutive blocks; gives the time the last is done (`at` for none).
fn write_all(
    disk: &mut Disk,
    inode: u64,
    object: u16,
    blocks: Vec<(u64, Stored)>,
    at: Time,
) -> Time {
    let mut done = at;
    let mut run: Vec<Stored> = Vec::new();
    let mut start = 0;
    for (block, (bytes, version)) in blocks {
        if !run.is_empty() && start + run.len() as u64 != block {
            done = disk.write(inode, object, start, std::mem::take(&mut run), at);
        }
        if run.is_empty() {
            start = block;
        }
        run.push((bytes, version));
    }
    if !run.is_empty() {
        done = disk.write(inode, object, start, run, at);
    }
    done
}
