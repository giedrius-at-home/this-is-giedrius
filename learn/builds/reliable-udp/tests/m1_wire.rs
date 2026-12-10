//! Milestone 1: the wire format, the Internet checksum, and decoding that
//! rejects every malformed datagram with a reason and never panics.

mod common;

use rudp::Rng;
use rudp::wire::{
    DecodeError, HEADER_LEN, MAX_SACK_BLOCKS, Packet, SackBlock, checksum, ones_complement_sum,
    seq_le, seq_lt,
};

/// RFC 1071 section 3 adds the bytes 00 01 f2 03 f4 f5 f6 f7 and gets
/// `ddf2` ("Sum2: ... ddf2", the same in every order of the example);
/// the checksum is the ones' complement of the sum, `checksum = ~sum`
/// (section 4.1's C code): !0xddf2 = 0x220d.
#[test]
fn the_checksum_of_rfc_1071s_example_is_220d() {
    let bytes = [0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7];
    assert_eq!(
        ones_complement_sum(&bytes),
        0xddf2,
        "RFC 1071's example sums to ddf2"
    );
    assert_eq!(!0xddf2u16, 0x220d);
    assert_eq!(
        checksum(&bytes),
        0x220d,
        "the checksum is the complement of the sum"
    );
}

/// RFC 1071 section 1: an odd last byte is padded with a zero byte on its
/// right ("the left-over byte" is the high byte of a last word), and the
/// carries out of the top are added back in ("end around carry").
#[test]
fn an_odd_byte_is_padded_on_the_right_and_carries_wrap_around() {
    assert_eq!(ones_complement_sum(&[0xab]), 0xab00);
    assert_eq!(ones_complement_sum(&[0x00, 0x01, 0xf2]), 0x0001 + 0xf200);
    // 0xffff + 0x0001 = 0x1_0000: the carry comes back as 1.
    assert_eq!(ones_complement_sum(&[0xff, 0xff, 0x00, 0x01]), 0x0001);
    // Twice 0x8000 is 0x1_0000, so 1 again; three times 0xffff is
    // 0x2_fffd, which folds to 0xffff.
    assert_eq!(ones_complement_sum(&[0x80, 0x00, 0x80, 0x00]), 0x0001);
    assert_eq!(ones_complement_sum(&[0xff; 6]), 0xffff);
    assert_eq!(ones_complement_sum(&[]), 0);
}

fn example() -> Packet {
    Packet {
        conn: 0x0102_0304,
        seq: 0x0a0b_0c0d,
        ack: Some(0x1112_1314),
        window: 0x0001_0000,
        fin: true,
        sack: vec![SackBlock {
            left: 0x2000_0000,
            right: 0x2000_0400,
        }],
        payload: b"hi".to_vec(),
    }
}

#[test]
fn encode_lays_out_every_field_where_the_format_says() {
    let d = example().encode();
    assert_eq!(
        d.len(),
        HEADER_LEN + 8 + 2,
        "24 bytes of header, one block, two of payload"
    );
    #[rustfmt::skip]
    let header = [
        1, 0x03, 1, 0,              // version, ACK|FIN, one block, reserved
        0x01, 0x02, 0x03, 0x04,     // connection id
        0x0a, 0x0b, 0x0c, 0x0d,     // sequence number
        0x11, 0x12, 0x13, 0x14,     // acknowledgement number
        0x00, 0x01, 0x00, 0x00,     // window
        0x00, 0x02,                 // payload length
    ];
    assert_eq!(&d[..22], &header, "the header's first 22 bytes");
    assert_eq!(
        &d[24..32],
        &[0x20, 0, 0, 0, 0x20, 0, 0x04, 0],
        "the SACK block"
    );
    assert_eq!(&d[32..], b"hi", "the payload");
    // The checksum is computed with its field zero...
    let mut zeroed = d.clone();
    zeroed[22] = 0;
    zeroed[23] = 0;
    assert_eq!(
        u16::from_be_bytes([d[22], d[23]]),
        checksum(&zeroed),
        "the checksum field holds the checksum of the datagram with that field zero"
    );
    // ...so that the whole datagram sums to 0xffff.
    assert_eq!(ones_complement_sum(&d), 0xffff);
}

#[test]
fn a_pure_ack_has_no_payload_and_no_fin_and_without_ack_the_field_is_zero() {
    let p = Packet {
        conn: 9,
        seq: 0,
        ack: Some(5),
        window: 100,
        ..Packet::default()
    };
    let d = p.encode();
    assert_eq!(d.len(), HEADER_LEN);
    assert_eq!(d[1], 0x01);
    let q = Packet {
        conn: 9,
        seq: 77,
        payload: vec![1, 2, 3],
        ..Packet::default()
    };
    let d = q.encode();
    assert_eq!(d[1], 0x00, "no flags");
    assert_eq!(
        &d[12..16],
        &[0, 0, 0, 0],
        "the acknowledgement field is zero without ACK"
    );
    assert_eq!(p.seq_len(), 0);
    assert_eq!(q.seq_len(), 3);
    assert_eq!(example().seq_len(), 3, "two bytes and the FIN");
}

fn random_packet(rng: &mut Rng) -> Packet {
    let blocks = rng.below(4) as usize;
    Packet {
        conn: rng.next_u64() as u32,
        seq: rng.next_u64() as u32,
        ack: rng.chance(0.7).then(|| rng.next_u64() as u32),
        window: rng.next_u64() as u32,
        fin: rng.chance(0.2),
        sack: (0..blocks)
            .map(|_| {
                let left = rng.next_u64() as u32;
                SackBlock {
                    left,
                    right: left.wrapping_add(1 + rng.below(1 << 20) as u32),
                }
            })
            .collect(),
        payload: {
            let n = if rng.chance(0.1) {
                0
            } else {
                rng.below(1500) as usize
            };
            rng.bytes(n)
        },
    }
}

#[test]
fn every_packet_round_trips() {
    let mut rng = Rng::new(1);
    for _ in 0..500 {
        let p = random_packet(&mut rng);
        let d = p.encode();
        assert_eq!(d.len(), HEADER_LEN + 8 * p.sack.len() + p.payload.len());
        assert_eq!(Packet::decode(&d), Ok(p.clone()), "{p:?} did not come back");
    }
    // The largest payload the length field can say.
    let big = Packet {
        payload: vec![7; 65_535],
        ..Packet::default()
    };
    assert_eq!(Packet::decode(&big.encode()), Ok(big));
}

#[test]
fn anything_shorter_than_the_header_is_truncated() {
    let d = example().encode();
    for len in 0..HEADER_LEN {
        assert_eq!(
            Packet::decode(&d[..len]),
            Err(DecodeError::Truncated { len }),
            "{len} bytes"
        );
    }
}

/// A flipped bit changes one 16-bit word by ±2^k, k < 16, so the ones'
/// complement sum changes by ±2^k modulo 0xffff, which is never 0: the
/// checksum catches every single-bit error. The checksum is checked before
/// any field, so the error is always `BadChecksum`.
#[test]
fn every_single_bit_flip_is_a_bad_checksum() {
    let mut rng = Rng::new(2);
    for _ in 0..20 {
        let d = random_packet(&mut rng).encode();
        for bit in 0..d.len() * 8 {
            let mut bad = d.clone();
            bad[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(
                Packet::decode(&bad),
                Err(DecodeError::BadChecksum),
                "bit {bit} of {} flipped",
                d.len() * 8
            );
        }
    }
}

#[test]
fn a_datagram_cut_short_or_lengthened_is_rejected() {
    let mut rng = Rng::new(3);
    for _ in 0..50 {
        let d = random_packet(&mut rng).encode();
        for len in HEADER_LEN..d.len() {
            let got = Packet::decode(&d[..len]);
            assert!(
                matches!(
                    got,
                    Err(DecodeError::BadChecksum | DecodeError::BadLength { .. })
                ),
                "cut to {len} of {} bytes: {got:?}",
                d.len()
            );
        }
        for extra in [[0u8, 0], [0, 1], [0xff, 0xff]] {
            let mut longer = d.clone();
            longer.extend_from_slice(&extra);
            let got = Packet::decode(&longer);
            assert!(
                matches!(
                    got,
                    Err(DecodeError::BadChecksum | DecodeError::BadLength { .. })
                ),
                "two bytes {extra:?} added: {got:?}"
            );
        }
    }
}

/// Changes byte `at` of a datagram and writes a correct checksum again,
/// so that the field itself is what is wrong.
fn reseal(mut d: Vec<u8>, change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    change(&mut d);
    d[22] = 0;
    d[23] = 0;
    let sum = checksum(&d);
    d[22..24].copy_from_slice(&sum.to_be_bytes());
    d
}

#[test]
fn each_bad_field_is_rejected_with_its_own_reason() {
    let d = example().encode();
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[0] = 2)),
        Err(DecodeError::BadVersion(2))
    );
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[1] = 0x07)),
        Err(DecodeError::BadFlags(0x07))
    );
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[1] = 0x80)),
        Err(DecodeError::BadFlags(0x80))
    );
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[3] = 9)),
        Err(DecodeError::Reserved(9))
    );
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[2] = 4)),
        Err(DecodeError::TooManySackBlocks(4))
    );
    // Two blocks declared where one is: the length no longer adds up.
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[2] = 2)),
        Err(DecodeError::BadLength {
            declared: 24 + 16 + 2,
            actual: 34
        })
    );
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[21] = 5)),
        Err(DecodeError::BadLength {
            declared: 24 + 8 + 5,
            actual: 34
        })
    );
    // An acknowledgement number without the flag.
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[1] = 0x02)),
        Err(DecodeError::StrayAck(0x1112_1314))
    );
    // An empty block, and one whose right edge is before its left.
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[28..32].copy_from_slice(&[0x20, 0, 0, 0]))),
        Err(DecodeError::BadSackBlock {
            left: 0x2000_0000,
            right: 0x2000_0000
        })
    );
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| d[28..32].copy_from_slice(&[0x1f, 0, 0, 0]))),
        Err(DecodeError::BadSackBlock {
            left: 0x2000_0000,
            right: 0x1f00_0000
        })
    );
    // A block may cross the wrap of the sequence space.
    let across = reseal(d.clone(), |d| {
        d[24..32].copy_from_slice(&[0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01, 0x00]);
    });
    assert_eq!(
        Packet::decode(&across).map(|p| p.sack),
        Ok(vec![SackBlock {
            left: 0xffff_ff00,
            right: 0x0000_0100
        }])
    );
}

#[test]
fn the_fields_are_checked_from_the_start_of_the_datagram_to_its_end() {
    let d = example().encode();
    // Version and flags both wrong: the version, at byte 0, is reported.
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| {
            d[0] = 3;
            d[1] = 0xff;
        })),
        Err(DecodeError::BadVersion(3))
    );
    // Too many blocks and a wrong length: the count, at byte 2.
    assert_eq!(
        Packet::decode(&reseal(d.clone(), |d| {
            d[2] = 9;
            d[21] = 0;
        })),
        Err(DecodeError::TooManySackBlocks(9))
    );
}

#[test]
fn random_bytes_never_make_decode_panic() {
    let mut rng = Rng::new(4);
    let mut accepted = 0;
    for _ in 0..20_000 {
        let n = rng.below(80) as usize;
        let mut d = rng.bytes(n);
        // Half of them get a valid checksum, so the field checks run too.
        if n >= HEADER_LEN && rng.chance(0.5) {
            d = reseal(d, |d| {
                d[0] = 1;
            });
        }
        if Packet::decode(&d).is_ok() {
            accepted += 1;
        }
    }
    // A few random headers are valid by chance; what matters is that the
    // others were refused without a panic.
    assert!(accepted < 1_000, "{accepted} random datagrams accepted");
}

#[test]
#[should_panic(expected = "SACK blocks")]
fn encoding_more_than_three_sack_blocks_is_a_bug() {
    let p = Packet {
        sack: vec![SackBlock { left: 1, right: 2 }; MAX_SACK_BLOCKS + 1],
        ..Packet::default()
    };
    let _ = p.encode();
}

/// RFC 9293 section 3.4: sequence numbers are compared modulo 2³², so a
/// number just after the wrap comes after one just before it.
#[test]
fn sequence_numbers_compare_across_the_wrap() {
    assert!(seq_lt(5, 10) && !seq_lt(10, 5));
    assert!(!seq_lt(10, 10) && seq_le(10, 10));
    assert!(seq_lt(u32::MAX, 0), "0 comes just after 2^32 - 1");
    assert!(seq_lt(u32::MAX - 1000, 1000));
    assert!(!seq_lt(1000, u32::MAX - 1000));
    assert!(seq_lt(0, (1 << 31) - 1));
    // Exactly half the space apart, neither is before the other.
    assert!(!seq_lt(0, 1 << 31) && !seq_lt(1 << 31, 0));
}
