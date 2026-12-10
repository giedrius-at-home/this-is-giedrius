//! Lesson 7: firmware and burn-in.
//!
//! Its figures: a fleet of 16 nodes with BIOS, BMC, NIC and drive
//! versions and a model vendor's rule, rolled to a bundle in waves with a
//! canary; one firmware update as a state machine on a single-bank and a
//! dual-bank device, with a power cut, an interrupted write or a bad image
//! injected; a burn-in of chosen tests and hours against a stated
//! population of latent faults; and a Secure Boot chain from the firmware
//! to the kernel, checked against db and dbx and measured into two PCRs
//! with real SHA-256.
//!
//! Sources, read on 10 December 2026: EDK II (master at 00534b1, 10
//! December 2026), `MdePkg/Include/Uefi/UefiSpec.h`,
//! `Guid/SystemResourceTable.h`, `Guid/ImageAuthentication.h` and
//! `Guid/GlobalVariable.h`, for the UEFI definitions, since uefi.org
//! answered 403 to this machine and the UEFI 2.11 specification itself
//! was not read; Linux v7.0, `Documentation/ABI/testing/
//! sysfs-firmware-efi-esrt`, `Documentation/arch/x86/microcode.rst`,
//! `Documentation/security/tpm/tpm_event_log.rst` and
//! `drivers/nvme/host/core.c`; the LVFS documentation (lvfs.readthedocs.io,
//! "Introduction", "Security", "Downloading Firmware"), fwupd.org's home
//! page and its vendor entries, and fwupd 2.1.10's
//! `src/fwupdmgr.md`, `docs/only-trusted.md` and
//! `plugins/uefi-capsule/README.md`; the "Host Security ID
//! Specification" (fwupd.github.io); shim 16.1's `README.md` and
//! `README.tpm`, shim's `MokVars.txt` and `SBAT.md`; Ubuntu's security
//! documentation, "UEFI Secure Boot" (last updated 22 January 2026); DMTF
//! DSP0266 1.25.0 (its PDF; only the code-font text could be taken out of
//! it here, so its clause titles, field names and example, not its
//! prose), Redfish-Publications at tag 2026.2 (`UpdateService.v1_17_0`,
//! `SoftwareInventory.v1_15_0`) and DSP0267 1.3.0 (2023-12-13, its scope);
//! NVIDIA's DGX B300 Firmware Update Guide (last updated 21 November 2026:
//! the overview, "Firmware Update Steps", "About the nvfwupd Tool",
//! "Version 26.09.1", and its "Firmware Changes" page, whose release list
//! ends at 26.11.2); AMD's Instinct Kubernetes reference architecture,
//! "GPU Server Intake & Validation" (its AGFHC recipe table); Lenovo XClarity Administrator's "Updating firmware
//! on managed devices" and "Firmware-update considerations"; nvme-cli
//! v2.16's `nvme-fw-log`, `nvme-fw-download` and `nvme-fw-commit` pages,
//! `nvme-print-stdout.c` and libnvme v1.16.1's `types.h` (the NVM Express
//! Base Specification 2.0e PDF was fetched but its text could not be
//! extracted here); HPE's customer bulletin a00092491en_us (version 8, 23
//! February 2024); AMD-SB-7033; the NVD records of CVE-2023-40238 and
//! CVE-2024-54085; TCG's TPM 2.0 Library Part 1, revision 1.59, clause
//! 17.2; Memtest86+'s home page (v9.10) and stress-ng V0.22.03's README;
//! LUMI's "LUMI is officially here!" (1 February 2023) and Forschungszentrum
//! Jülich's "JUPITER Supercomputer Propels European Computing Power" (10
//! June 2025). Dell's and Supermicro's pages answered 403. The laptop
//! output is Run 27 of laptop-runs.md (10 December 2026). Every version,
//! rule, rate, digest label and fault population inside a figure that is
//! not named as a source's is the model's.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![firmware()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "fw-fleet" => Box::new(Fleet::new(spec)),
        "fw-flash" => Box::new(Flash::new(spec)),
        "fw-burnin" => Box::new(Burnin::new(spec)),
        "fw-boot" => Box::new(Boot::new(spec)),
        _ => return None,
    })
}

/// `value` rounded to `places`, without trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" { "0".to_owned() } else { text }
}

/// A share as a percentage with one decimal.
fn pct(share: f64) -> String {
    format!("{:.1}%", share * 100.0)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    // The clamp keeps the value inside u32.
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

// SHA-256 (FIPS 180-4), for the PCRs: the figure and the questions use the
// real hash, so a reader can check every value with Python's hashlib.

const SHA_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// The SHA-256 digest of `data`.
#[allow(clippy::needless_range_loop)]
fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bits = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0_u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA_K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    let mut out = [0_u8; 32];
    for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *chunk = word.to_be_bytes();
    }
    out
}

/// A PCR extended with `digest`: SHA-256 of the old value followed by the
/// digest (TPM 2.0 Library, Part 1, 17.2).
fn extend(pcr: [u8; 32], digest: &[u8; 32]) -> [u8; 32] {
    let mut both = Vec::with_capacity(64);
    both.extend_from_slice(&pcr);
    both.extend_from_slice(digest);
    sha256(&both)
}

/// Bytes as lower-case hex.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// The PCR of the question: zero, then the digests of `shim` and `grub`.
fn question_pcr(first: &[u8], second: &[u8]) -> [u8; 32] {
    extend(extend([0; 32], &sha256(first)), &sha256(second))
}

// Numbers of the text from the sources and the laptops (Run 27).

/// laptopone's and laptoptwo's ESRT `fw_version`.
const ESRT_ONE: u32 = 1_411_608_840;
const ESRT_TWO: u32 = 1_476_665_382;
/// laptopthree's drive: Identify Controller FRMW and the log's AFI.
const FRMW: u8 = 0x16;
const AFI: u8 = 0x02;
/// HPE's bulletin: hours of operation at which the drives fail.
const HPE_HOURS: u32 = 32_768;

/// Firmware slots an FRMW byte declares (bits 3:1).
fn slots(frmw: u8) -> u8 {
    (frmw >> 1) & 0x7
}

#[allow(clippy::too_many_lines)]
fn firmware() -> Lesson {
    let start = start_distinct();
    let mism_start = start_mismatches(1);
    let best = Fleet::fewest_with_canary();
    let bios_first_bricks = Fleet::bios_first_bricking_plans();
    let old_bmc: Vec<String> = FLEET
        .iter()
        .enumerate()
        .filter(|(_, n)| n[1] < BMC_FOR_BIOS)
        .map(|(i, _)| (i + 1).to_string())
        .collect();
    let bad_canary = Fleet::rollout(0, false, true, CAP);
    let bad_four = Fleet::rollout(0, false, false, CAP);
    let bad_all = Fleet::rollout(0, false, false, 16);
    let bricked_all = Fleet::rollout(1, true, false, 16);
    let bricked_canary = Fleet::rollout(1, true, true, CAP);
    let (single_bricks, dual_bricks, failure_settings) = Flash::brick_counts();
    let plan = Burnin::cheapest();
    let plan_p = Burnin::caught(plan.0, plan.1);
    let plan_short = Burnin::caught(plan.0, plan.1 - 2);
    let plan_left = Burnin::left(plan.0, plan.1);
    let mut with_gpu = plan.0;
    with_gpu[3] = true;
    let gpu_p = Burnin::caught(with_gpu, plan.1);
    let all_tests = [true; 5];
    let (sb_boots, sb_attest, off_boots, off_attest) = Boot::counts();
    let q_pcr = hex(&question_pcr(b"shim", b"grub"));
    let q_first = hex(&extend([0; 32], &sha256(b"shim")));
    let q_swapped = hex(&question_pcr(b"grub", b"shim"));
    let q_concat = hex(&sha256(b"shimgrub"));
    let q_pair = {
        let mut both = sha256(b"shim").to_vec();
        both.extend_from_slice(&sha256(b"grub"));
        hex(&sha256(&both))
    };
    let q_short = q_pcr[..8].to_owned();
    let q_prefixed = format!("0x{q_short}");
    let esrt_hex = format!("{ESRT_ONE:#010x}");
    let esrt_bare = format!("{ESRT_ONE:08x}");
    Lesson::new("datacentre", "firmware", "Firmware and burn-in", 50)
    .summary("Find every firmware version in a machine and a fleet, read the ESRT, microcode and NVMe firmware slots, update through Redfish, UEFI capsules or fwupd in an order that cannot brick a node, say what dual banks, Secure Boot and measured boot each protect against, and plan a burn-in whose node-hours buy the faults you want caught.")
    .text(r##"
Lesson 6 ended on the software inside the hardware. Every part of a server with a processor in it runs **firmware**: code kept in flash on the part itself. The system firmware (UEFI, which Linux and vendors still often call the BIOS), the BMC, each NIC, drive and GPU, the power supplies, and the **CPLDs**, small programmable chips that sequence the board's power and glue its parts together. NVIDIA's notes for DGX B300 firmware release 26.09.1 (in its Firmware Update Guide, last updated 21 November 2026, where 26.11.2 is now current) list one machine's: on the motherboard tray "Host BMC", "Host BMC ERoT", "SBIOS ERoT", "SBIOS", "CPLD DC-SCM", "Motherboard CPLD", "Backplane CPLD", the Broadcom PCIe switches, the BlueField-3s (listed, though not in the bundle), an Intel 1G NIC, the PSUs, the E1.S and M.2 drives, an "E1S-SW-CPLD" and the TPM; on the GPU tray "VBIOS", "ERoT", "HMC", "ConnectX-8", "NVSwitch" and "FPGA". Each row has its own version.

The laptops show the same on a small scale. Read on 10 December 2026 (Run 27), excerpted (`...` marks what is left out):

```
laptopone$ cat /sys/class/dmi/id/bios_version /sys/class/dmi/id/bios_date /sys/class/dmi/id/sys_vendor
V1.08
09/15/2021
Acer
laptoptwo$ ...
V1.04
09/06/2018
Acer
laptopthree$ ...
N2XET42W (1.32 )
06/12/2024
LENOVO
laptopone$ nvidia-smi --query-gpu=vbios_version,inforom.img --format=csv
vbios_version, inforom.img
94.07.3A.00.62, G001.0000.03.03
laptopthree$ sudo -n nvme id-ctrl /dev/nvme0 2>/dev/null | grep -E '^(fr |frmw)'
fr        : 5M2QEXF7
frmw      : 0x16
```

`nvidia-smi --help-query-gpu` calls `vbios_version` "The BIOS of the GPU board" and the infoROM image version one that "uniquely describes the exact version of the infoROM flashed on the board"; laptoptwo's GPU reports VBIOS `86.08.27.00.11` and no infoROM image version (`[N/A]`). `fr` is the drive's firmware revision.

Across a fleet those numbers drift: a node repaired with a spare board, a batch bought a year later, an update that stopped halfway. Drift is a fault in itself. A bug fixed on most nodes is still on some, a job behaves differently by the node it lands on, and nobody can say which version was tested. Lenovo's XClarity Administrator states the tool's side of it: a **firmware-compliance policy** names a target per device, and it can flag a device when "The firmware on the device is down level" or when it "does not exactly match the compliance target version".
"##)
    .text(&format!(r##"
**Reading the versions.** UEFI firmware that can be updated by capsule (below) publishes the **ESRT**, the EFI System Resource Table, and Linux shows it in `/sys/firmware/efi/esrt/` (Linux v7.0's ABI page: "a catalog of firmware for which can be updated with the UEFI UpdateCapsule mechanism"). Each entry has `fw_type` (0 unknown, 1 system firmware, 2 device firmware, 3 UEFI driver), `fw_version` ("a 32-bit unsigned integer"), `lowest_supported_fw_version`, `last_attempt_version` and `last_attempt_status`. EDK II's header gives the rules behind them: the version "must always increase as a larger number represents a newer version", and the lowest supported version is the lowest one "to which a firmware resource can be rolled back", "Generally this is used to protect against known and fixed security issues". The files are root's (mode 0400: the first read without `sudo` said `Permission denied`). Run 27, excerpted:

```
laptopone$ sudo -n grep . /sys/firmware/efi/esrt/entries/entry0/fw_version /sys/firmware/efi/esrt/entries/entry0/fw_type /sys/firmware/efi/esrt/entries/entry0/last_attempt_status
/sys/firmware/efi/esrt/entries/entry0/fw_version:{ESRT_ONE}
/sys/firmware/efi/esrt/entries/entry0/fw_type:1
/sys/firmware/efi/esrt/entries/entry0/last_attempt_status:0
laptopthree$ ls /sys/firmware/efi/esrt/entries 2>&1
ls: cannot access '/sys/firmware/efi/esrt/entries': No such file or directory
```

One entry each on the Acers, the system firmware, last attempt a success (0 is success in both EDK II's header and the kernel's ABI page; their error numbers differ, EDK II's 1 being `LAST_ATTEMPT_STATUS_ERROR_UNSUCCESSFUL`, which the kernel's list lacks, so read a failure's number against EDK II's). The ThinkPad publishes no ESRT (Run 8 already showed none): as it is set up now, Linux cannot see a capsule-updatable firmware on it; why was not looked up here. And the number's layout is each vendor's own; fwupd's UEFI capsule plugin (its README at 2.1.10): "By default, we show the ESRT devices as decimal or hexadecimal numbers as different vendors format the number in different ways". A BMC publishes the same facts over Redfish: the `UpdateService`'s `FirmwareInventory` is a collection of `SoftwareInventory` resources (v1_15_0 at tag 2026.2), each with `Version`, `Updateable` ("If `false`, the service cannot update this software and the software is for reporting purposes only"), `WriteProtected` and `LowestSupportedVersion`. Collecting that inventory from every node is how a fleet's drift is measured.
"##))
    .word(
        "esrt",
        "laptopone's ESRT entry has `fw_version` 1411608840. Write it as a 32-bit hexadecimal number, `0x` and eight digits.",
        &[esrt_hex.as_str(), esrt_bare.as_str()],
        &format!(
            "`{ESRT_ONE:#010x}`. Divide by 16 repeatedly, or `printf '%#010x\\n' 1411608840` in a shell, or `hex(1411608840)` in Python. laptoptwo's `{ESRT_TWO}` is `{ESRT_TWO:#010x}`.\n\nThe number is the vendor's encoding of its version, and only its order is defined: newer is larger. laptopone's ends in `108` and its BIOS calls itself V1.08; whether that is by design nothing read here says, and laptoptwo's (V1.04) shows no such pattern. So compare ESRT versions as numbers, and map them to release names only through the vendor's own notes. The tempting `0x54237108` read back as `54.23.71.08` invents a dotted version the specification never defines."
        ),
    )
    .hint("1411608840 ÷ 16⁷ = 5.26…: the first digit is 5. Or let Python's hex() do it.")
    .text(r##"
**Microcode.** The processor has firmware too, and it is loaded, not flashed. Run 27, excerpted:

```
laptopone$ sudo -n journalctl -k -b | grep -i microcode | head -3
Dec 09 21:33:46 laptopone kernel: microcode: Current revision: 0x08608108
Dec 09 21:33:46 laptopone kernel: microcode: Updated early from: 0x08608103
laptoptwo$ ...
Dec 09 20:59:58 laptoptwo kernel: SRBDS: Mitigation: Microcode
Dec 09 20:59:58 laptoptwo kernel: microcode: Current revision: 0x000000f6
Dec 09 20:59:58 laptoptwo kernel: microcode: Updated early from: 0x00000098
```

laptopthree went from `0x000000fa` to `0x00000100`, and `grep -m1 microcode /proc/cpuinfo` shows the current revision on each (`0x8608108`, `0xf6`, `0x100`). Linux v7.0's `microcode.rst`: "The kernel can update microcode very early during boot", "The microcode is stored in an initrd file. During boot, it is read from it and loaded into the CPU cores", and the loader keeps a copy in memory so that "the cached microcode patch is applied when CPUs resume from a sleep state". My reading of those lines: the processor does not keep a loaded patch; the firmware applies its own at every power-on and the kernel applies a newer one at every boot. The two are updated by different people. AMD's bulletin AMD-SB-7033 (initial publication 5 March 2025, revised 3 June 2025) on a flaw that "may allow an attacker with system administrative privilege to load malicious CPU microcode patches" (CVE-2024-36347) delivers its fix in firmware: "Please contact your OEM for the BIOS update specific to your product(s)", with a date for each family's AMD firmware release to the makers, the earliest 13 December 2024, and, for data-centre processors, a microcode version to confirm the fix by. laptopone's BIOS is dated 15 September 2021, older than every one of those releases.
"##)
    .choice(
        "microcode",
        "laptoptwo's kernel printed `Updated early from: 0x00000098` and `Current revision: 0x000000f6`. Suppose that at the next boot its initrd held no microcode file, and the firmware was unchanged. Which revision would the processor run?",
        &[
            "`0x000000f6`: the kernel wrote it into the processor, and a processor keeps its microcode",
            "`0x00000098`: the revision it had before Linux loaded the newer one",
            "None: without the file the processor cannot start",
            "`0x000000f6`: loading it early also updated the BIOS",
        ],
        1,
        "`0x00000098`. The kernel loads the patch from the initrd \"During boot\", and its documentation keeps a copy in memory to apply again after a sleep, which only makes sense if the processor loses it. So the revision the processor starts with is the one it had before the kernel's: the firmware's (or the processor's own, if the firmware loads none). That is why a microcode fix can come by two roads, the OS package (every boot, until it is removed) and the BIOS (from power-on, for every OS); and why AMD's fix for a flaw in the microcode loader itself (AMD-SB-7033) comes as firmware: \"Please contact your OEM for the BIOS update specific to your product(s)\".\n\nThe tempting `0x000000f6` assumes the load is a flash write: it is not, and nothing in the early loader touches the firmware's flash. The processor does start without the file; it just runs older microcode.",
    )
    .text(r##"
**Updating: the standard ways.** Out of band, a BMC takes updates through Redfish's `UpdateService` (DSP0266 1.25.0, clause 12.7.2, "Software update types"). A **simple update** (12.7.2.1) is a `POST` of the `SimpleUpdate` action with an `ImageURI`: the BMC pulls the image itself and answers `202 Accepted` with a task to watch. A **multipart push** (12.7.2.2) `POST`s the image to the URI in `MultipartHttpPushUri` as `multipart/form-data` with two parts, `UpdateParameters` (JSON) and `UpdateFile`. The specification's example, its lines as I set them out from the PDF's text:

```
POST /redfish/v1/UpdateService/upload HTTP/1.1
Host: <host-path>
Content-Type: multipart/form-data; boundary=---------------------------d74496d66958873e
Content-Length: <computed-length>
Connection: keep-alive
X-Auth-Token: <session-auth-token>

-----------------------------d74496d66958873e
Content-Disposition: form-data; name="UpdateParameters"
Content-Type: application/json

{
  "Targets": ["/redfish/v1/Managers/1"],
  "@Redfish.OperationApplyTime": "OnReset",
  "Oem": {}
}
-----------------------------d74496d66958873e
Content-Disposition: form-data; name="UpdateFile"; filename="flash.bin"
Content-Type: application/octet-stream

<software image binary>
```

The example stops after the image; a real request also ends with the closing boundary line, the boundary followed by `--`.

The schema (`UpdateService.v1_17_0`, tag 2026.2) has the older `HttpPushUri`, whose format "is vendor-specific", "deprecated in favor of the `MultipartHttpPushUri` property"; `ForceUpdate` "shall indicate whether the service should bypass update policies ... such as allowing a component to be downgraded", default `false`; and `Stage`, which leaves the image on the device "for a client to activate at a later time with the `Activate` action". Behind the BMC, parts are often flashed over **PLDM for Firmware Update** (DMTF DSP0267 1.3.0, 13 December 2023), which "defines messages and data structures for updating firmware or other objects maintained within, or downstream of, a firmware device of a platform management subsystem". NVIDIA's DGX B300 guide updates out of band through Redfish or in band, and its `nvfwupd` tool (version 2.1.3 on its reference page) takes a `-p` "PLDM firmware package".

In band, UEFI's **capsule** update: the OS hands the firmware a capsule through the runtime service `UpdateCapsule()`; with `CAPSULE_FLAGS_PERSIST_ACROSS_RESET` it is kept across a reset and processed "as part of the reset process" (EDK II's `UefiSpec.h`, which carries the specification's definitions: uefi.org refused this machine, so the UEFI specification itself was not read). A capsule can also be left as a file in `\EFI\UpdateCapsule\` on the EFI system partition (the same header's `EFI_CAPSULE_FILE_DIRECTORY`), on firmware that supports it, with the bit `EFI_OS_INDICATIONS_FILE_CAPSULE_DELIVERY_SUPPORTED` (0x4) set in the `OsIndications` variable "to trigger processing of submitted capsule on next reboot" (fwupd's UEFI capsule plugin README). What then activates new firmware differs by part, and NVIDIA's guide lists it for the DGX B300: the BMC by `ipmitool mc reset cold`, "PCIe Switch, PCIe Retimer, BIOS, and HGX (GPU Tray) components" by a cold reset, `ipmitool chassis power cycle`, "EROT and CPLD components" only by an AC power cycle, "unplugging all the power supplies".
"##)
    .text(r##"
**fwupd and the LVFS** do this for Linux machines. Vendors upload firmware to the LVFS in a `.cab` archive, and the LVFS documentation says a `.cab` holds "at least a .metainfo.xml file and a detached GPG/PKCS#7 signature of the firmware payload", a signature the LVFS itself adds on upload: "The firmware capsule is signed with our GPG key or PKCS#7 certificate". fwupd's own notes add that the LVFS puts its signatures in a `.jcat` file "as both a detached checksum (SHA-256 and SHA-512) and a detached signature", the firmware itself unmodified. The `fwupd` daemon "parses metadata in AppStream format from the LVFS along with a detached GPG or PKCS#7 signature"; a device gets GUIDs from its plugin, and "It is these GUIDs specified in the update metadata file that are used to match a firmware file to a device". Each vendor on the LVFS is assigned vendor IDs it cannot set itself: "the vendor-id from the signed metadata is checked against the physical device and the firmware is updated only if the ID matches"; for capsules, "As the ESRT conveys no vendor ownership information, we use the platform DMI data. For instance Lenovo is only able to update Lenovo hardware with DMI:Lenovo". What fwupd's keys establish is, in its developers' words, "did the firmware update *come from* somewhere I trust" rather than "verify the vendor signed the update": that, they write, "is probably already covered by a signature on the payload that the device verifies". A UEFI update is "unpacked into the EFI System Partition", the machine reboots, and "the fwupd.efi binary is run before the bootloader" and calls `UpdateCapsule`.

The commands, from fwupd 2.1.10's manual: `fwupdmgr get-devices` ("Show all devices"), `fwupdmgr refresh` ("Download the latest online metadata"), `fwupdmgr get-updates`, `fwupdmgr update` ("Update each device in turn to the newest available version"), and `fwupdmgr security`, the host security attributes behind the **HSI** levels of fwupd's Host Security ID specification: HSI:0 "Insecure State" to HSI:4 "Secure State", HSI:5 "Secure Proven State" for which "There are currently no tests implemented", and a `!` suffix for runtime problems such as "UEFI Secure Boot has been turned off". The specification itself says "It is not expected that non-consumer hardware will publish an HSI number". **Not run here**: fwupd is not installed on any of the three laptops (`command -v fwupdmgr fwupdtool` exited 1 on each, Run 27), and nothing may be installed, so `get-devices`, `get-updates` and `security` stay as the manual describes them. Whether the LVFS carries the makers' firmware: its vendor entries, read on 10 December 2026, show Lenovo (ThinkPad) "Responsible for 4227 firmware files", and the vendor entry named plain "Acer" (restricted to `DMI:Acer`; a separate "Acer (Desktop)" entry exists) "Responsible for 3 firmware files, none uploaded recently".
"##)
    .multi(
        "fwupd",
        "Which of these does fwupd, with metadata from the LVFS, rely on before it installs a firmware update on a device?",
        &[
            "A signature on the metadata, checked against keys the machine trusts",
            "A GUID in the metadata that matches one of the device's",
            "The vendor ID in the signed metadata matching the physical device",
            "fwupd's own check that the hardware vendor signed the payload",
            "The signature in the archive's Windows Update catalog file",
        ],
        &[0, 1, 2],
        "The first three. The metadata comes with a detached signature; GUIDs match a release to a device; and the vendor ID from the signed metadata must match the device, so that one vendor's account cannot ship firmware for another's hardware.\n\nThe tempting fourth is the vendor's signature: fwupd's developers write that its keys answer \"did the firmware update *come from* somewhere I trust\", not whether the vendor signed it, which the device's own check of the payload is expected to cover. And the LVFS documentation: \"Clients do not verify the signatures in the catalog file as this is for Windows Update only\".",
    )
    .text(&format!(r##"
**A fleet, in an order.** Vendors ship firmware for a server as a set: Lenovo's ThinkSystem V3 and V4 servers get **system firmware bundles**, and XClarity Administrator makes a compliance policy for each, named like `22a.0-kaj92va-SR650V3-bundle`; and XClarity's bundled-update function (supported only for ThinkSystem SR635 and SR655) "first updates the baseboard management controller and UEFI out of band", then boots the server into an image that does the rest. NVIDIA's steps for the DGX B300: compare installed and new versions (`nvfwupd ... show_version`), update the BMC alone, reset it ("Wait a couple of minutes and then confirm the BMC is back online"), then the motherboard tray, where "components that are already matching the bundle's version will not be updated", then the GPU tray, then an AC power cycle; after it, check the versions again with `show_version`, copy the new BMC and BIOS images to their second flash partitions ("required only when the two flash partitions are different"), and update the NVMe drives. Both of these put the BMC first; my reading is that the BMC is what flashes the rest, and new system firmware may need a new BMC. Old versions change the AC power cycle: for a BMC older than 01.00.00, it carries NVIDIA's "Restore to Defaults" option, which "resets the BMC/IPMI configuration and reverts the user credentials to the factory defaults. The default credentials are admin/admin."

Over many nodes the change goes in **waves**, as *Images and configuration as code* rolled a playbook in batches with `serial` and stopped on failures with `max_fail_percentage`. The first wave is one node, the **canary**, which is watched before anyone else is touched. A canary is only as good as it is typical: it can tell you the new version is bad, not that every node will take it. The figure: the course's 16 nodes, starting at {} mismatched component versions against bundle 24.2.
"##,
        mism_start,
    ))
    .figure(
        fig("fw-fleet"),
        &format!(
            "The course's 16 GPU nodes, each with a BIOS, a BMC, a NIC and a drive, at the model's starting versions. Two bundles, the model's: 24.1 and 24.2 hold BIOS 2.4, BMC 5.1 and drive 3.2, and NIC 22.40 or 22.41; one of the two NIC versions fails its check after the update on every node, and its NIC falls back to the old version (the node is out until someone looks). The model vendor's release note: BIOS 2.4 needs a BMC of 5.0 or newer already running; written under an older BMC it bricks the node. A component at or above its target is skipped (no downgrades, as Redfish's `ForceUpdate` defaults to `false`). Nodes go in waves in their order, the canary (node 1) alone first if you switch it on; a wave with any bricked or failed node stops the rollout, the rule of `max_fail_percentage: 0`. At most {CAP} nodes may be out at once (the model's). Each row shows a node's versions now: green at the target, amber older or newer, red bricked or fallen back."
        ),
    )
    .goal(
        "fleet",
        &format!("Put every node at bundle 24.2 with a canary first, never more than {CAP} nodes out at once, in the fewest waves."),
        fig("fw-fleet"),
        "done=1&canary=1&fewest=1",
        &format!(
            "Bundle 24.2, BMC first, the canary on, waves of {CAP}: node 1, then nodes 2 to 5, 6 to 9, 10 to 13 and 14 to 16, {best} waves, and every component of every node at the target, one version of each left in the fleet where there were {} BIOS, {} BMC, {} NIC and {} drive versions. Without the canary it takes 4 waves, which the goal rules out; waves of 5 are over the cap.\n\nThe order is what bricks. With the BIOS first, no plan with 24.2 finishes: {} nodes ({}) still run BMC 4.8, and the first wave that holds one bricks it. The canary does not save you here, because node 1's BMC is already 5.0: it passes, and the next wave of {CAP} bricks {} nodes. Over the figure's 64 plans, the BIOS first bricks a node in {bios_first_bricks}; the other {} meet the bad NIC first. And that bundle, 24.1: with the canary, {} node falls back and the rollout stops there; in waves of {CAP} without it, {}; in one wave of 16, {} (the other 5 already run 22.41 and are skipped). One wave of 16 with the BIOS first bricks {} nodes.\n\nThe tempting answer drops the canary to save a wave. The canary costs one wave and is what turned 24.1 from {} broken NICs (waves of {CAP}) or {} (one wave of 16) into one.",
            start[0],
            start[1],
            start[2],
            start[3],
            old_bmc.len(),
            old_bmc.join(", "),
            bricked_canary.count(NodeEnd::Bricked),
            64 - bios_first_bricks,
            bad_canary.count(NodeEnd::RolledBack),
            bad_four.count(NodeEnd::RolledBack),
            bad_all.count(NodeEnd::RolledBack),
            bricked_all.count(NodeEnd::Bricked),
            bad_four.count(NodeEnd::RolledBack),
            bad_all.count(NodeEnd::RolledBack),
        ),
    )
    .hint("Pick the bundle the canary does not stop, put the BMC first, and set the waves to the cap.")
    .text(&format!(r##"
**Updating one part without losing it.** The vendors' advice is the same everywhere: read the release notes; match the exact model and board revision; stop the load (NVIDIA: "A high workload can disrupt the firmware update process and result in an unusable component"); keep power on (the ESRT's last-attempt statuses include an "AC power event" and a "Battery power event", in the kernel's names); never interrupt a write; one machine first; and know how to go back. Going back is what **dual-bank** flash is for: two copies, the running one and the one being written. Lenovo's servers keep "primary and backup firmware partitions for the management controller and UEFI", and by default the BMC copies a new version to its backup only "after the primary management controller has been running satisfactorily".

NVMe drives have **firmware slots** for the same purpose. `nvme fw-download` copies an image to the controller, which "is not applied as part of the Firmware Image Download command"; `nvme fw-commit` then acts by its `--action`: 1, the downloaded image "replaces the image indicated by the Firmware Slot field" and "is activated at the next reset"; 2, an image already in a slot is activated at the next reset; 3, a slot's image "is requested to be activated immediately without reset". Neither command was run here. laptopthree's drive, read only (Run 27; the masked numbers are the revisions as 64-bit integers, whose text follows them):

```
laptopthree$ sudo -n nvme fw-log /dev/nvme0
Firmware Log for device:nvme0
afi  : 0x{AFI:x}
frs1 : 0x(removed) (4M2QEXF7)
frs2 : 0x(removed) (5M2QEXF7)
```

`afi` is the Active Firmware Info: Linux v7.0's NVMe driver reads the running slot as `afi & 0x7` and the slot for the next reset as `(afi & 0x70) >> 4`. libnvme names the bits of the identify field `frmw`: bit 0 "the first firmware slot is readonly", bit 4 "firmware activation without a reset", bit 5 detection of overlapping updates; nvme-cli 2.16's decoder reads the slot count as `(frmw & 0xE) >> 1`, bits 3 to 1 (libnvme's own mask, `3 << 1`, covers only bits 2 and 1). (The NVM Express Base Specification's text could not be extracted here, so these come from code that implements it.)
"##))
    .number(
        "slots",
        "laptopthree's drive reports `frmw : 0x16`. How many firmware slots does it have?",
        f64::from(slots(FRMW)),
        "slots",
        &format!(
            "{}. 0x16 is 0001 0110 in binary: bit 0 is 0, so slot 1 can be written; bits 3 to 1 are 011, three slots; bit 4 is 1, so it can activate without a reset. `afi` 0x{AFI:x} says slot {} runs now (bits 2 to 0) and no other slot is waiting for the next reset (bits 6 to 4 are 0). Slot 1 holds 4M2QEXF7 and slot 2 runs 5M2QEXF7, the `fr` of the identify data; by their names slot 1 is probably the older (my reading: the log does not date them). nvme-cli prints only the slots that hold something, so slot 3 is empty. If slot 1 is the older, `nvme fw-commit --slot=1 --action=2` would make it run after a reset (not run).\n\nThe tempting 22 reads the whole byte as the count; the tempting 6 masks bits 3 to 1 (0x16 & 0x0E) and forgets to shift right by one.",
            slots(FRMW),
            AFI & 0x7,
        ),
    )
    .hint("Write 0x16 in binary and take bits 3, 2 and 1 as a number.")
    .figure(
        fig("fw-flash"),
        "One firmware update as a state machine, the model's: 1 download the image to the updater, 2 verify its signature, 3 stage it on the device, 4 write it (to the only bank, or to bank B while bank A runs), 5 switch the boot bank (dual-bank only), 6 reboot, 7 check the version and health. Pick the device, a failure and the step it strikes, and press **Next step**. The model's rules: a power cut loses everything not yet in flash and the device restarts on its boot bank when power returns; an interrupted write stops the updater with power on; the switch is one atomic write; a bad image is signed but built for another board revision, so it passes step 2 whatever the step chosen, and fails to start at step 6, after which a dual-bank device's trial boot falls back to bank A (the model's watchdog).",
    )
    .goal(
        "dualbank",
        "Run a failure that would brick a single-bank device to the end on a dual-bank one, and see it do no harm.",
        fig("fw-flash"),
        "saved=1",
        &format!(
            "A power cut or an interrupted write during step 4, or a bad image. On a single bank, the cut leaves a half-written image and nothing to start from; the interrupted write leaves the old firmware running from memory until the next reboot, which then has nothing to start (the worst kind: it looks fine for days); the bad image is written whole and does not start. On two banks, bank A is never touched until the switch, so each of them leaves the old firmware running. Over the model's {failure_settings} failure settings (three failures, seven steps), the single bank is bricked by {single_bricks} (the bad image at each of the seven, the other two failures only during step 4) and the dual bank by {dual_bricks}.\n\nThe tempting answer is a power cut before the write: harmless on both, so it shows nothing about the banks. And a cut at step 5 or 6 does no harm even on one bank, in this model, because the write had finished. The window that matters is the write: so updaters refuse to start on battery, BMCs keep their own power, and an AC power cycle is a step only at the end."
        ),
    )
    .hint("Choose the dual bank, and a failure during step 4; then press Next step until the run ends.")
    .text(&format!(r##"
**Firmware fails too.** HPE's customer bulletin a00092491en_us (version 8, 23 February 2024; first released 22 November 2019) on certain of its SAS SSDs: the issue "results in SSD failure at 32,768 hours of operation (i.e., 3 years, 270 days 8 hours). After the SSD failure occurs, neither the SSD nor the data can be recovered. In addition, SSDs which were put into service at the same time will likely fail nearly simultaneously." The fix was firmware HPD8; without it, a RAID set loses data "if more drives fail than what is supported by the fault tolerance RAID mode logical drive". {HPE_HOURS} is 2¹⁵: my reading is that a counter of hours ran out of bits, but the bulletin does not say so. No burn-in finds a fault that waits nearly four years, and *Failure* already showed failures that come together; here they come together by design: identical parts with identical firmware age in step.

Firmware is also attacked. NVD's record of CVE-2023-40238: "A LogoFAIL issue was discovered in BmpDecoderDxe in Insyde InsydeH2O" for "certain Lenovo devices": "Image parsing of crafted BMP logo files can copy data to a specific address during the DXE phase of UEFI execution". laptopone runs Insyde firmware too (Run 8: `efi: EFI v2.7 by INSYDE Corp.`); the record names Lenovo devices, so nothing here says laptopone is affected. CVE-2024-54085, in AMI's BMC firmware: "an Attacker may bypass authentication remotely through the Redfish Host Interface", scored 9.8 by NVD (CVSS 3.1) and 10.0 by AMI (CVSS 4.0). Both are fixed only by a firmware update.
"##))
    .about(
        "hours",
        "Drives with the HPE flaw fail at 32 768 hours of operation. A cluster's drives were all put into service on the same day and run day and night. After how many days do they fail?",
        f64::from(HPE_HOURS) / 24.0,
        0.5,
        "days",
        &format!(
            "About {} days: 32 768 / 24 = {}, which is HPE's \"3 years, 270 days 8 hours\" (3 × 365 + 270 = {} days and 8 hours). All of them within hours of each other, as the bulletin warns: a RAID 6 set loses data when its third drive goes, and here all of them go.\n\nThe tempting {} is the same time in years, not days; the tempting {} counts 2¹⁶ hours, one bit too many. A fleet bought in one batch and updated in one day is uniform, which is good for drift and bad for this: a firmware that runs out at the same hour everywhere fails everywhere at once.",
            tidy(f64::from(HPE_HOURS) / 24.0, 1),
            tidy(f64::from(HPE_HOURS) / 24.0, 2),
            3 * 365 + 270,
            tidy(f64::from(HPE_HOURS) / 24.0 / 365.0, 2),
            tidy(65_536.0 / 24.0, 0),
        ),
    )
    .hint("Hours to days: divide by 24.")
    .text(r##"
**Secure Boot** decides what firmware may start. UEFI keeps its keys in variables: **PK**, "The public Platform Key", which signs changes to **KEK**, "The Key Exchange Key Signature Database", which signs changes to **db**, "the authorized signature database", and **dbx**, "the forbidden signature database" (EDK II's names for the specification's variables). Ubuntu's documentation gives the chain: "Most x86 hardware comes with Microsoft certificates in firmware"; "Firmware validates the shim signature against the certificates in the firmware"; **shim** "contains an embedded trust database, which includes Canonical's signing certificate" and uses it to validate GRUB and the kernel, and GRUB "loads this signed kernel and validates its signature". shim also trusts **MOKs**, Machine Owner Keys, enrolled by the owner through MokManager at the console; Ubuntu's automatically generated MOK carries a module-signing-only usage and is "ignored when shim or GRUB validate images". Revocation goes in dbx, and shim's **SBAT** adds generation numbers because revoking by hash filled dbx: BootHole alone added "3 certificates and 150 image hashes", 10 kB "of the 32kB, or roughly one third, of revocation storage typically available".

The laptops (Run 27): `mokutil --sb-state` prints `SecureBoot enabled` on laptoptwo and `SecureBoot disabled` on the other two, and `mokutil --list-enrolled` lists one certificate on each, `CN=Canonical Ltd. Master Certificate Authority`, valid until 11 April 2042; no key of the machine's own is enrolled. On this course's server, a cloud VM: `This system doesn't support Secure Boot`.

**Measured boot** answers another question: not whether a stage may run, but exactly which one ran. Each stage hashes the next before starting it and **extends** a PCR of the TPM: PCR_new = H(PCR_old ‖ digest) (TCG's TPM 2.0 Library, Part 1, revision 1.59, 17.2): "After each Extend, the PCR value is unique for the specific order and combination of digest values". shim's `README.tpm`: "the Authenticode hash of the binary being loaded will be extended into PCR4 before SB verification", and "Any certificate in one of our certificate databases that matches a binary we try to load will be extended into PCR7". A server that knows the expected values can ask the TPM for signed PCRs and refuse a machine whose values differ: **attestation**.
"##)
    .figure(
        fig("fw-boot"),
        "A UEFI machine booting shim, GRUB and a kernel, as a model. Pick a stage (or press it) and what it is: the original, an update signed by its usual signer, your own build unsigned or signed with a MOK you enrolled for booting, or a version revoked in dbx. The checks follow Ubuntu's chain: the firmware checks shim against db and dbx; shim checks GRUB and the kernel against its own Canonical certificate, the enrolled MOKs and dbx. With Secure Boot off nothing is checked (the model's). Each binary's digest is the real SHA-256 of its label, standing for its Authenticode hash, extended into PCR 4 before it is checked: shim's README says so of what shim loads, and the model treats the firmware's load of shim the same way. PCR 7 gets the Secure Boot state, then each certificate that passed a stage, once each, named as shim's README names them (`db`, `Shim`, `MokListRT`). Both start at 32 zero bytes, and every other firmware measurement is left out (the model's). The recorded values are those of the original chain with Secure Boot on; attestation passes when both PCRs match them.",
    )
    .goal(
        "pcr",
        "Change the machine so that it still boots with Secure Boot on, but attestation fails.",
        fig("fw-boot"),
        "sb=1&boots=1&attest=0",
        &format!(
            "Any signed change: the kernel (or GRUB, or shim) updated by its usual signer, or GRUB or the kernel replaced by a build signed with your MOK. Secure Boot asks whether a binary is allowed, and a signed update is; measured boot records which binary ran, and a new one changes PCR 4. A vendor update leaves PCR 7 as it was (same certificate); a MOK-signed build changes PCR 7 as well, which tells the verifier that a key outside the vendor's was used. Over the figure's 250 settings: with Secure Boot on, {sb_boots} boot and {sb_attest} of them pass attestation (the original chain); with it off, {off_boots} boot and {off_attest} pass, because PCR 7 records that it was off.\n\nThe tempting reading is that a machine that boots under Secure Boot is the machine you expect: here {} of the {sb_boots} are not. And the inverse catch: every kernel update fails attestation in this model until the verifier learns the new values, so an attested fleet's update plan has to publish its expected PCRs with each release.",
            sb_boots - sb_attest,
        ),
    )
    .hint("Secure Boot only refuses what is unsigned or revoked. What does any new binary do to PCR 4?")
    .word(
        "extend",
        "A PCR starts as 32 zero bytes. It is extended with SHA-256 of the bytes `shim`, then with SHA-256 of the bytes `grub`, by PCR_new = SHA-256(PCR_old ‖ digest). What are the first 8 hex digits of the result?",
        &[q_short.as_str(), q_prefixed.as_str()],
        &format!(
            "`{}`. After the first extend the PCR is `{}…`; after the second, `{}…`. In Python: `pcr = bytes(32)`, then for each part `pcr = hashlib.sha256(pcr + hashlib.sha256(part).digest()).digest()`.\n\nThe tempting `{}` extends in the other order: the same two binaries loaded the other way round give another value, which is the point. `{}` hashes the text `shimgrub`, and `{}` hashes the two digests without the starting zeros: neither is an extend. Each value hashes the one before, so a later stage cannot choose what it extends to make the PCR match a chain that did not run, short of breaking SHA-256 (my reading of 17.2).",
            &q_pcr[..8],
            &q_first[..16],
            &q_pcr[..16],
            &q_swapped[..8],
            &q_concat[..8],
            &q_pair[..8],
        ),
    )
    .hint("import hashlib; pcr = bytes(32); then extend twice: pcr = hashlib.sha256(pcr + hashlib.sha256(b\"shim\").digest()).digest()")
    .text(&format!(r##"
**Burn-in and acceptance.** *Failure* drew the bathtub and its model's burn-in: run new parts hard so the weak ones fail on the bench, its 24 days for a weak part's mean of 10 days being that model's numbers, not a rule. On Titan, where application interruptions came "more than 40 hours" apart against an estimate of 11.7 hours from the vendor's GPU MTBF, Tiwari and others pointed to "rigorous stress tests and high-standard acceptance tests": a whole system's time between failures, not one part's lifetime. What each test finds:

- **Memory**: Memtest86+ (v9.10, started from a USB drive in place of an OS) writes and checks patterns over the memory; from v9.10 "each NUMA node of a multi-socket or multi-node system now tests its own local memory in parallel", which "roughly halves the duration of a pass on multi-socket servers".
- **CPU and memory under load**: stress-ng, "originally intended to make a machine work hard and trip hardware issues such as thermal overruns", for example `sudo stress-ng --log-file example.log --vm 2 --vm-bytes 95% --klog-check -v -t 1h --vmstat 10 --verify` from its README (`--klog-check` watches the kernel log, `--verify` checks results).
- **Drives**: a long `fio` job, with the SMART / Health log of *Disks and flash* read before and after: new media errors or spare used are the finding, not the bandwidth.
- **GPUs**: a sustained load and *GPU health*'s `dcgmi diag -r 4` ("< 2.25 hours on 8 GPU systems"); and **links**: a sustained transfer over every port, with the error counters read before and after.

Record before and after: every firmware version (the inventory above), SMART, memory error counts, the tests' logs. How long: one vendor publishes recipe lengths. AMD's Instinct Kubernetes reference architecture ("GPU Server Intake & Validation") runs its AGFHC field health check with recipes from `all_lvl1` ("~5 min", "Quick sanity check") through `all_burnin_4h` ("Extended burn-in"), `all_burnin_12h` ("Production qualification") to `all_burnin_24h` ("Maximum stress validation"). Those are one vendor's recipes for its GPUs, not a standard; no operator's own length was found in the pages read here. Operators describe the whole as **acceptance**. LUMI, at its acceptance (1 February 2023): "tens of thousands of individual technical components; GPUs, processors, memory DIMMs, hard disk drives, data cables, switches and so on – all of which need to be triaged and vetted before the system is ready", then "system's performance verified with accepted benchmarks"; JUPITER was on the June 2025 TOP500 "even before its final acceptance" (Jülich, 10 June 2025), so the HPL run of a list entry is not the acceptance. Per node, the result is a checklist: versions at the bundle, each test passed with its log, counters unchanged, signed and dated, and the node goes into the scheduler only then.

Node-hours are the price: 16 nodes running two tests of 24 h one after the other are 16 × 2 × 24 = {} node-hours, two days of the cluster before its first job.
"##,
        grouped(16 * 2 * 24),
    ))
    .figure(
        fig("fw-burnin"),
        &format!(
            "A burn-in of the course's 16 nodes, as a model. Press a test to switch it on or off and set the hours; the tests run one after another on every node, so a plan costs 16 × tests × hours node-hours. The model's latent faults, expected over the 16 nodes: memory {}, CPU {}, drive {}, GPU {}, link {} (NIC, cable or transceiver). Each test finds each kind at a constant rate per hour, the model's: the memory test memory 0.10 and CPU 0.02; the CPU and memory stress CPU 0.15 and memory 0.03; the drive test drives 0.08; the GPU load GPUs 0.10; the transfer links 0.20; a fault is caught with probability 1 − e^(−Σ rate × hours). The bars are the shares caught.",
            tidy(LATENT[0], 1),
            tidy(LATENT[1], 1),
            tidy(LATENT[2], 1),
            tidy(LATENT[3], 1),
            tidy(LATENT[4], 1),
        ),
    )
    .goal(
        "burnin",
        "Find the cheapest plan, in node-hours, that catches at least 90% of the memory faults and 90% of the drive faults.",
        fig("fw-burnin"),
        "cheap=1",
        &format!(
            "The memory test and the drive test for {} h each: {} node-hours, catching {} of memory faults and {} of drive faults. The drive test sets the hours: ln 10 / 0.08 = {} h, so {} h on the slider's steps of 2; at {} h it catches only {}. The memory test would need only ln 10 / 0.10 = {} h, but in this model one slider sets both.\n\nThe plan still leaves {} faults of the 5.5 expected, 2 of them the GPU and link faults, which no chosen test looks at, and most of the rest CPU faults, which the memory test finds only slowly. Adding the GPU load costs {} node-hours more and catches {} of GPU faults; without it, no plan catches a single GPU fault at any hours, because nothing else in the model exercises a GPU. All five tests at {} h cost {} node-hours. The tempting plan adds the stress test for its 0.03 of memory: it costs {} h a node and lowers no hours, because the drives still need {} h.",
            plan.1,
            grouped(u128::from(Burnin::node_hours(plan.0, plan.1))),
            pct(plan_p[0]),
            pct(plan_p[2]),
            tidy(10_f64.ln() / RATE[2][2], 2),
            plan.1,
            plan.1 - 2,
            pct(plan_short[2]),
            tidy(10_f64.ln() / RATE[0][0], 2),
            tidy(plan_left, 2),
            grouped(u128::from(Burnin::node_hours(with_gpu, plan.1) - Burnin::node_hours(plan.0, plan.1))),
            pct(gpu_p[3]),
            plan.1,
            grouped(u128::from(Burnin::node_hours(all_tests, plan.1))),
            plan.1,
            plan.1,
        ),
    )
    .hint("Switch on only the tests that find memory and drive faults, then lower the hours until one of the two falls under 90%.")
    .text(
        "**What you can do now**

- List a server's firmware, read its versions from the ESRT, `/sys/class/dmi`, `nvidia-smi`, `nvme` and Redfish's `FirmwareInventory`, and turn an ESRT version into hex.
- Tell microcode loaded by the kernel at boot from microcode a BIOS carries, and say which an advisory's fix needs.
- Update through Redfish's `SimpleUpdate` or a multipart push, a UEFI capsule, or fwupd with the LVFS, and say what each one checks.
- Roll a bundle over a fleet in waves behind a canary, the BMC before the BIOS, and say what a canary cannot tell you.
- Say which failures brick a single-bank device and not a dual-bank one, and read an NVMe drive's slots.
- Tell what Secure Boot refuses from what measured boot records, and compute a PCR after extends.
- Plan a burn-in by the faults it must catch and its node-hours, and close it with a signed checklist per node.

Next: when something breaks.",
    )
}

// A fleet rolled to a bundle: fw-fleet.

/// The model's 16 nodes: BIOS, BMC, NIC and drive versions, each as an
/// integer (BIOS 23 is 2.3, BMC 50 is 5.0, NIC 36 is 22.36, drive 31 is 3.1).
const FLEET: [[u32; 4]; 16] = [
    [23, 50, 36, 32],
    [21, 48, 31, 31],
    [22, 50, 36, 32],
    [21, 48, 31, 30],
    [23, 50, 41, 31],
    [22, 48, 36, 32],
    [24, 51, 41, 32],
    [21, 48, 31, 30],
    [23, 50, 36, 31],
    [22, 50, 41, 32],
    [21, 48, 31, 31],
    [23, 51, 41, 32],
    [22, 48, 36, 30],
    [24, 50, 41, 32],
    [21, 48, 31, 31],
    [23, 50, 36, 32],
];
const COMPONENTS: [&str; 4] = ["BIOS", "BMC", "NIC", "Drive"];
const BUNDLES: [&str; 2] = ["24.1", "24.2"];
/// The oldest BMC under which BIOS 2.4 may be written (the model's rule).
const BMC_FOR_BIOS: u32 = 50;
/// The NIC version that fails its check (the model's).
const BAD_NIC: u32 = 40;
/// The most nodes out at once (the model's).
const CAP: usize = 4;

/// The target versions of a bundle.
fn target(bundle: usize) -> [u32; 4] {
    [24, 51, if bundle == 0 { BAD_NIC } else { 41 }, 32]
}

/// A version as written.
fn version(component: usize, v: u32) -> String {
    if component == 2 {
        format!("22.{v}")
    } else {
        format!("{}.{}", v / 10, v % 10)
    }
}

/// Distinct versions of each component at the start.
fn start_distinct() -> [usize; 4] {
    std::array::from_fn(|c| {
        let mut seen: Vec<u32> = FLEET.iter().map(|n| n[c]).collect();
        seen.sort_unstable();
        seen.dedup();
        seen.len()
    })
}

/// Component-node pairs not at the bundle's target at the start.
fn start_mismatches(bundle: usize) -> usize {
    let t = target(bundle);
    FLEET
        .iter()
        .map(|n| n.iter().zip(t).filter(|(v, t)| **v != *t).count())
        .sum()
}

/// How a node's update ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeEnd {
    Untouched,
    Updated,
    Bricked,
    RolledBack,
}

/// A rollout's result.
#[derive(Clone, Debug)]
struct Rollout {
    versions: [[u32; 4]; 16],
    ends: [NodeEnd; 16],
    /// Each node's wave, from 0 (the canary when there is one).
    wave_of: [usize; 16],
    planned: usize,
    ran: usize,
    bundle: usize,
}

impl Rollout {
    fn count(&self, end: NodeEnd) -> usize {
        self.ends.iter().filter(|e| **e == end).count()
    }

    /// Component-node pairs off target, on the nodes that still work.
    fn mismatches(&self) -> usize {
        let t = target(self.bundle);
        (0..16)
            .filter(|&i| self.ends[i] != NodeEnd::Bricked)
            .map(|i| {
                self.versions[i]
                    .iter()
                    .zip(t)
                    .filter(|(v, t)| **v != *t)
                    .count()
            })
            .sum()
    }

    /// Distinct versions of each component on the nodes that work.
    fn distinct(&self) -> [usize; 4] {
        std::array::from_fn(|c| {
            let mut seen: Vec<u32> = (0..16)
                .filter(|&i| self.ends[i] != NodeEnd::Bricked)
                .map(|i| self.versions[i][c])
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        })
    }

    fn done(&self) -> bool {
        self.mismatches() == 0 && self.count(NodeEnd::Bricked) == 0
    }
}

/// The fleet figure.
#[derive(Clone, Debug)]
pub struct Fleet {
    bundle: usize,
    bios_first: bool,
    canary: bool,
    size: usize,
}

impl Fleet {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            bundle: usize::try_from(spec.whole("bundle", 0).clamp(0, 1)).unwrap_or(0),
            bios_first: spec.flag("bios_first"),
            canary: spec.flag("canary"),
            size: stop(spec.number("size", 16.0), 1, 16) as usize,
        }
    }

    /// One node updated in the picked order.
    fn update(start: [u32; 4], bundle: usize, bios_first: bool) -> ([u32; 4], NodeEnd) {
        let t = target(bundle);
        let mut v = start;
        let order = if bios_first {
            [0, 1, 2, 3]
        } else {
            [1, 0, 2, 3]
        };
        for c in order {
            if v[c] >= t[c] {
                continue;
            }
            if c == 0 && v[1] < BMC_FOR_BIOS {
                return (v, NodeEnd::Bricked);
            }
            if c == 2 && t[2] == BAD_NIC {
                return (v, NodeEnd::RolledBack);
            }
            v[c] = t[c];
        }
        (v, NodeEnd::Updated)
    }

    /// The waves: node indices in order.
    fn waves(canary: bool, size: usize) -> Vec<Vec<usize>> {
        let first = usize::from(canary);
        let mut waves = Vec::new();
        if canary {
            waves.push(vec![0]);
        }
        let rest: Vec<usize> = (first..16).collect();
        for chunk in rest.chunks(size.max(1)) {
            waves.push(chunk.to_vec());
        }
        waves
    }

    fn rollout(bundle: usize, bios_first: bool, canary: bool, size: usize) -> Rollout {
        let waves = Self::waves(canary, size);
        let mut r = Rollout {
            versions: FLEET,
            ends: [NodeEnd::Untouched; 16],
            wave_of: [0; 16],
            planned: waves.len(),
            ran: 0,
            bundle,
        };
        for (w, nodes) in waves.iter().enumerate() {
            for &i in nodes {
                r.wave_of[i] = w;
            }
        }
        for nodes in &waves {
            r.ran += 1;
            let mut stopped = false;
            for &i in nodes {
                let (v, end) = Self::update(FLEET[i], bundle, bios_first);
                r.versions[i] = v;
                r.ends[i] = end;
                stopped |= end != NodeEnd::Updated;
            }
            if stopped {
                break;
            }
        }
        r
    }

    /// The fewest waves that finish with a canary, within the cap.
    fn fewest_with_canary() -> usize {
        (1..=CAP)
            .map(|s| Self::rollout(1, false, true, s))
            .filter(Rollout::done)
            .map(|r| r.planned)
            .min()
            .unwrap_or(usize::MAX)
    }

    /// Of the figure's 64 plans with the BIOS first, how many brick a node.
    fn bios_first_bricking_plans() -> usize {
        let mut n = 0;
        for bundle in 0..2 {
            for canary in [false, true] {
                for size in 1..=16 {
                    if Self::rollout(bundle, true, canary, size).count(NodeEnd::Bricked) > 0 {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn now(&self) -> Rollout {
        Self::rollout(self.bundle, self.bios_first, self.canary, self.size)
    }
}

impl Figure for Fleet {
    fn size(&self) -> (u32, u32) {
        (400, 350)
    }

    #[allow(clippy::cast_precision_loss, clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.now();
        let t = target(self.bundle);
        let x0 = 72.0;
        let w = 82.0;
        svg.text((4.0, 14.0), "lf-small lf-bold", "Node");
        svg.text((42.0, 14.0), "lf-small lf-bold", "Wave");
        for (c, name) in COMPONENTS.iter().enumerate() {
            svg.text(
                (x0 + w * c as f64 + 40.0, 14.0),
                "lf-mid lf-small lf-bold",
                &format!("{name} {}", version(c, t[c])),
            );
        }
        for i in 0..16 {
            let y = 20.0 + 15.0 * i as f64;
            svg.text((4.0, y + 11.0), "lf-small", &format!("n{}", i + 1));
            let wave = if self.canary && r.wave_of[i] == 0 {
                "C".to_owned()
            } else {
                format!("W{}", r.wave_of[i] + usize::from(!self.canary))
            };
            let ran = r.ends[i] != NodeEnd::Untouched;
            svg.text(
                (42.0, y + 11.0),
                if ran { "lf-small" } else { "lf-small lf-muted" },
                &wave,
            );
            if r.ends[i] == NodeEnd::Bricked {
                svg.rect((x0, y, w * 4.0 - 2.0, 13.0), 2.0, "lf-fill-bad");
                svg.text(
                    (x0 + 2.0 * w, y + 10.5),
                    "lf-mid lf-small",
                    &format!(
                        "bricked: BIOS written under BMC {}",
                        version(1, r.versions[i][1])
                    ),
                );
                continue;
            }
            for c in 0..4 {
                let v = r.versions[i][c];
                let failed = r.ends[i] == NodeEnd::RolledBack && c == 2;
                let class = if failed {
                    "lf-fill-bad"
                } else if v == t[c] {
                    "lf-fill-good"
                } else {
                    "lf-fill-warn"
                };
                let x = x0 + w * c as f64;
                svg.rect((x, y, w - 2.0, 13.0), 2.0, class);
                let label = if failed {
                    format!("{} fell back", version(c, v))
                } else if v == t[c] {
                    version(c, v)
                } else if v > t[c] {
                    format!("{} newer", version(c, v))
                } else {
                    format!("{} old", version(c, v))
                };
                svg.text((x + 40.0, y + 10.0), "lf-mid lf-tiny", &label);
            }
        }
        let plan = if self.canary {
            format!("Canary, then waves of {}", self.size)
        } else {
            format!("Waves of {}", self.size)
        };
        let out = if self.size > CAP {
            format!("; {} out at once, over the cap of {CAP}", self.size)
        } else {
            String::new()
        };
        svg.text((4.0, 276.0), "lf-small", &format!("{plan}{out}"));
        let ran = if r.ran < r.planned {
            format!("Stopped after wave {} of {}", r.ran, r.planned)
        } else {
            format!("All {} waves ran", r.planned)
        };
        svg.text(
            (4.0, 294.0),
            "lf-small",
            &format!(
                "{ran}: {} bricked, {} fallen back",
                r.count(NodeEnd::Bricked),
                r.count(NodeEnd::RolledBack)
            ),
        );
        let d = r.distinct();
        svg.text(
            (4.0, 312.0),
            "lf-small",
            &format!(
                "Off target: {}; versions in use: BIOS {}, BMC {}, NIC {}, drive {}",
                r.mismatches(),
                d[0],
                d[1],
                d[2],
                d[3]
            ),
        );
        let verdict = if r.done() {
            ("lf-small lf-good", "Every node is at the bundle")
        } else if r.count(NodeEnd::Bricked) > 0 {
            (
                "lf-small lf-bad",
                "A node is bricked: it needs hands, not a retry",
            )
        } else {
            ("lf-small lf-warn", "The fleet is not at the bundle")
        };
        svg.text((4.0, 334.0), verdict.0, verdict.1);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("bundle", "Bundle", &BUNDLES, self.bundle),
            pick(
                "order",
                "Order on each node",
                &["BMC first", "BIOS first"],
                usize::from(self.bios_first),
            ),
            toggle("canary", "Canary first", self.canary),
            slider(
                "size",
                "Nodes a wave",
                (1.0, 16.0, 1.0),
                self.size as f64,
                format!("{}", self.size),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(b) = action.picked("bundle") {
            self.bundle = b.min(1);
        }
        if let Some(o) = action.picked("order") {
            self.bios_first = o == 1;
        }
        if action.pressed() == Some("canary") {
            self.canary = !self.canary;
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 1, 16) as usize;
        }
    }

    fn readout(&self) -> String {
        let r = self.now();
        format!(
            "Bundle {}, {}, {}waves of {}: {} of {} waves ran, {} nodes bricked, {} fallen back, {} component versions off target.",
            BUNDLES[self.bundle],
            if self.bios_first {
                "BIOS first"
            } else {
                "BMC first"
            },
            if self.canary { "a canary, then " } else { "" },
            self.size,
            r.ran,
            r.planned,
            r.count(NodeEnd::Bricked),
            r.count(NodeEnd::RolledBack),
            r.mismatches(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.now();
        all_wanted(goal, |key, want| match key {
            "done" => flag(want, r.done()),
            "canary" => flag(want, self.canary),
            "fewest" => flag(
                want,
                self.size <= CAP && r.done() && r.planned == Self::fewest_with_canary(),
            ),
            "bricked" => flag(want, r.count(NodeEnd::Bricked) > 0),
            _ => false,
        })
    }
}

// One update as a state machine: fw-flash.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    PowerCut,
    Interrupted,
    BadImage,
}

const FAULTS: [Fault; 4] = [
    Fault::None,
    Fault::PowerCut,
    Fault::Interrupted,
    Fault::BadImage,
];
const FAULT_NAMES: [&str; 4] = ["None", "Power cut", "Interrupted write", "Bad image"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// The new firmware runs (or will at the next reboot).
    Completed,
    /// Nothing written that matters: the old firmware runs.
    Harmless,
    /// The new image did not start; the old bank runs again.
    FellBack,
    /// Nothing can start.
    Bricked,
    /// Runs now from memory; nothing can start at the next reboot.
    BrickedLater,
}

impl Outcome {
    fn bricks(self) -> bool {
        matches!(self, Self::Bricked | Self::BrickedLater)
    }

    fn safe(self) -> bool {
        matches!(self, Self::Harmless | Self::FellBack)
    }
}

/// Step names; the fourth and fifth depend on the banks.
fn step_name(step: u32, dual: bool) -> &'static str {
    match (step, dual) {
        (1, _) => "Download",
        (2, _) => "Verify signature",
        (3, _) => "Stage on device",
        (4, false) => "Write the flash",
        (4, true) => "Write bank B",
        (5, false) => "(no switch)",
        (5, true) => "Switch to bank B",
        (6, _) => "Reboot",
        _ => "Check version",
    }
}

/// The step at which a run ends, and how.
fn outcome(dual: bool, fault: Fault, at: u32) -> (u32, Outcome) {
    match fault {
        Fault::None => (7, Outcome::Completed),
        Fault::BadImage => (
            6,
            if dual {
                Outcome::FellBack
            } else {
                Outcome::Bricked
            },
        ),
        Fault::PowerCut => match at {
            1..=3 => (at, Outcome::Harmless),
            4 => (
                4,
                if dual {
                    Outcome::Harmless
                } else {
                    Outcome::Bricked
                },
            ),
            5 if dual => (5, Outcome::Harmless),
            _ => (at, Outcome::Completed),
        },
        Fault::Interrupted => match at {
            1..=3 => (at, Outcome::Harmless),
            4 => (
                4,
                if dual {
                    Outcome::Harmless
                } else {
                    Outcome::BrickedLater
                },
            ),
            5 if dual => (5, Outcome::Harmless),
            _ => (at, Outcome::Completed),
        },
    }
}

/// A bank's name, what it holds, and whether it boots.
type Bank = (&'static str, String, bool);

/// The flash figure.
#[derive(Clone, Debug)]
pub struct Flash {
    dual: bool,
    fault: usize,
    at: u32,
    step: u32,
}

impl Flash {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            dual: spec.flag("dual"),
            fault: usize::try_from(spec.whole("fault", 0).clamp(0, 3)).unwrap_or(0),
            at: stop(spec.number("at", 4.0), 1, 7),
            step: 0,
        }
    }

    fn fault(&self) -> Fault {
        FAULTS[self.fault]
    }

    fn end(&self) -> (u32, Outcome) {
        outcome(self.dual, self.fault(), self.at)
    }

    fn finished(&self) -> bool {
        self.step >= self.end().0
    }

    /// Settings with a failure that brick a single bank, a dual bank, and
    /// all such settings.
    fn brick_counts() -> (usize, usize, usize) {
        let mut single = 0;
        let mut dual = 0;
        let mut all = 0;
        for fault in [Fault::PowerCut, Fault::Interrupted, Fault::BadImage] {
            for at in 1..=7 {
                all += 1;
                single += usize::from(outcome(false, fault, at).1.bricks());
                dual += usize::from(outcome(true, fault, at).1.bricks());
            }
        }
        (single, dual, all)
    }

    /// What each bank holds now, which one boots, and what runs.
    fn banks(&self) -> (Vec<Bank>, String) {
        let (stop_at, end) = self.end();
        let done = self.finished();
        let s = self.step;
        let new = if self.fault() == Fault::BadImage {
            "v1.3 (bad build)"
        } else {
            "v1.3"
        };
        let cut_write =
            done && stop_at == 4 && matches!(self.fault(), Fault::PowerCut | Fault::Interrupted);
        let written = if cut_write {
            "v1.3, half written".to_owned()
        } else if s >= 4 {
            new.to_owned()
        } else {
            String::new()
        };
        if self.dual {
            let b = if written.is_empty() {
                "v1.1 (previous)".to_owned()
            } else {
                written
            };
            let switched = s >= 5 && !(done && stop_at <= 5);
            let fell = done && end == Outcome::FellBack;
            let boot_b = switched && !fell;
            let running = if fell {
                "v1.2 from A: B failed to start".to_owned()
            } else if boot_b && s >= 6 {
                "v1.3 from bank B".to_owned()
            } else {
                "v1.2 from bank A".to_owned()
            };
            (
                vec![
                    ("Bank A", "v1.2".to_owned(), !boot_b),
                    ("Bank B", b, boot_b),
                ],
                running,
            )
        } else {
            let content = if written.is_empty() {
                "v1.2".to_owned()
            } else {
                written
            };
            let running = match (done, end) {
                (true, Outcome::Bricked) => "nothing can start".to_owned(),
                (true, Outcome::BrickedLater) => "v1.2, until the next reboot".to_owned(),
                _ if s >= 6 && end == Outcome::Completed => "v1.3".to_owned(),
                _ => "v1.2".to_owned(),
            };
            (vec![("Flash", content, true)], running)
        }
    }

    fn verdict(&self) -> String {
        let (_, end) = self.end();
        match end {
            Outcome::Completed => "The new firmware runs (after a restart if the run stopped)",
            Outcome::Harmless => "Harmless: the old firmware runs; run the update again",
            Outcome::FellBack => "Fell back: the old firmware runs; the update failed",
            Outcome::Bricked => "Bricked: nothing can start; recovery needs hands",
            Outcome::BrickedLater => "Bricked at the next reboot, though it runs now",
        }
        .to_owned()
    }
}

impl Figure for Flash {
    fn size(&self) -> (u32, u32) {
        (400, 240)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (stop_at, _) = self.end();
        let done = self.finished();
        svg.text((4.0, 14.0), "lf-small lf-bold", "Steps");
        for step in 1..=7_u32 {
            let y = 22.0 + 26.0 * f64::from(step - 1);
            let class = if step == self.step {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            svg.rect((4.0, y, 196.0, 22.0), 4.0, class);
            let struck = match self.fault() {
                Fault::None => false,
                Fault::BadImage => step == 6,
                _ => step == self.at,
            };
            let (mark, class) = if step <= self.step {
                if done && step == stop_at && self.fault() != Fault::None {
                    ("struck", "lf-small lf-end lf-bad")
                } else {
                    ("done", "lf-small lf-end lf-good")
                }
            } else if done {
                ("not run", "lf-small lf-end lf-muted")
            } else if struck {
                ("fault here", "lf-small lf-end lf-warn")
            } else {
                ("", "lf-small lf-end lf-muted")
            };
            svg.text(
                (12.0, y + 15.0),
                "lf-small",
                &format!("{step} {}", step_name(step, self.dual)),
            );
            svg.text((196.0, y + 15.0), class, mark);
        }
        let (banks, running) = self.banks();
        svg.text((214.0, 14.0), "lf-small lf-bold", "Flash");
        for (k, (name, content, boot)) in banks.iter().enumerate() {
            let y = 22.0 + 64.0 * k as f64;
            let class = if content.contains("half") || content.contains("bad") {
                "lf-fill-warn"
            } else {
                "lf-c3"
            };
            svg.rect((214.0, y, 182.0, 54.0), 4.0, class);
            svg.text((222.0, y + 18.0), "lf-small lf-bold", name);
            if *boot {
                svg.text((388.0, y + 18.0), "lf-small lf-end", "boots");
            }
            svg.text((222.0, y + 40.0), "lf-small", content);
        }
        svg.text((214.0, 170.0), "lf-small lf-bold", "Runs now");
        svg.text((214.0, 188.0), "lf-small", &running);
        let class = match self.end().1 {
            Outcome::Bricked | Outcome::BrickedLater => "lf-small lf-bad",
            Outcome::Completed => "lf-small lf-good",
            _ => "lf-small lf-warn",
        };
        if done {
            svg.text((4.0, 228.0), class, &self.verdict());
        } else {
            svg.text(
                (4.0, 228.0),
                "lf-small lf-muted",
                &format!(
                    "Press Next step: {} done",
                    crate::kit::counted(self.step as usize, "step", "steps")
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "device",
                "Device",
                &["Single bank", "Dual bank"],
                usize::from(self.dual),
            ),
            pick("fault", "Failure", &FAULT_NAMES, self.fault),
            slider(
                "at",
                "Strikes during step",
                (1.0, 7.0, 1.0),
                f64::from(self.at),
                format!("{}", self.at),
            ),
            button(
                "step",
                if self.finished() {
                    "Run again"
                } else {
                    "Next step"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(d) = action.picked("device") {
            self.dual = d == 1;
            self.step = 0;
        }
        if let Some(f) = action.picked("fault") {
            self.fault = f.min(3);
            self.step = 0;
        }
        if let Some(v) = action.set("at") {
            self.at = stop(v, 1, 7);
            self.step = 0;
        }
        if action.pressed() == Some("step") {
            if self.finished() {
                self.step = 0;
            } else {
                self.step += 1;
            }
        }
    }

    fn readout(&self) -> String {
        let device = if self.dual {
            "Dual-bank"
        } else {
            "Single-bank"
        };
        let fault = match self.fault() {
            Fault::None => "no failure".to_owned(),
            Fault::BadImage => "a bad image (the step does not matter)".to_owned(),
            f => format!(
                "a {} during step {}",
                if f == Fault::PowerCut {
                    "power cut"
                } else {
                    "interrupted write"
                },
                self.at
            ),
        };
        let (_, running) = self.banks();
        if self.finished() {
            format!(
                "{device} device, {fault}: the run ended at step {}; running {running}. {}.",
                self.step,
                self.verdict()
            )
        } else {
            format!(
                "{device} device, {fault}: {} steps done of {}; running {running}.",
                self.step,
                self.end().0
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "saved" => {
                let single = outcome(false, self.fault(), self.at).1;
                flag(
                    want,
                    self.dual && self.finished() && self.end().1.safe() && single.bricks(),
                )
            }
            "dual" => flag(want, self.dual),
            "finished" => flag(want, self.finished()),
            _ => false,
        })
    }
}

// A burn-in plan: fw-burnin.

const TESTS: [&str; 5] = [
    "Memory test",
    "CPU and memory stress",
    "Drive test",
    "GPU load",
    "Network transfer",
];
const TOOLS: [&str; 5] = [
    "memtest86+",
    "stress-ng",
    "fio, SMART before and after",
    "sustained, all GPUs",
    "every port, counters",
];
const KINDS: [&str; 5] = ["Memory", "CPU", "Drive", "GPU", "Link"];
/// Latent faults expected over the 16 nodes, by kind (the model's).
const LATENT: [f64; 5] = [2.0, 0.5, 1.0, 1.0, 1.0];
/// Each test's chance an hour of finding a fault of each kind (the
/// model's), by test, then kind.
const RATE: [[f64; 5]; 5] = [
    [0.10, 0.02, 0.0, 0.0, 0.0],
    [0.03, 0.15, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.08, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.10, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.20],
];
const BURN_NODES: u32 = 16;
const MAX_HOURS: u32 = 72;

/// The burn-in figure.
#[derive(Clone, Debug)]
pub struct Burnin {
    on: [bool; 5],
    hours: u32,
}

impl Burnin {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut on = [false; 5];
        on[0] = true;
        Self {
            on,
            hours: stop(spec.number("hours", 8.0) / 2.0, 0, MAX_HOURS / 2) * 2,
        }
    }

    /// The share of each kind caught.
    fn caught(on: [bool; 5], hours: u32) -> [f64; 5] {
        std::array::from_fn(|k| {
            let rate: f64 = (0..5).filter(|&t| on[t]).map(|t| RATE[t][k]).sum();
            -(-rate * f64::from(hours)).exp_m1()
        })
    }

    fn node_hours(on: [bool; 5], hours: u32) -> u32 {
        let tests = on.iter().filter(|o| **o).count() as u32;
        BURN_NODES * tests * hours
    }

    /// Faults expected to be left after the plan.
    fn left(on: [bool; 5], hours: u32) -> f64 {
        let p = Self::caught(on, hours);
        (0..5).map(|k| LATENT[k] * (1.0 - p[k])).sum()
    }

    fn meets(on: [bool; 5], hours: u32) -> bool {
        let p = Self::caught(on, hours);
        p[0] >= 0.9 && p[2] >= 0.9
    }

    /// Every plan the figure allows.
    fn plans() -> impl Iterator<Item = ([bool; 5], u32)> {
        (0..32_u32).flat_map(|mask| {
            let on: [bool; 5] = std::array::from_fn(|t| mask & (1 << t) != 0);
            (0..=MAX_HOURS / 2).map(move |h| (on, h * 2))
        })
    }

    /// The cheapest plan meeting the goal.
    fn cheapest() -> ([bool; 5], u32) {
        Self::plans()
            .filter(|(on, h)| Self::meets(*on, *h))
            .min_by_key(|(on, h)| Self::node_hours(*on, *h))
            .unwrap_or(([true; 5], MAX_HOURS))
    }
}

impl Figure for Burnin {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((4.0, 14.0), "lf-small lf-bold", "Tests (press)");
        for (t, name) in TESTS.iter().enumerate() {
            let y = 22.0 + 40.0 * t as f64;
            let on = self.on[t];
            svg.hit(
                &format!("test:{t}"),
                &format!("{name}, {}", if on { "on" } else { "off" }),
                |s| {
                    s.rect(
                        (4.0, y, 186.0, 34.0),
                        4.0,
                        if on { "lf-c2 lf-chosen" } else { "lf-box" },
                    );
                    s.text((12.0, y + 14.0), "lf-small lf-bold", name);
                    s.text(
                        (12.0, y + 28.0),
                        "lf-small",
                        &if on {
                            format!("on, {} h: {}", self.hours, TOOLS[t])
                        } else {
                            format!("off: {}", TOOLS[t])
                        },
                    );
                },
            );
        }
        let p = Self::caught(self.on, self.hours);
        svg.text((206.0, 14.0), "lf-small lf-bold", "Latent faults caught");
        for (k, kind) in KINDS.iter().enumerate() {
            let y = 22.0 + 40.0 * k as f64;
            svg.text(
                (206.0, y + 12.0),
                "lf-small",
                &format!(
                    "{kind}: {} of {}",
                    tidy(LATENT[k] * p[k], 2),
                    tidy(LATENT[k], 1)
                ),
            );
            svg.rect((206.0, y + 18.0, 180.0, 12.0), 2.0, "lf-box");
            if p[k] > 0.0 {
                svg.rect(
                    (206.0, y + 18.0, (180.0 * p[k]).max(2.0), 12.0),
                    2.0,
                    if p[k] >= 0.9 {
                        "lf-fill-good"
                    } else {
                        "lf-fill-warn"
                    },
                );
            }
            svg.text((390.0, y + 28.0), "lf-tiny lf-end", &pct(p[k]));
        }
        let nh = Self::node_hours(self.on, self.hours);
        let tests = self.on.iter().filter(|o| **o).count() as u32;
        svg.text(
            (4.0, 236.0),
            "lf-small",
            &format!(
                "16 nodes × {} × {} h = {} node-hours ({} h a node)",
                crate::kit::counted(tests as usize, "test", "tests"),
                self.hours,
                grouped(u128::from(nh)),
                tests * self.hours
            ),
        );
        svg.text(
            (4.0, 256.0),
            "lf-small",
            &format!(
                "Faults expected to pass into production: {} of {}",
                tidy(Self::left(self.on, self.hours), 2),
                tidy(LATENT.iter().sum::<f64>(), 1)
            ),
        );
        let ok = Self::meets(self.on, self.hours);
        svg.text(
            (4.0, 280.0),
            if ok {
                "lf-small lf-good"
            } else {
                "lf-small lf-muted"
            },
            if ok {
                "At least 90% of memory and drive faults caught"
            } else {
                "Under 90% of memory or drive faults caught"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "hours",
            "Hours each test",
            (0.0, f64::from(MAX_HOURS), 2.0),
            f64::from(self.hours),
            format!("{} h", self.hours),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("hours") {
            self.hours = stop(v / 2.0, 0, MAX_HOURS / 2) * 2;
        }
        if let Some(t) = action.hit("test:").and_then(|t| t.parse::<usize>().ok())
            && t < 5
        {
            self.on[t] = !self.on[t];
        }
    }

    fn readout(&self) -> String {
        let on: Vec<&str> = (0..5).filter(|&t| self.on[t]).map(|t| TESTS[t]).collect();
        let p = Self::caught(self.on, self.hours);
        format!(
            "{} for {} h each costs {} node-hours and catches {} of memory, {} of CPU, {} of drive, {} of GPU and {} of link faults.",
            if on.is_empty() {
                "No test".to_owned()
            } else {
                on.join(", ")
            },
            self.hours,
            grouped(u128::from(Self::node_hours(self.on, self.hours))),
            pct(p[0]),
            pct(p[1]),
            pct(p[2]),
            pct(p[3]),
            pct(p[4]),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cheap" => {
                let best = Self::cheapest();
                flag(
                    want,
                    Self::meets(self.on, self.hours)
                        && Self::node_hours(self.on, self.hours)
                            == Self::node_hours(best.0, best.1),
                )
            }
            "gpu" => flag(want, Self::caught(self.on, self.hours)[3] > 0.0),
            _ => false,
        })
    }
}

// A Secure Boot chain with measured boot: fw-boot.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Original,
    Update,
    Unsigned,
    Mok,
    Revoked,
}

const CHANGES: [Change; 5] = [
    Change::Original,
    Change::Update,
    Change::Unsigned,
    Change::Mok,
    Change::Revoked,
];
const CHANGE_NAMES: [&str; 5] = [
    "Original",
    "Update, usual signer",
    "Own build, unsigned",
    "Own build, signed with your MOK",
    "Revoked in dbx",
];
const STAGES: [&str; 3] = ["shim", "GRUB", "kernel"];
const FILES: [&str; 3] = ["shimx64.efi", "grubx64.efi", "vmlinuz"];

/// How a stage fared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    /// Passed, by this certificate (as PCR 7's log names it).
    Passed(&'static str),
    Refused(&'static str),
    Unchecked,
    NotReached,
}

/// A boot's result.
#[derive(Clone, Debug)]
struct Booted {
    checks: [Check; 3],
    pcr4: [u8; 32],
    pcr7: [u8; 32],
}

impl Booted {
    fn boots(&self) -> bool {
        self.checks
            .iter()
            .all(|c| matches!(c, Check::Passed(_) | Check::Unchecked))
    }
}

/// The label whose digest stands for a binary.
fn image(stage: usize, change: Change) -> String {
    let what = match change {
        Change::Original => "release 1, vendor-signed",
        Change::Update => "release 2, vendor-signed",
        Change::Unsigned => "own build, unsigned",
        Change::Mok => "own build, MOK-signed",
        Change::Revoked => "release 0, revoked",
    };
    format!("{} {what}", FILES[stage])
}

/// The Secure Boot check of one stage.
fn check(stage: usize, change: Change) -> Check {
    match (stage, change) {
        (_, Change::Unsigned) => Check::Refused("no signature"),
        (_, Change::Revoked) => Check::Refused("in dbx"),
        (0, Change::Mok) => Check::Refused("MOK not in db"),
        (0, _) => Check::Passed("db"),
        (_, Change::Mok) => Check::Passed("MokListRT"),
        _ => Check::Passed("Shim"),
    }
}

/// The boot of `changes` with Secure Boot `sb`.
fn boot(changes: [Change; 3], sb: bool) -> Booted {
    let mut pcr4 = [0_u8; 32];
    let mut pcr7 = [0_u8; 32];
    pcr7 = extend(
        pcr7,
        &sha256(if sb {
            b"SecureBoot=1".as_slice()
        } else {
            b"SecureBoot=0".as_slice()
        }),
    );
    let mut checks = [Check::NotReached; 3];
    let mut certs: Vec<&str> = Vec::new();
    for (stage, &change) in changes.iter().enumerate() {
        pcr4 = extend(pcr4, &sha256(image(stage, change).as_bytes()));
        if !sb {
            checks[stage] = Check::Unchecked;
            continue;
        }
        let c = check(stage, change);
        checks[stage] = c;
        match c {
            Check::Passed(cert) => {
                if !certs.contains(&cert) {
                    certs.push(cert);
                    pcr7 = extend(pcr7, &sha256(cert.as_bytes()));
                }
            }
            _ => break,
        }
    }
    Booted { checks, pcr4, pcr7 }
}

/// The boot figure.
#[derive(Clone, Debug)]
pub struct Boot {
    changes: [Change; 3],
    stage: usize,
    sb: bool,
}

impl Boot {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            changes: [Change::Original; 3],
            stage: usize::try_from(spec.whole("stage", 2).clamp(0, 2)).unwrap_or(2),
            sb: !spec.flag("sb_off"),
        }
    }

    fn golden() -> Booted {
        boot([Change::Original; 3], true)
    }

    fn attests(b: &Booted) -> bool {
        let g = Self::golden();
        b.pcr4 == g.pcr4 && b.pcr7 == g.pcr7
    }

    /// Over every setting: with Secure Boot on, how many boot and how many
    /// pass attestation; then the same with it off.
    fn counts() -> (usize, usize, usize, usize) {
        let mut out = (0, 0, 0, 0);
        for a in CHANGES {
            for b in CHANGES {
                for c in CHANGES {
                    for sb in [true, false] {
                        let r = boot([a, b, c], sb);
                        let boots = usize::from(r.boots());
                        let attests = usize::from(r.boots() && Self::attests(&r));
                        if sb {
                            out.0 += boots;
                            out.1 += attests;
                        } else {
                            out.2 += boots;
                            out.3 += attests;
                        }
                    }
                }
            }
        }
        out
    }

    fn now(&self) -> Booted {
        boot(self.changes, self.sb)
    }

    fn change_index(&self) -> usize {
        CHANGES
            .iter()
            .position(|c| *c == self.changes[self.stage])
            .unwrap_or(0)
    }
}

/// Who signed a stage's binary, as shown.
fn signer(stage: usize, change: Change) -> &'static str {
    match (stage, change) {
        (0, Change::Original) => "Microsoft",
        (0, Change::Update) => "Microsoft, new",
        (_, Change::Original) => "Canonical",
        (_, Change::Update) => "Canonical, new",
        (_, Change::Unsigned) => "unsigned",
        (_, Change::Mok) => "your MOK",
        (_, Change::Revoked) => "revoked",
    }
}

impl Figure for Boot {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    #[allow(clippy::cast_precision_loss, clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.now();
        let g = Self::golden();
        let w = 90.0;
        // The firmware.
        svg.rect((4.0, 24.0, w, 86.0), 4.0, "lf-c1");
        svg.text((4.0 + w / 2.0, 42.0), "lf-mid lf-small lf-bold", "UEFI");
        svg.text((4.0 + w / 2.0, 62.0), "lf-mid lf-small", "db, dbx");
        svg.text((4.0 + w / 2.0, 82.0), "lf-mid lf-small", "Secure Boot");
        svg.text(
            (4.0 + w / 2.0, 98.0),
            if self.sb {
                "lf-mid lf-small lf-good"
            } else {
                "lf-mid lf-small lf-warn"
            },
            if self.sb { "on" } else { "off" },
        );
        for stage in 0..3 {
            let x = 4.0 + (w + 12.0) * (stage as f64 + 1.0) - 6.0;
            svg.arrow((x - 8.0, 67.0), (x - 1.0, 67.0), "lf-line");
            let chosen = stage == self.stage;
            let c = r.checks[stage];
            let class = match c {
                Check::Refused(_) => "lf-fill-bad",
                Check::NotReached => "lf-box",
                _ if self.changes[stage] == Change::Original => "lf-c3",
                _ => "lf-fill-warn",
            };
            let look = if chosen {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            };
            let verdict = match c {
                Check::Passed("db") => "passes db".to_owned(),
                Check::Passed("MokListRT") => "passes MOK".to_owned(),
                Check::Passed(_) => "passes".to_owned(),
                Check::Refused(why) => format!("refused: {why}"),
                Check::Unchecked => "not checked".to_owned(),
                Check::NotReached => "not reached".to_owned(),
            };
            let name = STAGES[stage];
            let sig = signer(stage, self.changes[stage]);
            svg.hit(
                &format!("stage:{stage}"),
                &format!("{name}: {sig}, {verdict}"),
                |s| {
                    s.rect((x, 24.0, w, 86.0), 4.0, &look);
                    s.text((x + w / 2.0, 42.0), "lf-mid lf-small lf-bold", name);
                    s.text((x + w / 2.0, 62.0), "lf-mid lf-small", sig);
                    if let Some((a, b)) = verdict.split_once(": ") {
                        s.text((x + w / 2.0, 82.0), "lf-mid lf-small", &format!("{a}:"));
                        s.text((x + w / 2.0, 98.0), "lf-mid lf-small", b);
                    } else {
                        s.text((x + w / 2.0, 90.0), "lf-mid lf-small", &verdict);
                    }
                },
            );
        }
        let lines = [
            ("PCR 4", hex(&r.pcr4), hex(&g.pcr4)),
            ("PCR 7", hex(&r.pcr7), hex(&g.pcr7)),
        ];
        for (k, (name, now, want)) in lines.iter().enumerate() {
            let y = 140.0 + 34.0 * k as f64;
            let same = now == want;
            svg.text((4.0, y), "lf-small lf-bold", name);
            svg.text((54.0, y), "lf-small lf-mono", &format!("{}…", &now[..16]));
            svg.text(
                (396.0, y),
                if same {
                    "lf-small lf-end lf-good"
                } else {
                    "lf-small lf-end lf-bad"
                },
                if same { "as recorded" } else { "differs" },
            );
            svg.text(
                (54.0, y + 16.0),
                "lf-tiny lf-muted lf-mono",
                &format!("recorded {}…", &want[..16]),
            );
        }
        let boots = r.boots();
        let attest = boots && Self::attests(&r);
        let stopped = r
            .checks
            .iter()
            .position(|c| matches!(c, Check::Refused(_)))
            .map_or(String::new(), |i| format!(": stops at {}", STAGES[i]));
        svg.text(
            (4.0, 228.0),
            if boots {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &if boots {
                "Boot: the kernel starts".to_owned()
            } else {
                format!("Boot: refused{stopped}")
            },
        );
        svg.text(
            (4.0, 250.0),
            if attest {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            if attest {
                "Attestation: passes, both PCRs as recorded"
            } else if boots {
                "Attestation: fails, a PCR differs"
            } else {
                "Attestation: nothing to attest"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("stage", "Stage", &STAGES, self.stage),
            pick("change", "It is", &CHANGE_NAMES, self.change_index()),
            toggle("sb", "Secure Boot", self.sb),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(s) = action.picked("stage") {
            self.stage = s.min(2);
        }
        if let Some(s) = action.hit("stage:").and_then(|s| s.parse::<usize>().ok()) {
            self.stage = s.min(2);
        }
        if let Some(c) = action.picked("change") {
            self.changes[self.stage] = CHANGES[c.min(4)];
        }
        if action.pressed() == Some("sb") {
            self.sb = !self.sb;
        }
    }

    fn readout(&self) -> String {
        let r = self.now();
        let what: Vec<String> = (0..3)
            .map(|s| {
                format!(
                    "{} {}",
                    STAGES[s],
                    CHANGE_NAMES[CHANGES
                        .iter()
                        .position(|c| *c == self.changes[s])
                        .unwrap_or(0)]
                    .to_lowercase()
                )
            })
            .collect();
        let g = Self::golden();
        format!(
            "With Secure Boot {} and {}: the machine {}, PCR 4 {} and PCR 7 {}, so attestation {}.",
            if self.sb { "on" } else { "off" },
            what.join(", "),
            if r.boots() { "boots" } else { "does not boot" },
            if r.pcr4 == g.pcr4 {
                "is as recorded"
            } else {
                "differs"
            },
            if r.pcr7 == g.pcr7 {
                "is as recorded"
            } else {
                "differs"
            },
            if r.boots() && Self::attests(&r) {
                "passes"
            } else {
                "fails"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.now();
        all_wanted(goal, |key, want| match key {
            "sb" => flag(want, self.sb),
            "boots" => flag(want, r.boots()),
            "attest" => flag(want, r.boots() && Self::attests(&r)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::Step;

    use super::*;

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

    fn all_text() -> String {
        firmware()
            .steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn sha256_is_sha256() {
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        // Two blocks.
        assert_eq!(
            hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // The question's values, as Python's hashlib gave them.
        assert_eq!(
            hex(&sha256(b"shim")),
            "04e666aa09809daf691a99cc7bf2d57ba09bac171966a71812ffd049d7c96bb1"
        );
        assert_eq!(
            hex(&extend([0; 32], &sha256(b"shim"))),
            "9cd29f1567223d685bcc3a06a0ea7d005e14b9476b96a813e4ba2808f46d9d2b"
        );
        assert_eq!(
            hex(&question_pcr(b"shim", b"grub")),
            "02bb2d4ecd7c981e34ec3c51275dbaf62fb3d191fac4634d841fe9cb30f86cad"
        );
        assert!(hex(&question_pcr(b"grub", b"shim")).starts_with("86079021"));
        assert!(hex(&sha256(b"shimgrub")).starts_with("042bca8d"));
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(format!("{ESRT_ONE:#010x}"), "0x54237108");
        assert_eq!(format!("{ESRT_TWO:#010x}"), "0x58042026");
        assert_eq!(slots(FRMW), 3);
        assert_eq!(FRMW & 1, 0);
        assert_eq!((FRMW >> 4) & 1, 1);
        assert_eq!(FRMW & 0x0e, 6);
        assert_eq!(AFI & 0x7, 2);
        assert_eq!((AFI & 0x70) >> 4, 0);
        assert_eq!(HPE_HOURS, 1 << 15);
        assert_eq!(tidy(f64::from(HPE_HOURS) / 24.0, 2), "1365.33");
        assert_eq!(HPE_HOURS - (3 * 365 + 270) * 24, 8);
        assert_eq!(tidy(f64::from(HPE_HOURS) / 24.0 / 365.0, 2), "3.74");
        assert_eq!(tidy(65_536.0 / 24.0, 0), "2731");
        let text = all_text();
        assert!(text.contains("0x54237108"));
        assert!(text.contains("starting at 47 mismatched"));
        assert!(text.contains("1365.33"));
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = firmware();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let mut texts_in_a_row = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts_in_a_row += 1;
                assert!(texts_in_a_row <= 2, "three texts in a row at {i}");
            } else {
                texts_in_a_row = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(lesson.steps.get(i + 1), Some(Step::Question(_))),
                    "a figure at {i} is not followed by a question"
                );
            }
        }
        assert!(lesson.title.chars().all(|c| c != '`'));
    }

    #[test]
    fn the_fleet_rolls_by_its_rules() {
        let start = Fleet::rollout(1, false, false, 16);
        assert!(start.done());
        assert_eq!(start_mismatches(1), 47);
        assert_eq!(start_distinct(), [4, 3, 3, 3]);
        assert_eq!(start.distinct(), [1, 1, 1, 1]);
        let text = all_text();
        assert!(text.contains("there were 4 BIOS, 3 BMC, 3 NIC and 3 drive versions"));
        assert!(text.contains("7 nodes (2, 4, 6, 8, 11, 13, 15)"));
        assert!(text.contains("with the canary, 1 node falls back"));
        assert!(text.contains("in waves of 4 without it, 4; in one wave of 16, 11"));
        assert!(text.contains("bricks a node in 47; the other 17"));
        assert!(text.contains("from 4 broken NICs (waves of 4) or 11 (one wave of 16) into one"));
        assert_eq!(Fleet::fewest_with_canary(), 5);
        assert_eq!(Fleet::rollout(1, false, false, CAP).planned, 4);
        // BIOS first never finishes with 24.2; the canary passes.
        for canary in [false, true] {
            for size in 1..=16 {
                assert!(!Fleet::rollout(1, true, canary, size).done());
            }
        }
        let c = Fleet::rollout(1, true, true, CAP);
        assert_eq!(c.ends[0], NodeEnd::Updated);
        assert_eq!(c.count(NodeEnd::Bricked), 2);
        assert_eq!(Fleet::bios_first_bricking_plans(), 47);
        assert_eq!(
            Fleet::rollout(1, true, false, 16).count(NodeEnd::Bricked),
            7
        );
        // The bad bundle.
        assert_eq!(
            Fleet::rollout(0, false, true, CAP).count(NodeEnd::RolledBack),
            1
        );
        assert_eq!(Fleet::rollout(0, false, true, CAP).ran, 1);
        assert_eq!(
            Fleet::rollout(0, false, false, CAP).count(NodeEnd::RolledBack),
            4
        );
        assert_eq!(
            Fleet::rollout(0, false, false, 16).count(NodeEnd::RolledBack),
            11
        );
        // With the canary, the bad NIC never gets past node 1.
        for size in 1..=16 {
            for bios_first in [false, true] {
                let r = Fleet::rollout(0, bios_first, true, size);
                assert_eq!(r.count(NodeEnd::RolledBack) + r.count(NodeEnd::Bricked), 1);
            }
        }
        // Old BMCs.
        let old: Vec<usize> = (0..16).filter(|&i| FLEET[i][1] < BMC_FOR_BIOS).collect();
        assert_eq!(old, vec![1, 3, 5, 7, 10, 12, 14]);
        // Nodes 5, 7, 10, 12 and 14 already run 22.41.
        assert_eq!(FLEET.iter().filter(|n| n[2] == 41).count(), 5);
    }

    #[test]
    fn the_fleet_goal_is_reachable() {
        let mut f = Fleet::new(&fig("fw-fleet"));
        assert!(!f.reached("done=1&canary=1&fewest=1"));
        assert!(f.draw().contains("fell back"));
        f.act(&choose("bundle", 1));
        f.act(&press("canary"));
        f.act(&set("size", 5.0));
        assert!(!f.reached("done=1&canary=1&fewest=1"));
        assert!(f.draw().contains("over the cap"));
        f.act(&set("size", 4.0));
        assert!(f.reached("done=1&canary=1&fewest=1"));
        assert!(f.draw().contains("Every node is at the bundle"));
        assert!(f.readout().contains("5 of 5 waves ran"));
        // Only waves of 4 with the canary reach it.
        let mut hits = 0;
        for bundle in 0..2 {
            for order in 0..2 {
                for canary in [false, true] {
                    for size in 1..=16 {
                        let mut g = Fleet::new(&fig("fw-fleet"));
                        g.act(&choose("bundle", bundle));
                        g.act(&choose("order", order));
                        if canary {
                            g.act(&press("canary"));
                        }
                        g.act(&set("size", f64::from(size)));
                        if g.reached("done=1&canary=1&fewest=1") {
                            hits += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(hits, 1);
        f.act(&choose("order", 1));
        assert!(f.reached("bricked=1"));
        assert!(f.draw().contains("bricked: BIOS written under BMC 4.8"));
    }

    #[test]
    fn the_flash_model_bricks_only_single_banks() {
        assert_eq!(Flash::brick_counts(), (9, 0, 21));
        for fault in [Fault::PowerCut, Fault::Interrupted, Fault::BadImage] {
            for at in 1..=7 {
                assert!(!outcome(true, fault, at).1.bricks());
                let single = outcome(false, fault, at).1;
                let expect = fault == Fault::BadImage || at == 4;
                assert_eq!(single.bricks(), expect, "{fault:?} at {at}");
            }
        }
        assert_eq!(
            outcome(false, Fault::Interrupted, 4).1,
            Outcome::BrickedLater
        );
        assert_eq!(outcome(true, Fault::BadImage, 2).1, Outcome::FellBack);
        assert_eq!(outcome(false, Fault::PowerCut, 5).1, Outcome::Completed);
        assert_eq!(outcome(false, Fault::None, 1), (7, Outcome::Completed));
    }

    #[test]
    fn the_flash_goal_is_reachable() {
        let mut f = Flash::new(&fig("fw-flash"));
        assert!(!f.reached("saved=1"));
        f.act(&choose("fault", 1));
        for _ in 0..4 {
            f.act(&press("step"));
        }
        assert!(f.finished());
        assert!(f.draw().contains("Bricked"));
        assert!(f.draw().contains("half written"));
        assert!(!f.reached("saved=1"));
        f.act(&choose("device", 1));
        assert!(!f.reached("saved=1"));
        for _ in 0..4 {
            f.act(&press("step"));
        }
        assert!(f.reached("saved=1"));
        assert!(f.draw().contains("Harmless"));
        assert!(f.readout().contains("v1.2 from bank A"));
        // A bad image on two banks falls back after step 6.
        f.act(&choose("fault", 3));
        for _ in 0..6 {
            f.act(&press("step"));
        }
        assert!(f.reached("saved=1"));
        assert!(f.draw().contains("B failed to start"));
        // No failure completes; the button then starts again.
        f.act(&choose("fault", 0));
        for _ in 0..7 {
            f.act(&press("step"));
        }
        assert!(f.draw().contains("The new firmware runs"));
        assert!(f.readout().contains("v1.3 from bank B"));
        assert!(!f.reached("saved=1"));
        f.act(&press("step"));
        assert_eq!(f.step, 0);
    }

    #[test]
    fn the_burnin_plan_is_the_texts() {
        let (on, hours) = Burnin::cheapest();
        assert_eq!(on, [true, false, true, false, false]);
        assert_eq!(hours, 30);
        assert_eq!(Burnin::node_hours(on, hours), 960);
        let p = Burnin::caught(on, hours);
        assert_eq!(pct(p[0]), "95.0%");
        assert_eq!(pct(p[2]), "90.9%");
        assert_eq!(pct(Burnin::caught(on, 28)[2]), "89.4%");
        assert_eq!(tidy(Burnin::left(on, hours), 2), "2.46");
        assert_eq!(tidy(10_f64.ln() / RATE[2][2], 2), "28.78");
        assert_eq!(tidy(10_f64.ln() / RATE[0][0], 2), "23.03");
        // What the plan leaves is mostly GPU and link faults.
        let p = Burnin::caught(on, hours);
        let gpu_link = LATENT[3] * (1.0 - p[3]) + LATENT[4] * (1.0 - p[4]);
        assert!((gpu_link - 2.0).abs() < 1e-12);
        let cpu = LATENT[1] * (1.0 - p[1]);
        let rest = Burnin::left(on, hours) - gpu_link;
        assert!(cpu / rest > 0.5, "{cpu} of {rest}");
        let text = all_text();
        assert!(text.contains("for 30 h each: 960 node-hours, catching 95.0% of memory faults and 90.9% of drive faults"));
        assert!(text.contains("at 28 h it catches only 89.4%"));
        assert!(text.contains("costs 480 node-hours more and catches 95.0% of GPU faults"));
        assert_eq!(Burnin::node_hours([true; 5], 30), 2400);
        // No plan without the GPU load catches a GPU fault.
        for (on, h) in Burnin::plans() {
            if !on[3] {
                assert!(Burnin::caught(on, h)[3].abs() < 1e-12);
            }
        }
        let mut g = on;
        g[3] = true;
        assert_eq!(pct(Burnin::caught(g, 30)[3]), "95.0%");
        // Only one plan is the cheapest.
        let best = Burnin::node_hours(on, hours);
        let n = Burnin::plans()
            .filter(|(o, h)| Burnin::meets(*o, *h) && Burnin::node_hours(*o, *h) == best)
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn the_burnin_goal_is_reachable() {
        let mut f = Burnin::new(&fig("fw-burnin"));
        assert!(!f.reached("cheap=1"));
        f.act(&hit("test:2"));
        f.act(&set("hours", 28.0));
        assert!(!f.reached("cheap=1"));
        f.act(&set("hours", 30.0));
        assert!(f.reached("cheap=1"));
        assert!(f.draw().contains("960 node-hours"));
        assert!(f.readout().contains("90.9% of drive"));
        f.act(&hit("test:1"));
        assert!(!f.reached("cheap=1"));
        f.act(&set("hours", 31.0));
        assert_eq!(f.hours, 32);
        f.act(&set("hours", 999.0));
        assert_eq!(f.hours, MAX_HOURS);
    }

    #[test]
    fn the_boot_chain_checks_and_measures() {
        let g = Boot::golden();
        assert!(g.boots());
        assert_eq!(Boot::counts(), (18, 1, 125, 0));
        // A vendor update changes PCR 4 only; a MOK build PCR 4 and 7.
        let up = boot([Change::Original, Change::Original, Change::Update], true);
        assert!(up.boots() && up.pcr4 != g.pcr4 && up.pcr7 == g.pcr7);
        let mok = boot([Change::Original, Change::Original, Change::Mok], true);
        assert!(mok.boots() && mok.pcr4 != g.pcr4 && mok.pcr7 != g.pcr7);
        // A shim signed by a MOK is refused by the firmware.
        let bad = boot([Change::Mok, Change::Original, Change::Original], true);
        assert!(!bad.boots());
        assert_eq!(bad.checks[1], Check::NotReached);
        // Every non-original chain that boots under Secure Boot changes PCR 4.
        for a in CHANGES {
            for b in CHANGES {
                for c in CHANGES {
                    let r = boot([a, b, c], true);
                    if r.boots() && [a, b, c] != [Change::Original; 3] {
                        assert!(r.pcr4 != g.pcr4);
                    }
                }
            }
        }
        // Off, the original chain boots and PCR 7 differs.
        let off = boot([Change::Original; 3], false);
        assert!(off.boots() && off.pcr4 == g.pcr4 && off.pcr7 != g.pcr7);
    }

    #[test]
    fn the_boot_goal_is_reachable() {
        let mut f = Boot::new(&fig("fw-boot"));
        assert!(!f.reached("sb=1&boots=1&attest=0"));
        assert!(f.draw().contains("Attestation: passes"));
        f.act(&choose("change", 2));
        assert!(!f.reached("sb=1&boots=1&attest=0"));
        assert!(f.draw().contains("refused"));
        f.act(&choose("change", 1));
        assert!(f.reached("sb=1&boots=1&attest=0"));
        assert!(f.draw().contains("differs"));
        f.act(&hit("stage:1"));
        f.act(&choose("change", 3));
        assert!(f.reached("sb=1&boots=1&attest=0"));
        assert!(f.readout().contains("GRUB own build, signed with your mok"));
        f.act(&press("sb"));
        assert!(!f.reached("sb=1&boots=1&attest=0"));
    }

    #[test]
    fn drawings_hold_their_parts() {
        let f = Fleet::new(&fig("fw-fleet"));
        let d = f.draw();
        assert!(d.contains("n16") && d.contains("NIC 22.40") && d.contains("BMC 5.1"));
        let b = Burnin::new(&fig("fw-burnin"));
        assert!(b.draw().contains(r#"data-hit="test:4""#));
        let boot = Boot::new(&fig("fw-boot"));
        assert!(boot.draw().contains(r#"data-hit="stage:2""#) && boot.draw().contains("PCR 7"));
        let flash = Flash::new(&fig("fw-flash"));
        assert!(flash.draw().contains("Verify signature") && flash.draw().contains("Flash"));
        for spec in ["fw-fleet", "fw-flash", "fw-burnin", "fw-boot"] {
            let f = figure(&fig(spec)).expect(spec);
            assert!(f.readout().ends_with('.'));
            assert!(f.controls().len() <= 4);
        }
    }
}
