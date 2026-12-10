//! Datacentre and hardware: what is in a server, a rack and a hall, and
//! working on it with your hands.

mod bmc;
mod build;
mod cooling;
mod errors;
mod firmware;
mod gpuserver;
mod lab;
mod power;
mod racks;
mod safety;
mod server;

use learn_types::{FigureSpec, Lesson, Reading};

use crate::kit::Figure;
use crate::map::CourseDef;

pub fn course() -> CourseDef {
    CourseDef {
        id: "datacentre",
        title: "Datacentre and hardware",
        about: "The physical side: what is in a server, a rack and a hall, and working on it with your hands.",
        hours: 30,
        outcomes: &[
            "Say where a server's lanes and memory bandwidth run out",
            "Follow power from the grid to the rail, say what a tripped feed does, and size air or coolant for a rack",
            "Choose a cable for a reach, walk Redfish, talk IPMI and keep it off open networks",
            "Plan firmware updates and burn-in, and read a hardware error record down to the slot",
            "Say what a site induction covers before you work in a hall",
        ],
        // Shown while the lessons are not written yet.
        topics: &[
            "Inside a server: board, CPUs, memory, drives, cards",
            "Inside a GPU server",
            "Power: from the grid to the rail",
            "Cooling: air, liquid, and what limits density",
            "Racks, cabling and optics",
            "Remote management: BMC, IPMI, Redfish",
            "Firmware and burn-in",
            "Reading hardware errors: memory, disks, GPUs",
            "Working safely in a hall",
        ],
        build: (
            "Diagnose and repair your own machines",
            "Your own hardware diagnosis toolkit: SMBIOS, IPMI and NVMe health records decoded from their specifications, a Redfish client, and a diagnosis that names the failing part and slot in a simulated fleet; then your own laptops inventoried, measured and burned in.",
        ),
        lessons,
        project: build::READY.then_some(build::project as fn() -> learn_types::Build),
        reading,
    }
}

/// The parts of the course, in the order they are taken.
const PARTS: &[Part] = &[
    (server::lessons, server::figure),
    (gpuserver::lessons, gpuserver::figure),
    (power::lessons, power::figure),
    (cooling::lessons, cooling::figure),
    (racks::lessons, racks::figure),
    (bmc::lessons, bmc::figure),
    (firmware::lessons, firmware::figure),
    (errors::lessons, errors::figure),
    (safety::lessons, safety::figure),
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
            "System Management BIOS (SMBIOS) Reference Specification, DSP0134 3.10.0",
            "DMTF",
            "https://www.dmtf.org/sites/default/files/standards/documents/DSP0134_3.10.0.pdf",
            "The tables a machine describes itself in, field by field: the build decodes them.",
        ),
        read(
            "Redfish Specification, DSP0266 1.25.0",
            "DMTF",
            "https://www.dmtf.org/sites/default/files/standards/documents/DSP0266_1.25.0.pdf",
            "How a modern BMC is spoken to over HTTPS, and what its resources mean.",
        ),
        read(
            "Redfish-Publications",
            "DMTF",
            "https://github.com/DMTF/Redfish-Publications",
            "The schemas and the mockups of real servers that the lesson and the build walk.",
        ),
        read(
            "Risks of Using the Intelligent Platform Management Interface (IPMI)",
            "CISA",
            "https://www.cisa.gov/news-events/alerts/2013/07/26/risks-using-intelligent-platform-management-interface-ipmi",
            "Why a BMC belongs on a management network and nowhere else.",
        ),
        read(
            "Failure Trends in a Large Disk Drive Population",
            "Eduardo Pinheiro, Wolf-Dietrich Weber and Luiz Andre Barroso",
            "https://www.usenix.org/legacy/events/fast07/tech/pinheiro.html",
            "What SMART counters do and do not predict, over a hundred thousand drives.",
        ),
        read(
            "What S.M.A.R.T. Hard Drive Errors Actually Tell Us About Failures",
            "Andy Klein, Backblaze",
            "https://www.backblaze.com/blog/what-smart-stats-indicate-hard-drive-failures/",
            "The five SMART attributes one operator watches, with its own fleet's numbers.",
        ),
        read(
            "NVIDIA DGX B300 User Guide: Introduction",
            "NVIDIA",
            "https://docs.nvidia.com/dgx/dgxb300-user-guide/introduction-to-dgxb300.html",
            "A real GPU server's parts, power and cooling, in its vendor's numbers.",
        ),
        read(
            "Open Rack V3 Base Specification",
            "Open Compute Project",
            "https://www.opencompute.org/documents/open-rack-base-specification-version-3-pdf",
            "A rack designed around a busbar, as the hyperscalers build them.",
        ),
        read(
            "Climate Neutral Data Centre Pact",
            "The Climate Neutral Data Centre Pact",
            "https://www.climateneutraldatacentre.net",
            "The efficiency targets Europe's datacentre operators have set themselves.",
        ),
    ]
}

/// The figure `spec` names, when it is one of this course's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    PARTS.iter().find_map(|(_, figure)| figure(spec))
}
