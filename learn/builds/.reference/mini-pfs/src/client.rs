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
//! namespace operations and `Close`, the numbering of versions, the
//! cutting of a write into groups and of a read into pieces,
//! `Gather`, which reads the same rows of the shards of an
//! erasure-coded file for a degraded read or a rebuild until each row can
//! be decoded, and the walk of a rebuild through its files and objects
//! (`RebuildState`, asking every copy for its versions, and the `Put` and
//! `Confirm` of what it copied). Yours: `Write`, `Read` and `Glimpse`,
//! each a function that starts it and one that takes its replies, the
//! state each keeps between them (the structures `WriteState` and
//! `ReadState`, whose fields you choose), a rebuild's copy of one unit
//! (`rebuild_unit` and `rebuild_shards`), and the decisions of milestones
//! 5 and 6: which copies a write goes to, what a rebuild makes of the
//! versions it gathered (`rebuild_plan`: which blocks are behind, which
//! copy holds the newest, and when the newest is out of reach), and which
//! version of a row a decode uses ([`row_version`]).
//!
//! # Versions
//!
//! Every write carries a **version**, [`version_of`]`(counter, id)`: the
//! client's counter in the high bits, its id in the low 16, so two
//! versions compare as the pair (counter, client id), and two clients
//! never give the same one. The client numbers each attempt of a write
//! with its counter plus one, and raises its counter past every version a
//! server sends it in `Stale`. A storage server refuses a write that is
//! not newer than what it holds, so the versions of one block only rise,
//! in the order the writes took effect, the same on every copy.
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
//! Otherwise the bytes are cut into groups (given: one for each piece of a
//! mirrored or striped file, [`Layout::map`]; one for all the shards of an
//! erasure-coded file, below) and every part of every group is sent at
//! once, one `Write` to each copy of its object whose target is not
//! [`TargetState::Offline`] (a `Syncing` copy too: a write it misses would
//! be missing from it once it is back), all with one new version. A copy
//! that answers `Unavailable` (or `Error(Unavailable)`: it cannot take it
//! yet) does not count; any other error fails the write with it.
//!
//! - If a copy answers `Stale`, the whole write is sent again with a new
//!   version, above the newest any copy sent back.
//! - A group is **taken** when `need` copies said `Ok`: one for a piece, k
//!   for the shards. With fewer copies up than that, nothing is sent and
//!   the write fails with [`FsError::Unavailable`]; for an erasure code it
//!   also fails so unless k of the shards' targets are `Online`.
//! - A group that not every copy took is **reported** to the metadata
//!   server, one `Witness` for each, all at once, with the blocks of its
//!   object the group covers (for the shards, object 0 and the blocks of
//!   one shard), its version, and whether the write is acknowledged: with
//!   every group taken, it is; otherwise it fails with
//!   [`FsError::Unavailable`] once the reports are answered. A `Stale` to
//!   the report of an acknowledged write sends the whole write again with
//!   a new version, above that one. A write that never sent anything
//!   reports nothing.
//!
//! A write that succeeds raises the size the client knows to `offset +
//! data.len()` if that is larger.
//!
//! For an **erasure-coded** file a write must start on a row,
//! `offset % (S × k) == 0`, or it is [`FsError::Misaligned`]. Its bytes
//! are padded with zeros to whole rows, so it also overwrites the rest of
//! its last row with zeros; each row's k data units are encoded into m
//! parity units ([`crate::erasure::Code`]); and each of the k + m shards
//! gets one `Write` of its units of every row, at offset
//! `(offset / (S × k)) × S` in the shard. The size the client knows is
//! the unpadded end.
//!
//! **Read** `{ inode, offset, len }` gives the bytes from `offset`, at
//! most `len` of them and none past the size the client knows: a read
//! that reaches the end of the file is short, and one at or past it is
//! empty (and sends nothing). Holes read as zeros. Every piece is read at
//! once from the first copy of its object, in [`Layout::copies`] order,
//! whose target is not `Offline`; a piece whose read fails (`Unavailable`
//! or `Error`: a server back from a fault answers `Error(Unavailable)` for
//! an object its rebuild has not confirmed) is asked of its next copy in
//! the next batch. With no copy left the read fails with the last error
//! ([`FsError::Unavailable`] if none answered).
//!
//! For an **erasure-coded** file the pieces are read from the data shards
//! as above. If any of them cannot be read, the read becomes a
//! **degraded** read of the rows the range touches: the same blocks of k
//! shards are read with `Get`, the first k in shard order whose targets
//! are not `Offline` and that have not failed in this read; if a row
//! cannot yet be decoded, every shard left is asked in the next batch.
//! Each row is decoded from the shards that hold its version,
//! [`row_version`]: [`FsError::Unavailable`] if a row has none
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
//! **Rebuild** `{ target }` brings `target` up to date: the resync of a
//! target that came back. It asks the metadata server for the files with
//! an object on it (`FilesOn`), then takes them one at a time, in that
//! order, and each object of the file on `target`, in object (or shard)
//! order; a file without redundancy is also counted in
//! [`Rebuilt::unprotected`]. For each object:
//!
//! 1. **Versions.** One batch: `Versions` to every copy of the object (for
//!    an erasure code, every shard, each of its own object) whose target
//!    is not `Offline`, `target` included, and `Witnessed` to the metadata
//!    server.
//! 2. **The plan** (`rebuild_plan`, yours): the version each block must
//!    reach, and the blocks to copy, or none at all if the newest version
//!    is out of reach. A copy that answered `Held(None)`, or did not
//!    answer, proves nothing.
//!    - **mirror, or no redundancy**: a block's newest version is the
//!      highest any copy that answered holds. It is out of reach if no
//!      copy answered, or if it is below the version the metadata server
//!      witnessed for the block. A block of `target` below it is copied.
//!    - **erasure code**: a row's version is [`row_version`] of the
//!      versions the shards hold (each shard's first block of the row);
//!      out of reach if there is none, or if it is below what the
//!      metadata server witnessed for any block of the row. A row whose
//!      shard on `target` is below it is rebuilt.
//! 3. **Copies**, a stripe unit (for an erasure code, a row) at a time,
//!    only those that hold a block to copy: for a mirror, a `Get` of the
//!    unit's blocks from the other copy and a `Put` of what it gives to
//!    `target`; for an erasure code, a `Gather` of the row's blocks from
//!    the other shards, decoded, the lost unit computed (a data unit, or a
//!    parity unit by encoding the decoded data) and `Put` with the row's
//!    version. So a rebuild reads exactly k units for every unit it
//!    writes when nothing else fails.
//! 4. **Confirm** to `target`, with the versions of step 2: from its `Ok`
//!    on, `target` serves the object.
//!
//! An object whose newest version is out of reach, whose copy cannot be
//! read, or whose `Confirm` is not `Ok`, stays unconfirmed: its file is
//! counted in [`Rebuilt::lost`], and the rebuild goes on. A file whose
//! every object on `target` was confirmed is counted in
//! [`Rebuilt::files`]. A `Put` to `target` that fails fails the rebuild.
//! The answer is [`Answer::Rebuilt`]. The driver runs a rebuild by itself
//! when a target comes back (milestone 5), and again for a target that
//! lost a file when another comes back.

use std::collections::BTreeMap;

use crate::disk::BLOCK;
use crate::erasure::Code;
use crate::layout::{Layout, LayoutSpec, Piece, Redundancy};
use crate::namespace::{Attr, Kind};
use crate::network::Addr;
use crate::wire::{FsError, Msg};

/// A target, as the management service sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetState {
    /// Up: read from it and write to it. After a fault its server serves
    /// only the objects its rebuild has confirmed.
    Online,
    /// Down: send it nothing.
    Offline,
    /// Back, its rebuild running: write to it; a read of it is answered
    /// only for an object the rebuild has confirmed.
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
    /// Files whose every object on the target was confirmed.
    pub files: u64,
    /// Bytes written to the target.
    pub bytes: u64,
    /// Files with an object left unconfirmed: its newest version was out
    /// of reach.
    pub lost: u64,
    /// Files without redundancy, which no rebuild can copy.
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

// GIVEN
/// A write's version: `counter` above, the client's id in the low 16 bits.
/// Versions compare as plain numbers, which is the pair (counter, client).
pub fn version_of(counter: u64, client: u16) -> u64 {
    (counter << 16) | u64::from(client)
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
    /// The counter of its versions: above every version it has seen.
    counter: u64,
    open: BTreeMap<u64, OpenFile>,
    pending: Option<Pending>,
}

// GIVEN: a group of a write's parts that must be taken together.
#[derive(Clone, Debug)]
struct Group {
    /// Each part: its object, where in the object, its bytes. A part goes
    /// to every copy of its object.
    parts: Vec<(u16, u64, Vec<u8>)>,
    /// The copies that must take it.
    need: usize,
    /// The blocks a report names: object, first block, count.
    blocks: (u16, u64, u64),
}

/// A write sent, waiting for its replies.
#[derive(Clone, Debug)]
struct WriteState {
    inode: u64,
    end: u64,
    layout: Layout,
    groups: Vec<Group>,
    /// The version of the last attempt sent, 0 before the first.
    version: u64,
    /// The group of each request.
    owner: Vec<usize>,
    /// Waiting for the reports: whether the write failed.
    reported: Option<bool>,
}

/// One piece of a read and the copies tried so far.
#[derive(Clone, Debug)]
struct PieceRead {
    piece: Piece,
    tried: usize,
    data: Option<Vec<u8>>,
    error: FsError,
}

/// A read in progress.
#[derive(Clone, Debug)]
struct ReadState {
    inode: u64,
    layout: Layout,
    offset: u64,
    out: Vec<u8>,
    pieces: Vec<PieceRead>,
    asked: Vec<usize>,
    degraded: Option<Gather>,
}

// GIVEN
#[derive(Clone, Debug)]
enum Fetch {
    /// Waiting for the list of files.
    List,
    /// Waiting for the versions of the object's copies and the witness.
    Versions,
    /// Reading a unit from the other copy of a mirror.
    Copy,
    /// Gathering the shards of an erasure code.
    Shards(Gather),
    /// Writing a unit to the target.
    Put,
    /// Confirming the object.
    Confirm,
}

// GIVEN
/// A rebuild in progress.
#[derive(Clone, Debug)]
struct RebuildState {
    target: u16,
    files: Vec<Attr>,
    file: usize,
    /// The objects of the file on the target still to do, the last first;
    /// `None` before the file is started.
    objects: Option<Vec<u16>>,
    object: u16,
    /// Whether an object of the file stayed unconfirmed.
    behind: bool,
    /// The copies asked for their versions: (target, object).
    holders: Vec<(u16, u16)>,
    /// The version each block of the object must reach.
    newest: Vec<u64>,
    /// The units to copy, as (first block, blocks), and the next one.
    units: Vec<(u64, u64)>,
    unit: usize,
    fetch: Fetch,
    report: Rebuilt,
}

// GIVEN
impl RebuildState {
    fn layout(&self) -> Layout {
        self.files[self.file]
            .layout
            .clone()
            .expect("a file has a layout")
    }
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

// GIVEN: the blocks `start` to `start + len` of an object cover.
fn blocks_of(start: u64, len: u64) -> (u64, u64) {
    let first = start / BLOCK;
    (first, (start + len).div_ceil(BLOCK) - first)
}

// GIVEN: a write cut into groups. An erasure-coded write must start on a
// row.
fn write_groups(layout: &Layout, offset: u64, data: &[u8]) -> Vec<Group> {
    let Some(code) = code_of(layout) else {
        return layout
            .map(offset, data.len() as u64)
            .iter()
            .map(|piece| {
                let bytes = gather_piece(layout, piece, offset, data);
                let (first, count) = blocks_of(piece.object_offset, piece.len);
                Group {
                    parts: vec![(piece.object, piece.object_offset, bytes)],
                    need: 1,
                    blocks: (piece.object, first, count),
                }
            })
            .collect();
    };
    let (k, s) = (code.k(), layout.stripe_size() as usize);
    let mut padded = data.to_vec();
    padded.resize(padded.len().div_ceil(k * s) * k * s, 0);
    let mut shards = vec![Vec::new(); k + code.m()];
    for r in padded.chunks(k * s) {
        let units: Vec<&[u8]> = r.chunks(s).collect();
        let parity = code.encode(&units);
        let row_units = units
            .iter()
            .copied()
            .chain(parity.iter().map(Vec::as_slice));
        for (shard, unit) in shards.iter_mut().zip(row_units) {
            shard.extend_from_slice(unit);
        }
    }
    let at = offset / layout.row() * layout.stripe_size();
    let (first, count) = blocks_of(at, shards[0].len() as u64);
    vec![Group {
        parts: (0..)
            .zip(shards)
            .map(|(shard, bytes)| (shard, at, bytes))
            .collect(),
        need: k,
        blocks: (0, first, count),
    }]
}

// YOURS: which shards a decode may use.
/// The version a row of an erasure-coded file is decoded at, from the
/// version each shard holds (`None` for one that did not answer): the
/// highest that at least `k` shards hold, or none.
fn row_version(held: &[Option<u64>], k: usize) -> Option<u64> {
    let mut versions: Vec<u64> = held.iter().flatten().copied().collect();
    versions.sort_unstable();
    versions.dedup();
    versions
        .into_iter()
        .rev()
        .find(|&v| held.iter().filter(|&&h| h == Some(v)).count() >= k)
}

// GIVEN: the same blocks of the k + m shards, gathered until every row can
// be decoded.
#[derive(Clone, Debug)]
struct Gather {
    inode: u64,
    k: usize,
    /// The blocks of each shard: `count` from `first`, `per_row` to a row.
    first: u64,
    count: u64,
    per_row: u64,
    tried: Vec<bool>,
    #[allow(clippy::type_complexity)]
    got: Vec<Option<Vec<(u64, Vec<u8>)>>>,
    asked: Vec<usize>,
    error: FsError,
}

// GIVEN
impl Gather {
    /// Bytes `start` to `start + len` (whole rows) of every shard but those
    /// `failed`.
    fn new(inode: u64, layout: &Layout, start: u64, len: u64, failed: &[usize]) -> Gather {
        let width = layout.targets.len();
        let mut tried = vec![false; width];
        for &s in failed {
            tried[s] = true;
        }
        Gather {
            inode,
            k: usize::from(layout.count()),
            first: start / BLOCK,
            count: len / BLOCK,
            per_row: layout.stripe_size() / BLOCK,
            tried,
            got: vec![None; width],
            asked: Vec::new(),
            error: FsError::Unavailable,
        }
    }

    /// The version each shard holds for row `r` of the range: `None` if it
    /// did not answer, or if its blocks of the row differ.
    fn held(&self, r: u64) -> Vec<Option<u64>> {
        let (from, to) = (
            (r * self.per_row) as usize,
            ((r + 1) * self.per_row) as usize,
        );
        self.got
            .iter()
            .map(|g| {
                let blocks = &g.as_ref()?[from..to];
                let v = blocks[0].0;
                blocks.iter().all(|b| b.0 == v).then_some(v)
            })
            .collect()
    }

    /// Whether every row can be decoded.
    fn enough(&self) -> bool {
        (0..self.count / self.per_row).all(|r| row_version(&self.held(r), self.k).is_some())
    }

    /// The next batch: the first k shards not yet tried whose targets are
    /// not offline, or, after that, every one left; or the error if there
    /// are too few.
    fn requests(
        &mut self,
        layout: &Layout,
        targets: &[TargetState],
    ) -> Result<Vec<Request>, FsError> {
        let answered = self.got.iter().filter(|g| g.is_some()).count();
        let want = if answered == 0 { self.k } else { usize::MAX };
        let chosen: Vec<usize> = (0..self.tried.len())
            .filter(|&s| {
                !self.tried[s] && state(targets, layout.targets[s]) != TargetState::Offline
            })
            .take(want)
            .collect();
        if chosen.is_empty() || answered + chosen.len() < self.k {
            return Err(self.error);
        }
        self.asked.clone_from(&chosen);
        Ok(chosen
            .into_iter()
            .map(|s| {
                self.tried[s] = true;
                send(
                    Addr::Storage(layout.targets[s]),
                    Msg::Get {
                        inode: self.inode,
                        object: s as u16,
                        first: self.first,
                        count: self.count as u32,
                    },
                )
            })
            .collect())
    }

    /// Takes the replies to the last batch.
    fn absorb(&mut self, replies: Vec<Reply>) {
        for (s, reply) in self.asked.iter().zip(replies) {
            match reply {
                Reply::Msg(Msg::Got(blocks)) if blocks.len() as u64 == self.count => {
                    self.got[*s] = Some(blocks)
                }
                other => {
                    if reply_error(&other) == FsError::Corrupt {
                        self.error = FsError::Corrupt;
                    }
                }
            }
        }
    }

    /// The k data shards' bytes of the range, each row decoded from the
    /// shards that hold its version; and each row's version.
    fn decode(&self, code: &Code) -> Result<(Vec<Vec<u8>>, Vec<u64>), FsError> {
        let mut data = vec![Vec::new(); self.k];
        let mut versions = Vec::new();
        for r in 0..self.count / self.per_row {
            let held = self.held(r);
            let v = row_version(&held, self.k).ok_or(self.error)?;
            let units: Vec<Option<Vec<u8>>> = (0..held.len())
                .map(|s| (held[s] == Some(v)).then(|| self.unit(s, r)))
                .collect();
            let refs: Vec<Option<&[u8]>> = units.iter().map(Option::as_deref).collect();
            for (out, unit) in data.iter_mut().zip(code.decode(&refs)?) {
                out.extend_from_slice(&unit);
            }
            versions.push(v);
        }
        Ok((data, versions))
    }

    /// Shard `s`'s bytes of row `r`, each block filled out with zeros.
    fn unit(&self, s: usize, r: u64) -> Vec<u8> {
        let blocks = self.got[s].as_ref().expect("a shard that answered");
        let mut out = Vec::new();
        for (_, bytes) in &blocks[(r * self.per_row) as usize..((r + 1) * self.per_row) as usize] {
            out.extend_from_slice(bytes);
            out.resize(
                out.len().div_ceil(BLOCK as usize).max(1) * BLOCK as usize,
                0,
            );
        }
        out.resize((self.per_row * BLOCK) as usize, 0);
        out
    }
}

impl Client {
    // GIVEN
    pub fn new(id: u16) -> Client {
        Client {
            id,
            counter: 0,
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
    /// A new version, above every one the client has given or seen.
    fn next_version(&mut self) -> u64 {
        self.counter += 1;
        version_of(self.counter, self.id)
    }

    // GIVEN
    /// A version a server sent: the client's next ones are above it.
    fn saw(&mut self, version: u64) {
        self.counter = self.counter.max(version >> 16);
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
            Op::Rebuild { target } => return self.rebuild(target),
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
            Pending::Write(st) => self.write_done(st, replies, targets),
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
        let Some(file) = self.open.get(&inode) else {
            return fail(FsError::Invalid);
        };
        if data.is_empty() {
            return Step::Done(Ok(Answer::Done));
        }
        let layout = file.layout.clone();
        if code_of(&layout).is_some() && !offset.is_multiple_of(layout.row()) {
            return fail(FsError::Misaligned);
        }
        let st = WriteState {
            inode,
            end: offset + data.len() as u64,
            groups: write_groups(&layout, offset, &data),
            layout,
            version: 0,
            owner: Vec::new(),
            reported: None,
        };
        self.write_send(st, targets)
    }

    /// Sends every part of a write with a new version.
    fn write_send(&mut self, mut st: WriteState, targets: &[TargetState]) -> Step {
        let version = self.next_version();
        let erasure = code_of(&st.layout).is_some();
        let mut requests = Vec::new();
        let mut owner = Vec::new();
        for (g, group) in st.groups.iter().enumerate() {
            let (mut up, mut online) = (0, 0);
            for (object, at, bytes) in &group.parts {
                for t in st.layout.copies(*object) {
                    match state(targets, t) {
                        TargetState::Offline => continue,
                        TargetState::Online => online += 1,
                        TargetState::Syncing => {}
                    }
                    up += 1;
                    let msg = Msg::Write {
                        inode: st.inode,
                        object: *object,
                        offset: *at,
                        version,
                        data: bytes.clone(),
                    };
                    requests.push(send(Addr::Storage(t), msg));
                    owner.push(g);
                }
            }
            if up < group.need || (erasure && online < group.need) {
                // An earlier attempt may have left its bytes on a copy.
                return if st.version == 0 {
                    fail(FsError::Unavailable)
                } else {
                    let all: Vec<usize> = (0..st.groups.len()).collect();
                    self.write_report(st, &all, true)
                };
            }
        }
        st.version = version;
        st.owner = owner;
        self.pending = Some(Pending::Write(st));
        Step::Send(requests)
    }

    /// Reports groups of a write to the metadata server.
    fn write_report(&mut self, mut st: WriteState, groups: &[usize], failed: bool) -> Step {
        let reports = groups
            .iter()
            .map(|&g| {
                let (object, first, count) = st.groups[g].blocks;
                let msg = Msg::Witness {
                    inode: st.inode,
                    object,
                    first,
                    count,
                    version: st.version,
                    acked: !failed,
                };
                send(Addr::Mds, msg)
            })
            .collect();
        st.reported = Some(failed);
        self.pending = Some(Pending::Write(st));
        Step::Send(reports)
    }

    /// Takes the replies to a `Write`, or to its reports.
    fn write_done(&mut self, st: WriteState, replies: Vec<Reply>, targets: &[TargetState]) -> Step {
        if let Some(failed) = st.reported {
            for reply in &replies {
                match reply {
                    Reply::Msg(Msg::Ok) => {}
                    Reply::Msg(Msg::Stale(v)) if !failed => {
                        self.saw(*v);
                        return self.write_send(st, targets);
                    }
                    Reply::Msg(Msg::Stale(_)) => {}
                    other => return fail(reply_error(other)),
                }
            }
            if failed {
                return fail(FsError::Unavailable);
            }
            if let Some(file) = self.open.get_mut(&st.inode) {
                file.size = file.size.max(st.end);
            }
            return Step::Done(Ok(Answer::Done));
        }
        let mut ok = vec![0; st.groups.len()];
        let mut stale = None;
        for (reply, &g) in replies.iter().zip(&st.owner) {
            match reply {
                Reply::Msg(Msg::Ok) => ok[g] += 1,
                Reply::Msg(Msg::Stale(v)) => stale = stale.max(Some(*v)),
                Reply::Unavailable | Reply::Msg(Msg::Error(FsError::Unavailable)) => {}
                other => return fail(reply_error(other)),
            }
        }
        if let Some(v) = stale {
            self.saw(v);
            return self.write_send(st, targets);
        }
        let failed = st.groups.iter().zip(&ok).any(|(group, &o)| o < group.need);
        let short: Vec<usize> = (0..st.groups.len())
            .filter(|&g| {
                let copies: usize = st.groups[g]
                    .parts
                    .iter()
                    .map(|(object, _, _)| st.layout.copies(*object).len())
                    .sum();
                ok[g] < copies
            })
            .collect();
        if !short.is_empty() {
            return self.write_report(st, &short, failed);
        }
        if let Some(file) = self.open.get_mut(&st.inode) {
            file.size = file.size.max(st.end);
        }
        Step::Done(Ok(Answer::Done))
    }

    /// Starts a `Read`.
    fn read(&mut self, inode: u64, offset: u64, len: u64, targets: &[TargetState]) -> Step {
        let Some(file) = self.open.get(&inode) else {
            return fail(FsError::Invalid);
        };
        let len = len.min(file.size.saturating_sub(offset));
        if len == 0 {
            return Step::Done(Ok(Answer::Data(Vec::new())));
        }
        let layout = file.layout.clone();
        let pieces = layout
            .map(offset, len)
            .into_iter()
            .map(|piece| PieceRead {
                piece,
                tried: 0,
                data: None,
                error: FsError::Unavailable,
            })
            .collect();
        let st = ReadState {
            inode,
            layout,
            offset,
            out: vec![0; len as usize],
            pieces,
            asked: Vec::new(),
            degraded: None,
        };
        self.read_more(st, Vec::new(), targets)
    }

    /// Takes the replies to the last batch of a `Read` and sends the next,
    /// or ends it.
    fn read_more(
        &mut self,
        mut st: ReadState,
        replies: Vec<Reply>,
        targets: &[TargetState],
    ) -> Step {
        if let Some(mut gather) = st.degraded.take() {
            gather.absorb(replies);
            return self.degraded_step(st, gather, targets);
        }
        for (&p, reply) in st.asked.iter().zip(replies) {
            let piece = &mut st.pieces[p];
            match reply {
                Reply::Msg(Msg::Data(d)) if d.len() as u64 == piece.piece.len => {
                    piece.data = Some(d)
                }
                other => piece.error = reply_error(&other),
            }
        }
        // Each piece still missing goes to its next copy that is up.
        let mut requests = Vec::new();
        st.asked.clear();
        let mut stuck = Vec::new();
        for (p, piece) in st.pieces.iter_mut().enumerate() {
            if piece.data.is_some() {
                continue;
            }
            let copies = st.layout.copies(piece.piece.object);
            let next = (piece.tried..copies.len())
                .find(|&i| state(targets, copies[i]) != TargetState::Offline);
            match next {
                Some(i) => {
                    piece.tried = i + 1;
                    st.asked.push(p);
                    requests.push(send(
                        Addr::Storage(copies[i]),
                        Msg::Read {
                            inode: st.inode,
                            object: piece.piece.object,
                            offset: piece.piece.object_offset,
                            len: piece.piece.len as u32,
                        },
                    ));
                }
                None => stuck.push(p),
            }
        }
        if let Some(&p) = stuck.first() {
            if code_of(&st.layout).is_none() {
                return fail(st.pieces[p].error);
            }
            // A data shard is out: read the rows from the shards.
            let s = st.layout.stripe_size();
            let row = st.layout.row();
            let first_row = st.offset / row;
            let last_row = (st.offset + st.out.len() as u64 - 1) / row;
            let failed: Vec<usize> = stuck
                .iter()
                .map(|&p| usize::from(st.pieces[p].piece.object))
                .collect();
            let mut gather = Gather::new(
                st.inode,
                &st.layout,
                first_row * s,
                (last_row - first_row + 1) * s,
                &failed,
            );
            if st.pieces.iter().any(|p| p.error == FsError::Corrupt) {
                gather.error = FsError::Corrupt;
            }
            return self.degraded_step(st, gather, targets);
        }
        if requests.is_empty() {
            for piece in &st.pieces {
                let bytes = piece.data.as_deref().expect("every piece is read");
                scatter_piece(&st.layout, &piece.piece, bytes, st.offset, &mut st.out);
            }
            return Step::Done(Ok(Answer::Data(st.out)));
        }
        self.pending = Some(Pending::Read(st));
        Step::Send(requests)
    }

    /// A degraded read: decodes once every row can be, or asks for more.
    fn degraded_step(
        &mut self,
        mut st: ReadState,
        mut gather: Gather,
        targets: &[TargetState],
    ) -> Step {
        if gather.enough() {
            let code = code_of(&st.layout).expect("a degraded read is of an erasure-coded file");
            let data = match gather.decode(&code) {
                Ok((data, _)) => data,
                Err(e) => return fail(e),
            };
            let start = gather.first * BLOCK;
            for piece in &st.pieces {
                let j = usize::from(piece.piece.object);
                let from = (piece.piece.object_offset - start) as usize;
                let bytes = &data[j][from..from + piece.piece.len as usize];
                scatter_piece(&st.layout, &piece.piece, bytes, st.offset, &mut st.out);
            }
            return Step::Done(Ok(Answer::Data(st.out)));
        }
        match gather.requests(&st.layout, targets) {
            Err(e) => fail(e),
            Ok(requests) => {
                st.degraded = Some(gather);
                self.pending = Some(Pending::Read(st));
                Step::Send(requests)
            }
        }
    }

    /// Starts a `Glimpse`.
    fn glimpse(&mut self, inode: u64, targets: &[TargetState]) -> Step {
        let Some(file) = self.open.get(&inode) else {
            return fail(FsError::Invalid);
        };
        let layout = file.layout.clone();
        let mut requests = Vec::new();
        for object in 0..layout.count() {
            let copies = layout.copies(object);
            let Some(&t) = copies
                .iter()
                .find(|&&t| state(targets, t) == TargetState::Online)
            else {
                return fail(FsError::Unavailable);
            };
            requests.push(send(Addr::Storage(t), Msg::ObjectSize { inode, object }));
        }
        self.pending = Some(Pending::Glimpse(layout));
        Step::Send(requests)
    }

    /// Takes the replies to a `Glimpse`.
    fn glimpse_done(&mut self, layout: &Layout, replies: Vec<Reply>) -> Step {
        let mut sizes = Vec::new();
        for reply in &replies {
            match reply {
                Reply::Msg(Msg::Size(s)) => sizes.push(*s),
                other => return fail(reply_error(other)),
            }
        }
        Step::Done(Ok(Answer::Size(layout.size_from_objects(&sizes))))
    }

    // GIVEN
    /// Starts a `Rebuild`.
    fn rebuild(&mut self, target: u16) -> Step {
        self.pending = Some(Pending::Rebuild(Box::new(RebuildState {
            target,
            files: Vec::new(),
            file: 0,
            objects: None,
            object: 0,
            behind: false,
            holders: Vec::new(),
            newest: Vec::new(),
            units: Vec::new(),
            unit: 0,
            fetch: Fetch::List,
            report: Rebuilt::default(),
        })));
        Step::Send(vec![send(Addr::Mds, Msg::FilesOn { target })])
    }

    // GIVEN
    /// Takes the replies to the last batch of a `Rebuild`.
    fn rebuild_more(
        &mut self,
        mut st: RebuildState,
        replies: Vec<Reply>,
        targets: &[TargetState],
    ) -> Step {
        match std::mem::replace(&mut st.fetch, Fetch::Put) {
            Fetch::List => match replies.first() {
                Some(Reply::Msg(Msg::Files(files))) => {
                    st.files.clone_from(files);
                    self.rebuild_next(st, targets)
                }
                other => fail(other.map_or(FsError::Invalid, reply_error)),
            },
            Fetch::Versions => {
                let mut held: Vec<Option<Vec<u64>>> = replies
                    .into_iter()
                    .map(|reply| match reply {
                        Reply::Msg(Msg::Held(v)) => v,
                        _ => None,
                    })
                    .collect();
                let witness = held.pop().flatten().unwrap_or_default();
                match rebuild_plan(&st, &held, &witness) {
                    Some((newest, units)) => {
                        st.newest = newest;
                        st.units = units;
                        st.unit = 0;
                        self.rebuild_unit(st, targets)
                    }
                    None => self.rebuild_behind(st, targets),
                }
            }
            Fetch::Copy => match replies.into_iter().next() {
                Some(Reply::Msg(Msg::Got(blocks)))
                    if blocks.len() as u64 == st.units[st.unit].1 =>
                {
                    self.rebuild_put(st, blocks)
                }
                _ => self.rebuild_behind(st, targets),
            },
            Fetch::Shards(mut gather) => {
                gather.absorb(replies);
                self.rebuild_shards(st, gather, targets)
            }
            Fetch::Put => match replies.first() {
                Some(Reply::Msg(Msg::Ok)) => {
                    st.unit += 1;
                    self.rebuild_unit(st, targets)
                }
                other => fail(other.map_or(FsError::Invalid, reply_error)),
            },
            Fetch::Confirm => {
                if replies.first() != Some(&Reply::Msg(Msg::Ok)) {
                    st.behind = true;
                }
                self.rebuild_next(st, targets)
            }
        }
    }

    // GIVEN
    /// Goes on to the next object to rebuild, of this file or the next,
    /// and asks its copies for their versions; or ends the rebuild.
    fn rebuild_next(&mut self, mut st: RebuildState, targets: &[TargetState]) -> Step {
        while st.file < st.files.len() {
            let inode = st.files[st.file].inode;
            let layout = st.layout();
            if st.objects.is_none() {
                let n = match layout.spec.redundancy {
                    Redundancy::None => {
                        st.report.unprotected += 1;
                        layout.count()
                    }
                    Redundancy::Mirror => layout.count(),
                    Redundancy::Erasure { .. } => layout.targets.len() as u16,
                };
                let on_target = (0..n).filter(|&j| layout.copies(j).contains(&st.target));
                st.objects = Some(on_target.rev().collect());
                st.behind = false;
            }
            let Some(object) = st.objects.as_mut().and_then(Vec::pop) else {
                if st.behind {
                    st.report.lost += 1;
                } else {
                    st.report.files += 1;
                }
                st.file += 1;
                st.objects = None;
                continue;
            };
            st.object = object;
            st.holders = if code_of(&layout).is_some() {
                (0..).zip(&layout.targets).map(|(s, &t)| (t, s)).collect()
            } else {
                layout
                    .copies(object)
                    .into_iter()
                    .map(|t| (t, object))
                    .collect()
            };
            st.holders
                .retain(|&(t, _)| state(targets, t) != TargetState::Offline);
            let mut requests: Vec<Request> = st
                .holders
                .iter()
                .map(|&(t, object)| send(Addr::Storage(t), Msg::Versions { inode, object }))
                .collect();
            let object = if code_of(&layout).is_some() {
                0
            } else {
                object
            };
            requests.push(send(Addr::Mds, Msg::Witnessed { inode, object }));
            st.fetch = Fetch::Versions;
            self.pending = Some(Pending::Rebuild(Box::new(st)));
            return Step::Send(requests);
        }
        Step::Done(Ok(Answer::Rebuilt(st.report)))
    }

    // GIVEN
    /// The current object stays unconfirmed: on to the next.
    fn rebuild_behind(&mut self, mut st: RebuildState, targets: &[TargetState]) -> Step {
        st.behind = true;
        self.rebuild_next(st, targets)
    }

    /// Asks for the blocks of the current unit, or confirms the object
    /// after the last.
    fn rebuild_unit(&mut self, mut st: RebuildState, targets: &[TargetState]) -> Step {
        let inode = st.files[st.file].inode;
        let Some(&(first, count)) = st.units.get(st.unit) else {
            let msg = Msg::Confirm {
                inode,
                object: st.object,
                versions: st.newest.clone(),
            };
            st.fetch = Fetch::Confirm;
            let to = Addr::Storage(st.target);
            self.pending = Some(Pending::Rebuild(Box::new(st)));
            return Step::Send(vec![send(to, msg)]);
        };
        let layout = st.layout();
        if code_of(&layout).is_some() {
            let failed = [usize::from(st.object)];
            let gather = Gather::new(inode, &layout, first * BLOCK, count * BLOCK, &failed);
            return self.rebuild_shards(st, gather, targets);
        }
        let Some(&(source, _)) = st.holders.iter().find(|&&(t, _)| t != st.target) else {
            return self.rebuild_behind(st, targets);
        };
        let msg = Msg::Get {
            inode,
            object: st.object,
            first,
            count: count as u32,
        };
        st.fetch = Fetch::Copy;
        self.pending = Some(Pending::Rebuild(Box::new(st)));
        Step::Send(vec![send(Addr::Storage(source), msg)])
    }

    /// Decodes the current row once every shard needed is in, or asks for
    /// more.
    fn rebuild_shards(
        &mut self,
        mut st: RebuildState,
        mut gather: Gather,
        targets: &[TargetState],
    ) -> Step {
        let layout = st.layout();
        if !gather.enough() {
            return match gather.requests(&layout, targets) {
                Ok(requests) => {
                    st.fetch = Fetch::Shards(gather);
                    self.pending = Some(Pending::Rebuild(Box::new(st)));
                    Step::Send(requests)
                }
                Err(_) => self.rebuild_behind(st, targets),
            };
        }
        let code = code_of(&layout).expect("an erasure-coded file");
        let Ok((data, versions)) = gather.decode(&code) else {
            return self.rebuild_behind(st, targets);
        };
        let s = usize::from(st.object);
        let bytes = if s < code.k() {
            data[s].clone()
        } else {
            let units: Vec<&[u8]> = data.iter().map(Vec::as_slice).collect();
            code.encode(&units).swap_remove(s - code.k())
        };
        let blocks = (0..)
            .zip(bytes.chunks(BLOCK as usize))
            .map(|(b, chunk)| (versions[(b / gather.per_row) as usize], chunk.to_vec()))
            .collect();
        self.rebuild_put(st, blocks)
    }

    // GIVEN
    /// Writes the current unit's blocks to the target.
    fn rebuild_put(&mut self, mut st: RebuildState, blocks: Vec<(u64, Vec<u8>)>) -> Step {
        st.report.bytes += blocks.iter().map(|(_, b)| b.len() as u64).sum::<u64>();
        let msg = Msg::Put {
            inode: st.files[st.file].inode,
            object: st.object,
            first: st.units[st.unit].0,
            blocks,
        };
        let to = Addr::Storage(st.target);
        st.fetch = Fetch::Put;
        self.pending = Some(Pending::Rebuild(Box::new(st)));
        Step::Send(vec![send(to, msg)])
    }
}

// YOURS: what a rebuild makes of the versions it gathered.
/// The plan for the current object, from `held`, what each holder
/// answered (`None`: nothing it can vouch for), and the versions the
/// metadata server witnessed: the version each block must reach, and the
/// units to copy as (first block, blocks); or `None` if the newest version
/// is out of reach.
#[allow(clippy::type_complexity)]
fn rebuild_plan(
    st: &RebuildState,
    held: &[Option<Vec<u64>>],
    witness: &[u64],
) -> Option<(Vec<u64>, Vec<(u64, u64)>)> {
    let layout = st.layout();
    let per_unit = layout.stripe_size() / BLOCK;
    let at = |v: &[u64], b: u64| v.get(b as usize).copied().unwrap_or(0);
    let blocks = held
        .iter()
        .flatten()
        .map(Vec::len)
        .chain([witness.len()])
        .max()
        .unwrap_or(0) as u64;
    let units = blocks.div_ceil(per_unit);
    let mine = st
        .holders
        .iter()
        .zip(held)
        .find(|((t, _), _)| *t == st.target)
        .and_then(|(_, h)| h.clone())
        .unwrap_or_default();
    let mut newest = vec![0; blocks as usize];
    let mut copy = Vec::new();
    if let Some(code) = code_of(&layout) {
        for r in 0..units {
            let b = r * per_unit;
            let shards: Vec<Option<u64>> =
                held.iter().map(|h| h.as_ref().map(|v| at(v, b))).collect();
            let v = row_version(&shards, code.k())?;
            if (b..(b + per_unit).min(blocks)).any(|b| at(witness, b) > v) {
                return None;
            }
            newest[b as usize..((b + per_unit).min(blocks)) as usize].fill(v);
            if at(&mine, b) < v {
                copy.push(r);
            }
        }
    } else {
        if held.iter().all(Option::is_none) {
            return None;
        }
        for b in 0..blocks {
            let v = held.iter().flatten().map(|h| at(h, b)).max().unwrap_or(0);
            if v < at(witness, b) {
                return None;
            }
            newest[b as usize] = v;
            if at(&mine, b) < v && copy.last() != Some(&(b / per_unit)) {
                copy.push(b / per_unit);
            }
        }
    }
    let units = copy
        .into_iter()
        .map(|u| (u * per_unit, per_unit.min(blocks - u * per_unit)))
        .collect();
    Some((newest, units))
}
