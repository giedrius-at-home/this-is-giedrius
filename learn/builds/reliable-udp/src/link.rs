//! GIVEN: a simulated link, one direction of a path. You do not write this
//! module.
//!
//! A [`Link`] carries datagrams in virtual time and does to them what a
//! real path does, by the numbers in its [`LinkConfig`] and the choices of
//! a seeded [`Rng`]: it delays them, spreads the delay (which reorders
//! them), serialises them at a rate behind a drop-tail queue, and drops,
//! duplicates and corrupts them. A test can also drop the datagrams it
//! names, by their number, and add a delay spike for a while. The same
//! configuration and seed always give the same run.
//!
//! What happens to a datagram offered at time `now`, in this order:
//!
//! 1. It gets the next number, counting from 0.
//! 2. If its number is in `drop`, it is dropped (`dropped_script`).
//! 3. With probability `loss` it is dropped (`dropped_random`).
//! 4. With a rate, it waits behind the bytes already queued. Each datagram
//!    counts its length plus [`WIRE_OVERHEAD`] bytes, the IPv4 and UDP
//!    headers. If the queue would then hold more than `queue` bytes, it
//!    is dropped (`dropped_queue`). Otherwise it leaves when the link has
//!    sent everything before it, and its own bytes take `bytes × 8 / rate`
//!    seconds.
//! 5. It arrives `delay` after it leaves, plus a uniform extra in
//!    `[0, jitter)`, plus the spike's extra if it was offered during the
//!    spike. Datagrams whose extras differ arrive out of order.
//! 6. With probability `corrupt`, one of its bits, chosen at random, is
//!    flipped on the way (`corrupted`).
//! 7. With probability `duplicate`, a second copy arrives too, with its
//!    own extra in `[0, jitter)` (`duplicated`).
//!
//! Every datagram draws its random numbers in the same order whatever
//! happens to it, so changing `loss` does not change which datagrams are
//! delayed or duplicated.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::Duration;

use crate::rng::Rng;
use crate::time::{Time, micros};

/// Bytes of IPv4 (20) and UDP (8) headers that each datagram adds on the
/// wire, counted by the rate and the queue.
pub const WIRE_OVERHEAD: usize = 28;

/// A delay added to every datagram offered in `[from, until)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spike {
    pub from: Time,
    pub until: Time,
    pub extra: Duration,
}

/// How one direction of a path behaves.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkConfig {
    /// One-way propagation delay.
    pub delay: Duration,
    /// The most extra delay added at random to each datagram.
    pub jitter: Duration,
    /// Bits a second the link sends, or `None` for no limit (and no queue).
    pub rate: Option<u64>,
    /// Bytes the queue in front of a rate-limited link holds.
    pub queue: usize,
    /// Probability that a datagram is lost.
    pub loss: f64,
    /// Probability that a datagram arrives twice.
    pub duplicate: f64,
    /// Probability that one bit of a datagram is flipped.
    pub corrupt: f64,
    /// Numbers of datagrams to drop, counting from 0 in the order offered.
    pub drop: Vec<u64>,
    /// A delay spike.
    pub spike: Option<Spike>,
    /// The seed of the link's generator.
    pub seed: u64,
}

impl Default for LinkConfig {
    /// A perfect link: 10 ms one way, no limit, nothing lost.
    fn default() -> LinkConfig {
        LinkConfig {
            delay: Duration::from_millis(10),
            jitter: Duration::ZERO,
            rate: None,
            queue: 64 * 1024,
            loss: 0.0,
            duplicate: 0.0,
            corrupt: 0.0,
            drop: Vec::new(),
            spike: None,
            seed: 1,
        }
    }
}

impl LinkConfig {
    /// A perfect link with this one-way delay.
    pub fn with_delay(delay: Duration) -> LinkConfig {
        LinkConfig {
            delay,
            ..LinkConfig::default()
        }
    }
}

/// What a link did, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkStats {
    pub offered: u64,
    pub offered_bytes: u64,
    pub dropped_script: u64,
    pub dropped_random: u64,
    pub dropped_queue: u64,
    pub duplicated: u64,
    pub corrupted: u64,
    pub delivered: u64,
}

impl LinkStats {
    /// Datagrams dropped for any reason.
    pub fn dropped(&self) -> u64 {
        self.dropped_script + self.dropped_random + self.dropped_queue
    }
}

/// A datagram on its way.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct InFlight {
    at: Time,
    order: u64,
    flow: usize,
    corrupted: bool,
    bytes: Vec<u8>,
}

/// A datagram that has arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    /// The flow the sender tagged it with.
    pub flow: usize,
    /// Whether the link flipped a bit of it.
    pub corrupted: bool,
    pub bytes: Vec<u8>,
}

/// One direction of a simulated path.
#[derive(Debug)]
pub struct Link {
    config: LinkConfig,
    rng: Rng,
    queue: BinaryHeap<Reverse<InFlight>>,
    /// When the link has sent everything offered so far.
    busy_until: Time,
    order: u64,
    stats: LinkStats,
}

impl Link {
    pub fn new(config: LinkConfig) -> Link {
        let rng = Rng::new(config.seed);
        Link {
            config,
            rng,
            queue: BinaryHeap::new(),
            busy_until: Time::ZERO,
            order: 0,
            stats: LinkStats::default(),
        }
    }

    pub fn config(&self) -> &LinkConfig {
        &self.config
    }

    pub fn stats(&self) -> LinkStats {
        self.stats
    }

    /// Offers a datagram of `flow` at `now`.
    pub fn send(&mut self, now: Time, flow: usize, bytes: Vec<u8>) {
        let number = self.stats.offered;
        self.stats.offered += 1;
        self.stats.offered_bytes += bytes.len() as u64;
        // The draws, always all of them and in this order.
        let lost = self.rng.chance(self.config.loss);
        let jitter = self.draw_jitter();
        let flip = self.rng.chance(self.config.corrupt);
        let bit = self.rng.below(bytes.len() as u64 * 8);
        let twice = self.rng.chance(self.config.duplicate);
        let jitter_twice = self.draw_jitter();

        if self.config.drop.contains(&number) {
            self.stats.dropped_script += 1;
            return;
        }
        if lost {
            self.stats.dropped_random += 1;
            return;
        }
        let leaves = match self.config.rate {
            None => now,
            Some(rate) => {
                let wire = (bytes.len() + WIRE_OVERHEAD) as u64;
                let start = self.busy_until.max(now);
                let backlog = micros(start - now).saturating_mul(rate) / 8_000_000;
                if backlog + wire > self.config.queue as u64 {
                    self.stats.dropped_queue += 1;
                    return;
                }
                let sending = Duration::from_micros((wire * 8_000_000).div_ceil(rate.max(1)));
                self.busy_until = start + sending;
                self.busy_until
            }
        };
        let mut at = leaves + self.config.delay;
        if let Some(spike) = self.config.spike
            && now >= spike.from
            && now < spike.until
        {
            at += spike.extra;
        }
        let mut bytes = bytes;
        let corrupted = flip && !bytes.is_empty();
        if corrupted {
            let bit = usize::try_from(bit).unwrap_or(0);
            bytes[bit / 8] ^= 1 << (bit % 8);
            self.stats.corrupted += 1;
        }
        if twice {
            self.stats.duplicated += 1;
            self.push(at + jitter_twice, flow, corrupted, bytes.clone());
        }
        self.push(at + jitter, flow, corrupted, bytes);
    }

    fn draw_jitter(&mut self) -> Duration {
        Duration::from_micros(self.rng.below(micros(self.config.jitter)))
    }

    fn push(&mut self, at: Time, flow: usize, corrupted: bool, bytes: Vec<u8>) {
        self.order += 1;
        self.queue.push(Reverse(InFlight {
            at,
            order: self.order,
            flow,
            corrupted,
            bytes,
        }));
    }

    /// When the next datagram arrives, if any is on its way.
    pub fn next_arrival(&self) -> Option<Time> {
        self.queue.peek().map(|Reverse(d)| d.at)
    }

    /// The next datagram that has arrived by `now`, earliest first (and in
    /// the order offered among equal times).
    pub fn arrive(&mut self, now: Time) -> Option<Arrival> {
        if self.next_arrival()? > now {
            return None;
        }
        let Reverse(d) = self.queue.pop()?;
        self.stats.delivered += 1;
        Some(Arrival {
            flow: d.flow,
            corrupted: d.corrupted,
            bytes: d.bytes,
        })
    }

    /// Datagrams still on their way.
    pub fn in_transit(&self) -> usize {
        self.queue.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(link: &mut Link) -> Vec<(Time, Vec<u8>)> {
        let mut out = Vec::new();
        while let Some(t) = link.next_arrival() {
            let a = link.arrive(t).unwrap();
            out.push((t, a.bytes));
        }
        out
    }

    #[test]
    fn a_perfect_link_delays_every_datagram_by_its_delay_in_order() {
        let mut link = Link::new(LinkConfig::with_delay(Duration::from_millis(25)));
        for i in 0..5u8 {
            link.send(Time::from_millis(u64::from(i)), 0, vec![i; 10]);
        }
        assert_eq!(link.arrive(Time::from_millis(24)), None);
        let got = drain(&mut link);
        assert_eq!(got.len(), 5);
        for (i, (t, bytes)) in got.iter().enumerate() {
            assert_eq!(*t, Time::from_millis(25 + i as u64));
            assert_eq!(bytes, &vec![i as u8; 10]);
        }
        assert_eq!(link.stats().delivered, 5);
        assert_eq!(link.stats().dropped(), 0);
    }

    #[test]
    fn the_script_drops_exactly_the_datagrams_it_names() {
        let mut link = Link::new(LinkConfig {
            drop: vec![1, 3],
            ..LinkConfig::default()
        });
        for i in 0..5u8 {
            link.send(Time::ZERO, 0, vec![i]);
        }
        let got: Vec<u8> = drain(&mut link).into_iter().map(|(_, b)| b[0]).collect();
        assert_eq!(got, [0, 2, 4]);
        assert_eq!(link.stats().dropped_script, 2);
    }

    #[test]
    fn random_loss_drops_about_its_share_and_the_seed_repeats_it() {
        let run = |seed| {
            let mut link = Link::new(LinkConfig {
                loss: 0.1,
                seed,
                ..LinkConfig::default()
            });
            for i in 0..10_000u32 {
                link.send(Time::ZERO, 0, i.to_be_bytes().to_vec());
            }
            drain(&mut link)
                .into_iter()
                .map(|(_, b)| b)
                .collect::<Vec<_>>()
        };
        let a = run(5);
        // 10% of 10 000 is 1 000, with a standard deviation of 30.
        assert!((8_900..9_100).contains(&a.len()), "{} arrived", a.len());
        assert_eq!(a, run(5));
        assert_ne!(a, run(6));
    }

    #[test]
    fn a_rate_serialises_datagrams_and_a_full_queue_drops_them() {
        // 8 Mb/s: 1 000 bytes (972 + 28) take 1 ms. The queue holds 3 000
        // bytes.
        let mut link = Link::new(LinkConfig {
            delay: Duration::ZERO,
            rate: Some(8_000_000),
            queue: 3_000,
            ..LinkConfig::default()
        });
        for _ in 0..6 {
            link.send(Time::ZERO, 0, vec![0; 972]);
        }
        let times: Vec<Time> = drain(&mut link).into_iter().map(|(t, _)| t).collect();
        // The first leaves at 1 ms with an empty queue; each next one
        // finds one more behind; the fourth would make 4 000 > 3 000.
        assert_eq!(
            times,
            [
                Time::from_millis(1),
                Time::from_millis(2),
                Time::from_millis(3)
            ]
        );
        assert_eq!(link.stats().dropped_queue, 3);
        // Later, the queue has drained.
        link.send(Time::from_millis(10), 0, vec![0; 972]);
        assert_eq!(link.next_arrival(), Some(Time::from_millis(11)));
    }

    #[test]
    fn jitter_reorders_duplicates_copy_and_corruption_flips_one_bit() {
        let mut link = Link::new(LinkConfig {
            jitter: Duration::from_millis(20),
            duplicate: 0.5,
            corrupt: 0.5,
            seed: 9,
            ..LinkConfig::default()
        });
        for i in 0..200u32 {
            link.send(Time::from_millis(u64::from(i)), 0, i.to_be_bytes().to_vec());
        }
        let stats = link.stats();
        let mut out_of_order = 0;
        let mut flipped = 0;
        let mut last = 0u32;
        while let Some(t) = link.next_arrival() {
            let a = link.arrive(t).unwrap();
            let n = u32::from_be_bytes(a.bytes.clone().try_into().unwrap());
            if a.corrupted {
                flipped += 1;
            } else {
                if n < last {
                    out_of_order += 1;
                }
                last = last.max(n);
            }
        }
        assert!(out_of_order > 10, "{out_of_order} out of order");
        assert!(stats.duplicated > 60 && stats.corrupted > 60, "{stats:?}");
        // A corrupted datagram that is also duplicated arrives corrupted
        // twice.
        assert!(flipped >= stats.corrupted && flipped <= 2 * stats.corrupted);
        assert_eq!(link.stats().delivered, 200 + stats.duplicated);
    }

    #[test]
    fn a_spike_delays_only_what_is_offered_during_it() {
        let mut link = Link::new(LinkConfig {
            spike: Some(Spike {
                from: Time::from_millis(100),
                until: Time::from_millis(200),
                extra: Duration::from_millis(500),
            }),
            ..LinkConfig::default()
        });
        link.send(Time::from_millis(99), 0, vec![1]);
        link.send(Time::from_millis(100), 0, vec![2]);
        link.send(Time::from_millis(200), 0, vec![3]);
        let got: Vec<(Time, u8)> = drain(&mut link)
            .into_iter()
            .map(|(t, b)| (t, b[0]))
            .collect();
        assert_eq!(
            got,
            [
                (Time::from_millis(109), 1),
                (Time::from_millis(210), 3),
                (Time::from_millis(610), 2)
            ]
        );
    }
}
