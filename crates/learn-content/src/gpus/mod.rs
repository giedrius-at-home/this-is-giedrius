//! GPUs: what one is, how a kernel runs on it, and why it is slow.

mod build;
mod hierarchy;
mod kernel;
mod lab;
mod memory;
mod multi;
mod profiling;
mod slow;
mod tensor;
mod transfers;
mod why;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "gpus",
        title: "GPUs",
        about: "What a GPU is, how a kernel runs on one, and how to find out why it is slow.",
        hours: 50,
        outcomes: &[
            "Say why a workload suits a GPU or does not, and map a problem onto threads, blocks and a grid",
            "Choose where data lives on the device and what a transfer from the host costs",
            "Write, launch and check a kernel, read its profile and name why it is slow",
            "Use mixed precision knowing what the hardware does, and split work across the GPUs of one machine",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Why a GPU: throughput against latency",
            "Threads, blocks, grids and the hardware under them",
            "GPU memory: global, shared, registers",
            "Host and device: transfers and pinned memory",
            "Writing and launching a kernel",
            "Coalescing, occupancy and other reasons a kernel is slow",
            "Profiling a GPU program",
            "Mixed precision and tensor cores",
            "More than one GPU in a machine",
        ],
        build: (
            "CUDA kernels, profiled",
            "Vector add to matrix multiply to a convolution: each written as a kernel, profiled, and compared with the library version.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (why::lessons, why::figure),
    (hierarchy::lessons, hierarchy::figure),
    (memory::lessons, memory::figure),
    (transfers::lessons, transfers::figure),
    (kernel::lessons, kernel::figure),
    (slow::lessons, slow::figure),
    (profiling::lessons, profiling::figure),
    (tensor::lessons, tensor::figure),
    (multi::lessons, multi::figure),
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
            "CUDA C++ Programming Guide",
            "NVIDIA",
            "https://docs.nvidia.com/cuda/cuda-c-programming-guide/",
            "The reference for threads, blocks, grids, the memory kinds and how a kernel is launched.",
        ),
        read(
            "CUDA C++ Best Practices Guide",
            "NVIDIA",
            "https://docs.nvidia.com/cuda/cuda-c-best-practices-guide/",
            "Where the time of a GPU program goes, in the order worth checking: transfers, memory access, then instructions.",
        ),
        read(
            "CUDA semantics",
            "The PyTorch documentation",
            "https://docs.pytorch.org/docs/stable/notes/cuda.html",
            "How the same device, memory and asynchronous execution look from PyTorch, where you will meet them first.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
