//! Performance engineering: measure first, then make a program fast for a
//! reason that can be named.

mod bandwidth;
mod build;
mod lab;
mod layout;
mod loops;
mod measuring;
mod precision;
mod profiling;
mod roofline;
mod scaling;
mod sharing;
mod simd;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "performance",
        title: "Performance engineering",
        about: "Measure first, then make a program fast for a reason you can name.",
        hours: 50,
        outcomes: &[
            "Measure a program so that the number means something, and say how sure you are of it",
            "Find where the time goes with perf, hardware counters and a flame graph",
            "Say whether a loop is bound by computing or by memory, and what its ceiling on a given machine is",
            "Make a loop nest many times faster in steps (layout, loop order, blocking, SIMD, threads), each step predicted and then measured",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Measuring without fooling yourself",
            "perf, counters and flame graphs",
            "Cache-friendly data layouts",
            "Loop order, blocking and tiling",
            "Vectorisation: what the compiler does and what stops it",
            "The roofline model: compute bound or memory bound",
            "Memory bandwidth and why more cores stop helping",
            "False sharing and other parallel surprises",
            "Floating-point error and when it grows",
            "Amdahl's and Gustafson's laws, with the algebra",
        ],
        build: (
            "Matrix multiply, from naive to near BLAS",
            "One loop nest made faster in steps (loop order, blocking, SIMD, threads), every step measured and explained.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (measuring::lessons, measuring::figure),
    (profiling::lessons, profiling::figure),
    (layout::lessons, layout::figure),
    (loops::lessons, loops::figure),
    (simd::lessons, simd::figure),
    (roofline::lessons, roofline::figure),
    (bandwidth::lessons, bandwidth::figure),
    (sharing::lessons, sharing::figure),
    (precision::lessons, precision::figure),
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
            "Algorithms for Modern Hardware",
            "Sergey Slotin",
            "https://en.algorithmica.org/hpc/",
            "A free book on exactly this course: caches, SIMD, and worked case studies down to the instructions.",
        ),
        read(
            "The Rust Performance Book",
            "Nicholas Nethercote",
            "https://nnethercote.github.io/perf-book/",
            "Profilers, benchmarking and the idioms that make Rust fast, by a compiler engineer.",
        ),
        read(
            "Flame Graphs",
            "Brendan Gregg",
            "https://www.brendangregg.com/flamegraphs.html",
            "Where flame graphs come from and how to read each kind.",
        ),
        read(
            "Linux Performance",
            "Brendan Gregg",
            "https://www.brendangregg.com/linuxperf.html",
            "The map of Linux tools for looking at a running system, with what each one measures.",
        ),
        read(
            "Anatomy of High-Performance Matrix Multiplication",
            "Kazushige Goto and Robert van de Geijn",
            "https://www.cs.utexas.edu/~flame/pubs/GotoTOMS_revision.pdf",
            "The paper behind every fast BLAS: why the loops are blocked the way they are. Read it when the build reaches blocking.",
        ),
        read(
            "Performance Engineering of Software Systems (6.172)",
            "MIT OpenCourseWare",
            "https://ocw.mit.edu/courses/6-172-performance-engineering-of-software-systems-fall-2018/",
            "Lectures that start from the same matrix multiplication as the build.",
        ),
        read(
            "Software optimization resources",
            "Agner Fog",
            "https://www.agner.org/optimize/",
            "The manuals and instruction tables people cite when they say what an instruction costs.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
