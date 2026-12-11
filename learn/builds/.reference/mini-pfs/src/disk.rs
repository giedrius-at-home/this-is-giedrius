//! GIVEN: the simulated disk under each storage server. You do not write
//! this module.
//!
//! A disk holds **blocks**: for each object (an inode and an object number)
//! its bytes in blocks of [`BLOCK`] bytes, block `b` holding the object's
//! bytes `b × BLOCK` to `(b + 1) × BLOCK`. A block is stored as a **blob**,
//! a byte string the storage server chose (milestone 4 says what yours
//! holds: the block's bytes and their CRC-32), and beside it its
//! **version**, a `u64` the server gives with every write (milestone 5
//! says what it means). A block never written is absent, version 0: the
//! hole of a sparse file. The versions are also kept in the server's
//! memory, as a real server keeps an index: [`Disk::version`] and
//! [`Disk::versions`] cost no I/O.
//!
//! Every call is one I/O. It takes the disk's per-operation cost plus its
//! bytes at the disk's bandwidth, after the I/Os before it: one queue,
//! first come first served, like a disk with a queue depth of one. Each
//! call gives the time its I/O is done.
//!
//! A write changes the blocks at once, so that a read after it sees them,
//! but they are **durable** only from the time the write is done. If the
//! server loses power before that ([`Disk::crash`]), the write is undone:
//! an acknowledgement sent before a write was done can be a lie. The
//! driver and the tests also damage blocks ([`Disk::damage`]: a bit flips
//! where it lies, as on a real disk, and nothing reports it) and replace a
//! disk by an empty one ([`Disk::wipe`]). A replaced disk is **blank**
//! until the driver marks it whole again ([`Disk::label`]): a server that
//! starts on a blank disk knows that the absence of a block there proves
//! nothing, except for an object a rebuild confirmed on it since
//! ([`Disk::vouch`]): that object the disk holds whole, whatever happened
//! to the others.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::time::{Time, transfer_time};

/// The bytes of an object in one block, and the most one blob holds before
/// the server's own additions.
pub const BLOCK: u64 = 64 * 1024;

/// Which block: of which object, of which file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockKey {
    pub inode: u64,
    pub object: u16,
    pub block: u64,
}

/// A disk's speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskConfig {
    /// Bytes a second, read or written.
    pub bandwidth: u64,
    /// The fixed cost of every I/O, before its bytes.
    pub op_cost: Duration,
}

impl Default for DiskConfig {
    /// 500 MB/s and 100 µs an I/O: a SATA SSD, roughly, or a small array
    /// of disks behind one target.
    fn default() -> DiskConfig {
        DiskConfig {
            bandwidth: 500_000_000,
            op_cost: Duration::from_micros(100),
        }
    }
}

/// What a disk has done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskStats {
    pub reads: u64,
    pub writes: u64,
    pub bytes_read: u64,
    pub bytes_written: u64,
    /// The time spent on I/O.
    pub busy: Duration,
}

/// A block as the disk holds it: its blob and its version.
pub type Stored = (Vec<u8>, u64);

/// A write not yet durable: what each block held before it.
#[derive(Clone, Debug)]
struct Pending {
    done: Time,
    before: Vec<(BlockKey, Option<Stored>)>,
}

/// One simulated disk.
#[derive(Clone, Debug)]
pub struct Disk {
    config: DiskConfig,
    blocks: BTreeMap<BlockKey, Stored>,
    free: Time,
    pending: Vec<Pending>,
    stats: DiskStats,
    blank: bool,
    /// Objects a rebuild confirmed since the disk was replaced.
    vouched: BTreeSet<(u64, u16)>,
}

impl Disk {
    pub fn new(config: DiskConfig) -> Disk {
        Disk {
            config,
            blocks: BTreeMap::new(),
            free: Time::ZERO,
            pending: Vec::new(),
            stats: DiskStats::default(),
            blank: false,
            vouched: BTreeSet::new(),
        }
    }

    pub fn config(&self) -> DiskConfig {
        self.config
    }

    /// Queues an I/O of `bytes` at `now` and gives the time it is done.
    fn io(&mut self, bytes: u64, now: Time) -> Time {
        let start = now.max(self.free);
        let cost = self.config.op_cost + transfer_time(bytes, self.config.bandwidth);
        self.free = start + cost;
        self.stats.busy += cost;
        self.free
    }

    /// One read of `count` consecutive blocks of an object, from block
    /// `first`: the blob and version of each, or `None` for a block never
    /// written, and the time the read is done.
    pub fn read(
        &mut self,
        inode: u64,
        object: u16,
        first: u64,
        count: u64,
        now: Time,
    ) -> (Vec<Option<Stored>>, Time) {
        let blobs: Vec<Option<Stored>> = (first..first.saturating_add(count))
            .map(|block| {
                self.blocks
                    .get(&BlockKey {
                        inode,
                        object,
                        block,
                    })
                    .cloned()
            })
            .collect();
        let bytes: u64 = blobs.iter().flatten().map(|b| b.0.len() as u64).sum();
        self.stats.reads += 1;
        self.stats.bytes_read += bytes;
        (blobs, self.io(bytes, now))
    }

    /// One write of consecutive blocks of an object, from block `first`,
    /// each replaced by its blob and version; gives the time the write is
    /// done and durable.
    pub fn write(
        &mut self,
        inode: u64,
        object: u16,
        first: u64,
        blobs: Vec<Stored>,
        now: Time,
    ) -> Time {
        let bytes: u64 = blobs.iter().map(|b| b.0.len() as u64).sum();
        self.stats.writes += 1;
        self.stats.bytes_written += bytes;
        let done = self.io(bytes, now);
        let mut before = Vec::with_capacity(blobs.len());
        for (block, blob) in (first..).zip(blobs) {
            let key = BlockKey {
                inode,
                object,
                block,
            };
            before.push((key, self.blocks.insert(key, blob)));
        }
        self.pending.push(Pending { done, before });
        done
    }

    /// One read of the last block an object has, the one with the highest
    /// number: its number and blob, or `None` if the object has no block.
    pub fn last_block(
        &mut self,
        inode: u64,
        object: u16,
        now: Time,
    ) -> (Option<(u64, Vec<u8>)>, Time) {
        let from = BlockKey {
            inode,
            object,
            block: 0,
        };
        let to = BlockKey {
            inode,
            object,
            block: u64::MAX,
        };
        let last = self
            .blocks
            .range(from..=to)
            .next_back()
            .map(|(key, blob)| (key.block, blob.0.clone()));
        let bytes = last.as_ref().map_or(0, |(_, blob)| blob.len() as u64);
        self.stats.reads += 1;
        self.stats.bytes_read += bytes;
        (last, self.io(bytes, now))
    }

    /// Power lost at `now`: every write not done by then is undone, the
    /// latest first, and the queue is emptied.
    pub fn crash(&mut self, now: Time) {
        while let Some(pending) = self.pending.pop() {
            if pending.done <= now {
                continue;
            }
            for (key, old) in pending.before.into_iter().rev() {
                match old {
                    Some(blob) => self.blocks.insert(key, blob),
                    None => self.blocks.remove(&key),
                };
            }
        }
        self.free = self.free.min(now);
    }

    /// The disk replaced by a new, empty one of the same speed: blank.
    pub fn wipe(&mut self) {
        self.blocks.clear();
        self.pending.clear();
        self.blank = true;
        self.vouched.clear();
    }

    /// Whether the disk was replaced and not yet marked whole again.
    pub fn blank(&self) -> bool {
        self.blank
    }

    /// Marks a replaced disk whole again: the driver does it once a
    /// rebuild has put back everything the target should hold.
    pub fn label(&mut self) {
        self.blank = false;
    }

    /// Records that a rebuild confirmed an object on this disk: it holds
    /// the object whole, across a drop and a restore, even while the disk
    /// is still blank for other objects.
    pub fn vouch(&mut self, inode: u64, object: u16) {
        if self.blank {
            self.vouched.insert((inode, object));
        }
    }

    /// Whether the disk can say what it holds of an object: it is not
    /// blank, or a rebuild confirmed the object on it since it was.
    pub fn vouches(&self, inode: u64, object: u16) -> bool {
        !self.blank || self.vouched.contains(&(inode, object))
    }

    /// A block's version as it stands: 0 for a block never written.
    pub fn version(&self, key: BlockKey) -> u64 {
        self.blocks.get(&key).map_or(0, |b| b.1)
    }

    /// The version of every block of an object, from block 0 to its last
    /// (0 for a hole); empty for an object with no block.
    pub fn versions(&self, inode: u64, object: u16) -> Vec<u64> {
        let from = BlockKey {
            inode,
            object,
            block: 0,
        };
        let to = BlockKey {
            inode,
            object,
            block: u64::MAX,
        };
        let mut out = Vec::new();
        for (key, (_, version)) in self.blocks.range(from..=to) {
            out.resize(key.block as usize, 0);
            out.push(*version);
        }
        out
    }

    /// Flips bit `bit` of a block's blob (counted from the first byte's
    /// lowest bit, modulo the blob's length in bits), silently. False if
    /// there is no such block.
    pub fn damage(&mut self, key: BlockKey, bit: u64) -> bool {
        match self.blocks.get_mut(&key).map(|b| &mut b.0) {
            Some(blob) if !blob.is_empty() => {
                let bit = bit % (blob.len() as u64 * 8);
                blob[(bit / 8) as usize] ^= 1 << (bit % 8);
                true
            }
            _ => false,
        }
    }

    /// Each pair of neighbouring blocks of an object (0 and 1, 2 and 3, …
    /// of the blocks it has) trade places at this one moment, each keeping
    /// its blob and version, silently, so that every block's CRC still
    /// passes.
    pub fn misdirect(&mut self) {
        for pair in self.keys().chunks(2) {
            if let [a, b] = pair
                && (a.inode, a.object) == (b.inode, b.object)
                && let (Some(x), Some(y)) = (self.blocks.remove(a), self.blocks.remove(b))
            {
                self.blocks.insert(*a, y);
                self.blocks.insert(*b, x);
            }
        }
    }

    /// A block's blob as it stands, if it has one, whether durable or not.
    pub fn peek(&self, key: BlockKey) -> Option<&[u8]> {
        self.blocks.get(&key).map(|b| b.0.as_slice())
    }

    /// A block's blob if it would survive a power cut at `now`: there is
    /// no write of it still in progress.
    pub fn durable(&self, key: BlockKey, now: Time) -> Option<&[u8]> {
        let in_flight = self
            .pending
            .iter()
            .any(|p| p.done > now && p.before.iter().any(|(k, _)| *k == key));
        if in_flight { None } else { self.peek(key) }
    }

    /// Every block's key, in order.
    pub fn keys(&self) -> Vec<BlockKey> {
        self.blocks.keys().copied().collect()
    }

    /// The bytes of every blob together.
    pub fn used(&self) -> u64 {
        self.blocks.values().map(|b| b.0.len() as u64).sum()
    }

    pub fn stats(&self) -> DiskStats {
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(block: u64) -> BlockKey {
        BlockKey {
            inode: 7,
            object: 1,
            block,
        }
    }

    #[test]
    fn every_io_pays_its_cost_and_its_bytes_in_turn() {
        let mut disk = Disk::new(DiskConfig::default());
        // 100 µs + 1 000 000 bytes at 500 MB/s (2 ms).
        let done = disk.write(
            7,
            1,
            0,
            vec![(vec![1; 500_000], 1), (vec![2; 500_000], 1)],
            Time::ZERO,
        );
        assert_eq!(done, Time::from_micros(2_100));
        // Queued behind it: 100 µs and the 500 000 bytes of block 1 (1 ms);
        // block 2 was never written and costs nothing but the I/O.
        let (blobs, done) = disk.read(7, 1, 1, 2, Time::ZERO);
        assert_eq!(done, Time::from_micros(3_200));
        assert_eq!(blobs[0], Some((vec![2u8; 500_000], 1)));
        assert_eq!(blobs[1], None);
        let stats = disk.stats();
        assert_eq!((stats.reads, stats.writes), (1, 1));
        assert_eq!(stats.bytes_written, 1_000_000);
        assert_eq!(stats.bytes_read, 500_000);
    }

    #[test]
    fn a_crash_undoes_what_was_not_done() {
        let mut disk = Disk::new(DiskConfig::default());
        let first = disk.write(7, 1, 0, vec![(b"old".to_vec(), 1)], Time::ZERO);
        let second = disk.write(7, 1, 0, vec![(b"new".to_vec(), 2)], first);
        disk.write(7, 1, 1, vec![(b"more".to_vec(), 3)], first);
        assert_eq!(disk.peek(key(0)), Some(&b"new"[..]));
        assert_eq!(disk.durable(key(0), first), None);
        assert_eq!(disk.durable(key(0), second), Some(&b"new"[..]));
        disk.crash(first);
        assert_eq!(disk.peek(key(0)), Some(&b"old"[..]));
        assert_eq!(disk.version(key(0)), 1);
        assert_eq!(disk.peek(key(1)), None);
        assert_eq!(disk.keys(), [key(0)]);
    }

    #[test]
    fn the_last_block_and_damage() {
        let mut disk = Disk::new(DiskConfig::default());
        assert_eq!(disk.last_block(7, 1, Time::ZERO).0, None);
        disk.write(7, 1, 3, vec![(vec![0; 10], 4)], Time::ZERO);
        disk.write(7, 1, 1, vec![(vec![0; 20], 5)], Time::ZERO);
        disk.write(7, 2, 9, vec![(vec![0; 30], 6)], Time::ZERO);
        assert_eq!(disk.versions(7, 1), [0, 5, 0, 4]);
        assert_eq!(disk.versions(7, 3), [0u64; 0]);
        let (last, _) = disk.last_block(7, 1, Time::ZERO);
        assert_eq!(last, Some((3, vec![0; 10])));
        assert!(disk.damage(key(3), 8 * 4 + 2));
        assert_eq!(disk.peek(key(3)).unwrap()[4], 4);
        assert!(!disk.damage(key(5), 0));
        assert_eq!(disk.used(), 60);
        assert!(!disk.blank());
        disk.wipe();
        assert_eq!(disk.used(), 0);
        assert!(disk.blank());
        assert!(!disk.vouches(7, 1));
        disk.vouch(7, 1);
        assert!(disk.vouches(7, 1) && !disk.vouches(7, 3));
        disk.label();
        assert!(!disk.blank() && disk.vouches(7, 3));
        disk.wipe();
        assert!(!disk.vouches(7, 1));
    }
}
