//! Milestone 2: the XOR chunk, byte for byte, and the store with its
//! inverted index.
//!
//! The expected bytes were computed by a separate model of
//! `tsdb/chunkenc/xor.go` at v3.16.0 (written in Python from the Go
//! source), not by this crate.

mod common;

use common::*;
use watch::chunk::{self, AppendError, Chunk, DecodeError, MAX_SAMPLES};
use watch::labels::{STALE_NAN, stale_nan};
use watch::promql::{MatchOp, Matcher};
use watch::rng::Rng;
use watch::store::{self, Store};

fn chunk_of(samples: &[(i64, f64)]) -> Chunk {
    let mut c = Chunk::new();
    for &(t, v) in samples {
        c.append(t, v).unwrap();
    }
    c
}

fn bytes_of(samples: &[(i64, f64)]) -> Vec<u8> {
    chunk_of(samples).bytes().to_vec()
}

#[test]
fn one_sample_is_the_count_a_varint_time_and_64_value_bits() {
    // 1000 zigzagged is 2000: 0xd0 0x0f. 1.0 is 0x3ff0000000000000.
    assert_eq!(
        bytes_of(&[(1000, 1.0)]),
        [
            0x00, 0x01, 0xd0, 0x0f, 0x3f, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
        ]
    );
    // A time before the epoch: -1 zigzags to 1.
    assert_eq!(
        bytes_of(&[(-1, 2.5), (0, 2.5)]),
        [
            0x00, 0x02, 0x01, 0x40, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00
        ]
    );
    assert_eq!(Chunk::new().bytes(), [0, 0], "an empty chunk is its header");
}

#[test]
fn a_steady_series_costs_two_bits_a_sample() {
    // Second sample: delta 15000 as an unsigned varint (0x98 0x75), value
    // unchanged ('0'); third: delta of deltas 0 ('0') and value '0'.
    let b = bytes_of(&[(1000, 1.0), (16000, 1.0), (31000, 1.0)]);
    assert_eq!(
        b,
        [
            0x00, 0x03, 0xd0, 0x0f, 0x3f, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x98, 0x75,
            0x00
        ]
    );
    let mut c = Chunk::new();
    for k in 0..MAX_SAMPLES as i64 {
        c.append(k * 15_000, 42.0).unwrap();
    }
    // The header, time 0 in one byte and 8 bytes of value; the delta 15000
    // in two bytes and the second value's one bit; then 2 bits a sample:
    // 118 × 2 = 236 bits.
    assert_eq!(c.bytes().len(), 2 + 1 + 8 + 2 + (1 + 236usize).div_ceil(8));
}

#[test]
fn the_lessons_counter_and_its_reset() {
    // 100, 115, 130, 145 at 5, 20, 35, 50 s.
    assert_eq!(
        bytes_of(&[
            (5000, 100.0),
            (20000, 115.0),
            (35000, 130.0),
            (50000, 145.0)
        ]),
        [
            0x00, 0x04, 0x90, 0x4e, 0x40, 0x59, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x98, 0x75,
            0xda, 0x2d, 0xda, 0x87, 0xf2, 0xdc, 0x2c, 0xc0
        ]
    );
    // 100, 115, 5, 20.
    assert_eq!(
        bytes_of(&[(5000, 100.0), (20000, 115.0), (35000, 5.0), (50000, 20.0)]),
        [
            0x00, 0x04, 0x90, 0x4e, 0x40, 0x59, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x98, 0x75,
            0xda, 0x2d, 0xda, 0x49, 0x91, 0xa4, 0x00
        ]
    );
}

/// Samples at 0 and 1 000 000, then at 2 000 000 + dod: a delta of deltas
/// `dod`.
fn dod_bytes(dod: i64) -> Vec<u8> {
    bytes_of(&[(0, 0.0), (1_000_000, 0.0), (2_000_000 + dod, 0.0)])
}

#[test]
fn delta_of_delta_classes_are_14_17_20_and_64_bits_with_their_edges() {
    // The prefix of all: count 3, time 0 (one byte), value 0.0, delta
    // 1 000 000 (0xc0 0x84 0x3d).
    let prefix = [0x00, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0x84, 0x3d];
    let cases: &[(i64, &[u8])] = &[
        // '10' + 14 bits, then the value's '0'.
        (1, &[0x40, 0x00, 0x80]),
        (-1, &[0x5f, 0xff, 0x80]),
        // The edges of the 14-bit class: 8192 is in, -8192 is out.
        (8192, &[0x50, 0x00, 0x00]),
        (-8191, &[0x50, 0x00, 0x80]),
        (-8192, &[0x6f, 0x00, 0x00]),
        (8193, &[0x61, 0x00, 0x08]),
        // The 17-bit class: 65536 in, -65536 out.
        (65536, &[0x68, 0x00, 0x00]),
        (-65535, &[0x68, 0x00, 0x08]),
        (-65536, &[0x77, 0x80, 0x00, 0x00]),
        (65537, &[0x70, 0x80, 0x00, 0x80]),
        // The 20-bit class: 524288 in, -524288 out, to 64 bits.
        (524288, &[0x74, 0x00, 0x00, 0x00]),
        (-524287, &[0x74, 0x00, 0x00, 0x80]),
        (
            -524288,
            &[0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc0, 0x00, 0x00],
        ),
        (
            524289,
            &[0x78, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x08],
        ),
    ];
    for (dod, tail) in cases {
        let want: Vec<u8> = prefix.iter().chain(tail.iter()).copied().collect();
        assert_eq!(
            dod_bytes(*dod),
            want,
            "delta of deltas {dod}: Prometheus's classes are 14, 17, 20 and 64 bits on milliseconds (Gorilla's paper has 7, 9, 12 and 32 on seconds), each from -(2^(n-1) - 1) to 2^(n-1)"
        );
        let back = chunk::decode(&want).expect("decodes");
        assert_eq!(
            back[2].0,
            2_000_000 + dod,
            "reading back delta of deltas {dod}"
        );
    }
}

#[test]
fn leading_zeros_above_31_are_written_as_31() {
    // 1.0, then the next float up: the XOR is 1, 63 leading zeros, which
    // 5 bits cannot hold: written as 31, so 33 significant bits.
    let next = f64::from_bits(1.0f64.to_bits() + 1);
    let want = [
        0x00, 0x02, 0x00, 0x3f, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8, 0x07, 0xff, 0x08,
        0x00, 0x00, 0x00, 0x04,
    ];
    assert_eq!(bytes_of(&[(0, 1.0), (1000, next)]), want);
    let back = chunk::decode(&want).unwrap();
    assert_eq!(back[1].1.to_bits(), next.to_bits());
}

#[test]
fn sixty_four_significant_bits_are_written_as_zero() {
    // 0.0, then a value whose XOR with it has no leading or trailing zero.
    let v = f64::from_bits(0x8000_0000_0000_0001);
    let want = [
        0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8, 0x07, 0xc0, 0x04,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08,
    ];
    assert_eq!(bytes_of(&[(0, 0.0), (1000, v)]), want);
    assert_eq!(chunk::decode(&want).unwrap()[1].1.to_bits(), v.to_bits());
}

#[test]
fn an_xor_inside_the_stored_window_reuses_it() {
    // 1.0, 3.0, 2.0: the second XOR fits the window of the first, so it is
    // written as '10' and the window's bits, without new counts.
    let want = [
        0x00, 0x03, 0x00, 0x3f, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8, 0x07, 0xc2, 0x67,
        0xff, 0xa0, 0x01,
    ];
    assert_eq!(bytes_of(&[(0, 1.0), (1000, 3.0), (2000, 2.0)]), want);
}

#[test]
fn every_nan_and_the_stale_marker_come_back_bit_for_bit() {
    let values = [
        stale_nan(),
        f64::NAN,
        f64::from_bits(0x7ff8_0000_0000_0001),
        f64::from_bits(0xfff0_0000_dead_beef),
        f64::INFINITY,
        -0.0,
        0.0,
        f64::MIN_POSITIVE / 2.0,
        stale_nan(),
    ];
    let samples: Vec<(i64, f64)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| (i as i64 * 15_000, *v))
        .collect();
    let c = chunk_of(&samples);
    let back = chunk::decode(c.bytes()).unwrap();
    assert_eq!(back.len(), values.len());
    for (i, ((_, got), want)) in back.iter().zip(values).enumerate() {
        assert_eq!(got.to_bits(), want.to_bits(), "value {i}");
    }
    assert_eq!(back[0].1.to_bits(), STALE_NAN);
    let again: Vec<u64> = c.samples().iter().map(|s| s.1.to_bits()).collect();
    assert_eq!(again, values.map(f64::to_bits));
}

#[test]
fn appends_must_go_forward_and_stop_at_120() {
    let mut c = Chunk::new();
    c.append(1000, 1.0).unwrap();
    assert_eq!(c.append(1000, 2.0), Err(AppendError::OutOfOrder));
    assert_eq!(c.append(999, 2.0), Err(AppendError::OutOfOrder));
    for k in 1..MAX_SAMPLES as i64 {
        c.append(1000 + k, 1.0).unwrap();
    }
    assert_eq!(c.len(), 120);
    assert_eq!(c.append(5000, 1.0), Err(AppendError::Full));
    assert_eq!((c.min_time(), c.max_time()), (Some(1000), Some(1119)));
}

#[test]
fn random_series_round_trip() {
    let mut rng = Rng::new(7);
    for case in 0..400 {
        let mut c = Chunk::new();
        let mut want = Vec::new();
        let mut t = rng.below(1 << 40) as i64 - (1 << 39);
        let mut v = rng.range(-1e6, 1e6);
        for _ in 0..1 + rng.below(MAX_SAMPLES as u64) {
            // Mostly steady steps with jitter, sometimes a gap of any size.
            t += match rng.below(10) {
                0 => 1 + rng.below(1 << 33) as i64,
                1 => 1,
                _ => 15_000 + rng.below(200) as i64 - 100,
            };
            v = match rng.below(6) {
                0 => v,
                1 => v + 1.0,
                2 => f64::from_bits(rng.next_u64()),
                3 => (rng.below(100) as f64) * 0.5,
                _ => v * rng.range(0.9, 1.1),
            };
            c.append(t, v).unwrap();
            want.push((t, v));
        }
        let back = chunk::decode(c.bytes()).unwrap_or_else(|e| panic!("case {case}: {e:?}"));
        assert_eq!(back.len(), want.len(), "case {case}");
        for ((bt, bv), (wt, wv)) in back.iter().zip(&want) {
            assert_eq!((bt, bv.to_bits()), (wt, wv.to_bits()), "case {case}");
        }
    }
}

#[test]
fn damaged_bytes_are_an_error_never_a_panic() {
    let good = bytes_of(&[
        (5000, 100.0),
        (20000, 115.0),
        (35000, 130.0),
        (50000, 145.0),
    ]);
    assert_eq!(
        chunk::decode(&good[..good.len() - 3]),
        Err(DecodeError::Truncated)
    );
    assert_eq!(chunk::decode(&[0x00]), Err(DecodeError::Truncated));
    assert_eq!(chunk::decode(&[0x00, 0x00]), Ok(vec![]));
    // A first time whose varint never ends.
    assert_eq!(
        chunk::decode(&[
            0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01
        ]),
        Err(DecodeError::Corrupt)
    );
    let mut rng = Rng::new(99);
    for _ in 0..20_000 {
        let mut b = good.clone();
        let at = rng.below(b.len() as u64) as usize;
        b[at] = rng.below(256) as u8;
        b.truncate(b.len() - rng.below(4) as usize);
        let _ = chunk::decode(&b);
    }
}

#[test]
fn a_series_is_its_labels_and_gets_an_id_in_order() {
    let mut s = Store::new();
    let a = series("x", &[("node", "n1")]);
    let b = series("x", &[("node", "n2")]);
    assert_eq!(s.append(&a, 1000, 1.0), Ok(0));
    assert_eq!(s.append(&b, 1000, 1.0), Ok(1));
    assert_eq!(s.append(&a, 2000, 2.0), Ok(0));
    assert_eq!(s.lookup(&b), Some(1));
    assert_eq!(s.lookup(&series("x", &[])), None);
    assert_eq!(s.labels(1), &b);
    assert_eq!(s.len(), 2);
    let st = s.stats();
    assert_eq!((st.series, st.samples, st.chunks), (2, 3, 2));
}

#[test]
fn out_of_order_and_duplicates_as_the_head_does_it() {
    let mut s = Store::new();
    let a = series("x", &[]);
    s.append(&a, 2000, 1.0).unwrap();
    assert_eq!(s.append(&a, 1000, 1.0), Err(store::AppendError::OutOfOrder));
    assert_eq!(
        s.append(&a, 2000, 1.0),
        Ok(0),
        "same time, same value: a no-op"
    );
    assert_eq!(s.append(&a, 2000, 2.0), Err(store::AppendError::Duplicate));
    assert_eq!(s.stats().samples, 1);
    // Bits, not equality: NaN again is the same sample, the stale marker
    // after a NaN is not.
    s.append(&a, 3000, f64::NAN).unwrap();
    assert_eq!(s.append(&a, 3000, f64::NAN), Ok(0));
    assert_eq!(
        s.append(&a, 3000, stale_nan()),
        Err(store::AppendError::Duplicate)
    );
}

#[test]
fn postings_are_sorted_and_select_intersects_them() {
    let mut s = Store::new();
    for i in 0..30 {
        let node = format!("n{}", i % 3);
        let job = if i % 2 == 0 { "node" } else { "gpu" };
        s.append(
            &series(
                &format!("m{}", i % 5),
                &[("node", node.as_str()), ("job", job)],
            ),
            0,
            1.0,
        )
        .unwrap();
    }
    let p = s.postings("node", "n1");
    assert!(
        p.windows(2).all(|w| w[0] < w[1]),
        "postings are increasing: {p:?}"
    );
    assert_eq!(p.len(), 10);
    assert!(s.postings("node", "n9").is_empty());
    assert_eq!(s.postings("__name__", "m0"), [0, 5, 10, 15, 20, 25]);
    let got = s.select(&[
        Matcher::equal("__name__", "m0"),
        Matcher::equal("node", "n1"),
    ]);
    assert_eq!(got, [10, 25]);
    let got = s.select(&[
        Matcher::equal("__name__", "m1"),
        Matcher::new("job", MatchOp::NotEqual, "gpu"),
    ]);
    assert_eq!(got, [6, 16, 26]);
    let got = s.select(&[
        Matcher::new("node", MatchOp::Alternatives, "n0|n2"),
        Matcher::equal("job", "gpu"),
        Matcher::equal("__name__", "m3"),
    ]);
    assert_eq!(got, [3, 23]);
    assert!(
        s.select(&[
            Matcher::equal("__name__", "m0"),
            Matcher::equal("node", "n7")
        ])
        .is_empty()
    );
}

#[test]
fn a_missing_label_matches_the_empty_value() {
    let mut s = Store::new();
    s.append(&series("x", &[("a", "1")]), 0, 1.0).unwrap();
    s.append(&series("x", &[]), 0, 1.0).unwrap();
    s.append(&series("y", &[]), 0, 1.0).unwrap();
    assert_eq!(
        s.select(&[Matcher::equal("__name__", "x"), Matcher::equal("a", "")]),
        [1]
    );
    assert_eq!(
        s.select(&[
            Matcher::equal("__name__", "x"),
            Matcher::new("a", MatchOp::NotEqual, "")
        ]),
        [0]
    );
    assert_eq!(
        s.select(&[Matcher::new("a", MatchOp::Alternatives, "1|")]),
        [0, 1, 2],
        "an alternative that is empty matches the series without the label"
    );
}

#[test]
fn samples_are_read_in_a_left_open_window_across_chunks() {
    let mut s = Store::new();
    let a = series("x", &[]);
    for k in 0..300 {
        s.append(&a, k * 1000, k as f64).unwrap();
    }
    assert_eq!(s.stats().chunks, 3, "a chunk is cut at 120 samples");
    let w = s.samples(0, 100_000, 130_000);
    assert_eq!(w.first(), Some(&(101_000, 101.0)), "the start is left out");
    assert_eq!(w.last(), Some(&(130_000, 130.0)), "the end is kept");
    assert_eq!(w.len(), 30);
    assert_eq!(
        s.samples(0, 118_000, 121_000).len(),
        3,
        "across a chunk boundary"
    );
    assert!(s.samples(0, 299_000, 400_000).is_empty());
    assert_eq!(s.samples(0, -1, 0), [(0, 0.0)]);
}

#[test]
fn truncation_drops_old_chunks_and_keeps_the_head() {
    let mut s = Store::new();
    let a = series("x", &[]);
    let b = series("y", &[]);
    for k in 0..300 {
        s.append(&a, k * 1000, 1.0).unwrap();
    }
    s.append(&b, 0, 1.0).unwrap();
    s.truncate_before(250_000);
    // Chunk one ends at 119 s, two at 239 s: both dropped. The head (from
    // 240 s) stays, and y's only chunk stays though it is old.
    assert_eq!(s.stats().chunks, 2);
    assert_eq!(s.samples(0, -1, 1_000_000).first(), Some(&(240_000, 1.0)));
    assert_eq!(s.samples(1, -1, 1_000_000), [(0, 1.0)]);
    assert_eq!(s.len(), 2, "series stay");
    // And appending goes on.
    s.append(&a, 300_000, 2.0).unwrap();
}

#[test]
fn the_stats_count_bytes() {
    let mut s = Store::new();
    let a = series("x", &[]);
    for k in 0..4 {
        s.append(&a, 5000 + k * 15_000, 100.0 + 15.0 * k as f64)
            .unwrap();
    }
    assert_eq!(
        s.stats().chunk_bytes,
        22,
        "the lesson's counter is 22 bytes"
    );
}

#[test]
fn exactly_32_leading_zeros_are_written_as_31() {
    // The XOR is 1 << 31: 32 leading zeros, which 5 bits cannot hold
    // either. Written as 31 ('11111'), then 2 significant bits ('000010'
    // and '01'): '11' '11111' '000010' '01' = 0xfe 0x12.
    let v = f64::from_bits(1.0f64.to_bits() ^ (1 << 31));
    let want = [
        0x00, 0x02, 0x00, 0x3f, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8, 0x07, 0xfe, 0x12,
    ];
    assert_eq!(bytes_of(&[(0, 1.0), (1000, v)]), want);
    assert_eq!(chunk::decode(&want).unwrap()[1].1.to_bits(), v.to_bits());
}

#[test]
fn the_window_is_reused_with_exactly_its_leading_zeros() {
    // The first XOR (0b11 << 40) stores a window of 22 leading and 40
    // trailing zeros. The second (0b10 << 40) has 22 leading zeros, not
    // more, and 41 trailing: it fits, so '0' (delta of deltas), then '10'
    // and the window's 2 bits: '0' '10' '10'.
    let v1 = f64::from_bits(1.0f64.to_bits() ^ (0b11 << 40));
    let v2 = f64::from_bits(v1.to_bits() ^ (0b10 << 40));
    let want = [
        0x00, 0x03, 0x00, 0x3f, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8, 0x07, 0xec, 0x16,
        0xa0,
    ];
    assert_eq!(bytes_of(&[(0, 1.0), (1000, v1), (2000, v2)]), want);
    let back = chunk::decode(&want).unwrap();
    assert_eq!(back[2].1.to_bits(), v2.to_bits());
}

#[test]
fn truncation_keeps_a_chunk_that_ends_at_the_cut() {
    let mut s = Store::new();
    let a = series("x", &[]);
    for k in 0..300 {
        s.append(&a, k * 1000, 1.0).unwrap();
    }
    // The first chunk ends at 119 s: not older than 119 s, so it stays.
    s.truncate_before(119_000);
    assert_eq!(s.stats().chunks, 3);
    s.truncate_before(119_001);
    assert_eq!(s.stats().chunks, 2);
}
