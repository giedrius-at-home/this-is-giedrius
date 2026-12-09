//! Milestone 5: the hash join, in four kinds, built on either side.
//!
//! Run with `cargo test --test m5_join`.
//!
//! Every kind of join, built on the left and on the right, is set beside
//! the model's nested loops on data with keys repeated on both sides,
//! NULL keys on both sides and keys that find nothing. Then the cases a
//! first attempt gets wrong one at a time: NULL never matching NULL, an
//! empty side, and one batch of the probe side that makes more than a
//! batch of output.

mod support;

use std::sync::Arc;

use query_engine::{DataType, Error, JoinKind, Plan, Side, Table, col, execute, lit};
use support::{
    NULL, Row, assert_same_rows, assert_well_formed, int, run, schema, stations, stations_schema,
    table, text, trips, trips_schema,
};

const KINDS: [JoinKind; 4] = [
    JoinKind::Inner,
    JoinKind::Left,
    JoinKind::Semi,
    JoinKind::Anti,
];

/// The plan with its join built on `side`.
fn built_on(plan: Plan, side: Side) -> Plan {
    match plan {
        Plan::Join {
            left,
            right,
            kind,
            on,
            ..
        } => Plan::Join {
            left,
            right,
            kind,
            on,
            build: side,
        },
        other => panic!("not a join: {other}"),
    }
}

fn check(plan: &Plan, what: &str) -> usize {
    let result = execute(plan).unwrap_or_else(|e| panic!("{what}: {plan}{e}"));
    let (names, want) = run(plan);
    assert_well_formed(&result, &names, what);
    // The order of a join's rows is the join's own.
    assert_same_rows(&result.rows(), &want, &format!("{what}\n{plan}"));
    want.len()
}

#[test]
fn every_kind_on_either_side_agrees_with_nested_loops() {
    // 30 stations of which some are listed twice and one has no number;
    // trips at 40 stations, so that some find nothing, and NULL stations.
    let trip_rows = trips(1_200, 40, 10, 4);
    let station_rows = stations(30, &[3, 7, 7, 12]);
    for (trip_batches, station_batches) in [(1024, 1024), (7, 1), (1, 1023), (1023, 7)] {
        let t = table(&trips_schema(), &trip_rows, trip_batches);
        let s = table(&stations_schema(), &station_rows, station_batches);
        for kind in KINDS {
            for side in [Side::Left, Side::Right] {
                let plan = Plan::scan("t", Arc::clone(&t)).join(
                    Plan::scan("s", Arc::clone(&s)),
                    kind,
                    &[("t.station", "s.station")],
                );
                let what = format!(
                    "{kind:?}, built on the {side:?}, batches of {trip_batches} and {station_batches}"
                );
                let rows = check(&built_on(plan, side), &what);
                assert!(rows > 0, "{what}: the data gives rows");
            }
        }
    }
}

#[test]
fn keys_of_two_columns_must_both_be_equal() {
    let trip_rows = trips(800, 6, 10, 8);
    let routes = schema(&[
        ("station", DataType::Int64),
        ("line", DataType::Utf8),
        ("platform", DataType::Int64),
    ]);
    let mut route_rows: Vec<Row> = Vec::new();
    for station in 1..=6 {
        for (i, line) in ["IC", "Sprinter", "IC"].iter().enumerate() {
            route_rows.push(vec![int(station), text(line), int(i as i64 + 1)]);
        }
    }
    route_rows.push(vec![int(2), NULL, int(9)]);
    route_rows.push(vec![NULL, text("IC"), int(9)]);
    let t = table(&trips_schema(), &trip_rows, 100);
    let r = table(&routes, &route_rows, 4);
    for kind in KINDS {
        for side in [Side::Left, Side::Right] {
            let plan = Plan::scan("t", Arc::clone(&t)).join(
                Plan::scan("r", Arc::clone(&r)),
                kind,
                &[("t.station", "r.station"), ("t.line", "r.line")],
            );
            check(
                &built_on(plan, side),
                &format!("{kind:?} on two keys, built on the {side:?}"),
            );
        }
    }
}

fn small(rows: &[Row]) -> Arc<Table> {
    table(
        &schema(&[("k", DataType::Int64), ("v", DataType::Utf8)]),
        rows,
        2,
    )
}

fn joined(left: &[Row], right: &[Row], kind: JoinKind, side: Side) -> Vec<Row> {
    let plan =
        Plan::scan("a", small(left)).join(Plan::scan("b", small(right)), kind, &[("a.k", "b.k")]);
    let mut rows = execute(&built_on(plan, side)).unwrap().rows();
    // In a fixed order to compare: by the text of the row.
    rows.sort_by_key(|r| format!("{r:?}"));
    rows
}

#[test]
fn a_null_key_matches_nothing_not_even_null() {
    let left = vec![vec![NULL, text("l-null")], vec![int(1), text("l-1")]];
    let right = vec![vec![NULL, text("r-null")], vec![int(1), text("r-1")]];
    for side in [Side::Left, Side::Right] {
        assert_eq!(
            joined(&left, &right, JoinKind::Inner, side),
            [vec![int(1), text("l-1"), int(1), text("r-1")]],
            "inner, built on the {side:?}"
        );
        assert_eq!(
            joined(&left, &right, JoinKind::Left, side),
            [
                vec![int(1), text("l-1"), int(1), text("r-1")],
                vec![NULL, text("l-null"), NULL, NULL],
            ],
            "left, built on the {side:?}: the NULL key goes out with NULLs"
        );
        assert_eq!(
            joined(&left, &right, JoinKind::Semi, side),
            [vec![int(1), text("l-1")]],
            "semi, built on the {side:?}"
        );
        assert_eq!(
            joined(&left, &right, JoinKind::Anti, side),
            [vec![NULL, text("l-null")]],
            "anti, built on the {side:?}: NOT EXISTS keeps the NULL key"
        );
    }
}

#[test]
fn duplicates_on_both_sides_make_every_pair_and_semi_gives_each_row_once() {
    let left = vec![
        vec![int(5), text("a")],
        vec![int(5), text("b")],
        vec![int(5), text("c")],
        vec![int(6), text("d")],
    ];
    let right = vec![
        vec![int(5), text("x")],
        vec![int(5), text("y")],
        vec![int(7), text("z")],
    ];
    for side in [Side::Left, Side::Right] {
        let inner = joined(&left, &right, JoinKind::Inner, side);
        assert_eq!(inner.len(), 6, "3 × 2 pairs, built on the {side:?}");
        assert_eq!(joined(&left, &right, JoinKind::Left, side).len(), 7);
        assert_eq!(
            joined(&left, &right, JoinKind::Semi, side),
            [
                vec![int(5), text("a")],
                vec![int(5), text("b")],
                vec![int(5), text("c")],
            ],
            "built on the {side:?}"
        );
        assert_eq!(
            joined(&left, &right, JoinKind::Anti, side),
            [vec![int(6), text("d")]]
        );
    }
}

#[test]
fn an_empty_side_gives_what_sql_says() {
    let some = vec![vec![int(1), text("a")], vec![NULL, text("b")]];
    for side in [Side::Left, Side::Right] {
        for kind in KINDS {
            assert!(
                joined(&[], &some, kind, side).is_empty(),
                "{kind:?} of nothing, built on the {side:?}"
            );
        }
        assert!(joined(&some, &[], JoinKind::Inner, side).is_empty());
        assert!(joined(&some, &[], JoinKind::Semi, side).is_empty());
        assert_eq!(
            joined(&some, &[], JoinKind::Left, side),
            [
                vec![int(1), text("a"), NULL, NULL],
                vec![NULL, text("b"), NULL, NULL]
            ],
            "left join with nothing on the right, built on the {side:?}"
        );
        assert_eq!(joined(&some, &[], JoinKind::Anti, side).len(), 2);
    }
}

#[test]
fn a_probe_batch_that_makes_more_than_a_batch_goes_out_in_several() {
    let s = schema(&[("k", DataType::Int64), ("n", DataType::Int64)]);
    let many: Vec<Row> = (0..1024).map(|i| vec![int(1), int(i)]).collect();
    let few: Vec<Row> = (0..3).map(|i| vec![int(1), int(i)]).collect();
    for side in [Side::Left, Side::Right] {
        for (left, right) in [(&many, &few), (&few, &many)] {
            let plan = Plan::scan("a", table(&s, left, 1024)).join(
                Plan::scan("b", table(&s, right, 1024)),
                JoinKind::Inner,
                &[("a.k", "b.k")],
            );
            let plan = built_on(plan, side);
            let rows = check(
                &plan,
                &format!("3 072 rows from one batch, built on the {side:?}"),
            );
            assert_eq!(rows, 3_072);
        }
    }
}

#[test]
fn a_join_with_filters_and_projections_on_both_sides() {
    let t = table(&trips_schema(), &trips(900, 12, 5, 6), 50);
    let s = table(&stations_schema(), &stations(12, &[4]), 5);
    for kind in KINDS {
        let plan = Plan::scan("t", Arc::clone(&t))
            .filter(col("t.fare").gt(lit(200)))
            .join(
                Plan::scan("s", Arc::clone(&s))
                    .filter(col("s.province").not_equals(lit("Zeeland")))
                    .project(vec![
                        (col("s.station"), "id"),
                        (col("s.province"), "province"),
                    ]),
                kind,
                &[("t.station", "id")],
            )
            .project(vec![(col("t.id"), "trip"), (col("t.line"), "line")]);
        check(&plan, &format!("{kind:?} between filters"));
    }
}

#[test]
fn a_join_is_checked_before_it_runs() {
    let t = table(&trips_schema(), &trips(5, 3, 0, 1), 8);
    let s = table(&stations_schema(), &stations(3, &[]), 8);
    let trips = || Plan::scan("t", Arc::clone(&t));
    let stations = || Plan::scan("s", Arc::clone(&s));
    let names = |plan: Plan| -> Vec<String> {
        plan.schema()
            .unwrap()
            .fields
            .into_iter()
            .map(|f| f.name)
            .collect()
    };
    assert_eq!(
        names(trips().join(stations(), JoinKind::Left, &[("t.station", "s.station")])),
        [
            "t.id",
            "t.station",
            "t.line",
            "t.fare",
            "t.km",
            "t.night",
            "s.station",
            "s.name",
            "s.province"
        ]
    );
    assert_eq!(
        names(trips().join(stations(), JoinKind::Anti, &[("t.station", "s.station")])),
        ["t.id", "t.station", "t.line", "t.fare", "t.km", "t.night"]
    );

    let refused = |plan: Plan| execute(&plan).err().unwrap_or_else(|| panic!("{plan} ran"));
    assert!(
        matches!(
            refused(trips().join(
                Plan::scan("t", Arc::clone(&t)),
                JoinKind::Inner,
                &[("t.id", "t.id")]
            )),
            Error::DuplicateColumn(_)
        ),
        "two scans of the same alias"
    );
    assert!(
        matches!(
            refused(trips().join(stations(), JoinKind::Inner, &[("t.line", "s.station")])),
            Error::Type(_)
        ),
        "keys of different types"
    );
    assert!(
        matches!(
            refused(trips().join(
                Plan::scan("u", Arc::clone(&t)),
                JoinKind::Semi,
                &[("t.km", "u.km")]
            )),
            Error::Type(_)
        ),
        "Float64 keys"
    );
    assert!(matches!(
        refused(trips().join(stations(), JoinKind::Inner, &[])),
        Error::Type(_)
    ));
    assert!(
        matches!(
            refused(trips().join(stations(), JoinKind::Inner, &[("s.station", "t.station")])),
            Error::UnknownColumn(_)
        ),
        "the left key is looked up on the left"
    );
}
