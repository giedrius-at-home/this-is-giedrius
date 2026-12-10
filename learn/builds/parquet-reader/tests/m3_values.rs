//! Milestone 3: PLAIN, bit-packing, and the hybrid of run lengths and
//! bit-packing.
//!
//! Run with `cargo test --test m3_values`.
//!
//! The encodings are in the documentation of `src/encoding.rs`. The bytes
//! come from the specification's and the lesson's own examples, and from
//! the tests' writer in `tests/common`, which packs and runs values at
//! every width.

mod common;

use common::{hex, pack, packed_run, rle_run, varint, with_length};
use parquet_reader::{
    Error, PhysicalType, Values, bit_width, hybrid, hybrid_with_length, plain, unpack,
};

fn corrupt<T: std::fmt::Debug>(result: Result<T, Error>, what: &str) {
    match result {
        Err(Error::Corrupt(_)) => {}
        other => panic!("{what}: expected Error::Corrupt, got {other:?}"),
    }
}

/// Numbers that look random and are the same on every run.
fn numbers(seed: u64, count: usize) -> Vec<u64> {
    let mut x = seed | 1;
    (0..count)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        })
        .collect()
}

fn mask(width: u32) -> u64 {
    if width == 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    }
}

#[test]
fn the_width_of_a_number_is_the_bits_it_takes() {
    let cases = [
        (0u64, 0u8),
        (1, 1),
        (2, 2),
        (3, 2),
        (4, 3),
        (7, 3),
        (8, 4),
        (255, 8),
        (256, 9),
        (u64::from(u32::MAX), 32),
        (u64::MAX, 64),
    ];
    for (max, width) in cases {
        assert_eq!(bit_width(max), width, "{max}");
    }
}

#[test]
fn zero_to_seven_at_three_bits_are_88_c6_fa() {
    // The example of the specification and of the lesson *Encodings: the
    // same values in fewer bits*.
    assert_eq!(
        unpack(&hex("88 c6 fa"), 3, 8).unwrap(),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    // Fewer values than the bytes hold: the rest is not looked at.
    assert_eq!(unpack(&hex("88 c6 fa"), 3, 5).unwrap(), [0, 1, 2, 3, 4]);
    // Width 0 takes no bytes at all.
    assert_eq!(unpack(&[], 0, 4).unwrap(), [0, 0, 0, 0]);
    assert_eq!(unpack(&[], 7, 0).unwrap(), Vec::<u64>::new());
}

#[test]
fn bit_packing_at_every_width_from_1_to_64() {
    for width in 1..=64u32 {
        for count in [1, 7, 8, 9, 33] {
            let values: Vec<u64> = numbers(u64::from(width) * 1000 + count as u64, count)
                .iter()
                .map(|v| v & mask(width))
                .collect();
            let bytes = pack(&values, width);
            assert_eq!(bytes.len(), (count * width as usize).div_ceil(8));
            assert_eq!(
                unpack(&bytes, width as u8, count).unwrap(),
                values,
                "width {width}, {count} values"
            );
            corrupt(
                unpack(&bytes[..bytes.len() - 1], width as u8, count),
                &format!("width {width}, {count} values, a byte short"),
            );
        }
    }
    corrupt(unpack(&[0; 100], 65, 1), "a width of 65");
    corrupt(unpack(&[0; 8], 64, usize::MAX), "more values than bits");
}

#[test]
fn a_bit_packed_run_of_the_hybrid() {
    // The lesson's eight values 0 to 7 at width 3: one group, so the header
    // is (1 << 1) | 1 = 3.
    let (values, used) = hybrid(&hex("03 88 c6 fa"), 3, 8).unwrap();
    assert_eq!(values, [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(used, 4);
    // Only 6 wanted: the run is still read to its end, and the last two
    // values are its padding.
    let (values, used) = hybrid(&hex("03 88 c6 fa ff"), 3, 6).unwrap();
    assert_eq!(values, [0, 1, 2, 3, 4, 5]);
    assert_eq!(used, 4);
}

#[test]
fn a_run_length_run_of_the_hybrid() {
    // Eight nulls of the lesson: a run of 8 of the level 0 at width 1.
    assert_eq!(hybrid(&hex("10 00"), 1, 8).unwrap(), (vec![0; 8], 2));
    // A run of 300 at width 9 takes a varint header and two value bytes.
    let (values, used) = hybrid(&hex("d8 04 0b 01"), 9, 300).unwrap();
    assert_eq!((values.len(), used), (300, 4));
    assert!(values.iter().all(|&v| v == 267));
    // At width 0 a run has no value bytes, and every value is 0.
    assert_eq!(hybrid(&hex("0a"), 0, 5).unwrap(), (vec![0; 5], 1));
    // A run longer than the values wanted is cut where they end.
    let mut bytes = varint(1_000_000_000 << 1);
    bytes.push(1);
    assert_eq!(hybrid(&bytes, 1, 3).unwrap(), (vec![1, 1, 1], bytes.len()));
}

#[test]
fn runs_of_both_kinds_at_every_width_from_0_to_32() {
    for width in 0..=32u32 {
        let top = mask(width) as u32;
        let random: Vec<u32> = numbers(u64::from(width) + 7, 21)
            .iter()
            .map(|&v| v as u32 & top)
            .collect();
        let mut bytes = Vec::new();
        let mut want = Vec::new();
        bytes.extend(rle_run(5, top, width));
        want.extend([top; 5]);
        bytes.extend(packed_run(&random[..16], width));
        want.extend(&random[..16]);
        bytes.extend(rle_run(1, 0, width));
        want.push(0);
        bytes.extend(packed_run(&random[16..], width));
        want.extend(&random[16..]);
        let (values, used) = hybrid(&bytes, width as u8, want.len()).unwrap();
        assert_eq!(values, want, "width {width}");
        assert_eq!(used, bytes.len(), "width {width}");
        for cut in 0..bytes.len() {
            corrupt(
                hybrid(&bytes[..cut], width as u8, want.len()),
                &format!("width {width}, cut at {cut}"),
            );
        }
    }
    corrupt(hybrid(&hex("02 00 00 00 00 00"), 33, 1), "a width of 33");
}

#[test]
fn the_hybrid_with_its_length_before_it() {
    let runs = [packed_run(&[1, 0, 1], 1), rle_run(4, 1, 1)].concat();
    let bytes = [with_length(&runs), hex("ff ff")].concat();
    let (values, used) = hybrid_with_length(&bytes, 1, 11).unwrap();
    assert_eq!(values, [1, 0, 1, 0, 0, 0, 0, 0, 1, 1, 1]);
    assert_eq!(
        used,
        4 + runs.len(),
        "the bytes after the length are not taken"
    );

    corrupt(hybrid_with_length(&hex("02 00 00"), 1, 1), "three bytes");
    corrupt(
        hybrid_with_length(&hex("09 00 00 00 10 00"), 1, 8),
        "a length past the end",
    );
    // The runs inside the length end before the values do, though there
    // are bytes after it.
    let bytes = [with_length(&rle_run(2, 1, 1)), rle_run(2, 1, 1)].concat();
    corrupt(
        hybrid_with_length(&bytes, 1, 4),
        "runs that end inside the length",
    );
}

#[test]
fn plain_booleans_are_bits_the_first_in_the_lowest() {
    // 0x05 = 0000 0101 and 0x80 = 1000 0000.
    let (values, used) = plain(&hex("05 80"), PhysicalType::Boolean, None, 16).unwrap();
    let mut want = vec![false; 16];
    want[0] = true;
    want[2] = true;
    want[15] = true;
    assert_eq!(values, Values::Boolean(want));
    assert_eq!(used, 2);
    let (values, used) = plain(&hex("05 80"), PhysicalType::Boolean, None, 3).unwrap();
    assert_eq!(
        (values, used),
        (Values::Boolean(vec![true, false, true]), 1)
    );
    corrupt(
        plain(&hex("05"), PhysicalType::Boolean, None, 9),
        "nine booleans in a byte",
    );
}

#[test]
fn plain_numbers_are_little_endian() {
    let bytes = hex("ff ff ff ff 21 01 00 00 00 00 00 80");
    assert_eq!(
        plain(&bytes, PhysicalType::Int32, None, 3).unwrap(),
        (Values::Int32(vec![-1, 289, i32::MIN]), 12)
    );
    let bytes = hex("81 bb 00 00 00 00 00 00 ff ff ff ff ff ff ff 7f");
    assert_eq!(
        plain(&bytes, PhysicalType::Int64, None, 2).unwrap(),
        (Values::Int64(vec![48001, i64::MAX]), 16)
    );
    let bytes = hex("00 00 c0 3f 00 00 80 ff");
    assert_eq!(
        plain(&bytes, PhysicalType::Float, None, 2).unwrap(),
        (Values::Float(vec![1.5, f32::NEG_INFINITY]), 8)
    );
    let bytes = hex("00 00 00 00 00 00 f8 3f 00 00 00 00 00 00 00 80");
    let (values, used) = plain(&bytes, PhysicalType::Double, None, 2).unwrap();
    assert_eq!(used, 16);
    let Values::Double(v) = values else {
        panic!("{values:?}")
    };
    assert_eq!((v[0], v[1].to_bits()), (1.5, (-0.0f64).to_bits()));

    // Fewer values than the bytes hold: only theirs are taken.
    assert_eq!(
        plain(&hex("01 00 00 00 02"), PhysicalType::Int32, None, 1)
            .unwrap()
            .1,
        4
    );
    for (physical, width) in [
        (PhysicalType::Int32, 4),
        (PhysicalType::Int64, 8),
        (PhysicalType::Float, 4),
        (PhysicalType::Double, 8),
    ] {
        corrupt(
            plain(&vec![0; 3 * width - 1], physical, None, 3),
            &format!("{physical:?}"),
        );
        corrupt(
            plain(&[0; 16], physical, None, usize::MAX),
            &format!("{physical:?}, a count past memory"),
        );
    }
}

#[test]
fn plain_byte_arrays_have_a_length_before_each() {
    // "Ede", "", "Köln": lengths 3, 0 and 5.
    let bytes = hex("03 00 00 00 45 64 65 00 00 00 00 05 00 00 00 4b c3 b6 6c 6e ff");
    let (values, used) = plain(&bytes, PhysicalType::ByteArray, None, 3).unwrap();
    assert_eq!(used, bytes.len() - 1);
    assert_eq!(
        values,
        Values::Bytes {
            offsets: vec![0, 3, 3, 8],
            data: "EdeKöln".as_bytes().to_vec()
        }
    );
    let (values, used) = plain(&[], PhysicalType::ByteArray, None, 0).unwrap();
    assert_eq!(
        (values, used),
        (
            Values::Bytes {
                offsets: vec![0],
                data: vec![]
            },
            0
        )
    );

    corrupt(
        plain(&bytes[..19], PhysicalType::ByteArray, None, 3),
        "a value cut short",
    );
    corrupt(
        plain(&bytes[..13], PhysicalType::ByteArray, None, 3),
        "a length cut short",
    );
    corrupt(
        plain(&hex("ff ff ff ff 00"), PhysicalType::ByteArray, None, 1),
        "a length of 4 GiB",
    );
    corrupt(
        plain(&[0; 8], PhysicalType::ByteArray, None, 1 << 40),
        "a trillion empty values in 8 bytes",
    );
}

#[test]
fn plain_fixed_widths_are_the_bytes_alone() {
    let bytes = hex("4b 48 42 4c 55 4c 52");
    let (values, used) = plain(&bytes, PhysicalType::FixedLenByteArray, Some(3), 2).unwrap();
    assert_eq!(used, 6);
    assert_eq!(
        values,
        Values::Fixed {
            width: 3,
            data: b"KHBLUL".to_vec()
        }
    );
    // An INT96 is 12 bytes, kept as they are.
    let bytes: Vec<u8> = (0..24).collect();
    let (values, used) = plain(&bytes, PhysicalType::Int96, Some(12), 2).unwrap();
    assert_eq!(
        (values, used),
        (
            Values::Fixed {
                width: 12,
                data: bytes.clone()
            },
            24
        )
    );

    corrupt(
        plain(&bytes, PhysicalType::FixedLenByteArray, Some(5), 5),
        "five of 5 in 24 bytes",
    );
    corrupt(
        plain(&bytes, PhysicalType::FixedLenByteArray, None, 1),
        "no width",
    );
    corrupt(
        plain(&bytes, PhysicalType::FixedLenByteArray, Some(0), 1),
        "a width of 0",
    );
    corrupt(
        plain(&bytes, PhysicalType::FixedLenByteArray, Some(usize::MAX), 2),
        "a width past memory",
    );
}
