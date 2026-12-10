//! Milestone 8: the same state machines over a real `UdpSocket` on
//! loopback, with loss and delay injected in user space.

mod common;

use std::net::UdpSocket;
use std::thread;
use std::time::Duration;

use common::*;
use rudp::digest::fnv1a64;
use rudp::net::{FIN_TRIES, IDLE};
use rudp::{Algorithm, Config, Injector, linger, recv_file, send_file};

#[test]
fn the_injector_drops_by_its_seed_and_holds_the_rest_for_its_delay() {
    let mut a = Injector::new(0.3, ms(5), 7);
    let mut b = Injector::new(0.3, ms(5), 7);
    for i in 0..1_000u32 {
        a.offer(at_ms(u64::from(i)), i.to_be_bytes().to_vec());
        b.offer(at_ms(u64::from(i)), i.to_be_bytes().to_vec());
    }
    assert_eq!(a.dropped(), b.dropped(), "the same seed drops the same");
    assert_eq!(a.dropped() + a.passed(), 1_000);
    assert!(
        (250..=350).contains(&a.dropped()),
        "{} of 1 000 dropped at 30%",
        a.dropped()
    );
    // Nothing is due before 5 ms; then in order, each 5 ms after its offer.
    assert_eq!(a.pop_due(at_ms(4)), None);
    let mut last = None;
    let mut released = 0;
    for now in 5..1_010 {
        while let Some(d) = a.pop_due(at_ms(now)) {
            let i = u32::from_be_bytes(d.try_into().unwrap());
            assert_eq!(u64::from(i) + 5, now, "released at its time");
            assert!(last.is_none_or(|l| l < i), "in order");
            last = Some(i);
            released += 1;
        }
    }
    assert_eq!(released, a.passed());
    assert!(a.is_empty());
    let mut none = Injector::none();
    none.offer(at_ms(3), vec![1]);
    assert_eq!(none.pop_due(at_ms(3)), Some(vec![1]));
    assert_eq!(none.dropped(), 0);
}

/// Two sockets on 127.0.0.1, or `None` with one line said if they cannot
/// be had (a sandbox without networking).
fn sockets() -> Option<(UdpSocket, UdpSocket)> {
    match (
        UdpSocket::bind("127.0.0.1:0"),
        UdpSocket::bind("127.0.0.1:0"),
    ) {
        (Ok(a), Ok(b)) => Some((a, b)),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("skipped: cannot bind a UDP socket on 127.0.0.1 ({e})");
            None
        }
    }
}

/// Sends `bytes` over loopback with the given injected loss and delay on
/// both ends, and returns what arrived with the sender's report.
fn over_loopback(
    bytes: &[u8],
    config: &Config,
    loss: f64,
    delay: Duration,
) -> Option<(Vec<u8>, rudp::TransferReport)> {
    let (rx, tx) = sockets()?;
    let addr = rx.local_addr().unwrap();
    let receiver_config = config.clone();
    let receiving = thread::spawn(move || {
        let mut injector = Injector::new(loss, delay, 2);
        recv_file(&rx, &receiver_config, &mut injector)
    });
    let mut injector = Injector::new(loss, delay, 1);
    let sent = send_file(&tx, addr, bytes, config, &mut injector).expect("the sender failed");
    let (got, _) = receiving.join().unwrap().expect("the receiver failed");
    Some((got, sent))
}

fn config() -> Config {
    Config {
        // RFC 9438 section 4.7: fast convergence "SHOULD be disabled" for
        // a single CUBIC flow with no other traffic, as here. It is on so
        // that the test runs that code too.
        algorithm: Algorithm::Cubic {
            fast_convergence: true,
        },
        rto_min: ms(200),
        recv_buffer: 4 << 20,
        ..Config::default()
    }
}

#[test]
fn a_file_crosses_loopback_intact() {
    let bytes = data(2 << 20, 81);
    let Some((got, sent)) = over_loopback(&bytes, &config(), 0.0, Duration::ZERO) else {
        return;
    };
    assert_eq!(got.len(), bytes.len());
    assert_eq!(fnv1a64(&got), fnv1a64(&bytes), "the digests differ");
    assert_eq!(sent.injected_drops, 0);
}

#[test]
fn a_file_crosses_loopback_intact_through_loss_and_delay() {
    // 2% of the datagrams each way dropped, 5 ms added each way.
    //
    // The end cannot strand either side, however slow the machine. The
    // sender sends its FIN alone, once every byte is acknowledged, so the
    // receiver holds the whole file by then. From there the sender
    // reports success whatever happens: on the FIN's ACK, after
    // `FIN_TRIES` expiries of its timer without it, or after `IDLE` in
    // silence. The receiver ends on the first FIN it gets and stays until
    // nothing has come for its linger (1 s here), answering every resent
    // FIN; with this config's least RTO of 200 ms the resends come 200,
    // 400 and 800 ms apart, inside the linger. So the only failure is a
    // receiver that never gets the FIN: the FIN and all its `FIN_TRIES`
    // resends lost, five draws of 2% in a row from the sender's injector
    // (about 3 in a billion), or as many drops in the kernel, which on
    // loopback drops only when a socket's buffer is full, and at the end
    // only the FIN and its ACKs are in flight. A loaded machine stretches
    // the timers; that drops nothing.
    let bytes = data(1 << 20, 82);
    let Some((got, sent)) = over_loopback(&bytes, &config(), 0.02, ms(5)) else {
        return;
    };
    assert_eq!(fnv1a64(&got), fnv1a64(&bytes), "the digests differ");
    assert!(sent.injected_drops > 0, "nothing was dropped at 2%?");
    let stats = sent.sender.unwrap();
    assert!(stats.retransmits > 0, "{stats:?}");
}

/// The length of the file in the tests of the end.
const END_LEN: usize = 64 << 10;

/// Whether `d` is the ACK of the FIN of a file of `END_LEN` bytes, read at
/// `wire.rs`'s offsets: the ACK flag (bit 0 of byte 1) set and the
/// acknowledgement number (bytes 12 to 15) one past the last byte, so
/// that this test does not depend on your decoder.
fn acks_the_fin(d: &[u8]) -> bool {
    let fin_ack = Config::default().isn.wrapping_add(END_LEN as u32 + 1);
    d.len() >= 24 && d[1] & 0x01 != 0 && u32::from_be_bytes([d[12], d[13], d[14], d[15]]) == fin_ack
}

/// Sends `END_LEN` bytes over loopback with nothing injected but the
/// first `times` ACKs of the FIN, dropped by the receiver's injector.
/// Returns whether the bytes arrived whole, the sender's report and the
/// receiver's.
fn the_end(
    config: &Config,
    times: u64,
) -> Option<(bool, rudp::TransferReport, rudp::TransferReport)> {
    let bytes = data(END_LEN, 83);
    let (rx, tx) = sockets()?;
    let addr = rx.local_addr().unwrap();
    let receiver_config = config.clone();
    let receiving = thread::spawn(move || {
        let mut injector = Injector::none().dropping(acks_the_fin, times);
        recv_file(&rx, &receiver_config, &mut injector)
    });
    let sent =
        send_file(&tx, addr, &bytes, config, &mut Injector::none()).expect("the sender failed");
    let (got, received) = receiving.join().unwrap().expect("the receiver failed");
    Some((fnv1a64(&got) == fnv1a64(&bytes), sent, received))
}

#[test]
fn a_lost_ack_of_the_fin_is_answered_when_the_fin_comes_again() {
    // RFC 6298's least RTO of 1 s, and the ACK of the FIN lost once. The
    // sender resends its FIN one RTO later; the receiver, which lingers
    // 2.5 s after the last datagram, is still there to answer it.
    let config = Config {
        rto_min: Duration::from_secs(1),
        ..config()
    };
    assert_eq!(linger(&config), ms(2_500));
    let Some((whole, sent, received)) = the_end(&config, 1) else {
        return;
    };
    assert!(whole, "the digests differ");
    assert_eq!(received.injected_drops, 1, "the ACK of the FIN, once");
    assert!(
        sent.elapsed < Duration::from_secs(5),
        "the sender took {:?}: the resent FIN was not answered",
        sent.elapsed
    );
}

#[test]
fn the_receiver_lingers_from_the_last_datagram_not_from_the_end() {
    // The same, with the ACK of the FIN lost twice: the second resend
    // comes two RTOs (2 s) after the first, 3 s after the end of the
    // stream, which is past 2.5 s from the end but not from the first
    // resend.
    let config = Config {
        rto_min: Duration::from_secs(1),
        ..config()
    };
    let Some((whole, sent, received)) = the_end(&config, 2) else {
        return;
    };
    assert!(whole, "the digests differ");
    assert_eq!(received.injected_drops, 2);
    assert!(
        sent.elapsed < Duration::from_secs(6),
        "the sender took {:?}: the second resent FIN was not answered",
        sent.elapsed
    );
}

#[test]
fn a_sender_whose_fin_is_never_acknowledged_stops_after_fin_tries() {
    // Every ACK of the FIN lost: the receiver has every byte and is gone.
    // With a least RTO of 200 ms the timer expires 200, 400, 800 and
    // 1 600 ms apart, and after the fourth expiry, about 3 s after the
    // FIN, the sender stops and reports success; waiting out `IDLE` (10 s)
    // instead would also succeed, but slowly.
    let Some((whole, sent, received)) = the_end(&config(), u64::MAX) else {
        return;
    };
    assert!(whole, "the digests differ");
    assert!(received.injected_drops >= 2, "{received:?}");
    let stats = sent.sender.unwrap();
    assert!(stats.timeouts >= FIN_TRIES, "{stats:?}");
    assert!(
        sent.elapsed < IDLE - Duration::from_secs(4),
        "the sender took {:?}, not stopping after FIN_TRIES expiries",
        sent.elapsed
    );
}
