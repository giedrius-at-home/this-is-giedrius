//! Inference serving: one model, many users at once.

mod autoscaling;
mod batching;
mod build;
mod kvcache;
mod lab;
mod latency;
mod loadtest;
mod quantisation;
mod queues;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "serving",
        title: "Inference serving",
        about: "Serving a model to many users at once, as the systems that run large language models do.",
        hours: 35,
        outcomes: &[
            "Read a latency histogram, say what a p99 promises, and size a batch and a queue for a latency target",
            "Compute the memory a key-value cache takes for a model and a context, and what quantising the model buys and costs",
            "Design admission, deadlines and backpressure so that overload sheds work and does not pile it up",
            "Set an autoscaler that does not oscillate, and run a load test whose percentiles do not lie",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Latency, throughput and the percentiles that matter",
            "Batching: static, dynamic, continuous",
            "The key-value cache in text generation",
            "Quantisation and what it costs in quality",
            "Queues, admission and backpressure",
            "Autoscaling and cold starts",
            "Load testing and capacity planning",
        ],
        build: (
            "A batching inference server",
            "Dynamic batching, a queue with deadlines, a key-value cache for generation, and a load test with latency percentiles.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (latency::lessons, latency::figure),
    (batching::lessons, batching::figure),
    (kvcache::lessons, kvcache::figure),
    (quantisation::lessons, quantisation::figure),
    (queues::lessons, queues::figure),
    (autoscaling::lessons, autoscaling::figure),
    (loadtest::lessons, loadtest::figure),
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
            "The Tail at Scale",
            "Jeffrey Dean and Luiz André Barroso",
            "https://cacm.acm.org/research/the-tail-at-scale/",
            "Why the slowest percent of requests decides how a large service feels: the argument of the first lesson.",
        ),
        read(
            "Efficient Memory Management for Large Language Model Serving with PagedAttention",
            "Woosuk Kwon and others (the vLLM paper, SOSP 2023)",
            "https://arxiv.org/abs/2309.06180",
            "The key-value cache managed in blocks, as an operating system manages pages.",
        ),
        read(
            "Orca: A Distributed Serving System for Transformer-Based Generative Models",
            "Gyeong-In Yu and others (OSDI 2022)",
            "https://www.usenix.org/conference/osdi22/presentation/yu",
            "Continuous batching, under the name iteration-level scheduling.",
        ),
        read(
            "Clipper: A Low-Latency Online Prediction Serving System",
            "Daniel Crankshaw and others (NSDI 2017)",
            "https://www.usenix.org/conference/nsdi17/technical-sessions/presentation/crankshaw",
            "Dynamic batching against a latency objective, before language models.",
        ),
        read(
            "How NOT to Measure Latency",
            "Gil Tene",
            "https://www.infoq.com/presentations/latency-response-time/",
            "Coordinated omission, by the person who named it. Watch it before the lab's load test.",
        ),
        read(
            "The vLLM documentation",
            "The vLLM project",
            "https://docs.vllm.ai/",
            "A serving engine you can run on a laptop with a GPU: its engine arguments and metrics are what lessons 2, 3 and 6 quote.",
        ),
        read(
            "Metastable Failures in Distributed Systems",
            "Nathan Bronson and others (HotOS 2021)",
            "https://sigops.org/s/conferences/hotos/2021/papers/hotos21-s11-bronson.pdf",
            "Why a service can stay down after the overload that pushed it over has gone.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
