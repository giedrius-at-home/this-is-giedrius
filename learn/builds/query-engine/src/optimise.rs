//! Milestone 7: a rule-based optimiser over the logical plan.
//!
//! Three rewrites, each of which leaves the result unchanged (the lesson
//! *The optimiser: pushdown, pruning, join order*). [`optimise`] runs them
//! in this order: [`push_filters`], then [`choose_build_sides`], whose
//! estimates count the filters where they now are, then
//! [`prune_columns`]. Each takes a plan whose [`Plan::schema`] succeeds,
//! and gives one whose output, [`Plan::schema`] and rows, is the same.
//!
//! # Filter pushdown
//!
//! A filter's predicate is split into its **conjuncts**, the parts joined
//! by `AND`, and each conjunct moves down the tree on its own, as far as
//! these rules let it:
//!
//! - through a **Filter**: always (the two filters' conjuncts move on
//!   together);
//! - through a **Project**: always, with each column it names replaced by
//!   the expression the projection computes for that name;
//! - through a **Sort**: always;
//! - through an **Aggregate**: when every column it names is a key of
//!   `group_by`;
//! - into a **Join**: into the left input when every column it names is a
//!   left column, whatever the kind of join; into the right input when
//!   every column it names is a right column and the join is `Inner`.
//!   The right side of a `Left` join is its **null-supplying side**: a
//!   filter on it below the join would turn rows it drops into rows padded
//!   with NULLs, so it stays above. A conjunct that names both sides stays
//!   above too;
//! - never through a **Limit** (the first ten rows that pass are not the
//!   rows that pass among the first ten), and never into a **Scan**.
//!
//! A conjunct that names no column stays where it was written. The
//! conjuncts that stop at the same place become one Filter there, their
//! order yours: a conjunct that stays where it was written and one that
//! an operator directly below stops (an aggregate, a join, a limit) are
//! at the same place, so never print two Filters one above the other. A
//! Filter left with no conjunct goes away.
//!
//! # Join order, a little: the build side
//!
//! For every join, build on the input with fewer
//! [`Plan::estimated_rows`], and on the right when the two are equal: the
//! smaller hash table, the one more likely to fit the cache and the
//! memory.
//!
//! # Projection pruning
//!
//! Each Scan keeps only the columns the nodes above it use, in the order
//! it had them: the names in a filter's predicate, a projection's
//! expressions, an aggregate's keys and inputs, a join's keys and a
//! sort's keys, and those of the plan's own output that the scan supplies.
//! Above a Project only what the projection computes counts: a column it
//! does not use is not needed below it, even if a name above asks for a
//! column of that name. A scan whose columns are all unused keeps the
//! first of them, so that its batches still have a length. Nothing but
//! the scans changes.

use std::collections::BTreeSet;

use crate::expr::{BinaryOp, Expr};
use crate::plan::{JoinKind, Plan, Side};

/// The three rewrites, in the order this module's documentation gives.
pub fn optimise(plan: Plan) -> Plan {
    todo!()
}

/// Moves every filter's conjuncts down the tree as far as the rules let
/// them.
pub fn push_filters(plan: Plan) -> Plan {
    todo!()
}

/// Sets every join to build on its input with fewer estimated rows.
pub fn choose_build_sides(plan: Plan) -> Plan {
    todo!()
}

/// Cuts every scan down to the columns used above it.
pub fn prune_columns(plan: Plan) -> Plan {
    todo!()
}
