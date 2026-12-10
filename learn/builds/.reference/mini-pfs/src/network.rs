//! GIVEN: the simulated network. You do not write this module.
//!
//! Every machine of the cluster has one network card ([`Addr`] names the
//! machine) with a bandwidth in bytes a second, the same each way, and
//! every pair of machines is one latency apart. A frame of `len` bytes sent
//! at time `at`:
//!
//! 1. leaves the sender's card when the frames the card sent before it have
//!    left, taking `len / bandwidth` of the sender;
//! 2. reaches the receiver one latency after its last byte left;
//! 3. is in only when the receiver's card has taken it in too, at the
//!    receiver's bandwidth, from when its first byte arrived or the card
//!    finished the frames before it, whichever is later.
//!
//! So a client reading from eight servers at once is limited by its own
//! card, eight servers sending to one client queue at the client's card
//! (incast), and a server answering many clients queues at its own. There
//! is no loss, no switch and no congestion control: the network is a
//! model of the cards' bandwidth and the wire's latency, nothing more.
//! Damage to frames, and dropping a machine, are the driver's
//! (`cluster.rs`).

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::time::{Time, transfer_time};

/// A machine of the cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Addr {
    /// The metadata server.
    Mds,
    /// The storage server holding the target of this number.
    Storage(u16),
    /// A client.
    Client(u16),
}

impl fmt::Display for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Addr::Mds => write!(f, "mds"),
            Addr::Storage(t) => write!(f, "storage {t}"),
            Addr::Client(c) => write!(f, "client {c}"),
        }
    }
}

/// The network's numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetConfig {
    /// One way, between any two machines.
    pub latency: Duration,
    /// Bytes a second of each client's card.
    pub client_link: u64,
    /// Bytes a second of each storage server's card.
    pub server_link: u64,
    /// Bytes a second of the metadata server's card.
    pub mds_link: u64,
}

impl Default for NetConfig {
    /// 90 µs one way and 10 Gb/s (1.25 GB/s) cards everywhere: a create
    /// then takes two latencies and the metadata server's 20 µs, 200 µs
    /// in all, as in the lesson on parallel filesystems.
    fn default() -> NetConfig {
        NetConfig {
            latency: Duration::from_micros(90),
            client_link: 1_250_000_000,
            server_link: 1_250_000_000,
            mds_link: 1_250_000_000,
        }
    }
}

#[derive(Clone, Debug)]
struct Card {
    bandwidth: u64,
    tx_free: Time,
    rx_free: Time,
    sent: u64,
    received: u64,
}

/// The cards of every machine, and the time each is next free.
#[derive(Clone, Debug)]
pub struct Network {
    latency: Duration,
    cards: BTreeMap<Addr, Card>,
}

impl Network {
    /// One metadata server, `targets` storage servers and `clients`
    /// clients.
    pub fn new(config: NetConfig, targets: u16, clients: u16) -> Network {
        let card = |bandwidth| Card {
            bandwidth,
            tx_free: Time::ZERO,
            rx_free: Time::ZERO,
            sent: 0,
            received: 0,
        };
        let mut cards = BTreeMap::new();
        cards.insert(Addr::Mds, card(config.mds_link));
        for t in 0..targets {
            cards.insert(Addr::Storage(t), card(config.server_link));
        }
        for c in 0..clients {
            cards.insert(Addr::Client(c), card(config.client_link));
        }
        Network {
            latency: config.latency,
            cards,
        }
    }

    /// Sends `len` bytes from `from` to `to`, no earlier than `at`, and
    /// gives the time the last byte is in at `to`.
    ///
    /// # Panics
    ///
    /// If either machine is not in the network.
    pub fn transmit(&mut self, from: Addr, to: Addr, len: usize, at: Time) -> Time {
        let len = len as u64;
        let sender = self
            .cards
            .get_mut(&from)
            .expect("the sender is a machine of the network");
        let start = at.max(sender.tx_free);
        let left = start + transfer_time(len, sender.bandwidth);
        sender.tx_free = left;
        sender.sent += len;
        let latency = self.latency;
        let receiver = self
            .cards
            .get_mut(&to)
            .expect("the receiver is a machine of the network");
        // The first byte is at the receiver one latency after it left.
        let begins = receiver.rx_free.max(start + latency);
        let arrived = (left + latency).max(begins + transfer_time(len, receiver.bandwidth));
        receiver.rx_free = arrived;
        receiver.received += len;
        arrived
    }

    /// The bytes a machine's card has sent.
    pub fn sent(&self, addr: Addr) -> u64 {
        self.cards.get(&addr).map_or(0, |c| c.sent)
    }

    /// The bytes a machine's card has taken in.
    pub fn received(&self, addr: Addr) -> u64 {
        self.cards.get(&addr).map_or(0, |c| c.received)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ns(n: u64) -> Time {
        Time::from_nanos(n)
    }

    #[test]
    fn one_frame_takes_its_bytes_and_one_latency() {
        let mut net = Network::new(NetConfig::default(), 2, 2);
        // 1 250 bytes at 1.25 GB/s is 1 µs; then 90 µs of wire.
        let t = net.transmit(Addr::Client(0), Addr::Storage(1), 1_250, Time::ZERO);
        assert_eq!(t, ns(91_000));
        assert_eq!(net.sent(Addr::Client(0)), 1_250);
        assert_eq!(net.received(Addr::Storage(1)), 1_250);
    }

    #[test]
    fn frames_from_one_card_leave_one_after_the_other() {
        let mut net = Network::new(NetConfig::default(), 2, 1);
        let a = net.transmit(Addr::Client(0), Addr::Storage(0), 1_250_000, Time::ZERO);
        let b = net.transmit(Addr::Client(0), Addr::Storage(1), 1_250_000, Time::ZERO);
        // 1 ms each to leave the client's card.
        assert_eq!(a, ns(1_090_000));
        assert_eq!(b, ns(2_090_000));
    }

    #[test]
    fn frames_to_one_card_queue_at_it() {
        let mut net = Network::new(NetConfig::default(), 4, 1);
        let arrivals: Vec<Time> = (0..4)
            .map(|t| net.transmit(Addr::Storage(t), Addr::Client(0), 1_250_000, Time::ZERO))
            .collect();
        // All four leave their servers at 1 ms; the client's card takes one
        // a millisecond.
        assert_eq!(
            arrivals,
            [ns(1_090_000), ns(2_090_000), ns(3_090_000), ns(4_090_000)]
        );
    }

    #[test]
    fn a_slow_receiver_sets_the_pace() {
        let config = NetConfig {
            client_link: 125_000_000,
            ..NetConfig::default()
        };
        let mut net = Network::new(config, 1, 1);
        // Leaves the server in 1 ms, but takes 10 ms to come in from when
        // its first byte arrives, at 90 µs.
        let t = net.transmit(Addr::Storage(0), Addr::Client(0), 1_250_000, Time::ZERO);
        assert_eq!(t, ns(10_090_000));
    }
}
