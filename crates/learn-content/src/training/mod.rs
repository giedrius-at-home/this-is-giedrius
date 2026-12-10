//! Distributed training: one model on many GPUs.

mod allreduce;
mod averaging;
mod build;
mod checkpoints;
mod lab;
mod loading;
mod precision;
mod splits;
mod step;
mod wall;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "training",
        title: "Distributed training",
        about: "Training one model on many GPUs: what is split, what is synchronised, and what limits the speed-up.",
        hours: 50,
        outcomes: &[
            "Break a training step into data loading, forward, backward, optimiser and synchronisation, and say which one bounds it",
            "Average gradients across workers yourself, and say what an all-reduce costs on a ring, a tree and a real network",
            "Say what DDP, FSDP and DeepSpeed's ZeRO each split, and choose between them from a model's memory",
            "Make a run survive preemption, and read a scaling curve to the wall that stops it",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Where the time goes in a training step",
            "Data loading as the usual bottleneck",
            "Data parallelism: averaging gradients",
            "All-reduce and the network under it",
            "DDP, FSDP and DeepSpeed: what each splits",
            "Checkpoints, restarts and preemption",
            "Mixed precision and gradient accumulation",
            "Reading a scaling curve and finding the wall",
        ],
        build: (
            "Data-parallel training, by hand and then with DDP",
            "Gradient averaging written yourself over sockets, then the same model with PyTorch DDP, with a scaling curve and a profile.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (step::lessons, step::figure),
    (loading::lessons, loading::figure),
    (averaging::lessons, averaging::figure),
    (allreduce::lessons, allreduce::figure),
    (splits::lessons, splits::figure),
    (checkpoints::lessons, checkpoints::figure),
    (precision::lessons, precision::figure),
    (wall::lessons, wall::figure),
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
            "PyTorch Distributed: Experiences on Accelerating Data Parallel Training",
            "Shen Li and others (VLDB 2020)",
            "https://arxiv.org/abs/2006.15704",
            "How DistributedDataParallel is built: gradient buckets, the all-reduce overlapped with the backward pass, and its measured scaling.",
        ),
        read(
            "Distributed Data Parallel (design note)",
            "The PyTorch documentation",
            "https://docs.pytorch.org/docs/stable/notes/ddp.html",
            "The same design in a page, next to the code you will run in the lab.",
        ),
        read(
            "ZeRO: Memory Optimizations Toward Training Trillion Parameter Models",
            "Samyam Rajbhandari and others (SC 2020)",
            "https://arxiv.org/abs/1910.02054",
            "What can be split besides the data: optimiser state, gradients and parameters, with the memory arithmetic of lesson 5.",
        ),
        read(
            "Bringing HPC Techniques to Deep Learning",
            "Andrew Gibiansky",
            "https://andrew.gibiansky.com/blog/machine-learning/baidu-allreduce/",
            "The ring all-reduce, drawn step by step, by the person who brought it to deep learning.",
        ),
        read(
            "Accurate, Large Minibatch SGD: Training ImageNet in 1 Hour",
            "Priya Goyal and others",
            "https://arxiv.org/abs/1706.02677",
            "What changes in the optimisation when the batch grows with the workers: the linear scaling rule and warm-up.",
        ),
        read(
            "Mixed Precision Training",
            "Paulius Micikevicius and others (ICLR 2018)",
            "https://arxiv.org/abs/1710.03740",
            "Half-precision arithmetic with a full-precision copy of the weights and loss scaling: lesson 7's source.",
        ),
        read(
            "The LUMI documentation: PyTorch on LUMI",
            "The LUMI User Support Team",
            "https://docs.lumi-supercomputer.eu/software/packages/pytorch/",
            "How a European system expects a distributed PyTorch job to be launched, with containers and Slurm.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
