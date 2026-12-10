//! Milestone 8: a scan, filter and aggregate pipeline on every core, by
//! morsels.
//!
//! Run with `cargo test --test m8_parallel`.
//!
//! The answer may not depend on the number of threads: every count from
//! 1 to 8 (more than this machine may have cores, which is allowed) is set
//! beside the plan run on one thread by `execute`, on tables of fewer
//! batches than threads, of batches of one row, and of none. The groups
//! may come in any order, and a `Float64` sum may differ in its last
//! bits. Then the merge of two aggregators, on its own.
//!
//! No test can see whether the threads ran at the same time; the
//! measurement in `README.md` can.

mod support;

use std::sync::Arc;

use query_engine::{
    Agg, AggFunc, Aggregator, JoinKind, Plan, SortKey, Table, col, execute, execute_parallel, lit,
};
use support::{
    assert_same_rows, assert_well_formed, run, stations, stations_schema, table, trips,
    trips_schema,
};

fn pipelines(data: &Arc<Table>) -> Vec<Plan> {
    let scan = || Plan::scan("t", Arc::clone(data));
    vec![
        scan().aggregate(
            &["t.station"],
            vec![
                Agg::count_star("n"),
                Agg::sum("t.fare", "fares"),
                Agg::avg("t.km", "km"),
                Agg::min("t.line", "line"),
                Agg::max("t.fare", "top"),
            ],
        ),
        scan()
            .filter(
                col("t.fare")
                    .gt(lit(300))
                    .and(col("t.night").is_null().or(col("t.night"))),
            )
            .aggregate(
                &["t.line", "t.station"],
                vec![Agg::sum("t.km", "km"), Agg::count("t.km", "n")],
            ),
        scan()
            .filter(col("t.km").lt(lit(20.0)))
            .project(vec![
                (col("t.fare") / lit(100), "euros"),
                (col("t.line"), "line"),
            ])
            .filter(col("euros").gt(lit(1.0)))
            .aggregate(
                &["line"],
                vec![Agg::avg("euros", "mean"), Agg::min("euros", "least")],
            ),
        scan().aggregate(
            &[],
            vec![
                Agg::count_star("n"),
                Agg::sum("t.fare", "fares"),
                Agg::max("t.km", "far"),
            ],
        ),
        scan()
            .filter(col("t.id").lt(lit(0)))
            .aggregate(&[], vec![Agg::count_star("n"), Agg::avg("t.km", "km")]),
        scan().aggregate(&["t.id"], vec![Agg::count_star("n")]),
    ]
}

fn check_threads(data: &Arc<Table>, what: &str) {
    for plan in pipelines(data) {
        let one = execute(&plan)
            .unwrap_or_else(|e| panic!("{plan}{e}"))
            .rows();
        let (names, want) = run(&plan);
        assert_same_rows(&one, &want, &format!("execute, {what}\n{plan}"));
        for threads in 1..=8 {
            let result = execute_parallel(&plan, threads).unwrap_or_else(|e| panic!("{plan}{e}"));
            assert_well_formed(&result, &names, what);
            assert_same_rows(
                &result.rows(),
                &one,
                &format!("{threads} threads, {what}\n{plan}"),
            );
        }
    }
}

#[test]
fn every_number_of_threads_gives_the_same_groups() {
    let rows = trips(6_000, 50, 10, 41);
    check_threads(
        &table(&trips_schema(), &rows, 256),
        "6 000 rows in batches of 256",
    );
    check_threads(
        &table(&trips_schema(), &rows, 1024),
        "6 000 rows in batches of 1 024",
    );
}

#[test]
fn fewer_batches_than_threads_one_row_batches_and_no_rows() {
    let rows = trips(300, 4, 10, 43);
    check_threads(&table(&trips_schema(), &rows, 1024), "one batch");
    check_threads(
        &table(&trips_schema(), &rows[..3], 1),
        "three batches of one row",
    );
    check_threads(&table(&trips_schema(), &[], 8), "an empty table");
}

#[test]
fn zero_threads_are_taken_as_one() {
    let data = table(&trips_schema(), &trips(500, 6, 0, 3), 100);
    for plan in pipelines(&data) {
        assert_same_rows(
            &execute_parallel(&plan, 0).unwrap().rows(),
            &execute(&plan).unwrap().rows(),
            "0 threads",
        );
    }
}

#[test]
fn many_runs_on_four_threads_never_lose_or_repeat_a_morsel() {
    let data = table(&trips_schema(), &trips(4_000, 20, 5, 47), 16);
    let plan = Plan::scan("t", data).aggregate(&["t.station"], vec![Agg::count_star("n")]);
    let want = execute(&plan).unwrap().rows();
    for run in 0..30 {
        assert_same_rows(
            &execute_parallel(&plan, 4).unwrap().rows(),
            &want,
            &format!("run {run}"),
        );
    }
}

#[test]
fn other_plans_run_as_execute_runs_them() {
    let t = table(&trips_schema(), &trips(700, 12, 5, 5), 64);
    let s = table(&stations_schema(), &stations(12, &[2]), 4);
    let plans = [
        Plan::scan("t", Arc::clone(&t))
            .join(
                Plan::scan("s", Arc::clone(&s)),
                JoinKind::Inner,
                &[("t.station", "s.station")],
            )
            .aggregate(&["s.province"], vec![Agg::sum("t.fare", "f")]),
        Plan::scan("t", Arc::clone(&t))
            .aggregate(&["t.line"], vec![Agg::count_star("n")])
            .sort(vec![SortKey::desc("n")]),
        Plan::scan("t", Arc::clone(&t)).filter(col("t.night")),
        Plan::scan("t", Arc::clone(&t))
            .limit(5)
            .aggregate(&[], vec![Agg::count_star("n")]),
    ];
    for plan in plans {
        let (_, want) = run(&plan);
        for threads in [1, 3] {
            assert_same_rows(
                &execute_parallel(&plan, threads).unwrap().rows(),
                &want,
                &format!("{plan}"),
            );
        }
    }
}

#[test]
fn two_aggregators_merged_are_one_aggregator_over_both_inputs() {
    let data = table(&trips_schema(), &trips(3_000, 30, 15, 53), 100);
    let plan = Plan::scan("t", Arc::clone(&data)).aggregate(
        &["t.line", "t.station"],
        vec![
            Agg::count_star("n"),
            Agg::count("t.fare", "fares"),
            Agg::sum("t.fare", "total"),
            Agg::sum("t.km", "km"),
            Agg::min("t.km", "nearest"),
            Agg::max("t.line", "last"),
            Agg::avg("t.fare", "mean"),
        ],
    );
    let output = plan.schema().unwrap();
    let input = data.schema();
    let keys = vec![2, 1];
    let aggs = vec![
        (AggFunc::CountStar, None),
        (AggFunc::Count, Some(3)),
        (AggFunc::Sum, Some(3)),
        (AggFunc::Sum, Some(4)),
        (AggFunc::Min, Some(4)),
        (AggFunc::Max, Some(2)),
        (AggFunc::Avg, Some(3)),
    ];
    let fresh = || Aggregator::new(input, keys.clone(), aggs.clone(), output.clone());
    let (mut first, mut second) = (fresh(), fresh());
    for (i, batch) in data.batches().iter().enumerate() {
        let part = if i % 3 == 0 { &mut first } else { &mut second };
        part.update(batch);
    }
    first.merge(second);
    let merged = Table::new(output.clone(), first.finish());
    let (_, want) = run(&plan);
    assert_same_rows(&merged.rows(), &want, "merged");

    // The groups new to the first come after its own, in their order.
    let early = fresh();
    let mut late = fresh();
    late.update(&data.batches()[0]);
    let mut merged = early;
    merged.merge(late.clone());
    let order = |a: Aggregator| -> Vec<Vec<query_engine::Value>> {
        Table::new(output.clone(), a.finish())
            .rows()
            .into_iter()
            .map(|r| r[..2].to_vec())
            .collect()
    };
    assert_eq!(order(merged), order(late));
}
