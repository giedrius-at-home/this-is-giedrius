//! Fluent Linux: the operating system every cluster runs, from the shell
//! down to what a process and a container are.

mod build;
mod containers;
mod files;
mod inspect;
mod lab_container;
mod lab_machine;
mod memory;
mod network;
mod processes;
mod remote;
mod services;
mod shell;
mod syscalls;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "linux",
        title: "Fluent Linux",
        about: "The operating system every cluster runs, from the shell down to what a process and a container are.",
        hours: 40,
        outcomes: &[
            "Work in a shell as in a language: compose pipelines, redirect, script, and keep work alive on a machine far away",
            "Say what a file, a process, a system call and a page of memory are, and ask the kernel about each",
            "Find out why a machine or a service is slow, stuck or dead from its own counters and logs",
            "Explain what a container is made of, and put one together by hand",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "The shell as a language: pipes, redirection, job control",
            "Files, permissions and what an inode is",
            "Processes, signals and what the kernel schedules",
            "System calls: the line between a program and the kernel",
            "Virtual memory, page tables and the page cache",
            "ssh, tmux and working on a machine far away",
            "systemd, logs and services that stay up",
            "Namespaces and cgroups: what a container is made of",
            "Networking from the command line: addresses, routes, sockets",
            "Reading /proc and /sys: asking the kernel what is going on",
        ],
        build: (
            "A container runtime",
            "Namespaces, cgroups and a root filesystem, put together by hand until a process is isolated like Docker isolates it.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (shell::lessons, shell::figure),
    (files::lessons, files::figure),
    (processes::lessons, processes::figure),
    (syscalls::lessons, syscalls::figure),
    (memory::lessons, memory::figure),
    (lab_machine::lessons, lab_machine::figure),
    (remote::lessons, remote::figure),
    (services::lessons, services::figure),
    (containers::lessons, containers::figure),
    (network::lessons, network::figure),
    (inspect::lessons, inspect::figure),
    (lab_container::lessons, lab_container::figure),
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
            "The Linux Programming Interface",
            "Michael Kerrisk",
            "https://man7.org/tlpi/",
            "The reference for everything a program can ask of the kernel. Read the chapters on files, processes, signals and namespaces beside the lessons.",
        ),
        read(
            "Operating Systems: Three Easy Pieces",
            "Remzi and Andrea Arpaci-Dusseau",
            "https://pages.cs.wisc.edu/~remzi/OSTEP/",
            "A free textbook on how an operating system is built: processes, virtual memory, file systems.",
        ),
        read(
            "The Linux man-pages project",
            "Michael Kerrisk and others",
            "https://man7.org/linux/man-pages/",
            "The manual itself. Sections 2 (system calls), 5 (file formats, among them proc) and 7 (overviews such as namespaces and cgroups) are the primary source.",
        ),
        read(
            "The Missing Semester of Your CS Education",
            "MIT",
            "https://missing.csail.mit.edu/",
            "Short lectures on the shell, editors, ssh and the tools around them.",
        ),
        read(
            "Control Group v2",
            "The Linux kernel documentation",
            "https://docs.kernel.org/admin-guide/cgroup-v2.html",
            "The kernel's own description of cgroups, which the container build is written from.",
        ),
        read(
            "Namespaces in operation",
            "Michael Kerrisk, LWN",
            "https://lwn.net/Articles/531114/",
            "A series that builds up each namespace with small programs. The companion to the container build.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
