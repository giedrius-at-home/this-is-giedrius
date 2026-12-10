//! Quantum computing for infrastructure people: what a quantum computer
//! computes, what simulating one costs, and how computing centres host
//! them.

mod build;
mod entanglement;
mod gates;
mod hardware;
mod lab;
mod qubit;
mod simulation;
mod uses;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "quantum",
        title: "Quantum computing for infrastructure people",
        about: "What a quantum computer computes, why simulating one needs a supercomputer, and how computing centres host them.",
        hours: 25,
        outcomes: &[
            "Compute what a small circuit does to a vector of amplitudes, gate by gate, and what its measurements return",
            "Say how much memory and time a statevector simulation of n qubits takes on a given machine, and why",
            "Judge a claim of quantum speed-up: which algorithm, what it needs in qubits and error rates, and who measured it",
            "Say what a quantum processor asks of the computing centre that hosts it, and how a job reaches it",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "A qubit, without mysticism",
            "Gates and circuits",
            "Entanglement and measurement",
            "Simulating a quantum computer on a classical one",
            "What quantum computers may be good for, and what not",
            "Quantum hardware in a computing centre",
        ],
        build: (
            "A parallel statevector simulator",
            "Gates applied to a vector of amplitudes, parallelised, until memory stops you: the doubling per qubit, measured.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (qubit::lessons, qubit::figure),
    (gates::lessons, gates::figure),
    (entanglement::lessons, entanglement::figure),
    (simulation::lessons, simulation::figure),
    (uses::lessons, uses::figure),
    (hardware::lessons, hardware::figure),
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
            "Quantum Computation and Quantum Information",
            "Michael Nielsen and Isaac Chuang",
            "https://doi.org/10.1017/CBO9780511976667",
            "The standard textbook. Chapters 1, 2 and 4 hold the mathematics of the first three lessons at full length.",
        ),
        read(
            "Disentangling Hype from Practicality: On Realistically Achieving Quantum Advantage",
            "Torsten Hoefler, Thomas Häner and Matthias Troyer",
            "https://arxiv.org/abs/2307.00523",
            "Researchers from supercomputing and quantum computing work out which problems a quantum computer could win, and by how much. The argument of the fifth lesson.",
        ),
        read(
            "Quantum Computing in the NISQ era and beyond",
            "John Preskill",
            "https://doi.org/10.22331/q-2018-08-06-79",
            "What machines with noisy qubits and no error correction can and cannot be expected to do.",
        ),
        read(
            "Massively parallel quantum computer simulator, eleven years later",
            "Hans De Raedt and others (Groningen, Jülich, RIKEN and Wuhan)",
            "https://arxiv.org/abs/1805.04708",
            "A statevector simulator run on some of the largest machines of its day: the memory and the communication of the fourth lesson, measured.",
        ),
        read(
            "Read the fine print",
            "Scott Aaronson",
            "https://www.scottaaronson.com/papers/qml.pdf",
            "Three pages on the conditions under which quantum machine learning speed-ups hold.",
        ),
        read(
            "Quantum Inspire",
            "QuTech (TU Delft and TNO)",
            "https://www.quantum-inspire.com/",
            "Real quantum processors in Delft that you can send a circuit to, and the documentation of what each one is.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
