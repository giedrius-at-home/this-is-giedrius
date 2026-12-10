//! The course's build: diagnose and repair your own machines.
//!
//! The starter crate and its tests are in `learn/builds/hw-doctor`, and a
//! reference solution that proves the tests can pass is in
//! `learn/builds/.reference/hw-doctor`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "hwdoc".to_owned(),
        title: "Diagnose and repair your own machines".to_owned(),
        about: "Write a hardware diagnosis toolkit from the specifications: SMBIOS tables, IPMI sensor records and event logs and the NVMe health log decoded byte for byte, the kernel's EDAC, machine-check, Xid and PCIe lines read, a Redfish client that follows links over your own HTTP/1.1, and a diagnosis that names the failing part and slot in a seeded fleet of 24 servers without accusing a healthy one, then optionally your own laptops' tables read and decoded.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/hw-doctor".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "requests",
                "GETs to read one model server's whole Redfish tree: your client, and one that keeps no list of what it has read",
                "GETs",
                true,
            ),
            measure(
                "found",
                "Planted faults found over 100 seeded fleets (700 faults): your rules, and naive ones (any corrected error, any SMART count, any warning)",
                "faults",
                false,
            ),
            measure(
                "accused",
                "Healthy parts accused in the same 100 fleets: your rules, and the naive ones",
                "parts",
                true,
            ),
            measure(
                "decode",
                "SMBIOS structures, sensor records, event records and NVMe pages decoded a second, release build",
                "records/s",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write what a datacentre technician's tools do before anyone opens a server: read the machine's own records and name the part.

A **hardware diagnosis toolkit** in Rust, with nothing but the standard library. Decoders written from the documents: the **SMBIOS** entry point and structure table of DMTF's DSP0134 3.10.0, with type 17's sizes down to the bit; the BMC's **sensor data records and system event log** as ipmitool 1.8.19 lays them out, signed factors and all; the **NVMe SMART / Health log page** as Linux's `nvme.h` declares it, 128-bit counters included; the **kernel's lines**, EDAC, machine checks, NVIDIA's Xids and the PCIe link files, as Linux v7.0 prints them. A **Redfish client** that walks from `/redfish/v1/` by the service's own links, then speaks **HTTP/1.1** itself over a `TcpStream`. And a **diagnosis** that turns all of it into one line of work per failing part: which server, which slot, what to do.

The tests run it over a simulated fleet that the starter gives you: 24 servers of the course's model, seeded, each with its tables, sensor records, event log, kernel log, sysfs files, drive pages and Redfish tree in the real formats. A planter breaks seven parts in every fleet. Healthy servers are not spotless: a few corrected errors, a weak memory cell, a hot day, a missed reading, a supply that lost its input for a few seconds, an idle GPU on a slow link, a labels file that names the wrong DIMM. A rule that fires on any of these accuses a good part.

Part two is optional and not tested: your own laptops' SMBIOS table and NVMe log, saved as root and decoded by your code beside `dmidecode` and `nvme smart-log`.

It is about 1 200 lines of Rust for you, in one crate with no dependencies.

**Why it is worth building**

A failing DIMM, a fan, a supply, a worn drive, a GPU off the bus, a card on a bad riser: these are most of what goes wrong in a hall, and each leaves its traces in records that this build reads. After it, `dmidecode`, `ipmitool sel elist`, `nvme smart-log`, an EDAC line and a Redfish tree are formats you have decoded yourself, and a replacement ticket is something you can defend with evidence. It is also the difference between a technician who pulls the DIMM the label names and one who pulls the DIMM that failed.

Every lesson of the course has its place in it. *Inside a server: board, CPUs, memory, drives, cards* is milestone 1's tables and milestone 4's links. *Inside a GPU server* is the GPUs and their risers. *Remote management: BMC, IPMI, Redfish* is milestones 2, 5 and 8. *Reading hardware errors: memory, disks, GPUs* is milestones 3, 4 and 6, down to its DIMM map and its replacement rule. *Firmware and burn-in* is milestone 7's firmware. *Power: from the grid to the rail* is why a supply without input matters on a node that is N+N. From the operations course, *GPU health: errors, temperatures, throttling* is the Xids, and *Failure: what breaks, how often, how to tell* is what the planter breaks, and a good paragraph for the write-up.

**How to start**

The starter is in this repository, in `learn/builds/hw-doctor`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
mkdir -p ~/code && cp -r learn/builds/hw-doctor ~/code/hw-doctor
```

```bash
cd ~/code/hw-doctor && git init && cargo test --test m1_smbios
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each milestone, and the given modules beside them; open `src/smbios.rs` beside `tests/m1_smbios.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the formats and where each is from, what the model fleet is, how the tests are written, the report's format, and how to take the measurements, with the course's own numbers.

**The rules**

1. **Write it yourself.** Do not copy from dmidecode, ipmitool, nvme-cli, the kernel, a Redfish library or any other code, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The decoding rate once milestones 1 to 3 pass (`hwdoc measure decode`), the requests once milestone 5 passes (`hwdoc measure requests`), the faults found and the parts accused once milestones 1 to 7 pass (`hwdoc measure found`); each stops at the first `todo!` it meets, so none can be taken earlier. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all eight pass, write its README for a stranger (what it reads, one record decoded byte by byte, the table with your predictions beside it and the machine it is from, what it does not do), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Where it is simpler than the real thing**

- **A model, not a vendor.** Every name, sensor number, address and threshold is the course's model server's, written down in `src/model.rs` as a vendor's manual would. A real board's map comes from its own manual and its own tables.
- **Linear sensors only.** The decoder converts sensors whose linearization is linear; the others are left unconverted, and none of the model's needs it.
- **Plain HTTP on 127.0.0.1.** A real BMC speaks HTTPS; TLS is not in the standard library, and the bytes of HTTP/1.1 are the same inside it.
- **One day of logs.** The fleet is collected once, so a replacement rule counts errors over that day, not over the windows of the errors lesson's figure.

**The tests say right, not lucky**

The tests grade your diagnosis against what the planter did, on 20 seeds of 24 servers: each fault found on the right server and slot, and no healthy part accused, with one server in every fleet carrying two faults. A test reads your sources and fails if the diagnosis looks at the planter. The decoders are tested on the documents' own examples, on bytes worked by hand in the tests' comments, and on the cases a decoder gets wrong: a checksum over a fixed length, a string counted from zero, a negative M, a timestamp read the wrong way round, a 128-bit counter cut to 64, a speed compared as text.

**What to measure**

Measure with a release build, and note which machine. The program comes with the starter and stands on your library:

```bash
cargo build --release && alias hwdoc=target/release/hwdoc
```

```bash
hwdoc measure decode
```

```bash
hwdoc measure requests
```

```bash
hwdoc measure found
```

Once all eight milestones pass, `hwdoc measure` takes the three at once.

**Requests.** Predict how many GETs a crawl that remembers nothing but its own path makes against one that reads each resource once, from the tree's shape: which resources are reached by two links.

**Found and accused.** Predict what naive rules find and how many good parts they accuse over 100 fleets, from the noise the README lists, and then what your rules do.

**Decoding rate.** Predict how many records a second your decoders read, and what limits them.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_smbios",
            "SMBIOS tables",
            "Write `parse_entry_point`, `find_entry_point`, `structures`, the field readers and `decode`. The 64-bit entry point is 18h bytes behind the anchor `_SM3_`, and its checksum covers Entry Point Length bytes, whatever that length is. The table is walked by each structure's Length, then its strings to the double null. A string field holds a number counted from 1, and 0 means none. Type 17's Size is in megabytes, or in kilobytes when bit 15 is set, and 7FFFh sends you to Extended Size, whose bit 31 is reserved. A structure too short for a field lacks it; bytes that break the rules are an error, never a panic.

The tests take DSP0134's own examples: 8100h is 256 KiB, 0100h is 256 MiB, and an Extended Size of 0000_8000h is 32 GiB. An entry point of 20h bytes must pass and a decoy anchor with a bad checksum must be passed over. The model server's 48 DIMMs of 64 GiB come to 3 TiB, and every cut of its table short of the end is an error.

Afterwards you can read `dmidecode`'s output and say which bytes it came from. This is *Inside a server: board, CPUs, memory, drives, cards*: the tables a machine describes itself in.",
        ),
        milestone(
            "m2_ipmi",
            "Sensor records and the event log",
            "Write `parse_sdr`, `Sensor::raw_value`, `Sensor::convert` and `Sensor::level`, then `parse_sel` and `SystemEvent::description`. A full sensor record holds M and B as 10-bit two's complement numbers in split bytes, two 4-bit signed exponents, the analog data format, and the thresholds the readable mask says are there; a reading becomes y = (M·x + B·10^Bexp)·10^Rexp. A SEL record is 16 bytes, little-endian, with the direction in bit 7 of the event type byte; OEM records are not system events.

The tests start from the lesson's inlet sensor: M = 5, B = −200, both exponents −1, so a raw 74 is 35 degrees and reaches its upper non-critical threshold. A sensor with y = 500 − 2x has its upper critical at raw 50, which is 400, and raw 40, which is 420, is past it: compare converted values, not bytes. The lesson's timestamp bytes `10 6A 1A 6B` are 6B1A6A10h, 10 December 2026 at 09:00 UTC.

Afterwards you can read `ipmitool sdr` and `sel elist` and check them by hand. This is *Remote management: BMC, IPMI, Redfish*.",
        ),
        milestone(
            "m3_nvme",
            "The NVMe health log",
            "Write `nvme::parse` and the `SmartLog` methods. The page is 512 bytes: the critical warning, the composite temperature in kelvins, the spare and its threshold, the percentage used, and 16-byte counters from offset 32 on, all little-endian.

The tests put 323 K in and ask for 50 degrees, put 2^64 + 5 in a counter and ask for it back whole, turn 1 000 data units into 512 000 000 bytes, read a percentage used of 255 without clamping it, and call a spare at its threshold enough and one below it low. A page of 511 or 513 bytes is refused.

Afterwards you can read `nvme smart-log` and say which counter means a failing drive and which means a busy one. This is *Reading hardware errors: memory, disks, GPUs*.",
        ),
        milestone(
            "m4_kernel",
            "The kernel's lines",
            "Write `parse_edac` and `EdacError::slot`, `locate`, `decode_status` and `machine_checks`, `xids`, `parse_speed`, `link` and `Link::degraded`, and `gpu_states`. An EDAC line gives a label and a place; the slot is the place's, found among milestone 1's Device Locators, never the label's. A machine check's status word is bits; an Xid is NVIDIA's only when it says `NVRM: Xid`; a link is degraded when it is narrower than it can be, or slower when the device is not idle.

The tests take the lesson's question, `MC1` row 3 channel 4, which is `CPU2_DIMM_E2`, and its line 6, labelled C1 and placed in C2. They decode the lesson's status word 0x8C00_0040_0000_00C1 to a corrected scrub error on channel 1, ignore the network driver's `XID 541`, and catch a link at 8.0 GT/s under a maximum of 16.0, which sorts after it as text.

Afterwards you can take a line from `dmesg` to the DIMM in your hand. This is *Reading hardware errors: memory, disks, GPUs* and *Inside a GPU server*.",
        ),
        milestone(
            "m5_redfish",
            "A Redfish client",
            "Write `links`, `crawl`, `schema` and the `Crawl` readers. Start at `/redfish/v1/` and follow every `@odata.id` the service gives, and a long collection's `Members@odata.nextLink` to its next page, each resource once, a fragment cut off, a failed link noted and passed; read each part's own `Status.Health`, not the rollup, and its label from `Location.PartLocation.ServiceLabel`.

The tests count the GETs at the service: on the model's tree every resource is read exactly once. A service whose paths no client would guess must be read whole, a broken resource and a missing one must not end the crawl, and a chassis whose `HealthRollup` is `Critical` while its own `Health` is `OK` is not a second fault.

Afterwards you can walk any vendor's Redfish without its documentation. This is *Remote management: BMC, IPMI, Redfish*.",
        ),
        milestone(
            "m6_diagnosis",
            "The diagnosis",
            "Write `diagnose_with`. It reads everything collected from one server with milestones 1 to 5 and names each failing part with its evidence: a DIMM by its slot, a fan, a supply, a drive by its bay, a GPU, a card by its slot. The rules are the course's: one uncorrectable error replaces a DIMM; corrected ones do at 100 or more in the day spread over at least 10 pages, since a weak cell's are all in one; a fan past its lower critical; a supply whose input is lost and not back; a drive with a warning of spare, reliability or read-only, or 10 media errors; an Xid 79 or a GPU gone from the bus; a link below its capability, a slow one pointing at the riser.

The tests run 20 seeded fleets and ask, for every server, for exactly the faults planted on it, and for nothing on six healthy fleets of 24 servers with all their noise. Then one case at a time: a weak cell, a label that lies, 99 errors and then 100, a supply that got its input back, a fan at 600 RPM and at 500, an idle GPU at 2.5 GT/s, a riser and a loose card side by side.

Afterwards you can say why a ticket names the part it does. This is *Reading hardware errors: memory, disks, GPUs*, and *Power: from the grid to the rail* for the supply.",
        ),
        milestone(
            "m7_fleet",
            "The fleet's report",
            "Write `compare_versions`, `fleet_version`, `action_for` and `report`. Firmware is compared as dotted numbers across the fleet; the fleet's version is the most common, the newest on a tie; a server behind it is reported, a canary ahead of it is not. Every finding becomes one line, sorted by urgency, then server, then part, in the format the README fixes: `[NOW] node07: drain and return GPU in slot GPU3`.

The tests ask that 2.10.0 is newer than 2.9.4 and 5.9.3 older than 5.12.0, print a report of six servers line for line, and then run 20 more fleets: all 7 faults found, none missed and no part or firmware accused, in every one.

Afterwards you have the list a technician works down. This is *Firmware and burn-in*: the fleet that drifts, and the one server that should.",
        ),
        milestone(
            "m8_http",
            "Over a real socket",
            "Write `base64`, `read_response` and `HttpClient`. The same client now speaks HTTP/1.1 to a service on 127.0.0.1: a request with `Host`, a response's body ended by its `Content-Length`, by its last chunk or by the close, as RFC 9112 orders them, interim 1xx responses passed over, the connection kept open for the next request and opened again when the service closes it, Basic authentication or a Redfish session's token, and a timeout.

The tests take RFC 4648's base64 vectors and RFC 7617's `QWxhZGRpbjpvcGVuIHNlc2FtZQ==`, a chunked body with an extension and a trailer, a folded header, a signed length and two lengths that differ, then crawl the model's tree over one kept connection, log in once with a session, read a service that sends chunked bodies under a wrong length, obey `Connection: close`, reconnect after a silent close, and give up on a silent service within its 300 ms. They need to bind 127.0.0.1, and fail where they cannot; in a sandbox that forbids it, `HWDOC_ALLOW_NO_SOCKET=1` lets each say in one line that it skipped and pass, and then milestone 8 is not tested. The course's CI binds and runs them all.

Afterwards you can point the client at a real BMC, or at DMTF's Redfish Mockup Server. This is *Remote management: BMC, IPMI, Redfish*.",
        ),
    ]
}

fn milestone(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

fn measure(id: &str, label: &str, unit: &str, lower_is_better: bool) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    fn reference() -> PathBuf {
        starter(&project()).join("../.reference/hw-doctor")
    }

    /// The library's modules the starter leaves to write.
    const SOURCES: [&str; 9] = [
        "lib.rs",
        "smbios.rs",
        "ipmi.rs",
        "nvme.rs",
        "kernel.rs",
        "redfish.rs",
        "diagnose.rs",
        "report.rs",
        "http.rs",
    ];

    /// The modules the starter gives finished, the same in both.
    const GIVEN: [&str; 7] = [
        "json.rs",
        "rng.rs",
        "model.rs",
        "transport.rs",
        "fleet.rs",
        "faults.rs",
        "server.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "hwdoc");
        assert_eq!(build.title, "Diagnose and repair your own machines");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches(". ").count() == 0 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "src/main.rs",
            "tests/common/mod.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES.iter().chain(&GIVEN) {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 8);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
            assert!(
                milestone.body.contains('*') && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
        }
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, build.milestones.len());
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["requests", "found", "accused", "decode"]);
        // Requests and accusations are better fewer; finds and a rate more.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                matches!(measure.id.as_str(), "requests" | "accused"),
                "{}",
                measure.id
            );
        }
        // The README runs the program the page names, and the program
        // measures what the labels say.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "alias hwdoc=target/release/hwdoc",
            "hwdoc measure\n",
            "hwdoc measure decode",
            "hwdoc measure requests",
            "hwdoc measure found",
            "HWDOC_ALLOW_NO_SOCKET=1",
            "nvme get-log /dev/nvme0 --log-id=2 --log-len=512 --rae --raw-binary > smart.bin",
            "NOT RUN",
        ] {
            assert!(
                readme.contains(command),
                "the README does not say {command:?}"
            );
        }
        assert!(
            !readme.contains("@@"),
            "a placeholder is left in the README"
        );
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        assert!(main.contains("const SEEDS: u64 = 100;"));
        assert!(
            build.measures[1]
                .label
                .contains("100 seeded fleets (700 faults)")
        );
        // The program reads no machine unless asked, and writes nothing.
        assert!(!main.contains("/tmp") && !main.contains("fs::write"));
    }

    /// The starter's every body is still to write, and the reference's
    /// none.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let starter = starter(&project());
        let reference = reference();
        let read = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file))
                .unwrap_or_else(|_| panic!("src/{file} is missing"))
        };
        let mut todos = 0;
        for file in SOURCES {
            todos += read(&starter, file).matches("todo!()").count();
            assert!(
                !read(&reference, file).contains("todo!"),
                "the reference's src/{file} is not finished"
            );
            let documented = read(&reference, file);
            for line in read(&starter, file).lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        documented.contains(line),
                        "src/{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert_eq!(todos, 64, "the bodies left to write");
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "src/{file} differs between the starter and the reference"
            );
            assert!(read(&starter, file).starts_with("//! GIVEN"));
        }
        for file in SOURCES.iter().chain(&GIVEN).chain(&["main.rs"]) {
            for root in [&starter, &reference] {
                assert!(
                    !read(root, file).contains("unsafe {"),
                    "src/{file} has unsafe code"
                );
            }
        }
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(
                !manifest.contains("rust-version"),
                "no promise about old toolchains that nobody checked"
            );
        }
    }

    /// The reference runs the starter's own tests and program: its copies
    /// are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = reference();
        let mut compared = 0;
        for folder in ["tests", "tests/common"] {
            let names = |root: &Path| -> BTreeSet<String> {
                std::fs::read_dir(root.join(folder))
                    .unwrap_or_else(|_| panic!("{folder} is missing"))
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_file())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            };
            let files = names(&starter);
            assert_eq!(files, names(&reference), "{folder} holds other files");
            for file in files {
                let read = |root: &Path| {
                    std::fs::read(root.join(folder).join(&file)).expect("a file just listed")
                };
                assert!(
                    read(&starter) == read(&reference),
                    "{folder}/{file} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        assert_eq!(compared, 9, "eight milestones and their helpers");
        for file in ["src/main.rs", "Cargo.toml", "Cargo.lock", ".gitignore"] {
            assert!(
                std::fs::read(starter.join(file)).unwrap()
                    == std::fs::read(reference.join(file)).unwrap(),
                "{file} differs between the starter and the reference"
            );
        }
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for measure in &build.measures {
            texts.push(&measure.label);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
            assert!(!text.contains("@@"), "a placeholder in: {text}");
        }
        for needed in [
            "learn/builds/hw-doctor",
            "cargo test --test m1_smbios",
            "cargo build --release && alias hwdoc=target/release/hwdoc",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "**A model, not a vendor.**",
            "**Plain HTTP on 127.0.0.1.**",
            "DSP0134 3.10.0",
            "ipmitool 1.8.19",
            "Linux v7.0",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson or topic of this course or
        // of Operations, whose GPU health and failure lessons it uses.
        let mut titles: Vec<String> = Vec::new();
        for course in crate::map::stages().into_iter().flat_map(|s| s.courses) {
            if course.id == "datacentre" || course.id == "operations" {
                titles.extend(course.topics.iter().map(|t| (*t).to_owned()));
                titles.extend((course.lessons)().into_iter().map(|l| l.title));
            }
        }
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                    && !piece.ends_with('.')
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the course does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out here from the documents
    /// and checked against the tests that assert them.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let starter = starter(&build);
        let body = |at: usize| build.milestones[at].body.as_str();
        let read = |file: &str| std::fs::read_to_string(starter.join(file)).unwrap();

        // m1: DSP0134 7.18.5's examples, and the model's memory.
        assert_eq!((0x8100u32 & 0x7FFF) << 10, 256 << 10);
        assert_eq!(0x0100u64 << 20, 256 << 20);
        assert_eq!(0x0000_8000u64 << 20, 32 << 30);
        assert_eq!(48u64 * (64 << 30), 3 << 40);
        assert!(body(0).contains("8100h is 256 KiB, 0100h is 256 MiB"));
        assert!(body(0).contains("Extended Size of 0000_8000h is 32 GiB"));
        assert!(body(0).contains("48 DIMMs of 64 GiB come to 3 TiB"));
        let m1 = read("tests/m1_smbios.rs");
        assert!(m1.contains("memory_with(0x8100, None).size, MemorySize::Bytes(256 * KIB)"));
        assert!(m1.contains("entry_point(0x20, 100)"));
        assert!(m1.contains("assert_eq!(total, 3 << 40"));

        // m2: the inlet sensor, (5 × 74 + (−200) × 10^−1) × 10^−1 = 35.
        assert!(((5.0 * 74.0 - 200.0 * 0.1) * 0.1f64 - 35.0).abs() < 1e-9);
        // y = 500 − 2x: raw 50 is 400 and raw 40 is 420.
        assert_eq!((500 - 2 * 50, 500 - 2 * 40), (400, 420));
        // The lesson's timestamp bytes, little-endian.
        assert_eq!(u32::from_le_bytes([0x10, 0x6A, 0x1A, 0x6B]), 0x6B1A_6A10);
        assert_eq!(0x6B1A_6A10u32, 1_796_893_200);
        // Day 20 797 after 1970-01-01 is 2026-12-10 (2026-01-01 is day
        // 20 454, and 10 December is 343 days later); 9 hours into it.
        assert_eq!(20_454 + 334 + 9, 20_797);
        assert_eq!(1_796_893_200u64 / 86_400, 20_797);
        assert_eq!(1_796_893_200u64 % 86_400, 9 * 3_600);
        assert!(body(1).contains("a raw 74 is 35 degrees"));
        assert!(body(1).contains("raw 50, which is 400, and raw 40, which is 420"));
        assert!(body(1).contains("`10 6A 1A 6B` are 6B1A6A10h, 10 December 2026 at 09:00 UTC"));
        let m2 = read("tests/m2_ipmi.rs");
        assert!(m2.contains("0x10, 0x6A, 0x1A, 0x6B") && m2.contains("0x6B1A_6A10"));
        assert!(m2.contains("m: -2,") && m2.contains("b: 500,"));

        // m3: kelvins, a counter past 64 bits, and the data unit.
        assert_eq!(323 - 273, 50);
        assert_eq!(1_000u128 * 1_000 * 512, 512_000_000);
        assert!(body(2).contains("put 323 K in and ask for 50 degrees"));
        assert!(body(2).contains("1 000 data units into 512 000 000 bytes"));
        assert!(body(2).contains("2^64 + 5"));
        let m3 = read("tests/m3_nvme.rs");
        assert!(m3.contains("(1u128 << 64) + 5") && m3.contains("512_000_000"));
        assert!(m3.contains("&[0; 511]") && m3.contains("&[0; 513]"));

        // m4: the errors lesson's question and status word.
        let s: u64 = 0x8C00_0040_0000_00C1;
        assert_eq!((s >> 63, s >> 59 & 1, s >> 58 & 1), (1, 1, 1));
        assert_eq!(s >> 38 & 0x7FFF, 1);
        assert_eq!((s & 0x0070) >> 4, 0b100);
        assert_eq!(s & 0xF, 1);
        assert!(body(3).contains("`MC1` row 3 channel 4, which is `CPU2_DIMM_E2`"));
        assert!(body(3).contains("0x8C00_0040_0000_00C1"));
        assert!("8.0" > "16.0");
        let m4 = read("tests/m4_kernel.rs");
        assert!(m4.contains("Some(\"CPU2_DIMM_E2\")") && m4.contains("0x8C00_0040_0000_00C1"));

        // m6: 20 seeds, six healthy fleets, the rule's numbers.
        let m6 = read("tests/m6_diagnosis.rs");
        assert!(m6.contains("for seed in 1..=20") && body(5).contains("20 seeded fleets"));
        assert!(m6.contains("for seed in 1..=6") && body(5).contains("six healthy fleets of 24"));
        let diagnose = std::fs::read_to_string(reference().join("src/diagnose.rs")).unwrap();
        assert!(diagnose.contains("pub const CE_LIMIT: u32 = 100;"));
        assert!(diagnose.contains("pub const CE_PAGES: usize = 10;"));
        assert!(diagnose.contains("pub const MEDIA_LIMIT: u128 = 10;"));
        assert!(body(5).contains("100 or more in the day spread over at least 10 pages"));
        assert!(body(5).contains("or 10 media errors"));
        // A fan of the model reads 100 RPM a count; lower critical is 5.
        assert!(body(5).contains("a fan at 600 RPM and at 500"));

        // m7: versions, and 20 more fleets.
        let m7 = read("tests/m7_fleet.rs");
        assert!(m7.contains("(\"2.10.0\", \"2.9.4\", Greater)"));
        assert!(m7.contains("(\"5.9.3\", \"5.12.0\", Less)"));
        assert!(m7.contains("for seed in 21..=40") && body(6).contains("run 20 more fleets"));
        assert!(m7.contains("\"[NOW] node07: drain and return GPU in slot GPU3\""));

        // m8: the RFCs' vectors and the timeout.
        let m8 = read("tests/m8_http.rs");
        assert!(m8.contains("QWxhZGRpbjpvcGVuIHNlc2FtZQ==") && m8.contains("from_millis(300)"));
        assert!(body(7).contains("within its 300 ms"));

        assert!(
            build.brief.contains("24 servers")
                && read("src/fleet.rs").contains("pub const SERVERS: usize = 24;")
        );
        assert!(build.brief.contains("about 1 200 lines of Rust"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("hwdoc").expect("the build is ready");
        assert_eq!(build.course, "datacentre");
        assert_eq!(build.course_title, "Datacentre and hardware");
        assert_eq!(build.path, "learn/builds/hw-doctor");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
