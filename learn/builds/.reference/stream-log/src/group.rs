//! Milestone 5: consumer groups.
//!
//! A group shares the reading of one topic among its **members**: each
//! partition is read by exactly one member at a time (the lesson
//! *Partitions, offsets and consumer groups*). Here the whole group, its
//! coordinator and its members, is one value in one process, and a
//! member is a name. What is real is the rest: the assignment, the
//! rebalance, the positions, and the committed offsets in a log.
//!
//! # Assignment and rebalance
//!
//! The partitions are divided by Kafka's **range** assignor
//! ([`assign_range`]): the members in ascending order of name, P ÷ N
//! partitions each, in order, and the first P mod N members one more.
//! Every join and every leave is a **rebalance**: the generation goes up
//! by 1 (it is 0 before the first join), the partitions are divided
//! again, and every member loses its positions, as in Kafka's eager
//! protocol, where every member gives up all its partitions. A poll or a
//! commit names the generation the member knows, and one that is not the
//! current generation is refused with [`Error::StaleGeneration`]: the
//! member was too slow, and its partitions may be someone else's now.
//!
//! # Positions and committed offsets
//!
//! A member's **position** in a partition is the offset of the next
//! record it will read. The first poll of a partition after a rebalance
//! sets it to the **committed offset**, the position some member last
//! committed for it. When there is none, or when retention has deleted
//! it (it is below the log's start offset), [`OffsetReset`] decides, as
//! Kafka's `auto.offset.reset` does.
//!
//! A commit appends the member's positions to the **offsets log**, the
//! log in the folder `__consumer_offsets` of the group's storage, with
//! the default [`crate::LogConfig`], and replies when the append has
//! returned. It is one batch of one record for each partition the member
//! has a position in, in ascending order of partition:
//!
//! ```text
//! timestamp  0
//! key        "<group>/<topic>/<partition>" in UTF-8, the partition in decimal
//! value      the position, a u64, big-endian (8 bytes)
//! ```
//!
//! [`Group::open`] reads the offsets log from its start, and the last
//! record of each of its keys is that partition's committed offset;
//! records of other groups or topics are left alone. (Kafka's
//! `__consumer_offsets` is a compacted topic of 50 partitions; this one
//! is one plain log, which [`crate::Log::compact`] could keep small.)
//! Only one `Group` may have a storage's offsets log open at a time.
//!
//! # At least once
//!
//! A member that polls, processes and only then commits never loses a
//! record: if it stops between processing and committing, the member
//! that takes over its partitions starts from the last commit and
//! processes those records again. That is **at least once**, and the
//! repeats are its price.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::error::Error;
use crate::log::{Log, LogConfig};
use crate::record::{DecodeError, Record};
use crate::storage::Storage;
use crate::topic::Topic;

/// What a member's first poll of a partition does when the partition
/// has no committed offset, or one that retention has deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffsetReset {
    /// Start at the log's start offset.
    Earliest,
    /// Start at the log's next offset: only what comes from now on.
    Latest,
    /// Refuse: [`Error::NoOffset`] for a partition with no committed
    /// offset, and [`Error::OffsetOutOfRange`] for one below the log's
    /// start.
    None,
}

/// A record a poll answers, with where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub partition: u32,
    pub offset: u64,
    pub record: Record,
}

/// The range assignor: the partitions of `members` members, in the order
/// of the members' names. Member i of N gets P ÷ N partitions, one more
/// if i < P mod N, each a run that follows the previous member's: with 7
/// partitions and 3 members, `[[0, 1, 2], [3, 4], [5, 6]]`.
pub fn assign_range(members: usize, partitions: u32) -> Vec<Vec<u32>> {
    if members == 0 {
        return Vec::new();
    }
    let n = members as u32;
    let (each, extra) = (partitions / n, partitions % n);
    (0..n)
        .map(|i| {
            let first = i * each + i.min(extra);
            let count = each + u32::from(i < extra);
            (first..first + count).collect()
        })
        .collect()
}

/// A consumer group of one topic.
pub struct Group {
    group: String,
    topic: String,
    reset: OffsetReset,
    offsets: Log,
    /// In ascending order of name.
    members: Vec<String>,
    generation: u32,
    /// Each member's partitions.
    assignment: BTreeMap<String, Vec<u32>>,
    /// For each partition, the position its member has reached since
    /// the last rebalance.
    positions: Vec<Option<u64>>,
    committed: Vec<Option<u64>>,
}

/// The folder of the offsets log.
const OFFSETS: &str = "__consumer_offsets";

/// The most a poll reads from a log at once.
const READ_BYTES: u64 = 1 << 20;

impl Group {
    /// The key of a partition's committed offset.
    fn key(&self, partition: u32) -> Vec<u8> {
        format!("{}/{}/{partition}", self.group, self.topic).into_bytes()
    }

    /// Divides the partitions again, and forgets every position.
    fn rebalance(&mut self) -> u32 {
        self.generation += 1;
        let shares = assign_range(self.members.len(), self.positions.len() as u32);
        self.assignment = self.members.iter().cloned().zip(shares).collect();
        self.positions.fill(None);
        self.generation
    }

    fn check(&self, member: &str, generation: u32) -> Result<(), Error> {
        if !self.assignment.contains_key(member) {
            return Err(Error::UnknownMember(member.to_owned()));
        }
        if generation != self.generation {
            return Err(Error::StaleGeneration {
                given: generation,
                current: self.generation,
            });
        }
        Ok(())
    }

    /// Where a member that has no position in `partition` starts.
    fn start(&self, topic: &Topic, partition: u32) -> Result<u64, Error> {
        let log = topic.log(partition);
        let (start, end) = (log.start_offset(), log.next_offset());
        match (self.committed[partition as usize], self.reset) {
            (Some(offset), _) if offset >= start => Ok(offset),
            (_, OffsetReset::Earliest) => Ok(start),
            (_, OffsetReset::Latest) => Ok(end),
            (Some(offset), OffsetReset::None) => {
                Err(Error::OffsetOutOfRange { offset, start, end })
            }
            (None, OffsetReset::None) => Err(Error::NoOffset { partition }),
        }
    }
}

impl Group {
    /// Opens the group `group` of the topic named `topic`, of
    /// `partitions` partitions, with no members, and reads its committed
    /// offsets from the offsets log of `storage`.
    ///
    /// # Errors
    ///
    /// What [`Log::open`] and [`Log::read`] answer, and
    /// [`Error::Corrupt`] for a record of this group and topic whose
    /// value is not 8 bytes (with `error` a `DecodeError::Malformed`).
    pub fn open(
        storage: Arc<dyn Storage>,
        group: &str,
        topic: &str,
        partitions: u32,
        reset: OffsetReset,
    ) -> Result<Group, Error> {
        let offsets = Log::open(storage, OFFSETS, LogConfig::default())?;
        let mut group = Group {
            group: group.to_owned(),
            topic: topic.to_owned(),
            reset,
            offsets,
            members: Vec::new(),
            generation: 0,
            assignment: BTreeMap::new(),
            positions: vec![None; partitions as usize],
            committed: vec![None; partitions as usize],
        };
        let keys: BTreeMap<Vec<u8>, usize> = (0..partitions)
            .map(|p| (group.key(p), p as usize))
            .collect();
        let mut from = group.offsets.start_offset();
        while from < group.offsets.next_offset() {
            let batches = group.offsets.read(from, READ_BYTES)?;
            if batches.is_empty() {
                break;
            }
            for batch in batches {
                for (offset, record) in batch.records {
                    if offset < from {
                        continue;
                    }
                    from = offset + 1;
                    let Some(&partition) = record.key.as_ref().and_then(|key| keys.get(key)) else {
                        continue;
                    };
                    let value = record.value.unwrap_or_default();
                    let Ok(bytes) = <[u8; 8]>::try_from(&value[..]) else {
                        return Err(Error::Corrupt {
                            path: OFFSETS.to_owned(),
                            position: offset,
                            error: DecodeError::Malformed(format!(
                                "an offset of {} bytes",
                                value.len()
                            )),
                        });
                    };
                    group.committed[partition] = Some(u64::from_be_bytes(bytes));
                }
            }
        }
        Ok(group)
    }

    /// Adds `member` and rebalances; answers the new generation.
    ///
    /// # Errors
    ///
    /// [`Error::MemberExists`] when it is a member already.
    pub fn join(&mut self, member: &str) -> Result<u32, Error> {
        match self.members.binary_search_by(|m| m.as_str().cmp(member)) {
            Ok(_) => Err(Error::MemberExists(member.to_owned())),
            Err(at) => {
                self.members.insert(at, member.to_owned());
                Ok(self.rebalance())
            }
        }
    }

    /// Removes `member` and rebalances; answers the new generation. What
    /// it had not committed is lost with it.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMember`] when it is not a member.
    pub fn leave(&mut self, member: &str) -> Result<u32, Error> {
        match self.members.binary_search_by(|m| m.as_str().cmp(member)) {
            Ok(at) => {
                self.members.remove(at);
                Ok(self.rebalance())
            }
            Err(_) => Err(Error::UnknownMember(member.to_owned())),
        }
    }

    /// The current generation.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// The members, in ascending order of name.
    pub fn members(&self) -> Vec<String> {
        self.members.clone()
    }

    /// The partitions of `member`, in ascending order; none for a name
    /// that is not a member.
    pub fn assignment(&self, member: &str) -> Vec<u32> {
        self.assignment.get(member).cloned().unwrap_or_default()
    }

    /// Reads for `member`: from each of its partitions in ascending
    /// order, up to `max_records` records of that partition (not in all)
    /// from its position on, and moves the position past the last one.
    /// The messages come partition by partition, each partition's in
    /// offset order. Every poll first sets the position of each of the
    /// member's partitions that has none, as this module's documentation
    /// says, even when `max_records` is 0 or the partition has nothing to
    /// read.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMember`], then [`Error::StaleGeneration`], before
    /// anything is read; [`Error::NoOffset`] and
    /// [`Error::OffsetOutOfRange`] as [`OffsetReset::None`] says; and
    /// what [`Topic::read`] answers.
    pub fn poll(
        &mut self,
        topic: &Topic,
        member: &str,
        generation: u32,
        max_records: usize,
    ) -> Result<Vec<Message>, Error> {
        self.check(member, generation)?;
        let mut messages = Vec::new();
        for partition in self.assignment(member) {
            let mut position = match self.positions[partition as usize] {
                Some(position) => position,
                None => self.start(topic, partition)?,
            };
            let mut taken = 0;
            while taken < max_records && position < topic.log(partition).next_offset() {
                let batches = topic.read(partition, position, READ_BYTES)?;
                if batches.is_empty() {
                    break;
                }
                'batches: for batch in batches {
                    for (offset, record) in batch.records {
                        if offset < position {
                            continue;
                        }
                        if taken == max_records {
                            break 'batches;
                        }
                        messages.push(Message {
                            partition,
                            offset,
                            record,
                        });
                        taken += 1;
                        position = offset + 1;
                    }
                }
            }
            self.positions[partition as usize] = Some(position);
        }
        Ok(messages)
    }

    /// Commits `member`'s positions, as this module's documentation says.
    /// A member with no position (it has not polled since the last
    /// rebalance) commits nothing and writes nothing.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMember`], then [`Error::StaleGeneration`], before
    /// anything is written; what [`Log::append`] answers.
    pub fn commit(&mut self, member: &str, generation: u32) -> Result<(), Error> {
        self.check(member, generation)?;
        let mut records = Vec::new();
        let mut done = Vec::new();
        for partition in self.assignment(member) {
            if let Some(position) = self.positions[partition as usize] {
                records.push(Record::new(0, self.key(partition), position.to_be_bytes()));
                done.push((partition, position));
            }
        }
        if records.is_empty() {
            return Ok(());
        }
        self.offsets.append(&records)?;
        for (partition, position) in done {
            self.committed[partition as usize] = Some(position);
        }
        Ok(())
    }

    /// The committed offset of `partition`, if there is one.
    pub fn committed(&self, partition: u32) -> Option<u64> {
        self.committed[partition as usize]
    }

    /// The position of `partition`, if a member has polled it since the
    /// last rebalance.
    pub fn position(&self, partition: u32) -> Option<u64> {
        self.positions[partition as usize]
    }
}
