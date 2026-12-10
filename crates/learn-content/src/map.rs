//! The curriculum: five stages, nineteen courses and a capstone, in the
//! order they are taken. A course whose lessons are not written yet is
//! here with its plan, so the map shows the whole road.

use learn_types::{Build, Lesson, Reading};

/// A course as the content defines it.
#[derive(Clone, Debug)]
pub struct CourseDef {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// Hours for the whole course, the build included (an estimate).
    pub hours: u32,
    pub outcomes: &'static [&'static str],
    /// What it covers, lesson by lesson, while it is only planned.
    pub topics: &'static [&'static str],
    /// The build's name and what it is, while it is only planned.
    pub build: (&'static str, &'static str),
    pub lessons: fn() -> Vec<Lesson>,
    pub project: Option<fn() -> Build>,
    pub reading: fn() -> Vec<Reading>,
}

#[derive(Clone, Debug)]
pub struct StageDef {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub courses: Vec<CourseDef>,
}

fn none() -> Vec<Lesson> {
    Vec::new()
}

fn no_reading() -> Vec<Reading> {
    Vec::new()
}

/// A course that is planned and not written.
const fn planned(
    id: &'static str,
    title: &'static str,
    about: &'static str,
    hours: u32,
    build: (&'static str, &'static str),
    topics: &'static [&'static str],
) -> CourseDef {
    CourseDef {
        id,
        title,
        about,
        hours,
        outcomes: &[],
        topics,
        build,
        lessons: none,
        project: None,
        reading: no_reading,
    }
}

/// Every stage, in order.
pub fn stages() -> Vec<StageDef> {
    vec![
        StageDef {
            id: "foundation",
            title: "Foundation",
            about: "How one machine works, from a bit to a tuned program. Everything after stands on this.",
            courses: vec![
                crate::bits::course(),
                crate::linux::course(),
                crate::rust::course(),
                crate::performance::course(),
            ],
        },
        StageDef {
            id: "data",
            title: "Data systems",
            about: "How the engines under your pipelines work inside. Useful at the current job from the first course.",
            courses: vec![
                crate::formats::course(),
                crate::query::course(),
                crate::dataflow::course(),
                crate::streaming::course(),
                crate::lakehouse::course(),
            ],
        },
        StageDef {
            id: "compute",
            title: "Compute at scale",
            about: "Many cores, many GPUs, many machines: training and serving models where one machine is not enough.",
            courses: vec![
                crate::parallel::course(),
                crate::gpus::course(),
                crate::training::course(),
                crate::serving::course(),
            ],
        },
        StageDef {
            id: "infrastructure",
            title: "Infrastructure",
            about: "The cluster itself: who gets which machine, how machines talk, where data lives, and keeping it all running.",
            courses: vec![
                crate::schedulers::course(),
                crate::networks::course(),
                crate::storage::course(),
                crate::operations::course(),
                crate::datacentre::course(),
            ],
        },
        StageDef {
            id: "horizon",
            title: "Horizon",
            about: "What is arriving in the machine rooms, and one system that ties the stages together.",
            courses: vec![crate::quantum::course(), crate::capstone::course()],
        },
    ]
}

/// The course `id`, with the title of its stage.
pub fn course(id: &str) -> Option<(CourseDef, &'static str)> {
    stages().into_iter().find_map(|stage| {
        let title = stage.title;
        stage
            .courses
            .into_iter()
            .find(|c| c.id == id)
            .map(|c| (c, title))
    })
}
