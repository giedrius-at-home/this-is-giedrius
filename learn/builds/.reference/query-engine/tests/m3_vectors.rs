//! Milestone 3: expressions over whole batches, selection vectors, and
//! the vectorised scan, filter, projection and limit.
//!
//! Run with `cargo test --test m3_vectors`.
//!
//! Every expression is computed for every row of batches cut at the
//! edges (1 row, 7, 1 023 and 1 024) and set beside the model's value
//! for each row. Then the columns are made by hand with something other
//! than zero under their NULLs, as a computed column may have, to catch
//! a primitive that reads a value where there is none. Last, whole plans
//! run against the model.

mod support;

use std::sync::Arc;

use query_engine::{
    Batch, Bitmap, Column, ColumnData, DataType, Error, Expr, Plan, Schema, Table, Value, col,
    execute, filter_batch, lit, project_batch, selection,
};
use support::{
    BATCH_SIZES, NULL, Row, assert_rows_in_order, assert_well_formed, boolean, eval, int, run,
    schema, table, text, trips, trips_schema,
};

/// The tests' trips as the scan names them.
fn names() -> Vec<String> {
    trips_schema()
        .fields
        .iter()
        .map(|f| format!("t.{}", f.name))
        .collect()
}

fn aliased() -> Schema {
    schema(&[
        ("t.id", DataType::Int64),
        ("t.station", DataType::Int64),
        ("t.line", DataType::Utf8),
        ("t.fare", DataType::Int64),
        ("t.km", DataType::Float64),
        ("t.night", DataType::Bool),
    ])
}

fn expressions() -> Vec<Expr> {
    vec![
        col("t.fare"),
        lit(42),
        lit("IC"),
        col("t.fare") + col("t.station"),
        col("t.fare") - lit(1000),
        col("t.fare") * col("t.fare"),
        col("t.km") * col("t.fare"),
        lit(2.5) + col("t.station"),
        col("t.fare") / col("t.station"),
        col("t.km") / (col("t.km") - lit(3.0)),
        col("t.fare").gt(lit(400)),
        col("t.fare").lt_eq(col("t.km")),
        col("t.station").equals(lit(3)),
        col("t.station").not_equals(col("t.id")),
        col("t.km").gt_eq(lit(10)),
        col("t.line").equals(lit("IC")),
        col("t.line").lt(lit("ICE")),
        col("t.line").gt_eq(col("t.line")),
        col("t.night").lt(lit(true)),
        col("t.night").equals(col("t.night")),
        col("t.night").and(col("t.fare").gt(lit(100))),
        col("t.night").or(col("t.line").equals(lit("Sprinter"))),
        !col("t.night"),
        !(col("t.fare").gt(lit(0)).or(col("t.km").is_null())),
        col("t.fare").is_null(),
        (col("t.fare") + lit(1)).is_null(),
        col("t.line")
            .is_null()
            .or(col("t.night").and(col("t.km").lt(lit(5.0)))),
    ]
}

#[test]
fn every_expression_agrees_with_the_model_row_by_row() {
    let rows = trips(3_000, 12, 20, 7);
    for batch_rows in BATCH_SIZES {
        let data = table(&trips_schema(), &rows, batch_rows);
        for expr in expressions() {
            let bound = expr.bind(&aliased()).unwrap();
            let mut at = 0;
            for batch in data.batches() {
                let column = bound.eval(batch);
                assert_eq!(column.len(), batch.len(), "{expr}: one value a row");
                assert_eq!(column.data_type(), bound.data_type(), "{expr}");
                for i in 0..batch.len() {
                    let want = eval(&expr, &names(), &rows[at]);
                    let got = column.value(i);
                    assert!(
                        support::close(&got, &want),
                        "{expr}, row {at} {:?}, batches of {batch_rows}: {got:?}, not {want:?}",
                        rows[at]
                    );
                    at += 1;
                }
            }
        }
    }
}

/// A column whose NULL rows hold `junk` in its buffer, as a column an
/// expression computed may.
fn with_junk(values: &[Option<i64>], junk: i64) -> Column {
    let mut validity = Bitmap::new();
    values.iter().for_each(|v| validity.push(v.is_some()));
    Column {
        data: ColumnData::Int64(values.iter().map(|v| v.unwrap_or(junk)).collect()),
        validity,
    }
}

fn bools_with_junk(values: &[Option<bool>], junk: bool) -> Column {
    let mut validity = Bitmap::new();
    values.iter().for_each(|v| validity.push(v.is_some()));
    Column {
        data: ColumnData::Bool(values.iter().map(|v| v.unwrap_or(junk)).collect()),
        validity,
    }
}

fn values(column: &Column) -> Vec<Value> {
    (0..column.len()).map(|i| column.value(i)).collect()
}

#[test]
fn what_lies_under_a_null_changes_no_result() {
    let three = [Some(true), Some(false), None];
    let mut a = Vec::new();
    let mut b = Vec::new();
    for x in three {
        for y in three {
            a.push(x);
            b.push(y);
        }
    }
    let s = schema(&[
        ("a", DataType::Bool),
        ("b", DataType::Bool),
        ("n", DataType::Int64),
    ]);
    let ns = [
        Some(5),
        None,
        Some(-1),
        None,
        Some(0),
        None,
        Some(9),
        None,
        Some(2),
    ];
    for junk in [false, true] {
        let batch = Batch::new(vec![
            bools_with_junk(&a, junk),
            bools_with_junk(&b, !junk),
            with_junk(&ns, if junk { 0 } else { 12_345 }),
        ]);
        let rows: Vec<Row> = (0..9).map(|i| batch.row(i)).collect();
        let names: Vec<String> = ["a", "b", "n"].map(String::from).to_vec();
        for expr in [
            col("a").and(col("b")),
            col("a").or(col("b")),
            !col("a"),
            col("a").is_null(),
            col("n").gt(lit(1)),
            col("n").equals(lit(12_345)),
            col("n").equals(lit(0)),
            col("n") + lit(1),
            lit(10) / col("n"),
            col("n").is_null().or(col("a")),
        ] {
            let got = values(&expr.bind(&s).unwrap().eval(&batch));
            let want: Vec<Value> = rows.iter().map(|r| eval(&expr, &names, r)).collect();
            assert_eq!(got, want, "{expr}, with {junk} under the NULLs");
        }
    }
}

#[test]
fn a_selection_vector_lists_the_rows_that_are_true() {
    let mask = bools_with_junk(
        &[Some(true), None, Some(false), Some(true), None, Some(true)],
        true,
    );
    assert_eq!(
        selection(&mask),
        [0, 3, 5],
        "NULL is not true, whatever lies under it"
    );
    let none = bools_with_junk(&[Some(false), None, Some(false)], false);
    assert!(selection(&none).is_empty());
    let all = Column::from_values(DataType::Bool, &vec![boolean(true); 1024]).unwrap();
    assert_eq!(selection(&all), (0..1024).collect::<Vec<u32>>());
    assert!(selection(&Column::new(DataType::Bool)).is_empty());
}

#[test]
fn a_filter_compacts_its_batch_to_the_rows_that_pass() {
    let rows: Vec<Row> = (0..10)
        .map(|i| {
            vec![
                int(i),
                if i % 4 == 0 {
                    NULL
                } else {
                    text(&format!("r{i}"))
                },
            ]
        })
        .collect();
    let s = schema(&[("n", DataType::Int64), ("s", DataType::Utf8)]);
    let data = table(&s, &rows, 10);
    let batch = &data.batches()[0];
    let even = col("n").equals(lit(0)).or(col("n").gt(lit(5)));
    let kept = filter_batch(&even.bind(&s).unwrap(), batch).expect("rows pass");
    assert_eq!(kept.len(), 5);
    let got: Vec<Row> = (0..kept.len()).map(|i| kept.row(i)).collect();
    assert_eq!(
        got,
        [&rows[0], &rows[6], &rows[7], &rows[8], &rows[9]].map(Clone::clone)
    );
    let nothing = col("n").gt(lit(100)).bind(&s).unwrap();
    assert!(
        filter_batch(&nothing, batch).is_none(),
        "None when no row passes"
    );

    let projected = project_batch(
        &[
            (col("n") * lit(10)).bind(&s).unwrap(),
            col("s").is_null().bind(&s).unwrap(),
        ],
        &kept,
    );
    assert_eq!(projected.row(0), [int(0), boolean(true)]);
    assert_eq!(projected.row(1), [int(60), boolean(false)]);
}

fn rows_of(result: &Table) -> Vec<Row> {
    result.rows()
}

fn check(plan: &Plan, what: &str) {
    let result = execute(plan).unwrap_or_else(|e| panic!("{what}: {plan}{e}"));
    let (names, want) = run(plan);
    assert_well_formed(&result, &names, what);
    assert_rows_in_order(&rows_of(&result), &want, &format!("{what}\n{plan}"));
}

#[test]
fn scans_filters_projections_and_limits_agree_with_the_model() {
    let rows = trips(2_500, 30, 15, 3);
    for batch_rows in BATCH_SIZES {
        let data = table(&trips_schema(), &rows, batch_rows);
        let scan = || Plan::scan("t", Arc::clone(&data));
        let what = format!("batches of {batch_rows}");
        check(&scan(), &what);
        check(
            &Plan::Scan {
                alias: "t".into(),
                table: Arc::clone(&data),
                columns: vec![3, 0],
            },
            &what,
        );
        check(&scan().filter(col("t.fare").gt(lit(2_000))), &what);
        check(&scan().filter(col("t.id").lt(lit(0))), &what);
        check(
            &scan()
                .filter(col("t.night").or(col("t.line").is_null()))
                .project(vec![
                    (col("t.id"), "id"),
                    (col("t.fare") / col("t.km"), "per_km"),
                    (col("t.line").equals(lit("IC")), "ic"),
                ])
                .filter(col("ic").is_null().or(col("per_km").gt(lit(100.0)))),
            &what,
        );
        for n in [0, 1, 7, 1023, 1024, 1025, 2_499, 2_500, 9_999] {
            check(&scan().limit(n), &format!("{what}, LIMIT {n}"));
            check(
                &scan().filter(col("t.fare").gt(lit(1_500))).limit(n),
                &format!("{what}, a filter and LIMIT {n}"),
            );
        }
        check(&scan().limit(3).filter(col("t.fare").gt(lit(0))), &what);
    }
}

#[test]
fn an_empty_table_gives_no_batches() {
    let data = table(&trips_schema(), &[], 8);
    for plan in [
        Plan::scan("t", Arc::clone(&data)),
        Plan::scan("t", Arc::clone(&data)).filter(col("t.fare").gt(lit(0))),
        Plan::scan("t", Arc::clone(&data)).project(vec![(col("t.fare") + lit(1), "f")]),
        Plan::scan("t", data).limit(5),
    ] {
        let result = execute(&plan).unwrap();
        assert!(result.batches().is_empty(), "{plan}");
    }
}

#[test]
fn a_plan_is_checked_before_it_runs() {
    let data = table(&trips_schema(), &trips(5, 3, 0, 1), 8);
    let scan = || Plan::scan("t", Arc::clone(&data));
    let s = scan().schema().unwrap();
    let names: Vec<&str> = s.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["t.id", "t.station", "t.line", "t.fare", "t.km", "t.night"]
    );
    let projected = scan()
        .project(vec![
            (col("t.fare") / lit(2), "half"),
            (col("t.line"), "line"),
        ])
        .schema()
        .unwrap();
    assert_eq!(
        projected,
        schema(&[("half", DataType::Float64), ("line", DataType::Utf8)])
    );
    assert_eq!(scan().limit(2).schema().unwrap(), s);

    let refused = |plan: Plan| execute(&plan).err().unwrap_or_else(|| panic!("{plan} ran"));
    assert!(matches!(
        refused(scan().filter(col("t.fare"))),
        Error::Type(_)
    ));
    assert!(matches!(
        refused(scan().filter(col("fare").gt(lit(1)))),
        Error::UnknownColumn(_)
    ));
    assert!(matches!(
        refused(scan().project(vec![(col("t.id"), "x"), (col("t.fare"), "x")])),
        Error::DuplicateColumn(n) if n == "x"
    ));
    assert!(matches!(refused(scan().project(vec![])), Error::Type(_)));
    assert!(
        matches!(
            refused(
                scan()
                    .project(vec![(col("t.id"), "id")])
                    .filter(col("t.id").gt(lit(1)))
            ),
            Error::UnknownColumn(_)
        ),
        "above a projection only its names are left"
    );
    assert!(matches!(
        refused(scan().limit(1).filter(col("t.line") + lit(1))),
        Error::Type(_)
    ));
}

#[test]
fn the_vectorised_engine_gives_what_the_row_engine_gives() {
    let rows = trips(1_500, 9, 10, 11);
    let data = table(&trips_schema(), &rows, 64);
    let plan = Plan::scan("t", data)
        .filter(col("t.line").not_equals(lit("ICE")))
        .project(vec![
            (col("t.station"), "station"),
            (col("t.fare") * lit(3) - col("t.id"), "score"),
        ])
        .filter(col("score").gt(lit(0)));
    let mut root = query_engine::row_plan(&plan).unwrap();
    let mut by_rows = Vec::new();
    while let Some(row) = root.next() {
        by_rows.push(row);
    }
    assert_rows_in_order(&execute(&plan).unwrap().rows(), &by_rows, "both engines");
    assert!(!by_rows.is_empty());
}
