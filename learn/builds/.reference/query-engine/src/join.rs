//! Milestone 5: the hash join, in its four kinds.
//!
//! A hash join runs in two phases (the lesson *Hash joins, sort-merge
//! joins and when each wins*). **Build**: read the whole of one input, the
//! build side, into a hash table on its keys. **Probe**: stream the other
//! input past it, a batch at a time, and look each row's key up. The build
//! side is a pipeline breaker; the probe side is not.
//!
//! The plan says which side to build on ([`crate::Side`]), and every kind
//! must work with either:
//!
//! - **Inner**: each pair of rows with equal keys, so a key that appears
//!   twice on each side gives four rows.
//! - **Left**: as inner, and each left row with no partner once, with NULL
//!   in every right column. When the left side is the build side, which
//!   build rows found a partner is only known when the probe has ended:
//!   keep a **matched** flag for each build row, and add the unmatched
//!   ones in a last sweep.
//! - **Semi**: each left row with a partner, once. **Anti**: each left
//!   row with none. When the left side is the build side these too wait
//!   for the end of the probe.
//!
//! Keys are compared as SQL's `=` compares them: a key that has a NULL in
//! any of its columns matches nothing, not even another NULL. So such a
//! row is never put into the hash table, and it never finds a partner:
//! an inner join drops it, a left join keeps it with NULLs, an anti join
//! keeps it.
//!
//! The output's columns are the left's and then the right's (`Inner` and
//! `Left`), or the left's (`Semi` and `Anti`), whichever side was built.
//! The order of the output rows is yours.

use std::collections::VecDeque;

use crate::agg::{GroupTable, hash_columns};
use crate::column::Column;
use crate::exec::Operator;
use crate::plan::{JoinKind, Side};
use crate::table::{BATCH_ROWS, Batch, Schema, concat_columns};

/// The join operator. `keys` pairs a column of the left input with one of
/// the right (positions in each input's schema), and `output` is the
/// result's schema.
pub fn hash_join(
    left: Box<dyn Operator>,
    right: Box<dyn Operator>,
    kind: JoinKind,
    keys: Vec<(usize, usize)>,
    build: Side,
    output: Schema,
) -> Box<dyn Operator> {
    let (build_input, probe_input) = match build {
        Side::Left => (left, right),
        Side::Right => (right, left),
    };
    let (build_keys, probe_keys) = match build {
        Side::Left => keys.iter().copied().unzip(),
        Side::Right => keys.iter().map(|&(l, r)| (r, l)).unzip(),
    };
    Box::new(HashJoin {
        build_input: Some(build_input),
        probe: probe_input,
        kind,
        build_side: build,
        build_keys,
        probe_keys,
        table: None,
        output,
        pending: VecDeque::new(),
        swept: false,
    })
}

/// The build side once it has been read: all its rows as one set of
/// columns, and a hash table from each key to the chain of rows that have
/// it.
struct Built {
    columns: Vec<Column>,
    groups: GroupTable,
    /// For each key's group, its first build row, or `NONE`.
    first: Vec<u32>,
    /// For each build row, the next row of the same key, or `NONE`.
    next: Vec<u32>,
    /// Whether each build row has found a partner.
    matched: Vec<bool>,
}

const NONE: u32 = u32::MAX;

struct HashJoin {
    build_input: Option<Box<dyn Operator>>,
    probe: Box<dyn Operator>,
    kind: JoinKind,
    build_side: Side,
    build_keys: Vec<usize>,
    probe_keys: Vec<usize>,
    table: Option<Built>,
    output: Schema,
    pending: VecDeque<Batch>,
    swept: bool,
}

/// Whether row `i` has a NULL in any of the columns at `keys`.
fn has_null(batch: &Batch, keys: &[usize], i: usize) -> bool {
    keys.iter().any(|&k| !batch.column(k).is_valid(i))
}

impl HashJoin {
    /// Reads the whole build side into the table.
    fn build(&mut self, mut input: Box<dyn Operator>) -> Built {
        let schema = input.schema().clone();
        let mut batches = Vec::new();
        while let Some(batch) = input.next() {
            batches.push(batch);
        }
        let columns = if batches.is_empty() {
            schema
                .fields
                .iter()
                .map(|f| Column::new(f.data_type))
                .collect()
        } else {
            concat_columns(&batches)
        };
        let all = Batch::new(columns);
        let rows = all.len();
        let mut built = Built {
            columns: all.columns().to_vec(),
            groups: GroupTable::new(),
            first: Vec::new(),
            next: vec![NONE; rows],
            matched: vec![false; rows],
        };
        let hashes = hash_columns(&all, &self.build_keys);
        let mut key = Vec::with_capacity(self.build_keys.len());
        // Backwards, so that each chain lists its rows in their order.
        for i in (0..rows).rev() {
            if has_null(&all, &self.build_keys, i) {
                continue;
            }
            key.clear();
            key.extend(self.build_keys.iter().map(|&k| all.column(k).value(i)));
            let (group, new) = built.groups.find_or_insert(hashes[i], &key);
            if new {
                built.first.push(NONE);
            }
            built.next[i] = built.first[group as usize];
            built.first[group as usize] = i as u32;
        }
        built
    }

    /// The rows of one probe batch: the pairs (probe row, build row) that
    /// go out, with `None` for a probe row that goes out without a
    /// partner.
    fn probe_batch(&mut self, batch: &Batch) -> Vec<(u32, Option<u32>)> {
        let built = self.table.as_mut().expect("built before the probe");
        let hashes = hash_columns(batch, &self.probe_keys);
        let probe_is_left = self.build_side == Side::Right;
        let mut out = Vec::new();
        let mut key = Vec::with_capacity(self.probe_keys.len());
        for (i, &hash) in hashes.iter().enumerate() {
            let mut row = NONE;
            if !has_null(batch, &self.probe_keys, i) {
                key.clear();
                key.extend(self.probe_keys.iter().map(|&k| batch.column(k).value(i)));
                if let Some(group) = built.groups.find(hash, &key) {
                    row = built.first[group as usize];
                }
            }
            let found = row != NONE;
            while row != NONE {
                built.matched[row as usize] = true;
                match self.kind {
                    JoinKind::Inner | JoinKind::Left => out.push((i as u32, Some(row))),
                    // A semi join's probe row goes out once, at its first
                    // partner.
                    JoinKind::Semi if probe_is_left => {
                        out.push((i as u32, None));
                        break;
                    }
                    _ => {}
                }
                row = built.next[row as usize];
            }
            if probe_is_left && !found && matches!(self.kind, JoinKind::Left | JoinKind::Anti) {
                out.push((i as u32, None));
            }
        }
        out
    }

    /// Batches of the output from rows of the probe batch and the build
    /// side, at most `BATCH_ROWS` each.
    fn emit(&mut self, batch: &Batch, pairs: &[(u32, Option<u32>)]) {
        let built = self.table.as_ref().expect("built");
        for chunk in pairs.chunks(BATCH_ROWS) {
            let probe_rows: Vec<u32> = chunk.iter().map(|p| p.0).collect();
            let probe = batch.take(&probe_rows).columns().to_vec();
            let columns = match self.kind {
                JoinKind::Semi | JoinKind::Anti => probe,
                JoinKind::Inner | JoinKind::Left => {
                    let build_rows: Vec<Option<u32>> = chunk.iter().map(|p| p.1).collect();
                    let build: Vec<Column> = built
                        .columns
                        .iter()
                        .map(|c| c.take_or_null(&build_rows))
                        .collect();
                    match self.build_side {
                        Side::Right => probe.into_iter().chain(build).collect(),
                        Side::Left => build.into_iter().chain(probe).collect(),
                    }
                }
            };
            self.pending.push_back(Batch::new(columns));
        }
    }

    /// When the left side was built: the build rows that only the end of
    /// the probe decides, the unmatched ones of a left or anti join and the
    /// matched ones of a semi join.
    fn sweep(&mut self) {
        let built = self.table.as_ref().expect("built");
        let want_matched = match self.kind {
            JoinKind::Semi => true,
            JoinKind::Left | JoinKind::Anti => false,
            JoinKind::Inner => return,
        };
        let rows: Vec<u32> = (0..built.matched.len() as u32)
            .filter(|&r| built.matched[r as usize] == want_matched)
            .collect();
        let right_types: Vec<_> = self.output.fields[built.columns.len()..]
            .iter()
            .map(|f| f.data_type)
            .collect();
        for chunk in rows.chunks(BATCH_ROWS) {
            let mut columns: Vec<Column> = built.columns.iter().map(|c| c.take(chunk)).collect();
            if self.kind == JoinKind::Left {
                for &t in &right_types {
                    let none = vec![None; chunk.len()];
                    columns.push(Column::new(t).take_or_null(&none));
                }
            }
            self.pending.push_back(Batch::new(columns));
        }
    }
}

impl Operator for HashJoin {
    fn schema(&self) -> &Schema {
        &self.output
    }

    fn next(&mut self) -> Option<Batch> {
        if let Some(input) = self.build_input.take() {
            let built = self.build(input);
            self.table = Some(built);
        }
        loop {
            if let Some(batch) = self.pending.pop_front() {
                return Some(batch);
            }
            match self.probe.next() {
                Some(batch) => {
                    let pairs = self.probe_batch(&batch);
                    self.emit(&batch, &pairs);
                }
                None if !self.swept => {
                    self.swept = true;
                    if self.build_side == Side::Left {
                        self.sweep();
                    }
                }
                None => return None,
            }
        }
    }
}
