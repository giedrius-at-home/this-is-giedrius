//! Milestone 6: Reed-Solomon over GF(2⁸). `cargo test --test m6_erasure`

mod common;

use common::{
    KIB, assert_holds, close, create, data, fault_cluster, judge, judge_ok, open, read, rebuilds,
    states, sweep, write,
};
use mini_pfs::erasure::{gf_exp, gf_inv, gf_log, gf_mul, invert};
use mini_pfs::{
    Answer, BlockKey, Cluster, Code, Fault, FsError, Layout, LayoutSpec, Op, OpId, Rebuilt, Rng,
    TargetState,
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

/// What the bytes of a file should be: `certain` where every write to
/// them since the last that succeeded is known.
struct Model {
    bytes: Vec<u8>,
    certain: Vec<bool>,
    size: u64,
}

impl Model {
    fn new(n: usize) -> Model {
        Model {
            bytes: vec![0; n],
            certain: vec![true; n],
            size: 0,
        }
    }

    fn check(&self, off: u64, got: &[u8]) -> Option<String> {
        for (i, &b) in got.iter().enumerate() {
            let at = off as usize + i;
            if self.certain[at] && self.bytes[at] != b {
                return Some(format!(
                    "byte {at}: got {b:#04x}, want {:#04x}; {} of {} bytes are zero",
                    self.bytes[at],
                    got.iter().filter(|&&x| x == 0).count(),
                    got.len()
                ));
            }
        }
        None
    }
}

#[derive(Clone, Debug)]
enum Pend {
    Write {
        file: usize,
        off: u64,
        data: Vec<u8>,
        pad_to: u64,
        sent: u64,
    },
    Read {
        file: usize,
        off: u64,
        len: u64,
    },
}

/// A full read of each file in a copy of the cluster with `drop` down.
fn deep(c: &Cluster, inodes: &[u64], models: &[Model], drop: &[u16]) -> Option<String> {
    let mut d = c.clone();
    for &t in drop {
        d.fault(Fault::Drop(t));
    }
    for (i, &inode) in inodes.iter().enumerate() {
        let size = models[i].size;
        if size > 0
            && let Ok(b) = read(&mut d, 1, inode, 0, size)
            && let Some(e) = models[i].check(0, &b)
        {
            return Some(format!(
                "file {i} with {drop:?} down ({:?}): {e}",
                states(&d)
            ));
        }
    }
    None
}

fn any_restore(c: &Cluster, rng: &mut Rng) -> Fault {
    let off: Vec<u16> = (0..6)
        .filter(|&u| c.state(u) == TargetState::Offline)
        .collect();
    if off.is_empty() {
        Fault::Restore(rng.below(6) as u16)
    } else {
        Fault::Restore(off[rng.below(off.len() as u64) as usize])
    }
}

/// One run of the model: a mirror (2 objects on 4 targets) and a 4 + 2
/// file on six targets, one client writing and reading at random while
/// targets drop, come back and are replaced at `rate` a step. Gives what
/// went wrong, and the number of files at risk at the end.
fn random_run(
    seed: u64,
    steps: u64,
    replace: bool,
    rate: f64,
    max_down: usize,
) -> (Vec<String>, usize) {
    const U: u64 = S;
    let mut rng = Rng::new(seed);
    let mut c = fault_cluster(6);
    let m = create(&mut c, 1, "/m", LayoutSpec::mirrored(U, 2));
    let e = create(&mut c, 1, "/e", LayoutSpec::erasure(U, 4, 2));
    let layouts = [m.layout.clone().unwrap(), e.layout.clone().unwrap()];
    let (mt, et) = (&layouts[0].targets, &layouts[1].targets);
    let inodes = [m.inode, e.inode];
    let row = 4 * U;
    let mut models = [Model::new(32 * U as usize), Model::new(32 * U as usize)];
    // A file is at risk when a disk of it was replaced while it was not
    // whole elsewhere, or an erasure-coded write failed after it was sent
    // (the write hole): it may read as unavailable, never as wrong bytes.
    let mut risk = [false; 2];
    let mut pending: Option<(OpId, Pend)> = None;
    let mut found = Vec::new();
    let mut history: Vec<String> = Vec::new();
    let whole = |c: &Cluster, file: usize| {
        let l = &layouts[file];
        let objects: Vec<(u16, u16)> = if file == 0 {
            (0..l.count())
                .flat_map(|j| l.copies(j).into_iter().map(move |t| (t, j)))
                .collect()
        } else {
            (0..)
                .zip(l.targets.iter().copied())
                .map(|(s, t)| (t, s))
                .collect()
        };
        objects.iter().all(|&(t, j)| {
            c.state(t) == TargetState::Online && c.storage(t).current(inodes[file], j)
        })
    };
    for step in 0..steps {
        if found.len() >= 3 {
            break;
        }
        if let Some((id, p)) = pending.clone()
            && let Some(fin) = c.finished(id)
        {
            let res = fin.result.clone();
            match p {
                Pend::Write {
                    file,
                    off,
                    data,
                    pad_to,
                    sent,
                } => {
                    let mo = &mut models[file];
                    let end = off as usize + data.len();
                    let span = off as usize..pad_to as usize;
                    if res == Ok(Answer::Done) {
                        mo.bytes[off as usize..end].copy_from_slice(&data);
                        mo.bytes[end..pad_to as usize].fill(0);
                        mo.certain[span].fill(true);
                        mo.size = mo.size.max(end as u64);
                    } else {
                        mo.certain[span].fill(false);
                        if file == 1 && c.stats().sent("write") > sent {
                            risk[1] = true;
                        }
                    }
                    history.push(format!(
                        "{step}: write f{file} {off}+{} -> {res:?}",
                        data.len()
                    ));
                }
                Pend::Read { file, off, len } => match res {
                    Ok(Answer::Data(b)) => {
                        let want = models[file].size.saturating_sub(off).min(len);
                        if b.len() as u64 != want {
                            found.push(format!(
                                "seed {seed} step {step}: read f{file} {off}+{len}: {} bytes, want {want}",
                                b.len()
                            ));
                        } else if let Some(err) = models[file].check(off, &b) {
                            found.push(format!(
                                "seed {seed} step {step}: read f{file} {off}+{len}: {err}; {:?}; {:?}",
                                states(&c),
                                &history[history.len().saturating_sub(12)..]
                            ));
                        }
                    }
                    other => history.push(format!("{step}: read f{file} -> {other:?}")),
                },
            }
            pending = None;
        }
        if pending.is_none() && rng.chance(0.6) {
            let file = rng.below(2) as usize;
            if rng.chance(0.55) {
                let (off, len, pad_to) = if file == 0 {
                    let off = rng.below(12 * U);
                    let len = 1 + rng.below(U + U / 2);
                    (off, len, off + len)
                } else {
                    let off = rng.below(4) * row;
                    let len = 1 + rng.below(row);
                    (off, len, off + len.div_ceil(row) * row)
                };
                let d = rng.bytes(len as usize);
                let sent = c.stats().sent("write");
                let id = c.submit(
                    1,
                    Op::Write {
                        inode: inodes[file],
                        offset: off,
                        data: d.clone(),
                    },
                );
                pending = Some((
                    id,
                    Pend::Write {
                        file,
                        off,
                        data: d,
                        pad_to,
                        sent,
                    },
                ));
            } else {
                let off = rng.below(models[file].size + 1);
                let len = 1 + rng.below(3 * U);
                let id = c.submit(
                    1,
                    Op::Read {
                        inode: inodes[file],
                        offset: off,
                        len,
                    },
                );
                pending = Some((id, Pend::Read { file, off, len }));
            }
        }
        if rng.chance(rate) {
            let t = rng.below(6) as u16;
            let down = (0..6)
                .filter(|&u| c.state(u) != TargetState::Online)
                .count();
            let f = match rng.below(if replace { 10 } else { 9 }) {
                0..=3 if down < max_down => Fault::Drop(t),
                0..=8 => any_restore(&c, &mut rng),
                _ => Fault::Replace(t),
            };
            if let Fault::Replace(t) = f {
                for file in 0..2 {
                    if layouts[file].targets.contains(&t) && !whole(&c, file) {
                        risk[file] = true;
                    }
                }
            }
            history.push(format!("{step}: {f:?} ({:?})", states(&c)));
            c.fault(f);
        }
        if pending.is_none() && rng.chance(0.05) {
            let drops = match rng.below(4) {
                0 => vec![mt[0], mt[2]],
                1 => vec![mt[1], mt[3]],
                2 => vec![et[0], et[1]],
                _ => vec![et[4], et[5]],
            };
            if let Some(err) = deep(&c, &inodes, &models, &drops) {
                found.push(format!(
                    "seed {seed} step {step}: deep: {err}; {:?}",
                    &history[history.len().saturating_sub(12)..]
                ));
            }
        }
        for _ in 0..1 + rng.below(30) {
            if !c.step() {
                break;
            }
        }
    }
    // The end: every target back. Nothing is stuck, and a file not at risk
    // reads whole and is confirmed on every target.
    c.run();
    if let Some((id, p)) = &pending {
        let fin = c.finished(*id).expect("an operation never ended");
        if let Pend::Write {
            file,
            off,
            data,
            pad_to,
            ..
        } = p
        {
            let (mo, span) = (&mut models[*file], *off as usize..*pad_to as usize);
            if fin.result == Ok(Answer::Done) {
                let end = *off as usize + data.len();
                mo.bytes[*off as usize..end].copy_from_slice(data);
                mo.bytes[end..*pad_to as usize].fill(0);
                mo.certain[span].fill(true);
                mo.size = mo.size.max(end as u64);
            } else {
                mo.certain[span].fill(false);
                risk[*file] |= *file == 1;
            }
        }
    }
    for t in 0..6 {
        if c.state(t) == TargetState::Offline {
            c.fault(Fault::Restore(t));
        }
    }
    c.run();
    let st = states(&c);
    if st != [TargetState::Online; 6] {
        found.push(format!("seed {seed} end: every target back, but {st:?}"));
    }
    for (i, &inode) in inodes.iter().enumerate() {
        if models[i].size == 0 {
            continue;
        }
        let r = read(&mut c, 1, inode, 0, models[i].size);
        match (&r, risk[i]) {
            (Ok(b), _) => {
                if let Some(err) = models[i].check(0, b) {
                    found.push(format!(
                        "seed {seed} replace {replace} end: file {i}: {err}; {:?}; rebuilds {:?}",
                        &history[history.len().saturating_sub(40)..],
                        rebuilds(&c)
                    ));
                }
            }
            (Err(_), true) => {}
            (Err(e), false) => found.push(format!(
                "seed {seed} end: file {i}, not at risk, read {e:?}; rebuilds {:?}",
                &rebuilds(&c)[rebuilds(&c).len().saturating_sub(4)..]
            )),
        }
        if !risk[i] && !whole(&c, i) {
            found.push(format!(
                "seed {seed} end: file {i}, not at risk, is not confirmed everywhere"
            ));
        }
    }
    (found, risk.iter().filter(|&&r| r).count())
}

/// The model's steps for each seed. The README gives a longer run, by
/// hand; the test keeps to a few seconds.
const STEPS: u64 = 400;

#[test]
fn a_random_model_never_reads_older_bytes() {
    // For a longer run by hand: PFS_STEPS=5000 PFS_SEEDS=24.
    let var = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let (steps, seeds) = (var("PFS_STEPS", STEPS), var("PFS_SEEDS", 4));
    let mut found = Vec::new();
    let mut at_risk = 0;
    for replace in [false, true] {
        for seed in 1..=seeds {
            let (rate, max_down) = match seed % 3 {
                0 => (0.01, 1),
                1 => (0.02, 2),
                _ => (0.05, 3),
            };
            if var("PFS_ONLY", seed) != seed {
                continue;
            }
            let (f, risk) = random_run(seed, steps, replace, rate, max_down);
            found.extend(f);
            at_risk += risk;
        }
    }
    let files = 4 * seeds as usize;
    println!("{at_risk} of {files} files at risk");
    assert!(
        found.is_empty(),
        "{} problems:\n{}",
        found.len(),
        found.join("\n")
    );
    assert!(
        at_risk * 2 < files,
        "{at_risk} of {files} files at risk: the model checks too little"
    );
}
