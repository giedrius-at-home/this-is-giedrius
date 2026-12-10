//! Milestone 1: the text exposition format, parsed with typed errors and
//! written back.

mod common;

use watch::exposition::{self, ErrorKind, MetricType, Page, parse, write};
use watch::labels::NORMAL_NAN;
use watch::rng::Rng;

/// The histogram of *Metrics, logs and alerts*.
const LESSON: &str = "# HELP lab_request_seconds Request latency.
# TYPE lab_request_seconds histogram
lab_request_seconds_bucket{le=\"0.1\"} 900
lab_request_seconds_bucket{le=\"0.25\"} 980
lab_request_seconds_bucket{le=\"+Inf\"} 1000
lab_request_seconds_sum 80.00
lab_request_seconds_count 1000
";

/// The example of the format's documentation, cut to what this build reads
/// (no quoted UTF-8 names).
const DOCS: &str = r#"# HELP http_requests_total The total number of HTTP requests.
# TYPE http_requests_total counter
http_requests_total{method="post",code="200"} 1027 1395066363000
http_requests_total{method="post",code="400"}    3 1395066363000

# Escaping in label values:
msdos_file_access_time_seconds{path="C:\\DIR\\FILE.TXT",error="Cannot find file:\n\"FILE.TXT\""} 1.458255915e9

# Minimalistic line:
metric_without_timestamp_and_labels 12.47

# A weird metric from before the epoch:
something_weird{problem="division by zero"} +Inf -3982045

# A histogram, which has a pretty complex representation in the text format:
# HELP http_request_duration_seconds A histogram of the request duration.
# TYPE http_request_duration_seconds histogram
http_request_duration_seconds_bucket{le="0.05"} 24054
http_request_duration_seconds_bucket{le="0.1"} 33444
http_request_duration_seconds_bucket{le="0.2"} 100392
http_request_duration_seconds_bucket{le="0.5"} 129389
http_request_duration_seconds_bucket{le="1"} 133988
http_request_duration_seconds_bucket{le="+Inf"} 144320
http_request_duration_seconds_sum 53423
http_request_duration_seconds_count 144320

# Finally a summary, which has a complex representation, too:
# HELP rpc_duration_seconds A summary of the RPC duration in seconds.
# TYPE rpc_duration_seconds summary
rpc_duration_seconds{quantile="0.01"} 3102
rpc_duration_seconds{quantile="0.05"} 3272
rpc_duration_seconds{quantile="0.5"} 4773
rpc_duration_seconds{quantile="0.9"} 9001
rpc_duration_seconds{quantile="0.99"} 76656
rpc_duration_seconds_sum 1.7560473e+07
rpc_duration_seconds_count 2693
"#;

/// Two pages are the same, values compared bit for bit (so NaN equals
/// the same NaN).
fn same(a: &Page, b: &Page) -> bool {
    a.families.len() == b.families.len()
        && a.families.iter().zip(&b.families).all(|(x, y)| {
            x.name == y.name
                && x.help == y.help
                && x.kind == y.kind
                && x.samples.len() == y.samples.len()
                && x.samples.iter().zip(&y.samples).all(|(p, q)| {
                    p.name == q.name
                        && p.labels == q.labels
                        && p.value.to_bits() == q.value.to_bits()
                        && p.timestamp_ms == q.timestamp_ms
                })
        })
}

fn kind(text: &str) -> ErrorKind {
    match parse(text) {
        Ok(page) => panic!("accepted a page it must refuse:\n{text}\n{page:?}"),
        Err(e) => e.kind,
    }
}

#[test]
fn the_lessons_histogram_is_one_family_of_five_samples() {
    let page = parse(LESSON).expect("the lesson's page");
    assert_eq!(page.families.len(), 1, "a histogram is one family");
    let f = &page.families[0];
    assert_eq!(f.name, "lab_request_seconds");
    assert_eq!(f.kind, MetricType::Histogram);
    assert_eq!(f.help.as_deref(), Some("Request latency."));
    let names: Vec<_> = f.samples.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "lab_request_seconds_bucket",
            "lab_request_seconds_bucket",
            "lab_request_seconds_bucket",
            "lab_request_seconds_sum",
            "lab_request_seconds_count"
        ]
    );
    assert_eq!(f.samples[2].labels.get("le"), "+Inf");
    assert_eq!(f.samples[2].value, 1000.0);
    assert_eq!(f.samples[3].value, 80.0);
    assert_eq!(f.samples[0].timestamp_ms, None);
}

#[test]
fn the_documentations_example_parses_family_by_family() {
    let page = parse(DOCS).expect("the documentation's example");
    let families: Vec<_> = page
        .families
        .iter()
        .map(|f| (f.name.as_str(), f.kind, f.samples.len()))
        .collect();
    assert_eq!(
        families,
        [
            ("http_requests_total", MetricType::Counter, 2),
            ("msdos_file_access_time_seconds", MetricType::Untyped, 1),
            (
                "metric_without_timestamp_and_labels",
                MetricType::Untyped,
                1
            ),
            ("something_weird", MetricType::Untyped, 1),
            ("http_request_duration_seconds", MetricType::Histogram, 8),
            ("rpc_duration_seconds", MetricType::Summary, 7),
        ]
    );
    let requests = &page.families[0].samples;
    assert_eq!(requests[1].labels.get("code"), "400");
    assert_eq!(
        requests[1].value, 3.0,
        "blanks between tokens are any number"
    );
    assert_eq!(requests[1].timestamp_ms, Some(1_395_066_363_000));
    assert_eq!(page.families[1].samples[0].value, 1.458_255_915e9);
}

#[test]
fn label_values_unescape_backslash_quote_and_line_feed() {
    let page = parse(DOCS).unwrap();
    let s = &page.families[1].samples[0];
    // In the page: C:\\DIR\\FILE.TXT and Cannot find file:\n\"FILE.TXT\".
    assert_eq!(s.labels.get("path"), "C:\\DIR\\FILE.TXT");
    assert_eq!(s.labels.get("error"), "Cannot find file:\n\"FILE.TXT\"");
    // And the writer escapes them again.
    let text = write(&page);
    assert!(
        text.contains(r#"error="Cannot find file:\n\"FILE.TXT\"""#),
        "the writer must escape \\n and \\\" in label values:\n{text}"
    );
    assert!(text.contains(r#"path="C:\\DIR\\FILE.TXT""#));
}

#[test]
fn nan_and_infinities_and_negative_timestamps() {
    let page =
        parse("a NaN\nb +Inf\nc -Inf\nd{problem=\"division by zero\"} +Inf -3982045\ne 1e-3 0\n")
            .unwrap();
    let values: Vec<f64> = page.samples().map(|s| s.value).collect();
    assert_eq!(
        values[0].to_bits(),
        NORMAL_NAN,
        "NaN is stored as Prometheus's NormalNaN, 0x7ff8000000000001 (Go's math.NaN())"
    );
    assert_eq!(values[1], f64::INFINITY);
    assert_eq!(values[2], f64::NEG_INFINITY);
    let d: Vec<_> = page.samples().map(|s| s.timestamp_ms).collect();
    assert_eq!(d, [None, None, None, Some(-3_982_045), Some(0)]);
    assert_eq!(values[4], 0.001);
}

#[test]
fn a_type_line_may_appear_once_and_before_the_samples() {
    assert_eq!(
        kind("# TYPE x counter\n# TYPE x gauge\nx 1\n"),
        ErrorKind::DuplicateType,
        "only one TYPE line may exist for a given metric name"
    );
    assert_eq!(
        kind("# TYPE x counter\nx 1\n# TYPE x counter\n"),
        ErrorKind::DuplicateType
    );
    assert_eq!(
        kind("x 1\n# TYPE x counter\n"),
        ErrorKind::MetadataAfterSamples,
        "the TYPE line must appear before the first sample of its metric"
    );
    assert_eq!(
        kind("# HELP x a\n# HELP x b\nx 1\n"),
        ErrorKind::DuplicateHelp
    );
    assert_eq!(kind("# TYPE x countr\nx 1\n"), ErrorKind::BadType);
    assert_eq!(kind("# TYPE x\nx 1\n"), ErrorKind::BadType);
    assert_eq!(kind("# TYPE x counter gauge\nx 1\n"), ErrorKind::BadType);
    assert_eq!(kind("# TYPE\n"), ErrorKind::MissingMetricName);
    assert_eq!(kind("# HELP\n"), ErrorKind::MissingMetricName);
    // A TYPE for another name opens another family.
    let page = parse("# TYPE x counter\nx 1\n# TYPE y gauge\ny 2\n").unwrap();
    assert_eq!(page.families.len(), 2);
}

#[test]
fn a_family_comes_in_one_group() {
    assert_eq!(
        kind("x{a=\"1\"} 1\ny 2\nx{a=\"2\"} 3\n"),
        ErrorKind::NotGrouped,
        "all lines for a given metric must be provided as one single group"
    );
    assert_eq!(kind("# HELP x h\ny 1\nx 2\n"), ErrorKind::NotGrouped);
}

#[test]
fn a_histogram_needs_its_inf_bucket_equal_to_its_count_and_in_order() {
    let head = "# TYPE h histogram\n";
    assert_eq!(
        kind(&format!(
            "{head}h_bucket{{le=\"1\"}} 3\nh_sum 2\nh_count 3\n"
        )),
        ErrorKind::MissingInfBucket,
        "a histogram must have a bucket with le=\"+Inf\""
    );
    assert_eq!(
        kind(&format!(
            "{head}h_bucket{{le=\"1\"}} 3\nh_bucket{{le=\"+Inf\"}} 4\nh_sum 2\nh_count 5\n"
        )),
        ErrorKind::InfBucketNotCount,
        "the +Inf bucket's value must be identical to x_count"
    );
    assert_eq!(
        kind(&format!(
            "{head}h_bucket{{le=\"2\"}} 3\nh_bucket{{le=\"1\"}} 3\nh_bucket{{le=\"+Inf\"}} 4\n"
        )),
        ErrorKind::BucketsOutOfOrder
    );
    assert_eq!(
        kind(&format!(
            "{head}h_bucket{{le=\"one\"}} 3\nh_bucket{{le=\"+Inf\"}} 4\n"
        )),
        ErrorKind::BadBucketBound
    );
    assert_eq!(
        kind(&format!("{head}h_bucket 3\nh_bucket{{le=\"+Inf\"}} 4\n")),
        ErrorKind::BadBucketBound
    );
    // One bad label set among good ones is enough.
    assert_eq!(
        kind(&format!(
            "{head}h_bucket{{a=\"x\",le=\"+Inf\"}} 4\nh_count{{a=\"x\"}} 4\nh_bucket{{a=\"y\",le=\"1\"}} 1\nh_count{{a=\"y\"}} 1\n"
        )),
        ErrorKind::MissingInfBucket
    );
    // Without a count, the +Inf bucket is enough; two label sets each
    // complete are fine; an untyped x_bucket is not a histogram.
    assert!(parse(&format!("{head}h_bucket{{le=\"+Inf\"}} 4\n")).is_ok());
    assert!(
        parse(&format!(
            "{head}h_bucket{{a=\"x\",le=\"+Inf\"}} 4\nh_count{{a=\"x\"}} 4\nh_bucket{{a=\"y\",le=\"+Inf\"}} 1\nh_count{{a=\"y\"}} 1\n"
        ))
        .is_ok()
    );
    assert!(parse("h_bucket{le=\"1\"} 3\n").is_ok());
}

#[test]
fn every_line_is_a_new_series() {
    assert_eq!(
        kind("x{a=\"1\"} 1\nx{a=\"1\"} 2\n"),
        ErrorKind::DuplicateSeries,
        "each line must have a unique combination of a metric name and labels"
    );
    // Label order does not make a series new.
    assert_eq!(
        kind("x{a=\"1\",b=\"2\"} 1\nx{b=\"2\",a=\"1\"} 2\n"),
        ErrorKind::DuplicateSeries
    );
    assert!(parse("x{a=\"1\"} 1\nx{a=\"2\"} 2\nx 3\n").is_ok());
}

#[test]
fn a_corpus_of_malformed_pages_each_with_its_error_and_line() {
    let corpus: &[(&str, ErrorKind, usize)] = &[
        ("x 1", ErrorKind::MissingFinalNewline, 1),
        ("x 1\ny 2", ErrorKind::MissingFinalNewline, 2),
        ("1x 1\n", ErrorKind::InvalidName, 1),
        ("x-y 1\n", ErrorKind::InvalidName, 1),
        ("{\"x.y\"} 1\n", ErrorKind::InvalidName, 1),
        ("ok 1\nx{1a=\"b\"} 1\n", ErrorKind::InvalidLabelName, 2),
        ("x{a:b=\"c\"} 1\n", ErrorKind::InvalidLabelName, 1),
        ("x{a} 1\n", ErrorKind::InvalidLabelName, 1),
        ("x{a=\"1\",a=\"2\"} 1\n", ErrorKind::DuplicateLabel, 1),
        ("x{a=\"1} 1\n", ErrorKind::Unterminated, 1),
        ("x{a=\"1\" 1\n", ErrorKind::UnexpectedText, 1),
        ("x{a=1} 1\n", ErrorKind::Unterminated, 1),
        ("x{a=\"\\t\"} 1\n", ErrorKind::InvalidEscape, 1),
        ("x{a=\"1\" b=\"2\"} 1\n", ErrorKind::UnexpectedText, 1),
        ("x\n", ErrorKind::BadValue, 1),
        ("x one\n", ErrorKind::BadValue, 1),
        ("x 0x1p-2\n", ErrorKind::BadValue, 1),
        ("x 1 1.5\n", ErrorKind::BadTimestamp, 1),
        ("x 1 99999999999999999999\n", ErrorKind::BadTimestamp, 1),
        ("x 1 2 3\n", ErrorKind::UnexpectedText, 1),
        ("# TYPE 1x counter\n", ErrorKind::InvalidName, 1),
        (
            "\n\n# TYPE x counter\n# TYPE x counter\n",
            ErrorKind::DuplicateType,
            4,
        ),
        ("x 1\n\ny 2\nx 3\n", ErrorKind::NotGrouped, 4),
    ];
    for (page, want, line) in corpus {
        match parse(page) {
            Ok(p) => panic!("accepted {page:?} as {p:?}; expected {want:?}"),
            Err(e) => {
                assert_eq!(e.kind, *want, "the error for {page:?}");
                assert_eq!(e.line, *line, "the line of the error for {page:?}");
            }
        }
    }
}

#[test]
fn comments_blank_lines_and_blanks_are_ignored() {
    let page = parse(
        "# a comment\n\n   # HELP x   The help.\n\t# TYPE x gauge\n  x{a=\"1\",}  \t 2  \n#\n",
    )
    .unwrap();
    assert_eq!(page.families.len(), 1);
    let f = &page.families[0];
    assert_eq!(
        (f.kind, f.help.as_deref()),
        (MetricType::Gauge, Some("The help."))
    );
    assert_eq!(
        f.samples[0].labels.get("a"),
        "1",
        "a trailing comma is allowed"
    );
    assert_eq!(f.samples[0].value, 2.0);
    // An empty page is a page with nothing on it.
    assert!(parse("").unwrap().families.is_empty());
    // HELP unescapes \\ and \n.
    let page = parse("# HELP x a\\\\b\\nc\nx 1\n").unwrap();
    assert_eq!(page.families[0].help.as_deref(), Some("a\\b\nc"));
}

#[test]
fn writing_then_parsing_gives_the_same_page() {
    for text in [LESSON, DOCS, "a NaN\nb -Inf\nc 5e-324\nd -0.0\ne 1e300\n"] {
        let page = parse(text).unwrap();
        let written = write(&page);
        let again = parse(&written).unwrap_or_else(|e| {
            panic!("the writer wrote a page that does not parse ({e}):\n{written}")
        });
        assert!(
            same(&page, &again),
            "the round trip changed:\n{text}\ninto\n{written}"
        );
        // And writing is stable.
        assert_eq!(write(&again), written);
    }
}

#[test]
fn the_writer_writes_the_canonical_form() {
    let page = parse(LESSON).unwrap();
    assert_eq!(
        write(&page),
        "# HELP lab_request_seconds Request latency.
# TYPE lab_request_seconds histogram
lab_request_seconds_bucket{le=\"0.1\"} 900
lab_request_seconds_bucket{le=\"0.25\"} 980
lab_request_seconds_bucket{le=\"+Inf\"} 1000
lab_request_seconds_sum 80
lab_request_seconds_count 1000
"
    );
    let page = parse("x{b=\"2\",a=\"1\"} NaN 17\n# HELP y a\\\\b\ny +Inf\n").unwrap();
    assert_eq!(
        write(&page),
        "x{a=\"1\",b=\"2\"} NaN 17\n# HELP y a\\\\b\ny +Inf\n",
        "labels sorted, NaN and +Inf spelt as the format spells them, the help's backslash escaped"
    );
    assert_eq!(exposition::format_value(0.1), "0.1");
    assert_eq!(exposition::format_value(-2.5e-8), "-0.000000025");
}

#[test]
fn round_trips_of_random_pages() {
    let mut rng = Rng::new(11);
    for _ in 0..300 {
        let mut text = String::new();
        let families = 1 + rng.below(5);
        for f in 0..families {
            let name = format!("m{f}_{}", rng.below(1000));
            if rng.chance(0.5) {
                text.push_str(&format!("# HELP {name} help \\\\ {f}\n"));
            }
            text.push_str(&format!("# TYPE {name} gauge\n"));
            for i in 0..1 + rng.below(4) {
                let value: f64 = match rng.below(6) {
                    0 => f64::NAN,
                    1 => f64::INFINITY,
                    2 => -rng.range(0.0, 1e-6),
                    3 => (rng.below(1_000_000) as f64) * 1e3,
                    _ => rng.range(-1e9, 1e9),
                };
                let escaped = [
                    "plain",
                    "with \\\"quote\\\"",
                    "line\\nfeed",
                    "back\\\\slash",
                ][rng.below(4) as usize];
                text.push_str(&format!(
                    "{name}{{i=\"{i}\",v=\"{escaped}\"}} {}{}\n",
                    exposition::format_value(value),
                    if rng.chance(0.3) {
                        format!(
                            " {}",
                            rng.below(2_000_000_000_000) as i64 - 1_000_000_000_000
                        )
                    } else {
                        String::new()
                    }
                ));
            }
        }
        let page = parse(&text).unwrap_or_else(|e| panic!("{e} in\n{text}"));
        let again = parse(&write(&page)).expect("written pages parse");
        assert!(same(&page, &again), "round trip of\n{text}");
    }
}

#[test]
fn twenty_thousand_damaged_pages_never_panic() {
    // Each is the documentation's example with bytes changed, cut or
    // added; the parser may accept or refuse, but must answer.
    let base = DOCS.as_bytes();
    let alphabet = b"{}\"\\=, \n#+-.eE019azINFaT_\t";
    let mut rng = Rng::new(2026);
    let mut refused = 0;
    for _ in 0..20_000 {
        let mut bytes = base.to_vec();
        for _ in 0..1 + rng.below(4) {
            let at = rng.below(bytes.len() as u64) as usize;
            match rng.below(3) {
                0 => bytes[at] = alphabet[rng.below(alphabet.len() as u64) as usize],
                1 => {
                    bytes.truncate(at);
                }
                _ => bytes.insert(at, alphabet[rng.below(alphabet.len() as u64) as usize]),
            }
            if bytes.is_empty() {
                break;
            }
        }
        let text = String::from_utf8_lossy(&bytes);
        if parse(&text).is_err() {
            refused += 1;
        }
    }
    assert!(
        refused > 5_000,
        "only {refused} of 20 000 damaged pages refused"
    );
}

#[test]
fn equal_bounds_written_differently_are_out_of_order() {
    // 1 and 1.0 are the same bound: the second does not follow the first.
    assert_eq!(
        kind(
            "# TYPE h histogram\nh_bucket{le=\"1\"} 0\nh_bucket{le=\"1.0\"} 0\nh_bucket{le=\"+Inf\"} 0\nh_count 0\n"
        ),
        ErrorKind::BucketsOutOfOrder
    );
}

#[test]
fn help_after_the_samples_is_refused_too() {
    let e = parse("x 1\n# HELP x t\n").unwrap_err();
    assert_eq!((e.kind, e.line), (ErrorKind::MetadataAfterSamples, 2));
}

#[test]
fn a_bare_sample_is_not_part_of_a_histogram() {
    // A histogram's samples are its _bucket, _sum and _count; a bare `h`
    // after them is another family of the same name.
    let e = parse("# TYPE h histogram\nh_bucket{le=\"+Inf\"} 1\nh_count 1\nh 3\n").unwrap_err();
    assert_eq!((e.kind, e.line), (ErrorKind::NotGrouped, 4));
}
