//! Parallel programming: shared memory and message passing.

mod build;
mod collectives;
mod dataparallel;
mod deadlock;
mod halo;
mod lab;
mod messages;
mod races;
mod scaling;
mod stealing;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "parallel",
        title: "Parallel programming",
        about: "Shared memory and message passing: the two ways programs run on many cores and many machines.",
        hours: 50,
        outcomes: &[
            "Find a data race and remove it, and say why it showed on the cluster and not on your laptop",
            "Make a loop parallel with threads, Rayon or OpenMP, and say what the work-stealing pool underneath does with it",
            "Write a message-passing program over ranks that cannot deadlock, and cut a grid into pieces that exchange halos",
            "Measure strong and weak scaling so that a reviewer believes the curve, and name what bends it",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Races, and why they are hard to see",
            "Data parallelism with Rayon and OpenMP",
            "Work stealing",
            "Message passing: ranks, sends, receives",
            "Collectives: broadcast, reduce, scatter, gather",
            "Domain decomposition and halo exchange",
            "Deadlock and how to design it out",
            "Strong and weak scaling, measured honestly",
        ],
        build: (
            "A heat solver with a scaling study",
            "A stencil code on threads, then across processes that share nothing and exchange halos over a message layer you write, as an MPI code does, with strong- and weak-scaling curves you measured.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (races::lessons, races::figure),
    (dataparallel::lessons, dataparallel::figure),
    (stealing::lessons, stealing::figure),
    (messages::lessons, messages::figure),
    (collectives::lessons, collectives::figure),
    (halo::lessons, halo::figure),
    (deadlock::lessons, deadlock::figure),
    (scaling::lessons, scaling::figure),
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
            "Introduction to High Performance Computing for Scientists and Engineers",
            "Georg Hager and Gerhard Wellein (Erlangen)",
            "https://www.routledge.com/Introduction-to-High-Performance-Computing-for-Scientists-and-Engineers/Hager-Wellein/p/book/9781439811924",
            "The textbook closest to this course: shared memory, message passing and how to read a scaling curve, by two people who run a computing centre.",
        ),
        read(
            "MPI: A Message-Passing Interface Standard",
            "The MPI Forum",
            "https://www.mpi-forum.org/docs/",
            "The standard itself. The chapters on point-to-point communication and on collectives are what lessons 4 and 5 quote.",
        ),
        read(
            "The Rayon documentation and design notes",
            "The Rayon project",
            "https://docs.rs/rayon/",
            "Parallel iterators, join and scope; the README files in the source of rayon-core say how the pool steals and sleeps.",
        ),
        read(
            "Scheduling Multithreaded Computations by Work Stealing",
            "Robert Blumofe and Charles Leiserson",
            "https://dl.acm.org/doi/10.1145/324133.324234",
            "The proof that stealing takes work over workers plus the critical path: the bound of lesson 3.",
        ),
        read(
            "Dynamic Circular Work-Stealing Deque",
            "David Chase and Yossi Lev",
            "https://dl.acm.org/doi/10.1145/1073970.1073974",
            "The deque under most work-stealing pools.",
        ),
        read(
            "Scientific Benchmarking of Parallel Computing Systems",
            "Torsten Hoefler and Roberto Belli (ETH Zürich)",
            "https://htor.inf.ethz.ch/publications/img/hoefler-scientific-benchmarking.pdf",
            "Twelve rules for reporting a measurement on a parallel machine. Read it before the build's scaling study.",
        ),
        read(
            "Twelve Ways to Fool the Masses When Giving Performance Results on Parallel Computers",
            "David Bailey",
            "https://www.davidhbailey.com/dhbpapers/twelve-ways.pdf",
            "Two pages from 1991 that are still the list of what not to do with a scaling plot.",
        ),
        read(
            "Snellius, the Dutch national supercomputer",
            "SURF",
            "https://www.surf.nl/en/services/snellius-the-national-supercomputer",
            "The machine a Dutch researcher would run this course's programs on, with its node types.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
