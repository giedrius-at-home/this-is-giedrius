//! Streaming and logs: the log as the core of a data system, and computing
//! on data that never ends.

mod backpressure;
mod build;
mod cdc;
mod exactly;
mod groups;
mod lab;
mod log;
mod replication;
mod state;
mod time;
mod windows;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "streaming",
        title: "Streaming and logs",
        about: "The log as the core of a data system, and computing on data that never ends.",
        hours: 40,
        outcomes: &[
            "Say what a log guarantees, and work out its throughput, retention and lag from its settings",
            "Decide what an acknowledged write means for given replication settings, and what is lost in each failure",
            "Compute a windowed result with event time, watermarks and late data, by hand and then in code",
            "Say what exactly-once covers and what it does not, and what it costs in latency and state",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "The log: append-only, ordered, replayable",
            "Partitions, offsets and consumer groups",
            "Replication and what an acknowledged write means",
            "Event time, processing time and watermarks",
            "Windows, late data and state",
            "State, checkpoints and recovery",
            "Exactly once: what it means and what it costs",
            "Backpressure",
            "Change data capture: a database as a stream",
        ],
        build: (
            "A log like Kafka's, and a stream processor on it",
            "An append-only partitioned log with offsets and consumer groups, then windows and watermarks on top.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (log::lessons, log::figure),
    (groups::lessons, groups::figure),
    (replication::lessons, replication::figure),
    (time::lessons, time::figure),
    (windows::lessons, windows::figure),
    (state::lessons, state::figure),
    (exactly::lessons, exactly::figure),
    (backpressure::lessons, backpressure::figure),
    (cdc::lessons, cdc::figure),
    (lab::lessons, lab::figure),
];

type Part = (
    fn() -> Vec<Lesson>,
    fn(&FigureSpec) -> Option<Box<dyn Figure>>,
);

fn lessons() -> Vec<Lesson> {
    PARTS.iter().flat_map(|(lessons, _)| lessons()).collect()
}

fn reading() -> Vec<Reading> {
    let read = |title: &str, by: &str, url: &str, why: &str| Reading {
        title: title.to_owned(),
        by: by.to_owned(),
        url: url.to_owned(),
        why: why.to_owned(),
    };
    vec![
        read(
            "The Log: What every software engineer should know about real-time data's unifying abstraction",
            "Jay Kreps",
            "https://web.archive.org/web/20250105192530/https://engineering.linkedin.com/distributed-systems/log-what-every-software-engineer-should-know-about-real-time-datas-unifying",
            "The essay the first lesson stands on. Long, and worth all of it.",
        ),
        read(
            "Apache Kafka documentation",
            "The Apache Kafka project",
            "https://kafka.apache.org/documentation/",
            "The design section explains the log, replication and the consumer protocol; the configuration tables give every default the lessons quote.",
        ),
        read(
            "The Dataflow Model",
            "Tyler Akidau and others",
            "https://www.vldb.org/pvldb/vol8/p1792-Akidau.pdf",
            "Event time, windows, triggers and watermarks, set out as one model.",
        ),
        read(
            "Streaming 101",
            "Tyler Akidau",
            "https://www.oreilly.com/radar/the-world-beyond-batch-streaming-101/",
            "The same ideas as the paper, in an article with pictures.",
        ),
        read(
            "Lightweight Asynchronous Snapshots for Distributed Dataflows",
            "Paris Carbone and others",
            "https://arxiv.org/abs/1506.08603",
            "How Flink checkpoints a running job without stopping it: the barriers of the lesson on state.",
        ),
        read(
            "Designing Data-Intensive Applications",
            "Martin Kleppmann",
            "https://dataintensive.net/",
            "Chapter 11, on stream processing, and chapter 5 on replication.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
