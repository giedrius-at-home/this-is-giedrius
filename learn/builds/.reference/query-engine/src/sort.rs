//! `ORDER BY`, and a heap for `ORDER BY ... LIMIT n`.
//!
//! A sort is a pipeline breaker: the last row of its input may be the
//! first of its output (the lesson *Sorting more than fits in memory*).
//! This one sorts in memory, and is written for you. Read it: it stands
//! on [`compare_values`], which you write in milestone 4, and milestone 6
//! builds on its pieces.
//!
//! Milestone 6 is optional. With a `LIMIT n` above a sort, an engine need
//! not keep every row: a **top-N** keeps the best `n` so far in a binary
//! heap whose root is the worst of them, so that a new row is compared
//! with the root and, most of the time, dropped at once. Its memory is
//! `n` rows, whatever the input. Without it, [`crate::physical`] runs a
//! `LIMIT` on a sort as the whole sort and then the limit: the same rows,
//! for the time and memory of sorting all of them.
//!
//! # The order
//!
//! Rows are compared key by key, the first key that differs deciding.
//! Within a key, [`compare_values`] decides. Rows whose keys are all equal
//! keep the order they arrived in: the sort is **stable**, and of two such
//! rows a top-N keeps the earlier. So `ORDER BY ... LIMIT n` gives
//! exactly the first `n` rows of the same `ORDER BY` without the limit.

use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::column::{Column, Value};
use crate::error::Error;
use crate::exec::Operator;
use crate::plan::SortKey;
use crate::table::{BATCH_ROWS, Batch, Schema};

/// Milestone 4: the order of two values of one column under a key's
/// direction and NULL order:
///
/// - NULL and NULL are equal. With `nulls_first` a NULL comes before
///   every value, and without it after every value, in either direction:
///   `descending` reverses the values, not where the NULLs go.
/// - `Int64` in numeric order, `Utf8` byte by byte (as `str`'s `Ord`),
///   `Bool` with `false` first, and `Float64` by [`f64::total_cmp`]: -0.0
///   before 0.0, a NaN after every number when its sign bit is clear (as
///   `f64::NAN`) and before every number when it is set.
///
/// Panics when the two are of different types.
pub fn compare_values(a: &Value, b: &Value, descending: bool, nulls_first: bool) -> Ordering {
    let order = match (a, b) {
        (Value::Null, Value::Null) => return Ordering::Equal,
        (Value::Null, _) => {
            return if nulls_first {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        (_, Value::Null) => {
            return if nulls_first {
                Ordering::Greater
            } else {
                Ordering::Less
            };
        }
        (Value::Int64(x), Value::Int64(y)) => x.cmp(y),
        (Value::Float64(x), Value::Float64(y)) => x.total_cmp(y),
        (Value::Utf8(x), Value::Utf8(y)) => x.cmp(y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => panic!("comparing {a:?} with {b:?}"),
    };
    if descending { order.reverse() } else { order }
}

// From here to `top_n` the sort is written for you. Milestone 6 may use
// any of it: `bind`, `compare_rows` and `batch_of_rows` are what a top-N
// needs besides its heap.

/// A key bound to an input: its column's position, and its order.
#[derive(Clone, Copy)]
struct Key {
    column: usize,
    descending: bool,
    nulls_first: bool,
}

/// The keys, with their columns looked up in `schema`.
fn bind(schema: &Schema, keys: &[SortKey]) -> Result<Vec<Key>, Error> {
    keys.iter()
        .map(|k| {
            Ok(Key {
                column: schema.index(&k.column)?,
                descending: k.descending,
                nulls_first: k.nulls_first,
            })
        })
        .collect()
}

/// Two rows of the same columns, key by key: the first key on which they
/// differ decides, and rows equal on every key are `Equal`.
fn compare_rows(keys: &[Key], a: &[Value], b: &[Value]) -> Ordering {
    for key in keys {
        let order = compare_values(
            &a[key.column],
            &b[key.column],
            key.descending,
            key.nulls_first,
        );
        if order.is_ne() {
            return order;
        }
    }
    Ordering::Equal
}

/// A batch of `rows`, 1 to [`BATCH_ROWS`] of them, each with a value for
/// every column of `schema`, of its column's type.
fn batch_of_rows(schema: &Schema, rows: &[Vec<Value>]) -> Batch {
    let columns = (0..schema.fields.len())
        .map(|c| {
            let values: Vec<Value> = rows.iter().map(|row| row[c].clone()).collect();
            Column::from_values(schema.fields[c].data_type, &values)
                .expect("values of their column's type")
        })
        .collect();
    Batch::new(columns)
}

/// The sort operator: every row of its input, in the keys' order.
///
/// It reads its whole input on the first call of `next`, turns every
/// batch into rows, sorts the rows with the standard library's `sort_by`,
/// which is stable, so that rows equal on every key keep their order, and
/// hands them on in batches of [`BATCH_ROWS`]. Rows of [`Value`]s are slow
/// beside columns, but plain, and the sort is not what this build
/// measures.
///
/// # Errors
///
/// [`Error::UnknownColumn`] for a key the input does not have.
pub fn sort(input: Box<dyn Operator>, keys: &[SortKey]) -> Result<Box<dyn Operator>, Error> {
    let keys = bind(input.schema(), keys)?;
    let schema = input.schema().clone();
    Ok(Box::new(Sort {
        input,
        schema,
        keys,
        out: None,
    }))
}

struct Sort {
    input: Box<dyn Operator>,
    schema: Schema,
    keys: Vec<Key>,
    /// The sorted batches, once the input has been read.
    out: Option<VecDeque<Batch>>,
}

impl Operator for Sort {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Batch> {
        if self.out.is_none() {
            let mut rows = Vec::new();
            while let Some(batch) = self.input.next() {
                rows.extend((0..batch.len()).map(|i| batch.row(i)));
            }
            rows.sort_by(|a, b| compare_rows(&self.keys, a, b));
            let out = rows
                .chunks(BATCH_ROWS)
                .map(|chunk| batch_of_rows(&self.schema, chunk))
                .collect();
            self.out = Some(out);
        }
        self.out.as_mut()?.pop_front()
    }
}

/// Milestone 6, optional: the top-N operator, the first `n` rows of its
/// input in the keys' order, as [`sort`] and then a limit of `n` would
/// give them, ties and all, kept in a binary heap of at most `n` rows
/// that you write yourself. Its batches have 1 to [`BATCH_ROWS`] rows.
///
/// # Errors
///
/// [`Error::UnknownColumn`] for a key the input does not have.
pub fn top_n(
    input: Box<dyn Operator>,
    keys: &[SortKey],
    n: usize,
) -> Result<Box<dyn Operator>, Error> {
    let keys = bind(input.schema(), keys)?;
    let schema = input.schema().clone();
    Ok(Box::new(TopN {
        input,
        schema,
        keys,
        n,
        out: None,
    }))
}

struct TopN {
    input: Box<dyn Operator>,
    schema: Schema,
    keys: Vec<Key>,
    n: usize,
    out: Option<VecDeque<Batch>>,
}

/// A row in the heap, with its place in the input to break ties.
struct Entry {
    row: Vec<Value>,
    seq: u64,
}

/// A max-heap of entries in a plain vector: the root, `heap[0]`, is the
/// entry that sorts last, the first to go when a better row comes.
struct Heap<'a> {
    keys: &'a [Key],
    entries: Vec<Entry>,
}

impl Heap<'_> {
    /// Whether `a` sorts after `b`: by the keys, then by arrival.
    fn after(&self, a: &Entry, b: &Entry) -> bool {
        compare_rows(self.keys, &a.row, &b.row)
            .then(a.seq.cmp(&b.seq))
            .is_gt()
    }

    fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
        let mut i = self.entries.len() - 1;
        while i > 0 {
            let parent = (i - 1) / 2;
            if !self.after(&self.entries[i], &self.entries[parent]) {
                break;
            }
            self.entries.swap(i, parent);
            i = parent;
        }
    }

    /// Puts `entry` in the root's place and lets it sink.
    fn replace_root(&mut self, entry: Entry) {
        self.entries[0] = entry;
        let len = self.entries.len();
        let mut i = 0;
        loop {
            let (l, r) = (2 * i + 1, 2 * i + 2);
            let mut largest = i;
            if l < len && self.after(&self.entries[l], &self.entries[largest]) {
                largest = l;
            }
            if r < len && self.after(&self.entries[r], &self.entries[largest]) {
                largest = r;
            }
            if largest == i {
                break;
            }
            self.entries.swap(i, largest);
            i = largest;
        }
    }
}

impl Operator for TopN {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Batch> {
        if self.out.is_none() {
            let mut heap = Heap {
                keys: &self.keys,
                entries: Vec::with_capacity(self.n.min(1 << 16)),
            };
            let mut seq = 0;
            while self.n > 0
                && let Some(batch) = self.input.next()
            {
                for i in 0..batch.len() {
                    let entry = Entry {
                        row: batch.row(i),
                        seq,
                    };
                    seq += 1;
                    if heap.entries.len() < self.n {
                        heap.push(entry);
                    } else if heap.after(&heap.entries[0], &entry) {
                        heap.replace_root(entry);
                    }
                }
            }
            let keys = heap.keys;
            let mut entries = heap.entries;
            entries.sort_by(|a, b| compare_rows(keys, &a.row, &b.row).then(a.seq.cmp(&b.seq)));
            let rows: Vec<Vec<Value>> = entries.into_iter().map(|e| e.row).collect();
            let out = rows
                .chunks(BATCH_ROWS)
                .map(|chunk| batch_of_rows(&self.schema, chunk))
                .collect();
            self.out = Some(out);
        }
        self.out.as_mut()?.pop_front()
    }
}
