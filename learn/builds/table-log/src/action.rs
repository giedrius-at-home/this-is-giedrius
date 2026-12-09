//! Milestone 2: actions, commits and the names of the log.
//!
//! The log is the folder `_delta_log/`. Each commit is one object in it,
//! named by its **version** in twenty digits, zero-padded, as the lesson
//! *The transaction log* showed: `_delta_log/00000000000000000003.json`
//! is version 3. Because the width is fixed, the order of the names is
//! the order of the versions, and a listing returns the log in order.
//!
//! A commit is **newline-delimited JSON**: one action a line, each line a
//! JSON object with exactly one member, whose name says the kind of
//! action. The kinds and their fields are Delta's, with the same names,
//! and the fields are written in exactly this order (a field marked
//! "optional" is left out when it is `None`):
//!
//! ```text
//! {"commitInfo":{"timestamp":1796760060000,"operation":"WRITE","readVersion":0,"isBlindAppend":true}}
//! {"protocol":{"minReaderVersion":1,"minWriterVersion":2}}
//! {"metaData":{"id":"…","format":{"provider":"json","options":{}},"schemaString":"…","partitionColumns":["dt"],"configuration":{},"createdTime":1796760000000}}
//! {"txn":{"appId":"checkins-stream","version":0,"lastUpdated":1796760060000}}
//! {"remove":{"path":"dt=2026-12-08/part-a.jsonl","deletionTimestamp":1796760060000,"dataChange":true}}
//! {"add":{"path":"dt=2026-12-08/part-b.jsonl","partitionValues":{"dt":"2026-12-08"},"size":1286,"modificationTime":1796760060000,"dataChange":true,"stats":"{…}"}}
//! ```
//!
//! - `commitInfo`: `readVersion` is optional; `isBlindAppend` is always
//!   written, and read as `false` when it is missing.
//! - `metaData`: `format` is always `{"provider":"json","options":{}}`
//!   (this table's data files are JSON lines, not Parquet) and is not
//!   read back; `configuration` is an object of strings, in key order,
//!   and is read as empty when it is missing; `createdTime` is optional.
//!   `schemaString` is the schema as a JSON document in a string, in
//!   Delta's form (see [`Schema::to_schema_string`]).
//! - `add`: `partitionValues` is an object of strings in key order;
//!   `stats` is optional, and is the statistics as a JSON document in a
//!   string (see [`Stats::to_json_string`]), hence the escaped quotes in
//!   a real log.
//! - `remove`: `deletionTimestamp` is optional.
//! - `txn`: `lastUpdated` is optional.
//!
//! Each line is written with [`crate::json`]'s compact writer and ends in
//! `\n`.
//!
//! # Reading a commit
//!
//! [`parse_commit`] reads a commit back into actions, in order. It never
//! panics, whatever the bytes. It answers [`Error::Malformed`] with the
//! commit's path and the number of the first bad line (from 1) when a
//! line is not JSON, not an object of exactly one member, is empty, or is
//! an action of a known kind with a required field missing or of the
//! wrong type (a whole number for the numbers, `true` or `false` for
//! `dataChange` and `isBlindAppend`, strings for the rest, and a `stats`
//! or `schemaString` that does not parse). A field it does not know is
//! ignored, and so is a line whose action is of a kind it does not know
//! (`cdc`, `domainMetadata`, …), as the protocol asks of a reader. The
//! `\n` after the last line may be missing. A commit with no line at all
//! (no bytes, or a lone `\n`) is `Malformed` at line 1: a version is
//! never empty.

use std::collections::BTreeMap;

use crate::error::Error;
use crate::json::{self, Value};
use crate::rows::Row;

/// The folder of the log, as a prefix of paths.
pub const LOG_DIR: &str = "_delta_log/";

/// The pointer to the newest checkpoint (milestone 5).
pub const LAST_CHECKPOINT: &str = "_delta_log/_last_checkpoint";

/// The path of the commit of `version`:
/// `commit_path(3)` is `_delta_log/00000000000000000003.json`.
pub fn commit_path(version: u64) -> String {
    todo!()
}

/// The path of the checkpoint of `version` (milestone 5):
/// `checkpoint_path(10)` is
/// `_delta_log/00000000000000000010.checkpoint.json`.
pub fn checkpoint_path(version: u64) -> String {
    todo!()
}

/// What a path in the log is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFile {
    Commit(u64),
    Checkpoint(u64),
}

/// The commit or checkpoint a path names, if it names one: `_delta_log/`,
/// exactly twenty digits, and `.json` or `.checkpoint.json`. Anything
/// else (`_last_checkpoint`, a `.crc`, nineteen digits, a number too
/// large for a `u64`, a path in another folder) is `None`.
pub fn parse_log_path(path: &str) -> Option<LogFile> {
    todo!()
}

/// The type of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A whole number, `"long"` in the schema; [`Value::Int`] in a row.
    Long,
    /// Text, `"string"` in the schema; [`Value::Str`] in a row.
    String,
}

/// A column of the schema. Every column may be null.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
}

impl Field {
    pub fn new(name: &str, kind: Kind) -> Field {
        todo!()
    }
}

/// The columns of a table, in order.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Schema {
    pub fields: Vec<Field>,
}

impl Schema {
    pub fn new(fields: Vec<Field>) -> Schema {
        todo!()
    }

    /// The column named `name`.
    pub fn field(&self, name: &str) -> Option<&Field> {
        todo!()
    }

    /// The schema as Delta writes it in `schemaString`, compact, with
    /// every column nullable and with empty metadata:
    ///
    /// ```text
    /// {"type":"struct","fields":[{"name":"trip_id","type":"long","nullable":true,"metadata":{}},{"name":"dt","type":"string","nullable":true,"metadata":{}}]}
    /// ```
    pub fn to_schema_string(&self) -> String {
        todo!()
    }

    /// The schema a `schemaString` holds. Its `"type"` must be
    /// `"struct"`, and each field needs a `name` and a `type` of `"long"`
    /// or `"string"`; `nullable` and `metadata` are not read.
    ///
    /// # Errors
    ///
    /// Why the text is not such a schema.
    pub fn parse(text: &str) -> Result<Schema, String> {
        todo!()
    }
}

/// The versions of the protocol a client must implement to read and to
/// write the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Protocol {
    pub min_reader_version: i64,
    pub min_writer_version: i64,
}

/// What the table is: its id, its schema, how it is partitioned and its
/// properties.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub id: String,
    pub schema: Schema,
    pub partition_columns: Vec<String>,
    /// Table properties, such as `delta.checkpointInterval`.
    pub configuration: BTreeMap<String, String>,
    pub created_time: Option<i64>,
}

/// A file that a commit puts in the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddFile {
    /// Relative to the table's root.
    pub path: String,
    /// The value of each partition column for every row of the file.
    pub partition_values: BTreeMap<String, String>,
    /// In bytes.
    pub size: i64,
    pub modification_time: i64,
    /// False when the commit only rearranges rows that were already in
    /// the table, as a compaction does.
    pub data_change: bool,
    pub stats: Option<Stats>,
}

/// A file that a commit takes out of the table. It deletes nothing: the
/// file stays on the store, as a **tombstone**, until a vacuum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoveFile {
    pub path: String,
    pub deletion_timestamp: Option<i64>,
    pub data_change: bool,
}

/// How far an application has come: its own counter, recorded in the
/// same commit as its data (milestone 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Txn {
    pub app_id: String,
    pub version: i64,
    pub last_updated: Option<i64>,
}

/// Who did what, when. A reader of the table's contents ignores it,
/// except for its timestamp, which this table needs (see
/// `src/snapshot.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitInfo {
    pub timestamp: i64,
    pub operation: String,
    pub read_version: Option<u64>,
    pub is_blind_append: bool,
}

/// One line of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    CommitInfo(CommitInfo),
    Protocol(Protocol),
    Metadata(Metadata),
    Txn(Txn),
    Remove(RemoveFile),
    Add(AddFile),
}

/// The statistics of a data file, as Delta keeps them in its `add`.
///
/// Every map is keyed by column name, so its JSON lists the columns in
/// the order of their names.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Stats {
    pub num_records: u64,
    /// The least non-null value of each column that has one.
    pub min_values: BTreeMap<String, Value>,
    /// The greatest non-null value of each column that has one.
    pub max_values: BTreeMap<String, Value>,
    /// The nulls of each column the statistics cover.
    pub null_count: BTreeMap<String, u64>,
}

impl Stats {
    /// The statistics of `rows` over the columns `fields`. Every column
    /// gets a null count (a row that lacks the column counts as a null);
    /// a column with at least one non-null value gets a minimum and a
    /// maximum, numbers compared as numbers and strings byte by byte.
    /// Strings are kept whole, where Delta cuts them to 32 characters.
    pub fn of(rows: &[Row], fields: &[Field]) -> Stats {
        todo!()
    }

    /// The statistics as one line of JSON, the members in this order:
    ///
    /// ```text
    /// {"numRecords":2,"minValues":{"card":"c17","trip_id":9},"maxValues":{"card":"c41","trip_id":10},"nullCount":{"card":0,"trip_id":0}}
    /// ```
    pub fn to_json_string(&self) -> String {
        todo!()
    }

    /// The statistics a `stats` string holds. `numRecords` is required;
    /// the three maps are read as empty when missing. The values of
    /// `minValues` and `maxValues` must be numbers or strings, those of
    /// `nullCount` numbers of 0 or more.
    ///
    /// # Errors
    ///
    /// Why the text is not such statistics.
    pub fn parse(text: &str) -> Result<Stats, String> {
        todo!()
    }
}

impl Action {
    /// The action as the JSON object of one line of a commit.
    pub fn to_json(&self) -> Value {
        todo!()
    }

    /// The action a line's JSON object holds; `Ok(None)` for an action of
    /// a kind this table does not know.
    ///
    /// # Errors
    ///
    /// Why the object is not an action: not exactly one member, or a
    /// required field missing or of the wrong type.
    pub fn from_json(value: &Value) -> Result<Option<Action>, String> {
        todo!()
    }
}

/// The bytes of a commit holding `actions`, in the order given: each
/// action's JSON on a line of its own, every line ending in `\n`.
pub fn encode_commit(actions: &[Action]) -> Vec<u8> {
    todo!()
}

/// The actions of the commit at `path`, whose bytes are `bytes`, in order.
///
/// # Errors
///
/// [`Error::Malformed`] with `path` and the first bad line, as the
/// module's documentation says.
pub fn parse_commit(path: &str, bytes: &[u8]) -> Result<Vec<Action>, Error> {
    todo!()
}
