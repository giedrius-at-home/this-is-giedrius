//! Milestone 5: mirrors, failover and resync. `cargo test --test m5_mirror`

mod common;

use common::{MIB, assert_bytes, assert_holds, close, create, data, read, write};
use mini_pfs::{Answer, Cluster, Fault, FsError, LayoutSpec, Op, Rebuilt, TargetState};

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
}

#[test]
fn reads_go_on_when_a_target_drops() {
    let mut c = common::cluster(8, 2);
    let f = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 2));
    let bytes = data(4 * MIB, 2);
    write(&mut c, 0, f.inode, 0, &bytes);
    close(&mut c, 0, f.inode);
    common::open(&mut c, 1, "/m");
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
    // And a write goes on with one copy of object 0.
    let more = data(MIB, 3);
    write(&mut c, 1, f.inode, 4 * MIB, &more);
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
        c.call(
            0,
            Op::Write {
                inode: f.inode,
                offset: 2 * MIB,
                data: vec![1; 10]
            }
        ),
        Err(FsError::Unavailable)
    );
    // A mirror with both copies of a piece down fails too.
    let g = create(&mut c, 0, "/m", LayoutSpec::mirrored(MIB, 1));
    let both = g.layout.unwrap().targets;
    c.fault(Fault::Drop(both[0]));
    c.fault(Fault::Drop(both[1]));
    assert_eq!(
        c.call(
            0,
            Op::Write {
                inode: g.inode,
                offset: 0,
                data: vec![1; 10]
            }
        ),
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
    common::open(&mut c, 1, "/m");
    c.fault(Fault::Restore(0));
    assert_eq!(c.state(0), TargetState::Syncing);
    // A read while it syncs must not use target 0's stale copy.
    assert_eq!(
        read(&mut c, 1, f.inode, 0, 4 * MIB).unwrap(),
        new,
        "read from a syncing target"
    );
    c.run();
    assert_eq!(
        c.state(0),
        TargetState::Online,
        "online once the rebuild succeeds"
    );
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 1,
            bytes: 2 * MIB,
            lost: 0,
            unprotected: 0,
        }))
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
    // Object 0 of the mirror: stripes 0 and 4, 2 MiB. The striped file
    // cannot be rebuilt, and does not keep the target from being online.
    assert_eq!(
        last_rebuild(&c),
        Ok(Answer::Rebuilt(Rebuilt {
            files: 1,
            bytes: 2 * MIB,
            lost: 0,
            unprotected: 1,
        }))
    );
    assert_eq!(c.state(0), TargetState::Online);
    let mut object0 = bytes[..MIB as usize].to_vec();
    object0.extend_from_slice(&bytes[4 * MIB as usize..5 * MIB as usize]);
    assert_holds(&c, 0, m.inode, 0, &object0);
    c.fault(Fault::Drop(1));
    common::open(&mut c, 0, "/m");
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
    for _ in 0..after {
        c.step();
    }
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
    common::open(&mut c, 0, "/m");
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
fn a_stale_copy_is_never_brought_back_online() {
    let mut c = common::cluster(8, 2);
    let (old, new) = (data(MIB, 30), data(MIB, 31));
    let inode = pair(&mut c, &old);
    // Target 0 misses the new bytes; then target 1, which has them, drops.
    c.fault(Fault::Drop(0));
    common::open(&mut c, 0, "/m");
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
        "the rebuild of target 0 had no source"
    );
    assert_eq!(c.state(0), TargetState::NeedsResync);
    common::open(&mut c, 1, "/m");
    assert_eq!(
        read(&mut c, 1, inode, 0, MIB),
        Err(FsError::Unavailable),
        "a read must not give the old bytes of a stale copy"
    );
    // The newer copy comes back: it is kept, and target 0 resynced from it.
    c.fault(Fault::Restore(1));
    c.run();
    assert_eq!(c.state(1), TargetState::Online);
    assert_eq!(c.state(0), TargetState::Online, "resynced once 1 was back");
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
        "the rebuild sizes the object from its other copy"
    );
    assert_eq!(c.state(0), TargetState::Online);
    assert_eq!(
        read(&mut c, 0, f.inode, 0, 2 * MIB).unwrap(),
        bytes,
        "before close"
    );
    close(&mut c, 0, f.inode);
    common::open(&mut c, 0, "/m");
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
fn a_write_during_a_resync_reaches_the_syncing_copy() {
    let mut c = common::cluster(8, 2);
    let first = data(8 * MIB, 33);
    let inode = pair(&mut c, &first);
    c.fault(Fault::Drop(0));
    c.fault(Fault::Restore(0));
    // Let the rebuild learn the object's length, then write past it.
    let now = c.now();
    c.run_until(now + std::time::Duration::from_millis(2));
    assert_eq!(
        c.state(0),
        TargetState::Syncing,
        "the rebuild is still running"
    );
    common::open(&mut c, 1, "/m");
    let more = data(MIB, 34);
    write(&mut c, 1, inode, 8 * MIB, &more);
    c.run();
    assert_eq!(c.state(0), TargetState::Online);
    let mut whole = first.clone();
    whole.extend_from_slice(&more);
    assert_holds(&c, 0, inode, 0, &whole);
}

#[test]
fn a_replaced_disk_with_its_other_copy_down_is_lost() {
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
        }))
    );
    assert_eq!(c.state(0), TargetState::NeedsResync);
    // Target 1 comes back with the only copy, and target 0 is filled from it.
    c.fault(Fault::Restore(1));
    c.run();
    assert_eq!(c.state(0), TargetState::Online);
    assert_holds(&c, 0, inode, 0, &data(MIB, 35));
}
