//! What the milestones' tests share. Each test file uses part of it.
#![allow(dead_code)]

use mini_pfs::{
    Answer, Attr, BLOCK, BlockKey, Cluster, ClusterConfig, FsError, LayoutSpec, Op, Rng,
    TargetState, crc32,
};

pub const KIB: u64 = 1 << 10;
pub const MIB: u64 = 1 << 20;

/// `n` bytes from a seeded generator: data whose every byte counts.
pub fn data(n: u64, seed: u64) -> Vec<u8> {
    Rng::new(seed).bytes(n as usize)
}

/// A cluster of `targets` targets and `clients` clients, the rest as
/// `cluster.rs` gives it.
pub fn cluster(targets: u16, clients: u16) -> Cluster {
    Cluster::new(ClusterConfig {
        targets,
        clients,
        ..ClusterConfig::default()
    })
}

/// The attributes an operation answered, or a panic saying what came.
pub fn attr(answer: Result<Answer, FsError>, what: &str) -> Attr {
    match answer {
        Ok(Answer::Attr(attr)) => attr,
        other => panic!("{what}: expected Ok(Attr), got {other:?}"),
    }
}

/// Creates a file from client `client` and gives its attributes.
pub fn create(cluster: &mut Cluster, client: u16, path: &str, spec: LayoutSpec) -> Attr {
    attr(
        cluster.call(client, Op::Create(path.to_owned(), spec)),
        &format!("create {path}"),
    )
}

/// Opens a file from client `client` and gives its attributes.
pub fn open(cluster: &mut Cluster, client: u16, path: &str) -> Attr {
    attr(
        cluster.call(client, Op::Open(path.to_owned())),
        &format!("open {path}"),
    )
}

pub fn write(cluster: &mut Cluster, client: u16, inode: u64, offset: u64, bytes: &[u8]) {
    let result = cluster.call(
        client,
        Op::Write {
            inode,
            offset,
            data: bytes.to_vec(),
        },
    );
    assert_eq!(
        result,
        Ok(Answer::Done),
        "a write of {} bytes at {offset}",
        bytes.len()
    );
}

pub fn read(
    cluster: &mut Cluster,
    client: u16,
    inode: u64,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, FsError> {
    match cluster.call(client, Op::Read { inode, offset, len })? {
        Answer::Data(bytes) => Ok(bytes),
        other => panic!("a read answered {other:?}, not Data"),
    }
}

pub fn close(cluster: &mut Cluster, client: u16, inode: u64) {
    assert_eq!(
        cluster.call(client, Op::Close { inode }),
        Ok(Answer::Done),
        "close"
    );
}

/// The bytes of an object as its blocks hold them on a target's disk, now
/// and durably, from block 0 to the last; `None` where a block is absent
/// or not durable. Each blob is checked to be the block's bytes and their
/// CRC-32, big-endian.
pub fn durable_object(
    cluster: &Cluster,
    target: u16,
    inode: u64,
    object: u16,
    len: u64,
) -> Vec<Option<Vec<u8>>> {
    let now = cluster.now();
    (0..len.div_ceil(BLOCK))
        .map(|block| {
            let key = BlockKey {
                inode,
                object,
                block,
            };
            cluster.disk(target).durable(key, now).map(|blob| {
                assert!(
                    blob.len() >= 4,
                    "block {key:?}: a blob of {} bytes",
                    blob.len()
                );
                let (bytes, crc) = blob.split_at(blob.len() - 4);
                assert_eq!(
                    crc,
                    crc32(bytes).to_be_bytes(),
                    "block {key:?} does not end in the CRC-32 of its bytes"
                );
                bytes.to_vec()
            })
        })
        .collect()
}

/// Asserts that a target holds, durably, `want` as the bytes of an object.
pub fn assert_holds(cluster: &Cluster, target: u16, inode: u64, object: u16, want: &[u8]) {
    let blocks = durable_object(cluster, target, inode, object, want.len() as u64);
    for (b, (block, expected)) in blocks.iter().zip(want.chunks(BLOCK as usize)).enumerate() {
        match block {
            None => panic!(
                "at {}: target {target} has no durable block {b} of object {object} of inode {inode}",
                cluster.now()
            ),
            Some(bytes) => assert!(
                bytes.as_slice() == expected,
                "target {target}, inode {inode}, object {object}, block {b}: the bytes differ"
            ),
        }
    }
}

// ---- Faults, and what a read may give (milestones 5 and 6) ---------------

/// A cluster for the fault tests: `targets` targets, two clients, and a
/// limit of two million events, so that an operation that never ends
/// fails the test.
pub fn fault_cluster(targets: u16) -> Cluster {
    Cluster::new(ClusterConfig {
        targets,
        clients: 2,
        max_events: 2_000_000,
        ..ClusterConfig::default()
    })
}

/// What is wrong with a read: `None` if it gave `want`, or failed (a
/// failure is always allowed); otherwise what it gave instead: one of the
/// `olds`, zeros, or a mix.
pub fn judge(got: &Result<Vec<u8>, FsError>, want: &[u8], olds: &[&[u8]]) -> Option<String> {
    match got {
        Err(_) => None,
        Ok(b) if b.as_slice() == want => None,
        Ok(b) => {
            let at = first_difference(b, want);
            let which = olds
                .iter()
                .position(|o| *o == b.as_slice())
                .map(|i| format!("an OLDER version #{i}"))
                .unwrap_or_else(|| {
                    if b.iter().all(|&x| x == 0) {
                        "all zeros".into()
                    } else {
                        "a mix".into()
                    }
                });
            Some(format!(
                "read gave {which} (first difference at {at:?}, {} bytes)",
                b.len()
            ))
        }
    }
}

/// Like [`judge`], but a failure is wrong too: for a read made when a
/// whole copy of the newest version is in reach.
pub fn judge_ok(got: &Result<Vec<u8>, FsError>, want: &[u8], olds: &[&[u8]]) -> Option<String> {
    match got {
        Err(e) => Some(format!(
            "read failed with {e:?} though the newest version is in reach"
        )),
        ok => judge(ok, want, olds),
    }
}

/// Every target's state.
pub fn states(c: &Cluster) -> Vec<TargetState> {
    (0..c.config().targets).map(|t| c.state(t)).collect()
}

/// What every rebuild answered, in order.
pub fn rebuilds(c: &Cluster) -> Vec<String> {
    c.log()
        .iter()
        .filter(|f| f.op == "rebuild")
        .map(|f| format!("{:?}", f.result))
        .collect()
}

/// Runs a race at every offset `k` = 0, 1, … (events after the fault)
/// until the race's window has been passed four times in a row (`f` gives
/// whether its target was still being rebuilt, and what went wrong);
/// panics at the first offset that goes wrong. Gives the offsets inside
/// the window.
pub fn sweep(name: &str, f: impl Fn(u64) -> (bool, Option<String>)) -> u64 {
    let (mut k, mut after, mut inside) = (0, 0, 0);
    while after < 4 {
        let (still, wrong) = f(k);
        if let Some(e) = wrong {
            panic!("{name}, {k} events after the fault: {e}");
        }
        if still {
            inside += 1;
        } else {
            after += 1;
        }
        k += 1;
        assert!(k < 5000, "{name}: the window never closes");
    }
    inside
}

/// The first index where two byte strings differ, for messages.
pub fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .or_else(|| (a.len() != b.len()).then_some(a.len().min(b.len())))
}

/// Asserts two byte strings are equal, saying where they are not.
pub fn assert_bytes(got: &[u8], want: &[u8], what: &str) {
    if let Some(at) = first_difference(got, want) {
        panic!(
            "{what}: {} bytes where {} were expected, first difference at byte {at}",
            got.len(),
            want.len()
        );
    }
}
