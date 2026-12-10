//! Milestone 4: a topic of partitions, with retention and compaction.
//!
//! A topic is P logs, its **partitions**, each in a folder of its own
//! named `<topic>-<partition>`: `checkins-0`, `checkins-1`, … (the lesson
//! *Partitions, offsets and consumer groups*). A record with a key goes
//! to the partition Kafka's default partitioner would choose, so the
//! records of one key stay in one partition, in order:
//!
//! ```text
//! partition = (murmur2(key) & 0x7fffffff) % P
//! ```
//!
//! [`murmur2`] is Kafka's `Utils.murmur2`: MurmurHash2, 32 bits, seed
//! `0x9747b28c`, over the key's bytes. The `& 0x7fffffff` is Kafka's
//! `toPositive`, which clears the sign bit. `murmur2(b"foobar")` is
//! −790332482.
//!
//! A record without a key goes to the partitions in turn, starting at 0
//! when the topic is opened: the first keyless record of a [`Topic::send`]
//! to partition 0, the next to 1, and so on round, across calls; a
//! record with a key does not move the turn. (Kafka's
//! producer is stickier: it fills a batch for one partition before it
//! moves on. Round robin is simpler and spreads the records as evenly.)

use std::sync::Arc;

use crate::error::Error;
use crate::log::{Log, LogConfig};
use crate::record::{Batch, Record};
use crate::storage::Storage;

/// A topic's partitions and what its logs keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopicConfig {
    /// The number of partitions, at least 1.
    pub partitions: u32,
    /// The configuration of every partition's log.
    pub log: LogConfig,
    /// Retention by age, for [`Log::delete_old`]; `None` keeps for ever.
    pub retention_ms: Option<i64>,
    /// Retention by size, for each partition; `None` for no limit.
    pub retention_bytes: Option<u64>,
    /// Whether [`Topic::clean`] compacts the partitions.
    pub compact: bool,
    /// How long a tombstone stays after it is the last record of its key,
    /// for [`Log::compact`]. Kafka's `delete.retention.ms` is a day.
    pub delete_retention_ms: i64,
}

impl Default for TopicConfig {
    /// One partition of a default log, kept for ever, not compacted, and
    /// a day for tombstones.
    fn default() -> TopicConfig {
        TopicConfig {
            partitions: 1,
            log: LogConfig::default(),
            retention_ms: None,
            retention_bytes: None,
            compact: false,
            delete_retention_ms: 86_400_000,
        }
    }
}

/// Kafka's `Utils.murmur2` of `data`.
pub fn murmur2(data: &[u8]) -> i32 {
    const M: u32 = 0x5bd1_e995;
    const R: u32 = 24;
    let mut h: u32 = 0x9747_b28c ^ data.len() as u32;
    let (blocks, tail) = data.as_chunks::<4>();
    for block in blocks {
        let mut k = u32::from_le_bytes(*block);
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
    }
    // The last one to three bytes, as Java's switch falls through.
    if tail.len() == 3 {
        h ^= u32::from(tail[2]) << 16;
    }
    if tail.len() >= 2 {
        h ^= u32::from(tail[1]) << 8;
    }
    if !tail.is_empty() {
        h ^= u32::from(tail[0]);
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h as i32
}

/// The partition of `key` in a topic of `partitions` partitions.
pub fn partition_for(key: &[u8], partitions: u32) -> u32 {
    (murmur2(key) & 0x7fff_ffff) as u32 % partitions
}

/// A topic: its name, its partitions' logs and its configuration.
pub struct Topic {
    name: String,
    config: TopicConfig,
    logs: Vec<Log>,
    /// The partition the next record without a key goes to.
    next_keyless: u32,
}

impl Topic {
    /// Opens the topic `name` in `storage`, each partition's log in its
    /// folder, recovered as [`Log::open`] recovers.
    ///
    /// # Errors
    ///
    /// What [`Log::open`] answers.
    pub fn open(
        storage: Arc<dyn Storage>,
        name: &str,
        config: TopicConfig,
    ) -> Result<Topic, Error> {
        let logs = (0..config.partitions)
            .map(|p| Log::open(Arc::clone(&storage), &format!("{name}-{p}"), config.log))
            .collect::<Result<Vec<Log>, Error>>()?;
        Ok(Topic {
            name: name.to_owned(),
            config,
            logs,
            next_keyless: 0,
        })
    }

    /// The topic's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of partitions.
    pub fn partitions(&self) -> u32 {
        self.config.partitions
    }

    /// Sends `records` as a producer would: each to its partition, and
    /// the records of each partition appended as one batch, in the order
    /// they came, partitions in ascending order. Answers, for each record
    /// in the order given, its partition and its offset.
    ///
    /// # Errors
    ///
    /// What [`Log::append`] answers. An error leaves the partitions
    /// already appended to as they are.
    pub fn send(&mut self, records: Vec<Record>) -> Result<Vec<(u32, u64)>, Error> {
        let partitions = self.config.partitions;
        let mut batches: Vec<Vec<Record>> = vec![Vec::new(); partitions as usize];
        // Each record's partition and its place in that partition's batch.
        let mut placed = Vec::with_capacity(records.len());
        for record in records {
            let partition = match &record.key {
                Some(key) => partition_for(key, partitions),
                None => {
                    let partition = self.next_keyless;
                    self.next_keyless = (partition + 1) % partitions;
                    partition
                }
            };
            let batch = &mut batches[partition as usize];
            placed.push((partition, batch.len() as u64));
            batch.push(record);
        }
        let mut bases = vec![0; partitions as usize];
        for (partition, batch) in batches.iter().enumerate() {
            if !batch.is_empty() {
                bases[partition] = self.logs[partition].append(batch)?;
            }
        }
        Ok(placed
            .into_iter()
            .map(|(partition, at)| (partition, bases[partition as usize] + at))
            .collect())
    }

    /// The log of partition `partition`. Panics if there is no such
    /// partition.
    pub fn log(&self, partition: u32) -> &Log {
        &self.logs[partition as usize]
    }

    /// The log of partition `partition`, to append to or clean.
    pub fn log_mut(&mut self, partition: u32) -> &mut Log {
        &mut self.logs[partition as usize]
    }

    /// [`Log::read`] on partition `partition`.
    ///
    /// # Errors
    ///
    /// What [`Log::read`] answers.
    pub fn read(&self, partition: u32, from: u64, max_bytes: u64) -> Result<Vec<Batch>, Error> {
        self.log(partition).read(from, max_bytes)
    }

    /// Applies the configuration's retention to every partition, at time
    /// `now_ms`, and then, if the topic is compacted, compacts every
    /// partition.
    ///
    /// # Errors
    ///
    /// What [`Log::delete_old`] and [`Log::compact`] answer.
    pub fn clean(&mut self, now_ms: i64) -> Result<(), Error> {
        let config = self.config;
        for log in &mut self.logs {
            log.delete_old(now_ms, config.retention_ms, config.retention_bytes)?;
            if config.compact {
                log.compact(now_ms, config.delete_retention_ms)?;
            }
        }
        Ok(())
    }
}
