//! Milestone 1: the event log, arrow (1) of the design: the gates append to
//! the topic `checkins`, and the writer reads it from an offset.
//!
//! The trait is the seam. [`MemLog`] is the simple implementation you write
//! now, in memory; later an adapter around your log of "A log like
//! Kafka's, and a stream processor on it" implements the same trait and
//! passes the same contract tests ([`crate::log_contract`]).

use crate::error::Error;
use crate::record::CheckIn;

/// A record read back from the log: its offset and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub offset: u64,
    pub value: Vec<u8>,
}

/// An append-only log of records in a fixed number of partitions.
///
/// The contract, which [`crate::contract::log`] checks:
///
/// - each partition's offsets start at 0 and count up by 1 with every
///   append, whatever happens in the other partitions;
/// - a record reads back byte for byte at the offset its append returned,
///   for as long as the log lives (this log keeps everything: retention is
///   the real log's business);
/// - `read(p, from, max)` returns the records at offsets `from`,
///   `from + 1`, … in order, at most `max` of them, and fewer only where the
///   partition ends; from the end offset it returns none, and from past it
///   it is [`Error::OutOfRange`];
/// - a partition that does not exist is [`Error::NoPartition`] for every
///   method that takes one.
///
/// Delivery is at least once: an append whose answer was lost and which is
/// sent again is two records. The log does not, and cannot, know.
pub trait EventLog {
    /// The number of partitions, at least 1, fixed when the log is made.
    fn partitions(&self) -> u32;

    /// Append `value` to `partition`, and return its offset.
    fn append(&mut self, partition: u32, value: &[u8]) -> Result<u64, Error>;

    /// At most `max` records of `partition` from offset `from` on.
    fn read(&self, partition: u32, from: u64, max: usize) -> Result<Vec<Entry>, Error>;

    /// The offset the next append to `partition` will get: the number of
    /// records in it.
    fn end_offset(&self, partition: u32) -> Result<u64, Error>;
}

/// The partition of a station's check-ins: `station % partitions`. Every
/// check-in of one station lands in one partition, so the order of a
/// station is kept and the order across stations is not. (Kafka hashes the
/// key with murmur2; the remainder is the build's choice, simpler and as
/// good for 400 small numbers.) `partitions` of 0 is taken as 1.
pub fn partition_for(station: u16, partitions: u32) -> u32 {
    u32::from(station) % partitions.max(1)
}

/// What a gate does: append the check-in's encoding to the partition of its
/// station, and return the partition and the offset.
pub fn produce<L: EventLog + ?Sized>(log: &mut L, event: &CheckIn) -> Result<(u32, u64), Error> {
    let partition = partition_for(event.station_id, log.partitions());
    let offset = log.append(partition, &event.encode())?;
    Ok((partition, offset))
}

/// The log in memory: one vector of records for each partition.
#[derive(Clone, Debug)]
pub struct MemLog {
    partitions: Vec<Vec<Vec<u8>>>,
}

impl MemLog {
    /// An empty log of `partitions` partitions (0 is taken as 1).
    pub fn new(partitions: u32) -> MemLog {
        MemLog {
            partitions: vec![Vec::new(); partitions.max(1) as usize],
        }
    }

    fn partition(&self, partition: u32) -> Result<&Vec<Vec<u8>>, Error> {
        self.partitions
            .get(partition as usize)
            .ok_or(Error::NoPartition(partition))
    }
}

impl EventLog for MemLog {
    fn partitions(&self) -> u32 {
        self.partitions.len() as u32
    }

    fn append(&mut self, partition: u32, value: &[u8]) -> Result<u64, Error> {
        let records = self
            .partitions
            .get_mut(partition as usize)
            .ok_or(Error::NoPartition(partition))?;
        records.push(value.to_vec());
        Ok(records.len() as u64 - 1)
    }

    fn read(&self, partition: u32, from: u64, max: usize) -> Result<Vec<Entry>, Error> {
        let records = self.partition(partition)?;
        let end = records.len() as u64;
        if from > end {
            return Err(Error::OutOfRange {
                partition,
                offset: from,
                end,
            });
        }
        Ok(records
            .iter()
            .enumerate()
            .skip(from as usize)
            .take(max)
            .map(|(offset, value)| Entry {
                offset: offset as u64,
                value: value.clone(),
            })
            .collect())
    }

    fn end_offset(&self, partition: u32) -> Result<u64, Error> {
        Ok(self.partition(partition)?.len() as u64)
    }
}
