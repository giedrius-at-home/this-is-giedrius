//! Milestone 8: the real thing, over `std::net::UdpSocket`.
//!
//! The same [`Sender`] and [`Receiver`] as in the simulator, now driven by
//! a loop around a socket and the system clock: `now` is the time since
//! the transfer began. Nothing in the state machines changes; this module
//! is the event loop the simulator was standing in for.
//!
//! An [`Injector`] stands between each end and its socket, because
//! dropping and delaying packets in the kernel (`tc qdisc ... netem`)
//! needs root. Every datagram an end sends is offered to its injector,
//! which drops it with a probability or holds it for a fixed delay; the
//! loop sends what the injector releases. A test can also have it drop
//! the first few datagrams of one kind ([`Injector::dropping`]), exactly.
//!
//! # The loops
//!
//! [`send_file`] writes the whole file into a sender, then until the
//! sender is done: sends what the sender and the injector give,
//! waits on the socket for at most the time until the sender's timer or
//! the injector's next release (and never more than 50 ms), hands any
//! datagram from the peer to the sender, and fires the timer when its time
//! has come. If no datagram has come from the peer for [`IDLE`], it gives
//! up with `ErrorKind::TimedOut`.
//!
//! The end is the one exception. `send_file` closes the sender only once
//! every byte of the file is acknowledged, so that the FIN goes alone,
//! after the data. A FIN carried by the last data segment would be
//! acknowledged together with the last byte, and the sender could never
//! know that the receiver holds the whole file while the FIN's ACK is
//! missing. Sent alone, it is the only thing outstanding, and the receiver
//! is known to hold every byte; if the ACK of the FIN never comes,
//! because the receiver has finished and gone, `send_file` returns `Ok`
//! all the same: when the timer has expired [`FIN_TRIES`] times since the
//! FIN was first sent (the FIN sent once and resent that many times), or
//! when [`IDLE`] passes with no answer. The cost is one round trip more
//! at the end of every transfer. (TCP's FIN-WAIT states and TIME-WAIT
//! handle this end properly; this transport has neither.)
//!
//! [`recv_file`] waits for the first datagram, takes its source as the
//! peer, and then hands every datagram from that peer to a receiver, reads
//! what the receiver delivers, and sends its ACKs through the injector.
//! When the stream has ended it stays until nothing has come from the
//! peer for [`linger`], answering any datagram that comes (the sender may
//! not have had its last ACK, and resends its FIN), and returns the bytes.
//! The linger is long enough for the sender's first two resends of the
//! FIN: they come one RTO, and then two RTOs more, after the datagram
//! before them, and counted from the last datagram heard it waits two and
//! a half times the least RTO.
//! After the first datagram, if nothing comes for [`IDLE`] before the
//! stream has ended, it gives up with `ErrorKind::TimedOut`.

use std::collections::VecDeque;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::receiver::{Receiver, ReceiverStats};
use crate::rng::Rng;
use crate::sender::{Sender, SenderStats};
use crate::time::Time;

/// How long an end waits for its peer before it gives up.
pub const IDLE: Duration = Duration::from_secs(10);
/// The least time a receiver stays after the end of the stream ([`linger`]).
pub const LINGER: Duration = Duration::from_secs(1);
/// How many expiries of the timer, once every byte is acknowledged and the
/// FIN sent, before a sender stops waiting for the ACK of its FIN.
pub const FIN_TRIES: u64 = 4;

/// How long a receiver stays after the end of the stream, counted from the
/// last datagram from the peer: [`LINGER`], or two and a half times the
/// `Config`'s least RTO if that is longer.
pub fn linger(config: &Config) -> Duration {
    LINGER.max(config.rto_min * 5 / 2)
}
/// The longest wait on the socket.
const MAX_WAIT: Duration = Duration::from_millis(50);

/// Whether a datagram is of the kind [`Injector::dropping`] drops.
pub type Pick = fn(&[u8]) -> bool;

/// Drops and delays datagrams in user space, in place of `netem`.
pub struct Injector {
    loss: f64,
    delay: Duration,
    rng: Rng,
    held: VecDeque<(Time, Vec<u8>)>,
    dropped: u64,
    passed: u64,
    /// Datagrams of one kind to drop, and how many more of them.
    pick: Option<(Pick, u64)>,
}

impl Injector {
    /// Drops each datagram with probability `loss` (from a generator
    /// seeded with `seed`) and holds the others for `delay`.
    pub fn new(loss: f64, delay: Duration, seed: u64) -> Injector {
        Injector {
            loss,
            delay,
            rng: Rng::new(seed),
            held: VecDeque::new(),
            dropped: 0,
            passed: 0,
            pick: None,
        }
    }

    /// The same injector, which also drops the first `times` datagrams
    /// for which `pick` is true, without a draw of the generator.
    pub fn dropping(mut self, pick: Pick, times: u64) -> Injector {
        self.pick = Some((pick, times));
        self
    }

    /// An injector that passes everything at once.
    pub fn none() -> Injector {
        Injector::new(0.0, Duration::ZERO, 0)
    }

    /// Offers a datagram at `now`. One that [`Injector::dropping`] picks
    /// is dropped; otherwise one draw of the generator decides whether it
    /// is dropped, and if not it is due at `now + delay`.
    pub fn offer(&mut self, now: Time, datagram: Vec<u8>) {
        if let Some((pick, left)) = &mut self.pick
            && *left > 0
            && pick(&datagram)
        {
            *left -= 1;
            self.dropped += 1;
        } else if self.rng.chance(self.loss) {
            self.dropped += 1;
        } else {
            self.passed += 1;
            self.held.push_back((now + self.delay, datagram));
        }
    }

    /// When the next held datagram is due.
    pub fn next_due(&self) -> Option<Time> {
        self.held.front().map(|(t, _)| *t)
    }

    /// The next held datagram that is due at `now`, oldest first.
    pub fn pop_due(&mut self, now: Time) -> Option<Vec<u8>> {
        if self.next_due()? > now {
            return None;
        }
        self.held.pop_front().map(|(_, d)| d)
    }

    /// Datagrams dropped so far.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Datagrams passed (held or released) so far.
    pub fn passed(&self) -> u64 {
        self.passed
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

/// What one end of a transfer did.
#[derive(Clone, Debug, Default)]
pub struct TransferReport {
    /// Bytes of the file moved.
    pub bytes: u64,
    /// From the start of the loop to its end (for the receiver, to the end
    /// of the stream, without the linger).
    pub elapsed: Duration,
    /// Datagrams written to the socket.
    pub datagrams_sent: u64,
    /// Datagrams the injector dropped.
    pub injected_drops: u64,
    pub sender: Option<SenderStats>,
    pub receiver: Option<ReceiverStats>,
}

impl TransferReport {
    /// Bits a second.
    pub fn goodput_bps(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let bits = self.bytes as f64 * 8.0;
        bits / self.elapsed.as_secs_f64().max(1e-9)
    }
}

fn clock(start: Instant) -> Time {
    Time::from_micros(u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX))
}

/// Waits on `socket` until `until` (at most [`MAX_WAIT`]) for one datagram.
fn wait(
    socket: &UdpSocket,
    buf: &mut [u8],
    now: Time,
    until: Option<Time>,
) -> io::Result<Option<(usize, SocketAddr)>> {
    let wait = until.map_or(MAX_WAIT, |t| t.since(now).min(MAX_WAIT));
    socket.set_read_timeout(Some(wait.max(Duration::from_micros(100))))?;
    match socket.recv_from(buf) {
        Ok(got) => Ok(Some(got)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Sends `data` to `peer` from `socket` and returns when every byte and
/// the FIN are acknowledged.
pub fn send_file(
    socket: &UdpSocket,
    peer: SocketAddr,
    data: &[u8],
    config: &Config,
    injector: &mut Injector,
) -> io::Result<TransferReport> {
    let start = Instant::now();
    let mut sender = Sender::new(config);
    sender.write(data);
    let mut buf = vec![0u8; 65_536];
    let mut report = TransferReport::default();
    let mut heard = Time::ZERO;
    // The last byte's sequence number plus one, and the timeouts counted
    // when it was acknowledged and the sender closed.
    let data_end = config.isn.wrapping_add(data.len() as u32);
    let mut all_acked: Option<u64> = None;
    loop {
        let now = clock(start);
        if all_acked.is_none() && sender.snd_una() == data_end {
            // Every byte is acknowledged: the FIN, alone.
            sender.close();
            all_acked = Some(sender.stats().timeouts);
        }
        while let Some(d) = sender.poll_transmit(now) {
            injector.offer(now, d);
        }
        while let Some(d) = injector.pop_due(now) {
            socket.send_to(&d, peer)?;
            report.datagrams_sent += 1;
        }
        if sender.is_done() {
            break;
        }
        if let Some(from) = all_acked
            && (sender.stats().timeouts >= from + FIN_TRIES || now.since(heard) > IDLE)
        {
            // The receiver has every byte; only the FIN's ACK is missing.
            break;
        }
        if now.since(heard) > IDLE {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "no answer from the receiver",
            ));
        }
        let until = [sender.poll_timeout(), injector.next_due()]
            .into_iter()
            .flatten()
            .min();
        if until.is_none_or(|t| t > now)
            && let Some((n, from)) = wait(socket, &mut buf, now, until)?
            && from == peer
        {
            heard = clock(start);
            sender.on_datagram(&buf[..n], heard);
        }
        let now = clock(start);
        if sender.poll_timeout().is_some_and(|t| t <= now) {
            sender.on_timeout(now);
        }
    }
    report.bytes = data.len() as u64;
    report.elapsed = start.elapsed();
    report.injected_drops = injector.dropped();
    report.sender = Some(sender.stats());
    Ok(report)
}

/// Receives one stream on `socket`, from whoever sends first, and returns
/// its bytes.
pub fn recv_file(
    socket: &UdpSocket,
    config: &Config,
    injector: &mut Injector,
) -> io::Result<(Vec<u8>, TransferReport)> {
    let mut receiver = Receiver::new(config);
    let linger = linger(config);
    let mut buf = vec![0u8; 65_536];
    let mut out = Vec::new();
    let mut report = TransferReport::default();
    // The clock starts with the first datagram.
    let (n, peer) = loop {
        socket.set_read_timeout(None)?;
        let (n, from) = socket.recv_from(&mut buf)?;
        if n > 0 {
            break (n, from);
        }
    };
    let start = Instant::now();
    receiver.on_datagram(&buf[..n], Time::ZERO);
    let mut heard = Time::ZERO;
    let mut ended: Option<Time> = None;
    let mut read = vec![0u8; 65_536];
    loop {
        let now = clock(start);
        loop {
            let got = receiver.read(&mut read);
            if got == 0 {
                break;
            }
            out.extend_from_slice(&read[..got]);
        }
        while let Some(d) = receiver.poll_transmit(now) {
            injector.offer(now, d);
        }
        while let Some(d) = injector.pop_due(now) {
            socket.send_to(&d, peer)?;
            report.datagrams_sent += 1;
        }
        if receiver.is_finished() && ended.is_none() {
            ended = Some(now);
            report.elapsed = start.elapsed();
        }
        if let Some(t) = ended
            && now.since(t.max(heard)) >= linger
            && injector.is_empty()
        {
            break;
        }
        if ended.is_none() && now.since(heard) > IDLE {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the sender went quiet",
            ));
        }
        let until = injector.next_due();
        if until.is_none_or(|t| t > now)
            && let Some((n, from)) = wait(socket, &mut buf, now, until)?
            && from == peer
        {
            heard = clock(start);
            receiver.on_datagram(&buf[..n], heard);
        }
    }
    report.bytes = out.len() as u64;
    report.injected_drops = injector.dropped();
    report.receiver = Some(receiver.stats());
    Ok((out, report))
}
