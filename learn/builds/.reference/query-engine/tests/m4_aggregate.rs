//! Milestone 4: hash aggregation on an open-addressing table of your own.
//!
//! Run with `cargo test --test m4_aggregate`.
//!
//! First the table alone: its numbering, its growth, and keys whose hashes
//! collide. Then `GROUP BY` against a `BTreeMap` in the model, on data
//! cut to break the edges: NULL keys and values, one group, every row its
//! own group, an empty input, and batches of 1 to 1 024 rows.

mod support;

use std::sync::Arc;

use query_engine::{Agg, DataType, Error, GroupTable, Plan, col, execute, lit};
use support::{
    BATCH_SIZES, NULL, Row, assert_rows_in_order, assert_well_formed, float, int, run, schema,
    table, text, trips, trips_schema,
};

/// The slots the documentation promises after `n` groups.
fn slots_after(n: usize) -> usize {
    16.max((2 * n).next_power_of_two())
}

#[test]
fn a_new_table_has_sixteen_slots_and_no_group() {
    let table = GroupTable::new();
    assert_eq!(table.slots(), 16);
    assert_eq!(table.len(), 0);
    assert!(table.is_empty());
    assert_eq!(table.find(12345, &[int(1)]), None);
}

#[test]
fn groups_are_numbered_in_order_and_the_table_doubles_at_half_full() {
    let mut table = GroupTable::new();
    for i in 0..5_000i64 {
        // Any spread of hashes will do here; these are distinct.
        let hash = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let (group, new) = table.find_or_insert(hash, &[int(i * 3)]);
        assert_eq!((group, new), (i as u32, true), "key {}", i * 3);
        assert_eq!(table.len(), i as usize + 1);
        assert_eq!(
            table.slots(),
            slots_after(i as usize + 1),
            "after {} groups",
            i + 1
        );
    }
    assert_eq!(slots_after(8), 16);
    assert_eq!(
        slots_after(9),
        32,
        "the ninth group would fill more than half"
    );
    for i in (0..5_000i64).rev() {
        let hash = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        assert_eq!(table.find_or_insert(hash, &[int(i * 3)]), (i as u32, false));
        assert_eq!(table.find(hash, &[int(i * 3)]), Some(i as u32));
        assert_eq!(table.key(i as u32), [int(i * 3)]);
    }
    assert_eq!(table.len(), 5_000);
}

#[test]
fn keys_whose_hashes_collide_are_told_apart_by_their_values() {
    // Every hash the same: one long run of probes.
    let mut table = GroupTable::new();
    for i in 0..600 {
        assert_eq!(
            table.find_or_insert(7, &[text(&format!("s{i}"))]),
            (i, true)
        );
    }
    for i in 0..600 {
        assert_eq!(table.find(7, &[text(&format!("s{i}"))]), Some(i));
    }
    assert_eq!(table.find(7, &[text("s600")]), None);
    assert_eq!(
        table.find(8, &[text("s1")]),
        None,
        "the hash is part of the key"
    );

    // Hashes that differ only above the bits a slot uses.
    let mut table = GroupTable::new();
    for i in 0..300u64 {
        let hash = (i << 40) | 5;
        assert_eq!(
            table.find_or_insert(hash, &[int(i as i64)]),
            (i as u32, true)
        );
    }
    for i in 0..300u64 {
        assert_eq!(table.find((i << 40) | 5, &[int(i as i64)]), Some(i as u32));
    }
}

#[test]
fn null_keys_are_one_group_and_keys_of_several_columns_compare_whole() {
    let mut table = GroupTable::new();
    assert_eq!(table.find_or_insert(1, &[NULL, int(1)]), (0, true));
    assert_eq!(
        table.find_or_insert(1, &[NULL, int(1)]),
        (0, false),
        "NULL is NULL's group"
    );
    assert_eq!(table.find_or_insert(1, &[NULL, int(2)]), (1, true));
    assert_eq!(table.find_or_insert(1, &[int(1), NULL]), (2, true));
    assert_eq!(table.find_or_insert(1, &[int(1), int(1)]), (3, true));
    assert_eq!(table.key(1), [NULL, int(2)]);
}

fn check(plan: &Plan, what: &str) {
    let result = execute(plan).unwrap_or_else(|e| panic!("{what}: {plan}{e}"));
    let (names, want) = run(plan);
    assert_well_formed(&result, &names, what);
    // The groups come out in the order their first rows arrived.
    assert_rows_in_order(&result.rows(), &want, &format!("{what}\n{plan}"));
}

fn every_aggregate() -> Vec<Agg> {
    vec![
        Agg::count_star("rows"),
        Agg::count("t.fare", "fares"),
        Agg::sum("t.fare", "total"),
        Agg::sum("t.km", "km"),
        Agg::min("t.fare", "cheapest"),
        Agg::max("t.km", "longest"),
        Agg::min("t.line", "first_line"),
        Agg::max("t.line", "last_line"),
        Agg::max("t.night", "any_night"),
        Agg::avg("t.fare", "mean_fare"),
        Agg::avg("t.km", "mean_km"),
    ]
}

#[test]
fn group_by_agrees_with_the_model() {
    let rows = trips(3_000, 25, 20, 5);
    for batch_rows in BATCH_SIZES {
        let data = table(&trips_schema(), &rows, batch_rows);
        let scan = || Plan::scan("t", Arc::clone(&data));
        let what = format!("batches of {batch_rows}");
        check(&scan().aggregate(&["t.station"], every_aggregate()), &what);
        check(
            &scan().aggregate(&["t.line", "t.station"], every_aggregate()),
            &what,
        );
        check(
            &scan().aggregate(&["t.night"], vec![Agg::count_star("n")]),
            &what,
        );
        check(&scan().aggregate(&[], every_aggregate()), &what);
        check(
            &scan().aggregate(&["t.station", "t.line"], vec![]),
            &format!("{what}, keys alone"),
        );
        check(
            &scan()
                .filter(col("t.fare").gt(lit(500)))
                .project(vec![(col("t.station") * lit(10), "s"), (col("t.km"), "km")])
                .aggregate(&["s"], vec![Agg::sum("km", "km"), Agg::count("km", "n")]),
            &what,
        );
    }
}

#[test]
fn one_group_and_every_row_its_own_group() {
    let rows = trips(2_100, 1, 0, 9);
    let data = table(&trips_schema(), &rows, 1024);
    let one = Plan::scan("t", Arc::clone(&data)).aggregate(&["t.station"], every_aggregate());
    check(&one, "every row in one group");
    assert_eq!(execute(&one).unwrap().num_rows(), 1);

    let own = Plan::scan("t", data).aggregate(&["t.id"], every_aggregate());
    check(&own, "every row its own group");
    let result = execute(&own).unwrap();
    assert_eq!(result.num_rows(), 2_100);
    assert!(
        result.batches().len() >= 3,
        "2 100 groups go out in batches of at most 1 024"
    );
}

#[test]
fn an_empty_input_gives_no_group_with_keys_and_one_row_without() {
    let data = table(&trips_schema(), &[], 8);
    let keyed = Plan::scan("t", Arc::clone(&data)).aggregate(&["t.line"], every_aggregate());
    assert!(execute(&keyed).unwrap().batches().is_empty());
    let whole = Plan::scan("t", data).aggregate(&[], every_aggregate());
    let result = execute(&whole).unwrap();
    assert_eq!(
        result.rows(),
        [vec![
            int(0),
            int(0),
            NULL,
            NULL,
            NULL,
            NULL,
            NULL,
            NULL,
            NULL,
            NULL,
            NULL
        ]],
        "count(*) and count are 0, everything else NULL"
    );
}

#[test]
fn a_group_with_only_nulls_counts_zero_and_sums_to_null() {
    let s = schema(&[
        ("k", DataType::Utf8),
        ("v", DataType::Int64),
        ("x", DataType::Float64),
    ]);
    let rows: Vec<Row> = vec![
        vec![text("a"), NULL, NULL],
        vec![NULL, int(5), float(1.5)],
        vec![text("a"), NULL, NULL],
        vec![NULL, int(7), NULL],
        vec![text("b"), int(i64::MAX), float(0.25)],
        vec![text("b"), int(1), float(0.25)],
    ];
    let plan = Plan::scan("t", table(&s, &rows, 4)).aggregate(
        &["t.k"],
        vec![
            Agg::count_star("n"),
            Agg::count("t.v", "values"),
            Agg::sum("t.v", "sum"),
            Agg::min("t.x", "min"),
            Agg::avg("t.v", "avg"),
        ],
    );
    assert_eq!(
        execute(&plan).unwrap().rows(),
        [
            vec![text("a"), int(2), int(0), NULL, NULL, NULL],
            vec![NULL, int(2), int(2), int(12), float(1.5), float(6.0)],
            vec![
                text("b"),
                int(2),
                int(2),
                int(i64::MIN),
                float(0.25),
                float((i64::MAX as f64 + 1.0) / 2.0)
            ],
        ],
        "NULL keys are one group; an Int64 sum wraps"
    );
}

#[test]
fn an_aggregate_is_checked_before_it_runs() {
    let data = table(&trips_schema(), &trips(5, 3, 0, 1), 8);
    let scan = || Plan::scan("t", Arc::clone(&data));
    let types = scan()
        .aggregate(
            &["t.line", "t.night"],
            vec![
                Agg::count_star("a"),
                Agg::count("t.km", "b"),
                Agg::sum("t.fare", "c"),
                Agg::sum("t.km", "d"),
                Agg::avg("t.fare", "e"),
                Agg::min("t.line", "f"),
                Agg::max("t.night", "g"),
            ],
        )
        .schema()
        .unwrap();
    assert_eq!(
        types,
        schema(&[
            ("t.line", DataType::Utf8),
            ("t.night", DataType::Bool),
            ("a", DataType::Int64),
            ("b", DataType::Int64),
            ("c", DataType::Int64),
            ("d", DataType::Float64),
            ("e", DataType::Float64),
            ("f", DataType::Utf8),
            ("g", DataType::Bool),
        ])
    );

    let refused = |plan: Plan| execute(&plan).err().unwrap_or_else(|| panic!("{plan} ran"));
    assert!(
        matches!(
            refused(scan().aggregate(&["t.km"], vec![Agg::count_star("n")])),
            Error::Type(_)
        ),
        "a Float64 key"
    );
    assert!(matches!(
        refused(scan().aggregate(&["t.station"], vec![Agg::sum("t.line", "s")])),
        Error::Type(_)
    ));
    assert!(matches!(
        refused(scan().aggregate(&[], vec![Agg::avg("t.night", "a")])),
        Error::Type(_)
    ));
    assert!(matches!(
        refused(scan().aggregate(&["t.nope"], vec![Agg::count_star("n")])),
        Error::UnknownColumn(_)
    ));
    assert!(matches!(
        refused(scan().aggregate(&[], vec![Agg::max("t.nope", "m")])),
        Error::UnknownColumn(_)
    ));
    assert!(matches!(
        refused(scan().aggregate(&["t.station"], vec![Agg::count_star("t.station")])),
        Error::DuplicateColumn(_)
    ));
    assert!(matches!(
        refused(scan().aggregate(&[], vec![])),
        Error::Type(_)
    ));
}
