//! What the milestones' tests share. Each test file uses part of it.
#![allow(dead_code)]

use std::time::Duration;

use rudp::link::LinkConfig;
use rudp::wire::{Packet, SackBlock};
use rudp::{Algorithm, Config, FlowReport, Rng, Time};

/// `n` bytes from a seeded generator: a stream whose every byte counts.
pub fn data(n: usize, seed: u64) -> Vec<u8> {
    Rng::new(seed).bytes(n)
}

pub fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub fn at_ms(n: u64) -> Time {
    Time::from_millis(n)
}

/// The segment size of most tests.
pub const MSS: usize = 1_200;

/// Go-back-N with a fixed window of `segments` segments, Linux's 200 ms
/// floor on the RTO (so that losses cost little virtual time).
pub fn go_back_n(segments: usize) -> Config {
    Config {
        sack: false,
        mss: MSS,
        algorithm: Algorithm::Fixed(segments * MSS),
        rto_min: ms(200),
        ..Config::default()
    }
}

/// The same with SACK.
pub fn with_sack(segments: usize) -> Config {
    Config {
        sack: true,
        ..go_back_n(segments)
    }
}

/// A link of `delay_ms` one way and 20 Mbit/s that loses 5% of the
/// datagrams, duplicates 2%, damages 1%, and delays each by up to 2 ms
/// more, which reorders some of those sent less than 2 ms apart.
pub fn rough(delay_ms: u64, seed: u64) -> LinkConfig {
    LinkConfig {
        delay: ms(delay_ms),
        rate: Some(20_000_000),
        jitter: ms(2),
        loss: 0.05,
        duplicate: 0.02,
        corrupt: 0.01,
        seed,
        ..LinkConfig::default()
    }
}

/// A perfect link of `delay_ms` one way.
pub fn clean(delay_ms: u64) -> LinkConfig {
    LinkConfig::with_delay(ms(delay_ms))
}

/// Runs one flow and checks that it finished with the stream intact.
pub fn deliver(
    config: &Config,
    bytes: &[u8],
    forward: LinkConfig,
    reverse: LinkConfig,
) -> FlowReport {
    let report = rudp::transfer(config, bytes, forward, reverse, Time::from_secs(3_600));
    assert!(
        report.finished_at.is_some(),
        "the transfer did not finish within an hour of virtual time"
    );
    assert!(
        report.received == bytes,
        "the stream arrived changed: {} bytes of {} read, first difference at byte {:?}",
        report.received.len(),
        bytes.len(),
        report.received.iter().zip(bytes).position(|(a, b)| a != b)
    );
    report
}

/// An ACK datagram, as a receiver of `config` would send it.
pub fn ack(config: &Config, ack: u32, window: u32, sack: &[(u32, u32)]) -> Vec<u8> {
    Packet {
        conn: config.conn,
        seq: 0,
        ack: Some(ack),
        window,
        fin: false,
        sack: sack
            .iter()
            .map(|&(left, right)| SackBlock { left, right })
            .collect(),
        payload: Vec::new(),
    }
    .encode()
}

/// A data datagram of `config`'s connection.
pub fn segment(config: &Config, seq: u32, payload: &[u8], fin: bool) -> Vec<u8> {
    Packet {
        conn: config.conn,
        seq,
        ack: None,
        window: 0,
        fin,
        sack: Vec::new(),
        payload: payload.to_vec(),
    }
    .encode()
}

/// Decodes a datagram the code under test produced.
pub fn decode(datagram: &[u8]) -> Packet {
    Packet::decode(datagram).unwrap_or_else(|e| panic!("a datagram you sent does not decode: {e}"))
}

/// Everything a sender or receiver wants to send now.
pub fn drain(mut poll: impl FnMut() -> Option<Vec<u8>>) -> Vec<Packet> {
    let mut out = Vec::new();
    while let Some(d) = poll() {
        out.push(decode(&d));
        assert!(out.len() < 100_000, "poll_transmit never gives None");
    }
    out
}

/// The SACK blocks of a packet, as pairs.
pub fn blocks(p: &Packet) -> Vec<(u32, u32)> {
    p.sack.iter().map(|b| (b.left, b.right)).collect()
}
