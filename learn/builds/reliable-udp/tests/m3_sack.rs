//! Milestone 3: selective acknowledgement. The receiver keeps what
//! arrives out of order and reports it in up to three SACK blocks as RFC
//! 2018 section 4 says; the sender resends only what is missing.

mod common;

use common::*;
use rudp::link::LinkConfig;
use rudp::{Config, Receiver, Sender, Time};

/// RFC 2018 section 7's examples: "the left window edge is 5000 and ...
/// the data transmitter sends a burst of 8 segments, each containing 500
/// data bytes".
fn rfc2018_receiver() -> (Config, Receiver, Vec<u8>) {
    let config = Config {
        isn: 5_000,
        mss: 500,
        ..with_sack(8)
    };
    let r = Receiver::new(&config);
    (config, r, data(4_000, 21))
}

/// Delivers segment `n` (1 to 8) of the burst and returns the one ACK.
fn arrive(config: &Config, r: &mut Receiver, bytes: &[u8], n: usize) -> rudp::Packet {
    let at = (n - 1) * 500;
    let seq = 5_000 + at as u32;
    r.on_datagram(
        &segment(config, seq, &bytes[at..at + 500], false),
        at_ms(n as u64),
    );
    let mut acks = drain(|| r.poll_transmit(at_ms(n as u64)));
    assert_eq!(acks.len(), 1, "one ACK for each segment that arrives");
    acks.remove(0)
}

#[test]
fn rfc_2018_case_1_the_first_four_arrive_and_no_sack_is_needed() {
    let (config, mut r, bytes) = rfc2018_receiver();
    let mut last = None;
    for n in 1..=4 {
        last = Some(arrive(&config, &mut r, &bytes, n));
    }
    let last = last.unwrap();
    // "acknowledging sequence number 7000, with no SACK option".
    assert_eq!(last.ack, Some(7_000));
    assert!(last.sack.is_empty());
}

#[test]
fn rfc_2018_case_2_the_first_is_lost_and_one_block_grows() {
    let (config, mut r, bytes) = rfc2018_receiver();
    // The table of case 2: each of the last seven ACKs 5000 with one
    // block from 5500 to the end of what has arrived.
    for n in 2..=8 {
        let p = arrive(&config, &mut r, &bytes, n);
        assert_eq!(p.ack, Some(5_000), "segment {n}");
        assert_eq!(blocks(&p), [(5_500, 5_000 + 500 * n as u32)], "segment {n}");
    }
    assert_eq!(r.readable(), 0, "nothing in order yet");
    let p = arrive(&config, &mut r, &bytes, 1);
    assert_eq!(p.ack, Some(9_000));
    assert!(p.sack.is_empty());
    let mut out = vec![0; 4_000];
    assert_eq!(r.read(&mut out), 4_000);
    assert_eq!(out, bytes);
}

#[test]
fn rfc_2018_case_3_every_other_segment_is_lost() {
    let (config, mut r, bytes) = rfc2018_receiver();
    // "The data receiver ACKs the first packet normally."
    let p = arrive(&config, &mut r, &bytes, 1);
    assert_eq!((p.ack, blocks(&p)), (Some(5_500), vec![]));
    // The third, fifth and seventh: the newest block first, then the
    // blocks reported before, newest first.
    let p = arrive(&config, &mut r, &bytes, 3);
    assert_eq!((p.ack, blocks(&p)), (Some(5_500), vec![(6_000, 6_500)]));
    let p = arrive(&config, &mut r, &bytes, 5);
    assert_eq!(
        (p.ack, blocks(&p)),
        (Some(5_500), vec![(7_000, 7_500), (6_000, 6_500)])
    );
    let p = arrive(&config, &mut r, &bytes, 7);
    assert_eq!(
        (p.ack, blocks(&p)),
        (
            Some(5_500),
            vec![(8_000, 8_500), (7_000, 7_500), (6_000, 6_500)]
        )
    );
    // "Suppose at this point, the 4th packet is received out of order":
    // its block now runs from 6000 to 7500, and comes first.
    let p = arrive(&config, &mut r, &bytes, 4);
    assert_eq!(
        (p.ack, blocks(&p)),
        (Some(5_500), vec![(6_000, 7_500), (8_000, 8_500)])
    );
    // "Suppose at this point, the 2nd segment is received."
    let p = arrive(&config, &mut r, &bytes, 2);
    assert_eq!((p.ack, blocks(&p)), (Some(7_500), vec![(8_000, 8_500)]));
}

#[test]
fn at_most_three_blocks_and_the_newest_always_first() {
    let config = with_sack(32);
    let mut r = Receiver::new(&config);
    let bytes = data(12_000, 22);
    // Segments 1, 3, 5, 7 and 9 of ten arrive (counting from 0), each
    // making its own block; then a duplicate of 3.
    for n in [1u32, 3, 5, 7, 9] {
        let at = (n * 1_200) as usize;
        r.on_datagram(
            &segment(&config, n * 1_200, &bytes[at..at + 1_200], false),
            at_ms(1),
        );
    }
    let acks = drain(|| r.poll_transmit(at_ms(1)));
    let last = acks.last().unwrap();
    assert_eq!(
        blocks(last),
        [(10_800, 12_000), (8_400, 9_600), (6_000, 7_200)],
        "three blocks: the newest first (RFC 2018 section 4's MUST), then the two reported \
         first before it, newest first (the build's choice: RFC 2018 lets the blocks after \
         the first come in any order)"
    );
    assert_eq!(r.held_blocks().len(), 5, "all five are held");
    r.on_datagram(
        &segment(&config, 3_600, &bytes[3_600..4_800], false),
        at_ms(2),
    );
    let acks = drain(|| r.poll_transmit(at_ms(2)));
    assert_eq!(
        blocks(&acks[0])[0],
        (3_600, 4_800),
        "a duplicate's block is reported first: it triggered the ACK"
    );
    assert_eq!(r.stats().duplicates, 1);
}

#[test]
fn held_bytes_are_delivered_when_the_hole_is_filled_even_across_the_wrap() {
    let config = Config {
        isn: u32::MAX - 1_000,
        ..with_sack(8)
    };
    let mut r = Receiver::new(&config);
    let bytes = data(3_000, 23);
    let seq = |at: usize| config.isn.wrapping_add(at as u32);
    r.on_datagram(
        &segment(&config, seq(2_000), &bytes[2_000..], true),
        at_ms(1),
    );
    r.on_datagram(
        &segment(&config, seq(1_000), &bytes[1_000..2_000], false),
        at_ms(2),
    );
    let acks = drain(|| r.poll_transmit(at_ms(2)));
    assert_eq!(acks[1].ack, Some(config.isn));
    // The two blocks merged into one, which ends with the FIN: it covers
    // the FIN's sequence number, 3 000 after the isn, too.
    assert_eq!(blocks(&acks[1]), [(seq(1_000), seq(3_001))]);
    assert!(!r.is_finished());
    r.on_datagram(&segment(&config, seq(0), &bytes[..1_000], false), at_ms(3));
    let acks = drain(|| r.poll_transmit(at_ms(3)));
    assert_eq!(acks[0].ack, Some(seq(3_001)), "everything and the FIN");
    let mut out = vec![0; 3_000];
    assert_eq!(r.read(&mut out), 3_000);
    assert_eq!(out, bytes);
    assert!(r.is_finished());
}

/// One flight of 20 segments with segments 5, 9 and 13 (counting from 0)
/// lost, through a fixed window of 20: the order of events is worked out
/// in the comments.
fn three_holes(config: &Config) -> rudp::FlowReport {
    let forward = LinkConfig {
        drop: vec![5, 9, 13],
        ..clean(20)
    };
    deliver(config, &data(20 * MSS, 24), forward, clean(20))
}

#[test]
fn with_sack_only_the_three_lost_segments_are_sent_again() {
    // Segments 6, 7 and 8 arrive after the hole at 5: three duplicate
    // ACKs, and the fast retransmit resends 5. Their SACK blocks, and those
    // of 10 to 19, show 9 and 13 missing below the highest SACKed byte: they
    // are resent once each as the window allows. Nothing else is resent,
    // and no timer expires.
    let report = three_holes(&with_sack(20));
    assert_eq!(
        report.retransmitted_bytes,
        3 * MSS as u64,
        "exactly the three lost segments, once each"
    );
    let resent: Vec<u64> = report
        .sends
        .iter()
        .skip(20)
        .map(|&(_, start, _)| start / MSS as u64)
        .collect();
    assert_eq!(resent, [5, 9, 13], "the holes, lowest first");
    let stats = report.sender.unwrap();
    assert_eq!(stats.fast_retransmits, 1, "one loss episode");
    assert_eq!(
        stats.timeouts, 0,
        "SACK repairs all three without the timer"
    );
}

#[test]
fn without_sack_the_same_losses_cost_most_of_the_flight() {
    // The go-back-N receiver discards 6 to 19. The fast retransmit of 5
    // brings ACK 6 × 1 200; nothing after 5 is held, so the rest must be
    // sent again: at least segments 6 to 19, fourteen of them, beside 5.
    let report = three_holes(&go_back_n(20));
    assert!(
        report.retransmitted_bytes >= 15 * MSS as u64,
        "go-back-N resent only {} bytes",
        report.retransmitted_bytes
    );
}

#[test]
fn on_a_lossy_link_sack_resends_a_fraction_of_what_go_back_n_does() {
    let bytes = data(400_000, 25);
    let (mut sack, mut gbn) = (0, 0);
    for seed in 1..=4 {
        let forward = LinkConfig {
            loss: 0.03,
            seed,
            ..clean(20)
        };
        let s = deliver(&with_sack(32), &bytes, forward.clone(), clean(20));
        let g = deliver(&go_back_n(32), &bytes, forward, clean(20));
        sack += s.retransmitted_bytes;
        gbn += g.retransmitted_bytes;
        // Every byte goes once as new data; the rest are resends.
        assert_eq!(s.bytes_sent - s.retransmitted_bytes, bytes.len() as u64);
        assert!(s.retransmitted_bytes > 0 && g.retransmitted_bytes > 0);
    }
    assert!(
        sack * 4 < gbn,
        "SACK resent {sack} bytes, go-back-N {gbn}: SACK should resend under a quarter as much"
    );
}

#[test]
fn sack_resends_about_what_was_lost() {
    // At 3% loss on the data, each segment is lost on its first send with
    // probability 0.03, and a resend is lost again with the same
    // probability: about 3.1% of the bytes are resent at the least. A
    // sender that resends SACKed data resends much more.
    let bytes = data(600_000, 26);
    for seed in 1..=4 {
        let forward = LinkConfig {
            loss: 0.03,
            seed,
            ..clean(20)
        };
        let report = deliver(&with_sack(32), &bytes, forward, clean(20));
        let share = report.retransmitted_bytes as f64 / bytes.len() as f64;
        assert!(
            share < 0.08,
            "seed {seed}: {:.1}% of the bytes resent at 3% loss",
            share * 100.0
        );
    }
}

#[test]
fn with_sack_the_stream_survives_a_rough_link_for_every_seed() {
    let bytes = data(200_000, 27);
    for seed in 1..=8 {
        deliver(
            &with_sack(16),
            &bytes,
            rough(15, seed),
            rough(15, seed + 100),
        );
    }
}

#[test]
fn the_sender_marks_what_a_sack_covers_and_resends_the_hole_first() {
    let config = with_sack(8);
    let mut s = Sender::new(&config);
    s.write(&data(10 * MSS, 28));
    s.close();
    assert_eq!(
        drain(|| s.poll_transmit(Time::ZERO)).len(),
        8,
        "a window of eight"
    );
    // Segment 2 (2 400 to 3 600) is lost: segments 3, 4 and 5 bring three
    // duplicate ACKs of 2 400 with a growing block.
    let w = 1 << 20;
    s.on_datagram(&ack(&config, 1_200, w, &[]), at_ms(40));
    s.on_datagram(&ack(&config, 2_400, w, &[]), at_ms(40));
    assert_eq!(
        drain(|| s.poll_transmit(at_ms(40))).len(),
        2,
        "the window slid by two"
    );
    s.on_datagram(&ack(&config, 2_400, w, &[(3_600, 4_800)]), at_ms(41));
    s.on_datagram(&ack(&config, 2_400, w, &[(3_600, 6_000)]), at_ms(41));
    assert!(
        drain(|| s.poll_transmit(at_ms(41))).is_empty(),
        "two duplicates are not a loss"
    );
    s.on_datagram(&ack(&config, 2_400, w, &[(3_600, 7_200)]), at_ms(42));
    let out = drain(|| s.poll_transmit(at_ms(42)));
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].seq, 2_400,
        "the third duplicate resends the hole at once"
    );
    assert!(s.in_recovery());
    assert_eq!(s.stats().fast_retransmits, 1);
}

#[test]
fn a_segment_only_partly_inside_a_block_is_not_sacked() {
    // RFC 2018 section 5: the sender marks the segments that are "wholly
    // contained" in a block. Eight segments out with room for ten; three
    // duplicate ACKs of 0 report (1 200, 1 800), half of segment 1: it is
    // not SACKed, so it lies below the highest SACKed byte as a hole and
    // goes out right after the fast retransmit of segment 0.
    let config = with_sack(10);
    let mut s = Sender::new(&config);
    s.write(&data(8 * MSS, 30));
    assert_eq!(drain(|| s.poll_transmit(Time::ZERO)).len(), 8);
    let w = 1 << 20;
    // The first ACK of 0 brings the window; the next three are duplicates.
    for t in 40..44 {
        s.on_datagram(&ack(&config, 0, w, &[(1_200, 1_800)]), at_ms(t));
    }
    assert!(s.in_recovery());
    let seqs: Vec<u32> = drain(|| s.poll_transmit(at_ms(43)))
        .iter()
        .map(|p| p.seq)
        .collect();
    assert_eq!(
        seqs,
        [0, 1_200],
        "a segment that only overlaps a block is still a hole"
    );
    // With room for nine, the resent segment 0 fills the window, and the
    // hole waits for room: a hole is resent only as the window allows.
    let config = with_sack(9);
    let mut s = Sender::new(&config);
    s.write(&data(8 * MSS, 30));
    assert_eq!(drain(|| s.poll_transmit(Time::ZERO)).len(), 8);
    for t in 40..44 {
        s.on_datagram(&ack(&config, 0, w, &[(1_200, 1_800)]), at_ms(t));
    }
    let seqs: Vec<u32> = drain(|| s.poll_transmit(at_ms(43)))
        .iter()
        .map(|p| p.seq)
        .collect();
    assert_eq!(seqs, [0], "no room in the window for the hole yet");
}

#[test]
fn a_timeout_forgets_what_the_sacks_said() {
    // RFC 2018 section 5: "after a retransmit timeout the data sender
    // SHOULD turn off all of the SACKed bits", because the receiver may
    // have discarded what it reported. Segment 0 is lost and segments 1
    // and 2 are SACKed; the timer expires, segment 0 goes again, and its
    // ACK reports no block: segments 1, 2 and 3 must all go again, in
    // order, not only segment 3.
    let config = with_sack(4);
    let mut s = Sender::new(&config);
    s.write(&data(4 * MSS, 29));
    s.close();
    assert_eq!(drain(|| s.poll_transmit(Time::ZERO)).len(), 4);
    let w = 1 << 20;
    s.on_datagram(&ack(&config, 0, w, &[(1_200, 2_400)]), at_ms(40));
    s.on_datagram(&ack(&config, 0, w, &[(1_200, 3_600)]), at_ms(41));
    assert!(!s.in_recovery(), "fewer than three duplicates");
    let expiry = s.poll_timeout().expect("the timer runs");
    s.on_timeout(expiry);
    let out = drain(|| s.poll_transmit(expiry));
    assert_eq!(out.len(), 1, "one segment after a timeout");
    assert_eq!(out[0].seq, 0);
    s.on_datagram(&ack(&config, 1_200, w, &[]), expiry + ms(40));
    let seqs: Vec<u32> = drain(|| s.poll_transmit(expiry + ms(40)))
        .iter()
        .map(|p| p.seq)
        .collect();
    assert_eq!(
        seqs,
        [1_200, 2_400, 3_600],
        "after a timeout the SACK marks are forgotten, and the segments they covered are sent again"
    );
}
