//! Milestone 2: reliable delivery with a sliding window and cumulative
//! acknowledgements, go-back-N.

mod common;

use common::*;
use rudp::link::LinkConfig;
use rudp::{Config, Receiver, Sender, Time};

#[test]
fn a_clean_link_delivers_the_stream_without_a_resend() {
    let config = go_back_n(16);
    let bytes = data(300_000, 1);
    let report = deliver(&config, &bytes, clean(20), clean(20));
    assert_eq!(
        report.retransmitted_bytes, 0,
        "nothing was lost, so nothing is sent twice"
    );
    assert_eq!(report.bytes_sent, 300_000);
    // 300 000 bytes are 250 segments of 1 200; the FIN rides on the last.
    assert_eq!(report.segments, 250);
    assert_eq!(report.acks, 250, "one ACK for every segment");
    // A window of 16 segments a round trip of 40 ms: 250 segments take
    // ceil(250 / 16) = 16 round trips.
    let finished = report.finished_at.unwrap();
    assert!(
        finished >= at_ms(16 * 40) && finished <= at_ms(17 * 40),
        "finished at {finished}, expected about 16 round trips of 40 ms"
    );
}

#[test]
fn the_stream_survives_loss_duplicates_reordering_and_damage_for_every_seed() {
    let config = go_back_n(16);
    let bytes = data(200_000, 2);
    for seed in 1..=8 {
        let report = deliver(&config, &bytes, rough(15, seed), rough(15, seed + 100));
        assert!(
            report.retransmitted_bytes > 0,
            "seed {seed}: 5% loss and no resend?"
        );
    }
}

#[test]
fn the_window_is_never_exceeded() {
    let config = go_back_n(10);
    let bytes = data(200_000, 3);
    for seed in 1..=4 {
        let report = deliver(&config, &bytes, rough(10, seed), rough(10, seed + 50));
        assert!(
            report.max_in_flight <= 10 * MSS as u64,
            "seed {seed}: {} bytes outstanding with a window of {}",
            report.max_in_flight,
            10 * MSS
        );
    }
    // And the window is used: on a clean link it is full.
    let report = deliver(&config, &bytes, clean(10), clean(10));
    assert_eq!(report.max_in_flight, 10 * MSS as u64);
}

#[test]
fn sequence_numbers_wrap_around_without_harm() {
    for isn in [u32::MAX - 10_000, u32::MAX, u32::MAX - 1_199] {
        let config = Config {
            isn,
            ..go_back_n(8)
        };
        let bytes = data(60_000, 4);
        deliver(&config, &bytes, rough(5, 7), rough(5, 8));
    }
}

#[test]
fn an_empty_stream_is_one_fin_and_a_short_one_is_one_datagram() {
    let config = go_back_n(8);
    let report = deliver(&config, &[], clean(5), clean(5));
    assert_eq!((report.segments, report.bytes_sent), (1, 0), "a lone FIN");
    let report = deliver(&config, &data(500, 5), clean(5), clean(5));
    assert_eq!(report.segments, 1, "500 bytes and the FIN in one datagram");
}

#[test]
fn segments_are_full_sized_except_the_last() {
    let config = go_back_n(8);
    let report = deliver(&config, &data(10_000, 6), clean(5), clean(5));
    let lengths: Vec<u64> = report.sends.iter().map(|&(_, _, len)| len).collect();
    // 10 000 = 8 × 1 200 + 400.
    assert_eq!(
        lengths,
        [1200, 1200, 1200, 1200, 1200, 1200, 1200, 1200, 400]
    );
    let starts: Vec<u64> = report.sends.iter().map(|&(_, start, _)| start).collect();
    assert_eq!(starts, [0, 1200, 2400, 3600, 4800, 6000, 7200, 8400, 9600]);
}

#[test]
fn the_sender_stops_at_the_window_and_slides_on_with_each_ack() {
    let config = Config {
        isn: 1_000,
        ..go_back_n(4)
    };
    let mut s = Sender::new(&config);
    s.write(&data(12_000, 7));
    s.close();
    let first = drain(|| s.poll_transmit(Time::ZERO));
    let seqs: Vec<u32> = first.iter().map(|p| p.seq).collect();
    assert_eq!(
        seqs,
        [1_000, 2_200, 3_400, 4_600],
        "four segments fill a window of four"
    );
    assert!(
        first
            .iter()
            .all(|p| p.payload.len() == MSS && p.ack.is_none() && !p.fin)
    );
    // The ACK of the first two lets two more go.
    s.on_datagram(&ack(&config, 3_400, 1 << 20, &[]), at_ms(50));
    let next = drain(|| s.poll_transmit(at_ms(50)));
    let seqs: Vec<u32> = next.iter().map(|p| p.seq).collect();
    assert_eq!(seqs, [5_800, 7_000]);
    assert_eq!(s.snd_una(), 3_400);
    assert_eq!(s.snd_nxt(), 8_200);
    assert_eq!(s.in_flight(), 4 * MSS);
    // An ACK for another connection, or an old one, changes nothing.
    let other = Config {
        conn: 2,
        ..config.clone()
    };
    s.on_datagram(&ack(&other, 8_200, 1 << 20, &[]), at_ms(60));
    s.on_datagram(&ack(&config, 2_200, 1 << 20, &[]), at_ms(60));
    assert_eq!(s.snd_una(), 3_400);
    // Nor does one for bytes never sent.
    s.on_datagram(&ack(&config, 9_000_000, 1 << 20, &[]), at_ms(60));
    assert_eq!(s.snd_una(), 3_400);
    assert!(drain(|| s.poll_transmit(at_ms(60))).is_empty());
    // A damaged ACK is counted and ignored.
    let mut bad = ack(&config, 8_200, 1 << 20, &[]);
    bad[13] ^= 0x10;
    s.on_datagram(&bad, at_ms(61));
    assert_eq!(s.stats().malformed, 1);
    assert_eq!(s.snd_una(), 3_400);
}

#[test]
fn the_sender_is_done_only_when_the_fin_is_acknowledged() {
    let config = go_back_n(8);
    let mut s = Sender::new(&config);
    s.write(b"hello");
    assert!(drain(|| s.poll_transmit(Time::ZERO)).len() == 1);
    s.close();
    let fin = drain(|| s.poll_transmit(Time::ZERO));
    assert_eq!(fin.len(), 1, "a lone FIN after the stream is closed");
    assert!(fin[0].fin && fin[0].payload.is_empty() && fin[0].seq == 5);
    s.on_datagram(&ack(&config, 5, 1 << 20, &[]), at_ms(10));
    assert!(!s.is_done(), "the bytes are acknowledged, the FIN is not");
    s.on_datagram(&ack(&config, 6, 1 << 20, &[]), at_ms(11));
    assert!(
        s.is_done(),
        "the FIN takes sequence number 5, so ACK 6 covers it"
    );
}

#[test]
fn the_go_back_n_receiver_delivers_in_order_and_discards_the_rest() {
    let config = go_back_n(8);
    let mut r = Receiver::new(&config);
    let bytes = data(3_600, 8);
    // The second segment arrives first: discarded, and the ACK says 0.
    r.on_datagram(
        &segment(&config, 1_200, &bytes[1_200..2_400], false),
        at_ms(1),
    );
    let acks = drain(|| r.poll_transmit(at_ms(1)));
    assert_eq!(acks.len(), 1);
    assert_eq!(acks[0].ack, Some(0));
    assert!(acks[0].sack.is_empty(), "no SACK without SACK");
    assert_eq!(acks[0].window, config.recv_buffer as u32);
    assert_eq!(r.readable(), 0);
    // The first: delivered, and the ACK says 1 200.
    r.on_datagram(&segment(&config, 0, &bytes[..1_200], false), at_ms(2));
    let acks = drain(|| r.poll_transmit(at_ms(2)));
    assert_eq!(acks[0].ack, Some(1_200));
    assert_eq!(
        acks[0].window,
        (config.recv_buffer - 1_200) as u32,
        "1 200 bytes unread"
    );
    // The second again, then the third with the FIN.
    r.on_datagram(
        &segment(&config, 1_200, &bytes[1_200..2_400], false),
        at_ms(3),
    );
    r.on_datagram(&segment(&config, 2_400, &bytes[2_400..], true), at_ms(4));
    let acks = drain(|| r.poll_transmit(at_ms(4)));
    let numbers: Vec<Option<u32>> = acks.iter().map(|p| p.ack).collect();
    assert_eq!(numbers, [Some(2_400), Some(3_601)], "the FIN takes 3 600");
    let mut out = vec![0; 10_000];
    let n = r.read(&mut out);
    assert_eq!(&out[..n], &bytes[..]);
    assert!(r.is_finished());
    // A duplicate after the end is still answered.
    r.on_datagram(&segment(&config, 0, &bytes[..1_200], false), at_ms(5));
    let acks = drain(|| r.poll_transmit(at_ms(5)));
    assert_eq!(acks[0].ack, Some(3_601));
}

#[test]
fn the_receiver_ignores_pure_acks_other_connections_and_damage() {
    let config = go_back_n(8);
    let mut r = Receiver::new(&config);
    r.on_datagram(&ack(&config, 0, 100, &[]), at_ms(1));
    let other = Config {
        conn: 77,
        ..config.clone()
    };
    r.on_datagram(&segment(&other, 0, b"not for you", false), at_ms(1));
    let mut bad = segment(&config, 0, b"damaged", false);
    bad[30] ^= 1;
    r.on_datagram(&bad, at_ms(1));
    assert!(
        drain(|| r.poll_transmit(at_ms(1))).is_empty(),
        "none of them is answered"
    );
    assert_eq!(r.readable(), 0);
    assert_eq!(r.stats().malformed, 1);
}

#[test]
fn a_link_that_only_damages_still_gets_the_stream_through() {
    let config = go_back_n(16);
    let link = LinkConfig {
        corrupt: 0.1,
        seed: 9,
        ..clean(10)
    };
    let report = deliver(&config, &data(100_000, 9), link.clone(), link);
    assert!(
        report.sender.unwrap().malformed > 0,
        "damaged ACKs reached the sender"
    );
}
