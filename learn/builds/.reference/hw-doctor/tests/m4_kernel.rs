//! Milestone 4: EDAC, machine checks, Xids and PCIe links.
//!
//! Run: `cargo test --test m4_kernel`

mod common;

use common::log_line;
use hwdoc::faults::Fault;
use hwdoc::fleet::{Fleet, PcieDevice};
use hwdoc::kernel;

#[test]
fn a_log_line_splits_into_time_and_text() {
    assert_eq!(
        kernel::split_line("[ 2104.331000] EDAC MC: Ver: 3.0.0"),
        Some((2104.331, "EDAC MC: Ver: 3.0.0"))
    );
    assert_eq!(
        kernel::split_line("[    0.000000] Linux"),
        Some((0.0, "Linux"))
    );
    assert_eq!(kernel::split_line("no time"), None);
}

#[test]
fn the_lessons_edac_line() {
    let e = kernel::parse_edac(
        "EDAC MC0: 1 CE on DIMM_B1 (csrow:0 channel:1 page:0x283 offset:0xce0 grain:8 syndrome:0x6ec3)",
    )
    .unwrap();
    assert_eq!((e.mc, e.count, e.uncorrectable), (0, 1, false));
    assert_eq!(e.label, "DIMM_B1");
    assert_eq!(e.message, None);
    assert_eq!(
        e.layers,
        [("csrow".to_owned(), 0), ("channel".to_owned(), 1)]
    );
    assert_eq!((e.page, e.offset, e.grain), (0x283, 0xce0, 8));
    assert_eq!(e.syndrome, Some(0x6ec3));
    assert_eq!(e.slot().as_deref(), Some("CPU1_DIMM_B1"));
}

#[test]
fn the_slot_comes_from_the_place_on_the_model_board() {
    let slot = |text: &str| kernel::parse_edac(text).unwrap().slot();
    // The lesson's question: MC1, row 3, channel 4.
    assert_eq!(
        slot("EDAC MC1: 2 CE on x (csrow:3 channel:4 page:0x1 offset:0x0 grain:8 syndrome:0x1)")
            .as_deref(),
        Some("CPU2_DIMM_E2")
    );
    // Its line 6: the label says C1, the place says C2.
    assert_eq!(
        slot("EDAC MC1: 1 UE on CPU2_DIMM_C1 (csrow:2 channel:2 page:0x91 offset:0x40 grain:8)")
            .as_deref(),
        Some("CPU2_DIMM_C2")
    );
    assert_eq!(
        slot("EDAC MC0: 1 CE on CPU1_DIMM_L2 (csrow:1 channel:11 page:0x1 offset:0x0 grain:8 syndrome:0x1)")
            .as_deref(),
        Some("CPU1_DIMM_L1")
    );
    // A driver with a slot layer.
    assert_eq!(
        slot("EDAC MC0: 1 CE on x (channel:0 slot:1 page:0x1 offset:0x0 grain:8 syndrome:0x1)")
            .as_deref(),
        Some("CPU1_DIMM_A2")
    );
}

#[test]
fn the_slot_is_found_through_the_device_locator() {
    let fleet = Fleet::generate(1);
    let s = &fleet.servers[0];
    let inventory = hwdoc::smbios::decode(&s.smbios_entry_point, &s.dmi_table).unwrap();
    let e = kernel::parse_edac(
        "EDAC MC1: 1 UE on CPU2_DIMM_C1 (csrow:2 channel:2 page:0x91 offset:0x40 grain:8)",
    )
    .unwrap();
    let device = kernel::locate(&e, &inventory.memory).unwrap();
    assert_eq!(device.device_locator.as_deref(), Some("CPU2_DIMM_C2"));
    assert_eq!(device.bank_locator.as_deref(), Some("P1_CHANNEL_C"));
    // Channel 12 would be M: the model board has no such slot.
    let nowhere = kernel::parse_edac(
        "EDAC MC0: 1 CE on x (csrow:0 channel:12 page:0x1 offset:0x0 grain:8 syndrome:0x1)",
    )
    .unwrap();
    assert_eq!(nowhere.slot().as_deref(), Some("CPU1_DIMM_M1"));
    assert!(kernel::locate(&nowhere, &inventory.memory).is_none());
}

#[test]
fn every_shape_of_edac_line_parses() {
    let ue = kernel::parse_edac(
        "EDAC MC1: 1 UE memory read error on CPU2_DIMM_C1 (csrow:2 channel:2 page:0x91 offset:0x40 grain:8)",
    )
    .unwrap();
    assert!(ue.uncorrectable);
    assert_eq!(ue.message.as_deref(), Some("memory read error"));
    assert_eq!(ue.label, "CPU2_DIMM_C1");
    assert_eq!(ue.syndrome, None);

    let unknown = kernel::parse_edac(
        "EDAC MC0: 1 CE memory read error on unknown memory ( page:0x1234 offset:0x0 grain:8 syndrome:0x0)",
    )
    .unwrap();
    assert_eq!(unknown.label, "unknown memory");
    assert!(unknown.layers.is_empty());
    assert_eq!(unknown.page, 0x1234);
    assert_eq!(unknown.slot(), None, "no place, no slot");

    let several = kernel::parse_edac(
        "EDAC MC0: 37 CE on CPU1_DIMM_A1 or CPU1_DIMM_A2 (csrow:1 channel:0 page:0x10 offset:0x8 grain:64 syndrome:0xff - bank 3 row 0x41)",
    )
    .unwrap();
    assert_eq!(several.count, 37);
    assert_eq!(several.label, "CPU1_DIMM_A1 or CPU1_DIMM_A2");
    assert_eq!(several.detail.as_deref(), Some("bank 3 row 0x41"));
    assert_eq!(several.syndrome, Some(0xff));
    assert_eq!(several.grain, 64);
    assert_eq!(several.slot().as_deref(), Some("CPU1_DIMM_A1"));

    for not in [
        "EDAC MC: Ver: 3.0.0",
        "EDAC MC0: Giving out device to module model_edac controller model_edac: DEV 0000:00:00.0 (INTERRUPT)",
        "EDAC MC0: many CE on x (page:0x1 offset:0x0 grain:8 syndrome:0x0)",
        "mce: [Hardware Error]: Machine check events logged",
    ] {
        assert_eq!(kernel::parse_edac(not), None, "{not}");
    }
}

#[test]
fn the_lessons_status_word() {
    let s = kernel::decode_status(0x8C00_0040_0000_00C1);
    assert!(s.valid && s.misc_valid && s.addr_valid);
    assert!(!s.overflow && !s.uncorrected && !s.enabled && !s.context_corrupt);
    assert_eq!(s.corrected_count, 1);
    assert_eq!(s.code, 0x00C1);
    assert_eq!(s.memory(), Some((0b100, 1)), "scrubbing, channel 1");
    let ue = kernel::decode_status(0xBC00_0000_0000_0093);
    assert!(ue.valid && ue.uncorrected && ue.enabled);
    assert!(!ue.overflow && !ue.context_corrupt);
    assert_eq!(ue.memory(), Some((0b001, 3)));
    assert!(kernel::decode_status(1 << 62).overflow);
    assert!(kernel::decode_status(1 << 57).context_corrupt);
    assert_eq!(kernel::decode_status(0x7FFF << 38).corrected_count, 0x7FFF);
    // Not a memory controller's code.
    assert_eq!(kernel::decode_status(0x0000_0000_0000_0005).memory(), None);
    assert_eq!(
        kernel::decode_status(0x0000_0000_0000_1095).memory(),
        Some((1, 5))
    );
    // The count is bits 52:38 and no more: bit 53 is outside it.
    assert_eq!(kernel::decode_status(1 << 53 | 1 << 38).corrected_count, 1);
    // 0E8Fh is 0000 1110 1000 1111: bit 11 set, a bus and interconnect
    // error (0000 1PPT RRRR IILL), not the memory controller's 000F 0000
    // 1MMM CCCC, though bit 7 is set.
    assert_eq!(kernel::decode_status(0x0E8F).memory(), None);
}

#[test]
fn the_address_line_may_come_after_a_rip_line() {
    // __print_mce() prints a RIP line between the first and the TSC line
    // when the machine check has an instruction pointer.
    let log = [
        log_line(5.0, "mce: [Hardware Error]: CPU 2: Machine Check Exception: 5 Bank 1: bd80000000100134"),
        log_line(5.0, "mce: [Hardware Error]: RIP 10:<ffffffffc0a1b2c3> {model_driver+0x123/0x456}"),
        log_line(5.0, "mce: [Hardware Error]: TSC 1c3b ADDR 1f00a40 MISC 86 "),
        log_line(5.0, "mce: [Hardware Error]: PROCESSOR 2:a10f11 TIME 1796893200 SOCKET 0 APIC 4 microcode aa000123"),
    ]
    .concat();
    let checks = kernel::machine_checks(&log);
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].addr, Some(0x1f0_0a40));
    assert_eq!(checks[0].socket, Some(0));
}

#[test]
fn machine_checks_gather_their_three_lines() {
    let log = [
        log_line(10.0, "mce: [Hardware Error]: CPU 70: Machine Check: 0 Bank 13: 8c000040000000c1"),
        log_line(
            10.0,
            "mce: [Hardware Error]: TSC 0 ADDR 283ce0 MISC 8c ",
        ),
        log_line(
            10.0,
            "mce: [Hardware Error]: PROCESSOR 2:a10f11 TIME 1796893200 SOCKET 1 APIC 8c microcode aa000123",
        ),
        log_line(11.0, "mce: [Hardware Error]: CPU 3: Machine Check Exception: 5 Bank 4: b200000000070f0f"),
        log_line(11.0, "mce: [Hardware Error]: TSC 0 "),
    ]
    .concat();
    let checks = kernel::machine_checks(&log);
    assert_eq!(checks.len(), 2);
    assert_eq!((checks[0].cpu, checks[0].bank), (70, 13));
    assert_eq!(checks[0].addr, Some(0x283ce0));
    assert_eq!(checks[0].socket, Some(1));
    assert_eq!(checks[0].status.corrected_count, 1);
    assert_eq!((checks[1].cpu, checks[1].bank), (3, 4));
    assert!(checks[1].status.uncorrected && checks[1].status.context_corrupt);
    assert_eq!((checks[1].addr, checks[1].socket), (None, None));
}

#[test]
fn xids_are_nvidias_alone() {
    let log = [
        log_line(3.96766, "r8169 0000:05:00.0 eth0: RTL8168h/8111h, (removed), XID 541, IRQ 57"),
        log_line(100.5, "NVRM: Xid (0000:9c:00): 79, pid='<unknown>', name=<unknown>, GPU has fallen off the bus."),
        log_line(200.25, "NVRM: Xid (0000:1b:00): 13, pid 4242"),
        log_line(300.0, "nvrm: xid (0000:3d:00): 48, pid 1"),
    ]
    .concat();
    let xids = kernel::xids(&log);
    assert_eq!(xids.len(), 2);
    assert_eq!(xids[0].address, "0000:9c:00");
    assert_eq!(xids[0].code, 79);
    assert_eq!(xids[0].at, 100.5);
    assert_eq!(xids[1].code, 13);
    // NVIDIA's pages also show the address after "PCI:".
    let pci = kernel::xids(&log_line(
        1.0,
        "NVRM: Xid (PCI:0000:9c:00): 79, pid='<unknown>', name=<unknown>, GPU has fallen off the bus.",
    ));
    assert_eq!(pci.len(), 1);
    assert_eq!(pci[0].address, "0000:9c:00");
    assert_eq!(pci[0].code, 79);
}

#[test]
fn link_speeds_compare_as_numbers() {
    assert_eq!(kernel::parse_speed("2.5 GT/s PCIe"), Some(25));
    assert_eq!(kernel::parse_speed("8.0 GT/s PCIe\n"), Some(80));
    assert_eq!(kernel::parse_speed("16.0 GT/s PCIe"), Some(160));
    assert_eq!(kernel::parse_speed("64.0 GT/s PCIe"), Some(640));
    assert_eq!(kernel::parse_speed("Unknown\n"), None);
    let device = |speed: &str, max: &str, width: u32| {
        PcieDevice {
        address: "0000:3d:00.0".to_owned(),
        files: vec![
            ("current_link_speed".to_owned(), format!("{speed}\n")),
            ("current_link_width".to_owned(), format!("{width}\n")),
            ("max_link_speed".to_owned(), format!("{max}\n")),
            ("max_link_width".to_owned(), "16\n".to_owned()),
            (
                "aer_dev_correctable".to_owned(),
                "RxErr 3\nBadTLP 400\nBadDLLP 0\nRollover 0\nTimeout 0\nNonFatalErr 0\nCorrIntErr 0\nHeaderOF 0\nTOTAL_ERR_COR 403\n".to_owned(),
            ),
        ],
    }
    };
    // "8.0" sorts after "16.0" as text; as a speed it is half.
    let slow = kernel::link(&device("8.0 GT/s PCIe", "16.0 GT/s PCIe", 16)).unwrap();
    assert!(slow.degraded(false));
    assert!(!slow.degraded(true), "an idle device may slow its link");
    let narrow = kernel::link(&device("16.0 GT/s PCIe", "16.0 GT/s PCIe", 8)).unwrap();
    assert!(narrow.degraded(false));
    assert!(narrow.degraded(true), "idle never narrows a link");
    let fine = kernel::link(&device("32.0 GT/s PCIe", "32.0 GT/s PCIe", 16)).unwrap();
    assert!(!fine.degraded(false));
    assert_eq!(fine.aer_total, 403);
    assert_eq!(fine.aer[1], ("BadTLP".to_owned(), 400));
    assert_eq!(fine.aer.len(), 8);
    let unknown = kernel::link(&device("Unknown", "32.0 GT/s PCIe", 16)).unwrap();
    assert!(!unknown.degraded(false), "an unknown speed is no evidence");
    // A maximum width of 255 is PCIE_LNK_WIDTH_UNKNOWN: the kernel could
    // not read the link's capability. x0 of x255 is not a narrow link.
    let mut d = device("Unknown", "Unknown", 0);
    for (name, text) in &mut d.files {
        if name == "max_link_width" {
            *text = "255\n".to_owned();
        }
    }
    let link = kernel::link(&d).unwrap();
    assert_eq!((link.width, link.max_width), (0, 255));
    assert!(!link.degraded(false));
}

#[test]
fn nvidia_smi_gives_each_gpus_state() {
    let text = "Attached GPUs : 2\nGPU 00000000:1B:00.0\n    Product Name : Model GPU 700W\n    Performance State : P8\nGPU 00000000:9C:00.0\n    Performance State                     : P0\n";
    let states = kernel::gpu_states(text);
    assert_eq!(
        states,
        [
            ("00000000:1B:00.0".to_owned(), 8),
            ("00000000:9C:00.0".to_owned(), 0)
        ]
    );
    assert_eq!(kernel::sysfs_address("00000000:1B:00.0"), "0000:1b:00.0");
}

#[test]
fn every_edac_line_of_a_failing_dimm_parses() {
    let (fleet, server, fault) =
        common::find_fault(1..50, |f| matches!(f, Fault::FailingDimm { .. })).unwrap();
    let Fault::FailingDimm { locator, .. } = fault else {
        unreachable!()
    };
    let log = &fleet.servers[server].kernel_log;
    let lines = log
        .lines()
        .filter(|l| l.contains("EDAC MC") && (l.contains(" CE ") || l.contains(" UE ")))
        .count();
    let errors = kernel::edac_errors(log);
    assert_eq!(errors.len(), lines);
    let here: Vec<_> = errors
        .iter()
        .filter(|e| e.slot().as_deref() == Some(locator.as_str()))
        .collect();
    assert!(here.len() >= 30);
    assert!(here.windows(2).all(|w| w[0].at <= w[1].at));
    let checks = kernel::machine_checks(log);
    assert!(checks.len() >= 3);
    assert!(checks.iter().all(|c| c.status.valid && c.addr.is_some()));
}

#[test]
fn a_planted_degraded_link_shows_in_sysfs() {
    let (fleet, server, fault) =
        common::find_fault(1..50, |f| matches!(f, Fault::DegradedLink { .. })).unwrap();
    let Fault::DegradedLink { slot, .. } = fault else {
        unreachable!()
    };
    let s = &fleet.servers[server];
    let address = hwdoc::model::slot_named(&slot).unwrap().address;
    let device = s.pcie.iter().find(|d| d.address == address).unwrap();
    let link = kernel::link(device).unwrap();
    assert_eq!((link.width, link.max_width), (8, 16));
    assert!(link.degraded(true));
    // The kernel's own line names the device that limits the link: the
    // port above the card, not the card.
    let line = s
        .kernel_log
        .lines()
        .find(|l| l.contains(&format!("pci {address}: ")) && l.contains("limited by"))
        .unwrap();
    let at = line.split(" link at ").nth(1).unwrap();
    assert!(!at.starts_with(address), "{line}");
    let healthy = Fleet::healthy(3);
    for s in &healthy.servers {
        for d in &s.pcie {
            let link = kernel::link(d).unwrap();
            assert!(!link.degraded(true), "{} {}", s.name, d.address);
        }
    }
}
