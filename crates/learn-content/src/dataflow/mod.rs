//! Distributed dataflow: what Spark does with a job, from stages and tasks
//! to the shuffle, and where the time goes.

mod adaptive;
mod build;
mod dependencies;
mod faults;
mod lab;
mod memory;
mod partitions;
mod python;
mod shuffle;
mod skew;
mod ui;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "dataflow",
        title: "Distributed dataflow",
        about: "What Spark does with your job: stages, tasks, the shuffle, and where the time goes.",
        hours: 45,
        outcomes: &[
            "Predict the stages, tasks and shuffles of a job from its code, before it runs",
            "Work out what a shuffle writes, sends and reads, and size partitions and executors from it",
            "Find skew, spills and slow Python in the Spark UI, and choose the change that removes each",
            "Say what is recomputed when a machine is lost, and what a retry costs",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Partitions, tasks and stages",
            "Narrow and wide dependencies",
            "The shuffle: where the network and the disk enter",
            "Skew, and four ways to deal with it",
            "Memory: execution, storage, spills",
            "Python on the JVM: serialisation, UDFs and Arrow",
            "Fault tolerance by lineage",
            "Adaptive execution",
            "Reading the Spark UI like a profiler",
        ],
        build: (
            "A mini map-reduce with a real shuffle",
            "A driver and workers over the network: partitioning, a sort-based shuffle, retry of a lost task, and a skewed join made to finish.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (partitions::lessons, partitions::figure),
    (dependencies::lessons, dependencies::figure),
    (shuffle::lessons, shuffle::figure),
    (skew::lessons, skew::figure),
    (memory::lessons, memory::figure),
    (python::lessons, python::figure),
    (faults::lessons, faults::figure),
    (adaptive::lessons, adaptive::figure),
    (ui::lessons, ui::figure),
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
            "MapReduce: Simplified Data Processing on Large Clusters",
            "Jeffrey Dean and Sanjay Ghemawat",
            "https://research.google/pubs/mapreduce-simplified-data-processing-on-large-clusters/",
            "The paper the build follows: the shuffle, the retries and the stragglers are all in it.",
        ),
        read(
            "Resilient Distributed Datasets",
            "Matei Zaharia and others",
            "https://www.usenix.org/conference/nsdi12/technical-sessions/presentation/zaharia",
            "Spark's founding idea: recover by recomputing from lineage, not by copying data.",
        ),
        read(
            "Tuning Spark",
            "The Apache Spark project",
            "https://spark.apache.org/docs/latest/tuning.html",
            "Memory, serialisation and parallelism from the people who wrote them.",
        ),
        read(
            "Spark SQL performance tuning",
            "The Apache Spark project",
            "https://spark.apache.org/docs/latest/sql-performance-tuning.html",
            "Adaptive execution, join hints and the settings named in the lessons, with their defaults.",
        ),
        read(
            "Scalability! But at what COST?",
            "Frank McSherry, Michael Isard and Derek Murray",
            "https://www.usenix.org/conference/hotos15/workshop-program/presentation/mcsherry",
            "A laptop against clusters. Read it before you believe a scaling graph.",
        ),
        read(
            "Designing Data-Intensive Applications",
            "Martin Kleppmann",
            "https://dataintensive.net/",
            "Chapter 10, on batch processing, is this course in prose.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
