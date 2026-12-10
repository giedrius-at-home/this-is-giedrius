//! Milestone 1: schemas, batches, tables, and a loader from CSV.
//!
//! A [`Batch`] is a set of columns of the same length, at most
//! [`BATCH_ROWS`] rows: the unit that every operator of the vectorised
//! engine takes and gives, a `DataChunk` in DuckDB and a record batch in
//! Arrow. A [`Table`] is a schema and a list of batches. Every batch of a
//! table has between 1 and [`BATCH_ROWS`] rows: an empty table has no
//! batches, not an empty one. Every batch, and so every schema of a
//! table, has at least one column.
//!
//! # CSV
//!
//! [`Table::read_csv`], which is written for you, reads text in the
//! plainest form of CSV, the one the program's `gen` writes:
//!
//! - lines as [`std::io::BufRead::lines`] splits them (`\n` or `\r\n`);
//! - the first line is the header: the schema's names, in order, joined
//!   by commas, or the file is refused;
//! - every later line is one row, of exactly as many fields as the schema
//!   has, split at every comma. There is no quoting, so a value cannot
//!   hold a comma or a line break, and a blank line is a row of one
//!   empty field;
//! - an empty field is NULL, whatever the type (so an empty string cannot
//!   be written);
//! - `Int64` is read by `str::parse::<i64>`, `Float64` by
//!   `str::parse::<f64>`, `Bool` is `true` or `false`, and `Utf8` is the
//!   field as it is.
//!
//! The rows fill batches of `batch_rows` in order, the last one shorter.

use std::io::BufRead;

use crate::column::{Column, DataType, Value};
use crate::error::Error;

/// The most rows a batch may have: X100's default, half of DuckDB's 2 048
/// (the lesson *Volcano against vectorised execution*).
pub const BATCH_ROWS: usize = 1024;

/// A column's name and type. Every column may hold NULL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub data_type: DataType,
}

impl Field {
    pub fn new(name: &str, data_type: DataType) -> Field {
        Field {
            name: name.to_owned(),
            data_type,
        }
    }
}

/// The columns of a table or of an operator's output, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schema {
    pub fields: Vec<Field>,
}

impl Schema {
    pub fn new(fields: Vec<Field>) -> Schema {
        Schema { fields }
    }

    /// The position of the column named `name`, if there is one (the
    /// first, if there are two).
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.name == name)
    }

    /// The position of the column named `name`.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] with the name, when there is none.
    pub fn index(&self, name: &str) -> Result<usize, Error> {
        self.index_of(name)
            .ok_or_else(|| Error::UnknownColumn(name.to_owned()))
    }
}

/// Columns of the same length: the unit of work of the vectorised engine.
#[derive(Clone, Debug)]
pub struct Batch {
    columns: Vec<Column>,
}

impl Batch {
    /// A batch of the columns. Panics when there are none (a batch has at
    /// least one column, so that it knows its length) or when their
    /// lengths differ.
    pub fn new(columns: Vec<Column>) -> Batch {
        assert!(!columns.is_empty(), "a batch of no columns");
        let len = columns[0].len();
        assert!(
            columns.iter().all(|c| c.len() == len),
            "a batch of columns of different lengths"
        );
        Batch { columns }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.columns[0].len()
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// Column `i`. Panics when there is no such column.
    pub fn column(&self, i: usize) -> &Column {
        &self.columns[i]
    }

    /// Row `i`, a value from each column.
    pub fn row(&self, i: usize) -> Vec<Value> {
        self.columns.iter().map(|c| c.value(i)).collect()
    }

    /// A new batch of the rows at `indexes`, in that order, as
    /// [`Column::take`] picks them.
    pub fn take(&self, indexes: &[u32]) -> Batch {
        Batch {
            columns: self.columns.iter().map(|c| c.take(indexes)).collect(),
        }
    }

    /// A new batch of the `len` rows from `start`.
    pub fn slice(&self, start: usize, len: usize) -> Batch {
        Batch {
            columns: self.columns.iter().map(|c| c.slice(start, len)).collect(),
        }
    }
}

/// A schema and its batches.
#[derive(Clone, Debug)]
pub struct Table {
    schema: Schema,
    batches: Vec<Batch>,
}

impl Table {
    /// A table of the batches. Panics when a batch has no rows or more
    /// than [`BATCH_ROWS`], or does not have the schema's number of
    /// columns and their types.
    pub fn new(schema: Schema, batches: Vec<Batch>) -> Table {
        for batch in &batches {
            assert!(
                (1..=BATCH_ROWS).contains(&batch.len()),
                "a batch of {} rows",
                batch.len()
            );
            assert_eq!(
                batch.columns().len(),
                schema.fields.len(),
                "a batch of {} columns for a schema of {}",
                batch.columns().len(),
                schema.fields.len()
            );
            for (column, field) in batch.columns().iter().zip(&schema.fields) {
                assert_eq!(column.data_type(), field.data_type, "column {}", field.name);
            }
        }
        Table { schema, batches }
    }

    /// A table of `rows`, in batches of `batch_rows` (the last shorter).
    /// Panics when `batch_rows` is 0 or more than [`BATCH_ROWS`].
    ///
    /// # Errors
    ///
    /// [`Error::Type`] when a row has another number of values than the
    /// schema has columns, or a value is not NULL and of another type than
    /// its column.
    pub fn from_rows(
        schema: Schema,
        rows: &[Vec<Value>],
        batch_rows: usize,
    ) -> Result<Table, Error> {
        assert!(
            (1..=BATCH_ROWS).contains(&batch_rows),
            "batches of {batch_rows} rows"
        );
        let mut builder = Builder::new(&schema, batch_rows);
        for row in rows {
            if row.len() != schema.fields.len() {
                return Err(Error::Type(format!(
                    "a row of {} values for {} columns",
                    row.len(),
                    schema.fields.len()
                )));
            }
            builder.push(row)?;
        }
        let batches = builder.finish();
        Ok(Table::new(schema, batches))
    }

    /// Reads a table from CSV text, as this module's documentation says,
    /// into batches of `batch_rows`. Panics when `batch_rows` is 0 or more
    /// than [`BATCH_ROWS`].
    ///
    /// It is written for you, and stands on your [`Table::from_rows`]: it
    /// checks the header, turns each line into a row of [`Value`]s, and
    /// hands the rows to `from_rows` a batch at a time, so that no more
    /// than one batch of them is held as values.
    ///
    /// # Errors
    ///
    /// [`Error::Csv`] with the number of the line (the header is line 1)
    /// for a header that is missing or other than the schema's names, a
    /// line of another number of fields, or a field its type cannot read;
    /// [`Error::Io`] when reading fails.
    pub fn read_csv(
        reader: impl BufRead,
        schema: Schema,
        batch_rows: usize,
    ) -> Result<Table, Error> {
        assert!(
            (1..=BATCH_ROWS).contains(&batch_rows),
            "batches of {batch_rows} rows"
        );
        let mut lines = reader.lines();
        let header = lines.next().transpose()?.ok_or_else(|| Error::Csv {
            line: 1,
            message: "no header".to_owned(),
        })?;
        let names: Vec<&str> = schema.fields.iter().map(|f| f.name.as_str()).collect();
        if header != names.join(",") {
            return Err(Error::Csv {
                line: 1,
                message: format!("the header is {header:?}, not {:?}", names.join(",")),
            });
        }
        let mut batches = Vec::new();
        let mut rows: Vec<Vec<Value>> = Vec::with_capacity(batch_rows);
        // The rows read so far, made into one batch of the table.
        let flush = |rows: &mut Vec<Vec<Value>>, batches: &mut Vec<Batch>| {
            let part = Table::from_rows(schema.clone(), rows, batch_rows)?;
            batches.extend_from_slice(part.batches());
            rows.clear();
            Ok::<(), Error>(())
        };
        for (at, line) in lines.enumerate() {
            let line_number = at + 2;
            let line = line?;
            let bad = |message: String| Error::Csv {
                line: line_number,
                message,
            };
            let mut row = Vec::with_capacity(schema.fields.len());
            for (n, field) in line.split(',').enumerate() {
                let Some(column) = schema.fields.get(n) else {
                    return Err(bad(format!("more than {} fields", schema.fields.len())));
                };
                row.push(
                    parse(field, column.data_type)
                        .ok_or_else(|| bad(format!("{field:?} is not a {:?}", column.data_type)))?,
                );
            }
            if row.len() != schema.fields.len() {
                return Err(bad(format!(
                    "{} fields, not {}",
                    row.len(),
                    schema.fields.len()
                )));
            }
            rows.push(row);
            if rows.len() == batch_rows {
                flush(&mut rows, &mut batches)?;
            }
        }
        if !rows.is_empty() {
            flush(&mut rows, &mut batches)?;
        }
        Ok(Table::new(schema, batches))
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn batches(&self) -> &[Batch] {
        &self.batches
    }

    /// The rows of all the batches.
    pub fn num_rows(&self) -> usize {
        self.batches.iter().map(Batch::len).sum()
    }

    /// Every row, batch by batch, in order.
    pub fn rows(&self) -> Vec<Vec<Value>> {
        self.batches
            .iter()
            .flat_map(|b| (0..b.len()).map(|i| b.row(i)))
            .collect()
    }

    /// The same rows in the same order, in batches of `batch_rows` (the
    /// last shorter). Panics when `batch_rows` is 0 or more than
    /// [`BATCH_ROWS`].
    pub fn rebatch(&self, batch_rows: usize) -> Table {
        assert!(
            (1..=BATCH_ROWS).contains(&batch_rows),
            "batches of {batch_rows} rows"
        );
        let mut batches = Vec::new();
        let mut pending: Vec<Batch> = Vec::new();
        let mut pending_rows = 0;
        for batch in &self.batches {
            let mut start = 0;
            while start < batch.len() {
                let len = (batch.len() - start).min(batch_rows - pending_rows);
                pending.push(batch.slice(start, len));
                pending_rows += len;
                start += len;
                if pending_rows == batch_rows {
                    batches.push(concat(&pending));
                    pending.clear();
                    pending_rows = 0;
                }
            }
        }
        if pending_rows > 0 {
            batches.push(concat(&pending));
        }
        Table::new(self.schema.clone(), batches)
    }
}

/// One batch of the rows of several, in order.
fn concat(batches: &[Batch]) -> Batch {
    if batches.len() == 1 {
        return batches[0].clone();
    }
    Batch::new(concat_columns(batches))
}

/// For each column of the batches, one column of all their rows in order.
/// Panics when there are no batches.
pub(crate) fn concat_columns(batches: &[Batch]) -> Vec<Column> {
    (0..batches[0].columns().len())
        .map(|c| {
            let parts: Vec<&Column> = batches.iter().map(|b| b.column(c)).collect();
            crate::column::concat(parts[0].data_type(), &parts)
        })
        .collect()
}

/// A field of a CSV line as a value of its column's type.
fn parse(field: &str, data_type: DataType) -> Option<Value> {
    if field.is_empty() {
        return Some(Value::Null);
    }
    Some(match data_type {
        DataType::Int64 => Value::Int64(field.parse().ok()?),
        DataType::Float64 => Value::Float64(field.parse().ok()?),
        DataType::Bool => match field {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => return None,
        },
        DataType::Utf8 => Value::Utf8(field.to_owned()),
    })
}

/// Rows pushed one at a time into columns, cut into batches.
struct Builder<'a> {
    schema: &'a Schema,
    batch_rows: usize,
    columns: Vec<Column>,
    batches: Vec<Batch>,
}

impl<'a> Builder<'a> {
    fn new(schema: &'a Schema, batch_rows: usize) -> Builder<'a> {
        Builder {
            schema,
            batch_rows,
            columns: Self::empty(schema),
            batches: Vec::new(),
        }
    }

    fn empty(schema: &Schema) -> Vec<Column> {
        schema
            .fields
            .iter()
            .map(|f| Column::new(f.data_type))
            .collect()
    }

    /// Adds a row of the right length.
    fn push(&mut self, row: &[Value]) -> Result<(), Error> {
        // Check every value first, so that a bad row leaves no column longer
        // than the others.
        for (value, field) in row.iter().zip(&self.schema.fields) {
            if let Some(t) = value.data_type()
                && t != field.data_type
            {
                return Err(Error::Type(format!(
                    "{value:?} in column {} of {:?}",
                    field.name, field.data_type
                )));
            }
        }
        for (column, value) in self.columns.iter_mut().zip(row) {
            column.push(value)?;
        }
        if self.columns[0].len() == self.batch_rows {
            let full = std::mem::replace(&mut self.columns, Self::empty(self.schema));
            self.batches.push(Batch::new(full));
        }
        Ok(())
    }

    fn finish(mut self) -> Vec<Batch> {
        if !self.columns.is_empty() && !self.columns[0].is_empty() {
            self.batches.push(Batch::new(self.columns));
        }
        self.batches
    }
}
