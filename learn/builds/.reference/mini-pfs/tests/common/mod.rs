//! What the milestones' tests share. Each test file uses part of it.
#![allow(dead_code)]

use mini_pfs::{
    Answer, Attr, BLOCK, BlockKey, Cluster, ClusterConfig, FsError, LayoutSpec, Op, Rng, crc32,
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
