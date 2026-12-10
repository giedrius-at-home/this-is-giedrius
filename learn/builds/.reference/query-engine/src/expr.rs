//! Expressions: milestone 2 evaluates them a row at a time, milestone 3
//! a batch at a time.
//!
//! An [`Expr`] names columns by name, as a plan does. Before it runs it is
//! **bound** to the schema of its input ([`Expr::bind`]): each name is
//! looked up once, and every node's type is worked out and checked, so
//! that nothing is looked up or checked again for each row. What binding
//! gives, a [`BoundExpr`], is yours to design.
//!
//! # Types
//!
//! - A column has its field's type; a literal its value's. A literal
//!   NULL is refused, because it has no type: write `IS NULL` instead.
//! - `+`, `-` and `*` take two numbers. Two `Int64` give an `Int64`, which
//!   wraps on overflow (as `i64::wrapping_add` and the others do); if
//!   either is `Float64`, both are taken as `f64` (an `i64` by `as f64`)
//!   and the result is `Float64`.
//! - `/` takes two numbers and always gives a `Float64`, both taken as
//!   `f64`. A divisor of zero (0 or 0.0) gives NULL.
//! - `=`, `<>`, `<`, `<=`, `>`, `>=` take two numbers (as `f64` if either
//!   is `Float64`, as `i64` if both are `Int64`), two strings (compared
//!   byte by byte, as `str`'s `Ord` does), or two booleans (`false` before
//!   `true`), and give a `Bool`. Floats compare as Rust's `<` and `==` do
//!   on `f64`.
//! - `AND`, `OR` and `NOT` take booleans. `IS NULL` takes any type, and
//!   gives a `Bool`.
//!
//! Any other combination is refused with [`Error::Type`], and a name not
//! in the schema with [`Error::UnknownColumn`].
//!
//! # NULL, and three values
//!
//! As in SQL (the lesson *From SQL to a logical plan*): arithmetic and
//! comparisons with a NULL operand give NULL, so `NULL = NULL` is NULL,
//! not true. `NOT NULL` is NULL. `AND` is false if either side is false,
//! even when the other is NULL, true if both are true, and NULL
//! otherwise. `OR` is true if either side is true, even when the other is
//! NULL, false if both are false, and NULL otherwise. `IS NULL` is never
//! NULL. A filter keeps a row only where its predicate is true: false
//! and NULL both drop it.
//!
//! # A batch at a time
//!
//! [`BoundExpr::eval`] computes a whole column for a batch, one loop over
//! the batch for each node of the tree: the walk of the tree and the look
//! at the types are paid once for the batch, not for each row. Write each
//! loop over plain slices with no call and no branch that depends on the
//! data, so that the compiler can unroll it and use SIMD (the lesson
//! *Volcano against vectorised execution*). The validity of the result
//! is worked out on the bitmaps, not row by row through [`Value`].

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops;

use crate::column::{Bitmap, Column, ColumnData, DataType, Value};
use crate::error::Error;
use crate::table::{Batch, Schema};

/// An expression over the columns of one input, which names them.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Column(String),
    Literal(Value),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Not(Box<Expr>),
    IsNull(Box<Expr>),
}

/// The operators that take two operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
}

/// The column named `name`.
pub fn col(name: &str) -> Expr {
    Expr::Column(name.to_owned())
}

/// A literal value.
pub fn lit(value: impl Into<Value>) -> Expr {
    Expr::Literal(value.into())
}

// The builders are written for you: they only make the tree.
impl Expr {
    fn binary(self, op: BinaryOp, right: Expr) -> Expr {
        Expr::Binary {
            op,
            left: Box::new(self),
            right: Box::new(right),
        }
    }

    pub fn equals(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Eq, right)
    }

    pub fn not_equals(self, right: Expr) -> Expr {
        self.binary(BinaryOp::NotEq, right)
    }

    pub fn lt(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Lt, right)
    }

    pub fn lt_eq(self, right: Expr) -> Expr {
        self.binary(BinaryOp::LtEq, right)
    }

    pub fn gt(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Gt, right)
    }

    pub fn gt_eq(self, right: Expr) -> Expr {
        self.binary(BinaryOp::GtEq, right)
    }

    pub fn and(self, right: Expr) -> Expr {
        self.binary(BinaryOp::And, right)
    }

    pub fn or(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Or, right)
    }

    pub fn is_null(self) -> Expr {
        Expr::IsNull(Box::new(self))
    }
}

impl ops::Add for Expr {
    type Output = Expr;
    fn add(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Add, right)
    }
}

impl ops::Sub for Expr {
    type Output = Expr;
    fn sub(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Sub, right)
    }
}

impl ops::Mul for Expr {
    type Output = Expr;
    fn mul(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Mul, right)
    }
}

impl ops::Div for Expr {
    type Output = Expr;
    fn div(self, right: Expr) -> Expr {
        self.binary(BinaryOp::Div, right)
    }
}

impl ops::Not for Expr {
    type Output = Expr;
    fn not(self) -> Expr {
        Expr::Not(Box::new(self))
    }
}

impl Expr {
    /// Milestone 2: the expression bound to `schema`, its names looked up
    /// and its types checked, as this module's documentation says.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownColumn`] for a name `schema` does not have, and
    /// [`Error::Type`] for operands of the wrong type or a literal NULL.
    pub fn bind(&self, schema: &Schema) -> Result<BoundExpr, Error> {
        let (node, data_type) = match self {
            Expr::Column(name) => {
                let i = schema.index(name)?;
                (Node::Column(i), schema.fields[i].data_type)
            }
            Expr::Literal(value) => {
                let data_type = value
                    .data_type()
                    .ok_or_else(|| Error::Type("a literal NULL has no type".to_owned()))?;
                (Node::Literal(value.clone()), data_type)
            }
            Expr::Not(inner) => {
                let inner = inner.bind(schema)?;
                expect_bool("NOT", inner.data_type)?;
                (Node::Not(Box::new(inner)), DataType::Bool)
            }
            Expr::IsNull(inner) => (Node::IsNull(Box::new(inner.bind(schema)?)), DataType::Bool),
            Expr::Binary { op, left, right } => {
                let (left, right) = (left.bind(schema)?, right.bind(schema)?);
                let data_type = result_type(*op, left.data_type, right.data_type)?;
                (
                    Node::Binary {
                        op: *op,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    data_type,
                )
            }
        };
        Ok(BoundExpr { node, data_type })
    }

    /// Milestone 7: the names of the columns the expression uses.
    pub fn columns(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        self.collect_columns(&mut names);
        names
    }

    fn collect_columns(&self, names: &mut BTreeSet<String>) {
        match self {
            Expr::Column(name) => {
                names.insert(name.clone());
            }
            Expr::Literal(_) => {}
            Expr::Not(inner) | Expr::IsNull(inner) => inner.collect_columns(names),
            Expr::Binary { left, right, .. } => {
                left.collect_columns(names);
                right.collect_columns(names);
            }
        }
    }
}

fn is_number(t: DataType) -> bool {
    matches!(t, DataType::Int64 | DataType::Float64)
}

fn expect_bool(what: &str, t: DataType) -> Result<(), Error> {
    if t == DataType::Bool {
        Ok(())
    } else {
        Err(Error::Type(format!("{what} of a {t:?}")))
    }
}

/// The type of `left op right`, or why there is none.
fn result_type(op: BinaryOp, left: DataType, right: DataType) -> Result<DataType, Error> {
    use BinaryOp::*;
    let refuse = || Err(Error::Type(format!("{left:?} {op:?} {right:?}")));
    match op {
        Add | Sub | Mul if is_number(left) && is_number(right) => {
            if left == DataType::Int64 && right == DataType::Int64 {
                Ok(DataType::Int64)
            } else {
                Ok(DataType::Float64)
            }
        }
        Div if is_number(left) && is_number(right) => Ok(DataType::Float64),
        Eq | NotEq | Lt | LtEq | Gt | GtEq
            if (is_number(left) && is_number(right)) || left == right =>
        {
            Ok(DataType::Bool)
        }
        And | Or if left == DataType::Bool && right == DataType::Bool => Ok(DataType::Bool),
        _ => refuse(),
    }
}

/// An expression bound to a schema: columns by position, every type
/// known.
#[derive(Clone, Debug)]
pub struct BoundExpr {
    node: Node,
    data_type: DataType,
}

#[derive(Clone, Debug)]
enum Node {
    Column(usize),
    Literal(Value),
    Binary {
        op: BinaryOp,
        left: Box<BoundExpr>,
        right: Box<BoundExpr>,
    },
    Not(Box<BoundExpr>),
    IsNull(Box<BoundExpr>),
}

impl BoundExpr {
    /// The type of the values it gives.
    pub fn data_type(&self) -> DataType {
        self.data_type
    }

    /// Milestone 2: the value for one row of the input it was bound to,
    /// the row's values in the schema's order.
    pub fn eval_row(&self, row: &[Value]) -> Value {
        match &self.node {
            Node::Column(i) => row[*i].clone(),
            Node::Literal(value) => value.clone(),
            Node::Not(inner) => match inner.eval_row(row) {
                Value::Bool(b) => Value::Bool(!b),
                _ => Value::Null,
            },
            Node::IsNull(inner) => Value::Bool(inner.eval_row(row).is_null()),
            Node::Binary { op, left, right } => {
                let (a, b) = (left.eval_row(row), right.eval_row(row));
                match op {
                    BinaryOp::And => match (a, b) {
                        (Value::Bool(false), _) | (_, Value::Bool(false)) => Value::Bool(false),
                        (Value::Bool(true), Value::Bool(true)) => Value::Bool(true),
                        _ => Value::Null,
                    },
                    BinaryOp::Or => match (a, b) {
                        (Value::Bool(true), _) | (_, Value::Bool(true)) => Value::Bool(true),
                        (Value::Bool(false), Value::Bool(false)) => Value::Bool(false),
                        _ => Value::Null,
                    },
                    _ if a.is_null() || b.is_null() => Value::Null,
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => arithmetic_row(*op, &a, &b),
                    BinaryOp::Div => {
                        let divisor = as_f64(&b);
                        if divisor == 0.0 {
                            Value::Null
                        } else {
                            Value::Float64(as_f64(&a) / divisor)
                        }
                    }
                    _ => Value::Bool(compare_row(*op, &a, &b)),
                }
            }
        }
    }

    /// Milestone 3: the column of values for every row of `batch`, a
    /// batch of the input it was bound to, as this module's documentation
    /// says.
    pub fn eval(&self, batch: &Batch) -> Column {
        let n = batch.len();
        match &self.node {
            Node::Column(i) => batch.column(*i).clone(),
            Node::Literal(value) => broadcast(value, n),
            Node::Not(inner) => {
                let a = inner.eval(batch);
                let ColumnData::Bool(v) = &a.data else {
                    unreachable!("NOT of a boolean");
                };
                Column {
                    data: ColumnData::Bool(v.iter().map(|x| !x).collect()),
                    validity: a.validity,
                }
            }
            Node::IsNull(inner) => {
                let a = inner.eval(batch);
                Column {
                    data: ColumnData::Bool((0..n).map(|i| !a.validity.get(i)).collect()),
                    validity: Bitmap::all_valid(n),
                }
            }
            Node::Binary { op, left, right } => {
                let (a, b) = (left.eval(batch), right.eval(batch));
                match op {
                    BinaryOp::And | BinaryOp::Or => logic(*op, &a, &b),
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => arithmetic(*op, &a, &b),
                    BinaryOp::Div => divide(&a, &b),
                    _ => comparison(*op, &a, &b),
                }
            }
        }
    }
}

/// A number as `f64`.
fn as_f64(value: &Value) -> f64 {
    match value {
        Value::Int64(x) => *x as f64,
        Value::Float64(x) => *x,
        _ => unreachable!("a number"),
    }
}

fn arithmetic_row(op: BinaryOp, a: &Value, b: &Value) -> Value {
    if let (Value::Int64(x), Value::Int64(y)) = (a, b) {
        return Value::Int64(match op {
            BinaryOp::Add => x.wrapping_add(*y),
            BinaryOp::Sub => x.wrapping_sub(*y),
            _ => x.wrapping_mul(*y),
        });
    }
    let (x, y) = (as_f64(a), as_f64(b));
    Value::Float64(match op {
        BinaryOp::Add => x + y,
        BinaryOp::Sub => x - y,
        _ => x * y,
    })
}

fn compare_row(op: BinaryOp, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int64(x), Value::Int64(y)) => compare(op, x, y),
        (Value::Utf8(x), Value::Utf8(y)) => compare(op, x, y),
        (Value::Bool(x), Value::Bool(y)) => compare(op, x, y),
        _ => compare(op, &as_f64(a), &as_f64(b)),
    }
}

/// One comparison.
fn compare<T: PartialOrd + ?Sized>(op: BinaryOp, x: &T, y: &T) -> bool {
    match op {
        BinaryOp::Eq => x == y,
        BinaryOp::NotEq => x != y,
        BinaryOp::Lt => x < y,
        BinaryOp::LtEq => x <= y,
        BinaryOp::Gt => x > y,
        _ => x >= y,
    }
}

/// A column of `n` copies of a value that is not NULL.
fn broadcast(value: &Value, n: usize) -> Column {
    let data = match value {
        Value::Int64(x) => ColumnData::Int64(vec![*x; n]),
        Value::Float64(x) => ColumnData::Float64(vec![*x; n]),
        Value::Bool(x) => ColumnData::Bool(vec![*x; n]),
        Value::Utf8(s) => ColumnData::Utf8 {
            offsets: (0..=n).map(|i| (i * s.len()) as i32).collect(),
            bytes: s.as_bytes().repeat(n),
        },
        Value::Null => unreachable!("a bound literal is not NULL"),
    };
    Column {
        data,
        validity: Bitmap::all_valid(n),
    }
}

/// The values of a numeric column as `f64`, copied only when they are
/// integers.
fn f64s(column: &Column) -> Cow<'_, [f64]> {
    match &column.data {
        ColumnData::Float64(v) => Cow::Borrowed(v),
        ColumnData::Int64(v) => Cow::Owned(v.iter().map(|&x| x as f64).collect()),
        _ => unreachable!("a numeric column"),
    }
}

/// One tight loop: `f` over two slices of the same length.
fn zip_map<A: Copy, B: Copy, O>(a: &[A], b: &[B], f: impl Fn(A, B) -> O) -> Vec<O> {
    a.iter().zip(b).map(|(&x, &y)| f(x, y)).collect()
}

fn arithmetic(op: BinaryOp, a: &Column, b: &Column) -> Column {
    let validity = a.validity.and(&b.validity);
    let data = match (&a.data, &b.data) {
        (ColumnData::Int64(x), ColumnData::Int64(y)) => ColumnData::Int64(match op {
            BinaryOp::Add => zip_map(x, y, i64::wrapping_add),
            BinaryOp::Sub => zip_map(x, y, i64::wrapping_sub),
            _ => zip_map(x, y, i64::wrapping_mul),
        }),
        _ => {
            let (x, y) = (f64s(a), f64s(b));
            ColumnData::Float64(match op {
                BinaryOp::Add => zip_map(&x, &y, |p, q| p + q),
                BinaryOp::Sub => zip_map(&x, &y, |p, q| p - q),
                _ => zip_map(&x, &y, |p, q| p * q),
            })
        }
    };
    Column { data, validity }
}

fn divide(a: &Column, b: &Column) -> Column {
    let (x, y) = (f64s(a), f64s(b));
    let mut validity = a.validity.and(&b.validity);
    // A second, rarely taken loop marks the divisions by zero NULL.
    for (i, &d) in y.iter().enumerate() {
        if d == 0.0 {
            validity.set(i, false);
        }
    }
    Column {
        data: ColumnData::Float64(zip_map(&x, &y, |p, q| p / q)),
        validity,
    }
}

/// A comparison of every row, with the loop chosen once for the operator.
fn compare_slices<T: Copy + PartialOrd>(op: BinaryOp, x: &[T], y: &[T]) -> Vec<bool> {
    match op {
        BinaryOp::Eq => zip_map(x, y, |p, q| p == q),
        BinaryOp::NotEq => zip_map(x, y, |p, q| p != q),
        BinaryOp::Lt => zip_map(x, y, |p, q| p < q),
        BinaryOp::LtEq => zip_map(x, y, |p, q| p <= q),
        BinaryOp::Gt => zip_map(x, y, |p, q| p > q),
        _ => zip_map(x, y, |p, q| p >= q),
    }
}

fn comparison(op: BinaryOp, a: &Column, b: &Column) -> Column {
    let validity = a.validity.and(&b.validity);
    let values = match (&a.data, &b.data) {
        (ColumnData::Int64(x), ColumnData::Int64(y)) => compare_slices(op, x, y),
        (ColumnData::Bool(x), ColumnData::Bool(y)) => compare_slices(op, x, y),
        (ColumnData::Utf8 { .. }, ColumnData::Utf8 { .. }) => (0..a.len())
            .map(|i| compare(op, a.utf8(i), b.utf8(i)))
            .collect(),
        _ => compare_slices(op, &f64s(a), &f64s(b)),
    };
    Column {
        data: ColumnData::Bool(values),
        validity,
    }
}

/// `AND` and `OR` in three values. Where a side is NULL its value may be
/// anything, so the result's validity is worked out from which sides are
/// known to be false (for `AND`) or true (for `OR`).
fn logic(op: BinaryOp, a: &Column, b: &Column) -> Column {
    let (ColumnData::Bool(x), ColumnData::Bool(y)) = (&a.data, &b.data) else {
        unreachable!("AND and OR of booleans");
    };
    let and = op == BinaryOp::And;
    let mut validity = Bitmap::new();
    for i in 0..x.len() {
        let (known_x, known_y) = (a.validity.get(i), b.validity.get(i));
        // A known side that decides the result alone: false for AND, true
        // for OR.
        let decides = (known_x && x[i] != and) || (known_y && y[i] != and);
        validity.push((known_x && known_y) || decides);
    }
    let values = if and {
        zip_map(x, y, |p, q| p & q)
    } else {
        zip_map(x, y, |p, q| p | q)
    };
    Column {
        data: ColumnData::Bool(values),
        validity,
    }
}

/// Milestone 3: the positions of the rows where `mask`, a `Bool` column,
/// is true (valid and `true`), in ascending order: a **selection
/// vector**. Write it without a branch that depends on the data, as the
/// lesson's `select_gt` does. Panics for a column of another type.
pub fn selection(mask: &Column) -> Vec<u32> {
    let ColumnData::Bool(values) = &mask.data else {
        panic!("a selection from a column of {:?}", mask.data_type());
    };
    let mut positions = vec![0u32; values.len()];
    let mut kept = 0;
    for (i, &value) in values.iter().enumerate() {
        positions[kept] = i as u32;
        kept += usize::from(value & mask.validity.get(i));
    }
    positions.truncate(kept);
    positions
}
