//! Milestone 5: aggregations, operators with one-to-one matching, and
//! recording rules.

mod common;

use common::*;
use watch::query::{EvalError, Value, query};
use watch::{Ruler, Store, parse_rules};

/// Load on four nodes of two racks, and their memory.
fn cluster() -> Store {
    let mut s = Store::new();
    for (node, rack, load, avail) in [
        ("node01", "r1", 0.25, 100.0),
        ("node02", "r1", 0.75, 50.0),
        ("node03", "r2", 0.5, 10.0),
        ("node04", "r2", f64::NAN, 40.0),
    ] {
        let l = [("job", "node"), ("node", node), ("rack", rack)];
        s.append(&series("load", &l), 0, load).unwrap();
        s.append(&series("mem_avail", &l), 0, avail).unwrap();
        s.append(&series("mem_total", &l), 0, 200.0).unwrap();
    }
    s
}

fn error(store: &Store, text: &str) -> EvalError {
    match query(store, text, 0) {
        Err(e) => e,
        Ok(v) => panic!("{text} gave {v:?}, not an error"),
    }
}

#[test]
fn aggregations_by_and_without() {
    let s = cluster();
    assert_eq!(
        vector(&s, "sum by (rack) (mem_avail)", 0),
        [
            ("{rack=\"r1\"}".to_owned(), 150.0),
            ("{rack=\"r2\"}".to_owned(), 50.0)
        ]
    );
    assert_eq!(
        vector(&s, "count without (node) (mem_avail)", 0),
        [
            ("{job=\"node\", rack=\"r1\"}".to_owned(), 2.0),
            ("{job=\"node\", rack=\"r2\"}".to_owned(), 2.0)
        ],
        "without drops the listed labels and the metric name"
    );
    assert_eq!(vector(&s, "sum(mem_avail)", 0), [("{}".to_owned(), 200.0)]);
    assert_eq!(vector(&s, "avg by (rack) (mem_avail)", 0)[1].1, 25.0);
    assert_eq!(vector(&s, "min by (job) (mem_avail)", 0)[0].1, 10.0);
    assert_eq!(vector(&s, "max by (job) (mem_avail)", 0)[0].1, 100.0);
    assert!(
        vector(&s, "sum(nothing)", 0).is_empty(),
        "no elements, no groups"
    );
}

#[test]
fn max_and_min_pass_over_nan() {
    let s = cluster();
    // node04's load is NaN; r2 is node03 (0.5) and node04.
    assert_eq!(vector(&s, "max by (rack) (load)", 0)[1].1, 0.5);
    assert_eq!(vector(&s, "min by (rack) (load)", 0)[1].1, 0.5);
    assert!(
        vector(&s, "sum by (rack) (load)", 0)[1].1.is_nan(),
        "sum keeps the NaN"
    );
}

#[test]
fn vector_and_number() {
    let s = cluster();
    let v = vector(&s, "mem_avail / 2", 0);
    assert_eq!(
        v[0],
        (
            "{job=\"node\", node=\"node01\", rack=\"r1\"}".to_owned(),
            50.0
        ),
        "arithmetic drops the metric name"
    );
    let v = vector(&s, "mem_avail < 45", 0);
    assert_eq!(
        v,
        [
            (
                "mem_avail{job=\"node\", node=\"node03\", rack=\"r2\"}".to_owned(),
                10.0
            ),
            (
                "mem_avail{job=\"node\", node=\"node04\", rack=\"r2\"}".to_owned(),
                40.0
            )
        ],
        "a comparison filters, keeping the element's value and name"
    );
    let v = vector(&s, "mem_avail < bool 45", 0);
    assert_eq!(v.len(), 4);
    assert_eq!(
        v[0],
        (
            "{job=\"node\", node=\"node01\", rack=\"r1\"}".to_owned(),
            0.0
        )
    );
    assert_eq!(v[2].1, 1.0);
    let v = vector(&s, "45 > mem_avail", 0);
    assert_eq!(
        v.iter().map(|x| x.1).collect::<Vec<_>>(),
        [10.0, 40.0],
        "the vector's value, not the number's"
    );
    let v = vector(&s, "100 - mem_avail", 0);
    assert_eq!(v[0].1, 0.0);
    assert!(!v[0].0.contains("mem_avail"));
    assert!(
        vector(&s, "load > 0.3", 0).iter().all(|x| !x.1.is_nan()),
        "NaN compares false"
    );
    assert_eq!(vector(&s, "-mem_avail", 0)[3].1, -40.0);
}

#[test]
fn numbers_and_precedence() {
    let s = Store::new();
    let n = |text: &str| match query(&s, text, 0).unwrap() {
        Value::Scalar(v) => v,
        v => panic!("{text}: {v:?}"),
    };
    assert_eq!(n("1 + 2 * 3"), 7.0);
    assert_eq!(n("10 - 4 - 3"), 3.0, "left to right");
    assert_eq!(n("2 * 3 / 4"), 1.5);
    assert_eq!(n("(1 + 2) * 3"), 9.0);
    assert_eq!(n("1 / 0"), f64::INFINITY);
    assert!(n("0 / 0").is_nan());
    assert_eq!(n("-1 / 0"), f64::NEG_INFINITY);
    assert_eq!(n("2 > bool 1"), 1.0);
    assert_eq!(n("4 * 3600"), 14_400.0);
}

#[test]
fn one_to_one_matching_on_identical_labels() {
    let s = cluster();
    let v = vector(&s, "mem_avail / mem_total", 0);
    assert_eq!(v.len(), 4);
    assert_eq!(
        v[0],
        (
            "{job=\"node\", node=\"node01\", rack=\"r1\"}".to_owned(),
            0.5
        )
    );
    assert_eq!(v[2].1, 0.05);
    let v = vector(&s, "mem_avail / mem_total < 0.2", 0);
    assert_eq!(
        v,
        [(
            "{job=\"node\", node=\"node03\", rack=\"r2\"}".to_owned(),
            0.05
        )]
    );
    let v = vector(&s, "mem_avail < mem_total / 4", 0);
    assert_eq!(v.len(), 2);
    assert!(
        v[0].0.starts_with("mem_avail{"),
        "a comparison of vectors keeps the left name"
    );
}

#[test]
fn on_and_ignoring() {
    let mut s = cluster();
    s.append(&series("rack_limit", &[("rack", "r1")]), 0, 120.0)
        .unwrap();
    s.append(&series("rack_limit", &[("rack", "r2")]), 0, 60.0)
        .unwrap();
    let v = vector(&s, "sum by (rack) (mem_avail) > on (rack) rack_limit", 0);
    assert_eq!(v, [("{rack=\"r1\"}".to_owned(), 150.0)]);
    let v = vector(&s, "sum by (rack) (mem_avail) - on (rack) rack_limit", 0);
    assert_eq!(
        v,
        [
            ("{rack=\"r1\"}".to_owned(), 30.0),
            ("{rack=\"r2\"}".to_owned(), -10.0)
        ]
    );
    s.append(
        &series(
            "mem_avail_v2",
            &[
                ("job", "node"),
                ("node", "node01"),
                ("rack", "r1"),
                ("v", "2"),
            ],
        ),
        0,
        7.0,
    )
    .unwrap();
    let v = vector(&s, "mem_avail_v2 + ignoring (v) mem_avail", 0);
    assert_eq!(
        v,
        [(
            "{job=\"node\", node=\"node01\", rack=\"r1\"}".to_owned(),
            107.0
        )]
    );
    let v = vector(&s, "mem_avail + on (node, job) load", 0);
    assert_eq!(v.len(), 4);
    assert_eq!(
        v[0].0, "{job=\"node\", node=\"node01\"}",
        "with on, only the on labels remain"
    );
    // Elements without a partner are dropped.
    assert!(vector(&s, "mem_avail + rack_limit", 0).is_empty());
}

#[test]
fn many_to_one_without_group_left_is_an_error() {
    let mut s = cluster();
    s.append(&series("rack_limit", &[("rack", "r1")]), 0, 120.0)
        .unwrap();
    s.append(&series("rack_limit", &[("rack", "r2")]), 0, 40.0)
        .unwrap();
    // Two nodes per rack on the left, one limit per rack on the right.
    match error(&s, "mem_avail > on (rack) rack_limit") {
        EvalError::ManyToOne { signature } => assert_eq!(signature.to_string(), "{rack=\"r1\"}"),
        e => panic!("{e:?}"),
    }
    // Raised though every comparison would be false and drop its pair.
    assert!(matches!(
        error(&s, "mem_avail > on (rack) (rack_limit * 1000)"),
        EvalError::ManyToOne { .. }
    ));
    let e = error(&s, "mem_avail - on (rack) rack_limit");
    assert!(
        e.to_string()
            .contains("many-to-one matching must be explicit"),
        "{e}"
    );
    // The other way round, two on the right: duplicate series.
    assert!(matches!(
        error(&s, "rack_limit < on (rack) mem_avail"),
        EvalError::DuplicateRight { .. }
    ));
}

const RECORDING: &str = "# The fraction of memory free, per node.
record: node:mem_avail:ratio
expr: mem_avail
  / mem_total
labels: source=rule

record: rack:mem_avail:min
expr: min by (rack) (node:mem_avail:ratio)
";

#[test]
fn recording_rules_write_series_the_next_rule_can_read() {
    let mut s = cluster();
    let mut ruler = Ruler::new(parse_rules(RECORDING).unwrap());
    let e = ruler.eval(&mut s, 0);
    assert!(e.errors.is_empty(), "{:?}", e.errors);
    assert!(e.to_send.is_empty());
    let v = vector(&s, "node:mem_avail:ratio", 0);
    assert_eq!(v.len(), 4);
    assert_eq!(
        v[0],
        (
            "node:mem_avail:ratio{job=\"node\", node=\"node01\", rack=\"r1\", source=\"rule\"}"
                .to_owned(),
            0.5
        )
    );
    assert_eq!(
        vector(&s, "rack:mem_avail:min", 0),
        [
            ("rack:mem_avail:min{rack=\"r1\"}".to_owned(), 0.25),
            ("rack:mem_avail:min{rack=\"r2\"}".to_owned(), 0.05)
        ],
        "the second rule sees the first rule's series of the same evaluation"
    );
}

#[test]
fn a_recorded_series_that_goes_away_is_marked_stale() {
    let mut s = Store::new();
    let rules = parse_rules("record: hot\nexpr: temp > 80\n").unwrap();
    let mut ruler = Ruler::new(rules);
    s.append(&series("temp", &[("node", "a")]), 0, 85.0)
        .unwrap();
    ruler.eval(&mut s, 0);
    assert_eq!(vector(&s, "hot", 0), [("hot{node=\"a\"}".to_owned(), 85.0)]);
    s.append(&series("temp", &[("node", "a")]), 60_000, 70.0)
        .unwrap();
    ruler.eval(&mut s, 60_000);
    assert!(
        vector(&s, "hot", 90_000).is_empty(),
        "stale at once, not kept for the 5-minute lookback"
    );
}

#[test]
fn a_number_is_recorded_as_one_series_and_a_clash_is_an_error() {
    let mut s = cluster();
    let rules = parse_rules(
        "record: answer\nexpr: 42\n\nrecord: per_job\nexpr: sum without (node) (load)\nlabels: rack=all\n\nrecord: after\nexpr: answer + 1\n",
    )
    .unwrap();
    let mut ruler = Ruler::new(rules);
    let e = ruler.eval(&mut s, 0);
    assert_eq!(vector(&s, "answer", 0), [("answer{}".to_owned(), 42.0)]);
    // r1 and r2 both become rack="all": the rule fails and writes nothing,
    // and the rules after it still run.
    assert_eq!(e.errors.len(), 1);
    assert_eq!(e.errors[0].rule, "per_job");
    assert!(vector(&s, "per_job", 0).is_empty());
    assert_eq!(
        vector(&s, "after", 0),
        [("after{}".to_owned(), 43.0)],
        "the third rule reads the first's series"
    );
}

#[test]
fn a_rule_that_fails_leaves_its_last_series_readable() {
    // Prometheus's Group.Eval returns on an error before its stale
    // markers: the series last written stay for the lookback.
    let mut s = Store::new();
    let rules = parse_rules("record: share\nexpr: used / on (rack) limit\n").unwrap();
    let mut ruler = Ruler::new(rules);
    let used = |node: &str| series("used", &[("node", node), ("rack", "r1")]);
    let limit = series("limit", &[("rack", "r1")]);
    s.append(&used("a"), 0, 50.0).unwrap();
    s.append(&limit, 0, 100.0).unwrap();
    assert!(ruler.eval(&mut s, 0).errors.is_empty());
    // A second node on the rack: many-to-one, an error.
    s.append(&used("a"), 60_000, 50.0).unwrap();
    s.append(&used("b"), 60_000, 30.0).unwrap();
    s.append(&limit, 60_000, 100.0).unwrap();
    assert_eq!(ruler.eval(&mut s, 60_000).errors.len(), 1);
    assert_eq!(
        vector(&s, "share", 90_000),
        [("share{rack=\"r1\"}".to_owned(), 0.5)],
        "no stale marker on an error"
    );
}
