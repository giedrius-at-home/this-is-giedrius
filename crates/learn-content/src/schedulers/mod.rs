//! Schedulers: how a cluster decides who runs where, first as a user and
//! then as the one who runs it.

mod apptainer;
mod backfill;
mod batch;
mod build;
mod daemons;
mod gpus;
mod jobs;
mod kubernetes;
mod lab;
mod resources;
mod stacks;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "schedulers",
        title: "Schedulers: Slurm and Kubernetes",
        about: "How a cluster decides who runs where, first as a user and then as the one who runs it.",
        hours: 45,
        outcomes: &[
            "Write a batch script that asks for exactly what a job needs, and say why a job has not started",
            "Compute a job's priority, and say whether backfill will start it",
            "Read a cgroup's limits and say why a job was killed, and follow a job through Slurm's daemons",
            "Explain what Kubernetes' scheduler and controllers do, and how GPUs and batch quotas are added to it",
            "Build a software stack and a container that run on a site you do not own",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "A job, a queue, a partition",
            "Priority, fair share and backfill",
            "Resources: cores, memory, GPUs, cgroups",
            "Slurm from the inside: daemons and their state",
            "Kubernetes: pods, the scheduler, the control loop",
            "GPUs in Kubernetes",
            "Batch on Kubernetes: Kueue and Volcano",
            "Software stacks: modules, Spack, EasyBuild",
            "Containers on a cluster: Apptainer",
        ],
        build: (
            "A cluster on your own laptops, and a backfill simulator",
            "Your own scheduler simulator with priority, fair share and backfill, graded by tests; and, in the lab on your own laptops, Slurm across real machines with accounting and GPU scheduling to compare its decisions with.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (jobs::lessons, jobs::figure),
    (backfill::lessons, backfill::figure),
    (resources::lessons, resources::figure),
    (daemons::lessons, daemons::figure),
    (kubernetes::lessons, kubernetes::figure),
    (gpus::lessons, gpus::figure),
    (batch::lessons, batch::figure),
    (stacks::lessons, stacks::figure),
    (apptainer::lessons, apptainer::figure),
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
            "Slurm documentation",
            "SchedMD",
            "https://slurm.schedmd.com/",
            "The reference for every command, setting and default the lessons use, at the release they pin.",
        ),
        read(
            "Slurm scheduling configuration guide",
            "SchedMD",
            "https://slurm.schedmd.com/sched_config.html",
            "How the main and the backfill schedulers work and the parameters that steer them.",
        ),
        read(
            "Multifactor priority plugin",
            "SchedMD",
            "https://slurm.schedmd.com/priority_multifactor.html",
            "The factors and weights of a job's priority, with fair share and its decay.",
        ),
        read(
            "Utilization, predictability, workloads, and user runtime estimates in scheduling the IBM SP2 with backfilling",
            "Ahuva Mu'alem and Dror Feitelson",
            "https://doi.org/10.1109/71.932708",
            "EASY against conservative backfill, and what honest time limits are worth.",
        ),
        read(
            "Parallel Workloads Archive",
            "Dror Feitelson",
            "https://www.cs.huji.ac.il/labs/parallel/workload/",
            "Real logs of real machines, and the Standard Workload Format the build reads.",
        ),
        read(
            "Kubernetes documentation: scheduling, preemption and eviction",
            "The Kubernetes project",
            "https://kubernetes.io/docs/concepts/scheduling-eviction/",
            "The scheduler as one more controller: filtering, scoring and binding a pod.",
        ),
        read(
            "Kueue documentation",
            "The Kubernetes project",
            "https://kueue.sigs.k8s.io/",
            "Quotas, queues and admission for batch jobs on Kubernetes.",
        ),
        read(
            "Apptainer user guide",
            "The Apptainer project",
            "https://apptainer.org/docs/user/latest/",
            "Containers made to run as you on a cluster you do not own.",
        ),
        read(
            "LUMI documentation",
            "The LUMI consortium",
            "https://docs.lumi-supercomputer.eu/",
            "A European machine's partitions, billing and software stacks, described by its operator.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
