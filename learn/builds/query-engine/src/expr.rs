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
        todo!()
    }

    /// Milestone 7: the names of the columns the expression uses.
    pub fn columns(&self) -> BTreeSet<String> {
        todo!()
    }
}

/// An expression bound to a schema: columns by position, every type
/// known.
#[derive(Clone, Debug)]
pub struct BoundExpr {
    // Yours to choose: the expression's tree, with each column
    // replaced by its position, and its type.
}

impl BoundExpr {
    /// The type of the values it gives.
    pub fn data_type(&self) -> DataType {
        todo!()
    }

    /// Milestone 2: the value for one row of the input it was bound to,
    /// the row's values in the schema's order.
    pub fn eval_row(&self, row: &[Value]) -> Value {
        todo!()
    }

    /// Milestone 3: the column of values for every row of `batch`, a
    /// batch of the input it was bound to, as this module's documentation
    /// says.
    pub fn eval(&self, batch: &Batch) -> Column {
        todo!()
    }
}

/// Milestone 3: the positions of the rows where `mask`, a `Bool` column,
/// is true (valid and `true`), in ascending order: a **selection
/// vector**. Write it without a branch that depends on the data, as the
/// lesson's `select_gt` does. Panics for a column of another type.
pub fn selection(mask: &Column) -> Vec<u32> {
    todo!()
}
