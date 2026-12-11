//! Milestone 6: Reed-Solomon over GF(2⁸). `cargo test --test m6_erasure`

mod common;

use common::{
    KIB, assert_holds, close, create, data, fault_cluster, judge, judge_ok, open, read, rebuilds,
    states, sweep, write,
};
use mini_pfs::erasure::{gf_exp, gf_inv, gf_log, gf_mul, invert};
use mini_pfs::{
    Answer, BlockKey, Cluster, ClusterConfig, Code, Fault, FsError, Layout, LayoutSpec, Op, OpId,
    Rebuilt, Rng, TargetState, Time,
};

/// Multiplication the slow way: carry-less, then reduced by 0x11D.
fn slow_mul(a: u8, b: u8) -> u8 {
    let mut product: u16 = 0;
    for bit in 0..8 {
        if b & (1 << bit) != 0 {
            product ^= u16::from(a) << bit;
        }
    }
    for bit in (8..16).rev() {
        if product & (1 << bit) != 0 {
            product ^= 0x11D << (bit - 8);
        }
    }
    product as u8
}

#[test]
fn the_field_is_gf_256_on_0x11d() {
    assert_eq!(
        gf_mul(0x80, 0x02),
        0x1D,
        "x⁷ · x wraps round the polynomial"
    );
    assert_eq!(gf_mul(0x53, 0xCA), 0x8F, "the lesson's worked product");
    assert_eq!((gf_log(0x53), gf_log(0xCA)), (206, 73), "the lesson's logs");
    assert_eq!(gf_exp(0), 1);
    assert_eq!(gf_exp(8), 0x1D);
    assert_eq!(gf_exp(255), 1, "2²⁵⁵ = 1");
    let mut seen = [false; 256];
    for i in 0..255 {
        let x = gf_exp(i);
        assert!(!seen[usize::from(x)], "2^{i} came round early");
        seen[usize::from(x)] = true;
        assert_eq!(usize::from(gf_log(x)), i);
    }
    for a in 0..=255u8 {
        for b in 0..=255u8 {
            assert_eq!(gf_mul(a, b), slow_mul(a, b), "{a:#04x} · {b:#04x}");
        }
        if a != 0 {
            assert_eq!(gf_mul(a, gf_inv(a)), 1, "{a:#04x} times its inverse");
        }
    }
}

fn hex_rows(code: &Code) -> Vec<Vec<u8>> {
    code.matrix()[code.k()..].to_vec()
}

#[test]
fn the_coding_matrix_is_plank_and_dings() {
    let code = Code::new(4, 2);
    for (i, row) in code.matrix()[..4].iter().enumerate() {
        let mut unit = vec![0; 4];
        unit[i] = 1;
        assert_eq!(*row, unit, "the top is the identity");
    }
    assert_eq!(
        hex_rows(&code),
        [vec![0x1B, 0x1C, 0x12, 0x14], vec![0x1C, 0x1B, 0x14, 0x12]],
        "the lesson's 4 + 2 rows"
    );
    assert_eq!(hex_rows(&Code::new(2, 2)), [vec![3, 2], vec![2, 3]]);
    assert_eq!(
        hex_rows(&Code::new(3, 4)),
        [
            vec![1, 1, 1],
            vec![0x0F, 0x08, 0x06],
            vec![0x0E, 0x09, 0x06],
            vec![0x0E, 0x08, 0x07]
        ]
    );
}

#[test]
fn learn_raid_well() {
    // The lesson's example: "Learn RAID well!" as four units of four bytes.
    let text = b"Learn RAID well!";
    let units: Vec<&[u8]> = text.chunks(4).collect();
    let parity = Code::new(4, 2).encode(&units);
    assert_eq!(
        parity,
        [vec![0x87, 0x86, 0x3D, 0x7E], vec![0x81, 0xB0, 0x11, 0x0E]]
    );
}

/// Every set of `lost` units out of `n`, as bit masks.
fn masks(n: usize, most: usize) -> Vec<u32> {
    (0..1u32 << n)
        .filter(|m| m.count_ones() as usize <= most)
        .collect()
}

#[test]
fn any_k_units_give_the_data_back() {
    for (k, m) in [(1, 1), (2, 2), (3, 4), (4, 2), (5, 3), (6, 3), (10, 4)] {
        let code = Code::new(k, m);
        let units: Vec<Vec<u8>> = (0..k).map(|j| data(37, (k * 100 + j) as u64)).collect();
        let refs: Vec<&[u8]> = units.iter().map(Vec::as_slice).collect();
        let parity = code.encode(&refs);
        assert_eq!(parity.len(), m);
        let all: Vec<&[u8]> = refs
            .iter()
            .copied()
            .chain(parity.iter().map(Vec::as_slice))
            .collect();
        for lost in masks(k + m, k + m) {
            let alive: Vec<Option<&[u8]>> = all
                .iter()
                .enumerate()
                .map(|(s, u)| (lost & (1 << s) == 0).then_some(*u))
                .collect();
            let result = code.decode(&alive);
            if lost.count_ones() as usize <= m {
                assert_eq!(result.as_ref(), Ok(&units), "{k} + {m}, lost {lost:#b}");
            } else {
                assert_eq!(
                    result,
                    Err(FsError::Unavailable),
                    "{k} + {m}, lost {lost:#b}: fewer than k"
                );
            }
        }
    }
}

#[test]
fn gauss_jordan_inverts_or_says_it_cannot() {
    let a = vec![vec![0x1B, 0x1C], vec![0x1C, 0x1B]];
    let inv = invert(&a).expect("invertible");
    for (i, row) in a.iter().enumerate() {
        for (j, (p, q)) in inv[0].iter().zip(&inv[1]).enumerate() {
            let x = gf_mul(row[0], *p) ^ gf_mul(row[1], *q);
            assert_eq!(x, u8::from(i == j), "A × A⁻¹ at ({i}, {j})");
        }
    }
    assert_eq!(
        invert(&[vec![2, 4], vec![1, 2]]),
        None,
        "row 0 is 2 × row 1"
    );
    assert_eq!(invert(&[vec![0]]), None);
    // A zero on the diagonal that a swap of rows fixes.
    assert!(invert(&[vec![0, 1], vec![1, 0]]).is_some());
}

// ---- Through the cluster -------------------------------------------------

const S: u64 = 64 * KIB;

/// A 4 + 2 file of 64 KiB units on targets 0 to 5, `rows` rows written,
/// closed. Gives the cluster, the inode and the bytes.
fn ec_file(rows: u64, clients: u16) -> (Cluster, u64, Vec<u8>, Layout) {
    let mut c = common::cluster(8, clients);
    let f = create(&mut c, 0, "/ec", LayoutSpec::erasure(S, 4, 2));
    let layout = f.layout.clone().unwrap();
    assert_eq!(layout.targets, [0, 1, 2, 3, 4, 5]);
    let bytes = data(rows * 4 * S, 20);
    write(&mut c, 0, f.inode, 0, &bytes);
    close(&mut c, 0, f.inode);
    common::open(&mut c, 0, "/ec");
    (c, f.inode, bytes, layout)
}

/// What shard `s` holds for a file of whole rows.
fn shard(bytes: &[u8], s: usize) -> Vec<u8> {
    let code = Code::new(4, 2);
    let mut out = Vec::new();
    for row in bytes.chunks((4 * S) as usize) {
        let units: Vec<&[u8]> = row.chunks(S as usize).collect();
        if s < 4 {
            out.extend_from_slice(units[s]);
        } else {
            out.extend_from_slice(&code.encode(&units)[s - 4]);
        }
    }
    out
}

#[test]
fn shards_hold_data_and_parity() {
    let (c, inode, bytes, _) = ec_file(3, 1);
    for s in 0..6u16 {
        assert_holds(&c, s, inode, s, &shard(&bytes, usize::from(s)));
    }
    assert_eq!(c.stats().sent("write"), 6, "one Write to each shard");
}

#[test]
fn writes_start_on_a_row_and_are_padded_to_rows() {
    let (mut c, inode, bytes, _) = ec_file(2, 2);
    for offset in [1, S, 4 * S - 1, 4 * S + S] {
        assert_eq!(
            c.call(
                0,
                Op::Write {
                    inode,
                    offset,
                    data: vec![1; 10]
                }
            ),
            Err(FsError::Misaligned),
            "a write at {offset}"
        );
    }
    // Ten bytes at the start of row 2: padded to a whole row.
    write(&mut c, 0, inode, 8 * S, b"0123456789");
    let mut padded = bytes.clone();
    padded.extend_from_slice(b"0123456789");
    padded.resize((12 * S) as usize, 0);
    for s in 0..6u16 {
        assert_holds(&c, s, inode, s, &shard(&padded, usize::from(s)));
    }
    assert_eq!(
        read(&mut c, 0, inode, 8 * S, 100).unwrap(),
        b"0123456789",
        "the size is the unpadded end"
    );
    assert_eq!(
        c.call(0, Op::Glimpse { inode }),
        Ok(Answer::Size(12 * S)),
        "the glimpse sees whole rows"
    );
    close(&mut c, 0, inode);
    assert_eq!(common::open(&mut c, 1, "/ec").size, 8 * S + 10);
}

#[test]
fn reads_survive_any_two_lost_targets() {
    let (c, inode, bytes, _) = ec_file(4, 1);
    for lost in masks(6, 3) {
        let mut c = c.clone();
        for t in 0..6 {
            if lost & (1 << t) != 0 {
                c.fault(Fault::Drop(t));
            }
        }
        // A range that straddles rows and units.
        let (at, len) = (S + 100, 9 * S);
        let got = read(&mut c, 0, inode, at, len);
        if lost.count_ones() <= 2 {
            assert_eq!(
                got.unwrap(),
                bytes[at as usize..(at + len) as usize],
                "targets {lost:#08b} down"
            );
        } else {
            assert_eq!(
                got,
                Err(FsError::Unavailable),
                "three targets {lost:#08b} down"
            );
        }
    }
}

#[test]
fn a_degraded_read_reads_k_shards() {
    let (mut c, inode, bytes, _) = ec_file(4, 1);
    c.fault(Fault::Drop(1));
    let before = reads(&c);
    assert_eq!(read(&mut c, 0, inode, 0, 16 * S).unwrap(), bytes);
    // Shard 1 is known to be down: the read goes straight to 0, 2, 3, 4.
    assert_eq!(reads(&c) - before, 4);
}

/// Replaces target `t` and runs its rebuild; gives the report, the Read
/// requests and the bytes the storage servers sent while it ran.
fn rebuild(c: &mut Cluster, t: u16) -> (Rebuilt, u64, u64) {
    let before = reads(c);
    let sent = c.stats().storage_to_client;
    c.fault(Fault::Replace(t));
    c.run();
    let report = match &c.log().last().unwrap().result {
        Ok(Answer::Rebuilt(r)) => *r,
        other => panic!("the rebuild of {t}: {other:?}"),
    };
    (
        report,
        reads(c) - before,
        c.stats().storage_to_client - sent,
    )
}

#[test]
fn a_rebuild_reads_k_units_for_each_unit_it_writes() {
    for t in 0..6u16 {
        let (mut c, inode, bytes, _) = ec_file(8, 1);
        let (report, reads, sent) = rebuild(&mut c, t);
        assert_eq!(
            report,
            Rebuilt {
                files: 1,
                bytes: 8 * S,
                lost: 0,
                unprotected: 0,
            },
            "shard {t}"
        );
        assert_eq!(reads, 4 * 8, "shard {t}: 4 reads for each of 8 units");
        // Each read brings back one unit and a frame's few bytes.
        assert!(
            (32 * S..32 * S + 32 * 64).contains(&sent),
            "shard {t}: {sent} bytes read"
        );
        assert_holds(&c, t, inode, t, &shard(&bytes, usize::from(t)));
    }
}

#[test]
fn a_corrupt_survivor_costs_one_more_read_and_is_not_used() {
    let (mut c, inode, bytes, _) = ec_file(8, 1);
    // A bit flips in unit 3 of shard 1.
    assert!(c.disk_mut(1).damage(
        BlockKey {
            inode,
            object: 1,
            block: 3
        },
        1000
    ));
    let (report, reads, _) = rebuild(&mut c, 0);
    assert_eq!(
        report,
        Rebuilt {
            files: 1,
            bytes: 8 * S,
            lost: 0,
            unprotected: 0,
        }
    );
    assert_eq!(
        reads,
        4 * 8 + 1,
        "shard 5 asked for unit 3 instead of shard 1"
    );
    assert_holds(&c, 0, inode, 0, &shard(&bytes, 0));
    // And a read of that unit, degraded, decodes round the damage.
    c.fault(Fault::Drop(2));
    assert_eq!(
        read(&mut c, 0, inode, 12 * S, 4 * S).unwrap(),
        bytes[(12 * S) as usize..(16 * S) as usize]
    );
}

#[test]
fn a_mirror_and_four_plus_two_rebuild_with_different_costs() {
    // The same 1 MiB of data per lost target: a mirror reads it once, 4 + 2
    // reads it four times. (The measure in the README does this at scale.)
    let (mut ec, _, _, _) = ec_file(16, 1);
    let (ec_report, _, ec_sent) = rebuild(&mut ec, 0);
    let mut m = common::cluster(8, 1);
    let f = create(&mut m, 0, "/m", LayoutSpec::mirrored(S, 4));
    write(&mut m, 0, f.inode, 0, &data(64 * S, 21));
    close(&mut m, 0, f.inode);
    let (m_report, _, m_sent) = rebuild(&mut m, 0);
    assert_eq!(ec_report.bytes, 16 * S);
    assert_eq!(m_report.bytes, 16 * S);
    assert!(
        (4 * m_sent - 4 * KIB..4 * m_sent + 4 * KIB).contains(&ec_sent),
        "{ec_sent} against {m_sent}"
    );
}

#[test]
fn a_write_with_three_shards_down_fails() {
    let (mut c, inode, _, _) = ec_file(1, 1);
    for t in [0, 2, 4] {
        c.fault(Fault::Drop(t));
    }
    assert_eq!(
        c.call(
            0,
            Op::Write {
                inode,
                offset: 4 * S,
                data: data(4 * S, 50),
            }
        ),
        Err(FsError::Unavailable)
    );
}

#[test]
fn a_corrupt_survivor_with_too_few_others_is_corrupt() {
    let (mut c, inode, _, _) = ec_file(4, 1);
    assert!(c.disk_mut(1).damage(
        BlockKey {
            inode,
            object: 1,
            block: 0
        },
        8
    ));
    c.fault(Fault::Drop(4));
    c.fault(Fault::Drop(5));
    // Unit 0 of shard 1 fails its CRC, and only shards 0, 2 and 3 are left.
    assert_eq!(read(&mut c, 0, inode, S, S), Err(FsError::Corrupt));
}

#[test]
fn a_syncing_shard_is_not_read() {
    // 32 rows, so that the rebuild runs long enough to read beside it.
    let (mut c, inode, _, _) = ec_file(32, 2);
    c.fault(Fault::Drop(0));
    // Every row written again while shard 0 is down: its units, as long
    // as the new ones, are stale.
    let new = data(32 * 4 * S, 51);
    write(&mut c, 0, inode, 0, &new);
    close(&mut c, 0, inode);
    c.fault(Fault::Restore(0));
    // Shard 0 is back and its rebuild has begun, far from the last rows: a
    // read of them must not take its stale units, but decode from 1 to 5.
    let now = c.now();
    c.run_until(now + std::time::Duration::from_millis(2));
    assert_eq!(c.state(0), TargetState::Syncing);
    common::open(&mut c, 1, "/ec");
    let last = 30 * 4 * S;
    assert_eq!(
        read(&mut c, 1, inode, last, 8 * S).unwrap(),
        new[last as usize..]
    );
}

/// The requests that read data from a storage server: `Read` and `Get`.
fn reads(c: &Cluster) -> u64 {
    c.stats().sent("read") + c.stats().sent("get")
}

// ---- Faults: a read gives the newest acknowledged bytes, or fails ---------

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

/// A 4 + 2 file of 2 rows on targets 0 to 5 of a six-target cluster,
/// written with `v1` by client 0.
fn ec6(c: &mut Cluster, v1: &[u8]) -> u64 {
    let f = create(c, 0, "/e", LayoutSpec::erasure(S, 4, 2));
    assert_eq!(f.layout.unwrap().targets, [0, 1, 2, 3, 4, 5]);
    wr(c, 0, f.inode, 0, v1).unwrap();
    f.inode
}

/// A read of the file in a copy of the cluster with `dropped` down.
fn without(c: &Cluster, inode: u64, dropped: &[u16], len: u64) -> Result<Vec<u8>, FsError> {
    let mut d = c.clone();
    for &t in dropped {
        d.fault(Fault::Drop(t));
    }
    read(&mut d, 0, inode, 0, len)
}

/// Shard `shard` drops and comes back; `k` events into its rebuild client
/// 1 rewrites both rows; then reads with that shard in use.
fn race_ec(k: u64, shard: u16) -> (bool, Option<String>) {
    let mut c = fault_cluster(6);
    let old = data(8 * S, 3);
    let inode = ec6(&mut c, &old);
    close(&mut c, 0, inode);
    open(&mut c, 1, "/e");
    c.fault(Fault::Drop(shard));
    c.fault(Fault::Restore(shard));
    for _ in 0..k {
        if !c.step() {
            break;
        }
    }
    let still = c.state(shard) == TargetState::Syncing;
    let new = data(8 * S, 4);
    let w = wr(&mut c, 1, inode, 0, &new);
    c.run();
    if w != Ok(Answer::Done) {
        return (still, Some(format!("the write gave {w:?}")));
    }
    let others: Vec<u16> = (0..6u16).filter(|&s| s != shard).take(2).collect();
    let mut d = c.clone();
    for &s in &others {
        d.fault(Fault::Drop(s));
    }
    let r = read(&mut d, 1, inode, 0, 8 * S);
    if let Some(e) = judge_ok(&r, &new, &[&old]) {
        return (still, Some(format!("with shards {others:?} down: {e}")));
    }
    let r = read(&mut c, 1, inode, 0, 8 * S);
    if let Some(e) = judge_ok(&r, &new, &[&old]) {
        return (
            still,
            Some(format!("all up: {e}; rebuilds {:?}", rebuilds(&c))),
        );
    }
    (still, None)
}

#[test]
fn a_write_racing_the_rebuild_of_a_shard_is_never_lost() {
    for shard in [0u16, 5] {
        sweep(&format!("shard {shard}"), |k| race_ec(k, shard));
    }
}

#[test]
fn a_decode_never_mixes_the_versions_of_a_row() {
    // A write of both rows; four targets drop while it is on its way, so
    // that some shards have the new rows and some the old.
    let mut traces = 0;
    for dropped in [[0u16, 1, 2, 3], [2, 3, 4, 5], [0, 2, 4, 5]] {
        let mut k = 0;
        loop {
            let mut c = fault_cluster(6);
            let (v1, v2) = (data(8 * S, 60), data(8 * S, 61));
            let inode = ec6(&mut c, &v1);
            let id = c.submit(
                0,
                Op::Write {
                    inode,
                    offset: 0,
                    data: v2.clone(),
                },
            );
            for _ in 0..k {
                c.step();
            }
            let running = c.finished(id).is_none();
            for &t in &dropped {
                c.fault(Fault::Drop(t));
            }
            c.run();
            let acked = c.finished(id).unwrap().result == Ok(Answer::Done);
            for &t in &dropped {
                c.fault(Fault::Restore(t));
                c.run();
            }
            let row0: Vec<u64> = (0..6u16)
                .map(|s| {
                    c.disk(s).version(BlockKey {
                        inode,
                        object: s,
                        block: 0,
                    })
                })
                .collect();
            if row0.iter().any(|&v| v != row0[0]) {
                traces += 1;
            }
            let (want, olds): (&[u8], Vec<&[u8]>) = if acked {
                (&v2, vec![&v1])
            } else {
                (&v1, vec![])
            };
            for pair in [[0u16, 1], [2, 3], [0, 5], [4, 5], [1, 4]] {
                let r = without(&c, inode, &pair, 8 * S);
                // A failed write may have left either version of each unit
                // (a data shard read directly), but a decode never gives a
                // unit that is neither.
                let either = |b: &Vec<u8>| {
                    b.chunks(S as usize)
                        .zip(v1.chunks(S as usize).zip(v2.chunks(S as usize)))
                        .all(|(u, (a, n))| u == a || u == n)
                };
                let ok =
                    judge(&r, want, &olds).is_none() || (!acked && r.as_ref().is_ok_and(either));
                assert!(
                    ok,
                    "{dropped:?} dropped {k} events into the write (acked {acked}), then {pair:?}: \
                     {:?}; versions {row0:?}",
                    judge(&r, want, &olds)
                );
            }
            if !running {
                break;
            }
            k += 1;
            assert!(k < 5000);
        }
    }
    assert!(
        traces > 0,
        "no offset left the shards with different versions"
    );
}

#[test]
fn three_shards_down_with_nothing_written_come_back() {
    let mut c = fault_cluster(6);
    let v1 = data(8 * S, 40);
    let inode = ec6(&mut c, &v1);
    close(&mut c, 0, inode);
    for t in [0u16, 1, 2] {
        c.fault(Fault::Drop(t));
        c.run_until(c.now() + std::time::Duration::from_millis(1));
    }
    for t in [0u16, 1, 2] {
        c.fault(Fault::Restore(t));
        c.run();
    }
    assert_eq!(states(&c), [TargetState::Online; 6]);
    open(&mut c, 1, "/e");
    assert_eq!(judge_ok(&read(&mut c, 1, inode, 0, 8 * S), &v1, &[]), None);
    for t in 0..3u16 {
        assert!(c.storage(t).current(inode, t), "shard {t} confirmed");
    }
}

#[test]
fn one_lost_file_does_not_lock_the_others_on_its_targets() {
    let mut c = fault_cluster(6);
    let m = create(&mut c, 0, "/m", LayoutSpec::mirrored(S, 1));
    let e = create(&mut c, 0, "/e", LayoutSpec::erasure(S, 4, 2));
    let (mv, ev) = (data(4 * S, 41), data(8 * S, 42));
    wr(&mut c, 0, m.inode, 0, &mv).unwrap();
    wr(&mut c, 0, e.inode, 0, &ev).unwrap();
    let mt = m.layout.unwrap().targets;
    let et = e.layout.unwrap().targets;
    let third = et.iter().copied().find(|t| !mt.contains(t)).unwrap();
    for t in [mt[0], mt[1], third] {
        c.fault(Fault::Drop(t));
        c.run_until(c.now() + std::time::Duration::from_millis(1));
    }
    for t in [mt[0], mt[1], third] {
        c.fault(Fault::Restore(t));
        c.run();
    }
    assert_eq!(states(&c), [TargetState::Online; 6]);
    assert_eq!(
        judge_ok(&read(&mut c, 0, m.inode, 0, 4 * S), &mv, &[]),
        None,
        "the mirror"
    );
    assert_eq!(
        judge_ok(&read(&mut c, 0, e.inode, 0, 8 * S), &ev, &[]),
        None,
        "the 4 + 2"
    );
}

#[test]
fn a_degraded_read_racing_a_write_reads_again() {
    // Shards 0 and 1 corrupt: a read of shard 0's unit is degraded; it
    // asks shards 1 to 4, and, shard 1 failing, shard 5 after them. A
    // write of the row started at each event of the read can land between
    // the two: the read then sees the row's versions split, reads again,
    // and gives one write's bytes.
    let (mut c, inode, v1, _) = ec_file(1, 2);
    common::open(&mut c, 1, "/ec");
    for s in 0..2 {
        let key = BlockKey {
            inode,
            object: s,
            block: 0,
        };
        assert!(c.disk_mut(s).damage(key, 1000));
    }
    let v2 = data(4 * S, 21);
    for k in 0..60 {
        let mut d = c.clone();
        let read = Op::Read {
            inode,
            offset: 0,
            len: S,
        };
        let r = d.submit(1, read);
        for _ in 0..k {
            d.step();
        }
        let w = d.submit(
            0,
            Op::Write {
                inode,
                offset: 0,
                data: v2.clone(),
            },
        );
        d.run();
        assert_eq!(d.finished(w).unwrap().result, Ok(Answer::Done), "{k}");
        match &d.finished(r).unwrap().result {
            Ok(Answer::Data(got)) => assert!(
                got[..] == v1[..S as usize] || got[..] == v2[..S as usize],
                "{k}: neither write"
            ),
            other => panic!("the write {k} events into the read: {other:?}"),
        }
    }
}

#[test]
fn a_newer_row_on_too_few_shards_is_unavailable_until_they_return() {
    // Shards 0 and 1 miss v2; then shard 2, which has it, drops: v2 is on
    // 3 shards only, v1 on 2.
    for order in [[2u16, 0, 1], [0, 1, 2]] {
        let mut c = fault_cluster(6);
        let v1 = data(8 * S, 30);
        let inode = ec6(&mut c, &v1);
        c.fault(Fault::Drop(0));
        c.fault(Fault::Drop(1));
        let v2 = data(8 * S, 31);
        wr(&mut c, 0, inode, 0, &v2).unwrap();
        c.fault(Fault::Drop(2));
        let mid = read(&mut c, 0, inode, 0, 8 * S);
        assert_eq!(judge(&mid, &v2, &[&v1]), None, "{order:?}: with three down");
        for t in order {
            c.fault(Fault::Restore(t));
            c.run();
            let r = read(&mut c, 0, inode, 0, 8 * S);
            assert_eq!(judge(&r, &v2, &[&v1]), None, "{order:?}: {t} back");
        }
        assert_eq!(states(&c), [TargetState::Online; 6], "{order:?}");
        assert_eq!(
            judge_ok(&read(&mut c, 0, inode, 0, 8 * S), &v2, &[&v1]),
            None
        );
        for pair in [[2u16, 3], [3, 4], [4, 5]] {
            let r = without(&c, inode, &pair, 8 * S);
            assert_eq!(judge_ok(&r, &v2, &[&v1]), None, "{order:?}: {pair:?} down");
        }
    }
}

#[test]
fn a_stale_shard_and_a_replaced_one_are_both_rebuilt() {
    let mut c = fault_cluster(6);
    let v1 = data(8 * S, 32);
    let inode = ec6(&mut c, &v1);
    c.fault(Fault::Drop(0));
    let v2 = data(8 * S, 33);
    wr(&mut c, 0, inode, 0, &v2).unwrap();
    c.fault(Fault::Replace(5));
    c.fault(Fault::Restore(0));
    c.run();
    assert_eq!(states(&c), [TargetState::Online; 6]);
    assert_eq!(
        judge_ok(&read(&mut c, 0, inode, 0, 8 * S), &v2, &[&v1]),
        None
    );
    let r = without(&c, inode, &[1, 2], 8 * S);
    assert_eq!(
        judge_ok(&r, &v2, &[&v1]),
        None,
        "decoded through shards 0 and 5"
    );
}

#[test]
fn a_stale_parity_shard_is_not_used() {
    let mut c = fault_cluster(6);
    let v1 = data(8 * S, 34);
    let inode = ec6(&mut c, &v1);
    c.fault(Fault::Drop(5));
    let v2 = data(8 * S, 35);
    wr(&mut c, 0, inode, 0, &v2).unwrap();
    c.fault(Fault::Restore(5));
    c.fault(Fault::Drop(0));
    c.fault(Fault::Drop(1));
    let r = read(&mut c, 0, inode, 0, 8 * S);
    assert_eq!(judge(&r, &v2, &[&v1]), None, "shard 5 not yet rebuilt");
    c.run();
    assert_eq!(judge(&read(&mut c, 0, inode, 0, 8 * S), &v2, &[&v1]), None);
    for t in [0u16, 1] {
        c.fault(Fault::Restore(t));
        c.run();
    }
    assert_eq!(states(&c), [TargetState::Online; 6]);
    assert_eq!(
        judge_ok(&without(&c, inode, &[0, 1], 8 * S), &v2, &[&v1]),
        None
    );
}

// ---- A random model: faults, writes and reads at random -------------------

/// A write as the model saw it: its bytes (an erasure-coded write's padded
/// to whole rows), when it began and ended, and whether it succeeded.
#[derive(Clone, Debug)]
struct WRec {
    file: usize,
    off: u64,
    bytes: Vec<u8>,
    start: Time,
    end: Time,
    ok: bool,
}

/// A read as the model saw it. `cutoff`: for a read in a copy of the
/// cluster, the moment of the copy; no write ending after it is in it.
#[derive(Clone, Debug)]
struct RRec {
    file: usize,
    off: u64,
    got: Vec<u8>,
    start: Time,
    end: Time,
    cutoff: Option<Time>,
}

/// What is wrong with a read, if anything. Cut at every write's ends and
/// every 64 KiB, each segment must be, whole, the bytes of one write that
/// covers it and began before the read ended, and that no acknowledged
/// write supersedes: one that began after it ended and ended before the
/// read began. A failed write ends when it failed: its bytes never come
/// back over a write acknowledged after that. The first write of each
/// file covers every byte.
fn judge_read(ws: &[WRec], r: &RRec) -> Option<String> {
    let (a0, b0) = (r.off, r.off + r.got.len() as u64);
    let end_of = |w: &WRec| w.off + w.bytes.len() as u64;
    let rel: Vec<&WRec> = ws
        .iter()
        .filter(|w| w.file == r.file && w.off < b0 && end_of(w) > a0 && w.start < r.end)
        .filter(|w| r.cutoff.is_none_or(|t| w.end <= t))
        .collect();
    let mut cuts = vec![a0, b0];
    for w in &rel {
        cuts.extend([w.off.clamp(a0, b0), end_of(w).clamp(a0, b0)]);
    }
    cuts.extend((a0 / S + 1..).map(|i| i * S).take_while(|&x| x < b0));
    cuts.sort_unstable();
    cuts.dedup();
    for seg in cuts.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        let cov: Vec<&WRec> = rel
            .iter()
            .copied()
            .filter(|w| w.off <= a && end_of(w) >= b)
            .collect();
        let got = &r.got[(a - a0) as usize..(b - a0) as usize];
        let live = |w: &WRec| {
            !cov.iter()
                .any(|w2| w2.ok && w2.start > w.end && w2.end < r.start)
        };
        fn of(w: &WRec, a: u64, b: u64) -> &[u8] {
            &w.bytes[(a - w.off) as usize..(b - w.off) as usize]
        }
        if !cov.iter().any(|w| live(w) && of(w, a, b) == got) {
            let older = cov.iter().any(|w| of(w, a, b) == got);
            return Some(format!(
                "file {} bytes {a}..{b} of a read {}+{} ({}..{}): {}",
                r.file,
                r.off,
                r.got.len(),
                r.start,
                r.end,
                if older {
                    "the bytes of a superseded write"
                } else if got.iter().all(|&x| x == 0) {
                    "zeros"
                } else {
                    "bytes of no one write"
                }
            ));
        }
    }
    None
}

/// The regime of a run.
#[derive(Clone, Copy, Debug)]
struct Regime {
    name: &'static str,
    rate: f64,
    max_down: usize,
    replace: bool,
    writers: u16,
    /// A writer now and then sends 20 small writes back to back.
    burst: bool,
}

const REGIMES: [Regime; 4] = [
    // A: one target down at most, no disk replaced, and bursts of small
    // writes racing the rebuilds. Nothing may fail.
    Regime {
        name: "A",
        rate: 0.03,
        max_down: 1,
        replace: false,
        writers: 2,
        burst: true,
    },
    Regime {
        name: "B",
        rate: 0.03,
        max_down: 3,
        replace: false,
        writers: 3,
        burst: false,
    },
    Regime {
        name: "C",
        rate: 0.03,
        max_down: 3,
        replace: true,
        writers: 2,
        burst: false,
    },
    // D: one writer, faults often, disks replaced.
    Regime {
        name: "D",
        rate: 0.06,
        max_down: 2,
        replace: true,
        writers: 1,
        burst: false,
    },
];

/// The two files' sizes: a mirror of 24 units, a 4 + 2 file of 6 rows.
const CAPS: [u64; 2] = [24 * S, 24 * S];

#[derive(Clone, Debug)]
enum Pend {
    Write {
        file: usize,
        off: u64,
        bytes: Vec<u8>,
    },
    Read {
        file: usize,
        off: u64,
    },
}

/// What a run found.
#[derive(Default, Debug)]
struct Out {
    wrong: Vec<String>,
    failed_ops: u64,
    reads: u64,
    truly_lost: usize,
    unreadable: usize,
    checks: u64,
}

/// A unit's bytes as a disk holds them: version, bytes filled out to S,
/// or `None` for a block a rebuild marked lost.
fn held(c: &Cluster, t: u16, key: BlockKey) -> Option<(u64, Vec<u8>)> {
    let v = c.disk(t).version(key);
    let mut b = match c.disk(t).peek(key) {
        Some(b) if b == b"lost" => return None,
        Some(b) => b[..b.len() - 4].to_vec(),
        None => Vec::new(),
    };
    b.resize(S as usize, 0);
    Some((v, b))
}

/// A unit's bytes as a disk holds them, filled out to S, read past the
/// server: `None` for a block that holds no data (a rebuild marked it
/// lost; it holds a marker, not bytes, so it cannot count as a copy).
fn bytes_on(c: &Cluster, t: u16, key: BlockKey) -> Option<Vec<u8>> {
    let mut b = match c.disk(t).peek(key) {
        Some(b) if b == b"lost" => return None,
        Some(b) => b[..b.len() - 4].to_vec(),
        None => Vec::new(),
    };
    b.resize(S as usize, 0);
    Some(b)
}

/// Which units of each file are truly lost, from the disks and the test's
/// own record of the writes, never from the server's state: a unit of the
/// mirror is lost if no disk, up or down, holds bytes a read may give for
/// it now (those of its newest acknowledged write, or of a later write
/// that failed and that no acknowledged write superseded: [`judge_read`]);
/// a row of the 4 + 2 file if no 4 of its shards that hold one version
/// (the version on the disk beside each block: one write's) decode to such
/// bytes (a block a rebuild marked lost holds a marker, not bytes, and is
/// counted as holding none; the marker itself decides nothing here). A
/// write-hole row (its acknowledged version left on fewer than 4 shards,
/// because a later write that failed overwrote some, and that write's on
/// fewer than 4 too) is truly lost.
fn lost_units(c: &Cluster, ws: &[WRec], layouts: &[Layout; 2], inodes: [u64; 2]) -> [Vec<bool>; 2] {
    let now = c.now();
    let right = |file: usize, off: u64, got: Vec<u8>| {
        let r = RRec {
            file,
            off,
            got,
            start: now,
            end: now,
            cutoff: None,
        };
        judge_read(ws, &r).is_none()
    };
    let mirror = (0..CAPS[0] / S)
        .map(|u| {
            let (j, block) = ((u % 2) as u16, u / 2);
            let key = BlockKey {
                inode: inodes[0],
                object: j,
                block,
            };
            !layouts[0]
                .copies(j)
                .into_iter()
                .any(|t| bytes_on(c, t, key).is_some_and(|b| right(0, u * S, b)))
        })
        .collect();
    let code = Code::new(4, 2);
    let mut ec = Vec::new();
    for r in 0..CAPS[1] / (4 * S) {
        let shards: Vec<(u64, Option<Vec<u8>>)> = (0..6u16)
            .map(|s| {
                let key = BlockKey {
                    inode: inodes[1],
                    object: s,
                    block: r,
                };
                let t = layouts[1].targets[usize::from(s)];
                (c.disk(t).version(key), bytes_on(c, t, key))
            })
            .collect();
        // Every choice of 4 shards of 6 that hold bytes of one version.
        let one = |m: u32| {
            let v: Vec<u64> = (0..6)
                .filter(|s| m >> s & 1 == 1)
                .map(|s| shards[s].0)
                .collect();
            v.iter().all(|&x| x == v[0]) && (0..6).all(|s| m >> s & 1 == 0 || shards[s].1.is_some())
        };
        let ok = (0u32..64)
            .filter(|&m| m.count_ones() == 4 && one(m))
            .any(|m| {
                let units: Vec<Option<&[u8]>> = (0..6)
                    .map(|s| shards[s].1.as_deref().filter(|_| m >> s & 1 == 1))
                    .collect();
                code.decode(&units)
                    .is_ok_and(|d| right(1, r * 4 * S, d.concat()))
            });
        ec.extend([!ok; 4]);
    }
    [mirror, ec]
}

/// Copies that differ when every target is online and nothing runs: a
/// block of the mirror whose copies differ in version or bytes, or a row
/// of the 4 + 2 file not lost whose shards differ in version or whose
/// parity is not its data's.
fn diverged(
    c: &Cluster,
    layouts: &[Layout; 2],
    inodes: [u64; 2],
    lost: &[Vec<bool>; 2],
) -> Vec<String> {
    let mut out = Vec::new();
    for u in 0..CAPS[0] / S {
        let key = BlockKey {
            inode: inodes[0],
            object: (u % 2) as u16,
            block: u / 2,
        };
        let cp = layouts[0].copies(key.object);
        if lost[0][u as usize] {
            continue;
        }
        let (x, y) = (held(c, cp[0], key), held(c, cp[1], key));
        let (vx, vy) = (c.disk(cp[0]).version(key), c.disk(cp[1]).version(key));
        if x != y || vx != vy {
            out.push(format!(
                "mirror unit {u} on {cp:?}: versions {vx} and {vy}, lost {} {}, bytes equal {}, confirmed {} {}",
                x.is_none(),
                y.is_none(),
                x == y,
                c.storage(cp[0]).current(key.inode, key.object),
                c.storage(cp[1]).current(key.inode, key.object)
            ));
        }
    }
    let code = Code::new(4, 2);
    for r in 0..CAPS[1] / (4 * S) {
        if lost[1][(4 * r) as usize] {
            continue;
        }
        let shards: Vec<Option<(u64, Vec<u8>)>> = (0..6u16)
            .map(|s| {
                let key = BlockKey {
                    inode: inodes[1],
                    object: s,
                    block: r,
                };
                held(c, layouts[1].targets[usize::from(s)], key)
            })
            .collect();
        let consistent = shards
            .iter()
            .all(|s| s.as_ref().map(|s| s.0) == shards[0].as_ref().map(|s| s.0))
            && shards.iter().all(Option::is_some)
            && {
                let d: Vec<&[u8]> = shards[..4]
                    .iter()
                    .flatten()
                    .map(|s| s.1.as_slice())
                    .collect();
                let p = code.encode(&d);
                p[0] == shards[4].as_ref().unwrap().1 && p[1] == shards[5].as_ref().unwrap().1
            };
        if !consistent {
            let vs: Vec<Option<u64>> = shards.iter().map(|s| s.as_ref().map(|s| s.0)).collect();
            out.push(format!("4 + 2 row {r}: versions {vs:?}, parity checked"));
        }
    }
    out
}

/// One run of the model: a mirror (2 objects on 4 targets) and a 4 + 2
/// file on six targets; `regime.writers` clients write and read both at
/// random, and the repair client 0 reads in bursts, while targets drop,
/// come back and, in some regimes, are replaced.
fn random_run(seed: u64, steps: u64, regime: Regime) -> Out {
    let mut rng = Rng::new(seed * 7919 + 13);
    let clients = regime.writers + 1;
    let mut c = Cluster::new(ClusterConfig {
        targets: 6,
        clients,
        max_events: 3_000_000,
        ..ClusterConfig::default()
    });
    let m = create(&mut c, 1, "/m", LayoutSpec::mirrored(S, 2));
    let e = create(&mut c, 1, "/e", LayoutSpec::erasure(S, 4, 2));
    let layouts = [m.layout.clone().unwrap(), e.layout.clone().unwrap()];
    let (mt, et) = (layouts[0].targets.clone(), layouts[1].targets.clone());
    let inodes = [m.inode, e.inode];
    let row = 4 * S;
    let mut ws: Vec<WRec> = Vec::new();
    let mut rs: Vec<RRec> = Vec::new();
    let mut out = Out::default();
    for f in 0..2 {
        let init = rng.bytes(CAPS[f] as usize);
        let id = c.submit(
            1,
            Op::Write {
                inode: inodes[f],
                offset: 0,
                data: init.clone(),
            },
        );
        c.run();
        let fin = c.finished(id).unwrap().clone();
        assert_eq!(fin.result, Ok(Answer::Done));
        ws.push(WRec {
            file: f,
            off: 0,
            bytes: init,
            start: fin.started,
            end: fin.finished,
            ok: true,
        });
        close(&mut c, 1, inodes[f]);
    }
    for cli in 0..clients {
        open(&mut c, cli, "/m");
        open(&mut c, cli, "/e");
    }
    let mut pending: Vec<Vec<(OpId, Pend)>> = vec![Vec::new(); usize::from(clients)];
    let mut history: Vec<String> = Vec::new();
    let quiet = |c: &Cluster| (0..6).all(|t| c.state(t) == TargetState::Online && !c.rebuilding(t));
    for step in 0..=steps {
        if step == steps {
            c.run(); // the operations still going end
        }
        // Collect what ended.
        for (cli, list) in pending.iter_mut().enumerate() {
            list.retain(|(id, p)| {
                let Some(fin) = c.finished(*id) else {
                    return true;
                };
                let fin = fin.clone();
                if fin.result.is_err() {
                    out.failed_ops += 1;
                    let what = match p {
                        Pend::Write { file, off, bytes } => {
                            format!("write f{file} {off}+{}", bytes.len())
                        }
                        Pend::Read { file, off } => format!("read f{file} {off}"),
                    };
                    history.push(format!("{step}: c{cli} {what} -> {:?}", fin.result));
                }
                match (p, fin.result) {
                    (Pend::Write { file, off, bytes }, res) => ws.push(WRec {
                        file: *file,
                        off: *off,
                        bytes: bytes.clone(),
                        start: fin.started,
                        end: fin.finished,
                        ok: res == Ok(Answer::Done),
                    }),
                    (Pend::Read { file, off }, Ok(Answer::Data(got))) => {
                        out.reads += 1;
                        rs.push(RRec {
                            file: *file,
                            off: *off,
                            got,
                            start: fin.started,
                            end: fin.finished,
                            cutoff: None,
                        });
                    }
                    _ => out.reads += 1,
                }
                false
            });
        }
        if step == steps {
            break;
        }
        // New operations for idle clients.
        for cli in 0..clients {
            let i = usize::from(cli);
            if !pending[i].is_empty() {
                continue;
            }
            let burst = match cli {
                0 if rng.chance(0.2) => 1 + rng.below(4),
                0 => 0,
                _ => u64::from(rng.chance(0.6)),
            };
            // Twenty small writes to the mirror, back to back.
            if regime.burst && cli == 1 && rng.chance(0.03) {
                for _ in 0..20 {
                    let off = rng.below(CAPS[0] - 50);
                    let bytes = rng.bytes(50);
                    let id = c.submit(
                        cli,
                        Op::Write {
                            inode: inodes[0],
                            offset: off,
                            data: bytes.clone(),
                        },
                    );
                    pending[i].push((
                        id,
                        Pend::Write {
                            file: 0,
                            off,
                            bytes,
                        },
                    ));
                }
                continue;
            }
            for _ in 0..burst {
                let file = rng.below(2) as usize;
                let (id, p) = if cli > 0 && rng.chance(0.55) {
                    let (off, len) = if file == 0 {
                        let len = 1 + rng.below(4 * S);
                        (rng.below(CAPS[0] - len + 1), len)
                    } else {
                        let rows = 1 + rng.below(2);
                        (
                            rng.below(6 - rows + 1) * row,
                            (rows - 1) * row + 1 + rng.below(row),
                        )
                    };
                    let bytes = rng.bytes(len as usize);
                    let mut padded = bytes.clone();
                    if file == 1 {
                        padded.resize(len.div_ceil(row) as usize * row as usize, 0);
                    }
                    let id = c.submit(
                        cli,
                        Op::Write {
                            inode: inodes[file],
                            offset: off,
                            data: bytes,
                        },
                    );
                    (
                        id,
                        Pend::Write {
                            file,
                            off,
                            bytes: padded,
                        },
                    )
                } else {
                    let off = rng.below(CAPS[file]);
                    let len = 1 + rng.below(8 * S);
                    let id = c.submit(
                        cli,
                        Op::Read {
                            inode: inodes[file],
                            offset: off,
                            len,
                        },
                    );
                    (id, Pend::Read { file, off })
                };
                pending[i].push((id, p));
            }
        }
        // A fault.
        if rng.chance(regime.rate) {
            let t = rng.below(6) as u16;
            let down = (0..6)
                .filter(|&u| c.state(u) != TargetState::Online)
                .count();
            let off: Vec<u16> = (0..6)
                .filter(|&u| c.state(u) == TargetState::Offline)
                .collect();
            let f = match rng.below(if regime.replace { 10 } else { 9 }) {
                0..=3 if down < regime.max_down => Fault::Drop(t),
                0..=8 if !off.is_empty() => {
                    Fault::Restore(off[rng.below(off.len() as u64) as usize])
                }
                0..=8 => Fault::Restore(t),
                // A replaced disk counts as down, as a dropped one.
                _ if down < regime.max_down || c.state(t) == TargetState::Offline => {
                    Fault::Replace(t)
                }
                _ => Fault::Restore(t),
            };
            history.push(format!("{step}: {f:?} ({:?})", states(&c)));
            c.fault(f);
        }
        let idle = pending.iter().all(Vec::is_empty);
        // A deep read in a copy, two targets of a file dropped.
        if idle && rng.chance(0.03) {
            let drops = match rng.below(4) {
                0 => [mt[0], mt[2]],
                1 => [mt[1], mt[3]],
                2 => [et[0], et[1]],
                _ => [et[4], et[5]],
            };
            let mut d = c.clone();
            let cut = c.now();
            for t in drops {
                d.fault(Fault::Drop(t));
            }
            for f in 0..2 {
                let id = d.submit(
                    1,
                    Op::Read {
                        inode: inodes[f],
                        offset: 0,
                        len: CAPS[f],
                    },
                );
                d.run();
                if let Ok(Answer::Data(got)) = d.finished(id).unwrap().result.clone() {
                    let fin = d.finished(id).unwrap();
                    rs.push(RRec {
                        file: f,
                        off: 0,
                        got,
                        start: fin.started,
                        end: fin.finished,
                        cutoff: Some(cut),
                    });
                }
            }
        }
        // Every copy the same when all is quiet.
        if idle && quiet(&c) && rng.chance(0.1) {
            out.checks += 1;
            let lost = lost_units(&c, &ws, &layouts, inodes);
            for d in diverged(&c, &layouts, inodes, &lost) {
                out.wrong.push(format!(
                    "step {step}, all quiet: {d}; {:?}",
                    &history[history.len().saturating_sub(25)..]
                ));
            }
        }
        for _ in 0..1 + rng.below(30) {
            if !c.step() {
                break;
            }
        }
    }
    // The end: every target back, every rebuild over.
    c.run();
    for t in 0..6 {
        c.fault(Fault::Restore(t));
    }
    c.run();
    assert!(quiet(&c), "seed {seed}: all restored, yet {:?}", states(&c));
    assert!(
        pending
            .iter()
            .flatten()
            .all(|(id, _)| c.finished(*id).is_some())
    );
    let lost = lost_units(&c, &ws, &layouts, inodes);
    for d in diverged(&c, &layouts, inodes, &lost) {
        out.wrong.push(format!(
            "the end: {d}; {:?}",
            &history[history.len().saturating_sub(30)..]
        ));
    }
    // A unit truly lost reads as an error; every other reads right, with
    // no fault to kick a rebuild.
    for f in 0..2 {
        for (u, &gone) in lost[f].iter().enumerate() {
            let off = u as u64 * S;
            let id = c.submit(
                1,
                Op::Read {
                    inode: inodes[f],
                    offset: off,
                    len: S,
                },
            );
            c.run();
            let fin = c.finished(id).unwrap().clone();
            match (fin.result, gone) {
                (Ok(Answer::Data(got)), _) => {
                    rs.push(RRec {
                        file: f,
                        off,
                        got,
                        start: fin.started,
                        end: fin.finished,
                        cutoff: None,
                    });
                }
                (Err(_), true) => {}
                (other, false) => out.wrong.push(format!(
                    "the end: file {f} unit {u}, not lost, read {other:?}; {:?}",
                    &history[history.len().saturating_sub(25)..]
                )),
                (other, true) => panic!("{other:?}"),
            }
        }
        out.truly_lost += usize::from(lost[f].contains(&true));
        // The whole file, by every client.
        for cli in 0..clients {
            let id = c.submit(
                cli,
                Op::Read {
                    inode: inodes[f],
                    offset: 0,
                    len: CAPS[f],
                },
            );
            c.run();
            let fin = c.finished(id).unwrap().clone();
            if fin.result.is_err() != lost[f].contains(&true) {
                out.wrong.push(format!(
                    "the end: file {f} by client {cli}, truly lost {}, read {:?}",
                    lost[f].contains(&true),
                    fin.result.as_ref().map(|_| "data")
                ));
            }
            match fin.result {
                Ok(Answer::Data(got)) => rs.push(RRec {
                    file: f,
                    off: 0,
                    got,
                    start: fin.started,
                    end: fin.finished,
                    cutoff: None,
                }),
                _ => {
                    out.unreadable += usize::from(cli == 0);
                }
            }
        }
    }
    for r in &rs {
        if let Some(e) = judge_read(&ws, r)
            && out.wrong.len() < 4
        {
            out.wrong.push(format!(
                "{e}; {:?}",
                &history[history.len().saturating_sub(25)..]
            ));
        }
    }
    out
}

/// The model's steps for each seed. The README gives a longer run, by
/// hand; the test keeps to a few seconds.
const STEPS: u64 = 300;

#[test]
fn a_random_model_never_reads_wrong_bytes() {
    // For a longer run by hand: PFS_STEPS=4000 PFS_SEEDS=16 PFS_REGIME=A.
    let var = |name: &str| std::env::var(name).ok();
    let num = |name: &str, default: u64| var(name).and_then(|v| v.parse().ok()).unwrap_or(default);
    let (steps, seeds) = (num("PFS_STEPS", STEPS), num("PFS_SEEDS", 2));
    let mut problems = Vec::new();
    for regime in REGIMES {
        if var("PFS_REGIME").is_some_and(|r| r != regime.name) {
            continue;
        }
        let (mut lost, mut unreadable, mut failed, mut reads, mut checks) = (0, 0, 0, 0, 0);
        for seed in (1..=seeds).filter(|&s| var("PFS_SEED").is_none_or(|v| v == s.to_string())) {
            let out = random_run(seed, steps, regime);
            (lost, unreadable) = (lost + out.truly_lost, unreadable + out.unreadable);
            (failed, reads, checks) = (
                failed + out.failed_ops,
                reads + out.reads,
                checks + out.checks,
            );
            problems.extend(
                out.wrong
                    .into_iter()
                    .map(|w| format!("{} seed {seed}: {w}", regime.name)),
            );
        }
        println!(
            "regime {}: {} runs of {steps} steps, files truly lost {lost}, unreadable {unreadable}, \
             failed operations {failed}, reads {reads}, quiet checks {checks}",
            regime.name, seeds
        );
        assert_eq!(
            lost, unreadable,
            "regime {}: files truly lost and unreadable",
            regime.name
        );
        if regime.max_down == 1 && !regime.replace {
            assert_eq!(
                failed, 0,
                "regime {}: an operation failed with one target down",
                regime.name
            );
        }
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn a_rebuild_that_no_other_shard_answers_confirms_nothing() {
    // Shards 1 to 5 down, their data whole; shard 0's disk replaced. Its
    // rebuild hears from no other shard: it must not confirm an empty
    // shard, which would read as zeros once the others are back.
    let mut c = fault_cluster(6);
    let v1 = data(8 * S, 91);
    let inode = ec6(&mut c, &v1);
    for t in 1..6 {
        c.fault(Fault::Drop(t));
    }
    c.fault(Fault::Replace(0));
    c.run();
    assert!(
        !c.storage(0).current(inode, 0),
        "confirmed with no shard heard"
    );
    for t in 1..6 {
        c.fault(Fault::Restore(t));
        c.run();
    }
    assert_eq!(judge_ok(&read(&mut c, 0, inode, 0, 8 * S), &v1, &[]), None);
    assert_eq!(
        judge_ok(&without(&c, inode, &[4, 5], 8 * S), &v1, &[]),
        None
    );
}

#[test]
fn blank_disks_never_decode_as_zeros() {
    // Some shards down with their data, others replaced while too few
    // were up to rebuild them: a blank disk that is not confirmed holds no
    // version, not version 0, so k blank shards decode nothing.
    for (k, m) in [(4u8, 2u8), (2, 1)] {
        let n = u16::from(k + m);
        let mut c = Cluster::new(ClusterConfig {
            targets: n,
            clients: 2,
            max_events: 2_000_000,
            ..ClusterConfig::default()
        });
        let f = create(&mut c, 0, "/e", LayoutSpec::erasure(S, k, m));
        let t = f.layout.clone().unwrap().targets;
        let row = u64::from(k) * S;
        let v1 = data(2 * row, 90);
        wr(&mut c, 0, f.inode, 0, &v1).unwrap();
        let (down, replaced) = if k == 4 {
            (vec![t[0], t[5]], vec![t[1], t[2], t[3], t[4]])
        } else {
            (vec![t[0]], vec![t[1]])
        };
        for &x in &down {
            c.fault(Fault::Drop(x));
        }
        for &x in &replaced {
            c.fault(Fault::Replace(x));
            c.run();
        }
        let r = read(&mut c, 0, f.inode, 0, 2 * row);
        assert_eq!(r, Err(FsError::Unavailable), "{k} + {m}: not zeros");
        for &x in &down {
            c.fault(Fault::Restore(x));
            c.run();
        }
        let r = read(&mut c, 0, f.inode, 0, 2 * row);
        if k == 4 {
            // Two shards of six hold the rows: they are lost for good.
            assert_eq!(r, Err(FsError::Unavailable));
        } else {
            assert_eq!(judge_ok(&r, &v1, &[]), None);
        }
        c.fault(Fault::Drop(t[0]));
        let r = read(&mut c, 0, f.inode, 0, 2 * row);
        assert_eq!(judge(&r, &v1, &[]), None, "{k} + {m}: shard 0 down again");
    }
}

#[test]
fn a_code_with_m_at_least_k_is_refused() {
    // With m >= k, the m shards a write missed could decode a row alone:
    // k shards take v2, they drop, the m stale ones return, and a read
    // would give v1. Such codes are refused.
    for (k, m) in [(1u8, 1u8), (2, 2), (1, 2), (3, 4)] {
        let spec = LayoutSpec::erasure(S, k, m);
        assert_eq!(spec.check(), Err(FsError::Invalid), "{k} + {m}");
        let mut c = fault_cluster(u16::from(k + m));
        assert_eq!(
            c.call(0, Op::Create("/e".into(), spec)),
            Err(FsError::Invalid)
        );
    }
    // With m < k the stale shards are too few to decode alone.
    let mut c = fault_cluster(3);
    let f = create(&mut c, 0, "/e", LayoutSpec::erasure(S, 2, 1));
    let t = f.layout.clone().unwrap().targets;
    let (v1, v2) = (data(4 * S, 80), data(4 * S, 81));
    wr(&mut c, 0, f.inode, 0, &v1).unwrap();
    c.fault(Fault::Drop(t[2]));
    assert_eq!(wr(&mut c, 0, f.inode, 0, &v2), Ok(Answer::Done));
    c.fault(Fault::Drop(t[0]));
    c.fault(Fault::Drop(t[1]));
    c.fault(Fault::Restore(t[2]));
    c.run();
    let r = read(&mut c, 0, f.inode, 0, 4 * S);
    assert_eq!(
        judge(&r, &v2, &[&v1]),
        None,
        "an acknowledged write rolled back"
    );
}
