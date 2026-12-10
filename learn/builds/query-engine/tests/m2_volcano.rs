//! Milestone 2: expressions bound to a schema, and the engine that hands
//! on one row at a time.
//!
//! Run with `cargo test --test m2_volcano`.
//!
//! First binding: names, types and what is refused. Then the value of an
//! expression for one row, with SQL's three values written out as truth
//! tables. Last the operators: a scan, a filter and a projection, pulled
//! one row at a time, against the model in `tests/support/mod.rs`.

mod support;

use std::sync::Arc;

use query_engine::{
    Agg, DataType, Error, Expr, Plan, Row, RowFilter, RowOperator, RowProject, RowScan, Schema,
    Value, col, lit, row_plan,
};
use support::{
    NULL, assert_rows_in_order, boolean, float, int, run, schema, table, text, trips, trips_schema,
};

fn sample() -> Schema {
    schema(&[
        ("t.n", DataType::Int64),
        ("t.x", DataType::Float64),
        ("t.s", DataType::Utf8),
        ("t.b", DataType::Bool),
        ("t.c", DataType::Bool),
    ])
}

/// The value of `expr` for one row of `sample()`.
fn value(expr: Expr, row: &[Value]) -> Value {
    expr.bind(&sample())
        .unwrap_or_else(|e| panic!("{expr} does not bind: {e}"))
        .eval_row(row)
}

fn type_of(expr: Expr) -> Result<DataType, Error> {
    expr.bind(&sample()).map(|b| b.data_type())
}

#[test]
fn binding_works_out_the_types() {
    assert_eq!(type_of(col("t.n")).unwrap(), DataType::Int64);
    assert_eq!(type_of(col("t.n") + lit(1)).unwrap(), DataType::Int64);
    assert_eq!(type_of(col("t.n") * col("t.n")).unwrap(), DataType::Int64);
    assert_eq!(type_of(col("t.n") + col("t.x")).unwrap(), DataType::Float64);
    assert_eq!(type_of(lit(1.5) - col("t.n")).unwrap(), DataType::Float64);
    assert_eq!(
        type_of(col("t.n") / lit(2)).unwrap(),
        DataType::Float64,
        "/ is always Float64"
    );
    assert_eq!(type_of(col("t.n").gt(col("t.x"))).unwrap(), DataType::Bool);
    assert_eq!(type_of(col("t.s").lt_eq(lit("m"))).unwrap(), DataType::Bool);
    assert_eq!(
        type_of(col("t.b").equals(col("t.c"))).unwrap(),
        DataType::Bool
    );
    assert_eq!(
        type_of(col("t.b").and(!col("t.c"))).unwrap(),
        DataType::Bool
    );
    assert_eq!(type_of(col("t.s").is_null()).unwrap(), DataType::Bool);
}

#[test]
fn binding_refuses_unknown_names_and_wrong_types() {
    assert!(matches!(type_of(col("t.fare")), Err(Error::UnknownColumn(n)) if n == "t.fare"));
    assert!(
        matches!(type_of(col("n")), Err(Error::UnknownColumn(_))),
        "names are whole"
    );
    assert!(matches!(type_of(col("t.s") + lit(1)), Err(Error::Type(_))));
    assert!(matches!(type_of(col("t.b") * lit(2)), Err(Error::Type(_))));
    assert!(matches!(type_of(col("t.s") / lit(2)), Err(Error::Type(_))));
    assert!(matches!(
        type_of(col("t.s").equals(lit(1))),
        Err(Error::Type(_))
    ));
    assert!(matches!(
        type_of(col("t.b").lt(lit(1))),
        Err(Error::Type(_))
    ));
    assert!(matches!(
        type_of(col("t.n").and(col("t.b"))),
        Err(Error::Type(_))
    ));
    assert!(matches!(
        type_of(col("t.b").or(lit("yes"))),
        Err(Error::Type(_))
    ));
    assert!(matches!(type_of(!col("t.n")), Err(Error::Type(_))));
    assert!(
        matches!(type_of(lit(Value::Null)), Err(Error::Type(_))),
        "a literal NULL"
    );
    assert!(matches!(
        type_of(col("t.n").equals(lit(Value::Null))),
        Err(Error::Type(_))
    ));
    assert!(
        matches!(
            type_of((col("t.n") + col("t.zzz")).gt(lit(1))),
            Err(Error::UnknownColumn(_))
        ),
        "deep in the tree"
    );
}

/// A row of `sample()` with these booleans in `t.b` and `t.c`.
fn bools(b: Value, c: Value) -> Vec<Value> {
    vec![int(1), float(1.0), text("s"), b, c]
}

#[test]
fn and_or_and_not_follow_sqls_three_values() {
    let (t, f) = (boolean(true), boolean(false));
    // (b, c, b AND c, b OR c)
    let table = [
        (t.clone(), t.clone(), t.clone(), t.clone()),
        (t.clone(), f.clone(), f.clone(), t.clone()),
        (t.clone(), NULL, NULL, t.clone()),
        (f.clone(), t.clone(), f.clone(), t.clone()),
        (f.clone(), f.clone(), f.clone(), f.clone()),
        (f.clone(), NULL, f.clone(), NULL),
        (NULL, t.clone(), NULL, t.clone()),
        (NULL, f.clone(), f.clone(), NULL),
        (NULL, NULL, NULL, NULL),
    ];
    for (b, c, and, or) in table {
        let row = bools(b.clone(), c.clone());
        assert_eq!(
            value(col("t.b").and(col("t.c")), &row),
            and,
            "{b:?} AND {c:?}"
        );
        assert_eq!(value(col("t.b").or(col("t.c")), &row), or, "{b:?} OR {c:?}");
    }
    assert_eq!(value(!col("t.b"), &bools(t.clone(), NULL)), f);
    assert_eq!(value(!col("t.b"), &bools(f.clone(), NULL)), t);
    assert_eq!(
        value(!col("t.b"), &bools(NULL, NULL)),
        NULL,
        "NOT NULL is NULL"
    );
    assert_eq!(
        value(col("t.b").is_null(), &bools(NULL, NULL)),
        t,
        "IS NULL is never NULL"
    );
    assert_eq!(value(col("t.b").is_null(), &bools(f.clone(), NULL)), f);
}

#[test]
fn a_null_operand_makes_arithmetic_and_comparisons_null() {
    let row = vec![NULL, float(2.0), NULL, NULL, boolean(true)];
    assert_eq!(value(col("t.n") + lit(1), &row), NULL);
    assert_eq!(value(col("t.x") * col("t.n"), &row), NULL);
    assert_eq!(
        value(col("t.n").equals(col("t.n")), &row),
        NULL,
        "NULL = NULL is NULL"
    );
    assert_eq!(value(col("t.n").not_equals(lit(3)), &row), NULL);
    assert_eq!(value(col("t.s").lt(lit("Zwolle")), &row), NULL);
    assert_eq!(value(col("t.c").equals(col("t.b")), &row), NULL);
    assert_eq!(value(col("t.n").is_null(), &row), boolean(true));
}

#[test]
fn arithmetic_wraps_promotes_and_divides_into_floats() {
    let row = |n: i64, x: f64| vec![int(n), float(x), text(""), NULL, NULL];
    assert_eq!(
        value(col("t.n") + lit(1), &row(i64::MAX, 0.0)),
        int(i64::MIN),
        "wraps"
    );
    assert_eq!(
        value(col("t.n") - lit(1), &row(i64::MIN, 0.0)),
        int(i64::MAX)
    );
    assert_eq!(value(col("t.n") * lit(3), &row(-7, 0.0)), int(-21));
    assert_eq!(value(col("t.n") + col("t.x"), &row(2, 0.5)), float(2.5));
    assert_eq!(value(col("t.x") - col("t.n"), &row(3, 0.5)), float(-2.5));
    assert_eq!(value(col("t.n") / lit(2), &row(7, 0.0)), float(3.5));
    assert_eq!(
        value(col("t.n") / lit(0), &row(7, 0.0)),
        NULL,
        "a divisor of 0"
    );
    assert_eq!(
        value(col("t.n") / col("t.x"), &row(7, 0.0)),
        NULL,
        "a divisor of 0.0"
    );
    assert_eq!(
        value(col("t.n") / col("t.x"), &row(7, -0.0)),
        NULL,
        "and of -0.0"
    );
    assert_eq!(value(lit(0) / col("t.n"), &row(-4, 0.0)), float(-0.0));
}

#[test]
fn comparisons_order_numbers_strings_and_booleans() {
    let row =
        |n: i64, x: f64, s: &str| vec![int(n), float(x), text(s), boolean(false), boolean(true)];
    let r = row(2, 2.0, "Zwolle");
    assert_eq!(
        value(col("t.n").equals(col("t.x")), &r),
        boolean(true),
        "2 = 2.0"
    );
    assert_eq!(value(col("t.n").lt(lit(2.5)), &r), boolean(true));
    assert_eq!(value(col("t.n").gt_eq(lit(3)), &r), boolean(false));
    assert_eq!(
        value(col("t.s").lt(lit("a")), &r),
        boolean(true),
        "byte by byte: Z before a"
    );
    assert_eq!(
        value(col("t.s").gt(lit("Zwol")), &r),
        boolean(true),
        "a prefix comes first"
    );
    assert_eq!(
        value(col("t.s").not_equals(lit("zwolle")), &r),
        boolean(true)
    );
    assert_eq!(
        value(col("t.b").lt(col("t.c")), &r),
        boolean(true),
        "false before true"
    );
    assert_eq!(value(col("t.c").lt_eq(col("t.b")), &r), boolean(false));
    let big = row(9_007_199_254_740_993, 9_007_199_254_740_992.0, "");
    assert_eq!(
        value(col("t.n").equals(lit(9_007_199_254_740_992)), &big),
        boolean(false),
        "two Int64 compare as i64, not as f64"
    );
}

/// A table of `sample()`'s columns without their alias.
fn sample_table(rows: &[Row], batch_rows: usize) -> Arc<query_engine::Table> {
    let fields = sample()
        .fields
        .into_iter()
        .map(|f| (f.name.trim_start_matches("t.").to_owned(), f.data_type))
        .collect::<Vec<_>>();
    let fields: Vec<(&str, DataType)> = fields.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    table(&schema(&fields), rows, batch_rows)
}

fn drain(op: &mut dyn RowOperator) -> Vec<Row> {
    let mut rows = Vec::new();
    while let Some(row) = op.next() {
        rows.push(row);
    }
    rows
}

#[test]
fn a_scan_returns_the_rows_in_order_named_by_its_alias() {
    let rows: Vec<Row> = (0..10)
        .map(|i| {
            vec![
                int(i),
                float(i as f64),
                text(&i.to_string()),
                NULL,
                boolean(i % 2 == 0),
            ]
        })
        .collect();
    for batch_rows in [1, 3, 1024] {
        let mut scan = RowScan::new("trips", sample_table(&rows, batch_rows), &[2, 0]);
        let names: Vec<&str> = scan
            .schema()
            .fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["trips.s", "trips.n"]);
        assert_eq!(scan.schema().fields[0].data_type, DataType::Utf8);
        let got = drain(&mut scan);
        let want: Vec<Row> = rows
            .iter()
            .map(|r| vec![r[2].clone(), r[0].clone()])
            .collect();
        assert_eq!(got, want, "batches of {batch_rows}");
        assert_eq!(scan.next(), None, "after the end, None again");
    }
    let mut empty = RowScan::new("t", sample_table(&[], 8), &[0, 1, 2, 3, 4]);
    assert_eq!(empty.next(), None);
}

/// A source of rows that counts how often it is asked.
struct Counting {
    schema: Schema,
    rows: Vec<Row>,
    asked: Arc<std::sync::atomic::AtomicUsize>,
}

impl RowOperator for Counting {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Row> {
        let at = self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.rows.get(at).cloned()
    }
}

#[test]
fn a_filter_asks_for_no_more_rows_than_it_needs() {
    // The lesson's eight fares, and `fare_cents > 300`.
    let fares = [250, 890, 310, 120, 660, 405, 95, 510];
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let source = Counting {
        schema: schema(&[("t.fare_cents", DataType::Int64)]),
        rows: fares.iter().map(|&f| vec![int(f)]).collect(),
        asked: Arc::clone(&asked),
    };
    let mut filter = RowFilter::new(Box::new(source), &col("t.fare_cents").gt(lit(300))).unwrap();
    let count = || asked.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(filter.next(), Some(vec![int(890)]));
    assert_eq!(count(), 2, "250 dropped, 890 returned, nothing more read");
    assert_eq!(filter.next(), Some(vec![int(310)]));
    assert_eq!(count(), 3);
    assert_eq!(filter.next(), Some(vec![int(660)]));
    assert_eq!(count(), 5);
    let rest = drain(&mut filter);
    assert_eq!(rest, [vec![int(405)], vec![int(510)]]);
    assert_eq!(count(), 9, "eight rows and the call that found the end");
}

#[test]
fn a_filter_keeps_only_rows_whose_predicate_is_true() {
    let rows = vec![
        bools(boolean(true), NULL),
        bools(NULL, NULL),
        bools(boolean(false), boolean(true)),
        bools(boolean(true), boolean(true)),
    ];
    let scan = RowScan::new("t", sample_table(&rows, 2), &[0, 1, 2, 3, 4]);
    let mut filter = RowFilter::new(Box::new(scan), &col("t.b").and(col("t.c"))).unwrap();
    assert_eq!(
        drain(&mut filter),
        [rows[3].clone()],
        "NULL drops a row as false does"
    );

    let scan = RowScan::new("t", sample_table(&rows, 2), &[0, 1, 2, 3, 4]);
    assert!(
        matches!(
            RowFilter::new(Box::new(scan), &(col("t.n") + lit(1))),
            Err(Error::Type(_))
        ),
        "a predicate that is not a Bool"
    );
    let scan = RowScan::new("t", sample_table(&rows, 2), &[0, 1, 2, 3, 4]);
    assert!(matches!(
        RowFilter::new(Box::new(scan), &col("x.b")),
        Err(Error::UnknownColumn(_))
    ));
}

#[test]
fn a_projection_computes_and_names_its_columns() {
    let rows = vec![
        vec![int(4), float(0.5), text("IC"), NULL, NULL],
        vec![NULL, float(1.5), text("Sprinter"), NULL, NULL],
    ];
    let scan = RowScan::new("t", sample_table(&rows, 1024), &[0, 1, 2, 3, 4]);
    let exprs = vec![
        (col("t.n") * lit(2), "double".to_owned()),
        (col("t.s").equals(lit("IC")), "intercity".to_owned()),
        (col("t.x"), "t.x".to_owned()),
    ];
    let mut project = RowProject::new(Box::new(scan), &exprs).unwrap();
    let names: Vec<_> = project
        .schema()
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.data_type))
        .collect();
    assert_eq!(
        names,
        [
            ("double", DataType::Int64),
            ("intercity", DataType::Bool),
            ("t.x", DataType::Float64)
        ]
    );
    assert_eq!(
        drain(&mut project),
        [
            vec![int(8), boolean(true), float(0.5)],
            vec![NULL, boolean(false), float(1.5)]
        ]
    );

    let scan = RowScan::new("t", sample_table(&rows, 1024), &[0]);
    let twice = vec![
        (col("t.n"), "a".to_owned()),
        (col("t.n") + lit(1), "a".to_owned()),
    ];
    assert!(matches!(
        RowProject::new(Box::new(scan), &twice),
        Err(Error::DuplicateColumn(n)) if n == "a"
    ));
}

#[test]
fn a_plan_of_scans_filters_and_projections_runs_a_row_at_a_time() {
    let rows = trips(2_500, 40, 15, 2);
    for batch_rows in [1, 1023, 1024] {
        let data = table(&trips_schema(), &rows, batch_rows);
        let plans = [
            Plan::scan("t", Arc::clone(&data)),
            Plan::scan("t", Arc::clone(&data)).filter(col("t.fare").gt(lit(400))),
            Plan::scan("t", Arc::clone(&data))
                .filter(col("t.line").equals(lit("IC")).or(col("t.night")))
                .project(vec![
                    (col("t.fare") * lit(2) + col("t.km"), "weighted"),
                    (col("t.station"), "station"),
                    (col("t.line").is_null(), "no_line"),
                ])
                .filter(col("weighted").gt(lit(1000.0)).and(!col("no_line"))),
            Plan::scan("t", Arc::clone(&data))
                .filter(col("t.fare").is_null().or(col("t.km").lt(lit(3.0))))
                .filter((col("t.fare") / (col("t.station") - lit(3))).gt(lit(20.5))),
        ];
        for plan in plans {
            let mut root = row_plan(&plan).unwrap_or_else(|e| panic!("{plan}: {e}"));
            let (names, want) = run(&plan);
            let got_names: Vec<String> = root
                .schema()
                .fields
                .iter()
                .map(|f| f.name.clone())
                .collect();
            assert_eq!(got_names, names, "{plan}");
            assert_rows_in_order(
                &drain(root.as_mut()),
                &want,
                &format!("{plan}batches of {batch_rows}"),
            );
        }
    }
}

#[test]
fn the_row_engine_runs_nothing_but_scans_filters_and_projections() {
    let data = table(&trips_schema(), &trips(10, 3, 0, 1), 4);
    let aggregate =
        Plan::scan("t", Arc::clone(&data)).aggregate(&["t.station"], vec![Agg::count_star("n")]);
    assert!(matches!(row_plan(&aggregate), Err(Error::Unsupported(_))));
    let above = aggregate.project(vec![(col("n"), "n")]);
    assert!(
        matches!(row_plan(&above), Err(Error::Unsupported(_))),
        "an aggregate below a projection"
    );
    let limited = Plan::scan("t", data).limit(3);
    assert!(matches!(row_plan(&limited), Err(Error::Unsupported(_))));
}
