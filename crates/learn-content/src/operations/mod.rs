//! Operating a cluster: bringing machines from bare metal to a working
//! cluster, and knowing when one is unwell.

mod build;
mod capacity;
mod config;
mod failure;
mod gpuhealth;
mod lab;
mod metrics;
mod netboot;
mod security;
mod upgrades;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "operations",
        title: "Operating a cluster",
        about: "Bringing machines from bare metal to a working cluster, and knowing when one is unwell.",
        hours: 45,
        outcomes: &[
            "Say what happens between power-on and a running kernel, and keep a fleet identical with code",
            "Write an alert that pages only when it should, and decide what to do with a node from a GPU error",
            "Compute how often a job on N nodes meets a failure, and plan a rolling upgrade inside the version rules",
            "Find the holes in a shared login node, and read a cluster's accounting",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Booting over the network",
            "Images and configuration as code",
            "Metrics, logs and alerts",
            "GPU health: errors, temperatures, throttling",
            "Failure: what breaks, how often, how to tell",
            "Upgrades without stopping the cluster",
            "Security on a shared machine",
            "Capacity, accounting and users",
        ],
        build: (
            "Provision, monitor, break, repair",
            "Your own monitoring system, with a compressed time-series store, PromQL's rate and quantiles and Alertmanager's grouping, that must find faults injected into a simulated cluster from its signals alone; then, on your own laptops, network boot, Ansible and a real Prometheus.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (netboot::lessons, netboot::figure),
    (config::lessons, config::figure),
    (metrics::lessons, metrics::figure),
    (gpuhealth::lessons, gpuhealth::figure),
    (failure::lessons, failure::figure),
    (upgrades::lessons, upgrades::figure),
    (security::lessons, security::figure),
    (capacity::lessons, capacity::figure),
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
            "Site Reliability Engineering: Monitoring Distributed Systems",
            "Google",
            "https://sre.google/sre-book/monitoring-distributed-systems/",
            "The four golden signals, and what makes a page worth waking someone for.",
        ),
        read(
            "The Site Reliability Workbook: Alerting on SLOs",
            "Google",
            "https://sre.google/workbook/alerting-on-slos/",
            "Burn rates and multiwindow alerts, the rules the lesson on alerts follows.",
        ),
        read(
            "Gorilla: A Fast, Scalable, In-Memory Time Series Database",
            "Tuomas Pelkonen and others",
            "https://www.vldb.org/pvldb/vol8/p1816-teller.pdf",
            "The compression that Prometheus's chunks and the build's store follow.",
        ),
        read(
            "Prometheus documentation",
            "The Prometheus project",
            "https://prometheus.io/docs/",
            "The data model, PromQL, alerting rules and Alertmanager, at the release the lessons pin.",
        ),
        read(
            "Xid Errors",
            "NVIDIA",
            "https://docs.nvidia.com/deploy/xid-errors/",
            "What each GPU error means and what to do about it, from the vendor.",
        ),
        read(
            "A large-scale study of failures in high-performance computing systems",
            "Bianca Schroeder and Garth Gibson",
            "https://doi.org/10.1109/DSN.2006.5",
            "How often real clusters fail, and why the times between failures are not exponential.",
        ),
        read(
            "The Llama 3 Herd of Models",
            "The Llama team at Meta",
            "https://arxiv.org/abs/2407.21783",
            "What interrupted a training run on 16 384 GPUs, cause by cause.",
        ),
        read(
            "Upgrade Guide",
            "SchedMD",
            "https://slurm.schedmd.com/upgrades.html",
            "The order and the version rules for upgrading Slurm under running jobs.",
        ),
        read(
            "Version Skew Policy",
            "The Kubernetes project",
            "https://kubernetes.io/releases/version-skew-policy/",
            "Which versions of Kubernetes' parts may run together during an upgrade.",
        ),
        read(
            "Warewulf documentation",
            "The Warewulf project",
            "https://warewulf.org/docs/v4.7.x/",
            "How a real site network-boots and provisions its nodes from one image.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
