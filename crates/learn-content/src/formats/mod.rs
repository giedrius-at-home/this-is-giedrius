//! File formats and memory layout: why analytics is columnar, and what
//! Parquet and Arrow put on disk and in memory.

mod arrow;
mod build;
mod compression;
mod encodings;
mod lab;
mod nested;
mod parquet;
mod rows;
mod skipping;
mod storage;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "formats",
        title: "File formats and memory layout",
        about: "Why analytics is columnar, and what Parquet and Arrow put on disk and in memory.",
        hours: 30,
        outcomes: &[
            "Work out how many bytes a query reads from a row file and from a column file, and say which layout a workload wants",
            "Encode and decode a column by hand: dictionary, run-length, bit-packing and delta, and predict the size of each",
            "Read a Parquet file from its footer down to a value, and an Arrow array from its buffers",
            "Write files that engines can skip through: row groups, statistics, sorting and sizes that suit object storage",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Rows against columns: the same table, two layouts",
            "Encodings: dictionary, run-length, bit-packing, delta",
            "Compression: what it costs and what it saves",
            "Parquet from the footer up",
            "Nested data: repetition and definition levels",
            "Statistics, zone maps and skipping data you do not need",
            "Arrow: a layout made for the CPU",
            "Files on object storage: ranges, sizes and small files",
        ],
        build: (
            "A columnar file reader",
            "Write a Parquet reader from the specification: the Thrift footer, pages, dictionary and run-length encodings, Snappy, and a scan that skips row groups by their statistics.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (rows::lessons, rows::figure),
    (encodings::lessons, encodings::figure),
    (compression::lessons, compression::figure),
    (parquet::lessons, parquet::figure),
    (nested::lessons, nested::figure),
    (skipping::lessons, skipping::figure),
    (arrow::lessons, arrow::figure),
    (storage::lessons, storage::figure),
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
            "Apache Parquet: file format",
            "The Apache Parquet project",
            "https://parquet.apache.org/docs/file-format/",
            "The specification the fourth lesson and the build follow. Keep it open while you write the reader.",
        ),
        read(
            "Arrow Columnar Format",
            "The Apache Arrow project",
            "https://arrow.apache.org/docs/format/Columnar.html",
            "Every buffer of every Arrow type, stated exactly. Short enough to read whole.",
        ),
        read(
            "Dremel: Interactive Analysis of Web-Scale Datasets",
            "Sergey Melnik and others",
            "https://research.google/pubs/dremel-interactive-analysis-of-web-scale-datasets-2/",
            "Where repetition and definition levels come from. Read section 4 beside the lesson on nested data.",
        ),
        read(
            "Column-Stores vs. Row-Stores: How Different Are They Really?",
            "Daniel Abadi, Samuel Madden and Nabil Hachem",
            "https://dl.acm.org/doi/10.1145/1376616.1376712",
            "Which of a column store's gains come from the layout and which from the engine built on it.",
        ),
        read(
            "Designing Data-Intensive Applications",
            "Martin Kleppmann",
            "https://dataintensive.net/",
            "Chapters 3 and 4 for this course; the book runs beside the whole stage.",
        ),
        read(
            "Snappy: format description",
            "Google",
            "https://github.com/google/snappy/blob/main/format_description.txt",
            "Two pages that say everything a Snappy block can hold. You write its decoder in the build.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
