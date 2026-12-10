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
    format!("{LOG_DIR}{version:020}.json")
}

/// The path of the checkpoint of `version` (milestone 5):
/// `checkpoint_path(10)` is
/// `_delta_log/00000000000000000010.checkpoint.json`.
pub fn checkpoint_path(version: u64) -> String {
    format!("{LOG_DIR}{version:020}.checkpoint.json")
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
    let name = path.strip_prefix(LOG_DIR)?;
    let digits = name.get(..20)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let version: u64 = digits.parse().ok()?;
    match &name[20..] {
        ".json" => Some(LogFile::Commit(version)),
        ".checkpoint.json" => Some(LogFile::Checkpoint(version)),
        _ => None,
    }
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
        Field {
            name: name.to_owned(),
            kind,
        }
    }
}

/// The columns of a table, in order.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Schema {
    pub fields: Vec<Field>,
}

impl Schema {
    pub fn new(fields: Vec<Field>) -> Schema {
        Schema { fields }
    }

    /// The column named `name`.
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The schema as Delta writes it in `schemaString`, compact, with
    /// every column nullable and with empty metadata:
    ///
    /// ```text
    /// {"type":"struct","fields":[{"name":"trip_id","type":"long","nullable":true,"metadata":{}},{"name":"dt","type":"string","nullable":true,"metadata":{}}]}
    /// ```
    pub fn to_schema_string(&self) -> String {
        let fields = self
            .fields
            .iter()
            .map(|f| {
                json::object([
                    ("name", Value::from(f.name.as_str())),
                    (
                        "type",
                        Value::from(match f.kind {
                            Kind::Long => "long",
                            Kind::String => "string",
                        }),
                    ),
                    ("nullable", Value::Bool(true)),
                    ("metadata", Value::Object(Vec::new())),
                ])
            })
            .collect();
        json::object([
            ("type", Value::from("struct")),
            ("fields", Value::Array(fields)),
        ])
        .to_json()
    }

    /// The schema a `schemaString` holds. Its `"type"` must be
    /// `"struct"`, and each field needs a `name` and a `type` of `"long"`
    /// or `"string"`; `nullable` and `metadata` are not read.
    ///
    /// # Errors
    ///
    /// Why the text is not such a schema.
    pub fn parse(text: &str) -> Result<Schema, String> {
        let value = json::parse(text).map_err(|e| e.to_string())?;
        if value.get("type").and_then(Value::as_str) != Some("struct") {
            return Err("a schema whose type is not struct".to_owned());
        }
        let fields = value
            .get("fields")
            .and_then(Value::as_array)
            .ok_or("a schema without fields")?;
        let mut out = Vec::new();
        for field in fields {
            let name = field
                .get("name")
                .and_then(Value::as_str)
                .ok_or("a field without a name")?;
            let kind = match field.get("type").and_then(Value::as_str) {
                Some("long") => Kind::Long,
                Some("string") => Kind::String,
                _ => return Err(format!("the field {name:?} has a type this table lacks")),
            };
            out.push(Field::new(name, kind));
        }
        Ok(Schema { fields: out })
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
        let mut stats = Stats {
            num_records: rows.len() as u64,
            ..Stats::default()
        };
        for field in fields {
            let mut nulls = 0;
            let mut least: Option<&Value> = None;
            let mut most: Option<&Value> = None;
            for row in rows {
                match row.get(&field.name) {
                    None | Some(Value::Null) => nulls += 1,
                    Some(value) => {
                        if least.is_none_or(|l| value < l) {
                            least = Some(value);
                        }
                        if most.is_none_or(|m| value > m) {
                            most = Some(value);
                        }
                    }
                }
            }
            stats.null_count.insert(field.name.clone(), nulls);
            if let (Some(least), Some(most)) = (least, most) {
                stats.min_values.insert(field.name.clone(), least.clone());
                stats.max_values.insert(field.name.clone(), most.clone());
            }
        }
        stats
    }

    /// The statistics as one line of JSON, the members in this order:
    ///
    /// ```text
    /// {"numRecords":2,"minValues":{"card":"c17","trip_id":9},"maxValues":{"card":"c41","trip_id":10},"nullCount":{"card":0,"trip_id":0}}
    /// ```
    pub fn to_json_string(&self) -> String {
        let map = |m: &BTreeMap<String, Value>| {
            json::object(m.iter().map(|(k, v)| (k.as_str(), v.clone())))
        };
        json::object([
            ("numRecords", Value::Int(self.num_records as i64)),
            ("minValues", map(&self.min_values)),
            ("maxValues", map(&self.max_values)),
            (
                "nullCount",
                json::object(
                    self.null_count
                        .iter()
                        .map(|(k, n)| (k.as_str(), Value::Int(*n as i64))),
                ),
            ),
        ])
        .to_json()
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
        let value = json::parse(text).map_err(|e| e.to_string())?;
        let count = |v: &Value| v.as_i64().and_then(|n| u64::try_from(n).ok());
        let num_records = value
            .get("numRecords")
            .and_then(count)
            .ok_or("stats without a numRecords")?;
        let bounds = |name: &str| -> Result<BTreeMap<String, Value>, String> {
            let Some(found) = value.get(name) else {
                return Ok(BTreeMap::new());
            };
            let members = found
                .as_object()
                .ok_or(format!("{name} is not an object"))?;
            members
                .iter()
                .map(|(k, v)| match v {
                    Value::Int(_) | Value::Str(_) => Ok((k.clone(), v.clone())),
                    _ => Err(format!("{name}.{k} is not a number or a string")),
                })
                .collect()
        };
        let min_values = bounds("minValues")?;
        let max_values = bounds("maxValues")?;
        let null_count = match value.get("nullCount") {
            None => BTreeMap::new(),
            Some(found) => found
                .as_object()
                .ok_or("nullCount is not an object")?
                .iter()
                .map(|(k, v)| {
                    count(v)
                        .map(|n| (k.clone(), n))
                        .ok_or(format!("nullCount.{k} is not a count"))
                })
                .collect::<Result<_, _>>()?,
        };
        Ok(Stats {
            num_records,
            min_values,
            max_values,
            null_count,
        })
    }
}

fn strings(map: &BTreeMap<String, String>) -> Value {
    json::object(
        map.iter()
            .map(|(k, v)| (k.as_str(), Value::from(v.as_str()))),
    )
}

impl Action {
    /// The action as the JSON object of one line of a commit.
    pub fn to_json(&self) -> Value {
        let (kind, body) = match self {
            Action::CommitInfo(c) => {
                let mut body = vec![
                    ("timestamp", Value::Int(c.timestamp)),
                    ("operation", Value::from(c.operation.as_str())),
                ];
                if let Some(v) = c.read_version {
                    body.push(("readVersion", Value::Int(v as i64)));
                }
                body.push(("isBlindAppend", Value::Bool(c.is_blind_append)));
                ("commitInfo", body)
            }
            Action::Protocol(p) => (
                "protocol",
                vec![
                    ("minReaderVersion", Value::Int(p.min_reader_version)),
                    ("minWriterVersion", Value::Int(p.min_writer_version)),
                ],
            ),
            Action::Metadata(m) => {
                let mut body = vec![
                    ("id", Value::from(m.id.as_str())),
                    (
                        "format",
                        json::object([
                            ("provider", Value::from("json")),
                            ("options", Value::Object(Vec::new())),
                        ]),
                    ),
                    ("schemaString", Value::from(m.schema.to_schema_string())),
                    (
                        "partitionColumns",
                        Value::Array(
                            m.partition_columns
                                .iter()
                                .map(|c| Value::from(c.as_str()))
                                .collect(),
                        ),
                    ),
                    ("configuration", strings(&m.configuration)),
                ];
                if let Some(t) = m.created_time {
                    body.push(("createdTime", Value::Int(t)));
                }
                ("metaData", body)
            }
            Action::Txn(t) => {
                let mut body = vec![
                    ("appId", Value::from(t.app_id.as_str())),
                    ("version", Value::Int(t.version)),
                ];
                if let Some(at) = t.last_updated {
                    body.push(("lastUpdated", Value::Int(at)));
                }
                ("txn", body)
            }
            Action::Remove(r) => {
                let mut body = vec![("path", Value::from(r.path.as_str()))];
                if let Some(at) = r.deletion_timestamp {
                    body.push(("deletionTimestamp", Value::Int(at)));
                }
                body.push(("dataChange", Value::Bool(r.data_change)));
                ("remove", body)
            }
            Action::Add(a) => {
                let mut body = vec![
                    ("path", Value::from(a.path.as_str())),
                    ("partitionValues", strings(&a.partition_values)),
                    ("size", Value::Int(a.size)),
                    ("modificationTime", Value::Int(a.modification_time)),
                    ("dataChange", Value::Bool(a.data_change)),
                ];
                if let Some(stats) = &a.stats {
                    body.push(("stats", Value::from(stats.to_json_string())));
                }
                ("add", body)
            }
        };
        json::object([(kind, json::object(body))])
    }

    /// The action a line's JSON object holds; `Ok(None)` for an action of
    /// a kind this table does not know.
    ///
    /// # Errors
    ///
    /// Why the object is not an action: not exactly one member, or a
    /// required field missing or of the wrong type.
    pub fn from_json(value: &Value) -> Result<Option<Action>, String> {
        let members = value.as_object().ok_or("a line that is not an object")?;
        let [(kind, body)] = members else {
            return Err(format!("{} members where one is needed", members.len()));
        };
        let field = |name: &str| {
            body.get(name)
                .ok_or_else(|| format!("{kind} without {name}"))
        };
        let string = |name: &str| -> Result<String, String> {
            field(name)?
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{kind}.{name} is not a string"))
        };
        let int = |name: &str| -> Result<i64, String> {
            field(name)?
                .as_i64()
                .ok_or_else(|| format!("{kind}.{name} is not a whole number"))
        };
        let boolean = |name: &str| -> Result<bool, String> {
            field(name)?
                .as_bool()
                .ok_or_else(|| format!("{kind}.{name} is not true or false"))
        };
        let optional_int = |name: &str| -> Result<Option<i64>, String> {
            match body.get(name) {
                None => Ok(None),
                Some(_) => int(name).map(Some),
            }
        };
        let string_map = |name: &str| -> Result<BTreeMap<String, String>, String> {
            let Some(found) = body.get(name) else {
                return Ok(BTreeMap::new());
            };
            found
                .as_object()
                .ok_or_else(|| format!("{kind}.{name} is not an object"))?
                .iter()
                .map(|(k, v)| {
                    v.as_str()
                        .map(|s| (k.clone(), s.to_owned()))
                        .ok_or_else(|| format!("{kind}.{name}.{k} is not a string"))
                })
                .collect()
        };
        if body.as_object().is_none() {
            return Err(format!("{kind} is not an object"));
        }
        let action = match kind.as_str() {
            "commitInfo" => Action::CommitInfo(CommitInfo {
                timestamp: int("timestamp")?,
                operation: string("operation")?,
                read_version: optional_int("readVersion")?
                    .map(|v| u64::try_from(v).map_err(|_| "a negative readVersion".to_owned()))
                    .transpose()?,
                is_blind_append: match body.get("isBlindAppend") {
                    None => false,
                    Some(_) => boolean("isBlindAppend")?,
                },
            }),
            "protocol" => Action::Protocol(Protocol {
                min_reader_version: int("minReaderVersion")?,
                min_writer_version: int("minWriterVersion")?,
            }),
            "metaData" => Action::Metadata(Metadata {
                id: string("id")?,
                schema: Schema::parse(&string("schemaString")?)?,
                partition_columns: field("partitionColumns")?
                    .as_array()
                    .ok_or("metaData.partitionColumns is not an array")?
                    .iter()
                    .map(|c| {
                        c.as_str()
                            .map(str::to_owned)
                            .ok_or("a partition column that is not a string".to_owned())
                    })
                    .collect::<Result<_, _>>()?,
                configuration: string_map("configuration")?,
                created_time: optional_int("createdTime")?,
            }),
            "txn" => Action::Txn(Txn {
                app_id: string("appId")?,
                version: int("version")?,
                last_updated: optional_int("lastUpdated")?,
            }),
            "remove" => Action::Remove(RemoveFile {
                path: string("path")?,
                deletion_timestamp: optional_int("deletionTimestamp")?,
                data_change: boolean("dataChange")?,
            }),
            "add" => Action::Add(AddFile {
                path: string("path")?,
                partition_values: {
                    field("partitionValues")?;
                    string_map("partitionValues")?
                },
                size: int("size")?,
                modification_time: int("modificationTime")?,
                data_change: boolean("dataChange")?,
                stats: match body.get("stats") {
                    None => None,
                    Some(_) => Some(Stats::parse(&string("stats")?)?),
                },
            }),
            _ => return Ok(None),
        };
        Ok(Some(action))
    }
}

/// The bytes of a commit holding `actions`, in the order given: each
/// action's JSON on a line of its own, every line ending in `\n`.
pub fn encode_commit(actions: &[Action]) -> Vec<u8> {
    let mut out = String::new();
    for action in actions {
        action.to_json().write(&mut out);
        out.push('\n');
    }
    out.into_bytes()
}

/// The actions of the commit at `path`, whose bytes are `bytes`, in order.
///
/// # Errors
///
/// [`Error::Malformed`] with `path` and the first bad line, as the
/// module's documentation says.
pub fn parse_commit(path: &str, bytes: &[u8]) -> Result<Vec<Action>, Error> {
    let bad = |line: usize, why: String| Error::Malformed {
        path: path.to_owned(),
        line,
        why,
    };
    let mut actions = Vec::new();
    let body = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    if body.is_empty() {
        return Err(bad(1, "an empty commit".to_owned()));
    }
    for (i, line) in body.split(|&b| b == b'\n').enumerate() {
        let text = std::str::from_utf8(line).map_err(|_| bad(i + 1, "not UTF-8".to_owned()))?;
        if text.is_empty() {
            return Err(bad(i + 1, "an empty line".to_owned()));
        }
        let value = json::parse(text).map_err(|e| bad(i + 1, e.to_string()))?;
        if let Some(action) = Action::from_json(&value).map_err(|why| bad(i + 1, why))? {
            actions.push(action);
        }
    }
    Ok(actions)
}
