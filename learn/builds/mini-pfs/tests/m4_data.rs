//! Milestone 4: data, written and read in parallel. `cargo test --test m4_data`

mod common;

use common::{KIB, MIB, assert_bytes, assert_holds, close, create, data, open, read, write};
use mini_pfs::{
    Answer, BLOCK, BlockKey, Disk, DiskConfig, FsError, LayoutSpec, Msg, Op, Rng, Storage, Time,
    crc32,
};

// ---- One storage server and its disk -------------------------------------

/// Each write a version above the last.
static VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn put(
    server: &mut Storage,
    disk: &mut Disk,
    at: Time,
    object: u16,
    offset: u64,
    bytes: &[u8],
) -> (Msg, Time) {
    let msg = Msg::Write {
        inode: 9,
        object,
        offset,
        version: VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        data: bytes.to_vec(),
    };
    server.handle(msg, at, disk)
}

fn get(
    server: &mut Storage,
    disk: &mut Disk,
    at: Time,
    object: u16,
    offset: u64,
    len: u32,
) -> (Msg, Time) {
    let msg = Msg::Read {
        inode: 9,
        object,
        offset,
        len,
    };
    server.handle(msg, at, disk)
}

fn key(block: u64) -> BlockKey {
    BlockKey {
        inode: 9,
        object: 0,
        block,
    }
}

#[test]
fn a_block_is_its_bytes_and_their_crc() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let bytes = data(BLOCK + 100, 1);
    let (reply, _) = put(&mut server, &mut disk, Time::ZERO, 0, 0, &bytes);
    assert_eq!(reply, Msg::Ok);
    let mut first = bytes[..BLOCK as usize].to_vec();
    first.extend_from_slice(&crc32(&first).to_be_bytes());
    assert_eq!(
        disk.peek(key(0)),
        Some(first.as_slice()),
        "block 0: 64 KiB and the CRC"
    );
    let mut second = bytes[BLOCK as usize..].to_vec();
    second.extend_from_slice(&crc32(&second).to_be_bytes());
    assert_eq!(
        disk.peek(key(1)),
        Some(second.as_slice()),
        "block 1: 100 bytes, up to the last written, and the CRC"
    );
    assert_eq!(disk.keys().len(), 2);
}

#[test]
fn holes_and_the_end_read_as_zeros() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let t = Time::ZERO;
    // Ten bytes in block 3, nothing before.
    put(&mut server, &mut disk, t, 0, 3 * BLOCK + 5, b"0123456789");
    let (reply, _) = get(&mut server, &mut disk, t, 0, 3 * BLOCK, 20);
    let mut want = vec![0; 20];
    want[5..15].copy_from_slice(b"0123456789");
    assert_eq!(reply, Msg::Data(want), "the bytes before and after, zeros");
    let (reply, _) = get(&mut server, &mut disk, t, 0, 0, 100);
    assert_eq!(reply, Msg::Data(vec![0; 100]), "a hole");
    let (reply, _) = get(&mut server, &mut disk, t, 0, 10 * BLOCK, 7);
    assert_eq!(reply, Msg::Data(vec![0; 7]), "past the end");
    let (reply, _) = get(&mut server, &mut disk, t, 1, 0, 7);
    assert_eq!(reply, Msg::Data(vec![0; 7]), "an object never written");
    let size = |server: &mut Storage, disk: &mut Disk, object| {
        server
            .handle(Msg::ObjectSize { inode: 9, object }, t, disk)
            .0
    };
    assert_eq!(size(&mut server, &mut disk, 0), Msg::Size(3 * BLOCK + 15));
    assert_eq!(size(&mut server, &mut disk, 1), Msg::Size(0));
    assert_eq!(
        server.handle(Msg::Ok, t, &mut disk).0,
        Msg::Error(FsError::Invalid)
    );
    assert_eq!(
        server
            .handle(Msg::Lookup { path: "/".into() }, t, &mut disk)
            .0,
        Msg::Error(FsError::Invalid)
    );
}

#[test]
fn a_partial_block_is_read_modified_and_written_in_one_write() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let mut model = data(4 * BLOCK, 2);
    put(&mut server, &mut disk, Time::ZERO, 0, 0, &model);
    let before = disk.stats();
    // From the middle of block 1 to the middle of block 3.
    let patch = data(2 * BLOCK, 3);
    let at = BLOCK + BLOCK / 2;
    let (reply, _) = put(&mut server, &mut disk, Time::ZERO, 0, at, &patch);
    assert_eq!(reply, Msg::Ok);
    model[at as usize..(at + 2 * BLOCK) as usize].copy_from_slice(&patch);
    let after = disk.stats();
    assert_eq!(
        after.writes - before.writes,
        1,
        "one disk write for the whole request"
    );
    assert_eq!(
        after.reads - before.reads,
        2,
        "one read of the first block, one of the last"
    );
    assert_eq!(
        after.bytes_written - before.bytes_written,
        3 * (BLOCK + 4),
        "blocks 1 to 3, whole"
    );
    let (reply, _) = get(&mut server, &mut disk, Time::ZERO, 0, 0, 4 * BLOCK as u32);
    assert_eq!(reply, Msg::Data(model));
    // A write inside one block reads it once.
    let before = disk.stats();
    put(&mut server, &mut disk, Time::ZERO, 0, 10, b"abc");
    assert_eq!(disk.stats().reads - before.reads, 1);
    // A write of whole blocks reads nothing.
    let before = disk.stats();
    put(
        &mut server,
        &mut disk,
        Time::ZERO,
        0,
        BLOCK,
        &data(BLOCK, 4),
    );
    assert_eq!(disk.stats().reads - before.reads, 0);
    assert_eq!(disk.stats().writes - before.writes, 1);
}

#[test]
fn the_reply_comes_when_the_write_is_durable() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let start = Time::from_millis(3);
    let (reply, ready) = put(&mut server, &mut disk, start, 0, 0, &data(3 * BLOCK, 5));
    assert_eq!(reply, Msg::Ok);
    // 100 µs and 3 blobs of 65 540 bytes at 500 MB/s.
    assert_eq!(
        ready,
        start + std::time::Duration::from_nanos(100_000 + 393_240)
    );
    for block in 0..3 {
        assert!(
            disk.durable(key(block), ready).is_some(),
            "block {block} durable when Ok is sent"
        );
        assert!(
            disk.durable(key(block), Time::from_nanos(ready.as_nanos() - 1))
                .is_none(),
            "the disk's write is done at {ready}, not before"
        );
    }
    // A read waits for the disk too.
    let (_, read_ready) = get(&mut server, &mut disk, start, 0, 0, 10);
    assert!(read_ready > ready, "the read queues behind the write");
}

#[test]
fn a_damaged_block_is_never_handed_out() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let t = Time::ZERO;
    put(&mut server, &mut disk, t, 0, 0, &data(2 * BLOCK, 6));
    for bit in [0, 7, 8 * BLOCK - 1, 8 * BLOCK + 31] {
        let mut disk = disk.clone();
        assert!(disk.damage(key(1), bit));
        let (reply, _) = get(&mut server, &mut disk, t, 0, BLOCK + 10, 10);
        assert_eq!(reply, Msg::Error(FsError::Corrupt), "bit {bit} of block 1");
        let (reply, _) = get(&mut server, &mut disk, t, 0, 0, 10);
        assert!(matches!(reply, Msg::Data(_)), "block 0 is sound");
        // A write over part of it must read it first, and refuses.
        let (reply, _) = put(&mut server, &mut disk, t, 0, BLOCK + 1, b"x");
        assert_eq!(
            reply,
            Msg::Error(FsError::Corrupt),
            "a partial write over bit {bit}"
        );
        // A write of the whole block replaces it.
        let fresh = data(BLOCK, 7);
        put(&mut server, &mut disk, t, 0, BLOCK, &fresh);
        assert_eq!(
            get(&mut server, &mut disk, t, 0, BLOCK, BLOCK as u32).0,
            Msg::Data(fresh)
        );
    }
}

// ---- Through the cluster -------------------------------------------------

#[test]
fn bytes_land_where_the_layout_says() {
    let mut c = common::cluster(8, 2);
    let spec = LayoutSpec::striped(64 * KIB, 3);
    let f = create(&mut c, 0, "/f", spec);
    let layout = f.layout.clone().unwrap();
    assert_eq!(layout.targets, [0, 1, 2]);
    let bytes = data(1_000_000, 8);
    write(&mut c, 0, f.inode, 0, &bytes);
    for object in 0..3u16 {
        let want: Vec<u8> = (0..layout.object_len(object, bytes.len() as u64))
            .map(|at| bytes[layout.file_offset(object, at) as usize])
            .collect();
        assert_holds(
            &c,
            layout.targets[usize::from(object)],
            f.inode,
            object,
            &want,
        );
    }
    // The other targets hold nothing.
    for t in 3..8 {
        assert!(c.disk(t).keys().is_empty(), "target {t}");
    }
}

#[test]
fn every_boundary_reads_back_byte_for_byte() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/f", LayoutSpec::striped(64 * KIB, 4));
    let size = 9 * 64 * KIB + 3;
    let bytes = data(size, 9);
    write(&mut c, 0, f.inode, 0, &bytes);
    // One and two bytes at, before and after every stripe boundary.
    for stripe in 0..=9u64 {
        for delta in [-2i64, -1, 0, 1] {
            let at = (stripe * 64 * KIB) as i64 + delta;
            if at < 0 || at as u64 >= size {
                continue;
            }
            let at = at as u64;
            for len in [1, 2] {
                let end = (at + len).min(size) as usize;
                let got = read(&mut c, 0, f.inode, at, len).unwrap();
                assert_bytes(
                    &got,
                    &bytes[at as usize..end],
                    &format!("read({at}, {len})"),
                );
            }
        }
    }
    // Straddling reads: their pieces are put back in file order.
    let mut rng = Rng::new(10);
    for _ in 0..60 {
        let at = rng.below(size);
        let len = rng.below(5 * 64 * KIB);
        let end = (at + len).min(size) as usize;
        let got = read(&mut c, 0, f.inode, at, len).unwrap();
        assert_bytes(
            &got,
            &bytes[at as usize..end],
            &format!("read({at}, {len})"),
        );
    }
}

#[test]
fn a_read_at_the_end_is_short_and_past_it_empty() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/f", LayoutSpec::default());
    let bytes = data(MIB + 10, 11);
    write(&mut c, 0, f.inode, 0, &bytes);
    assert_eq!(
        read(&mut c, 0, f.inode, MIB, 100).unwrap(),
        bytes[MIB as usize..],
        "10 bytes, not 100"
    );
    let sent = c.stats().sent("read");
    assert_eq!(
        read(&mut c, 0, f.inode, MIB + 10, 5).unwrap(),
        Vec::<u8>::new()
    );
    assert_eq!(
        read(&mut c, 0, f.inode, 50 * MIB, 5).unwrap(),
        Vec::<u8>::new()
    );
    assert_eq!(read(&mut c, 0, f.inode, 0, 0).unwrap(), Vec::<u8>::new());
    assert_eq!(
        c.stats().sent("read"),
        sent,
        "reads past the end send nothing"
    );
}

#[test]
fn holes_read_as_zeros() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/sparse", LayoutSpec::default());
    write(&mut c, 0, f.inode, 6 * MIB + 3, b"end");
    let got = read(&mut c, 0, f.inode, 0, 7 * MIB).unwrap();
    assert_eq!(got.len() as u64, 6 * MIB + 6);
    assert!(
        got[..(6 * MIB + 3) as usize].iter().all(|&b| b == 0),
        "the hole"
    );
    assert_eq!(&got[(6 * MIB + 3) as usize..], b"end");
    // Only the block written exists, on object 2's target.
    let blocks: Vec<u16> = (0..8).filter(|&t| !c.disk(t).keys().is_empty()).collect();
    assert_eq!(blocks, [2]);
}

#[test]
fn random_writes_and_reads_agree_with_a_model() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/m", LayoutSpec::striped(64 * KIB, 3));
    let mut model: Vec<u8> = Vec::new();
    let mut rng = Rng::new(12);
    for step in 0..120 {
        let at = rng.below(2 * MIB);
        let len = rng.below(200 * KIB);
        if rng.chance(0.5) {
            let bytes = rng.bytes(len as usize);
            write(&mut c, 0, f.inode, at, &bytes);
            let end = (at + len) as usize;
            if model.len() < end && len > 0 {
                model.resize(end, 0);
            }
            if len > 0 {
                model[at as usize..end].copy_from_slice(&bytes);
            }
        } else {
            let got = read(&mut c, 0, f.inode, at, len).unwrap();
            let from = (at as usize).min(model.len());
            let to = ((at + len) as usize).min(model.len());
            assert_bytes(
                &got,
                &model[from..to],
                &format!("step {step}: read({at}, {len})"),
            );
        }
    }
}

#[test]
fn a_write_is_acknowledged_only_when_its_blocks_are_durable() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/f", LayoutSpec::default());
    let layout = f.layout.unwrap();
    let bytes = data(4 * MIB, 13);
    write(&mut c, 0, f.inode, 0, &bytes);
    // The moment the client hears the write is done, every block of every
    // object is on its disk durably: a power cut now would lose nothing.
    for object in 0..4u16 {
        let range = (u64::from(object) * MIB) as usize..(u64::from(object + 1) * MIB) as usize;
        assert_holds(
            &c,
            layout.targets[usize::from(object)],
            f.inode,
            object,
            &bytes[range],
        );
    }
}

#[test]
fn the_pieces_of_a_write_go_out_in_parallel() {
    let time = |count: u16| {
        let mut c = common::cluster(8, 1);
        let f = create(&mut c, 0, "/f", LayoutSpec::striped(MIB, count));
        let start = c.now();
        write(&mut c, 0, f.inode, 0, &data(8 * MIB, 14));
        let write = c.now() - start;
        let start = c.now();
        read(&mut c, 0, f.inode, 0, 8 * MIB).unwrap();
        (write, c.now() - start)
    };
    let (w1, r1) = time(1);
    let (w4, r4) = time(4);
    // One disk takes 8 MiB in about 17 ms; four take a quarter each, while
    // the client's one card, 1.25 GB/s, needs 6.7 ms for the lot.
    assert!(
        w4 * 2 < w1,
        "a write over 4 targets took {w4:?}, over 1 {w1:?}"
    );
    assert!(
        r4 * 2 < r1,
        "a read over 4 targets took {r4:?}, over 1 {r1:?}"
    );
    assert!(
        w1.as_secs_f64() > 8.0 * MIB as f64 / 500e6,
        "no faster than one disk"
    );
}

#[test]
fn the_size_is_known_after_close_and_glimpsed_before() {
    let mut c = common::cluster(8, 2);
    let f = create(&mut c, 0, "/f", LayoutSpec::default());
    write(&mut c, 0, f.inode, 0, &data(5 * MIB + 7, 15));
    // Client 1 opens it before the close: the metadata server knows 0.
    assert_eq!(
        open(&mut c, 1, "/f").size,
        0,
        "the size is the metadata server's until a close"
    );
    assert_eq!(
        read(&mut c, 1, f.inode, 0, 10).unwrap(),
        Vec::<u8>::new(),
        "client 1 reads to the size it knows"
    );
    // The glimpse asks the storage servers.
    let sent = c.stats().sent("objectsize");
    assert_eq!(
        c.call(1, Op::Glimpse { inode: f.inode }),
        Ok(Answer::Size(5 * MIB + 7))
    );
    assert_eq!(
        c.stats().sent("objectsize") - sent,
        4,
        "one ObjectSize to each object"
    );
    close(&mut c, 0, f.inode);
    assert_eq!(open(&mut c, 1, "/f").size, 5 * MIB + 7, "stat after close");
    assert_eq!(read(&mut c, 1, f.inode, 5 * MIB, 100).unwrap().len(), 7);
    // A close by a client that wrote less does not shrink it.
    close(&mut c, 1, f.inode);
    assert_eq!(open(&mut c, 0, "/f").size, 5 * MIB + 7);
}

#[test]
fn one_request_to_the_metadata_server_per_namespace_operation() {
    let mut c = common::cluster(8, 1);
    let ops = [
        Op::Mkdir("/d".into()),
        Op::Create("/d/f".into(), LayoutSpec::default()),
        Op::Open("/d/f".into()),
        Op::Readdir("/d".into()),
        Op::Rename("/d/f".into(), "/d/g".into()),
        Op::Unlink("/d/g".into()),
        Op::Unlink("/d/g".into()),
    ];
    for (n, op) in ops.into_iter().enumerate() {
        let name = op.name();
        let _ = c.call(0, op);
        assert_eq!(c.stats().mds_ops, n as u64 + 1, "{name}: one request");
    }
    assert_eq!(c.call(0, Op::Unlink("/d/g".into())), Err(FsError::NotFound));
    assert_eq!(
        c.call(0, Op::Readdir("/d".into())),
        Ok(Answer::Names(vec![]))
    );
    // Data operations on a file not open.
    assert_eq!(
        c.call(
            0,
            Op::Read {
                inode: 77,
                offset: 0,
                len: 1
            }
        ),
        Err(FsError::Invalid)
    );
    assert_eq!(
        c.call(
            0,
            Op::Write {
                inode: 77,
                offset: 0,
                data: vec![1]
            }
        ),
        Err(FsError::Invalid)
    );
    assert_eq!(c.call(0, Op::Glimpse { inode: 77 }), Err(FsError::Invalid));
}

#[test]
fn damaged_frames_are_refused_and_sent_again() {
    let mut c = mini_pfs::Cluster::new(mini_pfs::ClusterConfig {
        damage: 0.2,
        seed: 4,
        ..mini_pfs::ClusterConfig::default()
    });
    let f = create(&mut c, 0, "/f", LayoutSpec::default());
    let bytes = data(3 * MIB, 16);
    write(&mut c, 0, f.inode, 0, &bytes);
    assert_eq!(read(&mut c, 0, f.inode, 0, 3 * MIB).unwrap(), bytes);
    let stats = c.stats();
    assert!(stats.damaged > 0, "the test damaged no frame");
    assert_eq!(stats.caught, stats.damaged, "every damaged frame refused");
    assert_eq!(stats.missed, 0);
}

#[test]
fn a_hostile_range_is_refused_not_a_panic() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let t = Time::ZERO;
    let invalid = Msg::Error(FsError::Invalid);
    for (offset, len) in [
        (u64::MAX - 3, 10),
        (u64::MAX - 3, 2),
        (u64::MAX - BLOCK + 1, 1),
    ] {
        let write = Msg::Write {
            inode: 1,
            object: 0,
            offset,
            version: 1,
            data: vec![7; len],
        };
        assert_eq!(
            server.handle(write, t, &mut disk),
            (invalid.clone(), t),
            "a write at {offset}"
        );
        let read = Msg::Read {
            inode: 1,
            object: 0,
            offset,
            len: len as u32,
        };
        assert_eq!(
            server.handle(read, t, &mut disk),
            (invalid.clone(), t),
            "a read at {offset}"
        );
    }
    // A reply that would not fit in a frame.
    for len in [mini_pfs::wire::MAX_BODY + 1, u32::MAX] {
        let read = Msg::Read {
            inode: 1,
            object: 0,
            offset: 0,
            len,
        };
        assert_eq!(
            server.handle(read, t, &mut disk),
            (invalid.clone(), t),
            "a read of {len}"
        );
    }
    assert!(disk.keys().is_empty(), "nothing reached the disk");
}

#[test]
fn a_piece_written_nowhere_fails_the_write() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/r0", LayoutSpec::striped(MIB, 4));
    let id = c.submit(
        0,
        Op::Write {
            inode: f.inode,
            offset: 0,
            data: data(4 * MIB, 40),
        },
    );
    c.step();
    c.step();
    assert!(c.finished(id).is_none(), "the write is on its way");
    c.fault(mini_pfs::Fault::Drop(2));
    c.run();
    assert_eq!(c.finished(id).unwrap().result, Err(FsError::Unavailable));
}

#[test]
fn a_glimpse_asks_an_online_copy() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    write(&mut c, 0, f.inode, 0, &data(3 * MIB, 41));
    c.fault(mini_pfs::Fault::Drop(0));
    assert_eq!(
        c.call(0, Op::Glimpse { inode: f.inode }),
        Ok(Answer::Size(3 * MIB))
    );
}
