//! Milestone 1: CRC-32 and the wire. `cargo test --test m1_wire`

mod common;

use mini_pfs::wire::{HEADER_LEN, MAX_BODY};
use mini_pfs::{
    Attr, DecodeError, FsError, Kind, Layout, LayoutSpec, Msg, Redundancy, Rng, crc32, decode,
    encode,
};

/// A body sealed into a frame by hand: the length and the CRC-32 right,
/// whatever the body holds.
fn seal(body: &[u8]) -> Vec<u8> {
    let mut frame = (body.len() as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(&crc32(body).to_be_bytes());
    frame.extend_from_slice(body);
    frame
}

#[test]
fn crc32_has_the_check_value_cbf43926() {
    // The catalogue's check value of CRC-32/ISO-HDLC. Without reflection
    // (CRC-32/BZIP2) it would be fc891918; without the final XOR
    // (JAMCRC) 340bc6d9.
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926, "crc32(\"123456789\")");
}

#[test]
fn crc32_agrees_with_zlib() {
    // Each value computed with Python's zlib.crc32.
    let cases: [(&[u8], u32); 4] = [
        (b"", 0x0000_0000),
        (b"a", 0xE8B7_BE43),
        (b"The quick brown fox jumps over the lazy dog", 0x414F_A339),
        (&[0u8; 65_536], 0xD797_8EEB),
    ];
    for (bytes, want) in cases {
        assert_eq!(crc32(bytes), want, "crc32 of {} bytes", bytes.len());
    }
    let all: Vec<u8> = (0..=255).collect();
    assert_eq!(crc32(&all), 0x2905_8C73, "crc32 of the bytes 0 to 255");
}

#[test]
fn crc32_catches_every_single_bit_flip_and_every_burst_up_to_32_bits() {
    let bytes = common::data(64, 1);
    let good = crc32(&bytes);
    let bits = bytes.len() * 8;
    for start in 0..bits {
        for len in 1..=32 {
            if start + len > bits {
                break;
            }
            // Flip the first and the last bit of the burst, and every
            // other bit in between: a burst of exactly `len` bits.
            let mut bad = bytes.clone();
            for bit in start..start + len {
                if bit == start || bit == start + len - 1 || bit.is_multiple_of(2) {
                    bad[bit / 8] ^= 1 << (bit % 8);
                }
            }
            assert_ne!(
                crc32(&bad),
                good,
                "a burst of {len} bits from bit {start} went unseen"
            );
        }
    }
}

fn layout() -> Layout {
    Layout {
        spec: LayoutSpec::erasure(1 << 20, 4, 2),
        targets: vec![6, 7, 0, 1, 2, 3],
    }
}

/// One of every message, with edge values.
fn every_message() -> Vec<Msg> {
    let file = Attr {
        inode: 42,
        kind: Kind::File,
        size: u64::MAX,
        layout: Some(layout()),
    };
    let dir = Attr {
        inode: 1,
        kind: Kind::Dir,
        size: 0,
        layout: None,
    };
    let mut msgs = vec![
        Msg::Mkdir {
            path: "/".to_owned(),
        },
        Msg::Mkdir {
            path: "/données/été".to_owned(),
        },
        Msg::Create {
            path: "/a/b".to_owned(),
            spec: LayoutSpec::striped(4 << 20, 8),
        },
        Msg::Create {
            path: "/m".to_owned(),
            spec: LayoutSpec::mirrored(64 << 10, 3),
        },
        Msg::Create {
            path: "/e".to_owned(),
            spec: LayoutSpec::erasure(1 << 20, 10, 4),
        },
        Msg::Lookup {
            path: String::new(),
        },
        Msg::Readdir {
            path: "/x".to_owned(),
        },
        Msg::Rename {
            from: "/a".to_owned(),
            to: "/b/c".to_owned(),
        },
        Msg::Unlink {
            path: "/z".to_owned(),
        },
        Msg::SetSize {
            inode: 7,
            size: 1 << 40,
        },
        Msg::FilesOn { target: u16::MAX },
        Msg::Write {
            inode: 3,
            object: 2,
            offset: 12_582_919,
            version: u64::MAX,
            data: (0..=255).collect(),
        },
        Msg::Write {
            inode: 3,
            object: 0,
            offset: 0,
            version: 0,
            data: Vec::new(),
        },
        Msg::Read {
            inode: u64::MAX,
            object: 5,
            offset: 1,
            len: u32::MAX,
        },
        Msg::ObjectSize {
            inode: 9,
            object: 1,
        },
        Msg::Ok,
        Msg::Attr(file.clone()),
        Msg::Attr(dir.clone()),
        Msg::Names(Vec::new()),
        Msg::Names(vec!["a".to_owned(), String::new(), "ß".repeat(100)]),
        Msg::Data(Vec::new()),
        Msg::Data(vec![0; 70_000]),
        Msg::Size(0),
        Msg::Files(vec![file, dir]),
        Msg::Stale(0x0102_0304_0506_0708),
        Msg::Get {
            inode: 4,
            object: 5,
            first: 6,
            count: 7,
        },
        Msg::Got(vec![(1, vec![1, 2, 3]), (0, Vec::new())]),
        Msg::Got(Vec::new()),
        Msg::Put {
            inode: 4,
            object: 1,
            first: 2,
            blocks: vec![(9, vec![0; 70_000])],
        },
        Msg::Versions {
            inode: 1,
            object: 2,
        },
        Msg::Held(None),
        Msg::Held(Some(Vec::new())),
        Msg::Held(Some(vec![0, 1, u64::MAX])),
        Msg::Confirm {
            inode: 1,
            object: 2,
            versions: vec![3, 4],
        },
        Msg::Witness {
            inode: 1,
            object: 2,
            first: 3,
            count: 4,
            version: 5,
            acked: true,
        },
        Msg::Witness {
            inode: 1,
            object: 2,
            first: 3,
            count: 4,
            version: 5,
            acked: false,
        },
        Msg::Witnessed {
            inode: 8,
            object: 9,
        },
    ];
    msgs.extend(FsError::ALL.iter().map(|&e| Msg::Error(e)));
    msgs
}

#[test]
fn every_message_comes_back_as_it_went() {
    let msgs = every_message();
    for kind in 1..=27 {
        assert!(
            msgs.iter().any(|m| m.kind() == kind),
            "the test misses kind {kind}"
        );
    }
    for msg in msgs {
        let frame = encode(&msg);
        assert_eq!(decode(&frame), Ok(msg.clone()), "{msg:?} did not come back");
        assert_eq!(frame[HEADER_LEN], msg.kind(), "{msg:?}: the kind byte");
    }
}

#[test]
fn the_header_is_the_length_then_the_crc_big_endian() {
    // Ok is a body of one byte, its kind.
    let frame = encode(&Msg::Ok);
    let crc = crc32(&[12]).to_be_bytes();
    assert_eq!(
        frame,
        [0, 0, 0, 1, crc[0], crc[1], crc[2], crc[3], 12],
        "the frame of Ok"
    );

    // Mkdir "/a": kind 1, a u16 length, the bytes.
    assert_eq!(
        encode(&Msg::Mkdir {
            path: "/a".to_owned()
        }),
        seal(&[1, 0, 2, b'/', b'a'])
    );

    // Read: u64, u16, u64, u32, all big-endian, in that order.
    let read = Msg::Read {
        inode: 0x0102_0304_0506_0708,
        object: 0x090A,
        offset: 0x1112_1314_1516_1718,
        len: 0x1920_2122,
    };
    let body = [
        10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19,
        0x20, 0x21, 0x22,
    ];
    assert_eq!(encode(&read), seal(&body), "the frame of {read:?}");

    // Write: its version, then its data as bytes, a u32 length first.
    let write = Msg::Write {
        inode: 1,
        object: 2,
        offset: 3,
        version: 0x0405,
        data: vec![0xAA, 0xBB],
    };
    let body = [
        9, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 4, 5, 0, 0, 0,
        2, 0xAA, 0xBB,
    ];
    assert_eq!(encode(&write), seal(&body), "the frame of {write:?}");

    // An attr with an erasure-coded layout.
    let attr = Msg::Attr(Attr {
        inode: 5,
        kind: Kind::File,
        size: 300,
        layout: Some(Layout {
            spec: LayoutSpec::erasure(0x10_0000, 2, 1),
            targets: vec![4, 5, 6],
        }),
    });
    let body = [
        13, // kind
        0, 0, 0, 0, 0, 0, 0, 5, // inode
        1, // a file
        0, 0, 0, 0, 0, 0, 1, 44, // size 300
        1,  // a layout follows
        0, 0, 0, 0, 0, 0x10, 0, 0, // stripe size
        0, 2, // count
        2, 2, 1, // erasure, k, m
        0, 3, 0, 4, 0, 5, 0, 6, // three targets
    ];
    assert_eq!(encode(&attr), seal(&body), "the frame of {attr:?}");

    // Names: a u32 count, then each str.
    let names = Msg::Names(vec!["b".to_owned(), "cd".to_owned()]);
    assert_eq!(
        encode(&names),
        seal(&[14, 0, 0, 0, 2, 0, 1, b'b', 0, 2, b'c', b'd'])
    );

    // An error is its code.
    assert_eq!(encode(&Msg::Error(FsError::NotEmpty)), seal(&[18, 5]));
    assert_eq!(FsError::Misaligned.code(), 9);
}

fn random_string(rng: &mut Rng) -> String {
    let n = rng.below(12) as usize;
    (0..n)
        .map(|_| ['a', 'b', '/', '.', 'é', '€', '0', '\u{1F600}'][rng.below(8) as usize])
        .collect()
}

fn random_spec(rng: &mut Rng) -> LayoutSpec {
    let redundancy = match rng.below(3) {
        0 => Redundancy::None,
        1 => Redundancy::Mirror,
        _ => Redundancy::Erasure {
            k: rng.next_u64() as u8,
            m: rng.next_u64() as u8,
        },
    };
    LayoutSpec {
        stripe_size: rng.next_u64(),
        count: rng.next_u64() as u16,
        redundancy,
    }
}

fn random_attr(rng: &mut Rng) -> Attr {
    Attr {
        inode: rng.next_u64(),
        kind: if rng.chance(0.5) {
            Kind::File
        } else {
            Kind::Dir
        },
        size: rng.next_u64(),
        layout: rng.chance(0.7).then(|| Layout {
            spec: random_spec(rng),
            targets: (0..rng.below(10)).map(|_| rng.next_u64() as u16).collect(),
        }),
    }
}

fn random_message(rng: &mut Rng) -> Msg {
    match rng.below(18) + 1 {
        1 => Msg::Mkdir {
            path: random_string(rng),
        },
        2 => Msg::Create {
            path: random_string(rng),
            spec: random_spec(rng),
        },
        3 => Msg::Lookup {
            path: random_string(rng),
        },
        4 => Msg::Readdir {
            path: random_string(rng),
        },
        5 => Msg::Rename {
            from: random_string(rng),
            to: random_string(rng),
        },
        6 => Msg::Unlink {
            path: random_string(rng),
        },
        7 => Msg::SetSize {
            inode: rng.next_u64(),
            size: rng.next_u64(),
        },
        8 => Msg::FilesOn {
            target: rng.next_u64() as u16,
        },
        9 => Msg::Write {
            inode: rng.next_u64(),
            object: rng.next_u64() as u16,
            offset: rng.next_u64(),
            version: rng.next_u64(),
            data: {
                let n = rng.below(300) as usize;
                rng.bytes(n)
            },
        },
        10 => Msg::Read {
            inode: rng.next_u64(),
            object: rng.next_u64() as u16,
            offset: rng.next_u64(),
            len: rng.next_u64() as u32,
        },
        11 => Msg::ObjectSize {
            inode: rng.next_u64(),
            object: rng.next_u64() as u16,
        },
        12 => Msg::Ok,
        13 => Msg::Attr(random_attr(rng)),
        14 => Msg::Names((0..rng.below(5)).map(|_| random_string(rng)).collect()),
        15 => {
            let n = rng.below(300) as usize;
            Msg::Data(rng.bytes(n))
        }
        16 => Msg::Size(rng.next_u64()),
        17 => Msg::Files((0..rng.below(4)).map(|_| random_attr(rng)).collect()),
        _ => Msg::Error(FsError::ALL[rng.below(9) as usize]),
    }
}

#[test]
fn five_hundred_random_messages_round_trip() {
    let mut rng = Rng::new(11);
    for _ in 0..500 {
        let msg = random_message(&mut rng);
        assert_eq!(decode(&encode(&msg)), Ok(msg.clone()), "{msg:?}");
    }
}

#[test]
fn every_flipped_bit_is_refused_for_the_right_reason() {
    let msg = Msg::Write {
        inode: 77,
        object: 3,
        offset: 4096,
        version: 9,
        data: common::data(100, 5),
    };
    let frame = encode(&msg);
    for bit in 0..frame.len() * 8 {
        let mut bad = frame.clone();
        bad[bit / 8] ^= 1 << (bit % 8);
        let result = decode(&bad);
        match bit / 8 {
            // The length field: now too large, or not the bytes that follow.
            0..4 => assert!(
                matches!(
                    result,
                    Err(DecodeError::TooLarge(_) | DecodeError::Length { .. })
                ),
                "bit {bit} of the length flipped: {result:?}"
            ),
            // The CRC, or the body it covers: the CRC no longer matches.
            _ => assert!(
                matches!(result, Err(DecodeError::Checksum { .. })),
                "bit {bit} flipped: expected Checksum, got {result:?}"
            ),
        }
    }
}

#[test]
fn a_cut_or_lengthened_frame_is_refused() {
    let frame = encode(&Msg::Rename {
        from: "/a/b".to_owned(),
        to: "/c".to_owned(),
    });
    for n in 0..frame.len() {
        let want = if n < HEADER_LEN {
            DecodeError::Short
        } else {
            DecodeError::Length {
                declared: (frame.len() - HEADER_LEN) as u32,
                actual: n - HEADER_LEN,
            }
        };
        assert_eq!(decode(&frame[..n]), Err(want), "the first {n} bytes");
    }
    let mut longer = frame.clone();
    longer.push(0);
    assert_eq!(
        decode(&longer),
        Err(DecodeError::Length {
            declared: (frame.len() - HEADER_LEN) as u32,
            actual: frame.len() + 1 - HEADER_LEN,
        })
    );
    // A length over the limit is refused before anything else.
    let mut huge = vec![0u8; 8];
    huge[..4].copy_from_slice(&(MAX_BODY + 1).to_be_bytes());
    assert_eq!(decode(&huge), Err(DecodeError::TooLarge(MAX_BODY + 1)));
}

#[test]
fn a_good_crc_does_not_make_a_bad_body_good() {
    let cases: Vec<(Vec<u8>, DecodeError)> = vec![
        (vec![], DecodeError::UnknownKind(0)),
        (vec![0], DecodeError::UnknownKind(0)),
        (vec![28], DecodeError::UnknownKind(28)),
        (vec![255, 1, 2], DecodeError::UnknownKind(255)),
        // A str whose length runs past the end.
        (vec![1, 0, 5, b'/', b'a'], DecodeError::Truncated),
        // A str that is not UTF-8.
        (vec![3, 0, 2, 0xC3, 0x28], DecodeError::BadUtf8),
        // Bytes left over after Ok, and after a path.
        (vec![12, 0], DecodeError::Trailing(1)),
        (vec![6, 0, 1, b'/', 7, 7], DecodeError::Trailing(2)),
        // An error code that is none of the nine.
        (vec![18, 0], DecodeError::BadValue(0)),
        (vec![18, 10], DecodeError::BadValue(10)),
        // A redundancy byte that is none of the three.
        (
            vec![2, 0, 1, b'/', 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 3],
            DecodeError::BadValue(3),
        ),
        // An attr whose kind is neither file nor directory.
        (
            vec![13, 0, 0, 0, 0, 0, 0, 0, 1, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            DecodeError::BadValue(3),
        ),
        // An attr whose layout option is neither 0 nor 1.
        (
            vec![13, 0, 0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 2],
            DecodeError::BadValue(2),
        ),
        // Four billion names in a few bytes: refused, not allocated.
        (
            vec![14, 0xFF, 0xFF, 0xFF, 0xFF, 0, 1, b'a'],
            DecodeError::Truncated,
        ),
        (vec![17, 0xFF, 0xFF, 0xFF, 0xFF], DecodeError::Truncated),
        // Data claiming more bytes than there are.
        (vec![15, 0, 0, 1, 0, 1, 2, 3], DecodeError::Truncated),
        // A u64 cut short.
        (vec![16, 0, 0, 0], DecodeError::Truncated),
    ];
    for (body, want) in cases {
        assert_eq!(decode(&seal(&body)), Err(want), "the body {body:?}");
    }
}

#[test]
fn random_bytes_never_make_the_decoder_panic() {
    let mut rng = Rng::new(3);
    for _ in 0..20_000 {
        let n = rng.below(48) as usize;
        let bytes = rng.bytes(n);
        // Raw bytes, and the same bytes sealed with a correct length and
        // CRC so that the decoder has to read the body.
        let _ = decode(&bytes);
        let mut body = bytes;
        if let Some(first) = body.first_mut() {
            *first = (*first % 20) + 1;
        }
        if let Ok(msg) = decode(&seal(&body)) {
            // What decodes is exactly what encodes to the same bytes.
            assert_eq!(encode(&msg), seal(&body), "{msg:?} decoded from {body:?}");
        }
    }
}

#[test]
fn a_header_of_exactly_max_body_is_not_too_large() {
    // The largest length allowed: what follows is checked against it.
    let mut frame = MAX_BODY.to_be_bytes().to_vec();
    frame.extend_from_slice(&[0; 4]);
    frame.extend_from_slice(&[12; 10]);
    assert_eq!(
        decode(&frame),
        Err(DecodeError::Length {
            declared: MAX_BODY,
            actual: 10
        })
    );
}

#[test]
fn a_fifteen_bit_error_can_pass_the_crc() {
    // The generator x³² + x²⁶ + … + 1, its 33 bits in the reflected order
    // the CRC takes them: 15 terms, so no factor x + 1, and an error of
    // exactly this shape, anywhere, leaves the CRC as it was.
    let generator: u64 = 0x1_DB71_0641;
    assert_eq!(generator.count_ones(), 15);
    let message: Vec<u8> = (0..64u8).map(|b| b.wrapping_mul(37)).collect();
    for shift in 0..(64 * 8 - 33) {
        let mut damaged = message.clone();
        for bit in 0..33 {
            if generator >> bit & 1 == 1 {
                let at = shift + bit;
                damaged[at / 8] ^= 1 << (at % 8);
            }
        }
        assert_ne!(damaged, message);
        assert_eq!(crc32(&damaged), crc32(&message), "shifted by {shift}");
    }
}
