//! The capstone: one system from stages two to four, designed, built,
//! measured and written up.

mod build;
mod data;
mod design;
mod lab;
mod operations;
mod report;
mod serving;
mod training;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "capstone",
        title: "Capstone",
        about: "One system from stages two to four, built, measured and written up for people who hire.",
        hours: 40,
        outcomes: &[
            "Write a design document with requirements as numbers, a budget for each of them and the alternatives you turned down",
            "Carry one record from an event to a table, a trained model and an answer, and say what each hand-over promises",
            "Plan capacity for a stated load, set an objective, and run a failure drill that spends a known part of its error budget",
            "Write a report whose every claim rests on a measurement a stranger can repeat",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Design: the write-up before the code",
            "The data path",
            "The training path",
            "The serving path",
            "Operations: metrics, alerts, a failure drill",
            "The report: what you measured and what you would change",
        ],
        build: (
            "A data and training platform, end to end",
            "Data lands in a lakehouse table, a job scheduler trains a model on it across machines, a server answers with it, and a dashboard shows it is healthy.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (design::lessons, design::figure),
    (data::lessons, data::figure),
    (training::lessons, training::figure),
    (serving::lessons, serving::figure),
    (operations::lessons, operations::figure),
    (report::lessons, report::figure),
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
            "Site Reliability Engineering",
            "Betsy Beyer, Chris Jones, Jennifer Petoff and Niall Richard Murphy (editors), Google",
            "https://sre.google/sre-book/table-of-contents/",
            "Chapters 3, 4 and 6: risk and error budgets, service level objectives, and what to monitor.",
        ),
        read(
            "The Site Reliability Workbook",
            "Betsy Beyer and others (editors), Google",
            "https://sre.google/workbook/table-of-contents/",
            "Chapters 2 and 5: objectives put into practice, and alerts on the rate at which a budget burns.",
        ),
        read(
            "The Tail at Scale",
            "Jeffrey Dean and Luiz André Barroso",
            "https://research.google/pubs/pub40801/",
            "Why the rare slow answer of one part decides how a system built of many parts feels.",
        ),
        read(
            "Hidden Technical Debt in Machine Learning Systems",
            "D. Sculley and others, Google",
            "https://papers.nips.cc/paper/2015/hash/86df7dcfd896fcaf2674f757a2463eba-Abstract.html",
            "The model is the small box in the middle. What surrounds it is this capstone.",
        ),
        read(
            "Design Docs at Google",
            "Malte Ubl",
            "https://www.industrialempathy.com/posts/design-docs-at-google/",
            "What a design document holds and when it is worth writing one. The form of the first lesson.",
        ),
        read(
            "Designing Data-Intensive Applications",
            "Martin Kleppmann",
            "https://dataintensive.net/",
            "The book behind stage two, to have beside you while you design. This is the page of its first edition; a second, with Chris Riccomini, came out in 2026.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
