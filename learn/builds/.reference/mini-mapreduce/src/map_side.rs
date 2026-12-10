//! Milestone 3: the map side of a sort-based shuffle.
//!
//! A map task runs its map function over its split and leaves its
//! output on the worker's disk as **one data file and one index file**,
//! the way Spark's sort shuffle does (the lesson *The shuffle*):
//!
//! - `shuffle_S_M_0.data` holds the task's records sorted by partition,
//!   and within a partition by key, each in the layout of
//!   [`crate::record`]. The run of one partition is its **block**.
//! - `shuffle_S_M_0.index` holds R + 1 offsets into the data file, each a
//!   `u64`, big-endian: 0 first, then the end of each block. Block r runs
//!   from offset r to offset r + 1, so an empty block is two equal
//!   offsets, and the last offset is the length of the data file.
//!
//! S is the shuffle number of the job's run and M the map task's number.
//!
//! # Memory, and spills
//!
//! The emitted records are kept in a buffer, which may hold at most the
//! task's budget, counted as the sum of [`crate::Record::size`]. Before a
//! record goes in, if the buffer is not empty and the record would take
//! it over the budget, the buffer is **spilled**: sorted by partition and
//! key, combined if there is a combiner, and written to a spill file in
//! the same directory as a sorted run. A record larger than the whole
//! budget is buffered alone, and spilled before the next.
//!
//! A spill file holds its records one after the other, each after its
//! partition as a `u32`, big-endian. When the input ends, the task merges
//! its spill files and what is left in the buffer, the buffer last, into
//! the data file, and deletes the spill files. Without spills the buffer
//! is written straight to the data file.
//!
//! # Order
//!
//! Every sort here is **stable**, and the merge takes, among equal keys
//! of one partition, the run that was spilled first. So within a block,
//! records of equal keys keep the order the map function emitted them
//! in, and the data file is the same, byte for byte, whatever the budget
//! was and however many times the task spilled. That is what lets every
//! way of running a job give the output of [`crate::run_local`].
//!
//! # The combiner
//!
//! With a combiner, each spilled run passes through it, and so does the
//! data file: every group of equal keys of a partition, gathered from all
//! the runs in the order above, is handed to the combiner once, and what
//! it emits is written in place of the group. So a data file holds each
//! key at most once per partition when the combiner emits one record. A
//! combiner must emit records with the key of the group it was given: a
//! record with another key would land in the wrong place of the sort.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::job::{Context, ReduceFn, Registry, TaskError, partition};
use crate::record::{Record, read_record, write_record};
use crate::wire::MapTask;

/// The path of map task `map`'s data file for shuffle `shuffle` in `dir`:
/// `dir/shuffle_{shuffle}_{map}_0.data`.
pub fn data_file(dir: &Path, shuffle: u32, map: u32) -> PathBuf {
    dir.join(format!("shuffle_{shuffle}_{map}_0.data"))
}

/// The path of the same task's index file:
/// `dir/shuffle_{shuffle}_{map}_0.index`.
pub fn index_file(dir: &Path, shuffle: u32, map: u32) -> PathBuf {
    dir.join(format!("shuffle_{shuffle}_{map}_0.index"))
}

/// What a map task left on disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapOutput {
    /// R numbers: the length in bytes of each block of the data file.
    pub sizes: Vec<u64>,
    /// How many sorted runs the task spilled to disk.
    pub spills: u32,
    /// How many records the data file holds.
    pub records: u64,
}

/// Runs map task `task` and writes its data file and index file in
/// `dir`, which must exist. Any files of the same shuffle and map task
/// are replaced; when the task returns, the directory holds no spill file
/// of it.
///
/// # Errors
///
/// [`TaskError::Function`] when the context cannot be made, a function
/// is not in `registry`, the map function or the combiner fails, or the
/// combiner emits a record with another key than its group's (the text
/// then says `the combiner changed the key`); [`TaskError::Io`] when a file
/// cannot be written.
pub fn run_map_task(
    dir: &Path,
    task: &MapTask,
    registry: &Registry,
) -> Result<MapOutput, TaskError> {
    let context = Context::new(&task.conf)?;
    let function = |e: crate::JobError| TaskError::Function(e.to_string());
    let map = registry.map(&task.split.map).map_err(function)?;
    let combiner = match &task.combiner {
        Some(name) => Some(registry.reduce(name).map_err(function)?),
        None => None,
    };
    if task.conf.partitions == 0 {
        return Err(TaskError::Function(
            "a job needs at least one partition".to_owned(),
        ));
    }
    let mut sorter = Sorter {
        dir: dir.to_owned(),
        name: format!("spill_{}_{}", task.conf.shuffle, task.map),
        partitions: task.conf.partitions,
        budget: task.conf.budget,
        context,
        combiner,
        buffer: Vec::new(),
        held: 0,
        runs: Vec::new(),
    };
    let result = sorter.run(&task.split.records, map).and_then(|()| {
        sorter.finish(
            &data_file(dir, task.conf.shuffle, task.map),
            &index_file(dir, task.conf.shuffle, task.map),
        )
    });
    for run in &sorter.runs {
        let _ = fs::remove_file(run);
    }
    result
}

fn io(error: impl std::fmt::Display) -> TaskError {
    TaskError::Io(error.to_string())
}

/// The buffer of one map task, and the runs it has spilled.
struct Sorter {
    dir: PathBuf,
    name: String,
    partitions: u32,
    budget: u64,
    context: Context,
    combiner: Option<ReduceFn>,
    buffer: Vec<(u32, Record)>,
    held: u64,
    runs: Vec<PathBuf>,
}

impl Sorter {
    fn run(&mut self, records: &[Record], map: crate::MapFn) -> Result<(), TaskError> {
        let mut emitted = Vec::new();
        for record in records {
            map(&self.context, record, &mut |out| emitted.push(out))
                .map_err(TaskError::Function)?;
            for out in emitted.drain(..) {
                self.insert(out)?;
            }
        }
        Ok(())
    }

    fn insert(&mut self, record: Record) -> Result<(), TaskError> {
        let size = record.size();
        if !self.buffer.is_empty() && self.held + size > self.budget {
            self.spill()?;
        }
        let p = partition(&record.key, self.partitions);
        self.buffer.push((p, record));
        self.held += size;
        Ok(())
    }

    /// The buffer, sorted and combined.
    fn sorted(&mut self) -> Result<Vec<(u32, Record)>, TaskError> {
        let mut buffer = std::mem::take(&mut self.buffer);
        self.held = 0;
        // `sort_by` is stable: equal keys keep the order they came in.
        buffer.sort_by(|(p, a), (q, b)| (p, &a.key).cmp(&(q, &b.key)));
        match self.combiner {
            None => Ok(buffer),
            Some(combiner) => {
                let mut out = Vec::new();
                let mut items = buffer.into_iter().peekable();
                while let Some((p, first)) = items.next() {
                    let mut values = vec![first.value];
                    while let Some((_, next)) =
                        items.next_if(|(q, r)| *q == p && r.key == first.key)
                    {
                        values.push(next.value);
                    }
                    combine(
                        &self.context,
                        combiner,
                        p,
                        &first.key,
                        values,
                        &mut |p, r| {
                            out.push((p, r));
                            Ok(())
                        },
                    )?;
                }
                Ok(out)
            }
        }
    }

    fn spill(&mut self) -> Result<(), TaskError> {
        let run = self.sorted()?;
        let path = self.dir.join(format!("{}_{}", self.name, self.runs.len()));
        self.runs.push(path.clone());
        let mut out = BufWriter::new(File::create(&path).map_err(io)?);
        for (p, record) in &run {
            out.write_all(&p.to_be_bytes()).map_err(io)?;
            write_record(&mut out, record).map_err(io)?;
        }
        out.flush().map_err(io)?;
        Ok(())
    }

    fn finish(&mut self, data: &Path, index: &Path) -> Result<MapOutput, TaskError> {
        let r = self.partitions as usize;
        let mut writer = Writer {
            out: BufWriter::new(File::create(data).map_err(io)?),
            sizes: vec![0; r],
            records: 0,
        };
        let last = self.sorted_last()?;
        if self.runs.is_empty() {
            for (p, record) in &last {
                writer.write(*p, record)?;
            }
        } else {
            self.merge(last, &mut writer)?;
        }
        writer.out.flush().map_err(io)?;

        let mut offsets = Vec::with_capacity((r + 1) * 8);
        let mut at = 0_u64;
        offsets.extend_from_slice(&at.to_be_bytes());
        for size in &writer.sizes {
            at += size;
            offsets.extend_from_slice(&at.to_be_bytes());
        }
        fs::write(index, offsets).map_err(io)?;
        Ok(MapOutput {
            sizes: writer.sizes,
            spills: self.runs.len() as u32,
            records: writer.records,
        })
    }

    /// The buffer at the end: combined now only if it goes straight to
    /// the data file; otherwise the merge combines it with the runs.
    fn sorted_last(&mut self) -> Result<Vec<(u32, Record)>, TaskError> {
        if self.runs.is_empty() {
            self.sorted()
        } else {
            let combiner = self.combiner.take();
            let sorted = self.sorted();
            self.combiner = combiner;
            sorted
        }
    }

    /// Merges the spilled runs and the last buffer into the data file.
    fn merge(&mut self, last: Vec<(u32, Record)>, writer: &mut Writer) -> Result<(), TaskError> {
        let mut sources: Vec<Source> = Vec::new();
        for run in &self.runs {
            sources.push(Source::File(BufReader::new(File::open(run).map_err(io)?)));
        }
        sources.push(Source::Memory(last.into_iter()));
        // The heap holds the next record of each source; among equal
        // (partition, key), the lowest source, the one spilled first, wins.
        let mut heap = BinaryHeap::new();
        for (s, source) in sources.iter_mut().enumerate() {
            if let Some((p, record)) = source.next()? {
                heap.push(Reverse((p, record.key, s, record.value)));
            }
        }
        while let Some(Reverse((p, key, s, value))) = heap.pop() {
            let mut values = vec![value];
            if let Some((q, record)) = sources[s].next()? {
                heap.push(Reverse((q, record.key, s, record.value)));
            }
            if self.combiner.is_none() {
                writer.write(
                    p,
                    &Record {
                        key,
                        value: values.remove(0),
                    },
                )?;
                continue;
            }
            while let Some(Reverse((q, next_key, _, _))) = heap.peek() {
                if *q != p || *next_key != key {
                    break;
                }
                let Reverse((_, _, t, value)) = heap.pop().expect("just looked");
                values.push(value);
                if let Some((q, record)) = sources[t].next()? {
                    heap.push(Reverse((q, record.key, t, record.value)));
                }
            }
            let combiner = self.combiner.expect("checked above");
            combine(
                &self.context,
                combiner,
                p,
                &key,
                values,
                &mut |p, record| writer.write(p, &record),
            )?;
        }
        Ok(())
    }
}

/// Runs the combiner over one group, and checks every key it emits.
fn combine(
    context: &Context,
    combiner: ReduceFn,
    p: u32,
    key: &[u8],
    values: Vec<Vec<u8>>,
    out: &mut dyn FnMut(u32, Record) -> Result<(), TaskError>,
) -> Result<(), TaskError> {
    let mut emitted = Vec::new();
    combiner(context, key, &mut values.into_iter(), &mut |r| {
        emitted.push(r)
    })
    .map_err(TaskError::Function)?;
    for record in emitted {
        if record.key != key {
            return Err(TaskError::Function(format!(
                "the combiner changed the key {:?} to {:?}",
                String::from_utf8_lossy(key),
                String::from_utf8_lossy(&record.key)
            )));
        }
        out(p, record)?;
    }
    Ok(())
}

/// The data file being written, partition after partition.
struct Writer {
    out: BufWriter<File>,
    sizes: Vec<u64>,
    records: u64,
}

impl Writer {
    fn write(&mut self, p: u32, record: &Record) -> Result<(), TaskError> {
        write_record(&mut self.out, record).map_err(io)?;
        self.sizes[p as usize] += record.size();
        self.records += 1;
        Ok(())
    }
}

/// A sorted run: a spill file, or the last buffer.
enum Source {
    File(BufReader<File>),
    Memory(std::vec::IntoIter<(u32, Record)>),
}

impl Source {
    fn next(&mut self) -> Result<Option<(u32, Record)>, TaskError> {
        match self {
            Source::Memory(items) => Ok(items.next()),
            Source::File(file) => {
                let mut p = [0; 4];
                if !crate::record::read_or_end(file, &mut p).map_err(io)? {
                    return Ok(None);
                }
                match read_record(file).map_err(io)? {
                    Some(record) => Ok(Some((u32::from_be_bytes(p), record))),
                    None => Err(TaskError::Corrupt(
                        "a spill file ends after a partition".to_owned(),
                    )),
                }
            }
        }
    }
}
