//! Milestone 4: hash aggregation, on a hash table of your own.
//!
//! `GROUP BY` puts every row into the group of its keys and keeps one
//! running state for each group and aggregate: a count, a sum, the
//! smallest value so far. The groups are found in a [`GroupTable`], an
//! **open-addressing** hash table that you write without
//! `std::collections::HashMap`: one array of slots, a key's slot found
//! from its hash, and the next slot tried when that one is taken
//! (**linear probing**). When it fills, it doubles. This is the table of
//! the lesson *Aggregation and hash tables that fit the cache*, and its
//! size is what that lesson's measurement turns on.
//!
//! The [`Aggregator`] does the work a batch at a time: it hashes the key
//! columns of the whole batch, finds the group of each row, and then
//! updates each aggregate's states in one loop over the batch.
//!
//! # Keys
//!
//! Keys are compared as [`Value`]s are, by `==`: rows whose keys are all
//! NULL form one group, as SQL's `GROUP BY` puts every NULL in one group,
//! although `NULL = NULL` is not true. A plan never groups by a `Float64`
//! column ([`crate::Plan::schema`] refuses it).

use std::collections::VecDeque;

use crate::column::{Bitmap, Column, ColumnData, DataType, Value};
use crate::exec::Operator;
use crate::plan::AggFunc;
use crate::sort::compare_values;
use crate::table::{BATCH_ROWS, Batch, Schema};

/// A group's number in a [`GroupTable`].
pub type GroupId = u32;

/// An open-addressing hash table from keys to group numbers.
///
/// - It starts with 16 slots, always a power of two, and doubles before
///   an insert when the new group would fill more than half of them: so
///   after `n` groups it has the larger of 16 and `2 × n` rounded up to a
///   power of two ([`GroupTable::slots`]).
/// - The groups are numbered 0, 1, 2 and on, in the order their keys
///   were first inserted.
/// - It takes the hash from its caller, so that the caller can hash a
///   whole batch in one loop, and a test can hand it hashes that collide.
///   Two keys of the same hash are told apart by their values, and the
///   hash is part of the key: the same values looked up with another
///   hash are not found.
#[derive(Clone, Debug)]
pub struct GroupTable {
    // Yours to choose: the slots, each a hash and a group's
    // number or empty, and the groups' keys in the order of
    // their numbers.
}

impl Default for GroupTable {
    fn default() -> GroupTable {
        GroupTable::new()
    }
}

impl GroupTable {
    /// An empty table of 16 slots.
    pub fn new() -> GroupTable {
        todo!()
    }

    /// The number of groups.
    pub fn len(&self) -> usize {
        todo!()
    }

    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The number of slots.
    pub fn slots(&self) -> usize {
        todo!()
    }

    /// The group of `key`, whose hash is `hash`, and whether it is new:
    /// a new key becomes the group numbered [`GroupTable::len`]. Every key
    /// of one table has the same number of values; panics otherwise.
    pub fn find_or_insert(&mut self, hash: u64, key: &[Value]) -> (GroupId, bool) {
        todo!()
    }

    /// The group of `key`, whose hash is `hash`, if it has one.
    pub fn find(&self, hash: u64, key: &[Value]) -> Option<GroupId> {
        todo!()
    }

    /// The key of a group. Panics for a number that is not a group's.
    pub fn key(&self, group: GroupId) -> &[Value] {
        todo!()
    }
}

/// The groups and states of one aggregation, fed a batch at a time.
#[derive(Clone, Debug)]
pub struct Aggregator {
    // Yours to choose: the keys, the aggregates, the output's
    // schema, the group table, and a state for each
    // aggregate with a value for each group.
}

impl Aggregator {
    /// An aggregation of input of the schema `input`, grouped by the
    /// columns at `keys` (none for one group of everything), computing
    /// each `(function, column)` of `aggs`. `output` is the schema of its
    /// result, as [`crate::Plan::schema`] gives it. With no key, the one
    /// group exists from the start, so that an empty input still gives
    /// one row.
    pub fn new(
        input: &Schema,
        keys: Vec<usize>,
        aggs: Vec<(AggFunc, Option<usize>)>,
        output: Schema,
    ) -> Aggregator {
        todo!()
    }

    /// Takes in every row of a batch of the input.
    pub fn update(&mut self, batch: &Batch) {
        todo!()
    }

    /// Takes in another aggregator's groups and states, as if its input
    /// had been given to this one: an aggregator of the same keys and
    /// aggregates, on another part of the same input (milestone 8). The
    /// groups that are new here come after this one's, in their order
    /// there.
    pub fn merge(&mut self, other: Aggregator) {
        todo!()
    }

    /// The result: a row for each group, in the order of the groups'
    /// numbers, of the keys and then the aggregates, in batches of at most
    /// `BATCH_ROWS`.
    pub fn finish(self) -> Vec<Batch> {
        todo!()
    }
}

/// The aggregate operator: it takes in its whole input on the first call
/// of `next` (it is a pipeline breaker), and then hands on the groups.
/// `keys` and the columns of `aggs` are positions in the input's schema,
/// and `output` is the result's schema.
pub fn hash_aggregate(
    input: Box<dyn Operator>,
    keys: Vec<usize>,
    aggs: Vec<(AggFunc, Option<usize>)>,
    output: Schema,
) -> Box<dyn Operator> {
    todo!()
}
