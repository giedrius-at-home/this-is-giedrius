//! Storage systems: disks, filesystems and the parallel filesystems that
//! feed a cluster.

mod benchmark;
mod build;
mod bursts;
mod device;
mod lab;
mod localfs;
mod objects;
mod parallel;
mod raid;
mod striping;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "storage",
        title: "Storage systems",
        about: "Disks, filesystems and the parallel filesystems that feed a cluster.",
        hours: 35,
        outcomes: &[
            "Predict what a device and a journal do with a write, and when it is safe on disk",
            "Say what an array or an erasure code survives, and what a rebuild costs",
            "Predict how a parallel filesystem and an object store spread a file, and where a workload's bottleneck is",
            "Size a checkpoint interval and a burst buffer for a training job",
            "Benchmark storage honestly, and say what a published number does not tell you",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Disks and flash: what the device does",
            "A filesystem on one machine",
            "RAID and erasure coding",
            "Parallel filesystems: metadata and data apart",
            "Striping and I/O patterns",
            "Object storage",
            "Checkpoints and burst buffers",
            "Benchmarking storage without lying",
        ],
        build: (
            "A parallel filesystem of your own, then a real one",
            "Your own metadata server and striped, erasure-coded storage servers, tested over a simulated network with a benchmark that finds their limits; then, optionally on your own laptops, BeeGFS deployed and measured with IOR and mdtest.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (device::lessons, device::figure),
    (localfs::lessons, localfs::figure),
    (raid::lessons, raid::figure),
    (parallel::lessons, parallel::figure),
    (striping::lessons, striping::figure),
    (objects::lessons, objects::figure),
    (bursts::lessons, bursts::figure),
    (benchmark::lessons, benchmark::figure),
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
            "A Case for Redundant Arrays of Inexpensive Disks (RAID)",
            "David Patterson, Garth Gibson and Randy Katz",
            "https://doi.org/10.1145/50202.50214",
            "Where the RAID levels come from, and the reliability arithmetic behind them.",
        ),
        read(
            "A Tutorial on Reed-Solomon Coding for Fault-Tolerance in RAID-like Systems",
            "James Plank",
            "https://web.eecs.utk.edu/~jplank/plank/papers/SPE-9-97.html",
            "Erasure coding worked by hand; read it only together with the correction below.",
        ),
        read(
            "Note: Correction to the 1997 Tutorial on Reed-Solomon Coding",
            "James Plank and Ying Ding",
            "https://web.eecs.utk.edu/~jplank/plank/papers/CS-03-504.html",
            "The tutorial's dispersal matrix lacks the property it claims: this is the fix.",
        ),
        read(
            "All File Systems Are Not Created Equal: On the Complexity of Crafting Crash-Consistent Applications",
            "Thanumalayan Sankaranarayana Pillai and others",
            "https://www.usenix.org/conference/osdi14/technical-sessions/presentation/pillai",
            "What a filesystem really promises after a crash, and how applications get it wrong.",
        ),
        read(
            "Can Applications Recover from fsync Failures?",
            "Anthony Rebello and others",
            "https://www.usenix.org/conference/atc20/presentation/rebello",
            "What happens to your data when fsync reports an error.",
        ),
        read(
            "Ceph: A Scalable, High-Performance Distributed File System",
            "Sage Weil and others",
            "https://www.usenix.org/legacy/event/osdi06/tech/weil.html",
            "Metadata apart from data, and placement computed instead of looked up.",
        ),
        read(
            "A first order approximation to the optimum checkpoint interval",
            "John Young",
            "https://doi.org/10.1145/361147.361115",
            "The one formula behind every checkpoint interval in the lesson on checkpoints.",
        ),
        read(
            "On the Role of Burst Buffers in Leadership-class Storage Systems",
            "Ning Liu and others",
            "https://doi.org/10.1109/MSST.2012.6232369",
            "Why a fast tier in front of the parallel filesystem absorbs a checkpoint.",
        ),
        read(
            "IO500 submission rules",
            "The IO500 Foundation",
            "https://io500.org/rules/submission",
            "What a storage benchmark must do before its number counts.",
        ),
        read(
            "LUMI documentation: storage",
            "The LUMI consortium",
            "https://docs.lumi-supercomputer.eu/storage/",
            "A European machine's Lustre, flash and object tiers, described by its operator.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
