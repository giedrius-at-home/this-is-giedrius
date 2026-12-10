//! The logical plan: a tree of operators, built with a few methods in
//! place of a SQL parser.
//!
//! ```
//! use std::sync::Arc;
//! use query_engine::{Agg, DataType, Field, Plan, Schema, SortKey, Table, col, lit};
//!
//! let trips = Arc::new(Table::new(
//!     Schema::new(vec![
//!         Field::new("station_id", DataType::Int64),
//!         Field::new("fare_cents", DataType::Int64),
//!     ]),
//!     vec![],
//! ));
//! // SELECT t.station_id, sum(t.fare_cents) AS total FROM trips t
//! // WHERE t.fare_cents > 400 GROUP BY t.station_id ORDER BY total DESC LIMIT 10
//! let plan = Plan::scan("t", trips)
//!     .filter(col("t.fare_cents").gt(lit(400)))
//!     .aggregate(&["t.station_id"], vec![Agg::sum("t.fare_cents", "total")])
//!     .sort(vec![SortKey::desc("total")])
//!     .limit(10);
//! assert_eq!(
//!     plan.to_string(),
//!     "Limit 10
//!   Sort [total DESC NULLS LAST]
//!     Aggregate [t.station_id] [sum(t.fare_cents) AS total]
//!       Filter t.fare_cents > 400
//!         Scan t [t.station_id, t.fare_cents]
//! "
//! );
//! ```
//!
//! # Names
//!
//! A scan names its columns `alias.column`, as `FROM trips t` lets SQL
//! write `t.fare_cents`. Every other node names its output columns as
//! [`Plan::schema`] says: a filter, a sort and a limit keep their input's
//! names, a projection and an aggregate give the names they are told, and
//! a join puts its two inputs' columns side by side. Expressions and keys
//! refer to columns by these names.
//!
//! # The nodes, and their schemas
//!
//! [`Plan::schema`], which is written for you, works out a node's output
//! columns and checks the node:
//!
//! - **Scan**: the table's columns at `columns`, in that order, named
//!   `alias.name`.
//! - **Filter**: its input's columns. The predicate must be a `Bool`.
//! - **Project**: one column for each expression, of its type and named
//!   as given. There is at least one expression.
//! - **Aggregate**: the `group_by` columns, with their names and types,
//!   then one column for each aggregate, named as given (see [`AggFunc`]
//!   for the types). A key may not be `Float64`. There is at least one key
//!   or one aggregate.
//! - **Join**: for `Inner` and `Left`, the left input's columns and then
//!   the right's, which must not share a name; for `Semi` and `Anti`, the
//!   left's alone. `on` pairs a column of the left with one of the right,
//!   at least one pair, each pair of the same type and not `Float64`.
//! - **Sort**: its input's columns. There is at least one key.
//! - **Limit**: its input's columns.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use crate::column::{DataType, Value};
use crate::error::Error;
use crate::expr::{BinaryOp, Expr};
use crate::table::{Field, Schema, Table};

/// A node of the logical plan and the tree below it.
#[derive(Clone, Debug)]
pub enum Plan {
    /// The rows of a table, with the columns at `columns` (indexes into
    /// the table's schema, in the order they are given).
    Scan {
        alias: String,
        table: Arc<Table>,
        columns: Vec<usize>,
    },
    /// The rows for which `predicate` is true.
    Filter { input: Box<Plan>, predicate: Expr },
    /// For each row, the expressions' values, each named.
    Project {
        input: Box<Plan>,
        exprs: Vec<(Expr, String)>,
    },
    /// One row for each group of equal keys, of the keys and the
    /// aggregates. With no key, one row for the whole input, even when it
    /// is empty.
    Aggregate {
        input: Box<Plan>,
        group_by: Vec<String>,
        aggs: Vec<Agg>,
    },
    /// The rows of `left` and `right` whose `on` columns are equal; `build`
    /// says which input the hash table is built on.
    Join {
        left: Box<Plan>,
        right: Box<Plan>,
        kind: JoinKind,
        on: Vec<(String, String)>,
        build: Side,
    },
    /// Its input's rows in the order of `keys`.
    Sort {
        input: Box<Plan>,
        keys: Vec<SortKey>,
    },
    /// The first `n` rows of its input.
    Limit { input: Box<Plan>, n: usize },
}

/// Which rows a join gives (the lesson *Hash joins, sort-merge joins and
/// when each wins*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    /// A row for each pair of a left and a right row whose keys are equal.
    Inner,
    /// As `Inner`, and each left row with no partner once more, with NULL
    /// in every right column.
    Left,
    /// Each left row that has a partner, once, however many it has: `WHERE
    /// EXISTS`.
    Semi,
    /// Each left row that has no partner: `WHERE NOT EXISTS`. A left row
    /// with a NULL key has no partner, so it is kept (where `NOT IN` would
    /// keep nothing at all).
    Anti,
}

/// One of a join's two inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What an aggregate computes over the rows of a group.
///
/// NULL inputs are skipped by every function but `CountStar`. Over a group
/// with no value that is not NULL, `Count` is 0 and the others are NULL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AggFunc {
    /// `count(*)`: the rows, an `Int64`. It takes no column.
    CountStar,
    /// `count(column)`: the values that are not NULL, an `Int64`.
    Count,
    /// The total of an `Int64` column (an `Int64`, wrapping on overflow)
    /// or of a `Float64` column (a `Float64`).
    Sum,
    /// The smallest value of a column of any type, compared as a sort
    /// compares it ([`crate::compare_values`], ascending).
    Min,
    /// The largest, likewise.
    Max,
    /// The mean of an `Int64` or `Float64` column, a `Float64`: each value
    /// taken as `f64` (an `i64` by `as f64`) and added as `f64`, and the
    /// total divided by the count.
    Avg,
}

/// One aggregate of an `Aggregate` node: a function, the column it reads
/// (`None` for `CountStar`), and the name of its output column.
#[derive(Clone, Debug, PartialEq)]
pub struct Agg {
    pub func: AggFunc,
    pub column: Option<String>,
    pub name: String,
}

impl Agg {
    pub fn count_star(name: &str) -> Agg {
        Agg {
            func: AggFunc::CountStar,
            column: None,
            name: name.to_owned(),
        }
    }

    fn of(func: AggFunc, column: &str, name: &str) -> Agg {
        Agg {
            func,
            column: Some(column.to_owned()),
            name: name.to_owned(),
        }
    }

    pub fn count(column: &str, name: &str) -> Agg {
        Agg::of(AggFunc::Count, column, name)
    }

    pub fn sum(column: &str, name: &str) -> Agg {
        Agg::of(AggFunc::Sum, column, name)
    }

    pub fn min(column: &str, name: &str) -> Agg {
        Agg::of(AggFunc::Min, column, name)
    }

    pub fn max(column: &str, name: &str) -> Agg {
        Agg::of(AggFunc::Max, column, name)
    }

    pub fn avg(column: &str, name: &str) -> Agg {
        Agg::of(AggFunc::Avg, column, name)
    }
}

/// One key of a sort: a column, its direction, and where its NULLs go.
/// [`SortKey::asc`] and [`SortKey::desc`] put NULLs last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortKey {
    pub column: String,
    pub descending: bool,
    pub nulls_first: bool,
}

impl SortKey {
    pub fn asc(column: &str) -> SortKey {
        SortKey {
            column: column.to_owned(),
            descending: false,
            nulls_first: false,
        }
    }

    pub fn desc(column: &str) -> SortKey {
        SortKey {
            descending: true,
            ..SortKey::asc(column)
        }
    }

    /// The same key with its NULLs first.
    pub fn nulls_first(self) -> SortKey {
        SortKey {
            nulls_first: true,
            ..self
        }
    }
}

// The builders are written for you: they only make the tree.
impl Plan {
    /// A scan of every column of `table`, in order.
    pub fn scan(alias: &str, table: Arc<Table>) -> Plan {
        let columns = (0..table.schema().fields.len()).collect();
        Plan::Scan {
            alias: alias.to_owned(),
            table,
            columns,
        }
    }

    pub fn filter(self, predicate: Expr) -> Plan {
        Plan::Filter {
            input: Box::new(self),
            predicate,
        }
    }

    pub fn project(self, exprs: Vec<(Expr, &str)>) -> Plan {
        Plan::Project {
            input: Box::new(self),
            exprs: exprs
                .into_iter()
                .map(|(e, name)| (e, name.to_owned()))
                .collect(),
        }
    }

    pub fn aggregate(self, group_by: &[&str], aggs: Vec<Agg>) -> Plan {
        Plan::Aggregate {
            input: Box::new(self),
            group_by: group_by.iter().map(|&k| k.to_owned()).collect(),
            aggs,
        }
    }

    /// A join that builds on the right, until the optimiser says
    /// otherwise.
    pub fn join(self, right: Plan, kind: JoinKind, on: &[(&str, &str)]) -> Plan {
        Plan::Join {
            left: Box::new(self),
            right: Box::new(right),
            kind,
            on: on
                .iter()
                .map(|&(l, r)| (l.to_owned(), r.to_owned()))
                .collect(),
            build: Side::Right,
        }
    }

    pub fn sort(self, keys: Vec<SortKey>) -> Plan {
        Plan::Sort {
            input: Box::new(self),
            keys,
        }
    }

    pub fn limit(self, n: usize) -> Plan {
        Plan::Limit {
            input: Box::new(self),
            n,
        }
    }

    /// The node's name, for messages: `"Scan"`, `"Filter"` and so on.
    pub fn name(&self) -> &'static str {
        match self {
            Plan::Scan { .. } => "Scan",
            Plan::Filter { .. } => "Filter",
            Plan::Project { .. } => "Project",
            Plan::Aggregate { .. } => "Aggregate",
            Plan::Join { .. } => "Join",
            Plan::Sort { .. } => "Sort",
            Plan::Limit { .. } => "Limit",
        }
    }
}

impl Plan {
    /// The schema of the node's output, as this module's documentation
    /// says, after checking the node and everything below it. It is
    /// written for you: it is a binder's work, names and types, which a
    /// real engine does once between the parser and the optimiser, and
    /// [`crate::physical`] calls it before it builds any operator. Read
    /// it to see what each node refuses. It looks names up with
    /// [`Schema::index`] and types expressions with [`Expr::bind`], so it
    /// works once milestones 1 and 2 do.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] for a name its input does not have,
    /// [`Error::DuplicateColumn`] for two outputs of one name, and
    /// [`Error::Type`] for everything else the documentation refuses.
    pub fn schema(&self) -> Result<Schema, Error> {
        match self {
            Plan::Scan {
                alias,
                table,
                columns,
            } => {
                // The scan is where the names `alias.column` are made.
                let fields = &table.schema().fields;
                Ok(Schema::new(
                    columns
                        .iter()
                        .map(|&c| {
                            Field::new(&format!("{alias}.{}", fields[c].name), fields[c].data_type)
                        })
                        .collect(),
                ))
            }
            Plan::Filter { input, predicate } => {
                let schema = input.schema()?;
                // Binding checks every name and every operand's type; what
                // is left to check is that the whole is a truth value.
                let t = predicate.bind(&schema)?.data_type();
                if t != DataType::Bool {
                    return Err(Error::Type(format!("a filter on a {t:?}")));
                }
                Ok(schema)
            }
            Plan::Project { input, exprs } => {
                let schema = input.schema()?;
                if exprs.is_empty() {
                    return Err(Error::Type("a projection of nothing".to_owned()));
                }
                let mut fields = Vec::with_capacity(exprs.len());
                for (expr, name) in exprs {
                    fields.push(Field::new(name, expr.bind(&schema)?.data_type()));
                }
                unique(Schema::new(fields))
            }
            Plan::Aggregate {
                input,
                group_by,
                aggs,
            } => {
                let schema = input.schema()?;
                if group_by.is_empty() && aggs.is_empty() {
                    return Err(Error::Type("an aggregate of nothing".to_owned()));
                }
                // The keys keep their names and types; each aggregate's
                // type follows from its function and its column.
                let mut fields = Vec::new();
                for key in group_by {
                    let field = &schema.fields[schema.index(key)?];
                    if field.data_type == DataType::Float64 {
                        return Err(Error::Type(format!("a Float64 key, {key}")));
                    }
                    fields.push(field.clone());
                }
                for agg in aggs {
                    fields.push(Field::new(&agg.name, agg_type(agg, &schema)?));
                }
                unique(Schema::new(fields))
            }
            Plan::Join {
                left,
                right,
                kind,
                on,
                ..
            } => {
                // A key of `on` is looked up on its own side: the first of
                // each pair on the left, the second on the right.
                let (l, r) = (left.schema()?, right.schema()?);
                if on.is_empty() {
                    return Err(Error::Type("a join with no key".to_owned()));
                }
                for (a, b) in on {
                    let (ta, tb) = (
                        l.fields[l.index(a)?].data_type,
                        r.fields[r.index(b)?].data_type,
                    );
                    if ta != tb || ta == DataType::Float64 {
                        return Err(Error::Type(format!(
                            "a join of {a} ({ta:?}) with {b} ({tb:?})"
                        )));
                    }
                }
                match kind {
                    JoinKind::Semi | JoinKind::Anti => Ok(l),
                    JoinKind::Inner | JoinKind::Left => {
                        let mut fields = l.fields;
                        fields.extend(r.fields);
                        unique(Schema::new(fields))
                    }
                }
            }
            Plan::Sort { input, keys } => {
                let schema = input.schema()?;
                if keys.is_empty() {
                    return Err(Error::Type("a sort with no key".to_owned()));
                }
                for key in keys {
                    schema.index(&key.column)?;
                }
                Ok(schema)
            }
            Plan::Limit { input, .. } => input.schema(),
        }
    }

    /// Milestone 7: the optimiser's guess of the rows the node gives,
    /// from the tables' sizes alone:
    ///
    /// - a scan, its table's rows;
    /// - a filter, half its input's, rounded up;
    /// - a projection and a sort, their input's;
    /// - a limit, the smaller of `n` and its input's;
    /// - an aggregate, 1 with no key and its input's with keys;
    /// - an `Inner` or `Left` join, the larger of its inputs' (the rows of
    ///   the larger side, each finding one partner, as a foreign key finds
    ///   its primary key); a `Semi` or `Anti` join, its left input's.
    pub fn estimated_rows(&self) -> u64 {
        match self {
            Plan::Scan { table, .. } => table.num_rows() as u64,
            Plan::Filter { input, .. } => input.estimated_rows().div_ceil(2),
            Plan::Project { input, .. } | Plan::Sort { input, .. } => input.estimated_rows(),
            Plan::Limit { input, n } => input.estimated_rows().min(*n as u64),
            Plan::Aggregate {
                input, group_by, ..
            } => {
                if group_by.is_empty() {
                    1
                } else {
                    input.estimated_rows()
                }
            }
            Plan::Join {
                left, right, kind, ..
            } => match kind {
                JoinKind::Inner | JoinKind::Left => {
                    left.estimated_rows().max(right.estimated_rows())
                }
                JoinKind::Semi | JoinKind::Anti => left.estimated_rows(),
            },
        }
    }
}

/// The schema, or the first name it has twice: an output's names must be
/// unique, or a name above it could mean two columns.
fn unique(schema: Schema) -> Result<Schema, Error> {
    let mut seen = BTreeSet::new();
    for field in &schema.fields {
        if !seen.insert(&field.name) {
            return Err(Error::DuplicateColumn(field.name.clone()));
        }
    }
    Ok(schema)
}

/// The type of an aggregate's output, as [`AggFunc`] gives it, or why it
/// has none: a sum or a mean of something that is not a number.
fn agg_type(agg: &Agg, schema: &Schema) -> Result<DataType, Error> {
    if agg.func == AggFunc::CountStar {
        return Ok(DataType::Int64);
    }
    let Some(column) = &agg.column else {
        return Err(Error::Type(format!("{:?} of no column", agg.func)));
    };
    let t = schema.fields[schema.index(column)?].data_type;
    let numeric = matches!(t, DataType::Int64 | DataType::Float64);
    match agg.func {
        AggFunc::Count => Ok(DataType::Int64),
        AggFunc::Min | AggFunc::Max => Ok(t),
        AggFunc::Sum if numeric => Ok(t),
        AggFunc::Avg if numeric => Ok(DataType::Float64),
        _ => Err(Error::Type(format!("{:?} of a {t:?}", agg.func))),
    }
}

// What follows prints a plan, as `EXPLAIN` does, and is written for you.

/// An expression as SQL would write it, with parentheses round every
/// operand that is itself an operation.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let operand = |e: &Expr| match e {
            Expr::Binary { .. } | Expr::Not(_) | Expr::IsNull(_) => format!("({e})"),
            _ => e.to_string(),
        };
        match self {
            Expr::Column(name) => write!(f, "{name}"),
            Expr::Literal(value) => match value {
                Value::Null => write!(f, "NULL"),
                Value::Int64(x) => write!(f, "{x}"),
                Value::Float64(x) => write!(f, "{x:?}"),
                Value::Utf8(s) => write!(f, "'{s}'"),
                Value::Bool(b) => write!(f, "{b}"),
            },
            Expr::Not(inner) => write!(f, "NOT {}", operand(inner)),
            Expr::IsNull(inner) => write!(f, "{} IS NULL", operand(inner)),
            Expr::Binary { op, left, right } => {
                let symbol = match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Eq => "=",
                    BinaryOp::NotEq => "<>",
                    BinaryOp::Lt => "<",
                    BinaryOp::LtEq => "<=",
                    BinaryOp::Gt => ">",
                    BinaryOp::GtEq => ">=",
                    BinaryOp::And => "AND",
                    BinaryOp::Or => "OR",
                };
                write!(f, "{} {symbol} {}", operand(left), operand(right))
            }
        }
    }
}

/// The parts of a predicate joined by `AND`, from the left.
fn conjuncts<'a>(expr: &'a Expr, out: &mut Vec<&'a Expr>) {
    match expr {
        Expr::Binary {
            op: BinaryOp::And,
            left,
            right,
        } => {
            conjuncts(left, out);
            conjuncts(right, out);
        }
        other => out.push(other),
    }
}

/// The plan as a tree, one node a line, each input indented two spaces
/// under its node, the left input of a join first. A filter's conjuncts
/// are printed sorted, so that two filters that differ only in the order
/// of their conjuncts print the same.
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.print(f, 0)
    }
}

impl Plan {
    fn print(&self, f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
        let pad = "  ".repeat(depth);
        let list = |items: Vec<String>| items.join(", ");
        match self {
            Plan::Scan {
                alias,
                table,
                columns,
            } => {
                let fields = &table.schema().fields;
                let names = columns
                    .iter()
                    .map(|&c| format!("{alias}.{}", fields[c].name))
                    .collect();
                return writeln!(f, "{pad}Scan {alias} [{}]", list(names));
            }
            Plan::Filter { predicate, .. } => {
                let mut parts = Vec::new();
                conjuncts(predicate, &mut parts);
                let mut parts: Vec<String> = parts.iter().map(|e| e.to_string()).collect();
                parts.sort();
                writeln!(f, "{pad}Filter {}", parts.join(" AND "))?;
            }
            Plan::Project { exprs, .. } => {
                let items = exprs
                    .iter()
                    .map(|(e, name)| match e {
                        Expr::Column(c) if c == name => name.clone(),
                        _ => format!("{e} AS {name}"),
                    })
                    .collect();
                writeln!(f, "{pad}Project [{}]", list(items))?;
            }
            Plan::Aggregate { group_by, aggs, .. } => {
                let items = aggs
                    .iter()
                    .map(|a| {
                        let func = match a.func {
                            AggFunc::CountStar => return format!("count(*) AS {}", a.name),
                            AggFunc::Count => "count",
                            AggFunc::Sum => "sum",
                            AggFunc::Min => "min",
                            AggFunc::Max => "max",
                            AggFunc::Avg => "avg",
                        };
                        let column = a.column.as_deref().unwrap_or("?");
                        format!("{func}({column}) AS {}", a.name)
                    })
                    .collect();
                writeln!(
                    f,
                    "{pad}Aggregate [{}] [{}]",
                    group_by.join(", "),
                    list(items)
                )?;
            }
            Plan::Join {
                kind, on, build, ..
            } => {
                let keys = on.iter().map(|(l, r)| format!("{l} = {r}")).collect();
                writeln!(f, "{pad}Join {kind:?} on {}, build {build:?}", list(keys))?;
            }
            Plan::Sort { keys, .. } => {
                let items = keys
                    .iter()
                    .map(|k| {
                        format!(
                            "{} {} NULLS {}",
                            k.column,
                            if k.descending { "DESC" } else { "ASC" },
                            if k.nulls_first { "FIRST" } else { "LAST" }
                        )
                    })
                    .collect();
                writeln!(f, "{pad}Sort [{}]", list(items))?;
            }
            Plan::Limit { n, .. } => writeln!(f, "{pad}Limit {n}")?,
        }
        match self {
            Plan::Scan { .. } => Ok(()),
            Plan::Join { left, right, .. } => {
                left.print(f, depth + 1)?;
                right.print(f, depth + 1)
            }
            Plan::Filter { input, .. }
            | Plan::Project { input, .. }
            | Plan::Aggregate { input, .. }
            | Plan::Sort { input, .. }
            | Plan::Limit { input, .. } => input.print(f, depth + 1),
        }
    }
}
