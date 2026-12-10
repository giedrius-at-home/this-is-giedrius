//! Networks and interconnects: from an Ethernet frame to RDMA, and why a
//! training cluster's network is not an office network.

mod build;
mod fabrics;
mod frames;
mod kernel;
mod lab;
mod measuring;
mod rdma;
mod tcp;
mod topologies;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "networks",
        title: "Networks and interconnects",
        about: "From an Ethernet frame to RDMA: why a training cluster's network is not an office network.",
        hours: 40,
        outcomes: &[
            "Read a frame byte by byte, and say what each layer's header adds and why",
            "Predict TCP's congestion window after a loss, under Reno and under CUBIC",
            "Say where the kernel spends time on a packet, and what RDMA removes from that path",
            "Size a fat tree or a dragonfly, and read a cluster's description of its network",
            "Measure a link's latency, bandwidth and jitter without fooling yourself",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Frames, packets, segments: the layers with real bytes",
            "TCP: reliability and congestion control",
            "Where the kernel costs time: copies and interrupts",
            "RDMA: bypassing the kernel",
            "InfiniBand and RoCE",
            "Topologies: fat tree, dragonfly, and why",
            "Measuring a network: latency, bandwidth, jitter",
        ],
        build: (
            "A reliable transport over UDP, then RDMA",
            "Your own sequencing, acknowledgement and congestion window, tested against a simulated lossy link; then, optionally on your own Linux laptops, the same transfer with RDMA verbs over software RoCE.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (frames::lessons, frames::figure),
    (tcp::lessons, tcp::figure),
    (kernel::lessons, kernel::figure),
    (rdma::lessons, rdma::figure),
    (fabrics::lessons, fabrics::figure),
    (topologies::lessons, topologies::figure),
    (measuring::lessons, measuring::figure),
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
            "RFC 9293: Transmission Control Protocol (TCP)",
            "Wesley Eddy, editor",
            "https://www.rfc-editor.org/rfc/rfc9293.html",
            "The specification of TCP as it stands: the header, the states, the window and the zero-window probe.",
        ),
        read(
            "RFC 5681: TCP Congestion Control",
            "Mark Allman, Vern Paxson and Ethan Blanton",
            "https://www.rfc-editor.org/rfc/rfc5681.html",
            "Slow start, congestion avoidance, fast retransmit and fast recovery, as the lesson and the build follow them.",
        ),
        read(
            "RFC 9438: CUBIC for Fast and Long-Distance Networks",
            "Lisong Xu and others",
            "https://www.rfc-editor.org/rfc/rfc9438.html",
            "Linux's default congestion control, stated exactly; section 4 is the build's seventh milestone.",
        ),
        read(
            "The macroscopic behavior of the TCP congestion avoidance algorithm",
            "Matthew Mathis, Jeffrey Semke, Jamshid Mahdavi and Teunis Ott",
            "https://doi.org/10.1145/263932.264023",
            "The model of throughput against loss that the build's measures are set beside.",
        ),
        read(
            "Congestion Control for Large-Scale RDMA Deployments",
            "Yibo Zhu and others",
            "https://doi.org/10.1145/2785956.2787484",
            "DCQCN: how RoCE slows a sender down without dropping a packet.",
        ),
        read(
            "RDMA over Commodity Ethernet at Scale",
            "Chuanxiong Guo and others",
            "https://doi.org/10.1145/2934872.2934908",
            "What priority flow control breaks when a whole datacentre runs on it, from those who ran it.",
        ),
        read(
            "A Scalable, Commodity Data Center Network Architecture",
            "Mohammad Al-Fares, Alexander Loukissas and Amin Vahdat",
            "https://doi.org/10.1145/1402946.1402967",
            "The fat tree built from identical switches, with the counts the lesson on topologies sizes.",
        ),
        read(
            "Technology-Driven, Highly-Scalable Dragonfly Topology",
            "John Kim, William J. Dally, Steve Scott and Dennis Abts",
            "https://doi.org/10.1109/ISCA.2008.19",
            "The dragonfly: why few long optical links, and how its groups are sized.",
        ),
        read(
            "LUMI documentation: the network",
            "The LUMI consortium",
            "https://docs.lumi-supercomputer.eu/hardware/network/",
            "A real European machine's network described by its operator: Slingshot in a dragonfly.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
