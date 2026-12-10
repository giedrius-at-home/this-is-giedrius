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
use crate::exec::{Operator, Queue};
use crate::plan::AggFunc;
use crate::sort::compare_values;
use crate::table::{BATCH_ROWS, Batch, Schema};

/// A group's number in a [`GroupTable`].
pub type GroupId = u32;

/// The slot that holds no group.
const EMPTY: GroupId = GroupId::MAX;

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
    /// Each slot's group and its key's hash; `EMPTY` where there is none.
    slots: Vec<(u64, GroupId)>,
    /// The keys of the groups, one after another, `width` to a group.
    keys: Vec<Value>,
    width: usize,
    groups: usize,
}

impl Default for GroupTable {
    fn default() -> GroupTable {
        GroupTable::new()
    }
}

impl GroupTable {
    /// An empty table of 16 slots.
    pub fn new() -> GroupTable {
        GroupTable {
            slots: vec![(0, EMPTY); 16],
            keys: Vec::new(),
            width: 0,
            groups: 0,
        }
    }

    /// The number of groups.
    pub fn len(&self) -> usize {
        self.groups
    }

    pub fn is_empty(&self) -> bool {
        self.groups == 0
    }

    /// The number of slots.
    pub fn slots(&self) -> usize {
        self.slots.len()
    }

    /// The group of `key`, whose hash is `hash`, and whether it is new:
    /// a new key becomes the group numbered [`GroupTable::len`]. Every key
    /// of one table has the same number of values; panics otherwise.
    pub fn find_or_insert(&mut self, hash: u64, key: &[Value]) -> (GroupId, bool) {
        if self.groups == 0 {
            self.width = key.len();
        }
        assert_eq!(key.len(), self.width, "keys of different lengths");
        if let Some(group) = self.find(hash, key) {
            return (group, false);
        }
        if 2 * (self.groups + 1) > self.slots.len() {
            self.grow();
        }
        let group = self.groups as GroupId;
        let slot = self.free_slot(hash);
        self.slots[slot] = (hash, group);
        self.keys.extend_from_slice(key);
        self.groups += 1;
        (group, true)
    }

    /// The group of `key`, whose hash is `hash`, if it has one.
    pub fn find(&self, hash: u64, key: &[Value]) -> Option<GroupId> {
        let mask = self.slots.len() - 1;
        let mut slot = hash as usize & mask;
        loop {
            let (h, group) = self.slots[slot];
            if group == EMPTY {
                return None;
            }
            if h == hash && self.key(group) == key {
                return Some(group);
            }
            slot = (slot + 1) & mask;
        }
    }

    /// The key of a group. Panics for a number that is not a group's.
    pub fn key(&self, group: GroupId) -> &[Value] {
        let g = group as usize;
        assert!(g < self.groups, "no group {g}");
        &self.keys[g * self.width..(g + 1) * self.width]
    }

    /// The first empty slot from the hash's own.
    fn free_slot(&self, hash: u64) -> usize {
        let mask = self.slots.len() - 1;
        let mut slot = hash as usize & mask;
        while self.slots[slot].1 != EMPTY {
            slot = (slot + 1) & mask;
        }
        slot
    }

    /// Twice the slots, every group placed again from its hash.
    fn grow(&mut self) {
        let doubled = vec![(0, EMPTY); 2 * self.slots.len()];
        let old = std::mem::replace(&mut self.slots, doubled);
        for (hash, group) in old {
            if group != EMPTY {
                let slot = self.free_slot(hash);
                self.slots[slot] = (hash, group);
            }
        }
    }
}

// Hashing. Every key value is mixed into a running hash, so that the
// hash of a key of several columns depends on all of them.

const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const NULL_HASH: u64 = 0x5555_5555_5555_5555;

fn mix(h: u64, x: u64) -> u64 {
    let z = (h ^ x).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z ^ (z >> 31)
}

fn mix_bytes(h: u64, bytes: &[u8]) -> u64 {
    let mut h = mix(h, bytes.len() as u64);
    for chunk in bytes.chunks(8) {
        let mut word = [0u8; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        h = mix(h, u64::from_le_bytes(word));
    }
    h
}

/// The hash of a key, value by value: the same as [`hash_columns`] gives
/// for a row of the same values.
pub(crate) fn hash_key(key: &[Value]) -> u64 {
    key.iter().fold(SEED, |h, value| match value {
        Value::Null => mix(h, NULL_HASH),
        Value::Int64(x) => mix(h, *x as u64),
        Value::Bool(b) => mix(h, u64::from(*b)),
        Value::Utf8(s) => mix_bytes(h, s.as_bytes()),
        Value::Float64(x) => mix(h, x.to_bits()),
    })
}

/// The hash of each row's key, the columns at `keys`: one loop over the
/// batch for each key column.
pub(crate) fn hash_columns(batch: &Batch, keys: &[usize]) -> Vec<u64> {
    let mut hashes = vec![SEED; batch.len()];
    for &k in keys {
        let column = batch.column(k);
        let valid = &column.validity;
        match &column.data {
            ColumnData::Int64(v) => {
                for (i, h) in hashes.iter_mut().enumerate() {
                    *h = mix(*h, if valid.get(i) { v[i] as u64 } else { NULL_HASH });
                }
            }
            ColumnData::Bool(v) => {
                for (i, h) in hashes.iter_mut().enumerate() {
                    *h = mix(
                        *h,
                        if valid.get(i) {
                            u64::from(v[i])
                        } else {
                            NULL_HASH
                        },
                    );
                }
            }
            ColumnData::Utf8 { .. } => {
                for (i, h) in hashes.iter_mut().enumerate() {
                    *h = if valid.get(i) {
                        mix_bytes(*h, column.utf8(i).as_bytes())
                    } else {
                        mix(*h, NULL_HASH)
                    };
                }
            }
            ColumnData::Float64(v) => {
                for (i, h) in hashes.iter_mut().enumerate() {
                    *h = mix(
                        *h,
                        if valid.get(i) {
                            v[i].to_bits()
                        } else {
                            NULL_HASH
                        },
                    );
                }
            }
        }
    }
    hashes
}

/// The running states of one aggregate, one entry for each group.
#[derive(Clone, Debug)]
enum State {
    /// `CountStar` and `Count`.
    Count(Vec<i64>),
    SumInt {
        sum: Vec<i64>,
        seen: Vec<bool>,
    },
    SumFloat {
        sum: Vec<f64>,
        seen: Vec<bool>,
    },
    Avg {
        sum: Vec<f64>,
        count: Vec<i64>,
    },
    /// `Min` and `Max`: the best value so far, NULL until there is one.
    Extreme {
        best: Vec<Value>,
        max: bool,
    },
}

impl State {
    fn new(func: AggFunc, input: Option<DataType>) -> State {
        match func {
            AggFunc::CountStar | AggFunc::Count => State::Count(Vec::new()),
            AggFunc::Sum if input == Some(DataType::Int64) => State::SumInt {
                sum: Vec::new(),
                seen: Vec::new(),
            },
            AggFunc::Sum => State::SumFloat {
                sum: Vec::new(),
                seen: Vec::new(),
            },
            AggFunc::Avg => State::Avg {
                sum: Vec::new(),
                count: Vec::new(),
            },
            AggFunc::Min | AggFunc::Max => State::Extreme {
                best: Vec::new(),
                max: func == AggFunc::Max,
            },
        }
    }

    /// One more group, with nothing seen.
    fn add_group(&mut self) {
        match self {
            State::Count(c) => c.push(0),
            State::SumInt { sum, seen } => {
                sum.push(0);
                seen.push(false);
            }
            State::SumFloat { sum, seen } => {
                sum.push(0.0);
                seen.push(false);
            }
            State::Avg { sum, count } => {
                sum.push(0.0);
                count.push(0);
            }
            State::Extreme { best, .. } => best.push(Value::Null),
        }
    }

    /// Takes in the rows of a batch: row `i` belongs to `groups[i]`, and
    /// `column` is the aggregate's input (`None` for `CountStar`).
    fn update(&mut self, groups: &[GroupId], column: Option<&Column>) {
        let Some(column) = column else {
            let State::Count(c) = self else {
                unreachable!("only count(*) has no column")
            };
            for &g in groups {
                c[g as usize] += 1;
            }
            return;
        };
        let valid = &column.validity;
        match (self, &column.data) {
            (State::Count(c), _) => {
                for (i, &g) in groups.iter().enumerate() {
                    c[g as usize] += i64::from(valid.get(i));
                }
            }
            (State::SumInt { sum, seen }, ColumnData::Int64(v)) => {
                for (i, &g) in groups.iter().enumerate() {
                    if valid.get(i) {
                        sum[g as usize] = sum[g as usize].wrapping_add(v[i]);
                        seen[g as usize] = true;
                    }
                }
            }
            (State::SumFloat { sum, seen }, ColumnData::Float64(v)) => {
                for (i, &g) in groups.iter().enumerate() {
                    if valid.get(i) {
                        sum[g as usize] += v[i];
                        seen[g as usize] = true;
                    }
                }
            }
            (State::Avg { sum, count }, data) => {
                for (i, &g) in groups.iter().enumerate() {
                    if valid.get(i) {
                        sum[g as usize] += match data {
                            ColumnData::Int64(v) => v[i] as f64,
                            ColumnData::Float64(v) => v[i],
                            _ => unreachable!("avg of a number"),
                        };
                        count[g as usize] += 1;
                    }
                }
            }
            (State::Extreme { best, max }, _) => {
                for (i, &g) in groups.iter().enumerate() {
                    if valid.get(i) {
                        let value = column.value(i);
                        better(&mut best[g as usize], value, *max);
                    }
                }
            }
            _ => unreachable!("a state of the column's type"),
        }
    }

    /// Takes in the state of group `from` of `other` into group `to`.
    fn merge(&mut self, to: usize, other: &State, from: usize) {
        match (self, other) {
            (State::Count(a), State::Count(b)) => a[to] += b[from],
            (State::SumInt { sum, seen }, State::SumInt { sum: s, seen: n }) => {
                sum[to] = sum[to].wrapping_add(s[from]);
                seen[to] |= n[from];
            }
            (State::SumFloat { sum, seen }, State::SumFloat { sum: s, seen: n }) => {
                sum[to] += s[from];
                seen[to] |= n[from];
            }
            (State::Avg { sum, count }, State::Avg { sum: s, count: c }) => {
                sum[to] += s[from];
                count[to] += c[from];
            }
            (State::Extreme { best, max }, State::Extreme { best: b, .. }) => {
                if !b[from].is_null() {
                    better(&mut best[to], b[from].clone(), *max);
                }
            }
            _ => unreachable!("the same aggregates"),
        }
    }

    /// The output column, a value for each group.
    fn finish(self, data_type: DataType) -> Column {
        let mut validity = Bitmap::new();
        let data = match self {
            State::Count(c) => {
                validity = Bitmap::all_valid(c.len());
                ColumnData::Int64(c)
            }
            State::SumInt { sum, seen } => {
                seen.iter().for_each(|&s| validity.push(s));
                ColumnData::Int64(sum)
            }
            State::SumFloat { sum, seen } => {
                seen.iter().for_each(|&s| validity.push(s));
                ColumnData::Float64(sum)
            }
            State::Avg { sum, count } => {
                count.iter().for_each(|&c| validity.push(c > 0));
                ColumnData::Float64(
                    sum.iter()
                        .zip(&count)
                        .map(|(s, &c)| if c > 0 { s / c as f64 } else { 0.0 })
                        .collect(),
                )
            }
            State::Extreme { best, .. } => {
                return Column::from_values(data_type, &best).expect("values of the column's type");
            }
        };
        Column { data, validity }
    }
}

/// Keeps the smaller (or, for `max`, the larger) of `best` and `value`.
fn better(best: &mut Value, value: Value, max: bool) {
    let replace = best.is_null() || {
        let order = compare_values(&value, best, false, false);
        if max { order.is_gt() } else { order.is_lt() }
    };
    if replace {
        *best = value;
    }
}

/// The groups and states of one aggregation, fed a batch at a time.
#[derive(Clone, Debug)]
pub struct Aggregator {
    keys: Vec<usize>,
    aggs: Vec<(AggFunc, Option<usize>)>,
    output: Schema,
    table: GroupTable,
    states: Vec<State>,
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
        let states = aggs
            .iter()
            .map(|&(func, c)| State::new(func, c.map(|c| input.fields[c].data_type)))
            .collect();
        let mut aggregator = Aggregator {
            keys,
            aggs,
            output,
            table: GroupTable::new(),
            states,
        };
        if aggregator.keys.is_empty() {
            aggregator.group_of(SEED, &[]);
        }
        aggregator
    }

    /// The group of a key, made with empty states if it is new.
    fn group_of(&mut self, hash: u64, key: &[Value]) -> GroupId {
        let (group, new) = self.table.find_or_insert(hash, key);
        if new {
            self.states.iter_mut().for_each(State::add_group);
        }
        group
    }

    /// Takes in every row of a batch of the input.
    pub fn update(&mut self, batch: &Batch) {
        let groups: Vec<GroupId> = if self.keys.is_empty() {
            vec![0; batch.len()]
        } else {
            let hashes = hash_columns(batch, &self.keys);
            let mut key = Vec::with_capacity(self.keys.len());
            let mut groups = Vec::with_capacity(batch.len());
            for (i, &hash) in hashes.iter().enumerate() {
                key.clear();
                key.extend(self.keys.iter().map(|&k| batch.column(k).value(i)));
                groups.push(self.group_of(hash, &key));
            }
            groups
        };
        for (state, &(_, column)) in self.states.iter_mut().zip(&self.aggs) {
            state.update(&groups, column.map(|c| batch.column(c)));
        }
    }

    /// Takes in another aggregator's groups and states, as if its input
    /// had been given to this one: an aggregator of the same keys and
    /// aggregates, on another part of the same input (milestone 8). The
    /// groups that are new here come after this one's, in their order
    /// there.
    pub fn merge(&mut self, other: Aggregator) {
        for g in 0..other.table.len() {
            let key = other.table.key(g as GroupId);
            let to = self.group_of(hash_key(key), key) as usize;
            for (state, theirs) in self.states.iter_mut().zip(&other.states) {
                state.merge(to, theirs, g);
            }
        }
    }

    /// The result: a row for each group, in the order of the groups'
    /// numbers, of the keys and then the aggregates, in batches of at most
    /// `BATCH_ROWS`.
    pub fn finish(self) -> Vec<Batch> {
        let n = self.table.len();
        if n == 0 {
            return Vec::new();
        }
        let mut columns = Vec::new();
        for k in 0..self.keys.len() {
            let values: Vec<Value> = (0..n)
                .map(|g| self.table.key(g as GroupId)[k].clone())
                .collect();
            columns.push(
                Column::from_values(self.output.fields[k].data_type, &values)
                    .expect("keys of their column's type"),
            );
        }
        let first = self.keys.len();
        for (a, state) in self.states.into_iter().enumerate() {
            columns.push(state.finish(self.output.fields[first + a].data_type));
        }
        let all = Batch::new(columns);
        (0..n)
            .step_by(BATCH_ROWS)
            .map(|start| all.slice(start, BATCH_ROWS.min(n - start)))
            .collect()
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
    Box::new(HashAggregate {
        input: Some(input),
        keys,
        aggs,
        out: Queue {
            schema: output,
            batches: VecDeque::new(),
        },
    })
}

struct HashAggregate {
    /// The input, until it has been taken in.
    input: Option<Box<dyn Operator>>,
    keys: Vec<usize>,
    aggs: Vec<(AggFunc, Option<usize>)>,
    out: Queue,
}

impl Operator for HashAggregate {
    fn schema(&self) -> &Schema {
        &self.out.schema
    }

    fn next(&mut self) -> Option<Batch> {
        if let Some(mut input) = self.input.take() {
            let mut aggregator = Aggregator::new(
                input.schema(),
                std::mem::take(&mut self.keys),
                std::mem::take(&mut self.aggs),
                self.out.schema.clone(),
            );
            while let Some(batch) = input.next() {
                aggregator.update(&batch);
            }
            self.out.batches = aggregator.finish().into();
        }
        self.out.next()
    }
}
