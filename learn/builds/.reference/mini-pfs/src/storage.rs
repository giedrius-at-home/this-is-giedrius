//! Milestone 4: a storage server, the keeper of one target's objects.
//!
//! It knows nothing of files, layouts or names: an object is an inode
//! number and an object number, and its bytes are kept on the server's
//! [`Disk`] in blocks of [`BLOCK`] bytes, block `b` holding the object's
//! bytes `b × BLOCK` to `(b + 1) × BLOCK`.
//!
//! # A block's blob
//!
//! The blob of a block is the block's bytes, up to and including the last
//! byte ever written in it (so between 1 and [`BLOCK`] bytes), followed
//! by the CRC-32 of those bytes, 4 bytes big-endian. A block never written
//! has no blob: it reads as zeros. Every blob read is checked against its
//! CRC before its bytes are used, and a block that fails is
//! [`FsError::Corrupt`]: a storage server never hands out bytes it cannot
//! vouch for.
//!
//! # Requests
//!
//! | request | what it does | reply |
//! |---------|--------------|-------|
//! | `Write { inode, object, offset, data }` | puts `data` at `offset` in the object | `Ok` |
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
//! - **Write.** The blocks the write covers are written in **one** disk
//!   write, consecutive blocks from the first. A block the write covers
//!   only in part is read first (one disk read for the first block, one
//!   for the last, if partly covered and not the same block), its new
//!   bytes put in, and written back whole: a read-modify-write. The reply
//!   is `Ok`, at the time the disk write is done, and not before: that is
//!   when the bytes are durable.
//! - **Read.** The blocks the range covers are read in one disk read; the
//!   reply is ready when it is done.
//! - **ObjectSize.** One [`Disk::last_block`]: block `b` with a blob of
//!   `n` bytes of data makes the object `b × BLOCK + n` long.
//!
//! A block that fails its CRC (on a read, or when a write reads it first)
//! makes the reply `Error(Corrupt)`, at the time that read is done. Any
//! message that is not one of these three is `Error(Invalid)`, at once.

use crate::crc::crc32;
use crate::disk::{BLOCK, Disk};
use crate::time::Time;
use crate::wire::{FsError, MAX_BODY, Msg};

/// A storage server.
#[derive(Clone, Debug)]
pub struct Storage {
    id: u16,
}

/// The end of a range, if the range is one a server can serve.
fn end_of(offset: u64, len: u64) -> Result<u64, FsError> {
    offset
        .checked_add(len)
        .filter(|&end| end <= u64::MAX - BLOCK)
        .ok_or(FsError::Invalid)
}

/// A block's bytes, if its blob passes its CRC.
fn unseal(blob: &[u8]) -> Result<&[u8], FsError> {
    if blob.len() < 4 {
        return Err(FsError::Corrupt);
    }
    let (data, crc) = blob.split_at(blob.len() - 4);
    if crc32(data).to_be_bytes() == crc {
        Ok(data)
    } else {
        Err(FsError::Corrupt)
    }
}

/// The bytes a block holds, read at `*at` (which moves on to when the
/// read is done): empty for a block never written.
fn old_block(
    disk: &mut Disk,
    inode: u64,
    object: u16,
    block: u64,
    at: &mut Time,
) -> Result<Vec<u8>, (FsError, Time)> {
    let (mut blobs, done) = disk.read(inode, object, block, 1, *at);
    *at = done;
    match blobs.pop().flatten() {
        Some(blob) => Ok(unseal(&blob).map_err(|e| (e, done))?.to_vec()),
        None => Ok(Vec::new()),
    }
}

/// A block's bytes and their CRC.
fn seal(mut data: Vec<u8>) -> Vec<u8> {
    let crc = crc32(&data);
    data.extend_from_slice(&crc.to_be_bytes());
    data
}

impl Storage {
    /// The server of target `id`, as it starts: everything it keeps is on
    /// its disk.
    pub fn new(id: u16) -> Storage {
        Storage { id }
    }

    pub fn id(&self) -> u16 {
        self.id
    }

    /// The reply to one request arriving at `now`, and the time it is
    /// ready to be sent.
    pub fn handle(&mut self, msg: Msg, now: Time, disk: &mut Disk) -> (Msg, Time) {
        let answer = match msg {
            Msg::Write {
                inode,
                object,
                offset,
                data,
            } => self.write(inode, object, offset, &data, now, disk),
            Msg::Read {
                inode,
                object,
                offset,
                len,
            } => self.read(inode, object, offset, u64::from(len), now, disk),
            Msg::ObjectSize { inode, object } => {
                let (last, done) = disk.last_block(inode, object, now);
                match last {
                    None => Ok((Msg::Size(0), done)),
                    Some((block, blob)) if blob.len() >= 4 => {
                        Ok((Msg::Size(block * BLOCK + blob.len() as u64 - 4), done))
                    }
                    Some(_) => Err((FsError::Corrupt, done)),
                }
            }
            _ => Err((FsError::Invalid, now)),
        };
        match answer {
            Ok(reply) => reply,
            Err((e, at)) => (Msg::Error(e), at),
        }
    }

    fn write(
        &mut self,
        inode: u64,
        object: u16,
        offset: u64,
        data: &[u8],
        now: Time,
        disk: &mut Disk,
    ) -> Result<(Msg, Time), (FsError, Time)> {
        let end = end_of(offset, data.len() as u64).map_err(|e| (e, now))?;
        if data.is_empty() {
            return Ok((Msg::Ok, now));
        }
        let first = offset / BLOCK;
        let last = (end - 1) / BLOCK;
        let partial = |b: u64| b * BLOCK < offset || (b + 1) * BLOCK > end;
        let mut at = now;
        // The old bytes of the blocks covered only in part.
        let mut old_first = Vec::new();
        let mut old_last = Vec::new();
        if partial(first) {
            old_first = old_block(disk, inode, object, first, &mut at)?;
        }
        if last != first && partial(last) {
            old_last = old_block(disk, inode, object, last, &mut at)?;
        }
        let mut blobs = Vec::new();
        for block in first..=last {
            let start = block * BLOCK;
            let mut bytes = if block == first {
                std::mem::take(&mut old_first)
            } else if block == last {
                std::mem::take(&mut old_last)
            } else {
                Vec::new()
            };
            let from = offset.max(start);
            let to = end.min(start + BLOCK);
            let (lo, hi) = ((from - start) as usize, (to - start) as usize);
            if bytes.len() < hi {
                bytes.resize(hi, 0);
            }
            bytes[lo..hi].copy_from_slice(&data[(from - offset) as usize..(to - offset) as usize]);
            blobs.push(seal(bytes));
        }
        let done = disk.write(inode, object, first, blobs, at);
        Ok((Msg::Ok, done))
    }

    fn read(
        &mut self,
        inode: u64,
        object: u16,
        offset: u64,
        len: u64,
        now: Time,
        disk: &mut Disk,
    ) -> Result<(Msg, Time), (FsError, Time)> {
        let end = end_of(offset, len).map_err(|e| (e, now))?;
        if len > u64::from(MAX_BODY) {
            return Err((FsError::Invalid, now));
        }
        if len == 0 {
            return Ok((Msg::Data(Vec::new()), now));
        }
        let first = offset / BLOCK;
        let last = (end - 1) / BLOCK;
        let (blobs, done) = disk.read(inode, object, first, last - first + 1, now);
        let mut out = vec![0u8; len as usize];
        for (block, blob) in (first..).zip(blobs) {
            let Some(blob) = blob else { continue };
            let bytes = unseal(&blob).map_err(|e| (e, done))?;
            let start = block * BLOCK;
            let from = offset.max(start);
            let to = end.min(start + bytes.len() as u64);
            if from < to {
                out[(from - offset) as usize..(to - offset) as usize]
                    .copy_from_slice(&bytes[(from - start) as usize..(to - start) as usize]);
            }
        }
        Ok((Msg::Data(out), done))
    }
}
