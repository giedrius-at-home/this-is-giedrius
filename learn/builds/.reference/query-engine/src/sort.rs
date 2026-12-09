//! Milestone 6: `ORDER BY`, and a heap for `ORDER BY ... LIMIT n`.
//!
//! A sort is a pipeline breaker: the last row of its input may be the
//! first of its output (the lesson *Sorting more than fits in memory*).
//! This one sorts in memory. With a `LIMIT n` above it, it need not keep
//! every row: a **top-N** keeps the best `n` so far in a binary heap
//! whose root is the worst of them, so that a new row is compared with
//! the root and, most of the time, dropped at once. Its memory is `n`
//! rows, whatever the input.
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
use crate::exec::{Operator, Queue};
use crate::plan::SortKey;
use crate::table::{BATCH_ROWS, Batch, Schema, concat_columns};

/// The order of two values of one column under a key's direction and
/// NULL order:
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

/// A key bound to an input: its column's position, and its order.
#[derive(Clone, Copy)]
struct Key {
    column: usize,
    descending: bool,
    nulls_first: bool,
}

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

/// Two rows of the same columns, key by key.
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

/// The sort operator: every row of its input, in the keys' order.
///
/// # Errors
///
/// [`Error::UnknownColumn`] for a key the input does not have.
pub fn sort(input: Box<dyn Operator>, keys: &[SortKey]) -> Result<Box<dyn Operator>, Error> {
    let keys = bind(input.schema(), keys)?;
    Ok(Box::new(Sort {
        input: Some(input),
        keys,
        out: None,
    }))
}

struct Sort {
    input: Option<Box<dyn Operator>>,
    keys: Vec<Key>,
    out: Option<Queue>,
}

impl Operator for Sort {
    fn schema(&self) -> &Schema {
        match (&self.input, &self.out) {
            (Some(input), _) => input.schema(),
            (None, Some(out)) => &out.schema,
            (None, None) => unreachable!("an input or an output"),
        }
    }

    fn next(&mut self) -> Option<Batch> {
        if let Some(mut input) = self.input.take() {
            let schema = input.schema().clone();
            let mut batches = Vec::new();
            while let Some(batch) = input.next() {
                batches.push(batch);
            }
            let mut out = VecDeque::new();
            if !batches.is_empty() {
                let all = Batch::new(concat_columns(&batches));
                // The key columns as values, read once; then a stable sort
                // of the row numbers.
                let key_values: Vec<Vec<Value>> = (0..all.len())
                    .map(|i| {
                        let mut row = vec![Value::Null; all.columns().len()];
                        for key in &self.keys {
                            row[key.column] = all.column(key.column).value(i);
                        }
                        row
                    })
                    .collect();
                let mut order: Vec<u32> = (0..all.len() as u32).collect();
                order.sort_by(|&a, &b| {
                    compare_rows(&self.keys, &key_values[a as usize], &key_values[b as usize])
                });
                for chunk in order.chunks(BATCH_ROWS) {
                    out.push_back(all.take(chunk));
                }
            }
            self.out = Some(Queue {
                schema,
                batches: out,
            });
        }
        self.out.as_mut()?.next()
    }
}

/// The top-N operator: the first `n` rows of its input in the keys'
/// order, as [`sort`] and then a limit of `n` would give them, kept in a
/// binary heap of at most `n` rows that you write yourself.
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
    Ok(Box::new(TopN {
        input: Some(input),
        keys,
        n,
        out: None,
    }))
}

struct TopN {
    input: Option<Box<dyn Operator>>,
    keys: Vec<Key>,
    n: usize,
    out: Option<Queue>,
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
        match (&self.input, &self.out) {
            (Some(input), _) => input.schema(),
            (None, Some(out)) => &out.schema,
            (None, None) => unreachable!("an input or an output"),
        }
    }

    fn next(&mut self) -> Option<Batch> {
        if let Some(mut input) = self.input.take() {
            let schema = input.schema().clone();
            let mut heap = Heap {
                keys: &self.keys,
                entries: Vec::with_capacity(self.n.min(1 << 16)),
            };
            let mut seq = 0;
            while let Some(batch) = input.next() {
                if self.n == 0 {
                    break;
                }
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
            let mut out = VecDeque::new();
            for chunk in entries.chunks(BATCH_ROWS) {
                let columns = (0..schema.fields.len())
                    .map(|c| {
                        let values: Vec<Value> = chunk.iter().map(|e| e.row[c].clone()).collect();
                        Column::from_values(schema.fields[c].data_type, &values)
                            .expect("values of their column's type")
                    })
                    .collect();
                out.push_back(Batch::new(columns));
            }
            self.out = Some(Queue {
                schema,
                batches: out,
            });
        }
        self.out.as_mut()?.next()
    }
}
