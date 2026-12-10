//! Milestone 7: a rule-based optimiser over the logical plan.
//!
//! Run with `cargo test --test m7_optimiser`.
//!
//! Each rule is checked on the shape of the plan it gives, printed as the
//! plan's `Display` prints it (a filter's conjuncts sorted, so that their
//! order is yours), and every rewritten plan is run beside the one it
//! came from: an optimiser may change the plan, never the answer.

mod support;

use std::collections::BTreeSet;
use std::sync::Arc;

use query_engine::{
    Agg, JoinKind, Plan, SortKey, Table, choose_build_sides, col, execute, lit, optimise,
    prune_columns, push_filters,
};
use support::{assert_same_rows, run, stations, stations_schema, table, trips, trips_schema};

/// 1 000 trips and 31 stations.
fn data() -> (Arc<Table>, Arc<Table>) {
    (
        table(&trips_schema(), &trips(1_000, 35, 10, 17), 64),
        table(&stations_schema(), &stations(30, &[]), 8),
    )
}

const T: &str = "Scan t [t.id, t.station, t.line, t.fare, t.km, t.night]";
const S: &str = "Scan s [s.station, s.name, s.province]";

/// The plan as text, with `T` and `S` for the two whole scans.
fn shape(plan: &Plan) -> String {
    plan.to_string().replace(T, "T").replace(S, "S")
}

/// The plan gives the same rows, and the same columns, as `before`.
fn same_answer(before: &Plan, after: &Plan) {
    let names = |p: &Plan| -> Vec<String> {
        p.schema()
            .unwrap()
            .fields
            .into_iter()
            .map(|f| f.name)
            .collect()
    };
    assert_eq!(
        names(after),
        names(before),
        "the output's columns\n{before}{after}"
    );
    let got = execute(after)
        .unwrap_or_else(|e| panic!("{after}{e}"))
        .rows();
    let (_, want) = run(before);
    assert_same_rows(&got, &want, &format!("before:\n{before}after:\n{after}"));
}

fn joined(kind: JoinKind) -> Plan {
    let (t, s) = data();
    Plan::scan("t", t).join(Plan::scan("s", s), kind, &[("t.station", "s.station")])
}

#[test]
fn a_filter_splits_and_goes_to_each_side_of_an_inner_join() {
    let plan = joined(JoinKind::Inner).filter(
        col("t.fare")
            .gt(lit(400))
            .and(col("s.province").equals(lit("Utrecht")))
            .and(col("t.km").lt(col("s.station"))),
    );
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Filter t.km < s.station
  Join Inner on t.station = s.station, build Right
    Filter t.fare > 400
      T
    Filter s.province = 'Utrecht'
      S
",
        "a conjunct that names both sides stays above"
    );
    same_answer(&plan, &pushed);
}

#[test]
fn nothing_goes_to_the_null_supplying_side_of_a_left_join() {
    let plan = joined(JoinKind::Left).filter(
        col("t.fare")
            .gt(lit(400))
            .and(col("s.province").equals(lit("Utrecht"))),
    );
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Filter s.province = 'Utrecht'
  Join Left on t.station = s.station, build Right
    Filter t.fare > 400
      T
    S
"
    );
    same_answer(&plan, &pushed);

    // Below the join, `s.name IS NULL` would keep no station, and every
    // trip would come out padded with NULLs; above it, it keeps the trips
    // whose station is not in the list.
    let plan = joined(JoinKind::Left).filter(col("s.name").is_null().and(col("t.night")));
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Filter s.name IS NULL
  Join Left on t.station = s.station, build Right
    Filter t.night
      T
    S
"
    );
    same_answer(&plan, &pushed);
    assert!(!execute(&pushed).unwrap().rows().is_empty());
}

#[test]
fn a_semi_or_anti_join_passes_the_left_sides_filters_down() {
    for kind in [JoinKind::Semi, JoinKind::Anti] {
        let plan = joined(kind).filter(col("t.night").or(col("t.fare").lt(lit(0))));
        let pushed = push_filters(plan.clone());
        assert_eq!(
            shape(&pushed),
            format!(
                "Join {kind:?} on t.station = s.station, build Right
  Filter t.night OR (t.fare < 0)
    T
  S
"
            )
        );
        same_answer(&plan, &pushed);
    }
}

#[test]
fn a_filter_passes_a_projection_as_the_expressions_it_names() {
    let (t, _) = data();
    let plan = Plan::scan("t", t)
        .project(vec![
            (col("t.fare") * lit(2), "double"),
            (col("t.station"), "station"),
        ])
        .filter(
            col("double")
                .gt(lit(1000))
                .and(col("station").equals(lit(3))),
        );
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Project [t.fare * 2 AS double, t.station AS station]
  Filter (t.fare * 2) > 1000 AND t.station = 3
    T
"
    );
    same_answer(&plan, &pushed);
}

#[test]
fn a_filter_on_the_keys_passes_an_aggregate_and_one_on_its_results_does_not() {
    let (t, _) = data();
    let plan = Plan::scan("t", t)
        .aggregate(&["t.station"], vec![Agg::count_star("n")])
        .filter(
            col("t.station")
                .gt(lit(3))
                .and(col("n").gt(lit(10)))
                .and(lit(1).lt(lit(2))),
        );
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Filter 1 < 2 AND n > 10
  Aggregate [t.station] [count(*) AS n]
    Filter t.station > 3
      T
",
        "a conjunct that names no column stays where it was written"
    );
    same_answer(&plan, &pushed);
}

#[test]
fn a_filter_passes_a_sort_and_another_filter_but_not_a_limit() {
    let (t, _) = data();
    let plan = Plan::scan("t", Arc::clone(&t))
        .filter(col("t.fare").gt(lit(1)))
        .sort(vec![SortKey::asc("t.fare")])
        .filter(col("t.km").lt(lit(9.5)));
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Sort [t.fare ASC NULLS LAST]
  Filter t.fare > 1 AND t.km < 9.5
    T
"
    );
    same_answer(&plan, &pushed);

    let plan = Plan::scan("t", t)
        .filter(col("t.night"))
        .limit(10)
        .filter(col("t.fare").gt(lit(400)));
    let pushed = push_filters(plan.clone());
    assert_eq!(
        shape(&pushed),
        "Filter t.fare > 400
  Limit 10
    Filter t.night
      T
",
        "the first ten rows that pass are not the rows that pass among the first ten"
    );
    same_answer(&plan, &pushed);
}

#[test]
fn the_estimates_follow_the_stated_rules() {
    let (t, s) = data();
    let trips = || Plan::scan("t", Arc::clone(&t));
    let stations = || Plan::scan("s", Arc::clone(&s));
    let on = &[("t.station", "s.station")];
    let cases = [
        (trips(), 1_000),
        (stations(), 31),
        (stations().filter(col("s.station").gt(lit(1))), 16),
        (trips().filter(col("t.night")).filter(col("t.night")), 250),
        (trips().project(vec![(col("t.id"), "id")]), 1_000),
        (trips().sort(vec![SortKey::asc("t.id")]), 1_000),
        (trips().limit(7), 7),
        (stations().limit(70), 31),
        (trips().aggregate(&["t.line"], vec![]), 1_000),
        (trips().aggregate(&[], vec![Agg::count_star("n")]), 1),
        (trips().join(stations(), JoinKind::Inner, on), 1_000),
        (
            stations().join(trips(), JoinKind::Left, &[("s.station", "t.station")]),
            1_000,
        ),
        (
            stations().join(trips(), JoinKind::Semi, &[("s.station", "t.station")]),
            31,
        ),
        (trips().join(stations(), JoinKind::Anti, on), 1_000),
    ];
    for (plan, rows) in cases {
        assert_eq!(plan.estimated_rows(), rows, "{plan}");
    }
}

#[test]
fn a_join_builds_on_the_smaller_side() {
    let (t, s) = data();
    let trips = || Plan::scan("t", Arc::clone(&t));
    let stations = || Plan::scan("s", Arc::clone(&s));
    let build = |plan: Plan| match choose_build_sides(plan) {
        Plan::Join { build, .. } => build,
        other => panic!("not a join: {other}"),
    };
    use query_engine::Side::{Left, Right};
    let on = &[("t.station", "s.station")];
    let back = &[("s.station", "t.station")];
    assert_eq!(build(trips().join(stations(), JoinKind::Inner, on)), Right);
    assert_eq!(build(stations().join(trips(), JoinKind::Inner, back)), Left);
    assert_eq!(build(stations().join(trips(), JoinKind::Anti, back)), Left);
    // 1 000 halved five times is 32, more than 31; six times, 16.
    let filtered =
        |times: usize| (0..times).fold(trips(), |p, _| p.filter(col("t.fare").gt(lit(0))));
    assert_eq!(
        build(filtered(5).join(stations(), JoinKind::Left, on)),
        Right
    );
    assert_eq!(
        build(filtered(6).join(stations(), JoinKind::Left, on)),
        Left
    );
    // Equal: on the right.
    let other = Plan::scan("u", Arc::clone(&s));
    assert_eq!(
        build(stations().join(other, JoinKind::Inner, &[("s.station", "u.station")])),
        Right
    );
    // And every join of the tree, not only the top one.
    let nested = Plan::scan("u", Arc::clone(&s)).join(
        stations().join(trips(), JoinKind::Inner, back),
        JoinKind::Semi,
        &[("u.station", "s.station")],
    );
    let chosen = choose_build_sides(nested.clone());
    assert!(
        chosen
            .to_string()
            .contains("Join Semi on u.station = s.station, build Left")
    );
    assert!(
        chosen
            .to_string()
            .contains("Join Inner on s.station = t.station, build Left")
    );
    same_answer(&nested, &chosen);
}

#[test]
fn a_scan_keeps_only_the_columns_used_above_it() {
    let (t, s) = data();
    let plan = Plan::scan("t", Arc::clone(&t))
        .join(
            Plan::scan("s", Arc::clone(&s)),
            JoinKind::Inner,
            &[("t.station", "s.station")],
        )
        .filter(col("s.province").equals(lit("Utrecht")))
        .project(vec![(col("t.fare"), "fare"), (col("s.name"), "name")]);
    let pruned = prune_columns(plan.clone());
    assert_eq!(
        pruned.to_string(),
        "Project [t.fare AS fare, s.name AS name]
  Filter s.province = 'Utrecht'
    Join Inner on t.station = s.station, build Right
      Scan t [t.station, t.fare]
      Scan s [s.station, s.name, s.province]
"
    );
    same_answer(&plan, &pruned);

    let counted = Plan::scan("t", Arc::clone(&t)).aggregate(&[], vec![Agg::count_star("n")]);
    let pruned = prune_columns(counted.clone());
    assert_eq!(
        pruned.to_string(),
        "Aggregate [] [count(*) AS n]\n  Scan t [t.id]\n",
        "a scan whose columns are all unused keeps its first"
    );
    same_answer(&counted, &pruned);

    let whole = Plan::scan("t", Arc::clone(&t)).filter(col("t.fare").gt(lit(5)));
    assert_eq!(
        prune_columns(whole.clone()).to_string(),
        whole.to_string(),
        "the output needs them all"
    );

    let reordered = Plan::Scan {
        alias: "t".into(),
        table: Arc::clone(&t),
        columns: vec![4, 3, 0, 1],
    }
    .project(vec![
        (col("t.id") + col("t.fare"), "x"),
        (col("t.km"), "t.fare"),
    ]);
    let pruned = prune_columns(reordered.clone());
    assert_eq!(
        pruned.to_string(),
        "Project [t.id + t.fare AS x, t.km AS t.fare]\n  Scan t [t.km, t.fare, t.id]\n",
        "in the order the scan had them; above a projection only what it computes counts"
    );
    same_answer(&reordered, &pruned);

    let renamed = Plan::scan("t", Arc::clone(&t)).project(vec![(col("t.km"), "t.fare")]);
    assert_eq!(
        prune_columns(renamed).to_string(),
        "Project [t.km AS t.fare]\n  Scan t [t.km]\n"
    );
}

#[test]
fn the_three_rules_together_on_fares_by_province() {
    let (t, s) = data();
    let plan = Plan::scan("t", t)
        .join(
            Plan::scan("s", s),
            JoinKind::Inner,
            &[("t.station", "s.station")],
        )
        .filter(
            col("t.fare")
                .gt(lit(1000))
                .and(col("s.province").equals(lit("Utrecht"))),
        )
        .aggregate(
            &["s.province"],
            vec![Agg::count_star("trips"), Agg::sum("t.fare", "total")],
        )
        .sort(vec![SortKey::desc("total")]);
    let optimised = optimise(plan.clone());
    assert_eq!(
        optimised.to_string(),
        "Sort [total DESC NULLS LAST]
  Aggregate [s.province] [count(*) AS trips, sum(t.fare) AS total]
    Join Inner on t.station = s.station, build Right
      Filter t.fare > 1000
        Scan t [t.station, t.fare]
      Filter s.province = 'Utrecht'
        Scan s [s.station, s.province]
"
    );
    same_answer(&plan, &optimised);
}

#[test]
fn no_rewrite_changes_an_answer() {
    let (t, s) = data();
    let trips = || Plan::scan("t", Arc::clone(&t));
    let stations = || Plan::scan("s", Arc::clone(&s));
    let on = &[("t.station", "s.station")];
    let plans = [
        trips()
            .join(stations(), JoinKind::Left, on)
            .filter(col("s.province").is_null().or(col("t.fare").gt(lit(500)))),
        trips().join(stations(), JoinKind::Left, on).filter(
            col("s.province")
                .not_equals(lit("Zeeland"))
                .and(col("t.night")),
        ),
        stations()
            .join(trips(), JoinKind::Left, &[("s.station", "t.station")])
            .filter(col("t.id").is_null()),
        trips()
            .join(stations(), JoinKind::Anti, on)
            .filter(col("t.line").equals(lit("IC"))),
        trips()
            .join(stations(), JoinKind::Semi, on)
            .project(vec![(col("t.fare") - lit(100), "net"), (col("t.km"), "km")])
            .filter(col("net").gt(lit(0)).and(col("km").gt(lit(5.0)))),
        trips()
            .filter(col("t.fare").gt(lit(0)))
            .aggregate(&["t.line", "t.night"], vec![Agg::avg("t.km", "km")])
            .filter(
                col("t.line")
                    .not_equals(lit("ICE"))
                    .and(col("km").gt(lit(10.0))),
            ),
        trips()
            .aggregate(&[], vec![Agg::count_star("n"), Agg::sum("t.fare", "f")])
            .filter(lit(false)),
        trips()
            .aggregate(&[], vec![Agg::count_star("n")])
            .filter(col("n").gt(lit(5))),
        trips()
            .join(stations(), JoinKind::Inner, on)
            .join(
                Plan::scan("u", Arc::clone(&s)).filter(col("u.province").equals(lit("Gelderland"))),
                JoinKind::Left,
                &[("s.station", "u.station")],
            )
            .filter(col("u.name").is_null().and(col("t.fare").lt(lit(900)))),
        trips()
            .filter(col("t.night"))
            .sort(vec![SortKey::desc("t.fare"), SortKey::asc("t.id")])
            .limit(25)
            .filter(col("t.km").gt(lit(2.0))),
        stations()
            .project(vec![
                (col("s.station"), "id"),
                (col("s.name"), "s.province"),
            ])
            .filter(col("s.province").not_equals(lit("Station 4"))),
    ];
    for plan in plans {
        for rewritten in [
            push_filters(plan.clone()),
            choose_build_sides(plan.clone()),
            prune_columns(plan.clone()),
            optimise(plan.clone()),
        ] {
            same_answer(&plan, &rewritten);
        }
    }
}

#[test]
fn an_expression_names_its_columns() {
    let expr = (col("t.a") + col("t.b"))
        .gt(col("t.a"))
        .and(!col("s.c").is_null());
    let names: BTreeSet<String> = ["s.c", "t.a", "t.b"].map(String::from).into();
    assert_eq!(expr.columns(), names);
    assert!(lit(1).lt(lit(2)).columns().is_empty());
}
