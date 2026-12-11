//! Lesson 8: reading hardware errors: memory, disks, GPUs.
//!
//! Its figures: eight EDAC lines on the model board, to be mapped to
//! slots through the board's type 17 Locators; three DIMMs over 60 days
//! under a replacement rule, from a seeded model; a fleet's SMART counts
//! under a policy of three rules, from a seeded model; and a node's PCIe
//! links, trained or not at their capability, with reseats, risers and a
//! spare slot.
//!
//! Sources, read in full on 10 December 2026: Linux v7.0's
//! `Documentation/admin-guide/RAS/main.rst`, `ABI/testing/sysfs-devices-edac`,
//! `ABI/testing/sysfs-memory-page-offline`, `arch/x86/x86_64/machinecheck.rst`,
//! `ABI/testing/sysfs-mce`, `arch/arm64/acpi_object_usage.rst`,
//! `firmware-guide/acpi/apei/output_format.rst`,
//! `ABI/testing/sysfs-bus-pci-devices-aer`, `PCI/pcieaer-howto.rst`,
//! `drivers/pci/pci-sysfs.c`, `pci.c`, `pci.h`, `probe.c`, `pcie/aer.c`,
//! `drivers/edac/edac_mc.c`, `drivers/acpi/apei/ghes.c`,
//! `drivers/firmware/efi/cper.c` and `include/linux/pci.h`; smartmontools
//! 7.5's `nvmeprint.cpp` and nvme-cli 2.16's `nvme-print-stdout.c`; rasdaemon v1.0.1 (its ChangeLog, README, man page,
//! `misc/rasdaemon.env` and the Python `ras-mc-ctl`); Intel's Software
//! Developer's Manual, volumes 3A to 3D (325384-093US, September 2026),
//! §18.3.2 and the compound-code tables, its text taken from the PDF's
//! compressed streams; DMTF DSP0134 3.10.0 (SMBIOS), §7.17 and §7.18, the
//! same way; Lenovo Press LP1711 (Jason Liu, updated 31 July 2025);
//! smartmontools' `smartctl.8.in` and `drivedb.h` at tag RELEASE_7_5; the
//! NVM Express Base Specification 2.0e (Figures 92, 95 and 212), from its
//! PDF; Pinheiro, Weber and Barroso, "Failure Trends in a Large Disk Drive
//! Population" (FAST '07), from its PDF; Backblaze's blog post "What
//! S.M.A.R.T. Hard Drive Errors Actually Tell Us About Failures", read
//! through WebFetch (its site refused curl), which quoted it (no date on the
//! page; its About box names Andy Klein; its charts sit under `/2016/10/`); NVIDIA's "GPU
//! Memory Error Management" (last updated 11 November 2026); DMTF's
//! `LogEntry.v1_22_0.json` in Redfish-Publications at tag 2026.2. Not
//! readable here: the smartmontools FAQ (a bot check), PCI-SIG's pages
//! (HTTP 403), AMD's APM volume 2 (404). The laptop output is Run 29 of
//! laptop-runs.md (10 December 2026). Every rate, count, label, fault and
//! threshold inside a figure that is not named as a source's is the model's.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![errors()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "herr-edac" => Box::new(Edac::new(spec)),
        "herr-dimm" => Box::new(Dimm::new(spec)),
        "herr-smart" => Box::new(Smart::new(spec)),
        "herr-pcie" => Box::new(Pcie::new(spec)),
        _ => return None,
    })
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" { "0".to_owned() } else { text }
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `part` of `whole` as a percentage.
#[allow(clippy::cast_precision_loss)]
fn share(part: usize, whole: usize) -> f64 {
    part as f64 * 100.0 / whole.max(1) as f64
}

/// GB/s each way of a PCIe link at `gts` GT/s over `width` lanes: 8b/10b
/// up to 5 GT/s, 128b/130b from 8 GT/s (the kernel's `PCIE_SPEED2MBS_ENC`).
fn link_gbs(gts: f64, width: u32) -> f64 {
    let code = if gts < 8.0 { 8.0 / 10.0 } else { 128.0 / 130.0 };
    gts * f64::from(width) * code / 8.0
}

/// A seeded generator (splitmix64), so that every run of a model is the
/// same run.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn step(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1), from the top 53 bits.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        (self.step() >> 11) as f64 / 9_007_199_254_740_992.0
    }
}

// ----------------------------------------------------------------------
// The lesson.

/// The worked machine-check status word of the text.
const MCI_STATUS: u64 = 0x8C00_0040_0000_00C1;
/// Two reads of one DIMM's `dimm_ce_count`, 36 hours apart.
const CE_READS: (u32, u32) = (4117, 4279);
const CE_HOURS: f64 = 36.0;
/// The first six bytes of a SMART / Health log in the spare question.
const HEALTH_BYTES: [u8; 6] = [0x05, 0x3e, 0x01, 0x08, 0x0a, 0x5f];
/// Pinheiro's share of failed drives with no count in the four strong
/// signals ("over 56%"), and with none in any parameter but temperature
/// ("over 36%"); Backblaze's shares of failed and of operational drives
/// with one of five counts above zero.
const PINHEIRO_SILENT: f64 = 0.56;
const PINHEIRO_ALL_SILENT: f64 = 0.36;
const BACKBLAZE_FAILED: f64 = 0.767;
const BACKBLAZE_OPERATIONAL: f64 = 0.042;

/// Check bits a Hamming code needs to point at one wrong bit among `data`
/// data bits and its own check bits.
#[cfg(test)]
fn hamming_bits(data: u32) -> u32 {
    (1..32)
        .find(|r| (1_u64 << r) > u64::from(data + r))
        .unwrap_or(32)
}

#[allow(clippy::too_many_lines)]
fn errors() -> Lesson {
    let ce_rate = f64::from(CE_READS.1 - CE_READS.0) / CE_HOURS * 24.0;
    let spare_used = 100 - u32::from(HEALTH_BYTES[3]);
    let kelvin = u16::from_le_bytes([HEALTH_BYTES[1], HEALTH_BYTES[2]]);
    let gen5 = link_gbs(32.0, 16);
    let down = link_gbs(16.0, 8);
    let lost = gen5 - down;
    #[allow(clippy::cast_precision_loss)]
    let fleet_failed = FLEET_FAILED as f64;
    let at_most = (fleet_failed * (1.0 - PINHEIRO_SILENT)).floor();

    // The DIMM model's numbers.
    let dimm = Dimm::new(&fig("herr-dimm"));
    let plain = dimm.sweep(false);
    let kept = dimm.sweep(true);
    let earliest = |s: &[(u32, usize, usize)]| s.iter().map(|t| t.2).min().unwrap_or(0);
    let lowest = |s: &[(u32, usize, usize)]| s.iter().map(|t| t.0).min().unwrap_or(0);
    let (first_plain, first_kept) = (earliest(&plain), earliest(&kept));
    let best_kept: Vec<_> = kept.iter().filter(|t| t.2 == first_kept).collect();
    let best_n = best_kept.first().map_or(0, |t| t.0);
    let best_w = (
        best_kept.iter().map(|t| t.1).min().unwrap_or(0),
        best_kept.iter().map(|t| t.1).max().unwrap_or(0),
    );
    let example = plain
        .iter()
        .find(|t| t.2 == first_plain)
        .copied()
        .unwrap_or((0, 0, 0));
    let any = dimm.replaced(1, 1, false);
    let day = |d: Option<usize>| d.unwrap_or(0);
    let ue = dimm.ue;

    // The SMART model's numbers.
    let smart = Smart::new(&fig("herr-smart"));
    let sata_good = smart.sweep(0);
    let nvme_good = smart.sweep(1);
    let sata_start = smart.tally(0, [0, 0, 0]);
    let nvme_start = smart.tally(1, [0, 0, 0]);
    let sata_example = smart.tally(0, [5, 3, 2]);
    let nvme_example = smart.tally(1, [2, 3, OFF]);
    let log_alone = smart.tally(1, [OFF, OFF, 0]);
    let log_healthy = log_alone.1;
    let healthy = FLEET - FLEET_FAILED;
    #[allow(clippy::cast_precision_loss)]
    let healthy_f = healthy as f64;
    let sata_rule1 = sata_good.iter().map(|s| s.0[0]).min().unwrap_or(OFF);
    let nvme_log_off = nvme_good.iter().all(|s| s.0[2] == OFF);
    let max_good = |s: &[([usize; 3], usize, usize)]| s.iter().map(|t| t.1).max().unwrap_or(0);

    Lesson::new("datacentre", "errors", "Reading hardware errors: memory, disks, GPUs", 55)
    .summary("Follow a hardware error from its record to the part: decode a machine-check status word, turn EDAC's counters and lines into a slot through SMBIOS type 17, set a DIMM replacement rule against a model of three DIMMs, read SATA SMART attributes and the NVMe health log as evidence with what Backblaze and Pinheiro found they predict, find a PCIe link trained below its capability and price it, and read the ECC and link sections of nvidia-smi.")
    .text(r##"
Lesson 7 ended: "Next: when something breaks." Something has. A job died, a node rebooted, a line in the log says "Hardware Error". This lesson follows such a report down to a part and a slot: a DIMM, a drive, a card, a GPU. *Failure: what breaks, how often, how to tell* gave the rates and *GPU health* the decisions; here is the hardware behind the signal, the bytes of its record, and which part to pull.

**Correctable and uncorrectable.** A **correctable error** (CE) is a wrong bit the hardware fixed on its way to the program: the program got the right data. An **uncorrectable error** (UE) was detected but could not be fixed: the data is lost, and whatever used it must be stopped, often the whole machine. The kernel's RAS guide (Linux v7.0, `Documentation/admin-guide/RAS/main.rst`): "With CE events only, the system can and will continue to operate as no data has been damaged yet."

**SECDED.** *Inside a server* showed that a DDR4 ECC DIMM, and a DDR5 9x4 RDIMM, carries 72 bits for 64 of data (most DDR5 RDIMMs carry 80, in two 40-bit subchannels). The extra 8 are a code. A Hamming code points at a wrong bit by its pattern of check bits, so r check bits must name every position of the 64 + r bits, or none: 2^r ≥ 64 + r + 1, and the smallest r is 7 (2^7 = 128 ≥ 72; 2^6 = 64 is less than 71). One more parity bit over the whole word tells one wrong bit from two: **single error correction, double error detection**, 7 + 1 = 8 bits. Three wrong bits can fool it: the parity says "one", and unless the check bits point at no position at all, the decoder flips a bit that was right.

**What server memory adds.** A DRAM chip on a DIMM delivers 4 or 8 bits of each word (an x4 or x8 chip). When a chip dies, every word it touches has 4 bad bits or more: far beyond SECDED. Server memory controllers correct a whole x4 chip's share; x8 chips and 9x4 DDR5 modules get less. Lenovo's guide to the RAS features of its ThinkSystem Intel servers (Lenovo Press LP1711, by Jason Liu, updated 31 July 2025) calls this **SDDC**; its table lists "SDDC +1, Adaptive DDDC (ADDDC) (MR) +1" and "SDDC, Adaptive Data Correction (ADC) (SR)", and its prose gives the first to Platinum and Gold processors and the second to Silver and Bronze. It draws on Intel for the adaptive kind: ADDDC "is deployed at runtime to dynamically map out the failing DRAM device and continue to provide SDDC ECC coverage on the DIMM", and "cache line ECC continues to cover single DRAM (x4) error detection and apply a correction algorithm to the nibble". The kernel names the same idea otherwise: a DIMM whose `dimm_edac_mode` is `S4ECD4ED` "would mean a Chipkill with x4 DRAM" (its EDAC sysfs ABI), and the UEFI error records' memory error types, as the kernel's APEI output lists them (`cper.c`), include "single-symbol chipkill ECC" and "multi-symbol chipkill ECC". *Inside a server* met its limit in Lenovo's SR665 V3 guide: SDDC is "Not supported with 9x4 RDIMMs".

**Patrol scrubbing.** A CE is found when its word is read. A word nobody reads can gather a second bad bit and become a UE. So the controller reads all of memory in the background and writes corrected words back; in LP1711's table, "Scrubbing DRAM location can prevent accumulation of single-bit errors turning it into uncorrected error."
"##)
    .text(r##"
**Who sees it first: x86.** The processor reports through its **machine-check architecture** (MCA). The kernel's machine-check page (v7.0): "Uncorrected errors typically cause a machine check (often with panic), corrected ones cause a machine check log entry", and "Machine checks are organized in banks (normally associated with a hardware subsystem) and subevents in a bank. The exact meaning of the banks and subevent is CPU specific." Intel's *Software Developer's Manual*, volume 3 (325384-093US, September 2026), §18.3.2: "Each error-reporting register bank can contain the IA32_MCi_CTL, IA32_MCi_STATUS, IA32_MCi_ADDR, and IA32_MCi_MISC MSRs. The number of reporting banks is indicated by bits [7:0] of IA32_MCG_CAP MSR (address 0179H)." The record is the 64-bit `IA32_MCi_STATUS` (§18.3.2.2):

- bit 63, **VAL**: "the information within the IA32_MCi_STATUS register is valid";
- bit 62, **OVER**: "a machine-check error occurred while the results of a previous error were still in the error-reporting register bank";
- bit 61, **UC**: "the processor did not or was not able to correct the error condition";
- bit 60, **EN**: "the error was enabled by the associated EEj bit of the IA32_MCi_CTL register";
- bits 59 and 58, **MISCV** and **ADDRV**: MCi_MISC holds more, and MCi_ADDR "contains the address where the error occurred";
- bit 57, **PCC**: "the state of the processor might have been corrupted";
- bits 52 to 38: the corrected error count;
- bits 15 to 0: the MCA error code. For the memory controller it is the compound code `000F 0000 1MMM CCCC`, in which Intel's tables give MMM = 100B for memory scrubbing and CCCC the channel number.

On Linux each bank has a control file under `/sys/devices/system/machinecheck/machinecheckN/`, a mask of which of its events are reported (`ABI/testing/sysfs-mce`), and corrected errors are polled every `check_interval`; the errors themselves reach the kernel log and the trace events.

**On Arm.** Errors come from error nodes of the **Arm RAS architecture**, which the firmware lists in its AEST table ("This table informs the OS of any error nodes in the system that are compliant with the Arm RAS architecture", the kernel's `arm64/acpi_object_usage.rst`). Or **firmware first**: the firmware handles the error and hands the kernel a record through ACPI's APEI, as a HEST "type 9 (Generic Hardware Error Source)"; the same page: "Firmware first error handling is possible if and only if Trusted Firmware is being used on arm64". The kernel prints such a record ("APEI uses printk as hardware error reporting interface") as `[Hardware Error]: Hardware error from APEI Generic Hardware Error Source: 0`, then `event severity:` and a `section_type: memory error` section that names node, card, module, bank, device, row and column (`ghes.c`, `cper.c`; the older `output_format.rst` shows a different header).
"##)
    .multi(
        "mcistatus",
        &format!("A server's IA32_MC8_STATUS reads 0x{MCI_STATUS:016X}. Which hold? (Bit 0 is the least significant.)"),
        &[
            "The register holds a valid error.",
            "The processor corrected the error.",
            "IA32_MC8_ADDR holds the error's address.",
            "An earlier error in this bank was overwritten.",
            "It is a memory controller error found by scrubbing, on channel 1.",
            "The processor's state may be corrupt.",
        ],
        &[0, 1, 2, 4],
        "The first, second, third and fifth. The top byte, 0x8C, is 1000 1100: bits 63 (VAL), 59 (MISCV) and 58 (ADDRV) are set; 62 (OVER), 61 (UC), 60 (EN) and 57 (PCC) are clear. A valid error, corrected, with its address in MCi_ADDR and more in MCi_MISC, no overflow, the processor's state intact. The 0x40 in the fourth byte from the top is bit 38, the lowest bit of the corrected error count: one error. The low 16 bits, 0x00C1 = 0000 0000 1100 0001, fit `000F 0000 1MMM CCCC` with MMM = 100, memory scrubbing, and CCCC = 0001, channel 1: the patrol scrubber found a bad bit on channel 1 and fixed it.\n\nWhich socket's controller bank 8 is, and which DIMM the address falls in, the status word does not say: the bank's meaning is CPU specific, and the address must go through the platform's own map. That is what EDAC adds, next. The tempting \"overwritten\" reads the 0x8 as bit 62; it is bit 63.",
    )
    .hint("Write 0x8C as bits: 1000 1100. Bit 63 is the leftmost.")
    .text(r##"
**What Linux makes of it: EDAC.** The kernel's **EDAC** subsystem (Error Detection And Correction) has a driver per memory controller that turns these reports into counts per DIMM under `/sys/devices/system/edac/mc/`. main.rst's tree: per controller `mcX`, files such as `ce_count`, `ue_count` and `ce_noinfo_count`; per DIMM, `dimmY/` with `dimm_ce_count`, `dimm_ue_count`, `dimm_label`, `dimm_location`, `dimm_mem_type` and `dimm_edac_mode`. The ABI on `dimm_ce_count`: "CEs provide early indications that a DIMM is beginning to fail. This count field should be monitored for non-zero values". The counts run from when the driver loaded, or from the last write to `reset_counters`. node_exporter's `edac` collector (*Metrics, logs and alerts*) reads these files.

On this course's server, a virtual machine, on 10 December 2026 (excerpted; `...` marks lines left out):

```
$ ls -R /sys/devices/system/edac
/sys/devices/system/edac:
mc
power
uevent

/sys/devices/system/edac/mc:
power
subsystem
uevent
...
$ dmesg
dmesg: read kernel buffer failed: Operation not permitted
$ ls /sys/devices/system/machinecheck
ls: cannot access '/sys/devices/system/machinecheck': No such file or directory
```

An `mc` with no `mc0`: the EDAC core is present (its `mc` directory exists), and no memory controller has registered with it. An Arm machine has no x86 machine-check banks, and an ordinary user may not read the kernel's log. The laptops are no better off, for another reason. On all three (Run 29) `mc` holds no controller either, and `sudo dmidecode -t 16` says why: `Error Correction Type: None`, which is byte 06h of the SMBIOS type 16 record holding 03h, "None", in DSP0134 3.10.0's table of error correction types (05h is "Single-bit ECC", 06h "Multi-bit ECC"). Laptop memory has no check bits to report. laptopone has `edac_mce_amd` loaded and its log says `EDAC MC: Ver: 3.0.0` and `MCE: In-kernel MCE decoding enabled.`: ready for errors its memory cannot report. So every EDAC line and count below is in the shapes the kernel documents and prints, with the model's numbers.
"##)
    .number(
        "cerate",
        "A server's `dimm_ce_count` for one DIMM read 4 117 at 06:00 on Monday and 4 279 at 18:00 on Tuesday, with no reset between. How many CEs a day is it gaining?",
        ce_rate,
        "a day",
        &format!(
            "{}. {} − {} = {} CEs in {} hours, from Monday 06:00 to Tuesday 18:00: {} an hour, {} a day. Against a site rule of, say, 100 a day it is over the line.\n\nThe tempting {} takes the difference for one day's worth; {} divides by two days. A rate needs the time between the two reads, and the counters are only as old as the driver's load or the last `reset_counters`. Nor does a count per DIMM say whether the errors come from one weak cell or a whole failing chip: the figures below separate them.",
            tidy(ce_rate, 0),
            CE_READS.1,
            CE_READS.0,
            CE_READS.1 - CE_READS.0,
            tidy(CE_HOURS, 0),
            tidy(f64::from(CE_READS.1 - CE_READS.0) / CE_HOURS, 1),
            tidy(ce_rate, 0),
            CE_READS.1 - CE_READS.0,
            tidy(f64::from(CE_READS.1 - CE_READS.0) / 2.0, 0),
        ),
    )
    .hint("Difference of the counts, over the hours between the reads, times 24.")
    .text(r##"
**From a line to a slot.** A driver that sees an error also logs a line. main.rst documents this shape:

```
EDAC MC0: CE page 0x283, offset 0xce0, grain 8, syndrome 0x6ec3, row 0, channel 1 "DIMM_B1": amd76x_edac
```

main.rst's example is in an older format; a v7.0 kernel prints `EDAC MC0: 1 CE on DIMM_B1 (csrow:0 channel:1 page:0x283 offset:0xce0 grain:8 syndrome:0x6ec3)`: count, type, label, then the place and the page (`edac_mc.c`). main.rst's table names the parts both carry: the memory controller (`MC0`), the error type (`CE`), the memory page and the offset in it, the grain ("The byte granularity or resolution of the error"), the syndrome, the row and the channel, the "DIMM label, if set prior", and a driver's own message. The label is not the hardware's: it is the string in `dimm_label`, and whoever set it (driver, firmware or a labels file) can be wrong. The ABI: the file "allows this DIMM to have a label assigned to it. With this label in the module, when errors occur the output can provide the DIMM label in the system log. This becomes vital for panic events to isolate the cause of the UE event."

The right string is printed on the board beside the slot, and the firmware describes each slot in an SMBIOS **type 17** record (DSP0134 3.10.0, Table 75). Its **Device Locator** (offset 10h, a string number) is "the string that identifies the physically-labeled socket or board position where the memory device is located" (the example: "SIMM 3"), and its **Bank Locator** (11h) "the physically labeled bank" ("Bank 0" or "A"). Offsets 08h and 0Ah are Total Width and Data Width, words in bits, little-endian: 72 is `48 00`, 64 is `40 00`; "If there are no error-correction bits, this value should be equal to Data Width." laptopone's two modules read `Locator: DIMM 0` with `Bank Locator: P0 CHANNEL A` and `P0 CHANNEL B`: there the bank locator carries the channel. main.rst warns that the firmware's names are not always the board's: "it is not uncommon that systems with different labels on their system's board to use exactly the same BIOS, meaning that the labels provided by the BIOS won't match the real ones." rasdaemon's `ras-mc-ctl dimm --register-labels` ("Load Motherboard DIMM labels into EDAC driver.") writes labels from a file per motherboard (`ras/dimm_labels.db` and `ras/dimm_labels.d` under its configuration folder): a file a person wrote, and can get wrong.

Row and channel give the slot. main.rst's table for two channels with two dual-ranked DIMMs each: `csrow0` and `csrow1` are the two ranks of the first slots, `DIMM_A0` and `DIMM_B0`; `csrow2` and `csrow3` those of the second, `DIMM_A1` and `DIMM_B1`; "Slots labeled `A` are channel 0 in this example. Slots labeled `B` are channel 1."

**The model board.** For the rest of the lesson the course's model server, labelled as the model labels it (no vendor's board): two sockets, `MC0` for socket 1 and `MC1` for socket 2; 12 channels a socket, 0 to 11, lettered A to L; two slots a channel, dual-ranked DIMMs, so rows 0 and 1 are slot 1 and rows 2 and 3 slot 2; and the silkscreen, which the type 17 Device Locators repeat, reads `CPU<socket>_DIMM_<letter><slot>`. `MC0`, row 0, channel 0 is `CPU1_DIMM_A1`. The model's driver numbers a controller's DIMMs channel × 2 + slot − 1, so `CPU1_DIMM_A1` is `mc0/dimm0`.
"##)
    .word(
        "slot",
        "On the model board, a line from `MC1` gives `row 3, channel 4`, and nobody has set its label. Which slot do you open? Give its Locator.",
        &["CPU2_DIMM_E2", "CPU2 DIMM E2", "CPU2-DIMM-E2"],
        "`CPU2_DIMM_E2`. `MC1` is the second controller, socket 2 (`MC0` is socket 1). Channel 4 is the fifth letter, E, because channel 0 is A. Row 3 is the second rank of the second slot: rows 0 and 1 are slot 1's two ranks and rows 2 and 3 slot 2's, so the slot is 3 ÷ 2 rounded down, plus 1: slot 2.\n\nThe tempting `CPU2_DIMM_D2` counts channel 4 as the fourth letter; `CPU1_DIMM_E2` takes `MC1` for socket 1; `CPU2_DIMM_E4` takes the row for the slot. On a real board the map comes from its manual and its type 17 records; this one is the model's, for this lesson.",
    )
    .hint("Socket = MC + 1; letter = A + channel; slot = row ÷ 2 (rounded down) + 1.")
    .figure(
        fig("herr-edac"),
        "Eight lines from the model server's kernel log, shortened to the parts both formats carry: controller, type (one UE among the CEs: the model's), row, channel and label. Below them, the board as its type 17 Device Locators name the slots: socket, channel letter, slot. Press a line to see its DIMM's sysfs files, which EDAC keeps by place (`mcX/dimmY`, with Y = channel × 2 + slot − 1); press a slot to mark it for opening; the switch marks the line you have pressed as one whose label disagrees with where its row and channel put it. Every line, label and count is the model's.",
    )
    .goal(
        "opened",
        "Mark the slot to open first, and the one line whose label disagrees with the place its controller, row and channel give.",
        fig("herr-edac"),
        "open=CPU2_DIMM_C2&doubt=6",
        "Open `CPU2_DIMM_C2`; line 6 disagrees. Line 6 is `MC1 UE row 2 ch 2 \"CPU2_DIMM_C1\"`: `MC1` is socket 2, channel 2 is the third letter, C, and row 2 is the first rank of slot 2, so the error is in `CPU2_DIMM_C2`, whatever the label says. Its sysfs directory goes by place too: `mc1/dimm5` (channel 2 × 2 + 2 − 1) has `dimm_ue_count` 1, and its `dimm_label` reads `CPU2_DIMM_C1`: whoever wrote the labels file put C1 on two DIMMs. Lines 2, 4 and 7 come from the real C1, rows 0 and 1, and their label is right.\n\nThe UE is the one to act on: the DRAM study in *Failure* quotes \"a single uncorrectable error is considered serious enough to replace\" the DIMM. C1's 37 CEs are a question for a replacement rule, the next figure. Going by the label, a technician pulls C1, the DIMM that is merely noisy, and closes the server with the DIMM that lost data still in it. After the swap, fix the labels file, so the next line tells the truth.",
    )
    .hint("For each line work out the Locator from MC, row and channel, and compare it with the label in quotes. Then find the line that matters most.")
    .text(r##"
**When to replace a DIMM.** *Failure* has the field numbers. Its DRAM study is Schroeder, Pinheiro and Weber, "DRAM Errors in the Wild" (SIGMETRICS 2009), on Google's fleet over 2.5 years: per year, 32.2% of machines and 8.2% of DIMMs saw a correctable error, and 1.29% of machines and 0.22% of DIMMs an uncorrectable one (its Table 1); the errors were "dominated by hard errors, rather than soft errors"; and "20% of the machines with errors make up more than 90% of all observed errors for that platform". Those are shares of a fleet: they say how errors gather in a few machines, not what one DIMM will do next. main.rst is careful in the same way: CEs "**can** but must not necessarily be a predictor of future UE events", yet "preventive maintenance and proactive part replacement of memory modules exhibiting CEs can reduce the likelihood of the dreaded UE events and system panics". So a site writes a rule: replace a DIMM whose CEs pass a count within a window, before it goes uncorrectable.

Not every climbing count needs a new DIMM. A single weak cell, one bit that has gone bad for good, is corrected every time it is read, and all its CEs fall in one page. The kernel can retire that page: an address written to `/sys/devices/system/memory/soft_offline_page` makes it soft-offline the page "by moving the contents elsewhere or dropping it if possible", after which the page is "placed on the bad page list and never be reused"; `hard_offline_page` instead may drop the page by "killing any owner" (sysfs-memory-page-offline). rasdaemon does it by rule: v1.0.1's `misc/rasdaemon.env` ships `PAGE_CE_REFRESH_CYCLE="24h"`, `PAGE_CE_THRESHOLD="50"` and `PAGE_CE_ACTION="soft"` ("try to soft-offline page without killing any processes"). A failing chip spreads its errors over many pages, and offlining them one by one does not stop it.

rasdaemon records the kernel's RAS trace events in a database; its tool is `ras-mc-ctl`. Its 1.0.0 replaced the Perl tool with Python 3, and in v1.0.1 (28 November 2026) the old top-level options sit under subcommands: `ras-mc-ctl dimm --error-count` ("Display corrected and uncorrected DIMM error counts."), `ras-mc-ctl dimm --print-labels`, `ras-mc-ctl database --summary` ("Display table-aware event summaries.") and `ras-mc-ctl database --errors` ("Display detailed error records (the default)."). Its help's own example, `ras-mc-ctl database --count --table mc_event --corrected --group-by label --order-by count:desc`, counts CEs per label: per label, so a wrong label moves them to the wrong slot. **Not run**: rasdaemon is on none of the laptops, and nothing may be installed.
"##)
    .figure(
        fig("herr-dimm"),
        &format!(
            "Three DIMMs over {DAYS} days, from a seeded model: a **healthy** one with a stray CE now and then; a **weak cell** that from day {WEAK_ON} is read and corrected 60 to 99 times a day, all in one page; and a **failing** chip whose CEs start on day {FAIL_ON} and grow by about 16% a day, spread over many pages. The model's rule for the UE: the failing DIMM has its first on the first day its CEs reach {UE_AT}. Your rule: a DIMM is replaced at the end of the first day on which its CEs over the last *window* days reach the *threshold*. With **page offlining** on, the model offlines the weak cell's page on the first day it reaches rasdaemon's default of {PAGE_LIMIT} in 24 hours, and its CEs stop; the failing chip's pages never reach {PAGE_LIMIT} each. Bars are CEs a day on a logarithmic scale, faint after a replacement (what would have come). Every number is the model's."
        ),
    )
    .goal(
        "rule",
        "Find a rule that replaces the failing DIMM before its first UE and keeps the other two.",
        fig("herr-dimm"),
        "rule=1",
        &format!(
            "One rule that works: {} CEs in {} replaces the failing DIMM on day {}, {} days before its first UE on day {ue}. Without page offlining, {} of the {} settings work, every one with a threshold of at least {}, and none replaces the failing DIMM before day {first_plain}: the threshold must stay above what the weak cell makes in the window, 60 to 99 a day, and the failing chip passes that rate only {} days before its UE. With offlining on, {} settings work, with thresholds down to {}; the earliest, {best_n} CEs in {} to {} days, replaces it on day {first_kept}, {} days ahead. Once the kernel has retired the weak cell's page, the rule may sit lower and look further back.\n\n\"Any CE\", where the figure starts, replaces the healthy DIMM on day {} for its first stray error and the weak cell on day {}, and the failing one on day {}: early, at the price of two good DIMMs. In this model the healthy DIMM's noise is at most {} in a day, {} in 7 days and {} in 14. None of this forecasts a real DIMM: the three shapes are the model's, and the field studies in *Failure* describe fleets, not one DIMM's path.",
            example.0,
            counted(example.1, "day", "days"),
            example.2,
            ue - example.2,
            plain.len(),
            CE_STOPS.len() * 14,
            lowest(&plain),
            ue - first_plain,
            kept.len(),
            lowest(&kept),
            best_w.0,
            best_w.1,
            ue - first_kept,
            day(any[0]),
            day(any[1]),
            day(any[2]),
            most_in(&dimm.healthy, 1),
            most_in(&dimm.healthy, 7),
            most_in(&dimm.healthy, 14),
        ),
    )
    .hint("Start from a threshold above the weak cell's daily count with a window of one day, then try page offlining.")
    .text(r##"
**Disks: SATA attributes.** A SATA drive keeps its own counters, the SMART attributes, and `smartctl -A` prints them. Its man page (smartmontools, tag RELEASE_7_5) explains the columns. Each attribute has a raw value and a "Normalized" one: "Each vendor uses their own algorithm to convert this "Raw" value to a "Normalized" value in the range from 1 to 254." "If the Normalized value is **less than or equal to** the Threshold value, then the Attribute is said to have failed", and "the fact that an Attribute is of type 'Pre-fail' does **not** mean that your disk is about to fail!" Above all: "starting with ATA/ATAPI-4, revision 4, the meaning of these Attribute fields has been made entirely vendor-specific", and "Solid-state drives use different meanings for some of the attributes. In this case the attribute name printed by smartctl is incorrect unless the drive is already in the smartmontools drive database."

The five that operators watch, by the database's default names (`drivedb.h`, same tag), all printed raw: **5** `Reallocated_Sector_Ct`, **187** `Reported_Uncorrect`, **188** `Command_Timeout`, **197** `Current_Pending_Sector`, **198** `Offline_Uncorrectable`. Pinheiro's paper (below) says what a reallocation is: "When the drive's logic believes that a sector is damaged (typically as a result of recurring soft errors or a hard error) it can remap the faulty sector number to a new physical sector drawn from a pool of spares." It calls the suspects "probational": drives "put suspect bad sectors "on probation" until they either fail permanently and are reallocated or continue to work without problems". That 197 counts those is my reading of its name.

laptoptwo's SATA SSD, Run 29 (excerpted):

```
$ sudo -n smartctl -a /dev/sda
...
Model Family:     Crucial/Micron Client SSDs
Device Model:     Micron_1100_MTFDDAV256TBN
...
SMART overall-health self-assessment test result: PASSED
...
ID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE
  5 Reallocate_NAND_Blk_Cnt 0x0032   100   100   010    Old_age   Always       -       0
...
187 Reported_Uncorrect      0x0032   100   100   000    Old_age   Always       -       0
...
197 Current_Pending_ECC_Cnt 0x0032   100   100   000    Old_age   Always       -       0
198 Offline_Uncorrectable   0x0030   100   100   000    Old_age   Offline      -       0
199 UDMA_CRC_Error_Count    0x0032   100   100   000    Old_age   Always       -       24
...
```

The same numbers, other names: the database entry "Crucial/Micron Client SSDs" renames 5 `Reallocate_NAND_Blk_Cnt` and 197 `Current_Pending_ECC_Cnt`, blocks of flash rather than sectors; 188 is not there at all. The one non-zero error count is 199, `UDMA_CRC_Error_Count` in the defaults: by its name, transfers over the link that failed their checksum. My reading: the cable or connector, not the flash; the drive passed.
"##)
    .text(r##"
**NVMe: the health log as evidence.** *Disks and flash* read Available Spare, its threshold and Percentage Used from the SMART / Health log (Log Page 02h; NVM Express Base 2.0e, §5.16.1.3, Figure 212). Three more of its fields are evidence of trouble:

- **Critical Warning** (byte 0): one bit per warning, "multiple bits may be set". Bit 0, the spare below its threshold; bit 1, a temperature past a threshold; bit 2, reliability "degraded due to significant media related errors or any internal error that degrades NVM subsystem reliability"; bit 3, the media "has been placed in read only mode".
- **Media and Data Integrity Errors** (bytes 175:160): "the number of occurrences where the controller detected an unrecovered data integrity error. Errors such as uncorrectable ECC, CRC checksum failure, or LBA tag mismatch are included in this field."
- **Number of Error Information Log Entries** (bytes 191:176): "the number of Error Information log Entries over the life of the controller": commands that failed, for any reason.

laptopone's drive, an Intel SSDPEKNU512GZ, Run 29: `Critical Warning: 0x00`, `Available Spare: 100%`, `Percentage Used: 7%`, `Media and Data Integrity Errors: 0`, `Error Information Log Entries: 0`. laptopthree's Samsung (excerpted):

```
$ sudo -n smartctl -a /dev/nvme0
...
Critical Warning:                   0x00
...
Available Spare:                    100%
Available Spare Threshold:          10%
Percentage Used:                    3%
...
Media and Data Integrity Errors:    0
Error Information Log Entries:      2,072
...
Error Information (NVMe Log 0x01, 16 of 64 entries)
Num   ErrCount  SQId   CmdId  Status  PELoc          LBA  NSID    VS  Message
  0       2072     0  0x000c  0x4004      -            0     0     -  Invalid Field in Command
...
$ sudo -n nvme error-log /dev/nvme0 | head -40
...
error_count	: 2072
...
status_field	: 0x2002 (Invalid Field in Command: A reserved coded value or an unsupported value in a defined field)
phase_tag	: 0
...
```

2 072 failed commands and no media error: the last was a command the drive did not accept, on the admin queue (`SQId 0`). My reading: some program asked it for something it lacks; the count says nothing about the flash. The two tools print one status two ways. In the completion entry (Base 2.0e, Figure 92) bit 16 is the Phase Tag and bits 31:17 the Status, so a 16-bit read of the upper half holds the status shifted left once with the phase tag in bit 0: 0x2002 × 2 + 0 = 0x4004. smartctl prints the log's 16-bit field as stored, and nvme-cli shifts it right once and shows the phase tag apart (smartmontools 7.5's `nvmeprint.cpp`, nvme-cli 2.16's `nvme-print-stdout.c`); 0x2002 is Invalid Field in Command with the More bit set, not Do Not Retry.
"##)
    .number(
        "spare",
        "A drive's SMART / Health log begins, as a hex dump shows it, `05 3e 01 08 0a 5f`. Byte 3 is Available Spare and byte 4 its threshold. How many percentage points of its spare has the drive used?",
        f64::from(spare_used),
        "points",
        &format!(
            "{spare_used}. Byte 3 is 0x08: {}% of the spare is left, so {spare_used} points are used (it starts at 100%). Byte 4, 0x0a, is the threshold, {}%: the spare is below it, so Critical Warning, byte 0, has bit 0 set; its value 0x05 also sets bit 2, reliability degraded. Bytes 1 and 2 are the Composite Temperature, a little-endian word (*How bits move*): 0x{kelvin:04x} = {kelvin} K, about {} °C. Byte 5, 0x5f = {}, is Percentage Used, the vendor's estimate of endurance used up.\n\nThe tempting {} reads byte 5, a different field (*Disks and flash*); the tempting {} is what is left. Two critical warnings, the spare below its threshold and reliability degraded: copy the data off and replace the drive now.",
            HEALTH_BYTES[3],
            HEALTH_BYTES[4],
            tidy(f64::from(kelvin) - 273.15, 0),
            HEALTH_BYTES[5],
            HEALTH_BYTES[5],
            HEALTH_BYTES[3],
        ),
    )
    .hint("0x08 is the percentage left.")
    .text(r##"
**What SMART can predict.** Two studies, each read in full here:

- Pinheiro, Weber and Barroso, "Failure Trends in a Large Disk Drive Population" (FAST '07): "More than one hundred thousand disk drives", "a combination of serial and parallel ATA consumer-grade hard disk drives" across Google's services, "put into production in or after 2001", watched over "a nine-month observation window". About 9% had reallocations. §3.5.1: "After the first scan error, drives are 39 times more likely to fail within 60 days than drives without scan errors"; §3.5.2: after their first reallocation, "over 14 times". And §3.5.6, the limit: "Out of all failed drives, over 56% of them have no count in any of the four strong SMART signals, namely scan errors, reallocation count, offline reallocation, and probational count. In other words, models based only on those signals can never predict more than half of the failed drives." With every other parameter but temperature added (its Figure 14), "over 36% of all failed drives had zero counts on all variables".
- Backblaze's blog, "What S.M.A.R.T. Hard Drive Errors Actually Tell Us About Failures" (the page shows no date; its About box names Andy Klein, and its charts sit under `/2016/10/`), on SMART 5, 187, 188, 197 and 198 of "the 67,814 hard drives" "we have spinning in our Sacramento data center", recorded once a day: "Operational drives with one or more of our five SMART stats greater than zero: 4.2%." "Failed drives with one or more of our five SMART stats greater than zero: 76.7%." "That means that 23.3% of failed drives showed no warning from the SMART stats we record." The post gives no period for these shares.

Two fleets, different drives, years and attributes: their numbers do not combine into one. They agree on the lesson: a rising count is a reason to act, and a clean record is no promise.
"##)
    .number(
        "atmost",
        &format!("The next figure's model fleet has {} drives, of which {FLEET_FAILED} fail in a year. If Pinheiro's finding held for it, at most how many of the {FLEET_FAILED} could a model built on the four strong signals catch?", grouped(FLEET as u128)),
        at_most,
        "drives",
        &format!(
            "{}. \"Over 56%\" of failed drives had no count in any of the four, so a model on them catches fewer than 44%: 0.44 × {FLEET_FAILED} = {}, at most {} drives. With every parameter but temperature, \"over 36%\" still showed nothing: at most 64%, {} drives.\n\nBackblaze's shares, applied to the same fleet as if they held for it, would flag 76.7% of the failures, {}, and 4.2% of the {} healthy drives, {}: more good drives pulled than failing ones caught. The tempting {} multiplies by 56%, the share no rule can catch. These are limits from other fleets; the model's own silent share is its own, as the figure shows.",
            tidy(at_most, 0),
            tidy(fleet_failed * (1.0 - PINHEIRO_SILENT), 1),
            tidy(at_most, 0),
            tidy((fleet_failed * (1.0 - PINHEIRO_ALL_SILENT)).floor(), 0),
            tidy(fleet_failed * BACKBLAZE_FAILED, 0),
            grouped(healthy as u128),
            tidy(healthy_f * BACKBLAZE_OPERATIONAL, 0),
            tidy(fleet_failed * PINHEIRO_SILENT, 0),
        ),
    )
    .hint("What share of failures shows at least one of the four signals?")
    .figure(
        fig("herr-smart"),
        &format!(
            "A fleet of {} drives over a year, from a seeded model: {FLEET_FAILED} fail. For each drive, its highest monthly reading of three counts: on SATA, attributes 5, 197 and 187; on NVMe, media and data integrity errors, spare used (100 minus Available Spare) and error information log entries. The model's: each failing drive has a {}% chance of failing without any warning on the first two rules (and on 187); a failing drive that warns has counts from 1 to 999; healthy drives sometimes have small counts (a healthy SATA drive has an 8% chance of a few reallocations; Pinheiro found \"About 9%\" of his drives with any); and every drive, failing or not, has a 40% chance of logged failed commands, from 1 to 9 999, like laptopthree's 2 072. A drive is pulled when any rule fires; a rule set to off never fires. In each strip, failing drives are drawn above the line and healthy ones below, by value; the accent line is the rule's threshold, and everything right of it is pulled.",
            grouped(FLEET as u128),
            tidy(SILENT * 100.0, 0),
        ),
    )
    .goal(
        "policy",
        "Write a policy, on SATA or NVMe drives, that catches more than half of the failures and pulls fewer than 5% of the healthy drives.",
        fig("herr-smart"),
        "good=1",
        &format!(
            "On SATA, {} of the 3 375 policies (15 stops for each of three rules) do it; for example 5 ≥ 20, 197 ≥ 5 and 187 ≥ 3 catch {} of {FLEET_FAILED} and pull {} of {}. Every one of them has rule 1 at {} or more: with all three at 1, where the figure starts, the healthy drives' few reallocations pull {} ({}%) while catching {}. On NVMe only {} do, {}; media errors ≥ 3 with spare used ≥ 5 catch {} and pull {}. The error log alone at 1 flags {} of the {FLEET_FAILED} failures and {} of the {} healthy drives, {}% and {}%: a count as common among healthy drives as among failing ones says nothing, as laptopthree's 2 072 failed commands said nothing about its flash.\n\nWhy no policy catches all: {} of the SATA failures and {} of the NVMe ones read 0 on every rule: the model gives a failing drive a {}% chance of no warning on its first two counts, and no threshold catches a drive that shows nothing. The most any SATA policy catches is {}, and the most a passing one catches is {}; on NVMe a passing policy catches at most {}, while the start, every rule at 1, catches {} and pulls {} healthy drives. Pinheiro's 56% and Backblaze's 23.3% are the field's silent shares; the model's is its own.",
            sata_good.len(),
            sata_example.0,
            sata_example.1,
            grouped(healthy as u128),
            SMART_STOPS[sata_rule1.min(OFF - 1)],
            sata_start.1,
            tidy(share(sata_start.1, healthy), 1),
            sata_start.0,
            nvme_good.len(),
            if nvme_log_off { "every one with the error-log rule off" } else { "some with the error-log rule on" },
            nvme_example.0,
            nvme_example.1,
            log_alone.0,
            log_healthy,
            grouped(healthy as u128),
            tidy(share(log_alone.0, FLEET_FAILED), 0),
            tidy(share(log_healthy, healthy), 0),
            smart.silent(0),
            smart.silent(1),
            tidy(SILENT * 100.0, 0),
            FLEET_FAILED - smart.silent(0),
            max_good(&sata_good),
            max_good(&nvme_good),
            nvme_start.0,
            nvme_start.1,
        ),
    )
    .hint("Raise each threshold until the healthy bars below it are gone, and watch how many failing ones stay to its right. On NVMe, ask whether the third count tells failing from healthy at all.")
    .text(r##"
**PCIe: errors on the link.** A PCIe link checks every packet and resends a bad one; each end counts what it saw. The kernel's AER driver (Advanced Error Reporting) gathers the counts, and sysfs keeps them per device: `aer_dev_correctable`, `aer_dev_nonfatal`, `aer_dev_fatal`, and on a root port `aer_rootport_total_err_cor` and its siblings (`ABI/testing/sysfs-bus-pci-devices-aer`, v7.0). The AER guide (`pcieaer-howto.rst`): "Correctable errors pose no impacts on the functionality of the interface. The PCIe protocol can recover without any software intervention or any loss of data." A correctable count is a symptom, not damage; one that climbs on one link marks a marginal link. Two warnings. The ABI: "if an endpoint is causing problems, the AER counters may increment at its link partner (e.g. root port) because the errors may be "seen" / reported by the link partner and not the problematic endpoint itself (which may report all counters as 0 as it never saw any problems)": read both ends. And the guide: "Linux does not handle AER events unless the firmware grants AER control to the OS via the ACPI _OSC method."

On this server, all 24 devices that have the file:

```
$ grep . /sys/bus/pci/devices/0000:00:03.0/aer_dev_correctable
RxErr 0
BadTLP 0
BadDLLP 0
Rollover 0
Timeout 0
NonFatalErr 0
CorrIntErr 0
HeaderOF 0
TOTAL_ERR_COR 0
$ grep -h TOTAL_ERR_COR /sys/bus/pci/devices/*/aer_dev_correctable | sort | uniq -c
     24 TOTAL_ERR_COR 0
```

The laptops' are all 0 as well, and mean different things. laptopone's firmware handed AER to Linux (`_OSC: OS now controls [PCIeHotplug PME AER PCIeCapability]`), and so did laptoptwo's (`[AER PCIeCapability LTR DPC]`, then `AER: enabled with IRQ 123`). laptopthree's log says `_OSC: platform does not support [AER]`: Linux does not handle AER there, so its zeros count only what the firmware chooses to pass on through APEI, if anything.

**A link trained below its capability.** `max_link_speed` and `max_link_width` say what the device can do; `current_link_speed` and `current_link_width` what its link trained at (`drivers/pci/pci-sysfs.c` reads the first from the device's link capabilities, the second from its link status). A Gen 5 x16 card at Gen 4 x8 is a card not fully seated, a damaged riser or cable, or a slot wired narrower than the card. The kernel says so itself when a device "is constrained by the fabric" (`pcie_report_downtraining()` in `probe.c`). laptopone, Run 29:

```
$ sudo -n dmesg | grep -i "PCIe bandwidth"
[    0.381594] pci 0000:01:00.0: 63.008 Gb/s available PCIe bandwidth, limited by 8.0 GT/s PCIe x8 link at 0000:00:01.1 (capable of 252.048 Gb/s with 16.0 GT/s PCIe x16 link)
```

The arithmetic is *Inside a server*'s, in the kernel's integer table (`PCIE_SPEED2MBS_ENC` in `pci.h`, megabits a second a lane): 8 GT/s × 128/130 is 7 876, × 8 lanes = 63 008; 16 GT/s gives 15 753, × 16 = 252 048. And the line names where the limit is: `0000:00:01.1`, the port above the GPU, which reads `now 8.0 GT/s PCIe x8, max 8.0 GT/s PCIe x8`. *Inside a server* left open why this GPU runs at x8; this settles the width: the port it hangs from has only eight lanes, so the laptop was built that way and nothing is loose. A current below the maximum is not always a fault either: laptoptwo's MX150 read `now 2.5 GT/s PCIe x4, max 8.0 GT/s PCIe x4`, and `nvidia-smi --help-query-gpu` says of the current generation and width, "These may be reduced when the GPU is not in use." It was idle, in `P8`. Judge a link under load.
"##)
    .about(
        "lost",
        "A Gen 5 x16 GPU (32 GT/s) has trained at 16 GT/s x8. How many GB/s each way has it lost?",
        lost,
        0.05,
        "GB/s",
        &format!(
            "{} GB/s. Gen 5 x16: 32 × 16 × 128/130 ÷ 8 = {} GB/s each way; 16 GT/s x8: 16 × 8 × 128/130 ÷ 8 = {}. It keeps a quarter: half the lanes at half the rate. In the kernel's line the same link would read {} Gb/s available, \"capable of {} Gb/s\" (15 753 × 8 and 31 507 × 16 from `PCIE_SPEED2MBS_ENC`).\n\nThe tempting {} halves only once, the width or the speed. The tempting {} forgets that a transfer is a bit, not a byte.",
            tidy(lost, 2),
            tidy(gen5, 2),
            tidy(down, 2),
            tidy(15_753.0 * 8.0 / 1000.0, 3),
            tidy(31_507.0 * 16.0 / 1000.0, 3),
            tidy(gen5 / 2.0, 2),
            tidy(lost * 8.0, 2),
        ),
    )
    .hint("GT/s × lanes × 128/130 ÷ 8 for each, then subtract.")
    .text(r##"
**GPUs.** *GPU health* read Xids and decided what to do; here are the records beside them. `nvidia-smi -q` has the memory sections `ECC Mode`, `ECC Errors` (volatile, since the driver loaded, and aggregate; SRAM and DRAM, correctable and uncorrectable), `Retired Pages` and `Remapped Rows`. Which of the last two a GPU uses is in NVIDIA's "GPU Memory Error Management" (last updated 11 November 2026), as *GPU health* read it: row remapping on GA100, GA10x, Ada AD10x, GH100 and GB10x, "a replacement for the page retirement scheme used in prior generation GPUs"; page retirement "Supported a maximum of 64 retirements for the frame buffer", remapping "up to 512". laptopone's GeForce, Run 29, has none of it (excerpted):

```
$ nvidia-smi -q
...
    ECC Mode
        Current                                        : N/A
        Pending                                        : N/A
    ECC Errors
        Volatile
...
            DRAM Correctable                           : N/A
            DRAM Uncorrectable                         : N/A
...
    Retired Pages
        Single Bit ECC                                 : N/A
        Double Bit ECC                                 : N/A
        Pending Page Blacklist                         : N/A
    Remapped Rows                                      : N/A
```

Its `PCI` section is the link again, from the GPU's side:

```
        GPU Link Info
            PCIe Generation
                Max                                    : 3
                Current                                : 3
                Device Current                         : 3
                Device Max                             : 4
                Host Max                               : 3
            Link Width
                Max                                    : 16x
                Current                                : 8x
...
        Replays Since Reset                            : 0
```

`Device Max` 4 against `Host Max` 3: the GPU could run Gen 4, the port above it only Gen 3 (`pcie.link.gen.hostmax`: "The maximum PCI-E link generation supported by the root port corresponding to this GPU"), so `Max` is 3, as the kernel's line said with 8 GT/s.

A GPU that drops off entirely is Xid 79, "GPU has fallen off the bus" (*GPU health*): the driver "finds that the GPU is not accessible". Reads of a device that does not answer come back as all ones; the kernel's `include/linux/pci.h` (v7.0): "Reading from a device that doesn't respond typically returns ~0. A successful read from a device may also return ~0, so you need additional information to reliably identify errors." In my reading, `lspci` then shows it missing or reading `ff`s; the driver cannot use it until it is reset, often only by a power cycle.

**One event, several clocks.** The same fault lands in several records. The kernel stamps its ring buffer in seconds since boot, `[    0.381594]` above; the journal adds the host's wall clock; a BMC's System Event Log (lesson 6) is stamped by the BMC's own clock; and Redfish's `LogEntry` (schema LogEntry v1_22_0, in DMTF's 2026.2 bundle) has two times, `Created`, "The date and time when the log entry was created", and `EventTimestamp`, "The date and time when the event occurred". An entry that is an IPMI SEL record has `EntryType` `SEL`, with `SensorType`, `SensorNumber`, `EntryCode` and `GeneratorId` carrying the record's fields. How far two honest clocks can disagree in print, from Run 29, all within a minute of 05:16 UTC: laptopone's `smartctl` printed `Local Time is: Thu Dec 10 06:16:36 2026 CET`, laptoptwo's `Local Time is: Thu Dec 10 05:16:52 2026 UTC`, and laptopthree's `Local Time is: Thu Dec 10 06:16:55 2026 CET`: the same minute in two zones. To join records into one event, turn every stamp into UTC, know each clock's offset, and match on what the records share (a PCI address, a DIMM, a drive) rather than on a time alone.
"##)
    .figure(
        fig("herr-pcie"),
        "The model server's PCIe devices, as sysfs would show them: four GPUs, each on its own riser; four NICs and four NVMe drives; all Gen 5 (32 GT/s), the cards x16 and the drives x4; and a spare x16 slot on a riser known to be good. Each row gives the maximum and current speed and width, GB/s each way at 128/130, and the device's correctable AER count over the model's week. Pick a device (or press its row), then reseat it, swap its riser (GPUs, or a card in the spare slot), or move a card to the spare slot and back; every action takes the node out of service once. The model's faults and rules: one card is not fully seated and trains at half its width with no errors; one riser is damaged, and a Gen 5 x16 card on it trains at 16 GT/s x8 and logs corrected errors; an idle GPU's link drops to 2.5 GT/s at full width, which is no fault. The figure counts a link as healthy at its full width, and at its full speed unless the device is idle.",
    )
    .goal(
        "retrain",
        "Bring every link to health, with every card back in its own slot.",
        fig("herr-pcie"),
        "fixed=1",
        &format!(
            "Two links were down, for two reasons. **GPU 3** trained at 16 GT/s x8 with {} corrected errors: in the model, reseating it changes nothing; in the spare slot it trains at 32 GT/s x16, so the card is good and its riser is the fault; a new riser fixes it at home. **NIC 2** trained at 32 GT/s x8 with no errors: half its lanes never made contact, and reseating fixes it (it has no riser to swap). The shortest fix is two actions, a riser for GPU 3 and a reseat for NIC 2; the figure's test finds no shorter one and no other pair. GPU 1 at 2.5 GT/s x16 is idle, as laptoptwo's MX150 was at `P8`, and needs nothing; NIC 3's {} corrected errors in a week are, by the AER guide, no impact.\n\nGPU 3 had lost {} of its {} GB/s each way, three quarters; NIC 2 {}, half. A real riser's fault is found the same way: move the card to a known-good slot, and if it trains there, the slot's path is the suspect.",
            grouped(u128::from(AER_BAD)),
            AER_FEW,
            tidy(lost, 2),
            tidy(gen5, 2),
            tidy(gen5 - link_gbs(32.0, 8), 2),
        ),
    )
    .hint("Width short with no errors, and width and speed short with many errors, are different faults. Try the cheap action first, and use the spare slot to tell a card from its slot.")
    .text(r##"
**What you can do now**

- Decode an `IA32_MCi_STATUS` word into valid, corrected, address and error code, and say what EDAC, rasdaemon and APEI each add on top of it.
- Turn a `dimm_ce_count` into a rate, and an EDAC line's controller, row and channel into the slot to open, checking its label against the board's type 17 Locators.
- Write a DIMM replacement rule that beats the first UE, and know when offlining a page is the answer instead.
- Read SATA attributes and the NVMe health log as evidence, knowing that attribute names are vendor-specific and how much the studies say SMART can and cannot predict.
- Find a down-trained PCIe link in sysfs, in `lspci` or in the kernel's own line, price it in GB/s, and tell a loose card from a bad riser and from an idle link.
- Read `nvidia-smi -q`'s ECC, retirement and link sections, and line one event up across the kernel log, the SEL and Redfish.

Next: the hall itself.
"##)
}

// ----------------------------------------------------------------------
// herr-edac: eight lines, a board, and the slot to open.

/// One line of the model's kernel log.
#[derive(Clone, Copy, Debug)]
struct EdacLine {
    mc: u8,
    ue: bool,
    row: u8,
    channel: u8,
    label: &'static str,
}

impl EdacLine {
    /// Slot index on its channel: rows 0 and 1 are slot 0, 2 and 3 slot 1.
    fn slot(self) -> u8 {
        self.row / 2
    }

    /// EDAC's DIMM number on its controller, in the model's numbering.
    fn dimm(self) -> u8 {
        self.channel * 2 + self.slot()
    }

    /// The Locator its controller, row and channel give.
    #[cfg(test)]
    fn place(self) -> String {
        locator(self.mc, self.channel, self.slot())
    }

    #[cfg(test)]
    fn agrees(self) -> bool {
        self.place() == self.label
    }

    /// Its DIMM's `dimm_ce_count` and `dimm_ue_count` in the model.
    fn counts(self) -> (u32, u32) {
        EDAC_COUNTS
            .iter()
            .find(|c| c.0 == self.mc && c.1 == self.dimm())
            .map_or((0, 0), |c| (c.2, c.3))
    }

    /// The line as the figure prints it, numbered `n`.
    fn short(self, n: usize) -> String {
        format!(
            "{n} MC{} {} row {} ch {} \"{}\"",
            self.mc,
            if self.ue { "UE" } else { "CE" },
            self.row,
            self.channel,
            self.label
        )
    }
}

const fn line(mc: u8, ue: bool, row: u8, channel: u8, label: &'static str) -> EdacLine {
    EdacLine {
        mc,
        ue,
        row,
        channel,
        label,
    }
}

/// The model's eight lines, in the order they were logged.
const EDAC_LINES: [EdacLine; 8] = [
    line(0, false, 0, 3, "CPU1_DIMM_D1"),
    line(1, false, 0, 2, "CPU2_DIMM_C1"),
    line(1, false, 2, 5, "CPU2_DIMM_F2"),
    line(1, false, 1, 2, "CPU2_DIMM_C1"),
    line(0, false, 1, 3, "CPU1_DIMM_D1"),
    line(1, true, 2, 2, "CPU2_DIMM_C1"),
    line(1, false, 0, 2, "CPU2_DIMM_C1"),
    line(0, false, 3, 7, "CPU1_DIMM_H2"),
];

/// The model's sysfs counts: controller, DIMM, CEs, UEs.
const EDAC_COUNTS: [(u8, u8, u32, u32); 5] = [
    (0, 6, 14, 0),
    (1, 4, 37, 0),
    (1, 11, 1, 0),
    (1, 5, 0, 1),
    (0, 15, 3, 0),
];

/// The silkscreen name of socket `mc` + 1, channel `channel`, slot
/// `slot` + 1 on the model board.
fn locator(mc: u8, channel: u8, slot: u8) -> String {
    format!(
        "CPU{}_DIMM_{}{}",
        mc + 1,
        char::from(b'A' + channel),
        slot + 1
    )
}

/// The line pressed, the line marked as disagreeing, and the slot marked
/// to open (controller, channel, slot index).
#[derive(Clone, Debug)]
pub struct Edac {
    chosen: Option<usize>,
    doubt: Option<usize>,
    open: Option<(u8, u8, u8)>,
}

impl Edac {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            chosen: None,
            doubt: None,
            open: None,
        }
    }

    fn open_name(&self) -> Option<String> {
        self.open.map(|(mc, ch, slot)| locator(mc, ch, slot))
    }
}

impl Figure for Edac {
    fn size(&self) -> (u32, u32) {
        (400, 310)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((4.0, 13.0), "lf-small lf-bold", "Kernel log (the model's)");
        for (i, l) in EDAC_LINES.iter().enumerate() {
            let y = 30.0 + i as f64 * 15.0;
            let class = match (self.chosen == Some(i), self.doubt == Some(i)) {
                (true, true) => "lf-fill-warn lf-chosen",
                (false, true) => "lf-fill-warn",
                (true, false) => "lf-box lf-chosen",
                (false, false) => "lf-box",
            };
            let text = l.short(i + 1);
            svg.hit(&format!("l:{}", i + 1), &format!("Line {text}"), |s| {
                s.rect((2.0, y - 11.0, 396.0, 14.0), 2.0, class);
                s.text((8.0, y), "lf-tiny lf-mono", &text);
            });
        }
        match self.chosen.map(|i| EDAC_LINES[i]) {
            Some(l) => {
                let (ce, ue) = l.counts();
                svg.text(
                    (4.0, 164.0),
                    "lf-tiny lf-mono",
                    &format!("mc{}/dimm{}: dimm_label {}", l.mc, l.dimm(), l.label),
                );
                svg.text(
                    (4.0, 177.0),
                    "lf-tiny lf-mono",
                    &format!("dimm_ce_count {ce}, dimm_ue_count {ue}"),
                );
            }
            None => {
                svg.text(
                    (4.0, 164.0),
                    "lf-tiny lf-muted",
                    "Press a line to read its DIMM's sysfs files.",
                );
            }
        }
        svg.text(
            (4.0, 196.0),
            "lf-tiny lf-bold",
            "Type 17 Locators: CPU<n>_DIMM_<letter><slot>",
        );
        for mc in 0..2_u8 {
            let top = 204.0 + f64::from(mc) * 46.0;
            svg.text(
                (4.0, top + 19.0),
                "lf-tiny lf-bold",
                &format!("CPU{}", mc + 1),
            );
            for ch in 0..12_u8 {
                let x = 40.0 + f64::from(ch) * 29.6;
                for slot in 0..2_u8 {
                    let y = top + f64::from(slot) * 18.0;
                    let name = locator(mc, ch, slot);
                    let class = if self.open == Some((mc, ch, slot)) {
                        "lf-fill-bad lf-chosen"
                    } else {
                        "lf-bit"
                    };
                    svg.hit(
                        &format!("s:{mc}:{ch}:{slot}"),
                        &format!("Slot {name}"),
                        |s| {
                            s.rect((x + 1.0, y, 27.0, 15.0), 2.0, class);
                            s.text(
                                (x + 14.5, y + 11.0),
                                "lf-tiny lf-mid",
                                &format!("{}{}", char::from(b'A' + ch), slot + 1),
                            );
                        },
                    );
                }
            }
        }
        svg.text(
            (4.0, 304.0),
            "lf-tiny lf-muted",
            &format!(
                "To open: {}. Disagreeing line: {}.",
                self.open_name().unwrap_or_else(|| "none".to_owned()),
                self.doubt
                    .map_or_else(|| "none".to_owned(), |i| (i + 1).to_string())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![toggle(
            "doubt",
            "The pressed line's label disagrees",
            self.doubt.is_some() && self.doubt == self.chosen,
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(n) = action.hit("l:").and_then(|t| t.parse::<usize>().ok())
            && (1..=EDAC_LINES.len()).contains(&n)
        {
            self.chosen = Some(n - 1);
        }
        if let Some(rest) = action.hit("s:") {
            let parts: Vec<u8> = rest.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [mc, ch, slot] = parts[..]
                && mc < 2
                && ch < 12
                && slot < 2
            {
                let here = Some((mc, ch, slot));
                self.open = if self.open == here { None } else { here };
            }
        }
        if action.pressed() == Some("doubt")
            && let Some(i) = self.chosen
        {
            self.doubt = if self.doubt == Some(i) { None } else { Some(i) };
        }
    }

    fn readout(&self) -> String {
        let chosen = self.chosen.map_or_else(
            || "No line is pressed".to_owned(),
            |i| {
                let l = EDAC_LINES[i];
                format!(
                    "Line {} is pressed (MC{} {} row {} channel {}, labelled {})",
                    i + 1,
                    l.mc,
                    if l.ue { "UE" } else { "CE" },
                    l.row,
                    l.channel,
                    l.label
                )
            },
        );
        format!(
            "{chosen}; the slot marked to open is {}, and the line marked as disagreeing is {}.",
            self.open_name().unwrap_or_else(|| "none".to_owned()),
            self.doubt
                .map_or_else(|| "none".to_owned(), |i| (i + 1).to_string())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "open" => self.open_name().is_some_and(|n| n == want),
            "doubt" => want
                .parse::<usize>()
                .is_ok_and(|n| self.doubt.is_some_and(|d| d + 1 == n)),
            _ => false,
        })
    }
}

// ----------------------------------------------------------------------
// herr-dimm: three DIMMs and a replacement rule.

const DAYS: usize = 60;
/// The day the weak cell starts, rasdaemon's page threshold, the day the
/// failing chip starts, and the daily count of its first UE.
const WEAK_ON: usize = 9;
const PAGE_LIMIT: u32 = 50;
const FAIL_ON: usize = 18;
const UE_AT: u32 = 300;
/// The thresholds the slider stops at.
const CE_STOPS: [u32; 18] = [
    1, 2, 3, 5, 10, 20, 30, 50, 75, 100, 150, 200, 300, 500, 750, 1000, 1500, 2000,
];
/// The top of the bars' logarithmic scale.
const LOG_TOP: f64 = 2000.0;

/// The healthy DIMM: a stray CE on about one day in twenty.
fn healthy_days() -> [u32; DAYS] {
    let mut rng = Rng(0x5EED_0001);
    let mut out = [0; DAYS];
    for day in &mut out {
        let u = rng.unit();
        *day = if u < 0.005 {
            2
        } else if u < 0.05 {
            1
        } else {
            0
        };
    }
    out
}

/// The weak cell: 60 to 99 a day from `WEAK_ON`, or with its page
/// offlined, `PAGE_LIMIT` on that day and none after.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn weak_days(offline: bool) -> [u32; DAYS] {
    let mut rng = Rng(0x5EED_0002);
    let mut out = [0; DAYS];
    for (i, day) in out.iter_mut().enumerate() {
        let u = rng.unit();
        let d = i + 1;
        if d < WEAK_ON {
            continue;
        }
        *day = if !offline {
            60 + (u * 40.0) as u32
        } else if d == WEAK_ON {
            PAGE_LIMIT
        } else {
            0
        };
    }
    out
}

/// The failing chip: from `FAIL_ON`, a base of 2 CEs growing 16% a day,
/// times 0.75 to 1.25; and the day of its first UE.
fn failing_days() -> ([u32; DAYS], Option<usize>) {
    let mut rng = Rng(0x5EED_0003);
    let mut out = [0; DAYS];
    let mut ue = None;
    let mut base: u64 = 200;
    for (i, day) in out.iter_mut().enumerate() {
        let x = rng.step();
        let d = i + 1;
        if d < FAIL_ON {
            continue;
        }
        let c = base * (75 + x % 51) / 10_000;
        base = base * 116 / 100;
        *day = u32::try_from(c).unwrap_or(u32::MAX);
        if ue.is_none() && *day >= UE_AT {
            ue = Some(d);
        }
    }
    (out, ue)
}

/// The first day on which the CEs of the last `window` days reach `n`.
fn fires(days: &[u32; DAYS], n: u32, window: usize) -> Option<usize> {
    (1..=DAYS).find(|&d| days[d.saturating_sub(window)..d].iter().sum::<u32>() >= n)
}

/// The most CEs in any `window` days.
fn most_in(days: &[u32; DAYS], window: usize) -> u32 {
    (1..=DAYS)
        .map(|d| days[d.saturating_sub(window)..d].iter().sum::<u32>())
        .max()
        .unwrap_or(0)
}

/// The rule (a threshold stop, a window in days, page offlining) and the
/// three DIMMs' days.
#[derive(Clone, Debug)]
pub struct Dimm {
    stop: usize,
    window: usize,
    offline: bool,
    healthy: [u32; DAYS],
    weak: [u32; DAYS],
    weak_off: [u32; DAYS],
    failing: [u32; DAYS],
    ue: usize,
}

impl Dimm {
    pub fn new(spec: &FigureSpec) -> Self {
        let n = spec.number("n", 1.0);
        let (failing, ue) = failing_days();
        Self {
            stop: CE_STOPS
                .iter()
                .position(|&t| f64::from(t) >= n)
                .unwrap_or(CE_STOPS.len() - 1),
            window: stop(spec.number("w", 1.0), 1, 14) as usize,
            offline: spec.flag("offline"),
            healthy: healthy_days(),
            weak: weak_days(false),
            weak_off: weak_days(true),
            failing,
            ue: ue.unwrap_or(DAYS + 1),
        }
    }

    /// The day each DIMM is replaced on: healthy, weak, failing.
    fn replaced(&self, n: u32, window: usize, offline: bool) -> [Option<usize>; 3] {
        let weak = if offline { &self.weak_off } else { &self.weak };
        [
            fires(&self.healthy, n, window),
            fires(weak, n, window),
            fires(&self.failing, n, window),
        ]
    }

    fn works_with(&self, n: u32, window: usize, offline: bool) -> bool {
        let [healthy, weak, failing] = self.replaced(n, window, offline);
        healthy.is_none() && weak.is_none() && failing.is_some_and(|d| d < self.ue)
    }

    fn works(&self) -> bool {
        self.works_with(CE_STOPS[self.stop], self.window, self.offline)
    }

    /// Every rule that works: threshold, window, and the day the failing
    /// DIMM goes.
    fn sweep(&self, offline: bool) -> Vec<(u32, usize, usize)> {
        let mut out = Vec::new();
        for &n in &CE_STOPS {
            for w in 1..=14 {
                if let [None, None, Some(d)] = self.replaced(n, w, offline)
                    && d < self.ue
                {
                    out.push((n, w, d));
                }
            }
        }
        out
    }

    fn failing_words(&self, gone: Option<usize>) -> String {
        match gone {
            Some(d) if d < self.ue => format!(
                "replaced on day {d}, {} before its first UE on day {}",
                counted(self.ue - d, "day", "days"),
                self.ue
            ),
            Some(d) => format!("replaced on day {d}, after its first UE on day {}", self.ue),
            None => format!("never replaced, with its first UE on day {}", self.ue),
        }
    }
}

impl Figure for Dimm {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = CE_STOPS[self.stop];
        let gone = self.replaced(n, self.window, self.offline);
        svg.text(
            (4.0, 13.0),
            "lf-small lf-bold",
            &format!(
                "Rule: {} in {}{}",
                counted(n as usize, "CE", "CEs"),
                counted(self.window, "day", "days"),
                if self.offline {
                    ", page offlining on"
                } else {
                    ""
                }
            ),
        );
        let weak = if self.offline {
            &self.weak_off
        } else {
            &self.weak
        };
        let rows = [
            ("Healthy DIMM", &self.healthy, gone[0]),
            ("Weak cell", weak, gone[1]),
            ("Failing chip", &self.failing, gone[2]),
        ];
        let dx = 392.0 / DAYS as f64;
        let height = |c: u32| 40.0 * (1.0 + f64::from(c)).ln() / (1.0 + LOG_TOP).ln();
        for (r, (name, days, when)) in rows.iter().enumerate() {
            let top = 24.0 + r as f64 * 88.0;
            let base = top + 58.0;
            svg.text((4.0, top + 10.0), "lf-small lf-bold", name);
            svg.line((4.0, base), (396.0, base), "lf-rule");
            for (i, &c) in days.iter().enumerate() {
                if c == 0 {
                    continue;
                }
                let d = i + 1;
                let class = if r == 2 && d == self.ue && !when.is_some_and(|g| g < self.ue) {
                    "lf-fill-bad"
                } else if when.is_some_and(|g| d > g) {
                    "lf-soft"
                } else {
                    "lf-c1"
                };
                let h = height(c).max(1.5);
                svg.rect(
                    (4.0 + i as f64 * dx + 0.5, base - h, dx - 1.0, h),
                    0.0,
                    class,
                );
            }
            if let Some(g) = when {
                let x = 4.0 + *g as f64 * dx;
                svg.line((x, top + 14.0), (x, base + 2.0), "lf-accent-line");
            }
            let total: u32 = days.iter().sum();
            let words = match (r, when) {
                (0, None) => format!(
                    "Kept: {} in {DAYS} days",
                    counted(total as usize, "CE", "CEs")
                ),
                (0, Some(d)) => format!("Replaced on day {d}: a good DIMM thrown away"),
                (1, None) if self.offline => {
                    format!("Kept: its page offlined on day {WEAK_ON}")
                }
                (1, None) => format!(
                    "Kept, with {} CEs, all in one page",
                    grouped(u128::from(total))
                ),
                (1, Some(d)) => format!("Replaced on day {d}"),
                (_, g) => {
                    let mut text = self.failing_words(*g);
                    if let Some(first) = text.get_mut(0..1) {
                        first.make_ascii_uppercase();
                    }
                    text
                }
            };
            let class = match (r, when) {
                (2, Some(d)) if *d < self.ue => "lf-tiny lf-good",
                (2, _) | (0, Some(_)) => "lf-tiny lf-bad",
                (1, Some(_)) => "lf-tiny lf-warn",
                _ => "lf-tiny",
            };
            svg.text((4.0, base + 14.0), class, &words);
        }
        for d in [1, 15, 30, 45, 60] {
            // The first and last labels start and end at the row's ends,
            // inside the figure.
            let (x, class) = match d {
                1 => (4.0, "lf-tiny lf-muted"),
                60 => (396.0, "lf-tiny lf-end lf-muted"),
                _ => (4.0 + (d as f64 - 0.5) * dx, "lf-tiny lf-mid lf-muted"),
            };
            svg.text((x, 300.0), class, &format!("day {d}"));
        }
        svg.text(
            (4.0, 314.0),
            "lf-tiny lf-muted",
            "Bars: CEs a day, logarithmic; red: the first UE.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let n = CE_STOPS[self.stop];
        #[allow(clippy::cast_precision_loss)]
        let last = (CE_STOPS.len() - 1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let at = self.stop as f64;
        #[allow(clippy::cast_precision_loss)]
        let window = self.window as f64;
        vec![
            slider(
                "n",
                "Threshold",
                (0.0, last, 1.0),
                at,
                counted(n as usize, "CE", "CEs"),
            ),
            slider(
                "w",
                "Window",
                (1.0, 14.0, 1.0),
                window,
                counted(self.window, "day", "days"),
            ),
            toggle("offline", "Page offlining", self.offline),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.stop = stop(v, 0, (CE_STOPS.len() - 1) as u32) as usize;
        }
        if let Some(v) = action.set("w") {
            self.window = stop(v, 1, 14) as usize;
        }
        if action.pressed() == Some("offline") {
            self.offline = !self.offline;
        }
    }

    fn readout(&self) -> String {
        let n = CE_STOPS[self.stop];
        let [healthy, weak, failing] = self.replaced(n, self.window, self.offline);
        let say = |d: Option<usize>| {
            d.map_or_else(|| "kept".to_owned(), |d| format!("replaced on day {d}"))
        };
        format!(
            "Rule: replace at {} in {}, page offlining {}. The healthy DIMM is {}, the weak cell {}, and the failing chip {}.",
            counted(n as usize, "CE", "CEs"),
            counted(self.window, "day", "days"),
            if self.offline { "on" } else { "off" },
            say(healthy),
            say(weak),
            self.failing_words(failing)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "rule" => flag(want, self.works()),
            _ => false,
        })
    }
}

// ----------------------------------------------------------------------
// herr-smart: a fleet and a policy of three rules.

const FLEET: usize = 2000;
const FLEET_FAILED: usize = 60;
/// The chance a failing drive gives no warning on the first two rules
/// (and on SATA's third).
const SILENT: f64 = 0.30;
/// The thresholds the sliders stop at; one stop more is "off".
const SMART_STOPS: [u32; 14] = [1, 2, 3, 5, 10, 20, 30, 50, 100, 200, 500, 1000, 2000, 5000];
const OFF: usize = SMART_STOPS.len();
const KINDS: [&str; 2] = ["SATA", "NVMe"];
/// Per kind and rule: the chance a warning failing drive has a count, the
/// chance a healthy one has, and a healthy drive's largest count (0 marks
/// the rule whose counts come alike to failing and healthy drives).
const SIGNS: [[(f64, f64, u32); 3]; 2] = [
    [(0.6, 0.08, 20), (0.5, 0.02, 3), (0.4, 0.01, 2)],
    [(0.75, 0.01, 2), (0.65, 0.02, 3), (0.4, 0.40, 0)],
];
const SEEDS: [u64; 2] = [0x5A7A_0000, 0x0E7E_0000];
const RULES: [[&str; 3]; 2] = [
    ["SMART 5", "SMART 197", "SMART 187"],
    ["Media errors", "Spare used %", "Error log entries"],
];

/// A count spread evenly over `n` decades (1 to 9, 10 to 99, ...), from
/// one draw.
fn decades(x: u64, n: u64) -> u32 {
    let power = 10_u64.pow(u32::try_from(x % n).unwrap_or(0));
    u32::try_from(power + (x >> 8) % (9 * power)).unwrap_or(u32::MAX)
}

/// The model's fleet of one kind: whether each drive failed, and its
/// three counts.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn fleet(kind: usize) -> Vec<(bool, [u32; 3])> {
    let mut rng = Rng(SEEDS[kind]);
    (0..FLEET)
        .map(|i| {
            let failed = i < FLEET_FAILED;
            let quiet = rng.unit() < SILENT;
            let mut counts = [0_u32; 3];
            for (k, v) in counts.iter_mut().enumerate() {
                let (if_failing, if_healthy, most) = SIGNS[kind][k];
                let has = rng.unit();
                let x = rng.step();
                let alike = most == 0;
                *v = if failed {
                    if alike {
                        if has < if_failing { decades(x, 4) } else { 0 }
                    } else if quiet || has >= if_failing {
                        0
                    } else {
                        decades(x, 3)
                    }
                } else if has < if_healthy {
                    if alike {
                        decades(x, 4)
                    } else {
                        let u = (x >> 11) as f64 / 9_007_199_254_740_992.0;
                        1 + (u * u * f64::from(most)) as u32
                    }
                } else {
                    0
                };
            }
            (failed, counts)
        })
        .collect()
}

/// Whether a count of `value` trips a rule at stop `at`.
fn trips(value: u32, at: usize) -> bool {
    at < OFF && value >= SMART_STOPS[at]
}

/// The bin a count falls in: 0 for none, else the number of stops at or
/// below it.
fn bin(value: u32) -> usize {
    if value == 0 {
        0
    } else {
        SMART_STOPS.iter().filter(|&&s| value >= s).count()
    }
}

fn passes(caught: usize, pulled: usize) -> bool {
    caught * 2 > FLEET_FAILED && pulled * 20 < FLEET - FLEET_FAILED
}

/// The kind of drive, the three rules' stops, and both fleets.
#[derive(Clone, Debug)]
pub struct Smart {
    kind: usize,
    rules: [usize; 3],
    fleets: [Vec<(bool, [u32; 3])>; 2],
}

impl Smart {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub fn new(spec: &FigureSpec) -> Self {
        let at = |name: &str| spec.whole(name, 0).clamp(0, OFF as i64) as usize;
        Self {
            kind: usize::from(spec.whole("kind", 0) == 1),
            rules: [at("r1"), at("r2"), at("r3")],
            fleets: [fleet(0), fleet(1)],
        }
    }

    /// Failing drives caught and healthy drives pulled.
    fn tally(&self, kind: usize, rules: [usize; 3]) -> (usize, usize) {
        let mut out = (0, 0);
        for (failed, counts) in &self.fleets[kind] {
            if counts.iter().zip(rules).any(|(&v, at)| trips(v, at)) {
                if *failed {
                    out.0 += 1;
                } else {
                    out.1 += 1;
                }
            }
        }
        out
    }

    /// Failing drives that read 0 on all three counts.
    fn silent(&self, kind: usize) -> usize {
        self.fleets[kind]
            .iter()
            .filter(|(failed, counts)| *failed && counts.iter().all(|&v| v == 0))
            .count()
    }

    /// Every policy of `kind` that passes, with what it catches and pulls.
    fn sweep(&self, kind: usize) -> Vec<([usize; 3], usize, usize)> {
        let mut out = Vec::new();
        for a in 0..=OFF {
            for b in 0..=OFF {
                for c in 0..=OFF {
                    let (caught, pulled) = self.tally(kind, [a, b, c]);
                    if passes(caught, pulled) {
                        out.push(([a, b, c], caught, pulled));
                    }
                }
            }
        }
        out
    }

    fn rule_words(&self, k: usize) -> String {
        let at = self.rules[k];
        if at >= OFF {
            format!("{} off", RULES[self.kind][k])
        } else {
            format!(
                "{} ≥ {}",
                RULES[self.kind][k],
                grouped(u128::from(SMART_STOPS[at]))
            )
        }
    }
}

impl Figure for Smart {
    fn size(&self) -> (u32, u32) {
        (400, 324)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (caught, pulled) = self.tally(self.kind, self.rules);
        let healthy = FLEET - FLEET_FAILED;
        let good = passes(caught, pulled);
        svg.text(
            (4.0, 14.0),
            if caught * 2 > FLEET_FAILED {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold lf-bad"
            },
            &format!(
                "Caught {caught} of {FLEET_FAILED} failing drives ({}%)",
                tidy(share(caught, FLEET_FAILED), 0)
            ),
        );
        svg.text(
            (4.0, 29.0),
            if pulled * 20 < healthy {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold lf-bad"
            },
            &format!(
                "Pulled {} of {} healthy drives ({}%)",
                grouped(pulled as u128),
                grouped(healthy as u128),
                tidy(share(pulled, healthy), 1)
            ),
        );
        svg.text(
            (4.0, 43.0),
            "lf-tiny lf-muted",
            &format!(
                "{} failing drives read 0 on all three. {}",
                self.silent(self.kind),
                if good {
                    "The policy passes."
                } else {
                    "Above: failing; below: healthy."
                }
            ),
        );
        let bw = 356.0 / (OFF + 1) as f64;
        let x0 = 40.0;
        for k in 0..3 {
            let top = 54.0 + k as f64 * 82.0;
            let base = top + 42.0;
            svg.text(
                (4.0, top + 10.0),
                "lf-small",
                &format!("Rule {}: {}", k + 1, self.rule_words(k)),
            );
            let mut failing = [0_usize; OFF + 1];
            let mut fine = [0_usize; OFF + 1];
            for (failed, counts) in &self.fleets[self.kind] {
                let b = bin(counts[k]);
                if *failed {
                    failing[b] += 1;
                } else {
                    fine[b] += 1;
                }
            }
            svg.text((4.0, base - 6.0), "lf-tiny lf-muted", "fail");
            svg.text((4.0, base + 14.0), "lf-tiny lf-muted", "fine");
            svg.line((x0, base), (x0 + bw * (OFF + 1) as f64, base), "lf-rule");
            for (b, (&bad, &good)) in failing.iter().zip(&fine).enumerate() {
                let x = x0 + b as f64 * bw;
                let up = 26.0 * (bad as f64 / FLEET_FAILED as f64).sqrt();
                let down = 26.0 * (good as f64 / healthy as f64).sqrt();
                let pulled_here = b > 0 && self.rules[k] < OFF && b > self.rules[k];
                if bad > 0 {
                    svg.rect(
                        (x + 1.0, base - up.max(1.5), bw - 2.0, up.max(1.5)),
                        0.0,
                        if pulled_here { "lf-fill-good" } else { "lf-c1" },
                    );
                }
                if good > 0 {
                    svg.rect(
                        (x + 1.0, base, bw - 2.0, down.max(1.5)),
                        0.0,
                        if pulled_here {
                            "lf-fill-bad"
                        } else {
                            "lf-soft"
                        },
                    );
                }
            }
            if self.rules[k] < OFF {
                let x = x0 + (self.rules[k] + 1) as f64 * bw;
                svg.line((x, top + 14.0), (x, base + 30.0), "lf-accent-line");
            }
        }
        for (b, label) in [
            (0, "0"),
            (1, "1"),
            (5, "10"),
            (9, "100"),
            (12, "1k"),
            (14, "5k"),
        ] {
            svg.text(
                (x0 + (b as f64 + 0.5) * bw, 316.0),
                "lf-tiny lf-mid lf-muted",
                label,
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        #[allow(clippy::cast_precision_loss)]
        let last = OFF as f64;
        let rule = |id: &'static str, k: usize| {
            let at = self.rules[k];
            #[allow(clippy::cast_precision_loss)]
            let value = at as f64;
            slider(
                id,
                &format!("Rule {}: {}", k + 1, RULES[self.kind][k]),
                (0.0, last, 1.0),
                value,
                if at >= OFF {
                    "off".to_owned()
                } else {
                    format!("≥ {}", grouped(u128::from(SMART_STOPS[at])))
                },
            )
        };
        vec![
            pick("kind", "Drives", &KINDS, self.kind),
            rule("r1", 0),
            rule("r2", 1),
            rule("r3", 2),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("kind") {
            self.kind = i.min(1);
        }
        for (k, id) in ["r1", "r2", "r3"].into_iter().enumerate() {
            if let Some(v) = action.set(id) {
                self.rules[k] = stop(v, 0, OFF as u32) as usize;
            }
        }
    }

    fn readout(&self) -> String {
        let (caught, pulled) = self.tally(self.kind, self.rules);
        let healthy = FLEET - FLEET_FAILED;
        format!(
            "{} policy, {}, {} and {}: it catches {caught} of {FLEET_FAILED} failing drives ({}%) and pulls {} of {} healthy ones ({}%).",
            KINDS[self.kind],
            self.rule_words(0),
            self.rule_words(1),
            self.rule_words(2),
            tidy(share(caught, FLEET_FAILED), 0),
            grouped(pulled as u128),
            grouped(healthy as u128),
            tidy(share(pulled, healthy), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "good" => {
                let (caught, pulled) = self.tally(self.kind, self.rules);
                flag(want, passes(caught, pulled))
            }
            _ => false,
        })
    }
}

// ----------------------------------------------------------------------
// herr-pcie: a node's links, a loose card and a bad riser.

/// One PCIe device of the model node.
#[derive(Clone, Copy, Debug)]
struct Device {
    name: &'static str,
    lanes: u32,
    /// A card, which can move to the spare slot.
    card: bool,
    /// On a riser of its own.
    riser: bool,
    idle: bool,
}

const fn device(name: &'static str, lanes: u32, card: bool, riser: bool, idle: bool) -> Device {
    Device {
        name,
        lanes,
        card,
        riser,
        idle,
    }
}

const GEN5: f64 = 32.0;
const DEVICES: [Device; 12] = [
    device("GPU 1", 16, true, true, true),
    device("GPU 2", 16, true, true, false),
    device("GPU 3", 16, true, true, false),
    device("GPU 4", 16, true, true, false),
    device("NIC 1", 16, true, false, false),
    device("NIC 2", 16, true, false, false),
    device("NIC 3", 16, true, false, false),
    device("NIC 4", 16, true, false, false),
    device("NVMe 1", 4, false, false, false),
    device("NVMe 2", 4, false, false, false),
    device("NVMe 3", 4, false, false, false),
    device("NVMe 4", 4, false, false, false),
];
/// The spare slot's riser, the damaged riser (GPU 3's), the loose card
/// (NIC 2) and the card with a few corrected errors (NIC 3).
const SPARE: usize = 4;
const BAD_RISER: usize = 2;
const LOOSE: usize = 5;
const NOISY: usize = 6;
/// Corrected errors in the model's week on the bad riser, and on NIC 3.
const AER_BAD: u32 = 1873;
const AER_FEW: u32 = 2;

/// The device picked, which are seated, which risers are good, which card
/// is in the spare slot, and the actions and parts used.
#[derive(Clone, Debug)]
pub struct Pcie {
    chosen: usize,
    seated: [bool; 12],
    risers: [bool; 5],
    spare: Option<usize>,
    actions: u32,
    parts: u32,
}

impl Pcie {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub fn new(spec: &FigureSpec) -> Self {
        let mut seated = [true; 12];
        seated[LOOSE] = false;
        let mut risers = [true; 5];
        risers[BAD_RISER] = false;
        Self {
            chosen: spec.whole("dev", 0).clamp(0, 11) as usize,
            seated,
            risers,
            spare: None,
            actions: 0,
            parts: 0,
        }
    }

    /// The riser device `i` sits on now, if any.
    fn riser_of(&self, i: usize) -> Option<usize> {
        if self.spare == Some(i) {
            Some(SPARE)
        } else if DEVICES[i].riser {
            Some(i)
        } else {
            None
        }
    }

    fn on_bad_riser(&self, i: usize) -> bool {
        self.riser_of(i).is_some_and(|r| !self.risers[r])
    }

    /// The speed (GT/s) and width device `i` trains at.
    fn link(&self, i: usize) -> (f64, u32) {
        let dev = DEVICES[i];
        let mut width = if self.seated[i] {
            dev.lanes
        } else {
            dev.lanes / 2
        };
        let mut speed = GEN5;
        if self.on_bad_riser(i) {
            speed = 16.0;
            width = width.min(8);
        }
        if dev.idle {
            speed = 2.5;
        }
        (speed, width)
    }

    fn aer(&self, i: usize) -> u32 {
        if self.on_bad_riser(i) {
            AER_BAD
        } else if i == NOISY {
            AER_FEW
        } else {
            0
        }
    }

    fn healthy(&self, i: usize) -> bool {
        let (speed, width) = self.link(i);
        width == DEVICES[i].lanes && (DEVICES[i].idle || speed >= GEN5)
    }

    fn fixed(&self) -> bool {
        self.spare.is_none() && (0..DEVICES.len()).all(|i| self.healthy(i))
    }

    fn name(&self, i: usize) -> String {
        if self.spare == Some(i) {
            format!("{} (spare)", DEVICES[i].name)
        } else {
            DEVICES[i].name.to_owned()
        }
    }

    fn reseat(&mut self) {
        self.seated[self.chosen] = true;
        self.actions += 1;
    }

    fn swap_riser(&mut self) {
        if let Some(r) = self.riser_of(self.chosen) {
            self.risers[r] = true;
            self.parts += 1;
            self.actions += 1;
        }
    }

    fn move_card(&mut self) {
        if !DEVICES[self.chosen].card {
            return;
        }
        match self.spare {
            Some(j) if j == self.chosen => {
                self.spare = None;
                self.actions += 1;
            }
            None => {
                self.spare = Some(self.chosen);
                self.actions += 1;
            }
            Some(_) => {}
        }
    }
}

impl Figure for Pcie {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (x, class, head) in [
            (4.0, "lf-tiny lf-bold", "Device"),
            (96.0, "lf-tiny lf-bold", "max"),
            (156.0, "lf-tiny lf-bold", "now"),
            (226.0, "lf-tiny lf-bold", "GB/s each way"),
            (396.0, "lf-tiny lf-bold lf-end", "AER"),
        ] {
            svg.text((x, 13.0), class, head);
        }
        for (i, dev) in DEVICES.iter().enumerate() {
            let y = 32.0 + i as f64 * 19.0;
            let (speed, width) = self.link(i);
            let ok = self.healthy(i);
            let now = link_gbs(speed, width);
            let full = link_gbs(GEN5, dev.lanes);
            let class = match (i == self.chosen, ok) {
                (true, true) => "lf-box lf-chosen",
                (true, false) => "lf-fill-warn lf-chosen",
                (false, true) => "lf-box",
                (false, false) => "lf-fill-warn",
            };
            let name = self.name(i);
            let aer = self.aer(i);
            svg.hit(&format!("d:{i}"), &format!("Device {name}"), |s| {
                s.rect((2.0, y - 12.0, 396.0, 17.0), 2.0, class);
                s.text((6.0, y), "lf-small", &name);
                s.text(
                    (96.0, y),
                    "lf-tiny lf-mono",
                    &format!("{} x{}", tidy(GEN5, 1), dev.lanes),
                );
                s.text(
                    (156.0, y),
                    if ok {
                        "lf-tiny lf-mono"
                    } else {
                        "lf-tiny lf-mono lf-bad"
                    },
                    &format!("{} x{width}", tidy(speed, 1)),
                );
                s.rect((226.0, y - 8.0, 80.0, 8.0), 1.0, "lf-soft");
                s.rect((226.0, y - 8.0, 80.0 * now / full, 8.0), 1.0, "lf-c3");
                s.text(
                    (312.0, y),
                    "lf-tiny lf-mono",
                    &format!("{}/{}", tidy(now, 1), tidy(full, 1)),
                );
                s.text(
                    (396.0, y),
                    if aer > 99 {
                        "lf-tiny lf-end lf-bad"
                    } else {
                        "lf-tiny lf-end"
                    },
                    &grouped(u128::from(aer)),
                );
            });
        }
        let spare = self
            .spare
            .map_or_else(|| "empty".to_owned(), |i| DEVICES[i].name.to_owned());
        svg.text(
            (4.0, 278.0),
            "lf-tiny",
            &format!(
                "Spare slot: {spare}. Actions: {}; risers used: {}.",
                self.actions, self.parts
            ),
        );
        svg.text(
            (4.0, 294.0),
            if self.fixed() {
                "lf-tiny lf-good"
            } else {
                "lf-tiny lf-muted"
            },
            if self.fixed() {
                "Every link healthy, every card at home."
            } else {
                "Speeds in GT/s; an idle GPU may run slower."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = DEVICES.iter().map(|d| d.name).collect();
        let dev = DEVICES[self.chosen];
        vec![
            pick("dev", "Device", &names, self.chosen),
            button("reseat", "Reseat", true),
            button(
                "riser",
                "Swap its riser",
                self.riser_of(self.chosen).is_some(),
            ),
            button(
                "move",
                if self.spare == Some(self.chosen) {
                    "Move it back"
                } else {
                    "Move to the spare slot"
                },
                dev.card && (self.spare.is_none() || self.spare == Some(self.chosen)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("dev") {
            self.chosen = i.min(DEVICES.len() - 1);
        }
        if let Some(i) = action.hit("d:").and_then(|t| t.parse::<usize>().ok())
            && i < DEVICES.len()
        {
            self.chosen = i;
        }
        match action.pressed() {
            Some("reseat") => self.reseat(),
            Some("riser") => self.swap_riser(),
            Some("move") => self.move_card(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let down: Vec<String> = (0..DEVICES.len())
            .filter(|&i| !self.healthy(i))
            .map(|i| {
                let (speed, width) = self.link(i);
                format!(
                    "{} at {} GT/s x{width}, {} of {} GB/s each way",
                    self.name(i),
                    tidy(speed, 1),
                    tidy(link_gbs(speed, width), 2),
                    tidy(link_gbs(GEN5, DEVICES[i].lanes), 2)
                )
            })
            .collect();
        let state = if down.is_empty() {
            "Every link is healthy".to_owned()
        } else {
            format!(
                "{} below capability: {}",
                counted(down.len(), "link is", "links are"),
                down.join("; ")
            )
        };
        format!(
            "{state}. {} is picked; the spare slot holds {}; {} taken and {} used.",
            DEVICES[self.chosen].name,
            self.spare.map_or("nothing", |i| DEVICES[i].name),
            counted(self.actions as usize, "action", "actions"),
            counted(self.parts as usize, "riser", "risers")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fixed" => flag(want, self.fixed()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use learn_types::Step;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_numbers_of_the_text() {
        // SECDED for 64 bits.
        assert_eq!(hamming_bits(64), 7);
        assert_eq!(hamming_bits(64) + 1 + 64, 72);
        // The status word.
        let bit = |n: u32| (MCI_STATUS >> n) & 1;
        assert_eq!(
            [
                bit(63),
                bit(62),
                bit(61),
                bit(60),
                bit(59),
                bit(58),
                bit(57)
            ],
            [1, 0, 0, 0, 1, 1, 0]
        );
        assert_eq!((MCI_STATUS >> 38) & 0x7FFF, 1);
        assert_eq!(MCI_STATUS & 0xFFFF, 0b0000_0000_1100_0001);
        assert_eq!((MCI_STATUS >> 4) & 0b111, 0b100);
        assert_eq!(MCI_STATUS & 0xF, 1);
        // The CE rate.
        assert_eq!(
            tidy(f64::from(CE_READS.1 - CE_READS.0) / CE_HOURS * 24.0, 0),
            "108"
        );
        assert_eq!(CE_READS.1 - CE_READS.0, 162);
        assert_eq!(tidy(162.0 / 36.0, 1), "4.5");
        // The health log bytes.
        assert_eq!(u16::from_le_bytes([HEALTH_BYTES[1], HEALTH_BYTES[2]]), 318);
        assert_eq!(tidy(318.0 - 273.15, 0), "45");
        assert_eq!(100 - u32::from(HEALTH_BYTES[3]), 92);
        assert_eq!(HEALTH_BYTES[0] & 0b101, 0b101);
        assert_eq!(HEALTH_BYTES[5], 95);
        // 0x2002 shifted once is 0x4004.
        assert_eq!(0x2002_u32 << 1, 0x4004);
        // The studies against the model fleet.
        assert_eq!(tidy(60.0 * 0.44, 1), "26.4");
        assert_eq!(tidy((60.0_f64 * 0.64).floor(), 0), "38");
        assert_eq!(tidy(60.0 * 0.767, 0), "46");
        assert_eq!(tidy(1940.0 * 0.042, 0), "81");
        assert_eq!(tidy(60.0 * 0.56, 0), "34");
        // Links.
        assert_eq!(tidy(link_gbs(32.0, 16), 2), "63.02");
        assert_eq!(tidy(link_gbs(16.0, 8), 2), "15.75");
        assert_eq!(tidy(link_gbs(32.0, 16) - link_gbs(16.0, 8), 2), "47.26");
        assert_eq!(
            tidy((link_gbs(32.0, 16) - link_gbs(16.0, 8)) * 8.0, 2),
            "378.09"
        );
        assert_eq!(tidy(link_gbs(32.0, 8), 2), "31.51");
        assert_eq!(tidy(link_gbs(2.5, 16), 1), "4");
        // The kernel's integer table, megabits a lane.
        assert_eq!(8000 * 128 / 130, 7876);
        assert_eq!(16000 * 128 / 130, 15753);
        assert_eq!(32000 * 128 / 130, 31507);
        assert_eq!(7876 * 8, 63_008);
        assert_eq!(15753 * 16, 252_048);
        assert_eq!(15753 * 8, 126_024);
        assert_eq!(31507 * 16, 504_112);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = errors();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 25);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, learn_types::Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, learn_types::Answer::Number { .. }))
            .count();
        assert_eq!(numbers, 4);
        let mut run = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three text steps in a row at {i}");
            } else {
                run = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "figure at {i} is not followed by a question"
                );
            }
        }
        let Some(Step::Text { body }) = steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.contains("**What you can do now**"));
        assert!(body.trim_end().ends_with("Next: the hall itself."));
        let Some(Step::Text { body }) = steps.first() else {
            panic!("the lesson does not open with text");
        };
        assert!(body.contains("\"Next: when something breaks.\""));
        let all: String = steps
            .iter()
            .filter_map(|s| match s {
                Step::Text { body } => Some(body.clone()),
                Step::Figure { caption, .. } => Some(caption.clone()),
                _ => None,
            })
            .collect();
        assert!(!all.contains('\u{2014}'), "an em dash");
    }

    #[test]
    fn exactly_one_line_disagrees_and_it_is_the_ue() {
        let wrong: Vec<usize> = EDAC_LINES
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.agrees())
            .map(|(i, _)| i + 1)
            .collect();
        assert_eq!(wrong, [6]);
        let ue: Vec<usize> = EDAC_LINES
            .iter()
            .enumerate()
            .filter(|(_, l)| l.ue)
            .map(|(i, _)| i + 1)
            .collect();
        assert_eq!(ue, [6]);
        let l = EDAC_LINES[5];
        assert_eq!(l.place(), "CPU2_DIMM_C2");
        assert_eq!((l.mc, l.dimm()), (1, 5));
        assert_eq!(l.counts(), (0, 1));
        // C1 is the noisy one: its lines are 2, 4 and 7, its count 37.
        let c1: Vec<usize> = EDAC_LINES
            .iter()
            .enumerate()
            .filter(|(_, l)| l.place() == "CPU2_DIMM_C1")
            .map(|(i, _)| i + 1)
            .collect();
        assert_eq!(c1, [2, 4, 7]);
        assert_eq!(EDAC_LINES[1].counts(), (37, 0));
        assert_eq!(EDAC_LINES[1].dimm(), 4);
        // Every line's DIMM has counts in the table.
        for l in EDAC_LINES {
            let (ce, ue) = l.counts();
            assert!(ce + ue > 0, "{}", l.place());
        }
        // The slot question.
        assert_eq!(locator(1, 4, 3 / 2), "CPU2_DIMM_E2");
        assert_eq!(locator(0, 0, 0), "CPU1_DIMM_A1");
    }

    #[test]
    fn the_edac_goal_has_one_answer() {
        let goal = "open=CPU2_DIMM_C2&doubt=6";
        let mut hits = Vec::new();
        for mc in 0..2_u8 {
            for ch in 0..12_u8 {
                for slot in 0..2_u8 {
                    for doubt in 0..=8 {
                        let mut f = Edac::new(&fig("herr-edac"));
                        f.act(&hit(&format!("s:{mc}:{ch}:{slot}")));
                        if doubt > 0 {
                            f.act(&hit(&format!("l:{doubt}")));
                            f.act(&press("doubt"));
                        }
                        if f.reached(goal) {
                            hits.push((locator(mc, ch, slot), doubt));
                        }
                    }
                }
            }
        }
        assert_eq!(hits, [("CPU2_DIMM_C2".to_owned(), 6)]);
        let mut f = Edac::new(&fig("herr-edac"));
        assert!(!f.reached(goal));
        f.act(&hit("l:6"));
        assert!(f.draw().contains("mc1/dimm5: dimm_label CPU2_DIMM_C1"));
        assert!(f.draw().contains("dimm_ce_count 0, dimm_ue_count 1"));
        f.act(&press("doubt"));
        f.act(&hit("s:1:2:1"));
        assert!(f.reached(goal));
        assert!(f.readout().contains("CPU2_DIMM_C2"));
        // Pressing the slot again clears it; so does the switch.
        f.act(&hit("s:1:2:1"));
        assert!(!f.reached(goal));
        f.act(&press("doubt"));
        assert!(f.readout().ends_with("is none."));
    }

    #[test]
    fn the_dimm_model_is_as_the_text_says() {
        let d = Dimm::new(&fig("herr-dimm"));
        let days: Vec<(usize, u32)> = d
            .healthy
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .map(|(i, c)| (i + 1, *c))
            .collect();
        assert_eq!(
            days,
            [(1, 1), (18, 2), (26, 1), (27, 1), (29, 1), (43, 1), (50, 1)]
        );
        assert_eq!(d.healthy.iter().sum::<u32>(), 8);
        assert_eq!(
            (
                most_in(&d.healthy, 1),
                most_in(&d.healthy, 7),
                most_in(&d.healthy, 14)
            ),
            (2, 3, 5)
        );
        // The weak cell: 60 to 99 a day from day 9, all one page.
        assert!(d.weak[..WEAK_ON - 1].iter().all(|&c| c == 0));
        assert!(
            d.weak[WEAK_ON - 1..]
                .iter()
                .all(|&c| (60..=99).contains(&c))
        );
        assert_eq!(d.weak.iter().sum::<u32>(), 4120);
        assert_eq!(d.weak_off.iter().sum::<u32>(), PAGE_LIMIT);
        // The failing chip: from day 18, its first UE on day 52.
        assert_eq!(d.failing.iter().position(|&c| c > 0), Some(FAIL_ON - 1));
        assert_eq!(d.ue, 52);
        assert_eq!(d.failing[51], 380);
        assert_eq!(d.failing[50], 251);
        // Growth of about 16% a day: the base doubles in under five days.
        assert_eq!(
            200 * 116 / 100 * 116 / 100 * 116 / 100 * 116 / 100 * 116 / 100,
            418
        );
        // "Any CE".
        assert_eq!(d.replaced(1, 1, false), [Some(1), Some(9), Some(18)]);
        assert!(!d.works());
    }

    #[test]
    fn the_dimm_sweep_matches_the_text() {
        let d = Dimm::new(&fig("herr-dimm"));
        let plain = d.sweep(false);
        let kept = d.sweep(true);
        assert_eq!(plain.len(), 28);
        assert_eq!(kept.len(), 108);
        assert_eq!(plain.iter().map(|t| t.2).min(), Some(44));
        assert_eq!(kept.iter().map(|t| t.2).min(), Some(31));
        assert_eq!(plain.iter().map(|t| t.0).min(), Some(100));
        assert_eq!(kept.iter().map(|t| t.0).min(), Some(75));
        assert_eq!(plain.iter().find(|t| t.2 == 44), Some(&(100, 1, 44)));
        let best: Vec<usize> = kept.iter().filter(|t| t.2 == 31).map(|t| t.1).collect();
        assert_eq!(best, [11, 12, 13, 14]);
        assert!(kept.iter().filter(|t| t.2 == 31).all(|t| t.0 == 75));
        // Every rule that keeps the weak cell without offlining is above
        // its daily count, and every sweep entry really works.
        for &(n, w, _) in &plain {
            assert!(n > 99);
            assert!(d.works_with(n, w, false));
        }
        // The text's count of settings.
        assert_eq!(CE_STOPS.len() * 14, 252);
        // Reached by the controls.
        let mut f = Dimm::new(&fig("herr-dimm"));
        assert_eq!(CE_STOPS[9], 100);
        f.act(&set("n", 9.0));
        assert!(f.reached("rule=1"));
        assert!(f.readout().contains("8 days before its first UE on day 52"));
        f.act(&set("n", 0.0));
        f.act(&set("w", 14.0));
        assert!(!f.reached("rule=1"));
        f.act(&press("offline"));
        assert_eq!(CE_STOPS[8], 75);
        f.act(&set("n", 8.0));
        f.act(&set("w", 11.0));
        assert!(f.reached("rule=1"));
        assert!(f.draw().contains("Kept: its page offlined on day 9"));
    }

    #[test]
    fn the_fleets_are_as_the_text_says() {
        let s = Smart::new(&fig("herr-smart"));
        for kind in 0..2 {
            let failed = s.fleets[kind].iter().filter(|r| r.0).count();
            assert_eq!(failed, FLEET_FAILED);
            assert_eq!(s.fleets[kind].len(), FLEET);
            // A warning failing drive's counts run 1 to 999 on the first
            // two rules; the alike rule's from 1 to 9 999.
            for (f, c) in &s.fleets[kind] {
                if *f {
                    assert!(c[0] <= 999 && c[1] <= 999);
                }
                assert!(c[2] <= 9999);
            }
        }
        assert_eq!((s.silent(0), s.silent(1)), (20, 16));
        assert_eq!(s.tally(0, [0, 0, 0]), (40, 235));
        assert_eq!(s.tally(1, [0, 0, 0]), (44, 845));
        assert_eq!(s.tally(0, [5, 3, 2]), (35, 3));
        assert_eq!(s.tally(1, [2, 3, OFF]), (31, 0));
        assert_eq!(s.tally(1, [OFF, OFF, 0]), (26, 812));
        assert_eq!(tidy(share(26, 60), 0), "43");
        assert_eq!(tidy(share(812, 1940), 0), "42");
        assert_eq!(tidy(share(235, 1940), 1), "12.1");
        // Healthy SATA drives with a reallocation: about 8%.
        let realloc = s.fleets[0].iter().filter(|(f, c)| !*f && c[0] > 0).count();
        assert_eq!(realloc, 179);
        // Logged failed commands on about 40% of drives.
        let logged = s.fleets[1].iter().filter(|(_, c)| c[2] > 0).count();
        assert_eq!(logged, 838);
    }

    #[test]
    fn the_smart_sweep_matches_the_text() {
        let s = Smart::new(&fig("herr-smart"));
        let sata = s.sweep(0);
        let nvme = s.sweep(1);
        assert_eq!(sata.len(), 369);
        assert_eq!(nvme.len(), 20);
        assert!(nvme.iter().all(|t| t.0[2] == OFF));
        assert_eq!(sata.iter().map(|t| t.0[0]).min(), Some(3));
        assert_eq!(SMART_STOPS[3], 5);
        assert_eq!(sata.iter().map(|t| t.1).max(), Some(38));
        assert_eq!(nvme.iter().map(|t| t.1).max(), Some(32));
        // No policy at all catches more than the warning drives.
        let mut most = [0, 0];
        for (kind, best) in most.iter_mut().enumerate() {
            for a in 0..=OFF {
                for b in 0..=OFF {
                    for c in 0..=OFF {
                        *best = (*best).max(s.tally(kind, [a, b, c]).0);
                    }
                }
            }
        }
        assert_eq!(most, [40, 44]);
        assert_eq!(FLEET_FAILED - s.silent(0), 40);
        // Reached by the controls, from a start that fails.
        let mut f = Smart::new(&fig("herr-smart"));
        assert!(!f.reached("good=1"));
        f.act(&set("r1", 5.0));
        f.act(&set("r2", 3.0));
        f.act(&set("r3", 2.0));
        assert!(f.reached("good=1"));
        assert!(f.readout().contains("catches 35 of 60"));
        f.act(&choose("kind", 1));
        assert!(!f.reached("good=1"));
        f.act(&set("r1", 2.0));
        f.act(&set("r3", 14.0));
        assert!(f.reached("good=1"));
        assert!(f.draw().contains("Error log entries off"));
    }

    #[test]
    fn the_pcie_node_starts_with_two_faults() {
        let f = Pcie::new(&fig("herr-pcie"));
        let down: Vec<&str> = (0..12)
            .filter(|&i| !f.healthy(i))
            .map(|i| DEVICES[i].name)
            .collect();
        assert_eq!(down, ["GPU 3", "NIC 2"]);
        assert_eq!(f.link(2), (16.0, 8));
        assert_eq!(f.link(5), (32.0, 8));
        assert_eq!(f.link(0), (2.5, 16));
        assert_eq!((f.aer(2), f.aer(5), f.aer(6)), (AER_BAD, 0, AER_FEW));
        assert!(
            f.readout()
                .contains("GPU 3 at 16 GT/s x8, 15.75 of 63.02 GB/s")
        );
        assert!(!f.reached("fixed=1"));
    }

    #[test]
    fn the_pcie_actions_do_what_the_caption_says() {
        // Reseating GPU 3 changes nothing; the spare slot proves the card.
        let mut f = Pcie::new(&fig("herr-pcie"));
        f.act(&choose("dev", 2));
        f.act(&press("reseat"));
        assert_eq!(f.link(2), (16.0, 8));
        f.act(&press("move"));
        assert_eq!(f.link(2), (32.0, 16));
        assert!(!f.reached("fixed=1"));
        f.act(&press("move"));
        f.act(&press("riser"));
        assert_eq!(f.link(2), (32.0, 16));
        // NIC 2 has no riser; only a reseat fixes it.
        f.act(&choose("dev", 5));
        f.act(&press("riser"));
        assert_eq!(f.link(5), (32.0, 8));
        f.act(&hit("d:5"));
        f.act(&press("reseat"));
        assert!(f.reached("fixed=1"));
        assert_eq!(f.parts, 1);
        // An idle GPU's riser changes nothing.
        let mut g = Pcie::new(&fig("herr-pcie"));
        g.act(&press("riser"));
        assert_eq!(g.link(0), (2.5, 16));
        assert!(g.healthy(0));
    }

    #[test]
    fn two_actions_is_the_shortest_fix() {
        let moves = ["reseat", "riser", "move"];
        let mut one = 0;
        let mut two = Vec::new();
        for a in 0..12 {
            for (ma, first) in moves.iter().enumerate() {
                let mut f = Pcie::new(&fig("herr-pcie"));
                f.act(&choose("dev", a));
                f.act(&press(first));
                if f.reached("fixed=1") {
                    one += 1;
                }
                for b in 0..12 {
                    for (mb, second) in moves.iter().enumerate() {
                        let mut g = f.clone();
                        g.act(&choose("dev", b));
                        g.act(&press(second));
                        if g.reached("fixed=1") {
                            two.push((a, ma, b, mb));
                        }
                    }
                }
            }
        }
        assert_eq!(one, 0);
        assert_eq!(two, [(2, 1, 5, 0), (5, 0, 2, 1)]);
    }

    #[test]
    fn every_figure_is_found() {
        for id in ["herr-edac", "herr-dimm", "herr-smart", "herr-pcie"] {
            let f = figure(&fig(id)).unwrap_or_else(|| panic!("{id}"));
            assert!(!f.draw().is_empty());
            assert!(f.readout().ends_with('.'));
        }
        assert!(figure(&fig("herr-none")).is_none());
    }

    #[test]
    fn the_seeded_generator_is_splitmix() {
        let mut r = Rng(0);
        assert_eq!(r.step(), 0xE220_A839_7B1D_CDAF);
        let mut r = Rng(1);
        assert!((0..1000).all(|_| (0.0..1.0).contains(&r.unit())));
        assert!(close(Rng(7).unit(), Rng(7).unit()));
    }
}
