//! How bits move: from a switch to a processor with caches. The first
//! course, and the ground every other one stands on.

mod adder;
mod build;
mod cache;
mod cpu;
mod floats;
mod gates;
mod lab;
mod memory;
mod numbers;
mod parallel;
mod pipeline;
pub mod register;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "bits",
        title: "How bits move",
        about: "What a computer does with a number, from one switch to a processor with caches, far enough that you can predict what your own code costs.",
        hours: 40,
        outcomes: &[
            "Read integers, floats and text straight from their bytes",
            "Trace a program through a processor, instruction by instruction",
            "Predict cache misses and branch mispredictions for a loop, then measure them",
            "Explain why a program stops getting faster with more cores",
        ],
        topics: &[],
        build: ("", ""),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

fn lessons() -> Vec<Lesson> {
    let mut all = vec![numbers::binary(), numbers::bytes(), numbers::signed()];
    for part in [
        floats::lessons,
        gates::lessons,
        adder::lessons,
        memory::lessons,
        cpu::lessons,
        pipeline::lessons,
        cache::lessons,
        parallel::lessons,
        lab::lessons,
    ] {
        all.extend(part());
    }
    all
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
            "Computer Systems: A Programmer's Perspective",
            "Randal Bryant and David O'Hallaron",
            "https://csapp.cs.cmu.edu/",
            "The textbook for this whole course. Chapters 2, 4, 5 and 6 follow the same road in more depth.",
        ),
        read(
            "What Every Programmer Should Know About Memory",
            "Ulrich Drepper",
            "https://akkadia.org/drepper/cpumemory.pdf",
            "Long and from 2007, and still the clearest account of caches, memory and NUMA.",
        ),
        read(
            "What Every Computer Scientist Should Know About Floating-Point Arithmetic",
            "David Goldberg",
            "https://docs.oracle.com/cd/E19957-01/806-3568/ncg_goldberg.html",
            "The reference behind the floats lesson.",
        ),
        read(
            "Algorithms for Modern Hardware",
            "Sergey Slotin",
            "https://en.algorithmica.org/hpc/",
            "A free book on writing fast code for the processor this course describes.",
        ),
        read(
            "The RISC-V Instruction Set Manual, Volume I",
            "RISC-V International",
            "https://github.com/riscv/riscv-isa-manual",
            "The specification the emulator build is written from. Chapter 2 (RV32I) is short and readable.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "bit-register" => Box::new(register::BitRegister::new(spec)),
        "patterns" => Box::new(register::Patterns::new(spec)),
        "number-wheel" => Box::new(register::NumberWheel::new(spec)),
        "byte-order" => Box::new(register::ByteOrder::new(spec)),
        "reinterpret" => Box::new(register::Reinterpret::new(spec)),
        _ => {
            return [
                floats::figure,
                gates::figure,
                adder::figure,
                memory::figure,
                cpu::figure,
                pipeline::figure,
                cache::figure,
                parallel::figure,
                lab::figure,
            ]
            .into_iter()
            .find_map(|part| part(spec));
        }
    })
}
