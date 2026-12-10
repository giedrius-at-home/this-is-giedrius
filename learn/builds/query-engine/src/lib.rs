//! A small vectorised query engine.
//!
//! It runs analytic queries over tables held in memory as batches of
//! columns in Arrow's layout. A query is a [`Plan`], built with a few
//! methods in place of a SQL parser; the engine checks it, rewrites it as
//! an optimiser does, and runs it a batch at a time, on one core or all.
//! Beside it is the engine it replaces, one that hands on a row at a
//! time, so that the difference can be measured.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`column`] and [`table`]: values, typed columns with a validity
//!    bitmap, batches and tables. The loader from CSV is written for you.
//! 2. [`expr`] and [`row`]: expressions bound to a schema, and the
//!    row-at-a-time engine, scan, filter and project.
//! 3. [`expr`] and [`exec`]: expressions over whole batches with SQL's
//!    NULLs, selection vectors, and the vectorised scan, filter, project
//!    and limit.
//! 4. [`agg`]: hash aggregation on an open-addressing table of your own,
//!    and [`sort::compare_values`], the order of two values, on which
//!    `min`, `max` and the sort that is written for you stand.
//! 5. [`join`]: the hash join, inner, left outer, semi and anti.
//! 6. Optional: [`sort::top_n`], a heap for `ORDER BY ... LIMIT n`.
//! 7. [`optimise`]: filter pushdown, the build side, and projection
//!    pruning.
//! 8. [`parallel`]: morsels on every core.
//!
//! [`plan`] holds the logical plan that every milestone from the third on
//! adds to. Its checking, [`Plan::schema`], is written for you.
//!
//! # Standard library only, and no `unsafe`
//!
//! The crate has no dependencies and forbids `unsafe` (`Cargo.toml`). A
//! vector of `i64`, a loop the compiler can vectorise, and
//! `std::thread::scope` are all the engine needs.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete this line when the last
// `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod agg;
pub mod column;
pub mod error;
pub mod exec;
pub mod expr;
pub mod join;
pub mod optimise;
pub mod parallel;
pub mod plan;
pub mod row;
pub mod sort;
pub mod table;

pub use agg::{Aggregator, GroupId, GroupTable, hash_aggregate};
pub use column::{Bitmap, Column, ColumnData, DataType, Value};
pub use error::Error;
pub use exec::{Operator, execute, filter_batch, physical, project_batch};
pub use expr::{BinaryOp, BoundExpr, Expr, col, lit, selection};
pub use join::hash_join;
pub use optimise::{choose_build_sides, optimise, prune_columns, push_filters};
pub use parallel::execute_parallel;
pub use plan::{Agg, AggFunc, JoinKind, Plan, Side, SortKey};
pub use row::{Row, RowFilter, RowOperator, RowProject, RowScan, row_plan};
pub use sort::{compare_values, sort, top_n};
pub use table::{BATCH_ROWS, Batch, Field, Schema, Table};
