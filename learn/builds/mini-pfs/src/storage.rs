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
    // Your fields: the target's number. Everything a storage server keeps
    // is on its disk.
}

impl Storage {
    /// The server of target `id`, as it starts: everything it keeps is on
    /// its disk.
    pub fn new(id: u16) -> Storage {
        todo!()
    }

    pub fn id(&self) -> u16 {
        todo!()
    }

    /// The reply to one request arriving at `now`, and the time it is
    /// ready to be sent.
    pub fn handle(&mut self, msg: Msg, now: Time, disk: &mut Disk) -> (Msg, Time) {
        todo!()
    }
}
