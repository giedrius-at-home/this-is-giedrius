//! Milestone 6: the diagnosis names the failing part and slot.
//!
//! Run: `cargo test --test m6_diagnosis`

mod common;

use std::collections::BTreeSet;

use common::log_line;
use hwdoc::diagnose::{self, Part, Problem};
use hwdoc::faults::Fault;
use hwdoc::fleet::{Fleet, Server};
use hwdoc::model;

/// A healthy server with its noise taken away: an empty log and SEL, every
/// fan read, every link at its maximum, every drive spotless, every GPU
/// busy.
fn clean() -> Server {
    let mut s = Fleet::healthy(11).servers[0].clone();
    s.kernel_log = String::new();
    s.sel = Vec::new();
    for (_, reading) in s.readings.iter_mut() {
        if reading.is_none() {
            *reading = Some(55);
        }
    }
    for d in &mut s.pcie {
        let max = d.file("max_link_speed").unwrap().to_owned();
        let width = d.file("max_link_width").unwrap().to_owned();
        for (name, text) in &mut d.files {
            match name.as_str() {
                "current_link_speed" => *text = max.clone(),
                "current_link_width" => *text = width.clone(),
                _ => {}
            }
        }
    }
    for d in &mut s.nvme {
        d.page[160..192].fill(0);
    }
    s.nvidia_smi = gpus(&[0, 0, 0, 0]);
    s
}

fn gpus(states: &[u8; 4]) -> String {
    let mut out = String::new();
    for (slot, p) in model::SLOTS.iter().zip(states) {
        out.push_str(&format!(
            "GPU 0000{}\n    Performance State                     : P{p}\n",
            slot.address.to_ascii_uppercase()
        ));
    }
    out
}

fn found(s: &Server) -> Vec<(Part, Problem)> {
    diagnose::diagnose(s)
        .findings
        .into_iter()
        .map(|f| (f.part, f.problem))
        .collect()
}

/// No findings.
const NONE: [(Part, Problem); 0] = [];

fn dimm(name: &str) -> Part {
    Part::Dimm(name.to_owned())
}

fn ce(at: f64, mc: u8, csrow: u8, channel: u8, count: u32, label: &str, page: u64) -> String {
    log_line(
        at,
        &format!(
            "EDAC MC{mc}: {count} CE on {label} (csrow:{csrow} channel:{channel} page:0x{page:x} offset:0x0 grain:8 syndrome:0x6ec3)"
        ),
    )
}

#[test]
fn a_clean_server_has_nothing_wrong() {
    let d = diagnose::diagnose(&clean());
    assert!(d.findings.is_empty());
    assert_eq!(d.unreadable, Vec::<String>::new());
    assert_eq!(d.firmware.len(), 4);
}

#[test]
fn healthy_fleets_with_their_noise_accuse_nothing() {
    for seed in 1..=6 {
        for s in &Fleet::healthy(seed).servers {
            assert_eq!(found(s), NONE, "seed {seed}, {}", s.name);
        }
    }
}

#[test]
fn every_planted_fault_is_named_and_nothing_else() {
    for seed in 1..=20 {
        let fleet = Fleet::generate(seed);
        let servers: BTreeSet<usize> = fleet.planted().iter().map(|p| p.server).collect();
        assert_eq!(servers.len(), 6, "one server has two faults");
        for (i, s) in fleet.servers.iter().enumerate() {
            let mut expected = BTreeSet::new();
            for p in fleet.planted().iter().filter(|p| p.server == i) {
                let problem = match &p.fault {
                    Fault::FailingDimm {
                        uncorrectable: true,
                        ..
                    } => Problem::UncorrectableErrors,
                    Fault::FailingDimm { .. } => Problem::CorrectableErrorsSpreading,
                    Fault::FailedFan { .. } => Problem::FanStopped,
                    Fault::PsuNoInput { .. } => Problem::NoInput,
                    Fault::WornDrive { .. } => Problem::DriveWearing,
                    Fault::GpuOffBus { .. } => Problem::OffTheBus,
                    Fault::DegradedLink { riser: true, .. } => Problem::RiserSuspect,
                    Fault::DegradedLink { .. } => Problem::NotSeated,
                    Fault::FirmwareBehind { .. } => continue,
                };
                expected.insert((p.fault.part().unwrap(), problem));
            }
            let got: BTreeSet<_> = found(s).into_iter().collect();
            assert_eq!(got, expected, "seed {seed}, {}", s.name);
        }
    }
}

#[test]
fn a_weak_cell_is_not_a_failing_dimm() {
    let mut s = clean();
    for k in 0..10 {
        s.kernel_log.push_str(&ce(
            100.0 + f64::from(k),
            0,
            2,
            1,
            30,
            "CPU1_DIMM_B2",
            0x4242,
        ));
    }
    // A few strays on the same DIMM, in other pages.
    for k in 0..3u32 {
        s.kernel_log.push_str(&ce(
            900.0 + f64::from(k),
            0,
            3,
            1,
            1,
            "CPU1_DIMM_B2",
            0x100 + u64::from(k),
        ));
    }
    assert_eq!(found(&s), NONE);
}

#[test]
fn spreading_errors_name_the_slot_by_place_not_label() {
    let mut s = clean();
    // MC1, rows 2 and 3, channel 6: CPU2_DIMM_G2, labelled G1.
    for k in 0..12u32 {
        s.kernel_log.push_str(&ce(
            100.0 * f64::from(k + 1),
            1,
            2 + (k % 2) as u8,
            6,
            9,
            "CPU2_DIMM_G1",
            0x1000 + u64::from(k) * 0x35,
        ));
    }
    assert_eq!(
        found(&s),
        [(dimm("CPU2_DIMM_G2"), Problem::CorrectableErrorsSpreading)]
    );
}

#[test]
fn the_corrected_error_limit_is_100() {
    let mut s = clean();
    // 99 over 11 pages: under the line.
    for k in 0..11u32 {
        s.kernel_log.push_str(&ce(
            f64::from(k + 1),
            0,
            0,
            0,
            9,
            "CPU1_DIMM_A1",
            u64::from(k),
        ));
    }
    assert_eq!(found(&s), NONE);
    s.kernel_log
        .push_str(&ce(20.0, 0, 1, 0, 1, "CPU1_DIMM_A1", 0x77));
    assert_eq!(
        found(&s),
        [(dimm("CPU1_DIMM_A1"), Problem::CorrectableErrorsSpreading)]
    );
}

#[test]
fn the_page_limit_is_10_exactly() {
    // 100 corrected errors over exactly 10 pages: a finding.
    let mut s = clean();
    for k in 0..10u32 {
        s.kernel_log.push_str(&ce(
            f64::from(k + 1),
            0,
            0,
            0,
            10,
            "CPU1_DIMM_A1",
            0x500 + u64::from(k),
        ));
    }
    assert_eq!(
        found(&s),
        [(dimm("CPU1_DIMM_A1"), Problem::CorrectableErrorsSpreading)]
    );
    // 108 over 9 pages: none.
    let mut s = clean();
    for k in 0..9u32 {
        s.kernel_log.push_str(&ce(
            f64::from(k + 1),
            0,
            0,
            0,
            12,
            "CPU1_DIMM_A1",
            0x500 + u64::from(k),
        ));
    }
    assert_eq!(found(&s), NONE);
}

#[test]
fn a_dimm_redfish_calls_unhealthy_is_named_with_a_clean_log() {
    // The rule: Redfish Health Warning is a DIMM to replace soon, the
    // corrected-error finding; Critical is the uncorrectable one.
    for (health, problem) in [
        ("Warning", Problem::CorrectableErrorsSpreading),
        ("Critical", Problem::UncorrectableErrors),
    ] {
        let mut s = clean();
        let mut t = &s.redfish;
        let crawl = hwdoc::redfish::crawl(&mut t).unwrap();
        let dimm0 = crawl.components("Memory").remove(0);
        let body = s.redfish.resource(&dimm0.path).unwrap().to_json();
        let changed = body.replace("\"Health\":\"OK\"", &format!("\"Health\":\"{health}\""));
        assert_ne!(body, changed);
        s.redfish.insert_text(&dimm0.path, &changed);
        assert_eq!(found(&s), [(dimm(&dimm0.label), problem)], "{health}");
    }
}

#[test]
fn one_uncorrectable_error_is_enough() {
    let mut s = clean();
    s.kernel_log.push_str(&log_line(
        50.0,
        "EDAC MC0: 1 UE memory read error on CPU1_DIMM_K1 (csrow:3 channel:10 page:0x91 offset:0x40 grain:8)",
    ));
    assert_eq!(
        found(&s),
        [(dimm("CPU1_DIMM_K2"), Problem::UncorrectableErrors)]
    );
}

#[test]
fn a_place_the_tables_do_not_list_is_not_a_slot() {
    let mut s = clean();
    for k in 0..20u32 {
        s.kernel_log.push_str(&ce(
            f64::from(k + 1),
            0,
            0,
            12,
            9,
            "CPU1_DIMM_A1",
            u64::from(k),
        ));
    }
    let d = diagnose::diagnose(&s);
    assert!(d.findings.is_empty());
    assert_eq!(d.unreadable.len(), 1, "{:?}", d.unreadable);
    assert!(d.unreadable[0].contains("CPU1_DIMM_M1"));
}

#[test]
fn errors_without_a_place_accuse_no_slot() {
    let mut s = clean();
    for k in 0..40u32 {
        s.kernel_log.push_str(&log_line(
            f64::from(k + 1),
            &format!(
                "EDAC MC0: 5 CE memory read error on unknown memory ( page:0x{:x} offset:0x0 grain:8 syndrome:0x0)",
                0x2000 + k
            ),
        ));
    }
    assert_eq!(found(&s), NONE);
}

fn psu_event(at: u32, psu: u8, deasserted: bool) -> [u8; 16] {
    let mut r = [0u8; 16];
    r[2] = 0x02;
    r[3..7].copy_from_slice(&at.to_le_bytes());
    r[7] = 0x20;
    r[9] = 0x04;
    r[10] = 0x08;
    r[11] = model::psu_sensor(psu);
    r[12] = if deasserted { 0xEF } else { 0x6F };
    r[13] = 0x03;
    r[14] = 0xFF;
    r[15] = 0xFF;
    r
}

#[test]
fn a_supply_that_got_its_input_back_is_fine() {
    let mut s = clean();
    s.sel.extend(psu_event(1_796_820_000, 2, false));
    s.sel.extend(psu_event(1_796_820_009, 2, true));
    assert_eq!(found(&s), NONE);
    s.sel.extend(psu_event(1_796_830_000, 2, false));
    assert_eq!(found(&s), [(Part::Psu(2), Problem::NoInput)]);
}

#[test]
fn another_supplys_blip_does_not_clear_a_lost_one() {
    let mut s = clean();
    s.sel.extend(psu_event(1_796_820_000, 3, false));
    s.sel.extend(psu_event(1_796_821_000, 1, false));
    s.sel.extend(psu_event(1_796_821_004, 1, true));
    assert_eq!(found(&s), [(Part::Psu(3), Problem::NoInput)]);
}

#[test]
fn a_fan_is_judged_by_its_converted_reading_against_lower_critical() {
    let fan3 = model::fan_sensor(3);
    let set = |s: &mut Server, raw: Option<u8>| {
        for (n, reading) in s.readings.iter_mut() {
            if *n == fan3 {
                *reading = raw;
            }
        }
    };
    let mut s = clean();
    set(&mut s, Some(6));
    assert_eq!(found(&s), NONE, "600 RPM is under non-critical only");
    set(&mut s, Some(5));
    assert_eq!(found(&s), [(Part::Fan(3), Problem::FanStopped)]);
    set(&mut s, None);
    let d = diagnose::diagnose(&s);
    assert!(
        d.findings.is_empty(),
        "a reading the BMC missed is not a stopped fan"
    );
    assert_eq!(d.unreadable.len(), 1);
    assert!(d.unreadable[0].contains("Fan3"));
}

#[test]
fn a_drive_is_worn_by_its_warnings_and_media_errors_only() {
    let set = |s: &mut Server, at: usize, value: u128| {
        s.nvme[1].page[at..at + 16].copy_from_slice(&value.to_le_bytes());
    };
    let mut s = clean();
    set(&mut s, 176, 3_000);
    set(&mut s, 160, 9);
    assert_eq!(found(&s), NONE, "failed commands and a few media errors");
    s.nvme[1].page[0] = 0x02;
    assert_eq!(found(&s), NONE, "a hot drive is not a worn one");
    set(&mut s, 160, 10);
    assert_eq!(
        found(&s),
        [(Part::Drive("Bay 2".to_owned()), Problem::DriveWearing)]
    );
    set(&mut s, 160, 0);
    s.nvme[1].page[0] = 0x08;
    assert_eq!(
        found(&s),
        [(Part::Drive("Bay 2".to_owned()), Problem::DriveWearing)]
    );
    s.nvme[1].page[0] = 0;
    s.nvme[1].page[3] = 9;
    s.nvme[1].page[4] = 10;
    assert_eq!(
        found(&s),
        [(Part::Drive("Bay 2".to_owned()), Problem::DriveWearing)]
    );
    s.nvme[1].page.pop();
    let d = diagnose::diagnose(&s);
    assert!(d.findings.is_empty());
    assert_eq!(d.unreadable.len(), 1);
}

#[test]
fn only_xid_79_takes_a_gpu_off_the_bus() {
    let mut s = clean();
    s.kernel_log.push_str(&log_line(
        3.0,
        "r8169 0000:05:00.0 eth0: RTL8168h/8111h, (removed), XID 541, IRQ 57",
    ));
    for (k, code) in [13, 31, 43, 48, 94].iter().enumerate() {
        s.kernel_log.push_str(&log_line(
            10.0 + k as f64,
            &format!("NVRM: Xid (0000:3d:00): {code}, pid 4242"),
        ));
    }
    assert_eq!(found(&s), NONE);
    s.kernel_log
        .push_str(&log_line(99.0, "NVRM: Xid (0000:3d:00): 79, no pid"));
    assert_eq!(
        found(&s),
        [(Part::Gpu("GPU2".to_owned()), Problem::OffTheBus)]
    );
    // Gone from the bus without a line: the tree says so.
    let mut s = clean();
    s.pcie.retain(|d| d.address != "0000:bc:00.0");
    assert_eq!(
        found(&s),
        [(Part::Gpu("GPU4".to_owned()), Problem::OffTheBus)]
    );
}

fn set_link(s: &mut Server, address: &str, speed: &str, width: u8, aer: u64) {
    let d = s.pcie.iter_mut().find(|d| d.address == address).unwrap();
    for (name, text) in &mut d.files {
        match name.as_str() {
            "current_link_speed" => *text = format!("{speed}\n"),
            "current_link_width" => *text = format!("{width}\n"),
            "aer_dev_correctable" => {
                *text = format!(
                    "RxErr 0\nBadTLP {aer}\nBadDLLP 0\nRollover 0\nTimeout 0\nNonFatalErr 0\nCorrIntErr 0\nHeaderOF 0\nTOTAL_ERR_COR {aer}\n"
                )
            }
            _ => {}
        }
    }
}

#[test]
fn an_idle_gpu_may_slow_its_link_but_not_narrow_it() {
    let mut s = clean();
    set_link(&mut s, "0000:1b:00.0", "2.5 GT/s PCIe", 16, 0);
    s.nvidia_smi = gpus(&[8, 0, 0, 0]);
    assert_eq!(found(&s), NONE);
    s.nvidia_smi = gpus(&[0, 0, 0, 0]);
    assert_eq!(
        found(&s),
        [(Part::Card("GPU1".to_owned()), Problem::RiserSuspect)]
    );
    s.nvidia_smi = gpus(&[8, 0, 0, 0]);
    set_link(&mut s, "0000:1b:00.0", "2.5 GT/s PCIe", 8, 0);
    assert_eq!(
        found(&s),
        [(Part::Card("GPU1".to_owned()), Problem::NotSeated)]
    );
}

#[test]
fn a_riser_and_a_loose_card_are_told_apart() {
    let mut s = clean();
    set_link(&mut s, "0000:9c:00.0", "16.0 GT/s PCIe", 8, 1_200);
    set_link(&mut s, "0000:4b:00.0", "32.0 GT/s PCIe", 8, 0);
    set_link(&mut s, "0000:aa:00.0", "32.0 GT/s PCIe", 16, 5);
    assert_eq!(
        found(&s),
        [
            (Part::Card("GPU3".to_owned()), Problem::RiserSuspect),
            (Part::Card("NIC2".to_owned()), Problem::NotSeated),
        ]
    );
}

#[test]
fn the_riser_limits_are_reached_at_their_values() {
    // Narrow at full speed with exactly 100 corrected errors: the riser.
    let mut s = clean();
    set_link(&mut s, "0000:4b:00.0", "32.0 GT/s PCIe", 8, 100);
    assert_eq!(
        found(&s),
        [(Part::Card("NIC2".to_owned()), Problem::RiserSuspect)]
    );
    set_link(&mut s, "0000:4b:00.0", "32.0 GT/s PCIe", 8, 99);
    assert_eq!(
        found(&s),
        [(Part::Card("NIC2".to_owned()), Problem::NotSeated)]
    );
    // x8 at 32 GT/s, the card's full speed, with 1 200 errors.
    set_link(&mut s, "0000:4b:00.0", "32.0 GT/s PCIe", 8, 1_200);
    assert_eq!(
        found(&s),
        [(Part::Card("NIC2".to_owned()), Problem::RiserSuspect)]
    );
}

#[test]
fn a_gpu_at_p2_is_busy_and_its_slow_link_is_the_riser() {
    let mut s = clean();
    set_link(&mut s, "0000:1b:00.0", "2.5 GT/s PCIe", 16, 0);
    s.nvidia_smi = gpus(&[2, 0, 0, 0]);
    assert_eq!(
        found(&s),
        [(Part::Card("GPU1".to_owned()), Problem::RiserSuspect)]
    );
}

#[test]
fn the_diagnosis_never_reads_the_planter() {
    for file in ["src/diagnose.rs", "src/report.rs"] {
        let path = format!("{}/{file}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        for word in ["planted", "faults::", "Fault"] {
            assert!(!text.contains(word), "{file} mentions {word}");
        }
    }
}
