//! Milestone 7: the benchmark, IOR and mdtest in small.
//!
//! Both drive a [`Cluster`] from many clients at once and report each
//! **phase** in virtual seconds. A phase starts at the virtual time its
//! operations are submitted, all clients' at once, and ends when the last
//! of them finishes ([`crate::cluster::Finished`]); setup and cleanup
//! (creating directories, opening and closing files) happen between
//! phases and are not timed. Every operation of a phase must succeed, or
//! the benchmark stops with its error.
//!
//! # [`ior`]
//!
//! Clients 0 to `clients − 1` each write `block` bytes in transfers of
//! `transfer` bytes, then read them back, as IOR does with `-b` and `-t`.
//!
//! - **Files.** Setup: client 0 makes the directory `/ior`. With
//!   `file_per_process` (IOR's `-F`), client c creates `/ior/file.c`
//!   (`c` in decimal) with `spec`; otherwise client 0 creates
//!   `/ior/shared` with `spec` and every other client opens it.
//! - **Where.** Transfer i of client c is at file offset `base + offset +
//!   i × transfer`, where `base` is `c × block` in the shared file (one
//!   segment each, IOR's default of `-s 1`) and 0 in a file of its own,
//!   and `offset` is [`Ior::offset`], a shift of every transfer (a header
//!   before the data: misaligned to the stripe when it is not a multiple
//!   of it). Its bytes are [`pattern`]`(c, file offset, transfer)`.
//! - **Phase `write`.** Every client's writes, in order. Then each client
//!   closes its file (untimed), so that the metadata server knows the
//!   size.
//! - **Phase `read`.** Each client opens its file again (untimed) and
//!   reads its own transfers, in order, and checks every byte against the
//!   pattern: a difference is [`FsError::Corrupt`]. There is no client
//!   cache in this cluster, so reading one's own data back measures the
//!   servers, as IOR's `-C` (reading another rank's data) does on a real
//!   one. Then each closes it (untimed).
//!
//! The answer is the two phases, `write` then `read`, each with `ops` the
//! number of transfers and `bytes` the bytes moved. [`FsError::Invalid`]
//! for no client, more clients than the cluster has, a transfer of 0, or a
//! block that is not a whole number of transfers.
//!
//! # [`mdtest`]
//!
//! Clients 0 to `clients − 1` each create `files` empty files, then stat
//! them, then remove them, as mdtest does with `-n` and `-F`.
//!
//! - **Setup.** Client 0 makes `/mdtest`; unless `shared_dir`, each client
//!   c then makes `/mdtest/c` (mdtest's `-u`, a directory each).
//! - **Phases** `create` (each file `f.c.i`, `i` from 0, in the shared
//!   directory or the client's own, with stripe count 1 and the default
//!   stripe size, no redundancy), `stat` (an `Open` of each) and `remove`
//!   (an `Unlink` of each), each client in order of `i`.
//!
//! The answer is the three phases, each with `ops` = clients × files and
//! `bytes` 0. [`FsError::Invalid`] for no client or more than the cluster
//! has.
//!
//! Given, marked GIVEN: [`pattern`], and `timed` and `untimed`, which
//! submit a phase's operations, run the cluster and collect the results.
//! Yours: [`ior`] and [`mdtest`].

use crate::client::{Answer, Op};
use crate::cluster::{Cluster, OpId};
use crate::layout::{DEFAULT_STRIPE_SIZE, LayoutSpec};
use crate::time::Time;
use crate::wire::FsError;

/// An IOR run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ior {
    pub clients: u16,
    /// A file each (IOR's `-F`), or one shared file.
    pub file_per_process: bool,
    /// Bytes each client writes (IOR's `-b`).
    pub block: u64,
    /// Bytes of one write or read (IOR's `-t`).
    pub transfer: u64,
    /// A shift of every transfer, in bytes.
    pub offset: u64,
    /// The layout of the files.
    pub spec: LayoutSpec,
}

/// An mdtest run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mdtest {
    pub clients: u16,
    /// Files each client creates (mdtest's `-n`).
    pub files: u64,
    /// All in one directory, or a directory each.
    pub shared_dir: bool,
}

/// One timed phase.
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    pub name: &'static str,
    /// Operations in the phase.
    pub ops: u64,
    /// Bytes written or read.
    pub bytes: u64,
    pub started: Time,
    pub finished: Time,
}

impl Phase {
    /// Virtual seconds from start to finish.
    pub fn seconds(&self) -> f64 {
        (self.finished - self.started).as_secs_f64()
    }

    /// Bytes a virtual second.
    pub fn bandwidth(&self) -> f64 {
        self.bytes as f64 / self.seconds()
    }

    /// Operations a virtual second.
    pub fn rate(&self) -> f64 {
        self.ops as f64 / self.seconds()
    }
}

/// The bytes client `client` writes at a file offset: every byte depends
/// on both, so a byte in the wrong place is caught.
pub fn pattern(client: u16, offset: u64, len: u64) -> Vec<u8> {
    (offset..offset + len)
        .map(|o| {
            let x = (o ^ (u64::from(client) << 40)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            (x >> 56) as u8
        })
        .collect()
}

// GIVEN
/// Submits each client's operations at once, runs them all, and gives the
/// phase they make, or the first error.
fn timed(
    cluster: &mut Cluster,
    name: &'static str,
    work: Vec<(u16, Vec<Op>)>,
    bytes: u64,
) -> Result<(Phase, Vec<OpId>), FsError> {
    let started = cluster.now();
    let mut ids = Vec::new();
    for (client, ops) in work {
        for op in ops {
            ids.push(cluster.submit(client, op));
        }
    }
    cluster.run();
    let mut finished = started;
    for &id in &ids {
        let done = cluster
            .finished(id)
            .expect("the cluster ran every operation");
        if let Err(e) = &done.result {
            return Err(*e);
        }
        finished = finished.max(done.finished);
    }
    Ok((
        Phase {
            name,
            ops: ids.len() as u64,
            bytes,
            started,
            finished,
        },
        ids,
    ))
}

// GIVEN
/// Runs operations untimed; the first error stops it.
fn untimed(cluster: &mut Cluster, work: Vec<(u16, Op)>) -> Result<Vec<Answer>, FsError> {
    let ids: Vec<OpId> = work
        .into_iter()
        .map(|(c, op)| cluster.submit(c, op))
        .collect();
    cluster.run();
    ids.iter()
        .map(|&id| {
            cluster
                .finished(id)
                .expect("the cluster ran every operation")
                .result
                .clone()
        })
        .collect()
}

// GIVEN
fn inode_of(answer: &Answer) -> Result<u64, FsError> {
    match answer {
        Answer::Attr(attr) => Ok(attr.inode),
        _ => Err(FsError::Invalid),
    }
}

/// Runs IOR; gives the phases `write` and `read`.
pub fn ior(cluster: &mut Cluster, ior: &Ior) -> Result<Vec<Phase>, FsError> {
    let n = ior.clients;
    if n == 0
        || n > cluster.config().clients
        || ior.transfer == 0
        || !ior.block.is_multiple_of(ior.transfer)
    {
        return Err(FsError::Invalid);
    }
    untimed(cluster, vec![(0, Op::Mkdir("/ior".to_owned()))])?;
    let mut inodes = Vec::new();
    if ior.file_per_process {
        let work = (0..n)
            .map(|c| (c, Op::Create(format!("/ior/file.{c}"), ior.spec)))
            .collect();
        for answer in untimed(cluster, work)? {
            inodes.push(inode_of(&answer)?);
        }
    } else {
        let created = untimed(
            cluster,
            vec![(0, Op::Create("/ior/shared".to_owned(), ior.spec))],
        )?;
        let inode = inode_of(&created[0])?;
        untimed(
            cluster,
            (1..n)
                .map(|c| (c, Op::Open("/ior/shared".to_owned())))
                .collect(),
        )?;
        inodes = vec![inode; usize::from(n)];
    }
    let transfers = ior.block / ior.transfer;
    let place = |c: u16, i: u64| {
        let base = if ior.file_per_process {
            0
        } else {
            u64::from(c) * ior.block
        };
        base + ior.offset + i * ior.transfer
    };
    let total = u64::from(n) * ior.block;

    let writes = (0..n)
        .map(|c| {
            let ops = (0..transfers)
                .map(|i| Op::Write {
                    inode: inodes[usize::from(c)],
                    offset: place(c, i),
                    data: pattern(c, place(c, i), ior.transfer),
                })
                .collect();
            (c, ops)
        })
        .collect();
    let (write, _) = timed(cluster, "write", writes, total)?;
    let closes = (0..n)
        .map(|c| {
            (
                c,
                Op::Close {
                    inode: inodes[usize::from(c)],
                },
            )
        })
        .collect();
    untimed(cluster, closes)?;

    let path = |c: u16| {
        if ior.file_per_process {
            format!("/ior/file.{c}")
        } else {
            "/ior/shared".to_owned()
        }
    };
    untimed(cluster, (0..n).map(|c| (c, Op::Open(path(c)))).collect())?;
    let reads = (0..n)
        .map(|c| {
            let ops = (0..transfers)
                .map(|i| Op::Read {
                    inode: inodes[usize::from(c)],
                    offset: place(c, i),
                    len: ior.transfer,
                })
                .collect();
            (c, ops)
        })
        .collect();
    let (read, ids) = timed(cluster, "read", reads, total)?;
    for (k, id) in ids.iter().enumerate() {
        let c = (k as u64 / transfers) as u16;
        let i = k as u64 % transfers;
        let want = pattern(c, place(c, i), ior.transfer);
        match &cluster.finished(*id).expect("ran").result {
            Ok(Answer::Data(got)) if *got == want => {}
            _ => return Err(FsError::Corrupt),
        }
    }
    let closes = (0..n)
        .map(|c| {
            (
                c,
                Op::Close {
                    inode: inodes[usize::from(c)],
                },
            )
        })
        .collect();
    untimed(cluster, closes)?;
    Ok(vec![write, read])
}

/// Runs mdtest; gives the phases `create`, `stat` and `remove`.
pub fn mdtest(cluster: &mut Cluster, md: &Mdtest) -> Result<Vec<Phase>, FsError> {
    let n = md.clients;
    if n == 0 || n > cluster.config().clients {
        return Err(FsError::Invalid);
    }
    untimed(cluster, vec![(0, Op::Mkdir("/mdtest".to_owned()))])?;
    if !md.shared_dir {
        untimed(
            cluster,
            (0..n)
                .map(|c| (c, Op::Mkdir(format!("/mdtest/{c}"))))
                .collect(),
        )?;
    }
    let path = |c: u16, i: u64| {
        if md.shared_dir {
            format!("/mdtest/f.{c}.{i}")
        } else {
            format!("/mdtest/{c}/f.{c}.{i}")
        }
    };
    let each = |op: &dyn Fn(String) -> Op| -> Vec<(u16, Vec<Op>)> {
        (0..n)
            .map(|c| (c, (0..md.files).map(|i| op(path(c, i))).collect()))
            .collect()
    };
    let spec = LayoutSpec::striped(DEFAULT_STRIPE_SIZE, 1);
    let (create, _) = timed(cluster, "create", each(&|p| Op::Create(p, spec)), 0)?;
    let (stat, _) = timed(cluster, "stat", each(&Op::Open), 0)?;
    let (remove, _) = timed(cluster, "remove", each(&Op::Unlink), 0)?;
    Ok(vec![create, stat, remove])
}
