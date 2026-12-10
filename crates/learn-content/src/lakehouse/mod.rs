//! Lakehouse tables: how Delta and Iceberg make a folder of files behave
//! like a database table.

mod build;
mod concurrency;
mod deletes;
mod designs;
mod files;
mod lab;
mod layout;
mod log;
mod schema;
mod snapshots;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "lakehouse",
        title: "Lakehouse tables",
        about: "How Delta and Iceberg make a folder of files behave like a database table.",
        hours: 30,
        outcomes: &[
            "Say which guarantees a folder of Parquet files lacks, and how a transaction log supplies each",
            "Replay a table's log by hand to the list of files of any version, and predict which of two writers wins",
            "Choose between rewriting files and marking rows for an update, and plan compaction and clustering for a table",
            "Read a Delta log and Iceberg metadata directly, and say where the two designs differ",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "The problem: files are not a table",
            "The transaction log",
            "Optimistic concurrency and conflicts",
            "Snapshots and time travel",
            "Updates and deletes: rewrite the file or mark the row",
            "Compaction, clustering and data skipping",
            "Schema evolution",
            "Delta against Iceberg: the same idea, two designs",
        ],
        build: (
            "A transaction log with time travel",
            "Atomic commits on object storage, optimistic concurrency, snapshots, time travel and compaction.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (files::lessons, files::figure),
    (log::lessons, log::figure),
    (concurrency::lessons, concurrency::figure),
    (snapshots::lessons, snapshots::figure),
    (deletes::lessons, deletes::figure),
    (layout::lessons, layout::figure),
    (schema::lessons, schema::figure),
    (designs::lessons, designs::figure),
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
            "Delta Transaction Log Protocol",
            "The Delta Lake project",
            "https://github.com/delta-io/delta/blob/master/PROTOCOL.md",
            "The specification: every action a commit can hold. The lessons and the build follow it.",
        ),
        read(
            "Delta Lake: High-Performance ACID Table Storage over Cloud Object Stores",
            "Michael Armbrust and others",
            "https://www.vldb.org/pvldb/vol13/p3411-armbrust.pdf",
            "Why the log looks the way it does, with the object-store limits that shaped it.",
        ),
        read(
            "Apache Iceberg table specification",
            "The Apache Iceberg project",
            "https://iceberg.apache.org/spec/",
            "The other design, stated as exactly: snapshots, manifest lists and manifests.",
        ),
        read(
            "Lakehouse: A New Generation of Open Platforms that Unify Data Warehousing and Advanced Analytics",
            "Michael Armbrust and others",
            "https://www.cidrdb.org/cidr2021/papers/cidr2021_paper17.pdf",
            "The argument for the whole idea, and its open problems.",
        ),
        read(
            "Designing Data-Intensive Applications",
            "Martin Kleppmann",
            "https://dataintensive.net/",
            "Chapter 7, on transactions and isolation, for the lesson on concurrency.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
