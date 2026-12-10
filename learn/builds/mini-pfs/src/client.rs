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
//! # What is given and what is yours
//!
//! Given, marked GIVEN: the client's fields and the operation in progress
//! ([`Client::start`] and [`Client::resume`] dispatch on it), the
//! namespace operations and `Close`, the helpers that cut a piece's bytes
//! out of a range and put them back, and `Gather`, which reads the same
//! range of k shards for a degraded read or a rebuild. Yours: `Write`,
//! `Read`, `Glimpse` and `Rebuild`, each a function that starts it and one
//! that takes its replies, and the state each keeps between them (the
//! structures `WriteState`, `ReadState` and `RebuildState`, whose fields
//! you choose).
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
//! [`TargetState::Offline`] or [`TargetState::NeedsResync`] is not sent
//! to; a copy that answers `Unavailable` does not count. The write is done
//! when every piece has been written on at least one copy (on its one
//! target, without redundancy), and only then: if some piece is on none,
//! the write fails with [`FsError::Unavailable`], and if a server answers
//! an error, the write fails with that error. A write that succeeds raises
//! the size the client knows to `offset + data.len()` if that is larger.
//!
//! For an **erasure-coded** file a write must start on a row,
//! `offset % (S × k) == 0`, or it is [`FsError::Misaligned`]. Its bytes
//! are padded with zeros to whole rows, so it also overwrites the rest of
//! its last row with zeros; each row's k data units are encoded into m
//! parity units ([`crate::erasure::Code`]); and each of the k + m shards
//! gets one `Write` of its units of every row, at offset
//! `(offset / (S × k)) × S` in the shard. At most m shards may be skipped
//! or `Unavailable`, or the write fails with [`FsError::Unavailable`]. The
//! size the client knows is the unpadded end.
//!
//! **Read** `{ inode, offset, len }` gives the bytes from `offset`, at
//! most `len` of them and none past the size the client knows: a read
//! that reaches the end of the file is short, and one at or past it is
//! empty (and sends nothing). Holes read as zeros. Every piece is read at
//! once from one copy of its object whose target is
//! [`TargetState::Online`] (not `Syncing` nor `NeedsResync`: its copy may
//! be stale), the first such in [`Layout::copies`] order; a piece whose
//! read fails (`Unavailable` or `Error`) is asked of its next online copy
//! in the next batch. With no copy left the read fails with the last error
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
//! **Rebuild** `{ target, older }` puts back on `target` everything it
//! should hold. It asks the metadata server for the files with an object
//! on it (`FilesOn`), then takes them one at a time, in that order:
//!
//! - A file **without redundancy** cannot be rebuilt: it is counted in
//!   [`Rebuilt::unprotected`], and its objects on `target` stay as the
//!   disk has them (gone, if the disk was replaced).
//! - Otherwise each object of the file on `target`, in object (or shard)
//!   order. First its **source**: for a mirror the other copy, if its
//!   target is [`TargetState::Online`]; for an erasure code the first
//!   online shard, in shard order, that is not on `target`. One
//!   `ObjectSize` of the source gives the object's length L: the length
//!   on the storage servers, which the metadata server does not know
//!   before a close (every shard of an erasure-coded file has the same
//!   length). Then, in stripe units, for unit `u` the bytes `u × S` to
//!   `min(L, (u + 1) × S)` of the object:
//!   - **mirror**: read the unit from the other copy, if it is still
//!     online, and write it to `target`;
//!   - **erasure code**: read the same range from k other shards, the
//!     first k online ones in shard order (more for any that fail, as in a
//!     degraded read), decode, compute the lost unit (a data unit, or a
//!     parity unit by encoding the decoded data) and write it to `target`.
//!     So a rebuild reads exactly k units for every unit it writes when
//!     nothing else fails.
//! - A mirrored object whose other copy is not online, but on a target in
//!   `older`, is **kept**: `target`'s own copy is the newest there is, and
//!   nothing is sent for it. The driver puts in `older` the targets whose
//!   copies are no newer than `target`'s (see [`crate::cluster`]).
//!
//! A file with an object that has no source, or a unit or a length that
//! cannot be read, is **lost**: counted in [`Rebuilt::lost`], and the
//! rebuild goes on to the next file. A file whose every object on `target`
//! was written or kept is counted in [`Rebuilt::files`]. A write to
//! `target` that fails fails the rebuild. The answer is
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
    /// Up, but its rebuild lost a file, so its copies may be stale: send it
    /// nothing, and never read from it or rebuild from it. Only a rebuild
    /// of it writes to it. BeeGFS's buddy mirrors call this consistency
    /// state "needs resync".
    NeedsResync,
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
        /// The targets whose copies are no newer than `target`'s own.
        older: Vec<u16>,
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
    /// Files whose every object on the target was written or kept.
    pub files: u64,
    /// Bytes written to the target.
    pub bytes: u64,
    /// Files with redundancy that could not be rebuilt.
    pub lost: u64,
    /// Files without redundancy, which no rebuild can bring back.
    pub unprotected: u64,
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

// GIVEN: a file the client has open.
#[derive(Clone, Debug)]
struct OpenFile {
    layout: Layout,
    size: u64,
}

// GIVEN: the operation in progress, between `start` and `resume`.
#[derive(Clone, Debug)]
enum Pending {
    Meta { open: bool },
    Close { inode: u64 },
    Write(WriteState),
    Read(ReadState),
    Glimpse(Layout),
    Rebuild(Box<RebuildState>),
}

// GIVEN: the client's fields.
/// A client.
#[derive(Clone, Debug)]
pub struct Client {
    id: u16,
    open: BTreeMap<u64, OpenFile>,
    pending: Option<Pending>,
}

/// A write sent, waiting for its replies.
#[derive(Clone, Debug)]
struct WriteState {
    // Your fields: what the replies need, to know which piece each
    // one is for and whether every piece is written.
}

/// A read in progress.
#[derive(Clone, Debug)]
struct ReadState {
    // Your fields: the pieces, which copy of each was tried, the bytes
    // so far, and a degraded read's `Gather` when there is one.
}

/// A rebuild in progress.
#[derive(Clone, Debug)]
struct RebuildState {
    // Your fields: the target and `older`, the files, where the
    // rebuild is in them (file, object, unit), what it waits for,
    // and the `Rebuilt` so far.
}

// GIVEN
fn state(targets: &[TargetState], t: u16) -> TargetState {
    targets
        .get(usize::from(t))
        .copied()
        .unwrap_or(TargetState::Offline)
}

// GIVEN
fn send(to: Addr, msg: Msg) -> Request {
    Request { to, msg }
}

// GIVEN
fn fail(e: FsError) -> Step {
    Step::Done(Err(e))
}

// GIVEN: the error a reply carries, if it is not the one hoped for.
fn reply_error(reply: &Reply) -> FsError {
    match reply {
        Reply::Msg(Msg::Error(e)) => *e,
        Reply::Unavailable => FsError::Unavailable,
        Reply::Msg(_) => FsError::Invalid,
    }
}

// GIVEN: a piece's bytes, in object order, from the file's bytes starting
// at `offset`.
fn gather_piece(layout: &Layout, piece: &Piece, offset: u64, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(piece.len as usize);
    for (at, n) in layout.file_ranges(piece) {
        let from = (at - offset) as usize;
        out.extend_from_slice(&data[from..from + n as usize]);
    }
    out
}

// GIVEN: the inverse, a piece's bytes put where they belong in `out`,
// which holds the file from `offset`.
fn scatter_piece(layout: &Layout, piece: &Piece, bytes: &[u8], offset: u64, out: &mut [u8]) {
    let mut at = 0;
    for (file_at, n) in layout.file_ranges(piece) {
        let to = (file_at - offset) as usize;
        out[to..to + n as usize].copy_from_slice(&bytes[at..at + n as usize]);
        at += n as usize;
    }
}

// GIVEN
fn code_of(layout: &Layout) -> Option<Code> {
    match layout.spec.redundancy {
        Redundancy::Erasure { k, m } => Some(Code::new(usize::from(k), usize::from(m))),
        _ => None,
    }
}

// GIVEN: the same range of k + m shards, gathered until k have answered.
#[derive(Clone, Debug)]
struct Gather {
    inode: u64,
    k: usize,
    start: u64,
    len: u64,
    tried: Vec<bool>,
    got: Vec<Option<Vec<u8>>>,
    asked: Vec<usize>,
    error: FsError,
}

// GIVEN
impl Gather {
    /// Bytes `start` to `start + len` of every shard but those `failed`.
    fn new(inode: u64, layout: &Layout, start: u64, len: u64, failed: &[usize]) -> Gather {
        let width = layout.targets.len();
        let mut tried = vec![false; width];
        for &s in failed {
            tried[s] = true;
        }
        Gather {
            inode,
            k: usize::from(layout.count()),
            start,
            len,
            tried,
            got: vec![None; width],
            asked: Vec::new(),
            error: FsError::Unavailable,
        }
    }

    /// Whether k shards have answered.
    fn enough(&self) -> bool {
        self.got.iter().filter(|g| g.is_some()).count() >= self.k
    }

    /// The next batch: as many untried online shards as are still needed,
    /// or the error if there are not enough.
    fn requests(
        &mut self,
        layout: &Layout,
        targets: &[TargetState],
    ) -> Result<Vec<Request>, FsError> {
        let need = self.k - self.got.iter().filter(|g| g.is_some()).count();
        let chosen: Vec<usize> = (0..self.tried.len())
            .filter(|&s| !self.tried[s] && state(targets, layout.targets[s]) == TargetState::Online)
            .take(need)
            .collect();
        if chosen.len() < need {
            return Err(self.error);
        }
        self.asked.clone_from(&chosen);
        Ok(chosen
            .into_iter()
            .map(|s| {
                self.tried[s] = true;
                send(
                    Addr::Storage(layout.targets[s]),
                    Msg::Read {
                        inode: self.inode,
                        object: s as u16,
                        offset: self.start,
                        len: self.len as u32,
                    },
                )
            })
            .collect())
    }

    /// Takes the replies to the last batch.
    fn absorb(&mut self, replies: Vec<Reply>) {
        for (s, reply) in self.asked.iter().zip(replies) {
            match reply {
                Reply::Msg(Msg::Data(d)) if d.len() as u64 == self.len => self.got[*s] = Some(d),
                other => {
                    if reply_error(&other) == FsError::Corrupt {
                        self.error = FsError::Corrupt;
                    }
                }
            }
        }
    }

    /// The k data shards' bytes of the range.
    fn decode(&self, code: &Code) -> Result<Vec<Vec<u8>>, FsError> {
        let units: Vec<Option<&[u8]>> = self.got.iter().map(|g| g.as_deref()).collect();
        code.decode(&units)
    }
}

impl Client {
    // GIVEN
    pub fn new(id: u16) -> Client {
        Client {
            id,
            open: BTreeMap::new(),
            pending: None,
        }
    }

    // GIVEN
    pub fn id(&self) -> u16 {
        self.id
    }

    // GIVEN
    /// The size the client knows of an open file.
    pub fn known_size(&self, inode: u64) -> Option<u64> {
        self.open.get(&inode).map(|f| f.size)
    }

    // GIVEN
    /// Starts an operation.
    ///
    /// # Panics
    ///
    /// If an operation is still going: the driver gives one at a time.
    pub fn start(&mut self, op: Op, targets: &[TargetState]) -> Step {
        assert!(self.pending.is_none(), "one operation at a time");
        let (msg, open) = match op {
            Op::Mkdir(path) => (Msg::Mkdir { path }, false),
            Op::Create(path, spec) => (Msg::Create { path, spec }, true),
            Op::Open(path) => (Msg::Lookup { path }, true),
            Op::Readdir(path) => (Msg::Readdir { path }, false),
            Op::Rename(from, to) => (Msg::Rename { from, to }, false),
            Op::Unlink(path) => (Msg::Unlink { path }, false),
            Op::Close { inode } => {
                let Some(file) = self.open.get(&inode) else {
                    return fail(FsError::Invalid);
                };
                let size = file.size;
                self.pending = Some(Pending::Close { inode });
                return Step::Send(vec![send(Addr::Mds, Msg::SetSize { inode, size })]);
            }
            Op::Write {
                inode,
                offset,
                data,
            } => return self.write(inode, offset, data, targets),
            Op::Read { inode, offset, len } => return self.read(inode, offset, len, targets),
            Op::Glimpse { inode } => return self.glimpse(inode, targets),
            Op::Rebuild { target, older } => return self.rebuild(target, older),
        };
        self.pending = Some(Pending::Meta { open });
        Step::Send(vec![send(Addr::Mds, msg)])
    }

    // GIVEN
    /// Goes on with the replies to the last batch, in the order of its
    /// requests.
    ///
    /// # Panics
    ///
    /// If no operation is going.
    pub fn resume(&mut self, replies: Vec<Reply>, targets: &[TargetState]) -> Step {
        match self.pending.take().expect("resume follows a batch") {
            Pending::Meta { open } => self.meta_done(replies, open),
            Pending::Close { inode } => match replies.first() {
                Some(Reply::Msg(Msg::Ok)) => {
                    self.open.remove(&inode);
                    Step::Done(Ok(Answer::Done))
                }
                other => fail(other.map_or(FsError::Invalid, reply_error)),
            },
            Pending::Write(st) => self.write_done(st, replies),
            Pending::Read(st) => self.read_more(st, replies, targets),
            Pending::Glimpse(layout) => self.glimpse_done(&layout, replies),
            Pending::Rebuild(st) => self.rebuild_more(*st, replies, targets),
        }
    }

    // GIVEN
    fn meta_done(&mut self, replies: Vec<Reply>, open: bool) -> Step {
        let Some(reply) = replies.into_iter().next() else {
            return fail(FsError::Invalid);
        };
        match reply {
            Reply::Msg(Msg::Attr(attr)) => {
                if open
                    && attr.kind == Kind::File
                    && let Some(layout) = &attr.layout
                {
                    self.open.insert(
                        attr.inode,
                        OpenFile {
                            layout: layout.clone(),
                            size: attr.size,
                        },
                    );
                }
                Step::Done(Ok(Answer::Attr(attr)))
            }
            Reply::Msg(Msg::Names(names)) => Step::Done(Ok(Answer::Names(names))),
            Reply::Msg(Msg::Ok) => Step::Done(Ok(Answer::Done)),
            other => fail(reply_error(&other)),
        }
    }

    /// Starts a `Write`.
    fn write(&mut self, inode: u64, offset: u64, data: Vec<u8>, targets: &[TargetState]) -> Step {
        todo!()
    }

    /// Takes the replies to a `Write`.
    fn write_done(&mut self, st: WriteState, replies: Vec<Reply>) -> Step {
        todo!()
    }

    /// Starts a `Read`.
    fn read(&mut self, inode: u64, offset: u64, len: u64, targets: &[TargetState]) -> Step {
        todo!()
    }

    /// Takes the replies to the last batch of a `Read` and sends the next,
    /// or ends it.
    fn read_more(
        &mut self,
        mut st: ReadState,
        replies: Vec<Reply>,
        targets: &[TargetState],
    ) -> Step {
        todo!()
    }

    /// Starts a `Glimpse`.
    fn glimpse(&mut self, inode: u64, targets: &[TargetState]) -> Step {
        todo!()
    }

    /// Takes the replies to a `Glimpse`.
    fn glimpse_done(&mut self, layout: &Layout, replies: Vec<Reply>) -> Step {
        todo!()
    }

    /// Starts a `Rebuild`.
    fn rebuild(&mut self, target: u16, older: Vec<u16>) -> Step {
        todo!()
    }

    /// Takes the replies to the last batch of a `Rebuild`.
    fn rebuild_more(
        &mut self,
        mut st: RebuildState,
        replies: Vec<Reply>,
        targets: &[TargetState],
    ) -> Step {
        todo!()
    }
}
