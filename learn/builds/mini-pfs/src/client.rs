//! Milestones 4 to 6: the client, which turns a file operation into
//! requests to the servers.
//!
//! The client is a state machine. The driver gives it one [`Op`] at a time
//! with [`Client::start`]; the client answers with a [`Step`]: either the
//! operation is done, or a batch of requests to send. The driver sends the
//! whole batch at once, in parallel, and when every request has its reply
//! it calls [`Client::resume`] with the replies in the order of the
//! requests; the client answers with another `Step`, and so on until the
//! operation is done. A request to a target that is down, or goes down
//! before it answers, comes back as [`Reply::Unavailable`] (the driver
//! learns of failures from its management service, as BeeGFS's
//! management service watches its servers). Both calls are given the state
//! of every target, `targets[t]`, as the management service last said.
//!
//! The client never reads a clock and never waits: time passes in the
//! driver, between `start` and `resume`.
//!
//! # The rules of each operation
//!
//! **Namespace operations** (`Mkdir`, `Create`, `Open`, `Readdir`,
//! `Rename`, `Unlink`) are one request each to the metadata server, the
//! request of the same name (`Open` is `Lookup`), and one reply: a create
//! is one request, not a lookup and then a create. An `Error` reply is the
//! operation's error. `Create` and `Open` of a file **open** it: the
//! client keeps its layout and its size from then on, and `Write`, `Read`,
//! `Glimpse` and `Close` of a file not open are [`FsError::Invalid`].
//!
//! **Write** `{ inode, offset, data }`. Nothing to send for no data.
//! Otherwise the bytes are cut by the layout into pieces
//! ([`Layout::map`]) and every piece sent at once, one `Write` to each
//! copy of its object, with the piece's bytes in object order
//! ([`Layout::file_ranges`]). A copy whose target is
//! [`TargetState::Offline`] is not sent to; a copy that answers
//! `Unavailable` does not count. The write is done when every piece has
//! been written on at least one copy (on its one target, without
//! redundancy), and only then: if some piece is on none, the write fails
//! with [`FsError::Unavailable`], and if a server answers an error, the
//! write fails with that error. A write that succeeds raises the size the
//! client knows to `offset + data.len()` if that is larger.
//!
//! For an **erasure-coded** file a write must start on a row,
//! `offset % (S × k) == 0`, or it is [`FsError::Misaligned`]. Its bytes
//! are padded with zeros to whole rows; each row's k data units are
//! encoded into m parity units ([`crate::erasure::Code`]); and each of the
//! k + m shards gets one `Write` of its units of every row, at offset
//! `(offset / (S × k)) × S` in the shard. At most m shards may be skipped
//! or `Unavailable`, or the write fails with [`FsError::Unavailable`]. The
//! size the client knows is the unpadded end.
//!
//! **Read** `{ inode, offset, len }` gives the bytes from `offset`, at
//! most `len` of them and none past the size the client knows: a read
//! that reaches the end of the file is short, and one at or past it is
//! empty (and sends nothing). Holes read as zeros. Every piece is read at
//! once from one copy of its object whose target is
//! [`TargetState::Online`] (not `Syncing`: its copy may be stale),
//! the first such in [`Layout::copies`] order; a piece whose read fails
//! (`Unavailable` or `Error`) is asked of its next online copy in the next
//! batch. With no copy left the read fails with the last error
//! ([`FsError::Unavailable`] if none answered).
//!
//! For an **erasure-coded** file the pieces are read from the data shards
//! as above. If any of them cannot be read, the read becomes a
//! **degraded** read of the rows the range touches: the same range of
//! shard offsets is read from k shards, the first k online ones in shard
//! order that have not failed in this read, more in the next batch for any
//! that fail, and the data is decoded from the first k that answer.
//! [`FsError::Unavailable`] if fewer than k can be read
//! ([`FsError::Corrupt`] if one of the failures was a corrupt block).
//!
//! **Glimpse** `{ inode }` asks an online copy of every data object for
//! its size (`ObjectSize`), all at once, and gives the file's size from
//! them ([`Layout::size_from_objects`]): the size as the storage servers
//! see it, before any close. For an erasure-coded file that is rounded up
//! to whole rows. Any failure fails the glimpse.
//!
//! **Close** `{ inode }` sends the size the client knows to the metadata
//! server (`SetSize`) and forgets the file.
//!
//! **Rebuild** `{ target }` puts back on `target` everything it should
//! hold. It asks the metadata server for the files with an object on it
//! (`FilesOn`), then takes them one at a time, in that order, and within
//! a file each of the target's objects, in stripe units: for unit `u` of an
//! object of length L (see [`Layout::object_len`], from the size the
//! metadata server knows), the bytes `u × S` to `min(L, (u + 1) × S)`:
//!
//! - **mirror**: read the unit from the other copy, if it is online, and
//!   write it to `target`;
//! - **erasure code**: read the same range from k other shards, the
//!   first k online ones in shard order (more for any that fail, as in a
//!   degraded read), decode, compute the lost unit (a data unit, or a
//!   parity unit by encoding the decoded data) and write it to `target`.
//!   So a rebuild reads exactly k units for every unit it writes when
//!   nothing else fails.
//!
//! A file without redundancy, or whose unit cannot be read, is **lost**:
//! counted in [`Rebuilt::lost`], and the rebuild goes on to the next file.
//! A write to `target` that fails fails the rebuild. The answer is
//! [`Answer::Rebuilt`]. The driver runs a rebuild by itself when a target
//! comes back (milestone 5): that is the resync.

use std::collections::BTreeMap;

use crate::erasure::Code;
use crate::layout::{Layout, LayoutSpec, Piece, Redundancy};
use crate::namespace::{Attr, Kind};
use crate::network::Addr;
use crate::wire::{FsError, Msg};

/// A target, as the management service sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetState {
    /// Up and current: read from it and write to it.
    Online,
    /// Down: send it nothing.
    Offline,
    /// Back, being brought up to date by a rebuild: write to it, but do
    /// not read from it.
    Syncing,
}

/// A file operation, as an application asks for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Mkdir(String),
    Create(String, LayoutSpec),
    /// Also `stat`: the answer is the file's or directory's [`Attr`].
    Open(String),
    Readdir(String),
    Rename(String, String),
    Unlink(String),
    Write {
        inode: u64,
        offset: u64,
        data: Vec<u8>,
    },
    Read {
        inode: u64,
        offset: u64,
        len: u64,
    },
    Glimpse {
        inode: u64,
    },
    Close {
        inode: u64,
    },
    Rebuild {
        target: u16,
    },
}

impl Op {
    /// The operation's name, for logs and reports.
    pub fn name(&self) -> &'static str {
        match self {
            Op::Mkdir(_) => "mkdir",
            Op::Create(..) => "create",
            Op::Open(_) => "open",
            Op::Readdir(_) => "readdir",
            Op::Rename(..) => "rename",
            Op::Unlink(_) => "unlink",
            Op::Write { .. } => "write",
            Op::Read { .. } => "read",
            Op::Glimpse { .. } => "glimpse",
            Op::Close { .. } => "close",
            Op::Rebuild { .. } => "rebuild",
        }
    }
}

/// What a rebuild did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rebuilt {
    /// Files whose every unit on the target was written.
    pub files: u64,
    /// Bytes written to the target.
    pub bytes: u64,
    /// Files that could not be rebuilt.
    pub lost: u64,
}

/// What an operation gives back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// `Rename`, `Unlink`, `Write`, `Close`.
    Done,
    /// `Mkdir`, `Create`, `Open`.
    Attr(Attr),
    /// `Readdir`.
    Names(Vec<String>),
    /// `Read`.
    Data(Vec<u8>),
    /// `Glimpse`.
    Size(u64),
    /// `Rebuild`.
    Rebuilt(Rebuilt),
}

/// One request of a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub to: Addr,
    pub msg: Msg,
}

/// The reply to one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Msg(Msg),
    /// The target was down, or went down before it answered.
    Unavailable,
}

/// What the client does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Send these requests, all at once, and resume with their replies. A
    /// batch is never empty.
    Send(Vec<Request>),
    /// The operation is over.
    Done(Result<Answer, FsError>),
}

/// A client.
#[derive(Clone, Debug)]
pub struct Client {
    // Your fields. It needs its id, the files it has open (each one's
    // layout and the size it knows), and the state of the operation in
    // progress between `start` and `resume`.
}

impl Client {
    pub fn new(id: u16) -> Client {
        todo!()
    }

    pub fn id(&self) -> u16 {
        todo!()
    }

    /// The size the client knows of an open file.
    pub fn known_size(&self, inode: u64) -> Option<u64> {
        todo!()
    }

    /// Starts an operation.
    ///
    /// # Panics
    ///
    /// If an operation is still going: the driver gives one at a time.
    pub fn start(&mut self, op: Op, targets: &[TargetState]) -> Step {
        todo!()
    }

    /// Goes on with the replies to the last batch, in the order of its
    /// requests.
    ///
    /// # Panics
    ///
    /// If no operation is going.
    pub fn resume(&mut self, replies: Vec<Reply>, targets: &[TargetState]) -> Step {
        todo!()
    }
}
