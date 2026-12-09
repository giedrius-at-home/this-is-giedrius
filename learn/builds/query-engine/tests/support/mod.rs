//! What the milestones' tests share: numbers that are the same on every
//! run, tables made to break the edges, and a second engine that is slow
//! and plainly right, to set beside yours.
//!
//! The model works on rows of [`Value`]s and on the public parts of a
//! plan and an expression only: nested loops for a join, a `BTreeMap` for
//! an aggregate, `sort_by` for a sort, and SQL's three values written out
//! case by case. It is written to be read, not to be fast.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use query_engine::{
    AggFunc, BATCH_ROWS, BinaryOp, DataType, Expr, Field, JoinKind, Plan, Schema, SortKey, Table,
    Value,
};

pub type Row = Vec<Value>;

/// Numbers that look random and are the same on every run (SplitMix64,
/// the generator of the course's lab).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 to `n` − 1.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// True `percent` times in a hundred.
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// The batch sizes every operator is tried with: one row, a few, and the
/// largest batch less one and itself.
pub const BATCH_SIZES: [usize; 4] = [1, 7, BATCH_ROWS - 1, BATCH_ROWS];

pub fn schema(fields: &[(&str, DataType)]) -> Schema {
    Schema::new(fields.iter().map(|&(n, t)| Field::new(n, t)).collect())
}

pub fn int(x: i64) -> Value {
    Value::Int64(x)
}

pub fn float(x: f64) -> Value {
    Value::Float64(x)
}

pub fn text(s: &str) -> Value {
    Value::Utf8(s.to_owned())
}

pub fn boolean(b: bool) -> Value {
    Value::Bool(b)
}

pub const NULL: Value = Value::Null;

/// A table of the rows, in batches of `batch_rows`.
pub fn table(schema: &Schema, rows: &[Row], batch_rows: usize) -> Arc<Table> {
    Arc::new(Table::from_rows(schema.clone(), rows, batch_rows).expect("rows of the schema"))
}

/// The columns of the tests' `trips`: few stations, so that keys repeat,
/// and NULLs in every column but `id`.
pub fn trips_schema() -> Schema {
    schema(&[
        ("id", DataType::Int64),
        ("station", DataType::Int64),
        ("line", DataType::Utf8),
        ("fare", DataType::Int64),
        ("km", DataType::Float64),
        ("night", DataType::Bool),
    ])
}

const LINES: [&str; 4] = ["IC", "Sprinter", "ICE", ""];

/// `n` trips: `id` is the row's number; `station` is below `stations`;
/// every other column is NULL `nulls` times in a hundred.
pub fn trips(n: usize, stations: u64, nulls: u64, seed: u64) -> Vec<Row> {
    let mut rng = Rng::new(seed);
    (0..n)
        .map(|i| {
            let mut maybe = |v: Value| if rng.chance(nulls) { NULL } else { v };
            let station = maybe(int(1 + (Rng::new(seed ^ i as u64).below(stations)) as i64));
            let line = maybe(text(LINES[i * 7 % 4]));
            let fare = maybe(int((i as i64 * 7919) % 3000 - 200));
            let km = maybe(float((i % 97) as f64 / 4.0));
            let night = maybe(boolean(i % 3 == 0));
            vec![int(i as i64), station, line, fare, km, night]
        })
        .collect()
}

/// The columns of the tests' `stations`.
pub fn stations_schema() -> Schema {
    schema(&[
        ("station", DataType::Int64),
        ("name", DataType::Utf8),
        ("province", DataType::Utf8),
    ])
}

const PROVINCES: [&str; 4] = ["Utrecht", "Gelderland", "Zeeland", "Noord-Holland"];

/// Stations 1 to `n`, the ones in `twice` listed a second time with
/// another name, and one with a NULL number.
pub fn stations(n: i64, twice: &[i64]) -> Vec<Row> {
    let mut rows: Vec<Row> = (1..=n)
        .map(|s| {
            vec![
                int(s),
                text(&format!("Station {s}")),
                text(PROVINCES[(s % 4) as usize]),
            ]
        })
        .collect();
    for &s in twice {
        rows.push(vec![
            int(s),
            text(&format!("Station {s} bis")),
            text(PROVINCES[(s % 4) as usize]),
        ]);
    }
    rows.push(vec![NULL, text("Nowhere"), NULL]);
    rows
}

// The model.

/// The position of a column, by name.
fn position(names: &[String], name: &str) -> usize {
    names
        .iter()
        .position(|n| n == name)
        .unwrap_or_else(|| panic!("the model has no column {name}"))
}

fn names_of(schema: &Schema) -> Vec<String> {
    schema.fields.iter().map(|f| f.name.clone()).collect()
}

fn number(v: &Value) -> f64 {
    match v {
        Value::Int64(x) => *x as f64,
        Value::Float64(x) => *x,
        other => panic!("{other:?} is not a number"),
    }
}

/// An expression's value for one row, with SQL's NULLs, case by case.
pub fn eval(expr: &Expr, names: &[String], row: &[Value]) -> Value {
    match expr {
        Expr::Column(name) => row[position(names, name)].clone(),
        Expr::Literal(v) => v.clone(),
        Expr::IsNull(e) => boolean(eval(e, names, row) == NULL),
        Expr::Not(e) => match eval(e, names, row) {
            Value::Bool(true) => boolean(false),
            Value::Bool(false) => boolean(true),
            _ => NULL,
        },
        Expr::Binary { op, left, right } => {
            let a = eval(left, names, row);
            let b = eval(right, names, row);
            match op {
                BinaryOp::And => {
                    if a == boolean(false) || b == boolean(false) {
                        boolean(false)
                    } else if a == boolean(true) && b == boolean(true) {
                        boolean(true)
                    } else {
                        NULL
                    }
                }
                BinaryOp::Or => {
                    if a == boolean(true) || b == boolean(true) {
                        boolean(true)
                    } else if a == boolean(false) && b == boolean(false) {
                        boolean(false)
                    } else {
                        NULL
                    }
                }
                _ if a == NULL || b == NULL => NULL,
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => match (&a, &b) {
                    (Value::Int64(x), Value::Int64(y)) => int(match op {
                        BinaryOp::Add => x.wrapping_add(*y),
                        BinaryOp::Sub => x.wrapping_sub(*y),
                        _ => x.wrapping_mul(*y),
                    }),
                    _ => {
                        let (x, y) = (number(&a), number(&b));
                        float(match op {
                            BinaryOp::Add => x + y,
                            BinaryOp::Sub => x - y,
                            _ => x * y,
                        })
                    }
                },
                BinaryOp::Div => {
                    if number(&b) == 0.0 {
                        NULL
                    } else {
                        float(number(&a) / number(&b))
                    }
                }
                _ => {
                    let order = match (&a, &b) {
                        (Value::Int64(x), Value::Int64(y)) => x.partial_cmp(y),
                        (Value::Utf8(x), Value::Utf8(y)) => x.partial_cmp(y),
                        (Value::Bool(x), Value::Bool(y)) => x.partial_cmp(y),
                        _ => number(&a).partial_cmp(&number(&b)),
                    };
                    boolean(match (op, order) {
                        (_, None) => *op == BinaryOp::NotEq,
                        (BinaryOp::Eq, Some(o)) => o == Ordering::Equal,
                        (BinaryOp::NotEq, Some(o)) => o != Ordering::Equal,
                        (BinaryOp::Lt, Some(o)) => o == Ordering::Less,
                        (BinaryOp::LtEq, Some(o)) => o != Ordering::Greater,
                        (BinaryOp::Gt, Some(o)) => o == Ordering::Greater,
                        (_, Some(o)) => o != Ordering::Less,
                    })
                }
            }
        }
    }
}

/// The plan's rows and their column names, computed by the model.
pub fn run(plan: &Plan) -> (Vec<String>, Vec<Row>) {
    match plan {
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
            let rows = table
                .rows()
                .into_iter()
                .map(|r| columns.iter().map(|&c| r[c].clone()).collect())
                .collect();
            (names, rows)
        }
        Plan::Filter { input, predicate } => {
            let (names, rows) = run(input);
            let rows = rows
                .into_iter()
                .filter(|r| eval(predicate, &names, r) == boolean(true))
                .collect();
            (names, rows)
        }
        Plan::Project { input, exprs } => {
            let (names, rows) = run(input);
            let rows = rows
                .iter()
                .map(|r| exprs.iter().map(|(e, _)| eval(e, &names, r)).collect())
                .collect();
            (exprs.iter().map(|(_, n)| n.clone()).collect(), rows)
        }
        Plan::Aggregate {
            input,
            group_by,
            aggs,
        } => {
            let (names, rows) = run(input);
            let keys: Vec<usize> = group_by.iter().map(|k| position(&names, k)).collect();
            // The groups in a BTreeMap by key, and the order they first came.
            let mut groups: BTreeMap<Vec<Ordered>, Vec<Row>> = BTreeMap::new();
            let mut first_seen = Vec::new();
            for row in rows {
                let key: Vec<Ordered> = keys.iter().map(|&k| Ordered(row[k].clone())).collect();
                if !groups.contains_key(&key) {
                    first_seen.push(key.clone());
                }
                groups.entry(key).or_default().push(row);
            }
            if keys.is_empty() && first_seen.is_empty() {
                first_seen.push(Vec::new());
                groups.insert(Vec::new(), Vec::new());
            }
            let out = first_seen
                .iter()
                .map(|key| {
                    let members = &groups[key];
                    let mut row: Row = key.iter().map(|k| k.0.clone()).collect();
                    for agg in aggs {
                        let values: Vec<&Value> = match &agg.column {
                            None => Vec::new(),
                            Some(c) => {
                                let c = position(&names, c);
                                members
                                    .iter()
                                    .map(|r| &r[c])
                                    .filter(|v| **v != NULL)
                                    .collect()
                            }
                        };
                        row.push(aggregate(agg.func, members.len(), &values));
                    }
                    row
                })
                .collect();
            let mut out_names = group_by.clone();
            out_names.extend(aggs.iter().map(|a| a.name.clone()));
            (out_names, out)
        }
        Plan::Join {
            left,
            right,
            kind,
            on,
            ..
        } => {
            let (left_names, left_rows) = run(left);
            let (right_names, right_rows) = run(right);
            let pairs: Vec<(usize, usize)> = on
                .iter()
                .map(|(l, r)| (position(&left_names, l), position(&right_names, r)))
                .collect();
            let matches = |l: &Row, r: &Row| {
                pairs
                    .iter()
                    .all(|&(a, b)| l[a] != NULL && r[b] != NULL && l[a] == r[b])
            };
            let mut out = Vec::new();
            for l in &left_rows {
                let partners: Vec<&Row> = right_rows.iter().filter(|r| matches(l, r)).collect();
                match kind {
                    JoinKind::Inner | JoinKind::Left => {
                        for r in &partners {
                            out.push(l.iter().chain(r.iter()).cloned().collect());
                        }
                        if partners.is_empty() && *kind == JoinKind::Left {
                            let nulls = vec![NULL; right_names.len()];
                            out.push(l.iter().chain(nulls.iter()).cloned().collect());
                        }
                    }
                    JoinKind::Semi => {
                        if !partners.is_empty() {
                            out.push(l.clone());
                        }
                    }
                    JoinKind::Anti => {
                        if partners.is_empty() {
                            out.push(l.clone());
                        }
                    }
                }
            }
            let names = match kind {
                JoinKind::Inner | JoinKind::Left => {
                    left_names.iter().chain(&right_names).cloned().collect()
                }
                JoinKind::Semi | JoinKind::Anti => left_names,
            };
            (names, out)
        }
        Plan::Sort { input, keys } => {
            let (names, mut rows) = run(input);
            rows.sort_by(|a, b| sort_order(keys, &names, a, b));
            (names, rows)
        }
        Plan::Limit { input, n } => {
            let (names, mut rows) = run(input);
            rows.truncate(*n);
            (names, rows)
        }
    }
}

/// One aggregate over a group of `rows` rows whose values that are not
/// NULL are `values`.
fn aggregate(func: AggFunc, rows: usize, values: &[&Value]) -> Value {
    match func {
        AggFunc::CountStar => int(rows as i64),
        AggFunc::Count => int(values.len() as i64),
        _ if values.is_empty() => NULL,
        AggFunc::Sum => match values[0] {
            Value::Int64(_) => int(values.iter().fold(0i64, |s, v| match v {
                Value::Int64(x) => s.wrapping_add(*x),
                _ => unreachable!(),
            })),
            _ => float(values.iter().map(|v| number(v)).sum()),
        },
        AggFunc::Avg => float(values.iter().map(|v| number(v)).sum::<f64>() / values.len() as f64),
        AggFunc::Min => (*values.iter().min_by(|a, b| plain_order(a, b)).unwrap()).clone(),
        AggFunc::Max => (*values.iter().max_by(|a, b| plain_order(a, b)).unwrap()).clone(),
    }
}

/// The order of two values that are not NULL, of one type.
fn plain_order(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Int64(x), Value::Int64(y)) => x.cmp(y),
        (Value::Float64(x), Value::Float64(y)) => x.total_cmp(y),
        (Value::Utf8(x), Value::Utf8(y)) => x.as_bytes().cmp(y.as_bytes()),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => panic!("{a:?} against {b:?}"),
    }
}

/// The order of two rows under sort keys, key by key, written plainly.
pub fn sort_order(keys: &[SortKey], names: &[String], a: &Row, b: &Row) -> Ordering {
    for key in keys {
        let c = position(names, &key.column);
        let order = match (&a[c], &b[c]) {
            (Value::Null, Value::Null) => Ordering::Equal,
            (Value::Null, _) if key.nulls_first => Ordering::Less,
            (Value::Null, _) => Ordering::Greater,
            (_, Value::Null) if key.nulls_first => Ordering::Greater,
            (_, Value::Null) => Ordering::Less,
            (x, y) if key.descending => plain_order(y, x),
            (x, y) => plain_order(x, y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

/// A value with a total order, NULL first, for keys of a `BTreeMap` and
/// for sorting rows whose order does not matter.
#[derive(Clone, Debug)]
pub struct Ordered(pub Value);

impl Ordered {
    fn rank(&self) -> u8 {
        match self.0 {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Int64(_) => 2,
            Value::Float64(_) => 3,
            Value::Utf8(_) => 4,
        }
    }
}

impl PartialEq for Ordered {
    fn eq(&self, other: &Ordered) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Ordered {}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Ordered) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ordered {
    fn cmp(&self, other: &Ordered) -> Ordering {
        self.rank()
            .cmp(&other.rank())
            .then_with(|| match (&self.0, &other.0) {
                (Value::Null, Value::Null) => Ordering::Equal,
                (a, b) => plain_order(a, b),
            })
    }
}

/// Two values the same, a float within a millionth of its size of the
/// other: sums and averages added in another order may differ in their
/// last bits.
pub fn close(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float64(x), Value::Float64(y)) => {
            x == y || (x - y).abs() <= 1e-6 * x.abs().max(y.abs()).max(1.0)
        }
        _ => a == b,
    }
}

fn rows_close(a: &[Row], b: &[Row]) -> Option<usize> {
    if a.len() != b.len() {
        return Some(a.len().min(b.len()));
    }
    a.iter()
        .zip(b)
        .position(|(x, y)| x.len() != y.len() || !x.iter().zip(y).all(|(p, q)| close(p, q)))
}

/// The rows of `got`, in order, are those of `want`.
pub fn assert_rows_in_order(got: &[Row], want: &[Row], what: &str) {
    if let Some(at) = rows_close(got, want) {
        panic!(
            "{what}: {} rows where {} were expected; the first difference is at row {at}:\n  got  {:?}\n  want {:?}",
            got.len(),
            want.len(),
            got.get(at),
            want.get(at)
        );
    }
}

/// The rows of `got` are those of `want`, in any order.
pub fn assert_same_rows(got: &[Row], want: &[Row], what: &str) {
    let sorted = |rows: &[Row]| {
        let mut rows = rows.to_vec();
        rows.sort_by(|a, b| {
            let a: Vec<Ordered> = a.iter().cloned().map(Ordered).collect();
            let b: Vec<Ordered> = b.iter().cloned().map(Ordered).collect();
            a.cmp(&b)
        });
        rows
    };
    assert_rows_in_order(
        &sorted(got),
        &sorted(want),
        &format!("{what} (in any order)"),
    );
}

/// Every batch of an output has between 1 and `BATCH_ROWS` rows, and the
/// schema is the plan's.
pub fn assert_well_formed(result: &Table, names: &[String], what: &str) {
    for (i, batch) in result.batches().iter().enumerate() {
        assert!(
            (1..=BATCH_ROWS).contains(&batch.len()),
            "{what}: batch {i} has {} rows; an operator hands on 1 to {BATCH_ROWS}",
            batch.len()
        );
    }
    assert_eq!(
        names_of(result.schema()),
        names,
        "{what}: the output's columns"
    );
}
