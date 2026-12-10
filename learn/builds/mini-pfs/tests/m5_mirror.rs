//! Milestone 5: mirrors, failover and resync. `cargo test --test m5_mirror`
//!
//! The invariant every test here checks: a read returns the bytes of the
//! newest acknowledged write, or fails; it never returns older bytes.

mod common;

use common::{
    MIB, assert_bytes, assert_holds, close, create, data, fault_cluster, judge, judge_ok, open,
    read, rebuilds, states, sweep, write,
};
use mini_pfs::{
    Answer, BLOCK, BlockKey, Cluster, ClusterConfig, Disk, DiskConfig, Fault, FsError, LayoutSpec,
    Msg, Op, Rebuilt, Storage, TargetState, Time,
};

/// The stripe of the fault tests: one block.
const U: u64 = 64 * 1024;

/// The rebuild the driver ran last, and what it answered.
fn last_rebuild(c: &Cluster) -> Result<Answer, FsError> {
    c.log()
        .iter()
        .rev()
        .find(|f| f.op == "rebuild")
        .expect("a rebuild ran")
        .result
        .clone()
}

/// A write through the cluster, its answer as it came.
fn wr(
    c: &mut Cluster,
    client: u16,
    inode: u64,
    offset: u64,
    bytes: &[u8],
) -> Result<Answer, FsError> {
    c.call(
        client,
        Op::Write {
            inode,
            offset,
            data: bytes.to_vec(),
        },
    )
}

/// Runs `k` events, or fewer if there are none.
fn steps(c: &mut Cluster, k: u64) {
    for _ in 0..k {
        if !c.step() {
            break;
        }
    }
}

#[test]
fn a_mirrored_write_lands_on_both_copies() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    let layout = f.layout.clone().unwrap();
    assert_eq!(layout.targets, [0, 1, 2, 3]);
    let bytes = data(3 * MIB, 1);
    write(&mut c, 0, f.inode, 0, &bytes);
    let mut object0 = bytes[..MIB as usize].to_vec();
    object0.extend_from_slice(&bytes[2 * MIB as usize..]);
    for t in [0, 1] {
        assert_holds(&c, t, f.inode, 0, &object0);
    }
    for t in [2, 3] {
        assert_holds(&c, t, f.inode, 1, &bytes[MIB as usize..2 * MIB as usize]);
    }
    assert_eq!(
        c.stats().sent("write"),
        4,
        "one Write to each copy of each piece"
    );
    assert_eq!(
        c.stats().sent("witness"),
        0,
        "nothing to report when every copy took the write"
    );
}

#[test]
fn reads_go_on_when_a_target_drops() {
    let mut c = common::cluster(8, 2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    let bytes = data(4 * MIB, 2);
    write(&mut c, 0, f.inode, 0, &bytes);
    close(&mut c, 0, f.inode);
    open(&mut c, 1, "/m");
    // Target 0 goes down while client 1's read is on its way.
    let id = c.submit(
        1,
        Op::Read {
            inode: f.inode,
            offset: 0,
            len: 4 * MIB,
        },
    );
    c.step();
    c.step();
    c.fault(Fault::Drop(0));
    c.run();
    assert_eq!(
        c.finished(id).unwrap().result,
        Ok(Answer::Data(bytes.clone())),
        "failed over to target 1"
    );
    assert_eq!(c.state(0), TargetState::Offline);
    // Now that the management service knows, nothing is sent to it.
    let unavailable = c.stats().unavailable;
    assert_eq!(read(&mut c, 1, f.inode, 0, 4 * MIB).unwrap(), bytes);
    assert_eq!(
        c.stats().unavailable,
        unavailable,
        "a read sent to a target known to be offline"
    );
    // And a write goes on with one copy of object 0, reported to the
    // metadata server.
    let more = data(MIB, 3);
    write(&mut c, 1, f.inode, 4 * MIB, &more);
    assert_eq!(
        c.stats().sent("witness"),
        1,
        "one report, for the piece on target 0"
    );
    assert_eq!(read(&mut c, 1, f.inode, 4 * MIB, MIB).unwrap(), more);
}

#[test]
fn without_redundancy_a_dropped_target_is_unavailable() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/r0", LayoutSpec::striped(MIB, 4));
    let bytes = data(4 * MIB, 4);
    write(&mut c, 0, f.inode, 0, &bytes);
    c.fault(Fault::Drop(2));
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 4 * MIB),
        Err(FsError::Unavailable)
    );
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 2 * MIB).unwrap(),
        bytes[..2 * MIB as usize],
        "objects 0 and 1 are fine"
    );
    assert_eq!(
        wr(&mut c, 0, f.inode, 2 * MIB, &[1; 10]),
        Err(FsError::Unavailable)
    );
    // A mirror with both copies of a piece down fails too.
    let g = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 1));
    let both = g.layout.unwrap().targets;
    c.fault(Fault::Drop(both[0]));
    c.fault(Fault::Drop(both[1]));
    assert_eq!(
        wr(&mut c, 0, g.inode, 0, &[1; 10]),
        Err(FsError::Unavailable)
    );
}

#[test]
fn a_returning_target_is_resynced_before_it_is_read() {
    let mut c = common::cluster(8, 2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    let old = data(4 * MIB, 5);
    write(&mut c, 0, f.inode, 0, &old);
    c.fault(Fault::Drop(0));
    // Written while target 0 is down: only target 1 has it.
    let new = data(4 * MIB, 6);
    write(&mut c, 0, f.inode, 0, &new);
    close(&mut c, 0, f.inode);
    open(&mut c, 1, "/m");
    c.fault(Fault::Restore(0));
    assert_eq!(c.state(0), TargetState::Syncing);
    // A read while it syncs must not get target 0's stale copy.
    assert_eq!(
        read(&mut c, 1, f.inode, 0, 4 * MIB).unwrap(),
        new,
        "read from a syncing target"
    );
    c.run();
    assert_eq!(
        c.state(0),
        TargetState::Online,
        "online once the rebuild is over"
    );
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 1,
            bytes: 2 * MIB,
            lost: 0,
            unprotected: 0,
        })),
        "object 0's two units, newer on target 1"
    );
    // Target 1 goes: target 0 alone must have the new bytes.
    c.fault(Fault::Drop(1));
    assert_eq!(
        read(&mut c, 1, f.inode, 0, 4 * MIB).unwrap(),
        new,
        "target 0 after its resync"
    );
}

#[test]
fn a_target_down_while_nothing_was_written_comes_straight_back() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    let bytes = data(4 * MIB, 7);
    write(&mut c, 0, f.inode, 0, &bytes);
    c.fault(Fault::Drop(0));
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 1,
            bytes: 0,
            lost: 0,
            unprotected: 0,
        })),
        "the same versions on both copies: nothing to copy"
    );
    assert_eq!(c.state(0), TargetState::Online);
    assert_eq!(c.stats().sent("put"), 0);
    c.fault(Fault::Drop(1));
    assert_eq!(read(&mut c, 0, f.inode, 0, 4 * MIB).unwrap(), bytes);
}

#[test]
fn a_replaced_disk_is_filled_again() {
    let mut c = common::cluster(8, 1);
    let m = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 4));
    let r0 = create(&mut c, 0, "/r0", LayoutSpec::striped(MIB, 4));
    assert_eq!(r0.layout.as_ref().unwrap().targets, [0, 1, 2, 3]);
    let bytes = data(6 * MIB + 5, 7);
    write(&mut c, 0, m.inode, 0, &bytes);
    write(&mut c, 0, r0.inode, 0, &bytes);
    close(&mut c, 0, m.inode);
    close(&mut c, 0, r0.inode);
    c.fault(Fault::Replace(0));
    c.run();
    // Object 0 of the mirror: stripes 0 and 4, 2 MiB. The striped file's
    // only copy was on the old disk: lost, and it does not keep the target
    // from being online.
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 1,
            bytes: 2 * MIB,
            lost: 1,
            unprotected: 1,
        }))
    );
    assert_eq!(c.state(0), TargetState::Online);
    let mut object0 = bytes[..MIB as usize].to_vec();
    object0.extend_from_slice(&bytes[4 * MIB as usize..5 * MIB as usize]);
    assert_holds(&c, 0, m.inode, 0, &object0);
    open(&mut c, 0, "/r0");
    assert_eq!(
        read(&mut c, 0, r0.inode, 0, MIB),
        Err(FsError::Unavailable),
        "the lost object reads as unavailable, not as zeros"
    );
    c.fault(Fault::Drop(1));
    open(&mut c, 0, "/m");
    assert_eq!(read(&mut c, 0, m.inode, 0, 7 * MIB).unwrap(), bytes);
}

/// Creates a mirrored file, writes it, and drops `target` after `after`
/// events of the write; then checks the write, the resync and the other
/// copy. Gives whether the write was still running when the target
/// dropped.
fn drop_during_write(after: u64, target: u16) -> bool {
    let mut c = common::cluster(4, 1);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    let bytes = data(3 * MIB + 100, 8);
    let id = c.submit(
        0,
        Op::Write {
            inode: f.inode,
            offset: 0,
            data: bytes.clone(),
        },
    );
    steps(&mut c, after);
    let running = c.finished(id).is_none();
    c.fault(Fault::Drop(target));
    c.run();
    let what = format!("target {target} dropped after {after} events");
    assert_eq!(
        c.finished(id).unwrap().result,
        Ok(Answer::Done),
        "{what}: the write"
    );
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 4 * MIB).unwrap(),
        bytes,
        "{what}: read from the other copy"
    );
    close(&mut c, 0, f.inode);
    c.fault(Fault::Restore(target));
    c.run();
    assert_eq!(c.state(target), TargetState::Online, "{what}: back online");
    // The copy that never went down goes: the resynced one must be whole.
    let other = target ^ 1;
    c.fault(Fault::Drop(other));
    open(&mut c, 0, "/m");
    let got = read(&mut c, 0, f.inode, 0, 4 * MIB).unwrap();
    assert_bytes(
        &got,
        &bytes,
        &format!("{what}: target {target} alone after its resync"),
    );
    running
}

#[test]
fn a_target_dropped_at_every_step_of_a_write() {
    for target in 0..4 {
        let mut after = 0;
        while drop_during_write(after, target) {
            after += 1;
        }
        assert!(after >= 5, "the write took only {after} events");
    }
}

/// A mirrored file of one object on targets 0 and 1, written and closed.
fn pair(c: &mut Cluster, bytes: &[u8]) -> u64 {
    let f = create(c, 0, "/m", LayoutSpec::mirrored(MIB, 1));
    assert_eq!(f.layout.unwrap().targets, [0, 1]);
    write(c, 0, f.inode, 0, bytes);
    close(c, 0, f.inode);
    f.inode
}

#[test]
fn a_stale_copy_is_never_served() {
    let mut c = common::cluster(8, 2);
    let (old, new) = (data(MIB, 30), data(MIB, 31));
    let inode = pair(&mut c, &old);
    // Target 0 misses the new bytes; then target 1, which has them, drops.
    c.fault(Fault::Drop(0));
    open(&mut c, 0, "/m");
    write(&mut c, 0, inode, 0, &new);
    close(&mut c, 0, inode);
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 0,
            bytes: 0,
            lost: 1,
            unprotected: 0,
        })),
        "the metadata server witnessed a newer version than target 0 holds"
    );
    assert_eq!(c.state(0), TargetState::Online);
    assert!(
        !c.storage(0).current(inode, 0),
        "the object is left unconfirmed"
    );
    open(&mut c, 1, "/m");
    assert_eq!(
        read(&mut c, 1, inode, 0, MIB),
        Err(FsError::Unavailable),
        "a read must not give the old bytes of a stale copy"
    );
    // The newer copy comes back: target 0 is rebuilt again, from it.
    c.fault(Fault::Restore(1));
    c.run();
    assert_eq!(c.state(1), TargetState::Online);
    assert!(c.storage(0).current(inode, 0), "resynced once 1 was back");
    assert_holds(&c, 0, inode, 0, &new);
    assert_holds(&c, 1, inode, 0, &new);
    assert_eq!(read(&mut c, 1, inode, 0, MIB).unwrap(), new);
}

#[test]
fn a_resync_before_close_copies_what_the_servers_hold() {
    let mut c = common::cluster(8, 1);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 1));
    c.fault(Fault::Drop(0));
    // Not closed: the metadata server still says size 0.
    let bytes = data(2 * MIB, 32);
    write(&mut c, 0, f.inode, 0, &bytes);
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 1,
            bytes: 2 * MIB,
            lost: 0,
            unprotected: 0,
        })),
        "the rebuild sizes the object from the versions of its copies"
    );
    assert_eq!(c.state(0), TargetState::Online);
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 2 * MIB).unwrap(),
        bytes,
        "before close"
    );
    close(&mut c, 0, f.inode);
    open(&mut c, 0, "/m");
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 2 * MIB).unwrap(),
        bytes,
        "after close"
    );
    c.fault(Fault::Drop(1));
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 2 * MIB).unwrap(),
        bytes,
        "target 0 alone"
    );
}

#[test]
fn a_replaced_disk_with_its_other_copy_down_is_lost_until_it_returns() {
    let mut c = common::cluster(8, 1);
    let inode = pair(&mut c, &data(MIB, 35));
    c.fault(Fault::Drop(1));
    c.fault(Fault::Replace(0));
    c.run();
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 0,
            bytes: 0,
            lost: 1,
            unprotected: 0,
        })),
        "a blank disk proves nothing, and nothing else is in reach"
    );
    assert!(!c.storage(0).current(inode, 0));
    // Target 1 comes back with the only copy, and target 0 is filled from it.
    c.fault(Fault::Restore(1));
    c.run();
    assert_eq!(c.state(0), TargetState::Online);
    assert!(c.storage(0).current(inode, 0));
    assert_holds(&c, 0, inode, 0, &data(MIB, 35));
}

// ---- One storage server: versions and the resync's requests -------------

fn block(object: u16, b: u64) -> BlockKey {
    BlockKey {
        inode: 9,
        object,
        block: b,
    }
}

fn write_at(server: &mut Storage, disk: &mut Disk, offset: u64, version: u64, bytes: &[u8]) -> Msg {
    let msg = Msg::Write {
        inode: 9,
        object: 0,
        offset,
        version,
        data: bytes.to_vec(),
    };
    server.handle(msg, Time::ZERO, disk).0
}

fn read_at(server: &mut Storage, disk: &mut Disk, offset: u64, len: u32) -> Msg {
    let msg = Msg::Read {
        inode: 9,
        object: 0,
        offset,
        len,
    };
    server.handle(msg, Time::ZERO, disk).0
}

#[test]
fn a_write_not_newer_than_a_block_is_stale() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    assert_eq!(write_at(&mut server, &mut disk, 0, 7, &[1; 100]), Msg::Ok);
    assert_eq!(disk.version(block(0, 0)), 7, "the version beside the block");
    assert_eq!(
        write_at(&mut server, &mut disk, 50, 7, &[2; 10]),
        Msg::Stale(7)
    );
    assert_eq!(
        write_at(&mut server, &mut disk, 50, 3, &[2; 10]),
        Msg::Stale(7)
    );
    // A write over two blocks is stale if either is.
    assert_eq!(
        write_at(&mut server, &mut disk, BLOCK, 9, &[3; 10]),
        Msg::Ok
    );
    assert_eq!(
        write_at(&mut server, &mut disk, BLOCK - 5, 8, &[4; 10]),
        Msg::Stale(9)
    );
    assert_eq!(
        read_at(&mut server, &mut disk, 0, 100),
        Msg::Data(vec![1; 100])
    );
    assert_eq!(write_at(&mut server, &mut disk, 50, 8, &[2; 10]), Msg::Ok);
    assert_eq!(disk.versions(9, 0), [8, 9]);
}

#[test]
fn a_server_back_from_a_fault_serves_only_what_its_rebuild_confirmed() {
    let mut disk = Disk::new(DiskConfig::default());
    let mut server = Storage::new(0);
    let old = data(2 * BLOCK, 40);
    assert_eq!(write_at(&mut server, &mut disk, 0, 5, &old), Msg::Ok);
    // Back from a fault: nothing is served until it is confirmed.
    let mut server = Storage::back(0, false);
    assert!(!server.current(9, 0));
    assert_eq!(
        read_at(&mut server, &mut disk, 0, 10),
        Msg::Error(FsError::Unavailable)
    );
    let ask = |server: &mut Storage, disk: &mut Disk| {
        server
            .handle(
                Msg::Versions {
                    inode: 9,
                    object: 0,
                },
                Time::ZERO,
                disk,
            )
            .0
    };
    assert_eq!(ask(&mut server, &mut disk), Msg::Held(vec![5, 5]));
    // A part of block 0 cannot go on bytes that may be stale: refused, and
    // only its version kept.
    assert_eq!(
        write_at(&mut server, &mut disk, 10, 8, &[0xEE; 4]),
        Msg::Error(FsError::Unavailable)
    );
    assert_eq!(disk.version(block(0, 0)), 5, "not written");
    // A whole block 1 needs no old bytes: written.
    let whole = data(BLOCK, 41);
    assert_eq!(write_at(&mut server, &mut disk, BLOCK, 9, &whole), Msg::Ok);
    // The rebuild puts block 0 at version 6 and block 1 at version 7: block
    // 0 takes it; block 1 keeps the newer write a client made.
    let newer = data(BLOCK, 42);
    let put = |blocks| Msg::Put {
        inode: 9,
        object: 0,
        first: 0,
        blocks,
    };
    let blocks = vec![(6, newer.clone()), (7, data(BLOCK, 43))];
    assert_eq!(server.handle(put(blocks), Time::ZERO, &mut disk).0, Msg::Ok);
    assert_eq!(disk.versions(9, 0), [6, 9]);
    // Two for each block: the version it must reach, the newest reported.
    let confirm = |versions: Vec<u64>| Msg::Confirm {
        inode: 9,
        object: 0,
        versions,
    };
    assert_eq!(
        server
            .handle(confirm(vec![6, 0, 10, 0]), Time::ZERO, &mut disk)
            .0,
        Msg::Stale(10),
        "block 1 is below the version the rebuild found"
    );
    assert_eq!(
        server
            .handle(confirm(vec![6, 0, 7, 0]), Time::ZERO, &mut disk)
            .0,
        Msg::Stale(8),
        "the write refused at 8 may have been acknowledged since"
    );
    assert!(!server.current(9, 0));
    assert_eq!(
        server
            .handle(confirm(vec![6, 8, 7, 0]), Time::ZERO, &mut disk)
            .0,
        Msg::Ok,
        "the write at 8 was reported: the rebuild saw its outcome"
    );
    assert!(server.current(9, 0));
    let mut want = newer;
    want.extend_from_slice(&whole);
    assert_eq!(
        read_at(&mut server, &mut disk, 0, 2 * BLOCK as u32),
        Msg::Data(want)
    );
    // Back again: a block no client wrote since goes back to what the
    // rebuild puts, even an older version (what it held that its source
    // lacks was a write that failed); a block put with a version and no
    // bytes is lost.
    let mut server = Storage::back(0, false);
    assert_eq!(ask(&mut server, &mut disk), Msg::Held(vec![6, 9]));
    let older = data(BLOCK, 44);
    let blocks = vec![(4, older.clone()), (9, Vec::new())];
    assert_eq!(server.handle(put(blocks), Time::ZERO, &mut disk).0, Msg::Ok);
    assert_eq!(disk.versions(9, 0), [4, 9]);
    assert_eq!(
        server
            .handle(confirm(vec![4, 0, 9, 0]), Time::ZERO, &mut disk)
            .0,
        Msg::Ok
    );
    assert_eq!(
        read_at(&mut server, &mut disk, 0, BLOCK as u32),
        Msg::Data(older)
    );
    assert_eq!(
        read_at(&mut server, &mut disk, BLOCK, 10),
        Msg::Error(FsError::Unavailable),
        "a lost block"
    );
    let get = Msg::Get {
        inode: 9,
        object: 0,
        first: 1,
        count: 1,
    };
    assert_eq!(
        server.handle(get, Time::ZERO, &mut disk).0,
        Msg::Got(vec![(9, Vec::new())])
    );
    assert_eq!(
        write_at(&mut server, &mut disk, BLOCK + 5, 10, &[1; 5]),
        Msg::Error(FsError::Unavailable),
        "a part of a lost block: its other bytes are gone"
    );
    assert_eq!(write_at(&mut server, &mut disk, BLOCK, 11, &whole), Msg::Ok);
    assert_eq!(
        read_at(&mut server, &mut disk, BLOCK, BLOCK as u32),
        Msg::Data(whole.clone())
    );
    // On a blank disk the versions prove nothing.
    let mut blank = Disk::new(DiskConfig::default());
    blank.wipe();
    let mut server = Storage::back(0, true);
    assert_eq!(
        ask(&mut server, &mut blank),
        Msg::Error(FsError::NotFound),
        "a blank disk holds none of it, and says so"
    );
    assert_eq!(
        write_at(&mut server, &mut blank, 0, 3, &whole),
        Msg::Error(FsError::Unavailable),
        "not even a whole block: an older version of it may be all there is"
    );
    let get = Msg::Get {
        inode: 9,
        object: 0,
        first: 0,
        count: 1,
    };
    assert_eq!(
        server.handle(get, Time::ZERO, &mut blank).0,
        Msg::Error(FsError::Unavailable),
        "nor do its blocks: never version 0 from a blank disk"
    );
    // Once a rebuild put a block there, it vouches for that block only:
    // `u64::MAX` for the others, and for all after the last.
    let one = Msg::Put {
        inode: 9,
        object: 0,
        first: 1,
        blocks: vec![(3, whole.clone())],
    };
    assert_eq!(server.handle(one, Time::ZERO, &mut blank).0, Msg::Ok);
    let unknown = u64::MAX;
    assert_eq!(
        ask(&mut server, &mut blank),
        Msg::Held(vec![unknown, 3, unknown])
    );
}

#[test]
fn a_put_never_overwrites_a_newer_block() {
    let mut server = Storage::new(0);
    let mut disk = Disk::new(DiskConfig::default());
    let new = data(BLOCK, 44);
    assert_eq!(write_at(&mut server, &mut disk, 0, 20, &new), Msg::Ok);
    let put = |version| Msg::Put {
        inode: 9,
        object: 0,
        first: 0,
        blocks: vec![(version, data(BLOCK, 45))],
    };
    assert_eq!(server.handle(put(19), Time::ZERO, &mut disk).0, Msg::Ok);
    assert_eq!(server.handle(put(20), Time::ZERO, &mut disk).0, Msg::Ok);
    assert_eq!(
        read_at(&mut server, &mut disk, 0, BLOCK as u32),
        Msg::Data(new),
        "an older unit arriving late is not written"
    );
    assert_eq!(server.handle(put(21), Time::ZERO, &mut disk).0, Msg::Ok);
    assert_eq!(disk.version(block(0, 0)), 21);
}

// ---- Races with a resync ---------------------------------------------------

/// A mirror on targets 0 and 1, 8 units, written by client 0; target 0
/// drops (after `missed` is written, if any) and comes back; after `k`
/// events client 1 overwrites the whole object, and then a part of one
/// block. Every read after must give the newest bytes.
fn race(k: u64, closed: bool, missed: bool) -> (bool, Option<String>) {
    let mut c = fault_cluster(2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let old = data(8 * U, 1);
    wr(&mut c, 0, f.inode, 0, &old).unwrap();
    if closed {
        close(&mut c, 0, f.inode);
    }
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(0));
    let mut olds = vec![old];
    if missed {
        let mid = data(8 * U, 2);
        wr(&mut c, 1, f.inode, 0, &mid).unwrap();
        olds.push(mid);
    }
    c.fault(Fault::Restore(0));
    steps(&mut c, k);
    let still = c.state(0) == TargetState::Syncing;
    let mut new = data(8 * U, 3);
    let patch = data(5000, 4);
    let ids = [
        c.submit(
            1,
            Op::Write {
                inode: f.inode,
                offset: 0,
                data: new.clone(),
            },
        ),
        c.submit(
            1,
            Op::Write {
                inode: f.inode,
                offset: 3 * U + 1000,
                data: patch.clone(),
            },
        ),
    ];
    c.run();
    new[3 * U as usize + 1000..3 * U as usize + 6000].copy_from_slice(&patch);
    for id in ids {
        let w = &c.finished(id).unwrap().result;
        if *w != Ok(Answer::Done) {
            return (still, Some(format!("a write gave {w:?}")));
        }
    }
    let olds: Vec<&[u8]> = olds.iter().map(Vec::as_slice).collect();
    let r = read(&mut c, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, &new, &olds) {
        return (
            still,
            Some(format!(
                "{e}; states {:?}; rebuilds {:?}",
                states(&c),
                rebuilds(&c)
            )),
        );
    }
    c.fault(Fault::Drop(1));
    let r = read(&mut c, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, &new, &olds) {
        return (still, Some(format!("target 0 alone: {e}")));
    }
    (still, None)
}

#[test]
fn a_write_racing_a_resync_is_never_lost() {
    for (closed, missed) in [(true, false), (false, false), (true, true), (false, true)] {
        let inside = sweep(&format!("closed {closed}, missed {missed}"), |k| {
            race(k, closed, missed)
        });
        if missed {
            assert!(inside >= 20, "the resync copied for only {inside} events");
        }
    }
}

/// Target 1 holds v2 alone and drops; target 0 comes back and loses the
/// file; then target 1 comes back, and target 0 is rebuilt again, during
/// which client 1 writes v3.
fn retriggered(k: u64) -> (bool, Option<String>) {
    let mut c = fault_cluster(2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let v1 = data(8 * U, 5);
    wr(&mut c, 0, f.inode, 0, &v1).unwrap();
    close(&mut c, 0, f.inode);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(0));
    let v2 = data(8 * U, 6);
    wr(&mut c, 1, f.inode, 0, &v2).unwrap();
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(0));
    c.run();
    assert!(
        c.lost(0) == 1 && !c.storage(0).current(f.inode, 0),
        "target 0's copy is left unconfirmed"
    );
    c.fault(Fault::Restore(1));
    steps(&mut c, k);
    let still = !c.storage(0).current(f.inode, 0);
    let v3 = data(8 * U, 7);
    let w = wr(&mut c, 1, f.inode, 0, &v3);
    c.run();
    if w != Ok(Answer::Done) {
        return (still, Some(format!("the write gave {w:?}")));
    }
    let r = read(&mut c, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, &v3, &[&v1, &v2]) {
        return (
            still,
            Some(format!(
                "{e}; states {:?}; rebuilds {:?}",
                states(&c),
                rebuilds(&c)
            )),
        );
    }
    c.fault(Fault::Drop(1));
    let r = read(&mut c, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, &v3, &[&v1, &v2]) {
        return (still, Some(format!("target 0 alone: {e}")));
    }
    (still, None)
}

#[test]
fn a_write_during_a_retriggered_resync_reaches_the_copy() {
    let inside = sweep("retriggered", retriggered);
    assert!(inside >= 20, "the resync ran for only {inside} events");
}

/// Target 0 misses v2 and comes back; `k` events into its resync target
/// 1, its source, drops, and client 1 writes v3, which target 0 takes
/// alone; then target 1 comes back.
fn syncing_alone(k: u64) -> (bool, Option<String>) {
    let mut c = fault_cluster(2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let v1 = data(8 * U, 8);
    wr(&mut c, 0, f.inode, 0, &v1).unwrap();
    close(&mut c, 0, f.inode);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(0));
    let v2 = data(8 * U, 9);
    wr(&mut c, 1, f.inode, 0, &v2).unwrap();
    c.fault(Fault::Restore(0));
    steps(&mut c, k);
    let still = c.state(0) == TargetState::Syncing;
    c.fault(Fault::Drop(1));
    let v3 = data(8 * U, 10);
    let w = wr(&mut c, 1, f.inode, 0, &v3);
    c.run();
    let acked = w == Ok(Answer::Done);
    let mid = read(&mut c, 1, f.inode, 0, 8 * U);
    c.fault(Fault::Restore(1));
    c.run();
    let want: &[u8] = if acked { &v3 } else { &v2 };
    if let Some(e) = judge(&mid, want, &[&v1, &v2]) {
        return (still, Some(format!("before target 1 returns: {e}")));
    }
    let r = read(&mut c, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, want, &[&v1, &v2]) {
        return (
            still,
            Some(format!(
                "v3 acknowledged {acked}; after target 1 returns: {e}; states {:?}; rebuilds {:?}",
                states(&c),
                rebuilds(&c)
            )),
        );
    }
    (still, None)
}

#[test]
fn a_write_taken_by_a_syncing_copy_alone_outlives_its_source() {
    sweep("syncing alone", syncing_alone);
}

/// Target 0 drops during its own resync and comes straight back. At the
/// first moment it is online, a copy of the cluster with target 1 dropped
/// must read the new bytes from it, or fail.
fn drops_mid_resync(k: u64) -> (bool, Option<String>) {
    let mut c = fault_cluster(2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let v1 = data(8 * U, 11);
    wr(&mut c, 0, f.inode, 0, &v1).unwrap();
    close(&mut c, 0, f.inode);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(0));
    let v2 = data(8 * U, 12);
    wr(&mut c, 1, f.inode, 0, &v2).unwrap();
    c.fault(Fault::Restore(0));
    steps(&mut c, k);
    let still = c.state(0) == TargetState::Syncing;
    c.fault(Fault::Drop(0));
    c.fault(Fault::Restore(0));
    let mut checked = false;
    for _ in 0..1_000_000 {
        if !c.step() {
            break;
        }
        if c.state(0) == TargetState::Online && !checked {
            checked = true;
            let mut d = c.clone();
            d.fault(Fault::Drop(1));
            let r = read(&mut d, 1, f.inode, 0, 8 * U);
            if let Some(e) = judge(&r, &v2, &[&v1]) {
                return (still, Some(format!("target 0 online at {}: {e}", c.now())));
            }
        }
    }
    if states(&c) != [TargetState::Online, TargetState::Online] {
        return (still, Some(format!("ends {:?}", states(&c))));
    }
    let mut d = c.clone();
    d.fault(Fault::Drop(1));
    let r = read(&mut d, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, &v2, &[&v1]) {
        return (still, Some(format!("target 0 alone at the end: {e}")));
    }
    (still, None)
}

#[test]
fn a_target_dropped_during_its_own_resync_is_never_read_stale() {
    sweep("drops mid resync", drops_mid_resync);
}

/// Target 1, the source of target 0's resync, drops `k` events into it,
/// and comes back later.
fn source_drops(k: u64) -> (bool, Option<String>) {
    let mut c = fault_cluster(2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let v1 = data(8 * U, 13);
    wr(&mut c, 0, f.inode, 0, &v1).unwrap();
    close(&mut c, 0, f.inode);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(0));
    let v2 = data(8 * U, 14);
    wr(&mut c, 1, f.inode, 0, &v2).unwrap();
    c.fault(Fault::Restore(0));
    steps(&mut c, k);
    let still = c.state(0) == TargetState::Syncing;
    c.fault(Fault::Drop(1));
    c.run();
    let mid = read(&mut c, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge(&mid, &v2, &[&v1]) {
        return (
            still,
            Some(format!("with the source down: {e}; {:?}", states(&c))),
        );
    }
    c.fault(Fault::Restore(1));
    c.run();
    let r = read(&mut c, 1, f.inode, 0, 8 * U);
    let mut d = c.clone();
    d.fault(Fault::Drop(1));
    let r0 = read(&mut d, 1, f.inode, 0, 8 * U);
    if let Some(e) = judge_ok(&r, &v2, &[&v1]).or(judge_ok(&r0, &v2, &[&v1])) {
        return (still, Some(e));
    }
    if states(&c) != [TargetState::Online, TargetState::Online] {
        return (still, Some(format!("ends {:?}", states(&c))));
    }
    (still, None)
}

#[test]
fn a_source_dropped_during_a_resync_leaves_nothing_stale() {
    sweep("source drops", source_drops);
}

// ---- Fixed orders of faults ------------------------------------------------

/// A mirror of 4 units on targets 0 and 1, written by client 0 with `v1`.
fn mirror4(c: &mut Cluster, v1: &[u8]) -> u64 {
    let f = create(c, 0, "/m", LayoutSpec::mirrored(U, 1));
    wr(c, 0, f.inode, 0, v1).unwrap();
    f.inode
}

/// A read of the 4 units with `target` dropped, in a copy of the cluster.
fn alone(c: &Cluster, inode: u64, dropped: u16) -> Result<Vec<u8>, FsError> {
    let mut d = c.clone();
    d.fault(Fault::Drop(dropped));
    read(&mut d, 0, inode, 0, 4 * U)
}

#[test]
fn the_copy_that_holds_the_newest_write_is_kept_whichever_comes_back() {
    // Drop A, write v2, drop B, restore B: B holds v2, and the witness says
    // v2 is the newest, so B serves it at once.
    let mut c = fault_cluster(2);
    let (v1, v2) = (data(4 * U, 20), data(4 * U, 21));
    let inode = mirror4(&mut c, &v1);
    c.fault(Fault::Drop(0));
    wr(&mut c, 0, inode, 0, &v2).unwrap();
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(1));
    c.run();
    let r = read(&mut c, 0, inode, 0, 4 * U);
    assert_eq!(judge_ok(&r, &v2, &[&v1]), None, "B alone");
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(judge_ok(&alone(&c, inode, 1), &v2, &[&v1]), None, "A alone");
    // The other way: restore A first, then B.
    for order in [[0u16, 1], [1, 0]] {
        let mut c = fault_cluster(2);
        let inode = mirror4(&mut c, &v1);
        c.fault(Fault::Drop(0));
        wr(&mut c, 0, inode, 0, &v2).unwrap();
        c.fault(Fault::Drop(1));
        c.fault(Fault::Restore(order[0]));
        c.run();
        let mid = read(&mut c, 0, inode, 0, 4 * U);
        assert_eq!(judge(&mid, &v2, &[&v1]), None, "{order:?}: with one back");
        if order[0] == 0 {
            assert!(mid.is_err(), "A alone is stale: unavailable");
        }
        c.fault(Fault::Restore(order[1]));
        c.run();
        assert_eq!(states(&c), [TargetState::Online; 2]);
        assert_eq!(
            judge_ok(&read(&mut c, 0, inode, 0, 4 * U), &v2, &[&v1]),
            None
        );
        assert_eq!(
            judge_ok(&alone(&c, inode, 1), &v2, &[&v1]),
            None,
            "{order:?}: A alone"
        );
        assert_eq!(
            judge_ok(&alone(&c, inode, 0), &v2, &[&v1]),
            None,
            "{order:?}: B alone"
        );
    }
}

#[test]
fn both_copies_down_with_nothing_written_come_back_in_any_order() {
    for (first, second, replace_first, replace_second) in [
        (0u16, 1u16, false, false),
        (1, 0, false, false),
        (0, 1, true, false),
        (0, 1, false, true),
        (1, 0, true, false),
        (1, 0, false, true),
    ] {
        let what = format!(
            "restore {first} (replaced {replace_first}), then {second} (replaced {replace_second})"
        );
        let mut c = fault_cluster(2);
        let v1 = data(4 * U, 22);
        let inode = mirror4(&mut c, &v1);
        c.fault(Fault::Drop(0));
        c.run_until(c.now() + std::time::Duration::from_millis(1));
        c.fault(Fault::Drop(1));
        for (t, replace) in [(first, replace_first), (second, replace_second)] {
            c.fault(if replace {
                Fault::Replace(t)
            } else {
                Fault::Restore(t)
            });
            c.run();
        }
        assert_eq!(states(&c), [TargetState::Online; 2], "{what}");
        assert_eq!(
            judge_ok(&read(&mut c, 0, inode, 0, 4 * U), &v1, &[]),
            None,
            "{what}"
        );
        assert_eq!(
            judge_ok(&alone(&c, inode, 0), &v1, &[]),
            None,
            "{what}: 1 alone"
        );
        assert_eq!(
            judge_ok(&alone(&c, inode, 1), &v1, &[]),
            None,
            "{what}: 0 alone"
        );
    }
}

#[test]
fn a_write_held_by_one_copy_whose_disk_is_replaced_is_unavailable_not_rolled_back() {
    let mut c = fault_cluster(2);
    let (v1, v2) = (data(4 * U, 26), data(4 * U, 27));
    let inode = mirror4(&mut c, &v1);
    c.fault(Fault::Drop(1));
    wr(&mut c, 0, inode, 0, &v2).unwrap();
    c.fault(Fault::Replace(0));
    c.run();
    assert_eq!(read(&mut c, 0, inode, 0, 4 * U), Err(FsError::Unavailable));
    // Target 1 comes back holding v1: the metadata server witnessed v2, so
    // v1 is not served as if it were the newest.
    c.fault(Fault::Restore(1));
    c.run();
    assert_eq!(states(&c), [TargetState::Online; 2]);
    assert_eq!(
        read(&mut c, 0, inode, 0, 4 * U),
        Err(FsError::Unavailable),
        "v2 is gone with the old disk; v1 would be a silent rollback"
    );
    // Every copy answered: the blocks are marked lost on both, and the
    // object is confirmed, so nothing waits and nothing keeps patches.
    assert_eq!(c.lost(0) + c.lost(1), 0, "the loss is settled");
    assert!(c.storage(0).current(inode, 0) && c.storage(1).current(inode, 0));
    // A write of part of a lost block cannot be applied: its other bytes
    // are gone.
    assert_eq!(
        wr(&mut c, 0, inode, 100, &[7; 100]),
        Err(FsError::Unavailable)
    );
    assert_eq!(read(&mut c, 0, inode, 0, 4 * U), Err(FsError::Unavailable));
    // A write of every block whole makes the object readable again, as v3,
    // on both copies.
    let v3 = data(4 * U, 29);
    wr(&mut c, 0, inode, 0, &v3).unwrap();
    assert_eq!(read(&mut c, 0, inode, 0, 4 * U).as_deref(), Ok(&v3[..]));
    for t in 0..2u16 {
        let mut d = c.clone();
        d.fault(Fault::Drop(t));
        let r = read(&mut d, 0, inode, 0, 4 * U);
        assert_eq!(r.as_deref(), Ok(&v3[..]), "with {t} down");
    }
}

#[test]
fn a_stale_copy_is_not_a_source_for_a_replaced_disk() {
    let mut c = common::cluster(2, 2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(64 << 10, 1));
    let v1 = data(1 << 20, 1);
    write(&mut c, 0, f.inode, 0, &v1);
    close(&mut c, 0, f.inode);
    c.fault(Fault::Drop(0));
    open(&mut c, 0, "/m");
    write(&mut c, 0, f.inode, 0, &data(1 << 20, 2));
    close(&mut c, 0, f.inode);
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(0));
    c.run();
    c.fault(Fault::Replace(1));
    c.run();
    open(&mut c, 1, "/m");
    let r = c.call(
        1,
        Op::Read {
            inode: f.inode,
            offset: 0,
            len: 1 << 20,
        },
    );
    assert_ne!(
        r,
        Ok(Answer::Data(v1)),
        "the stale copy was copied onto the new disk and read"
    );
    assert_eq!(r, Err(FsError::Unavailable));
}

#[test]
fn a_copy_down_and_the_other_replaced_wait_for_the_first() {
    let mut c = fault_cluster(2);
    let v1 = data(4 * U, 28);
    let inode = mirror4(&mut c, &v1);
    c.fault(Fault::Drop(0));
    c.fault(Fault::Replace(1));
    c.run();
    let r = read(&mut c, 0, inode, 0, 4 * U);
    assert_eq!(
        r,
        Err(FsError::Unavailable),
        "not zeros from the blank disk"
    );
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(judge_ok(&read(&mut c, 0, inode, 0, 4 * U), &v1, &[]), None);
    assert_eq!(
        judge_ok(&alone(&c, inode, 0), &v1, &[]),
        None,
        "the replaced disk alone"
    );
}

// ---- What a failed write may leave ----------------------------------------

/// Runs until `id` is finished, and gives its answer.
fn finish(c: &mut Cluster, id: mini_pfs::OpId) -> Result<Answer, FsError> {
    while c.finished(id).is_none() {
        assert!(c.step(), "the operation never ends");
    }
    c.finished(id).unwrap().result.clone()
}

/// Two copies, each block written by client 0; client 1 then wrote
/// another file twenty times, so that its counter is far ahead.
fn ahead(c: &mut Cluster, v1: &[u8]) -> u64 {
    let f = create(c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let g = create(c, 1, "/g", LayoutSpec::mirrored(U, 1));
    wr(c, 0, f.inode, 0, v1).unwrap();
    open(c, 1, "/m");
    for i in 0..20 {
        wr(c, 1, g.inode, 0, &[i; 10]).unwrap();
    }
    f.inode
}

#[test]
fn a_failed_write_never_comes_back_over_a_later_acknowledged_one() {
    let mut c = fault_cluster(2);
    let v1 = data(U, 50);
    let inode = ahead(&mut c, &v1);
    // The repair client is busy: target 1's rebuild waits behind its reads.
    for _ in 0..60 {
        c.submit(
            0,
            Op::Read {
                inode,
                offset: 0,
                len: U,
            },
        );
    }
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(1));
    // Client 1 writes 100 bytes, at a high version; target 0 drops before
    // they reach it, and target 1 cannot apply a part of a block it has
    // not based: the write fails.
    let failed = data(100, 51);
    let id = c.submit(
        1,
        Op::Write {
            inode,
            offset: 10,
            data: failed.clone(),
        },
    );
    c.step();
    c.fault(Fault::Drop(0));
    assert_eq!(finish(&mut c, id), Err(FsError::Unavailable));
    c.fault(Fault::Restore(0));
    // Client 0, whose counter is low, then writes the block whole: its
    // version must be the newer, or the failed bytes win later.
    let v2 = data(U, 52);
    assert_eq!(wr(&mut c, 0, inode, 0, &v2), Ok(Answer::Done));
    c.run();
    assert_eq!(states(&c), [TargetState::Online; 2]);
    assert_eq!(judge_ok(&read(&mut c, 0, inode, 0, U), &v2, &[&v1]), None);
    for t in 0..2u16 {
        let mut d = c.clone();
        d.fault(Fault::Drop(t));
        let r = read(&mut d, 0, inode, 0, U);
        assert_eq!(
            r.as_deref(),
            Ok(&v2[..]),
            "with {t} down: no failed bytes on top"
        );
    }
}

/// Whether the two copies of block 0 hold the same version and bytes.
fn converged(c: &Cluster, inode: u64) -> bool {
    let key = BlockKey {
        inode,
        object: 0,
        block: 0,
    };
    c.disk(0).version(key) == c.disk(1).version(key) && c.disk(0).peek(key) == c.disk(1).peek(key)
}

#[test]
fn copies_converge_after_a_write_durable_on_one_and_failed() {
    let mut c = fault_cluster(2);
    let v1 = data(U, 60);
    let inode = mirror4(&mut c, &v1);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(1));
    let a = data(U, 61);
    let key = BlockKey {
        inode,
        object: 0,
        block: 0,
    };
    let mut found = 0;
    for k in 1..400u64 {
        // Target 0 drops once its disk holds the write, before the reply.
        let mut d = c.clone();
        let id = d.submit(
            0,
            Op::Write {
                inode,
                offset: 0,
                data: a.clone(),
            },
        );
        steps(&mut d, k);
        if d.finished(id).is_some() || d.disk(0).version(key) == c.disk(0).version(key) {
            continue;
        }
        let holds = |d: &Cluster| {
            d.disk(0)
                .durable(key, d.now())
                .is_some_and(|b| b[..b.len() - 4] == a[..])
        };
        while d.finished(id).is_none() && !holds(&d) {
            d.run_until(d.now() + std::time::Duration::from_micros(1));
        }
        if d.finished(id).is_some() {
            continue;
        }
        d.fault(Fault::Drop(0));
        if finish(&mut d, id).is_ok() {
            continue; // the reply was already on its way
        }
        d.fault(Fault::Restore(1));
        d.run();
        d.fault(Fault::Restore(0));
        d.run();
        assert_eq!(states(&d), [TargetState::Online; 2]);
        assert!(
            converged(&d, inode),
            "k = {k}: the copies differ once all is quiet"
        );
        // Either write may be read, the same from both copies.
        let both = read(&mut d, 0, inode, 0, U).unwrap();
        assert!(both == v1 || both == a, "k = {k}");
        assert_eq!(
            alone(&d, inode, 0).map(|b| b[..U as usize].to_vec()),
            Ok(both.clone())
        );
        wr(&mut d, 1, inode, 1000, &[9; 10]).unwrap();
        assert!(
            converged(&d, inode),
            "k = {k}: a later write on different bases"
        );
        found += 1;
    }
    assert!(found > 0, "no event left the write durable on 0 and failed");
}

#[test]
fn a_write_only_a_copy_not_confirmed_took_is_not_done() {
    // Target 1 is back but not confirmed (its rebuild waits behind the
    // repair client's reads), and target 0 drops: a write that reaches
    // target 1 alone is refused there, and is not done.
    let mut c = fault_cluster(2);
    let v1 = data(U, 62);
    let inode = mirror4(&mut c, &v1);
    open(&mut c, 1, "/m");
    for _ in 0..60 {
        c.submit(
            0,
            Op::Read {
                inode,
                offset: 0,
                len: U,
            },
        );
    }
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(1));
    c.fault(Fault::Drop(0));
    assert_eq!(
        wr(&mut c, 1, inode, 10, &[1; 100]),
        Err(FsError::Unavailable)
    );
    // Nor a whole block on a blank disk.
    let mut c = fault_cluster(2);
    let inode = mirror4(&mut c, &v1);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(0));
    c.fault(Fault::Replace(1));
    assert_eq!(
        wr(&mut c, 1, inode, 0, &data(U, 63)),
        Err(FsError::Unavailable)
    );
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(judge_ok(&read(&mut c, 0, inode, 0, 4 * U), &v1, &[]), None);
}

#[test]
fn a_confirm_from_before_the_server_came_back_again_is_stale() {
    // A rebuild asks a server back from a fault for its versions and puts
    // the blocks it is behind on; the server drops and comes back again,
    // missing whatever was written meanwhile; then the rebuild's `Confirm`
    // arrives. It must not confirm: the server never planned the object
    // since it came back.
    let mut disk = Disk::new(DiskConfig::default());
    let mut server = Storage::new(0);
    assert_eq!(
        write_at(&mut server, &mut disk, 0, 5, &data(BLOCK, 64)),
        Msg::Ok
    );
    let mut server = Storage::back(0, false);
    let versions = Msg::Versions {
        inode: 9,
        object: 0,
    };
    assert_eq!(
        server.handle(versions, Time::ZERO, &mut disk).0,
        Msg::Held(vec![5])
    );
    let mut server = Storage::back(0, false);
    let confirm = Msg::Confirm {
        inode: 9,
        object: 0,
        versions: vec![5, 5],
    };
    assert_eq!(
        server.handle(confirm, Time::ZERO, &mut disk).0,
        Msg::Stale(0)
    );
    assert!(!server.current(9, 0));
}

#[test]
fn a_write_a_copy_refused_counts_against_later_ones() {
    // A server back from a fault refuses a part of block 0 at version 8:
    // it cannot base it yet. Another copy may have taken that write.
    let mut disk = Disk::new(DiskConfig::default());
    let mut server = Storage::new(0);
    assert_eq!(
        write_at(&mut server, &mut disk, 0, 5, &data(BLOCK, 65)),
        Msg::Ok
    );
    let mut server = Storage::back(0, false);
    let versions = Msg::Versions {
        inode: 9,
        object: 0,
    };
    assert_eq!(
        server.handle(versions, Time::ZERO, &mut disk).0,
        Msg::Held(vec![5])
    );
    let refused = write_at(&mut server, &mut disk, 10, 8, &[1; 4]);
    assert_eq!(refused, Msg::Error(FsError::Unavailable));
    // A whole block at an older version is stale: the client renumbers it
    // above 8, so that it wins over the refused write everywhere.
    let whole = data(BLOCK, 66);
    assert_eq!(
        write_at(&mut server, &mut disk, 0, 7, &whole),
        Msg::Stale(8)
    );
    // The rebuild bases block 0 at version 6, without the write at 8: a
    // part of it at 9 would be put on bytes that lack the write at 8.
    let put = Msg::Put {
        inode: 9,
        object: 0,
        first: 0,
        blocks: vec![(6, data(BLOCK, 67))],
    };
    assert_eq!(server.handle(put, Time::ZERO, &mut disk).0, Msg::Ok);
    assert_eq!(
        write_at(&mut server, &mut disk, 20, 9, &[2; 4]),
        Msg::Error(FsError::Unavailable),
        "a part of a block that lacks a write it refused"
    );
    // A whole block needs no old bytes.
    assert_eq!(write_at(&mut server, &mut disk, 0, 10, &whole), Msg::Ok);
}

#[test]
fn copies_that_all_lost_their_disks_confirm_nothing() {
    // Target 1's disk is replaced, and its rebuild has copied some units
    // when target 0's disk is replaced too. Neither can say how far the
    // object was written: the units neither holds must not read as zeros.
    let mut c = fault_cluster(2);
    let v1 = data(4 * U, 31);
    let inode = mirror4(&mut c, &v1);
    c.fault(Fault::Replace(1));
    let all = (4 * U / BLOCK) as usize;
    loop {
        let held = c
            .disk(1)
            .versions(inode, 0)
            .iter()
            .filter(|&&v| v > 0)
            .count();
        if held > 0 {
            assert!(held < all, "the rebuild copied everything at once");
            break;
        }
        assert!(c.step(), "the rebuild never copied anything");
    }
    c.fault(Fault::Replace(0));
    c.run();
    for unit in 0..4 {
        assert_eq!(
            read(&mut c, 0, inode, unit * U, U),
            Err(FsError::Unavailable),
            "unit {unit}: what no copy holds is not zeros"
        );
    }
}

#[test]
fn a_write_sent_again_after_a_stale_report_is_reported_again() {
    let mut c = fault_cluster(2);
    let v1 = data(U, 53);
    let inode = ahead(&mut c, &v1);
    // As in the test above: client 1's write fails, and is reported to
    // the metadata server at its high version.
    for _ in 0..60 {
        c.submit(
            0,
            Op::Read {
                inode,
                offset: 0,
                len: U,
            },
        );
    }
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(1));
    let id = c.submit(
        1,
        Op::Write {
            inode,
            offset: 10,
            data: data(100, 54),
        },
    );
    c.step();
    c.fault(Fault::Drop(0));
    assert_eq!(finish(&mut c, id), Err(FsError::Unavailable));
    c.fault(Fault::Restore(0));
    c.run();
    // Target 1 down: client 0's write reaches target 0 alone. Its report
    // is Stale (the failed write's version is higher), so the write is
    // sent again, and must then be reported again.
    c.fault(Fault::Drop(1));
    let v2 = data(U, 55);
    assert_eq!(wr(&mut c, 0, inode, 0, &v2), Ok(Answer::Done));
    // Target 1 comes back while target 0 is down: it must not take its
    // older copy as current, and copy it over target 0's when it returns.
    c.fault(Fault::Drop(0));
    c.fault(Fault::Restore(1));
    c.run();
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(states(&c), [TargetState::Online; 2]);
    assert_eq!(
        read(&mut c, 0, inode, 0, U).as_deref(),
        Ok(&v2[..]),
        "the acknowledged write, not the older copy"
    );
}

#[test]
fn a_busy_writer_does_not_leave_a_copy_behind() {
    // Target 1 drops and returns; one client writes 20 small parts of the
    // object back to back while it is rebuilt. Each is refused by target 1,
    // taken by target 0, and makes the rebuild's Confirm Stale: the rebuild
    // goes round again until the writes pause, and then confirms.
    let mut c = Cluster::new(ClusterConfig {
        targets: 2,
        clients: 3,
        max_events: 2_000_000,
        ..ClusterConfig::default()
    });
    let f = create(&mut c, 2, "/m", LayoutSpec::mirrored(U, 1));
    let mut last = data(4 * U, 20);
    assert_eq!(wr(&mut c, 2, f.inode, 0, &last), Ok(Answer::Done));
    close(&mut c, 2, f.inode);
    open(&mut c, 1, "/m");
    c.fault(Fault::Drop(1));
    c.fault(Fault::Restore(1));
    for n in 0..20u64 {
        let off = (n * 7919) % (4 * U - 50);
        let bytes = data(50, 100 + n);
        assert_eq!(wr(&mut c, 1, f.inode, off, &bytes), Ok(Answer::Done));
        last[off as usize..(off + 50) as usize].copy_from_slice(&bytes);
    }
    c.run();
    assert_eq!(states(&c), [TargetState::Online; 2]);
    assert!(c.storage(1).current(f.inode, 0), "target 1 left behind");
    for b in 0..4 {
        let key = BlockKey {
            inode: f.inode,
            object: 0,
            block: b,
        };
        assert_eq!(c.disk(0).version(key), c.disk(1).version(key), "block {b}");
        assert_eq!(c.disk(0).peek(key), c.disk(1).peek(key), "block {b}");
    }
    c.fault(Fault::Drop(0));
    assert_eq!(
        read(&mut c, 1, f.inode, 0, 4 * U).as_deref(),
        Ok(&last[..]),
        "one target down, nothing replaced"
    );
}

#[test]
fn a_confirmed_copy_is_kept_when_another_file_on_its_disk_is_lost() {
    // Target 0's disk is replaced: its rebuild confirms the mirror, but an
    // unprotected file on it is lost, so the disk stays blank. The mirror
    // stays vouched for on it: after target 0 drops, target 1's disk is
    // replaced and target 0 returns, the mirror is read from target 0.
    let mut c = fault_cluster(2);
    let m = create(&mut c, 0, "/m", LayoutSpec::mirrored(U, 1));
    let v1 = data(4 * U, 80);
    assert_eq!(wr(&mut c, 0, m.inode, 0, &v1), Ok(Answer::Done));
    close(&mut c, 0, m.inode);
    let s = create(&mut c, 0, "/s", LayoutSpec::striped(U, 1));
    assert_eq!(wr(&mut c, 0, s.inode, 0, &data(U, 81)), Ok(Answer::Done));
    close(&mut c, 0, s.inode);
    open(&mut c, 1, "/m");
    let t0 = s.layout.unwrap().targets[0];
    let t1 = 1 - t0;
    c.fault(Fault::Replace(t0));
    c.run();
    assert!(c.disk(t0).blank(), "a file on it is lost");
    assert!(c.storage(t0).current(m.inode, 0));
    c.fault(Fault::Drop(t0));
    c.fault(Fault::Replace(t1));
    c.run();
    c.fault(Fault::Restore(t0));
    c.run();
    assert_eq!(states(&c), [TargetState::Online; 2]);
    assert_eq!(read(&mut c, 1, m.inode, 0, 4 * U).as_deref(), Ok(&v1[..]));
    let v2 = data(4 * U, 82);
    assert_eq!(wr(&mut c, 1, m.inode, 0, &v2), Ok(Answer::Done));
    assert_eq!(read(&mut c, 1, m.inode, 0, 4 * U).as_deref(), Ok(&v2[..]));
}
