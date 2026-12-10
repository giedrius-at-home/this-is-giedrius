//! Milestone 6: Reed-Solomon over GF(2⁸). `cargo test --test m6_erasure`

mod common;

use common::{KIB, assert_holds, close, create, data, read, write};
use mini_pfs::erasure::{gf_exp, gf_inv, gf_log, gf_mul, invert};
use mini_pfs::{
    Answer, BlockKey, Cluster, Code, Fault, FsError, Layout, LayoutSpec, Op, Rebuilt, TargetState,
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
    let before = c.stats().sent("read");
    assert_eq!(read(&mut c, 0, inode, 0, 16 * S).unwrap(), bytes);
    // Shard 1 is known to be down: the read goes straight to 0, 2, 3, 4.
    assert_eq!(c.stats().sent("read") - before, 4);
}

/// Replaces target `t` and runs its rebuild; gives the report, the Read
/// requests and the bytes the storage servers sent while it ran.
fn rebuild(c: &mut Cluster, t: u16) -> (Rebuilt, u64, u64) {
    let reads = c.stats().sent("read");
    let sent = c.stats().storage_to_client;
    c.fault(Fault::Replace(t));
    c.run();
    let report = match &c.log().last().unwrap().result {
        Ok(Answer::Rebuilt(r)) => *r,
        other => panic!("the rebuild of {t}: {other:?}"),
    };
    (
        report,
        c.stats().sent("read") - reads,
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
