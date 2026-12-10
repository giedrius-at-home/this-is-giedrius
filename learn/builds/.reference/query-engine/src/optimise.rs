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
    prune_columns(choose_build_sides(push_filters(plan)))
}

/// Moves every filter's conjuncts down the tree as far as the rules let
/// them.
pub fn push_filters(plan: Plan) -> Plan {
    push(plan, Vec::new())
}

/// The conjuncts of a predicate, from the left.
fn split(predicate: Expr, out: &mut Vec<Expr>) {
    match predicate {
        Expr::Binary {
            op: BinaryOp::And,
            left,
            right,
        } => {
            split(*left, out);
            split(*right, out);
        }
        other => out.push(other),
    }
}

/// The plan with a filter of the conjuncts on top, if there are any.
fn wrap(plan: Plan, conjuncts: Vec<Expr>) -> Plan {
    match conjuncts.into_iter().reduce(Expr::and) {
        Some(predicate) => plan.filter(predicate),
        None => plan,
    }
}

/// The names of a plan's output columns.
fn names(plan: &Plan) -> BTreeSet<String> {
    plan.schema()
        .map(|s| s.fields.into_iter().map(|f| f.name).collect())
        .unwrap_or_default()
}

/// The expression with each column a projection outputs replaced by what
/// the projection computes for it.
fn substitute(expr: Expr, exprs: &[(Expr, String)]) -> Expr {
    match expr {
        Expr::Column(name) => match exprs.iter().find(|(_, n)| *n == name) {
            Some((computed, _)) => computed.clone(),
            None => Expr::Column(name),
        },
        Expr::Literal(value) => Expr::Literal(value),
        Expr::Not(inner) => Expr::Not(Box::new(substitute(*inner, exprs))),
        Expr::IsNull(inner) => Expr::IsNull(Box::new(substitute(*inner, exprs))),
        Expr::Binary { op, left, right } => Expr::Binary {
            op,
            left: Box::new(substitute(*left, exprs)),
            right: Box::new(substitute(*right, exprs)),
        },
    }
}

/// `plan`, with the conjuncts that arrive from above placed in it.
fn push(plan: Plan, conjuncts: Vec<Expr>) -> Plan {
    match plan {
        Plan::Filter { input, predicate } => {
            let mut here = Vec::new();
            split(predicate, &mut here);
            let (stay, mut moving): (Vec<Expr>, Vec<Expr>) =
                here.into_iter().partition(|c| c.columns().is_empty());
            moving.extend(conjuncts);
            // A filter on top of what comes back stands where this one
            // stood: the conjuncts that stay join it.
            match push(*input, moving) {
                Plan::Filter { input, predicate } => {
                    let mut all = Vec::new();
                    split(predicate, &mut all);
                    all.extend(stay);
                    wrap(*input, all)
                }
                other => wrap(other, stay),
            }
        }
        Plan::Project { input, exprs } => {
            let below = conjuncts
                .into_iter()
                .map(|c| substitute(c, &exprs))
                .collect();
            Plan::Project {
                input: Box::new(push(*input, below)),
                exprs,
            }
        }
        Plan::Sort { input, keys } => Plan::Sort {
            input: Box::new(push(*input, conjuncts)),
            keys,
        },
        Plan::Aggregate {
            input,
            group_by,
            aggs,
        } => {
            let (below, above): (Vec<Expr>, Vec<Expr>) = conjuncts
                .into_iter()
                .partition(|c| c.columns().iter().all(|n| group_by.contains(n)));
            wrap(
                Plan::Aggregate {
                    input: Box::new(push(*input, below)),
                    group_by,
                    aggs,
                },
                above,
            )
        }
        Plan::Join {
            left,
            right,
            kind,
            on,
            build,
        } => {
            let (left_names, right_names) = (names(&left), names(&right));
            let (mut to_left, mut to_right, mut above) = (Vec::new(), Vec::new(), Vec::new());
            for c in conjuncts {
                let used = c.columns();
                if used.is_subset(&left_names) {
                    to_left.push(c);
                } else if used.is_subset(&right_names) && kind == JoinKind::Inner {
                    to_right.push(c);
                } else {
                    above.push(c);
                }
            }
            wrap(
                Plan::Join {
                    left: Box::new(push(*left, to_left)),
                    right: Box::new(push(*right, to_right)),
                    kind,
                    on,
                    build,
                },
                above,
            )
        }
        Plan::Limit { input, n } => wrap(
            Plan::Limit {
                input: Box::new(push(*input, Vec::new())),
                n,
            },
            conjuncts,
        ),
        scan @ Plan::Scan { .. } => wrap(scan, conjuncts),
    }
}

/// Sets every join to build on its input with fewer estimated rows.
pub fn choose_build_sides(plan: Plan) -> Plan {
    match plan {
        Plan::Join {
            left,
            right,
            kind,
            on,
            ..
        } => {
            let (left, right) = (choose_build_sides(*left), choose_build_sides(*right));
            let build = if left.estimated_rows() < right.estimated_rows() {
                Side::Left
            } else {
                Side::Right
            };
            Plan::Join {
                left: Box::new(left),
                right: Box::new(right),
                kind,
                on,
                build,
            }
        }
        other => map_inputs(other, choose_build_sides),
    }
}

/// The node with `f` applied to each of its inputs.
fn map_inputs(plan: Plan, f: impl Fn(Plan) -> Plan) -> Plan {
    match plan {
        Plan::Scan { .. } => plan,
        Plan::Filter { input, predicate } => Plan::Filter {
            input: Box::new(f(*input)),
            predicate,
        },
        Plan::Project { input, exprs } => Plan::Project {
            input: Box::new(f(*input)),
            exprs,
        },
        Plan::Aggregate {
            input,
            group_by,
            aggs,
        } => Plan::Aggregate {
            input: Box::new(f(*input)),
            group_by,
            aggs,
        },
        Plan::Join {
            left,
            right,
            kind,
            on,
            build,
        } => Plan::Join {
            left: Box::new(f(*left)),
            right: Box::new(f(*right)),
            kind,
            on,
            build,
        },
        Plan::Sort { input, keys } => Plan::Sort {
            input: Box::new(f(*input)),
            keys,
        },
        Plan::Limit { input, n } => Plan::Limit {
            input: Box::new(f(*input)),
            n,
        },
    }
}

/// Cuts every scan down to the columns used above it.
pub fn prune_columns(plan: Plan) -> Plan {
    let output = names(&plan);
    prune(plan, output)
}

/// `plan`, its scans keeping the columns in `needed` and those its own
/// nodes use.
fn prune(plan: Plan, mut needed: BTreeSet<String>) -> Plan {
    match plan {
        Plan::Scan {
            alias,
            table,
            columns,
        } => {
            let fields = &table.schema().fields;
            let mut kept: Vec<usize> = columns
                .iter()
                .copied()
                .filter(|&c| needed.contains(&format!("{alias}.{}", fields[c].name)))
                .collect();
            if kept.is_empty() {
                kept.extend(columns.first());
            }
            Plan::Scan {
                alias,
                table,
                columns: kept,
            }
        }
        Plan::Filter { input, predicate } => {
            needed.extend(predicate.columns());
            Plan::Filter {
                input: Box::new(prune(*input, needed)),
                predicate,
            }
        }
        Plan::Project { input, exprs } => {
            let used = exprs.iter().flat_map(|(e, _)| e.columns()).collect();
            Plan::Project {
                input: Box::new(prune(*input, used)),
                exprs,
            }
        }
        Plan::Aggregate {
            input,
            group_by,
            aggs,
        } => {
            let mut used: BTreeSet<String> = group_by.iter().cloned().collect();
            used.extend(aggs.iter().filter_map(|a| a.column.clone()));
            Plan::Aggregate {
                input: Box::new(prune(*input, used)),
                group_by,
                aggs,
            }
        }
        Plan::Join {
            left,
            right,
            kind,
            on,
            build,
        } => {
            for (l, r) in &on {
                needed.insert(l.clone());
                needed.insert(r.clone());
            }
            Plan::Join {
                left: Box::new(prune(*left, needed.clone())),
                right: Box::new(prune(*right, needed)),
                kind,
                on,
                build,
            }
        }
        Plan::Sort { input, keys } => {
            needed.extend(keys.iter().map(|k| k.column.clone()));
            Plan::Sort {
                input: Box::new(prune(*input, needed)),
                keys,
            }
        }
        Plan::Limit { input, n } => Plan::Limit {
            input: Box::new(prune(*input, needed)),
            n,
        },
    }
}
