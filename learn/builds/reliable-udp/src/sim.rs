//! GIVEN: the driver that runs senders and receivers over simulated links
//! in virtual time. You do not write this module.
//!
//! A [`Sim`] has one forward [`Link`] (sender to receiver) and one reverse
//! link (ACKs back), and one or more flows, each a sender, a receiver,
//! the bytes to move, a start time and a reader. Flows share the links,
//! and so their queues: that is how two flows meet at a bottleneck.
//!
//! [`Sim::run`] repeats, until every flow is done or the deadline passes:
//!
//! 1. Flows whose start has come get their bytes written and the stream
//!    closed, all at once.
//! 2. Each receiver's reader takes what its plan allows.
//! 3. Every datagram each sender and receiver wants to send is taken,
//!    with `poll_transmit` until it gives `None`, and offered to its link.
//! 4. Virtual time jumps to the next event: a datagram arriving, a
//!    sender's timer, a flow's start or a reader's next read.
//! 5. Datagrams that have arrived are handed over, then timers that have
//!    come are fired.
//!
//! Nothing here reads a clock, so a run is the same on every machine.
//!
//! The driver also watches the wire from outside, without your decoder:
//! it reads the header's fields at their offsets (`wire.rs` documents
//! them) and counts what a sender did, so that a test does not have to
//! trust the sender's own counts. A [`FlowReport`] says, among other
//! things, how many payload bytes were sent again, how far a sender
//! ever ran ahead of the ACKs it had received, and how many bytes it sent
//! past the receiver's window.

use std::time::Duration;

use crate::config::Config;
use crate::link::{Link, LinkConfig, LinkStats};
use crate::receiver::Receiver;
use crate::sender::{Sender, SenderStats};
use crate::time::Time;

/// The sending end, as the driver uses it. [`Sender`] is one.
pub trait SendEnd {
    fn new(config: &Config) -> Self;
    fn write(&mut self, data: &[u8]);
    fn close(&mut self);
    fn on_datagram(&mut self, datagram: &[u8], now: Time);
    fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>>;
    fn poll_timeout(&self) -> Option<Time>;
    fn on_timeout(&mut self, now: Time);
    fn is_done(&self) -> bool;
    fn cwnd(&self) -> usize;
}

/// The receiving end, as the driver uses it. [`Receiver`] is one.
pub trait ReceiveEnd {
    fn new(config: &Config) -> Self;
    fn on_datagram(&mut self, datagram: &[u8], now: Time);
    fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>>;
    fn read(&mut self, buf: &mut [u8]) -> usize;
    fn is_finished(&self) -> bool;
}

impl SendEnd for Sender {
    fn new(config: &Config) -> Self {
        Sender::new(config)
    }
    fn write(&mut self, data: &[u8]) {
        Sender::write(self, data);
    }
    fn close(&mut self) {
        Sender::close(self);
    }
    fn on_datagram(&mut self, datagram: &[u8], now: Time) {
        Sender::on_datagram(self, datagram, now);
    }
    fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>> {
        Sender::poll_transmit(self, now)
    }
    fn poll_timeout(&self) -> Option<Time> {
        Sender::poll_timeout(self)
    }
    fn on_timeout(&mut self, now: Time) {
        Sender::on_timeout(self, now);
    }
    fn is_done(&self) -> bool {
        Sender::is_done(self)
    }
    fn cwnd(&self) -> usize {
        Sender::cwnd(self)
    }
}

impl ReceiveEnd for Receiver {
    fn new(config: &Config) -> Self {
        Receiver::new(config)
    }
    fn on_datagram(&mut self, datagram: &[u8], now: Time) {
        Receiver::on_datagram(self, datagram, now);
    }
    fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>> {
        Receiver::poll_transmit(self, now)
    }
    fn read(&mut self, buf: &mut [u8]) -> usize {
        Receiver::read(self, buf)
    }
    fn is_finished(&self) -> bool {
        Receiver::is_finished(self)
    }
}

/// How the application at the receiving end reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// Everything, as soon as it is there.
    Immediate,
    /// Up to `bytes` every `every`, starting one `every` after the flow's
    /// start.
    Paced { every: Duration, bytes: usize },
    /// Nothing before this time, then everything as soon as it is there.
    StallUntil(Time),
}

/// One flow to run.
#[derive(Clone, Debug)]
pub struct FlowSpec {
    pub config: Config,
    pub data: Vec<u8>,
    pub start: Time,
    pub reader: Reader,
}

impl FlowSpec {
    /// `data` under `config`, from time zero, read at once.
    pub fn new(config: Config, data: Vec<u8>) -> FlowSpec {
        FlowSpec {
            config,
            data,
            start: Time::ZERO,
            reader: Reader::Immediate,
        }
    }
}

/// What happened to one flow, watched from outside.
#[derive(Clone, Debug, Default)]
pub struct FlowReport {
    /// The bytes the reader read, in order.
    pub received: Vec<u8>,
    /// When the sender was done and the reader had read the end of the
    /// stream, if that happened before the deadline.
    pub finished_at: Option<Time>,
    /// Data datagrams the sender sent (payload or FIN).
    pub segments: u64,
    /// Payload bytes the sender sent, first sends and resends.
    pub bytes_sent: u64,
    /// Payload bytes sent below the highest sequence number already sent:
    /// sent again.
    pub retransmitted_bytes: u64,
    /// Datagrams that sent payload again.
    pub retransmitted_segments: u64,
    /// The most bytes ever outstanding: the highest sequence number sent
    /// less the highest acknowledgement the sender had received.
    pub max_in_flight: u64,
    /// Payload bytes sent past the right edge of the receiver's window as
    /// the sender knew it (from the ACKs delivered to it, or the
    /// receiver's buffer before the first), not counting probes.
    pub window_violations: u64,
    /// Datagrams of one byte sent at the right edge of a zero window.
    pub probes: u64,
    /// ACKs the receiver sent.
    pub acks: u64,
    /// When each of them was sent, in order: the n-th is the n-th datagram
    /// of this flow on the reverse link.
    pub ack_sends: Vec<Time>,
    /// The time of every send of a data datagram, with its sequence number
    /// as an offset from the isn and its payload length.
    pub sends: Vec<(Time, u64, u64)>,
    /// The total read by the reader after each read.
    pub progress: Vec<(Time, u64)>,
    /// The sender's congestion window after each event that changed it,
    /// when traced.
    pub cwnd: Vec<(Time, usize)>,
    /// The sender's own counts, when the sender is a [`Sender`].
    pub sender: Option<SenderStats>,
}

impl FlowReport {
    /// Bytes read between two times.
    pub fn read_between(&self, from: Time, to: Time) -> u64 {
        let at = |t: Time| {
            self.progress
                .iter()
                .take_while(|(when, _)| *when <= t)
                .last()
                .map_or(0, |(_, n)| *n)
        };
        at(to).saturating_sub(at(from))
    }

    /// Bits a second read from `start` until the flow finished.
    pub fn goodput_bps(&self, start: Time) -> Option<f64> {
        let end = self.finished_at?;
        #[allow(clippy::cast_precision_loss)]
        let bits = self.received.len() as f64 * 8.0;
        Some(bits / end.since(start).as_secs_f64().max(1e-9))
    }
}

/// The result of a run.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub flows: Vec<FlowReport>,
    pub forward: LinkStats,
    pub reverse: LinkStats,
    /// The virtual time when the run stopped.
    pub end: Time,
}

/// The header fields the driver reads, at their offsets.
struct Peek {
    fin: bool,
    seq: u32,
    ack: Option<u32>,
    window: u32,
    len: u64,
}

fn peek(d: &[u8]) -> Option<Peek> {
    if d.len() < 24 {
        return None;
    }
    let u32_at = |at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
    let flags = d[1];
    Some(Peek {
        fin: flags & 0x02 != 0,
        seq: u32_at(8),
        ack: (flags & 0x01 != 0).then(|| u32_at(12)),
        window: u32_at(16),
        len: u64::from(u16::from_be_bytes([d[20], d[21]])),
    })
}

struct Flow<S, R> {
    spec: FlowSpec,
    sender: S,
    receiver: R,
    started: bool,
    next_read: Option<Time>,
    report: FlowReport,
    // What the driver knows from the wire, as offsets from the isn.
    sent_end: u64,
    acked: u64,
    edge: u64,
    last_cwnd: usize,
    buf: Vec<u8>,
}

impl<S: SendEnd, R: ReceiveEnd> Flow<S, R> {
    fn offset(&self, seq: u32) -> u64 {
        u64::from(seq.wrapping_sub(self.spec.config.isn))
    }

    fn done(&self) -> bool {
        self.started && self.sender.is_done() && self.receiver.is_finished()
    }
}

/// Senders and receivers over two simulated links.
pub struct Sim<S = Sender, R = Receiver> {
    forward: Link,
    reverse: Link,
    flows: Vec<Flow<S, R>>,
    trace_cwnd: bool,
    now: Time,
}

/// The most datagrams one end may give in one poll before the driver
/// decides it is looping.
const POLL_LIMIT: usize = 100_000;

impl<S: SendEnd, R: ReceiveEnd> Sim<S, R> {
    pub fn new(forward: LinkConfig, reverse: LinkConfig) -> Self {
        Sim {
            forward: Link::new(forward),
            reverse: Link::new(reverse),
            flows: Vec::new(),
            trace_cwnd: false,
            now: Time::ZERO,
        }
    }

    /// Records each flow's congestion window after every event that
    /// changes it (into [`FlowReport::cwnd`]).
    pub fn trace_cwnd(&mut self, on: bool) {
        self.trace_cwnd = on;
    }

    /// Adds a flow; its index in [`Outcome::flows`].
    pub fn add_flow(&mut self, spec: FlowSpec) -> usize {
        let sender = S::new(&spec.config);
        let receiver = R::new(&spec.config);
        let edge = spec.config.recv_buffer as u64;
        self.flows.push(Flow {
            next_read: match spec.reader {
                Reader::Immediate => None,
                Reader::Paced { every, .. } => Some(spec.start + every),
                Reader::StallUntil(t) => Some(t),
            },
            spec,
            sender,
            receiver,
            started: false,
            report: FlowReport::default(),
            sent_end: 0,
            acked: 0,
            edge,
            last_cwnd: 0,
            buf: vec![0; 64 * 1024],
        });
        self.flows.len() - 1
    }

    /// Runs until every flow is done, nothing more can happen, or virtual
    /// time passes `deadline`.
    ///
    /// # Panics
    ///
    /// If an end gives more than 100 000 datagrams in one poll: it is
    /// looping.
    pub fn run(mut self, deadline: Time) -> Outcome
    where
        S: 'static,
    {
        loop {
            let now = self.now;
            for flow in &mut self.flows {
                if !flow.started && now >= flow.spec.start {
                    flow.started = true;
                    let data = std::mem::take(&mut flow.spec.data);
                    flow.sender.write(&data);
                    flow.sender.close();
                }
            }
            for flow in &mut self.flows {
                read(flow, now);
            }
            for (index, flow) in self.flows.iter_mut().enumerate() {
                if !flow.started {
                    continue;
                }
                let mut polls = 0;
                while let Some(d) = flow.sender.poll_transmit(now) {
                    polls += 1;
                    assert!(
                        polls < POLL_LIMIT,
                        "the sender of flow {index} gave {polls} datagrams in one poll"
                    );
                    watch_send(flow, now, &d);
                    self.forward.send(now, index, d);
                }
                polls = 0;
                while let Some(d) = flow.receiver.poll_transmit(now) {
                    polls += 1;
                    assert!(
                        polls < POLL_LIMIT,
                        "the receiver of flow {index} gave {polls} datagrams in one poll"
                    );
                    flow.report.acks += 1;
                    flow.report.ack_sends.push(now);
                    self.reverse.send(now, index, d);
                }
            }
            for flow in &mut self.flows {
                if flow.report.finished_at.is_none() && flow.done() {
                    flow.report.finished_at = Some(now);
                }
            }
            if self.flows.iter().all(|f| f.report.finished_at.is_some()) {
                break;
            }
            let next = self
                .flows
                .iter()
                .flat_map(|f| {
                    let start = (!f.started).then_some(f.spec.start);
                    let read = if f.report.finished_at.is_none() {
                        f.next_read
                    } else {
                        None
                    };
                    [start, read, f.sender.poll_timeout()]
                })
                .chain([self.forward.next_arrival(), self.reverse.next_arrival()])
                .flatten()
                .min();
            let Some(next) = next else {
                // Nothing on either link, no timer, no reader waiting, and a
                // flow not finished: nothing will ever happen again.
                let stuck = self
                    .flows
                    .iter()
                    .position(|f| f.report.finished_at.is_none());
                panic!(
                    "stuck at {now}: flow {stuck:?} is not finished, but nothing is on the links \
                     and its sender wants no timer (a sender with data to send must always \
                     either send or keep a timer)"
                );
            };
            if next > deadline {
                self.now = deadline;
                break;
            }
            // Time never goes back: a timer already past fires now.
            self.now = next.max(now);
            let now = self.now;
            while let Some(a) = self.forward.arrive(now) {
                let flow = &mut self.flows[a.flow];
                flow.receiver.on_datagram(&a.bytes, now);
            }
            while let Some(a) = self.reverse.arrive(now) {
                let flow = &mut self.flows[a.flow];
                if !a.corrupted
                    && let Some(p) = peek(&a.bytes)
                    && let Some(ack) = p.ack
                {
                    let ack = flow.offset(ack);
                    if ack >= flow.acked && ack <= flow.sent_end + 1 {
                        flow.acked = ack;
                        flow.edge = flow.edge.max(ack + u64::from(p.window));
                    }
                }
                flow.sender.on_datagram(&a.bytes, now);
                trace(flow, now, self.trace_cwnd);
            }
            for flow in &mut self.flows {
                if flow.sender.poll_timeout().is_some_and(|t| t <= now) {
                    flow.sender.on_timeout(now);
                    trace(flow, now, self.trace_cwnd);
                }
            }
        }
        let end = self.now;
        Outcome {
            forward: self.forward.stats(),
            reverse: self.reverse.stats(),
            flows: self
                .flows
                .into_iter()
                .map(|mut f| {
                    let any: &dyn std::any::Any = &f.sender;
                    f.report.sender = any.downcast_ref::<Sender>().map(Sender::stats);
                    f.report
                })
                .collect(),
            end,
        }
    }
}

fn read<S: SendEnd, R: ReceiveEnd>(flow: &mut Flow<S, R>, now: Time) {
    if !flow.started {
        return;
    }
    let (allowed, due) = match flow.spec.reader {
        Reader::Immediate => (usize::MAX, true),
        Reader::Paced { every, bytes } => match flow.next_read {
            Some(t) if t <= now => {
                flow.next_read = Some(t + every);
                (bytes, true)
            }
            _ => (0, false),
        },
        Reader::StallUntil(t) => {
            if now >= t {
                // From now on it reads like an immediate reader, and the
                // stall's end is no longer an event to wait for.
                flow.next_read = None;
            }
            (usize::MAX, now >= t)
        }
    };
    if !due {
        return;
    }
    let mut left = allowed;
    let mut any = false;
    while left > 0 {
        let take = left.min(flow.buf.len());
        let n = flow.receiver.read(&mut flow.buf[..take]);
        if n == 0 {
            break;
        }
        flow.report.received.extend_from_slice(&flow.buf[..n]);
        left -= n;
        any = true;
    }
    if any {
        flow.report
            .progress
            .push((now, flow.report.received.len() as u64));
    }
}

fn watch_send<S: SendEnd, R: ReceiveEnd>(flow: &mut Flow<S, R>, now: Time, d: &[u8]) {
    let Some(p) = peek(d) else { return };
    if p.len == 0 && !p.fin {
        return;
    }
    let start = flow.offset(p.seq);
    let end = start + p.len;
    let report = &mut flow.report;
    report.segments += 1;
    report.bytes_sent += p.len;
    report.sends.push((now, start, p.len));
    if start < flow.sent_end {
        let again = flow.sent_end.min(end) - start;
        if again > 0 {
            report.retransmitted_bytes += again;
            report.retransmitted_segments += 1;
        }
    }
    let zero = flow.edge <= flow.acked;
    if p.len == 1 && start == flow.edge && zero {
        report.probes += 1;
    } else if end > flow.edge {
        report.window_violations += end - flow.edge.max(start);
    }
    flow.sent_end = flow.sent_end.max(end + u64::from(p.fin));
    report.max_in_flight = report
        .max_in_flight
        .max(flow.sent_end.saturating_sub(flow.acked));
}

fn trace<S: SendEnd, R: ReceiveEnd>(flow: &mut Flow<S, R>, now: Time, on: bool) {
    if !on {
        return;
    }
    let cwnd = flow.sender.cwnd();
    if cwnd != flow.last_cwnd {
        flow.last_cwnd = cwnd;
        flow.report.cwnd.push((now, cwnd));
    }
}

/// Runs one flow of `data` under `config` over a path, read at once, and
/// gives its report.
pub fn transfer(
    config: &Config,
    data: &[u8],
    forward: LinkConfig,
    reverse: LinkConfig,
    deadline: Time,
) -> FlowReport {
    let mut sim: Sim = Sim::new(forward, reverse);
    sim.add_flow(FlowSpec::new(config.clone(), data.to_vec()));
    sim.run(deadline).flows.remove(0)
}

#[cfg(test)]
mod tests {
    //! The driver checked with a toy transport of its own, stop-and-wait,
    //! so that these tests pass before any of yours is written.

    use super::*;

    /// Sends one byte at a time and waits for its ACK; resends after
    /// 100 ms.
    struct StopAndWait {
        data: Vec<u8>,
        next: usize,
        closed: bool,
        timer: Option<Time>,
        sent: Option<usize>,
    }

    fn header(flags: u8, seq: u32, ack: u32, window: u32, payload: &[u8]) -> Vec<u8> {
        let mut d = vec![1, flags, 0, 0, 0, 0, 0, 1];
        d.extend_from_slice(&seq.to_be_bytes());
        d.extend_from_slice(&ack.to_be_bytes());
        d.extend_from_slice(&window.to_be_bytes());
        d.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(payload);
        d
    }

    impl SendEnd for StopAndWait {
        fn new(_config: &Config) -> Self {
            StopAndWait {
                data: Vec::new(),
                next: 0,
                closed: false,
                timer: None,
                sent: None,
            }
        }
        fn write(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn close(&mut self) {
            self.closed = true;
        }
        fn on_datagram(&mut self, d: &[u8], _now: Time) {
            if let Some(p) = peek(d)
                && let Some(ack) = p.ack
                && ack as usize == self.next + 1
            {
                self.next += 1;
                self.sent = None;
                self.timer = None;
            }
        }
        fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>> {
            if self.sent.is_some() || self.next > self.data.len() {
                return None;
            }
            self.sent = Some(self.next);
            self.timer = Some(now + Duration::from_millis(100));
            let fin = self.next == self.data.len();
            let payload = if fin {
                vec![]
            } else {
                vec![self.data[self.next]]
            };
            Some(header(
                if fin { 2 } else { 0 },
                self.next as u32,
                0,
                0,
                &payload,
            ))
        }
        fn poll_timeout(&self) -> Option<Time> {
            self.timer
        }
        fn on_timeout(&mut self, _now: Time) {
            self.sent = None;
            self.timer = None;
        }
        fn is_done(&self) -> bool {
            self.closed && self.next == self.data.len() + 1
        }
        fn cwnd(&self) -> usize {
            1
        }
    }

    struct Echo {
        got: Vec<u8>,
        unread: Vec<u8>,
        out: Vec<Vec<u8>>,
        ended: bool,
    }

    impl ReceiveEnd for Echo {
        fn new(_config: &Config) -> Self {
            Echo {
                got: Vec::new(),
                unread: Vec::new(),
                out: Vec::new(),
                ended: false,
            }
        }
        fn on_datagram(&mut self, d: &[u8], _now: Time) {
            let Some(p) = peek(d) else { return };
            if p.seq as usize == self.got.len() && !self.ended {
                if p.fin {
                    self.ended = true;
                } else {
                    self.got.push(d[24]);
                    self.unread.push(d[24]);
                }
            }
            let ack = self.got.len() + usize::from(self.ended);
            self.out.push(header(1, 0, ack as u32, 1 << 20, &[]));
        }
        fn poll_transmit(&mut self, _now: Time) -> Option<Vec<u8>> {
            self.out.pop()
        }
        fn read(&mut self, buf: &mut [u8]) -> usize {
            let n = buf.len().min(self.unread.len());
            buf[..n].copy_from_slice(&self.unread[..n]);
            self.unread.drain(..n);
            n
        }
        fn is_finished(&self) -> bool {
            self.ended && self.unread.is_empty()
        }
    }

    #[test]
    fn stop_and_wait_takes_one_round_trip_a_byte_and_resends_what_is_lost() {
        let config = Config::default();
        let link = LinkConfig::with_delay(Duration::from_millis(10));
        let mut sim: Sim<StopAndWait, Echo> = Sim::new(
            LinkConfig {
                drop: vec![2],
                ..link.clone()
            },
            link,
        );
        sim.add_flow(FlowSpec::new(config, b"abcd".to_vec()));
        let out = sim.run(Time::from_secs(10));
        let flow = &out.flows[0];
        assert_eq!(flow.received, b"abcd");
        // Five sends (four bytes and the FIN) of 20 ms each, and one lost
        // byte that waits out the 100 ms timer before its resend.
        assert_eq!(flow.finished_at, Some(Time::from_millis(5 * 20 + 100)));
        assert_eq!(flow.segments, 6);
        assert_eq!(flow.bytes_sent, 5);
        assert_eq!(flow.retransmitted_bytes, 1);
        assert_eq!(flow.retransmitted_segments, 1);
        assert_eq!(flow.max_in_flight, 1);
        assert_eq!(flow.window_violations, 0);
        assert_eq!(flow.acks, 5);
        assert_eq!(out.forward.dropped_script, 1);
        assert_eq!(flow.read_between(Time::ZERO, Time::from_millis(25)), 1);
        assert!(flow.sender.is_none());
    }

    #[test]
    fn a_paced_reader_reads_on_its_ticks_and_a_stalled_one_after_its_stall() {
        let link = LinkConfig::with_delay(Duration::from_millis(1));
        for (reader, first) in [
            (
                Reader::Paced {
                    every: Duration::from_millis(50),
                    bytes: 1,
                },
                Time::from_millis(50),
            ),
            (
                Reader::StallUntil(Time::from_millis(500)),
                Time::from_millis(500),
            ),
        ] {
            let mut sim: Sim<StopAndWait, Echo> = Sim::new(link.clone(), link.clone());
            sim.add_flow(FlowSpec {
                reader,
                ..FlowSpec::new(Config::default(), b"xyz".to_vec())
            });
            let out = sim.run(Time::from_secs(10));
            let flow = &out.flows[0];
            assert_eq!(flow.received, b"xyz");
            assert_eq!(flow.progress[0].0, first, "{reader:?}");
        }
    }

    #[test]
    fn the_deadline_stops_a_flow_that_cannot_finish() {
        let link = LinkConfig {
            loss: 1.0,
            ..LinkConfig::default()
        };
        let mut sim: Sim<StopAndWait, Echo> = Sim::new(link.clone(), link);
        sim.add_flow(FlowSpec::new(Config::default(), b"lost".to_vec()));
        let out = sim.run(Time::from_secs(2));
        assert_eq!(out.flows[0].finished_at, None);
        assert_eq!(out.end, Time::from_secs(2));
        // One send, then one every 100 ms until the deadline.
        assert_eq!(out.flows[0].segments, 21);
    }
}
