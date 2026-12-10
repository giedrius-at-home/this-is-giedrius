//! Query execution: what happens between a SQL string and an answer.

mod aggregation;
mod build;
mod estimates;
mod execution;
mod explain;
mod joins;
mod lab;
mod optimiser;
mod parallel;
mod plans;
mod sorting;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "query",
        title: "Query execution",
        about: "What happens between a SQL string and an answer.",
        hours: 45,
        outcomes: &[
            "Turn a SQL query into a plan of operators, and rewrite the plan as an optimiser would",
            "Say what an engine does for each row or batch, and why vectorised execution is faster than one row at a time",
            "Choose a join and an aggregation for given sizes and memory, and predict when each spills to disk",
            "Read EXPLAIN from a real engine, find the estimate that went wrong, and fix the query or the statistics",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "From SQL to a logical plan",
            "The optimiser: pushdown, pruning, join order",
            "Volcano against vectorised execution",
            "Hash joins, sort-merge joins and when each wins",
            "Aggregation and hash tables that fit the cache",
            "Sorting more than fits in memory",
            "Parallel execution: morsels, pipelines and exchanges",
            "Cost models and why estimates go wrong",
            "Reading a query plan from a real engine",
        ],
        build: (
            "A small vectorised query engine",
            "Scan, filter, project, hash join and aggregate over column batches in Arrow's layout, checked against a slow engine that is plainly right, and timed against DuckDB.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (plans::lessons, plans::figure),
    (optimiser::lessons, optimiser::figure),
    (execution::lessons, execution::figure),
    (joins::lessons, joins::figure),
    (aggregation::lessons, aggregation::figure),
    (sorting::lessons, sorting::figure),
    (parallel::lessons, parallel::figure),
    (estimates::lessons, estimates::figure),
    (explain::lessons, explain::figure),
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
            "Database Systems (15-445/645)",
            "Andy Pavlo, Carnegie Mellon University",
            "https://15445.courses.cs.cmu.edu/",
            "The lectures on query execution, joins, sorting and optimisation cover this course at full length.",
        ),
        read(
            "MonetDB/X100: Hyper-Pipelining Query Execution",
            "Peter Boncz, Marcin Zukowski and Niels Nes (CWI, Amsterdam)",
            "https://www.cidrdb.org/cidr2005/papers/P19.pdf",
            "The paper that made vectorised execution the norm. Its measurements are the argument of the third lesson.",
        ),
        read(
            "Morsel-Driven Parallelism",
            "Viktor Leis and others (TU München)",
            "https://db.in.tum.de/~leis/papers/morsels.pdf",
            "How a modern engine uses every core without a plan that is parallel on paper.",
        ),
        read(
            "How Good Are Query Optimizers, Really?",
            "Viktor Leis and others",
            "https://www.vldb.org/pvldb/vol9/p204-leis.pdf",
            "Cardinality estimates measured against the truth, and what the errors do to plans.",
        ),
        read(
            "Architecture of a Database System",
            "Joseph Hellerstein, Michael Stonebraker and James Hamilton",
            "https://dsf.berkeley.edu/papers/fntdb07-architecture.pdf",
            "The whole of a classical engine in one long paper; sections 4 and 5 for this course.",
        ),
        read(
            "DuckDB documentation",
            "The DuckDB project",
            "https://duckdb.org/docs/",
            "An engine you can run on a laptop and ask for its plans. EXPLAIN ANALYZE and the profiling pages are what the lab uses.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
