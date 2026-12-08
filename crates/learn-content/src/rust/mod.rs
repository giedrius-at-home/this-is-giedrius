//! Systems programming in Rust: Rust at the level where memory layout is
//! the programmer's to decide, with enough C to read the libraries underneath.

mod atomics;
mod build;
mod c;
mod errors;
mod ffi;
mod futures;
mod lab;
mod layout;
mod ownership;
mod threads;
mod traits;
mod unsafe_rust;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "rust",
        title: "Systems programming in Rust",
        about: "Rust at the level where memory layout is yours to decide, with enough C to read the libraries underneath.",
        hours: 60,
        outcomes: &[
            "Read a borrow-checker error as a statement about memory, and design the ownership of a program before writing it",
            "Say what a value looks like in bytes: size, alignment, padding, where it lives and who frees it",
            "Write unsafe code that keeps its rules, and wrap C in a safe interface",
            "Write correct concurrent code with locks, channels and atomics, and say which memory ordering an operation needs",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Ownership and borrowing as a model of memory",
            "The stack, the heap and what a value looks like in bytes",
            "Traits, generics and what monomorphisation costs",
            "Errors, panics and unwinding",
            "Unsafe Rust and the rules it has to keep",
            "Reading C: pointers, headers, the preprocessor, Makefiles",
            "Calling C from Rust and Rust from C",
            "Threads, mutexes and channels",
            "Atomics and memory ordering",
            "Async: what a future and an executor are",
        ],
        build: (
            "An allocator, a thread pool and a lock-free queue",
            "Three pieces every runtime has, each written, tested under a race detector and measured against the standard one.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (ownership::lessons, ownership::figure),
    (layout::lessons, layout::figure),
    (traits::lessons, traits::figure),
    (errors::lessons, errors::figure),
    (unsafe_rust::lessons, unsafe_rust::figure),
    (c::lessons, c::figure),
    (ffi::lessons, ffi::figure),
    (threads::lessons, threads::figure),
    (atomics::lessons, atomics::figure),
    (futures::lessons, futures::figure),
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
            "The Rust Programming Language",
            "Steve Klabnik, Carol Nichols and the Rust community",
            "https://doc.rust-lang.org/book/",
            "The book. Read chapters 4, 10, 15 and 16 beside the first lessons.",
        ),
        read(
            "The Rustonomicon",
            "The Rust project",
            "https://doc.rust-lang.org/nomicon/",
            "What unsafe Rust must uphold: layout, aliasing, drop, variance. The source for the unsafe lesson and the allocator.",
        ),
        read(
            "Rust Atomics and Locks",
            "Mara Bos",
            "https://marabos.nl/atomics/",
            "Free to read online, and the clearest account of atomics, memory ordering and how locks are built. The source for the last third of the course.",
        ),
        read(
            "Asynchronous Programming in Rust",
            "The Rust project",
            "https://rust-lang.github.io/async-book/",
            "What a future is and how an executor drives it.",
        ),
        read(
            "Learn Rust With Entirely Too Many Linked Lists",
            "Aria Desires",
            "https://rust-unofficial.github.io/too-many-lists/",
            "Ownership, Box, Rc and unsafe, learnt by writing the data structure that needs all of them.",
        ),
        read(
            "Beej's Guide to C Programming",
            "Brian Hall",
            "https://beej.us/guide/bgc/",
            "Enough C to read a header and a library, free and short on ceremony.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
