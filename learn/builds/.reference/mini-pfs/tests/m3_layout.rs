//! Milestone 3: layouts. `cargo test --test m3_layout`

mod common;

use common::{KIB, MIB};
use mini_pfs::layout::{MAX_STRIPE_SIZE, STRIPE_UNIT};
use mini_pfs::{FsError, Layout, LayoutSpec, Piece, Redundancy, Rng};

fn striped(stripe_size: u64, count: u16) -> Layout {
    Layout {
        spec: LayoutSpec::striped(stripe_size, count),
        targets: (0..count).map(|j| 10 + j).collect(),
    }
}

#[test]
fn the_lessons_worked_offsets() {
    // Striping and I/O patterns: byte 10 MiB + 5 of a file in 1 MiB
    // stripes over 4 objects is in stripe 10, object 2, at 2 MiB + 5.
    assert_eq!(striped(MIB, 4).place(10 * MIB + 5), (10, 2, 2 * MIB + 5));
    // Byte 100 MiB + 7, 4 MiB stripes over 8 objects: stripe 25, object 1,
    // offset 3 × 4 MiB + 7 = 12 582 919.
    assert_eq!(
        striped(4 * MIB, 8).place(100 * MIB + 7),
        (25, 1, 12_582_919)
    );
    // The edges of a stripe.
    let l = striped(MIB, 4);
    assert_eq!(l.place(MIB - 1), (0, 0, MIB - 1));
    assert_eq!(l.place(MIB), (1, 1, 0));
    assert_eq!(l.place(4 * MIB - 1), (3, 3, MIB - 1));
    assert_eq!(
        l.place(4 * MIB),
        (4, 0, MIB),
        "the fifth stripe is the second of object 0"
    );
    // One object: the file itself.
    assert_eq!(striped(MIB, 1).place(12_345_678), (11, 0, 12_345_678));
}

#[test]
fn file_offset_undoes_place() {
    let mut rng = Rng::new(7);
    for _ in 0..2_000 {
        let s = STRIPE_UNIT * (1 + rng.below(64));
        let c = 1 + rng.below(16) as u16;
        let l = striped(s, c);
        let o = rng.below(1 << 40);
        let (stripe, object, at) = l.place(o);
        assert_eq!(stripe, o / s);
        assert!(object < c && at % s == o % s);
        assert_eq!(l.file_offset(object, at), o, "S = {s}, C = {c}, byte {o}");
    }
}

/// What `map` must give, worked out byte by byte.
fn by_bytes(l: &Layout, offset: u64, len: u64) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for o in offset..offset + len {
        let (_, object, at) = l.place(o);
        match pieces.iter_mut().find(|p| p.object == object) {
            Some(p) => {
                assert_eq!(
                    p.object_offset + p.len,
                    at,
                    "the model: an object's bytes are contiguous"
                );
                p.len += 1;
            }
            None => pieces.push(Piece {
                object,
                target: l.targets[usize::from(object)],
                object_offset: at,
                len: 1,
                file_offset: o,
            }),
        }
    }
    pieces
}

#[test]
fn map_agrees_with_the_bytes_one_by_one() {
    // The arithmetic does not care how large a stripe is, so a stripe of
    // 4 bytes lets every byte be checked.
    let mut rng = Rng::new(5);
    for c in 1..=6u16 {
        for s in [1u64, 3, 4] {
            let l = striped(s, c);
            for offset in 0..3 * s * u64::from(c) {
                for len in 0..4 * s * u64::from(c) + 2 {
                    assert_eq!(
                        l.map(offset, len),
                        by_bytes(&l, offset, len),
                        "S = {s}, C = {c}: map({offset}, {len})"
                    );
                }
            }
        }
    }
    // And far into a large file with real stripe sizes, at random.
    for _ in 0..200 {
        let l = striped(STRIPE_UNIT * (1 + rng.below(4)), 1 + rng.below(8) as u16);
        let offset = rng.below(1 << 36);
        let len = rng.below(3 * l.row());
        let pieces = l.map(offset, len);
        assert_eq!(pieces.iter().map(|p| p.len).sum::<u64>(), len);
        for p in &pieces {
            assert_eq!(
                l.place(p.file_offset),
                (p.file_offset / l.stripe_size(), p.object, p.object_offset)
            );
            // The piece's last byte is the last byte of the range in its object.
            let last = l.file_offset(p.object, p.object_offset + p.len - 1);
            assert!(last < offset + len && last >= p.file_offset);
        }
    }
}

#[test]
fn ranges_at_a_stripe_boundary() {
    let l = striped(MIB, 4);
    let piece = |object: u16, object_offset: u64, len: u64, file_offset: u64| Piece {
        object,
        target: 10 + object,
        object_offset,
        len,
        file_offset,
    };
    // The last byte of stripe 0, then the first of stripe 1.
    assert_eq!(l.map(MIB - 1, 1), [piece(0, MIB - 1, 1, MIB - 1)]);
    assert_eq!(l.map(MIB, 1), [piece(1, 0, 1, MIB)]);
    // Two bytes across the boundary: two pieces, in file order.
    assert_eq!(
        l.map(MIB - 1, 2),
        [piece(0, MIB - 1, 1, MIB - 1), piece(1, 0, 1, MIB)]
    );
    // A range that starts in object 2 comes back object 2 first.
    assert_eq!(
        l.map(2 * MIB + 10, 3 * MIB),
        [
            piece(2, 10, MIB - 10, 2 * MIB + 10),
            piece(3, 0, MIB, 3 * MIB),
            piece(0, MIB, MIB, 4 * MIB),
            piece(1, MIB, 10, 5 * MIB),
        ]
    );
    // More than a row: object 0 has two stripes of the range, contiguous in
    // the object, but not in the file.
    assert_eq!(
        l.map(0, 5 * MIB),
        [
            piece(0, 0, 2 * MIB, 0),
            piece(1, 0, MIB, MIB),
            piece(2, 0, MIB, 2 * MIB),
            piece(3, 0, MIB, 3 * MIB),
        ]
    );
    assert_eq!(
        l.file_ranges(&l.map(0, 5 * MIB)[0]),
        [(0, MIB), (4 * MIB, MIB)]
    );
    assert!(l.map(12345, 0).is_empty(), "no pieces for no bytes");
}

#[test]
fn the_fewest_bytes_that_touch_every_object_are_c_minus_2_stripes_plus_2() {
    for c in 2..=6u16 {
        for s in [1u64, 2, 5] {
            let l = striped(s, c);
            let least = (u64::from(c) - 2) * s + 2;
            let touches_all = |offset: u64, len: u64| l.map(offset, len).len() == usize::from(c);
            assert!(
                touches_all(s - 1, least),
                "C = {c}, S = {s}: from the last byte of a stripe"
            );
            for offset in 0..2 * l.row() {
                assert!(
                    !touches_all(offset, least - 1),
                    "C = {c}, S = {s}: {} bytes from {offset}",
                    least - 1
                );
            }
        }
    }
}

#[test]
fn the_targets_go_round_robin() {
    let spec = LayoutSpec::default();
    assert_eq!(Layout::choose(spec, 0, 8).unwrap().targets, [0, 1, 2, 3]);
    assert_eq!(
        Layout::choose(spec, 6, 8).unwrap().targets,
        [6, 7, 0, 1],
        "round the end"
    );
    assert_eq!(
        Layout::choose(LayoutSpec::mirrored(MIB, 3), 5, 8)
            .unwrap()
            .targets,
        [5, 6, 7, 0, 1, 2]
    );
    assert_eq!(
        Layout::choose(LayoutSpec::erasure(MIB, 4, 2), 3, 6)
            .unwrap()
            .targets,
        [3, 4, 5, 0, 1, 2]
    );
    assert_eq!(
        Layout::choose(LayoutSpec::striped(MIB, 8), 0, 8)
            .unwrap()
            .targets,
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(
        Layout::choose(LayoutSpec::striped(MIB, 9), 0, 8),
        Err(FsError::Invalid),
        "wider than the cluster"
    );
    assert_eq!(
        Layout::choose(LayoutSpec::mirrored(MIB, 5), 0, 8),
        Err(FsError::Invalid)
    );
    assert_eq!(
        Layout::choose(spec, 8, 8),
        Err(FsError::Invalid),
        "no target 8"
    );
}

#[test]
fn specs_are_checked() {
    let good = [
        LayoutSpec::striped(STRIPE_UNIT, 1),
        LayoutSpec::striped(MAX_STRIPE_SIZE, 1),
        LayoutSpec::striped(3 * STRIPE_UNIT, 7),
        LayoutSpec::mirrored(MIB, 2),
        LayoutSpec::erasure(MIB, 4, 2),
        LayoutSpec::erasure(MIB, 2, 1),
        LayoutSpec::erasure(MIB, 200, 56),
    ];
    for spec in good {
        assert_eq!(spec.check(), Ok(()), "{spec:?}");
    }
    let bad = [
        LayoutSpec::striped(0, 4),
        LayoutSpec::striped(4 * KIB, 4),
        LayoutSpec::striped(STRIPE_UNIT + 1, 4),
        LayoutSpec::striped(MAX_STRIPE_SIZE + STRIPE_UNIT, 4),
        LayoutSpec::striped(MIB, 0),
        LayoutSpec::erasure(MIB, 0, 2),
        LayoutSpec::erasure(MIB, 4, 0),
        LayoutSpec::erasure(MIB, 200, 57),
        // m >= k: the shards a write missed could decode a row alone.
        LayoutSpec::erasure(MIB, 1, 1),
        LayoutSpec::erasure(MIB, 2, 2),
        LayoutSpec::erasure(MIB, 3, 4),
        LayoutSpec {
            stripe_size: MIB,
            count: 3,
            redundancy: Redundancy::Erasure { k: 4, m: 2 },
        },
    ];
    for spec in bad {
        assert_eq!(spec.check(), Err(FsError::Invalid), "{spec:?}");
        assert_eq!(
            Layout::choose(spec, 0, 512),
            Err(FsError::Invalid),
            "{spec:?}"
        );
    }
    assert_eq!(LayoutSpec::default(), LayoutSpec::striped(MIB, 4));
    assert_eq!(LayoutSpec::erasure(MIB, 4, 2).width(), 6);
    assert_eq!(LayoutSpec::mirrored(MIB, 4).width(), 8);
}

#[test]
fn copies_lengths_and_the_size_from_the_objects() {
    let mirror = Layout {
        spec: LayoutSpec::mirrored(MIB, 3),
        targets: vec![5, 6, 7, 0, 1, 2],
    };
    assert_eq!(mirror.copies(0), [5, 6]);
    assert_eq!(mirror.copies(2), [1, 2]);
    assert_eq!(
        mirror.map(MIB, 1)[0].target,
        7,
        "a piece names its first copy"
    );
    let ec = Layout {
        spec: LayoutSpec::erasure(MIB, 4, 2),
        targets: vec![2, 3, 4, 5, 6, 7],
    };
    assert_eq!(ec.copies(5), [7], "parity shard 5");
    assert_eq!(ec.row(), 4 * MIB);
    // Every shard holds whole rows.
    for object in 0..6 {
        assert_eq!(ec.object_len(object, 0), 0);
        assert_eq!(ec.object_len(object, 1), MIB);
        assert_eq!(ec.object_len(object, 4 * MIB), MIB);
        assert_eq!(ec.object_len(object, 4 * MIB + 1), 2 * MIB);
    }

    let l = striped(MIB, 4);
    // 5.5 MiB: object 0 has stripes 0 and 4, object 1 stripes 1 and the
    // half stripe 5, objects 2 and 3 one stripe each.
    let size = 5 * MIB + MIB / 2;
    let lens: Vec<u64> = (0..4).map(|j| l.object_len(j, size)).collect();
    assert_eq!(lens, [2 * MIB, MIB + MIB / 2, MIB, MIB]);
    assert_eq!(l.size_from_objects(&lens), size);
    // A hole at the end of object 0 does not hide object 1's later byte.
    assert_eq!(l.size_from_objects(&[MIB, 1, 0, 0]), MIB + 1);
    assert_eq!(l.size_from_objects(&[0, 0, 0, 0]), 0);
    assert_eq!(l.size_from_objects(&[MIB + 1, 0, 0, 0]), 4 * MIB + 1);

    let mut rng = Rng::new(9);
    for _ in 0..1_000 {
        let l = striped(STRIPE_UNIT * (1 + rng.below(16)), 1 + rng.below(8) as u16);
        let size = rng.below(1 << 34);
        let lens: Vec<u64> = (0..l.count()).map(|j| l.object_len(j, size)).collect();
        assert_eq!(
            lens.iter().sum::<u64>(),
            size,
            "the objects hold every byte once"
        );
        assert_eq!(l.size_from_objects(&lens), size, "{l:?}, {size} bytes");
    }
}
