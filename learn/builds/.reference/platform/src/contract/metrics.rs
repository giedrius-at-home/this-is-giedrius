//! The metrics' contract ([`crate::Metrics`]): the Prometheus text format.
//! Each function takes a set of metrics with nothing declared and panics,
//! with a message saying what was expected, where it breaks a clause.

use crate::error::Error;
use crate::metrics::{MetricKind, Metrics};

const DURATION_BOUNDS: [f64; 5] = [0.05, 0.1, 0.15, 0.2, 0.3];

/// The operations lesson's sample, with fewer requests in the histogram, and
/// observations whose sum is exact in binary.
pub fn the_exposition_is_the_text_format<M: Metrics + ?Sized>(m: &mut M) {
    m.declare(
        "drukte_requests_total",
        "Forecast requests answered, by status code.",
        MetricKind::Counter,
        &[],
    )
    .unwrap();
    m.declare(
        "drukte_model_age_seconds",
        "Seconds since the model in service was published.",
        MetricKind::Gauge,
        &[],
    )
    .unwrap();
    m.declare(
        "drukte_request_duration_seconds",
        "Time from a request's arrival to its answer.",
        MetricKind::Histogram,
        &DURATION_BOUNDS,
    )
    .unwrap();
    m.add("drukte_requests_total", &[("code", "503")], 312)
        .unwrap();
    m.add("drukte_requests_total", &[("code", "200")], 1_000_000)
        .unwrap();
    m.add("drukte_requests_total", &[("code", "200")], 41_785)
        .unwrap();
    m.set("drukte_model_age_seconds", &[], 3600.0).unwrap();
    m.set("drukte_model_age_seconds", &[], 14_400.0).unwrap();
    for v in [0.03125, 0.125, 1.5, 0.03125, 0.25, 0.125, 0.03125] {
        m.observe("drukte_request_duration_seconds", &[], v)
            .unwrap();
    }
    let want = "\
# HELP drukte_requests_total Forecast requests answered, by status code.
# TYPE drukte_requests_total counter
drukte_requests_total{code=\"200\"} 1041785
drukte_requests_total{code=\"503\"} 312
# HELP drukte_model_age_seconds Seconds since the model in service was published.
# TYPE drukte_model_age_seconds gauge
drukte_model_age_seconds 14400
# HELP drukte_request_duration_seconds Time from a request's arrival to its answer.
# TYPE drukte_request_duration_seconds histogram
drukte_request_duration_seconds_bucket{le=\"0.05\"} 3
drukte_request_duration_seconds_bucket{le=\"0.1\"} 3
drukte_request_duration_seconds_bucket{le=\"0.15\"} 5
drukte_request_duration_seconds_bucket{le=\"0.2\"} 5
drukte_request_duration_seconds_bucket{le=\"0.3\"} 6
drukte_request_duration_seconds_bucket{le=\"+Inf\"} 7
drukte_request_duration_seconds_sum 2.09375
drukte_request_duration_seconds_count 7
";
    let got = m.expose();
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "line {} of the exposition", i + 1);
    }
    assert_eq!(
        got, want,
        "the whole exposition, every line ending in a line feed"
    );
    assert_eq!(
        m.counter("drukte_requests_total", &[("code", "200")]),
        1_041_785
    );
    assert_eq!(m.counter("drukte_requests_total", &[("code", "404")]), 0);
    assert_eq!(m.gauge("drukte_model_age_seconds", &[]), Some(14_400.0));
}

pub fn a_histogram_is_cumulative_and_ends_at_inf<M: Metrics + ?Sized>(m: &mut M) {
    m.declare(
        "age_seconds",
        "Ages.",
        MetricKind::Histogram,
        &[60.0, 300.0],
    )
    .unwrap();
    assert_eq!(
        m.histogram("age_seconds", &[]),
        None,
        "nothing observed yet"
    );
    for v in [-5.0, 60.0, 60.5, 300.0, 299.0, 1e9] {
        m.observe("age_seconds", &[], v).unwrap();
    }
    let h = m.histogram("age_seconds", &[]).expect("a histogram");
    assert_eq!(h.bounds, [60.0, 300.0]);
    assert_eq!(
        h.cumulative,
        [2, 5, 6],
        "a bound counts every observation at or below it: le is inclusive"
    );
    assert_eq!(h.count, 6);
    assert_eq!(h.sum, -5.0 + 60.0 + 60.5 + 300.0 + 299.0 + 1e9);
    let text = m.expose();
    assert!(text.contains("age_seconds_bucket{le=\"60\"} 2\n"), "{text}");
    assert!(text.contains("age_seconds_bucket{le=\"300\"} 5\n"));
    assert!(text.contains("age_seconds_bucket{le=\"+Inf\"} 6\nage_seconds_sum "));
    assert!(text.ends_with("age_seconds_count 6\n"));
}

pub fn labels_are_sorted_and_escaped<M: Metrics + ?Sized>(m: &mut M) {
    m.declare(
        "x_total",
        "A help with a \\ and a\nline feed.",
        MetricKind::Counter,
        &[],
    )
    .unwrap();
    m.declare("lat_seconds", "Latency.", MetricKind::Histogram, &[0.2])
        .unwrap();
    m.add("x_total", &[("path", "/b"), ("code", "200")], 1)
        .unwrap();
    m.add("x_total", &[("code", "200"), ("path", "/a")], 2)
        .unwrap();
    m.add("x_total", &[("code", "500"), ("path", "a\"b\\c\nd")], 3)
        .unwrap();
    m.add("x_total", &[("path", "/b"), ("code", "200")], 1)
        .unwrap();
    m.observe("lat_seconds", &[("replica", "b")], 0.1).unwrap();
    m.observe("lat_seconds", &[("replica", "a")], 0.3).unwrap();
    let want = "\
# HELP x_total A help with a \\\\ and a\\nline feed.
# TYPE x_total counter
x_total{code=\"200\",path=\"/a\"} 2
x_total{code=\"200\",path=\"/b\"} 2
x_total{code=\"500\",path=\"a\\\"b\\\\c\\nd\"} 3
# HELP lat_seconds Latency.
# TYPE lat_seconds histogram
lat_seconds_bucket{replica=\"a\",le=\"0.2\"} 0
lat_seconds_bucket{replica=\"a\",le=\"+Inf\"} 1
lat_seconds_sum{replica=\"a\"} 0.3
lat_seconds_count{replica=\"a\"} 1
lat_seconds_bucket{replica=\"b\",le=\"0.2\"} 1
lat_seconds_bucket{replica=\"b\",le=\"+Inf\"} 1
lat_seconds_sum{replica=\"b\"} 0.1
lat_seconds_count{replica=\"b\"} 1
";
    let got = m.expose();
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "line {} of the exposition", i + 1);
    }
    assert_eq!(got, want);
    assert_eq!(
        m.counter("x_total", &[("path", "/b"), ("code", "200")]),
        2,
        "labels in any order name one sample"
    );
}

pub fn a_family_is_declared_once_with_a_good_name<M: Metrics + ?Sized>(m: &mut M) {
    assert_eq!(m.declare("a_total", "A.", MetricKind::Counter, &[]), Ok(()));
    assert!(
        matches!(
            m.declare("a_total", "B.", MetricKind::Gauge, &[]),
            Err(Error::Invalid(_))
        ),
        "a name is declared once"
    );
    for bad in ["", "9lives", "a-b", "a b", "é"] {
        assert!(
            matches!(
                m.declare(bad, "x", MetricKind::Counter, &[]),
                Err(Error::Invalid(_))
            ),
            "{bad:?} is not a metric name"
        );
    }
    for good in ["_x", "job:rate5m", "a9"] {
        assert_eq!(
            m.declare(good, "x", MetricKind::Gauge, &[]),
            Ok(()),
            "{good:?}"
        );
    }
    for bounds in [
        &[0.2, 0.1][..],
        &[0.1, 0.1],
        &[0.1, f64::INFINITY],
        &[f64::NAN],
    ] {
        assert!(
            matches!(
                m.declare("h_seconds", "x", MetricKind::Histogram, bounds),
                Err(Error::Invalid(_))
            ),
            "bounds {bounds:?} are not finite and increasing"
        );
    }
    assert_eq!(
        m.declare("h_seconds", "x", MetricKind::Histogram, &[]),
        Ok(())
    );
    m.observe("h_seconds", &[], 1.0).unwrap();
    assert!(
        m.expose().contains("h_seconds_bucket{le=\"+Inf\"} 1\n"),
        "a histogram of no bounds has its +Inf bucket"
    );
    let text = m.expose();
    assert_eq!(
        text.matches("# TYPE a_total ").count(),
        1,
        "one TYPE line for a name"
    );
    assert!(text.starts_with("# HELP a_total A.\n# TYPE a_total counter\n"));
}

pub fn a_sample_needs_its_family_and_kind<M: Metrics + ?Sized>(m: &mut M) {
    m.declare("c_total", "C.", MetricKind::Counter, &[])
        .unwrap();
    m.declare("g", "G.", MetricKind::Gauge, &[]).unwrap();
    m.declare("h", "H.", MetricKind::Histogram, &[1.0]).unwrap();
    assert!(matches!(
        m.add("nope_total", &[], 1),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(m.set("c_total", &[], 1.0), Err(Error::Invalid(_))));
    assert!(matches!(m.observe("g", &[], 1.0), Err(Error::Invalid(_))));
    assert!(matches!(m.add("h", &[], 1), Err(Error::Invalid(_))));
    assert_eq!(m.counter("c_total", &[]), 0, "nothing was counted");
    assert_eq!(m.gauge("g", &[]), None);
    assert_eq!(
        m.expose(),
        "# HELP c_total C.\n# TYPE c_total counter\n# HELP g G.\n# TYPE g gauge\n# HELP h H.\n# TYPE h histogram\n",
        "families without samples show their HELP and TYPE only"
    );
    m.set("g", &[], f64::NEG_INFINITY).unwrap();
    assert!(m.expose().contains("\ng -Inf\n"));
    m.set("g", &[], f64::NAN).unwrap();
    assert!(m.expose().contains("\ng NaN\n"));
}

pub fn bad_labels_are_refused<M: Metrics + ?Sized>(m: &mut M) {
    m.declare("c_total", "C.", MetricKind::Counter, &[])
        .unwrap();
    m.declare("h", "H.", MetricKind::Histogram, &[1.0]).unwrap();
    for labels in [
        &[("9x", "a")][..],
        &[("a-b", "a")],
        &[("__name__", "a")],
        &[("a", "1"), ("a", "2")],
    ] {
        assert!(
            matches!(m.add("c_total", labels, 1), Err(Error::Invalid(_))),
            "labels {labels:?}"
        );
    }
    assert!(
        matches!(m.observe("h", &[("le", "1")], 0.5), Err(Error::Invalid(_))),
        "le is the histogram's own label"
    );
    assert!(
        m.add("c_total", &[("le", "1")], 1).is_ok(),
        "on a counter, le is a label"
    );
    assert_eq!(m.histogram("h", &[]), None);
}

pub fn an_empty_label_is_no_label<M: Metrics + ?Sized>(m: &mut M) {
    m.declare("c_total", "C.", MetricKind::Counter, &[])
        .unwrap();
    m.add("c_total", &[("code", "")], 2).unwrap();
    m.add("c_total", &[], 3).unwrap();
    assert_eq!(m.counter("c_total", &[]), 5);
    assert_eq!(m.counter("c_total", &[("code", "")]), 5);
    assert!(m.expose().ends_with("\nc_total 5\n"));
}
