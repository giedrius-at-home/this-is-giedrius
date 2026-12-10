//! Lesson 6: remote management: BMC, IPMI, Redfish.
//!
//! Its figures: the model node's Redfish tree as a mock serves it, walked
//! from the root one GET at a time; a full sensor record turning a raw byte
//! into a value, with its thresholds and the event the SEL would record;
//! three SEL records whose sixteen bytes are named one field at a time
//! beside the line `ipmitool sel elist` prints; and an IPMI 2.0 session
//! over RMCP+, message by message, with cipher suite 0 and an attacker on
//! UDP 623.
//!
//! Sources, read on 10 December 2026: DMTF's Redfish Specification DSP0266
//! 1.25.0 (published 7 August 2026; its HTML edition, sections 3.1.1, 5,
//! 6, 7.2, 7.11, 9, 12.1, 12.7 and 13.1 to 13.3); DMTF's schemas and
//! mockups at tag 2026.2 of its mirror Redfish-Publications (16 September
//! 2026): Resource (v1_25_0 and the unversioned file), ServiceRoot,
//! Chassis, ComputerSystem, Fan, PowerSupply, LogEntry, SessionService and
//! the others named in the tests, the mockup `public-rackmount1`, and the
//! Base message registry 1.24.0; ipmitool 1.8.19 (tag IPMITOOL_1_8_19, 30
//! August 2022; the repository is archived): its manual page and
//! `lib/ipmi_sel.c`, `lib/ipmi_sdr.c`, `lib/ipmi_time.c`,
//! `lib/ipmi_strings.c`, `include/ipmitool/ipmi_sel.h` and `ipmi_sdr.h`,
//! `src/plugins/lanplus/lanplus.c` and `lanplus_crypt.c`; US-CERT's alert
//! TA13-207A (26 July 2013, last revised 7 October 2016); NVD's entries for
//! CVE-2013-4786, CVE-2013-4782, CVE-2019-6260, CVE-2022-40242 and
//! CVE-2024-54085 (through the NVD API); Dan Farmer's "Leaky hashes in the
//! RAKP Protocol" (fish2.com, undated) and "IPMI: Freight Train to Hell"
//! (version 2.0.3, 22 August 2013; text extracted from the PDF, partly
//! read); ASPEED's AST2600 page; Lenovo Press LP1611 (SR675 V3, updated 8
//! December 2026); NVIDIA's DGX B300 User Guide, "Introduction", "Using
//! the BMC", "Redfish APIs Support" and "Security" (last updated 10
//! November 2026); the Open Compute Project's DC-SCM Specification
//! Revision 2.2 Version 1.0 (a PDF; its text extracted here, its broken
//! hyphens rejoined in the quotes); the READMEs of openbmc/docs and bmcweb
//! (December 2026) and of openbmc/openbmc at tag 2.18.0. Intel's IPMI 2.0
//! specification and the CISA/NSA sheet on hardening BMCs refused this
//! machine (HTTP 403), so the protocol's details are ipmitool's and are
//! named as such. Read again on 10 December 2026 for the fact-check's
//! corrections: ipmitool's `lib/ipmi_main.c` (its `setlocale`), `lanplus.c`
//! (`ipmi_find_best_cipher_suite`) and manual page; Farmer's paper and RAKP
//! page; TA13-207A; Linux's `arch/arm/boot/dts/aspeed/aspeed-g6.dtsi` at
//! v7.0; NVD's CVE-2019-6260 and Stewart Smith's post it links. DSP0266's
//! HTML refused this machine on the second reading (HTTP 403), so items on
//! its 3.1.1 and 13.3.2 are the checker's reading with my first one. The
//! laptop output is Run 28 of laptop-runs.md; the mock
//! Redfish service and its `curl` output are from this server, 10 December
//! 2026. Every sensor factor, threshold, SEL record, session ID and
//! guessing rate that is not named as a vendor's or a standard's is the
//! model's.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![bmc()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "bmc-walk" => Box::new(Walk::new(spec)),
        "bmc-sdr" => Box::new(Sdr::new(spec)),
        "bmc-sel" => Box::new(Sel::new(spec)),
        "bmc-rakp" => Box::new(Rakp::new(spec)),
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

/// `text` broken into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// Numbers of the text.

/// The Resource schema's `ResetType`, in order, at 2026.2 (Resource.json,
/// with Resource v1_25_0 the newest version).
const RESET_TYPES: [&str; 15] = [
    "On",
    "ForceOff",
    "GracefulShutdown",
    "GracefulRestart",
    "ForceRestart",
    "Nmi",
    "ForceOn",
    "PushPowerButton",
    "PowerCycle",
    "Suspend",
    "Pause",
    "Resume",
    "FullPowerCycle",
    "Sleep",
    "Hibernate",
];

/// The question's sensor record: M, B, B exponent, R exponent, raw byte.
const ASK_SENSOR: (i32, i32, i32, i32, u8) = (3, -25, 1, -1, 0xA4);
/// The question's SEL timestamp bytes, as stored (little-endian).
const ASK_STAMP: [u8; 4] = [0xE8, 0xEB, 0x75, 0x6A];
/// The guessing model: an alphabet, a length, guesses a second.
const GUESS_ALPHABET: u32 = 36;
const GUESS_LENGTH: i32 = 8;
const GUESS_RATE: f64 = 20e6;

/// Hours to try every password of the model's space.
fn guess_hours(alphabet: u32, length: i32) -> f64 {
    f64::from(alphabet).powi(length) / GUESS_RATE / 3600.0
}

#[allow(clippy::too_many_lines)]
fn bmc() -> Lesson {
    let (m, b, bexp, rexp, raw) = ASK_SENSOR;
    let asked = linear(m, b, bexp, rexp, raw);
    let stamp = u32::from_le_bytes(ASK_STAMP);
    let stamp_be = u32::from_be_bytes(ASK_STAMP);
    let (y, mo, d, h, mi, s) = civil(stamp);
    let (by, bmo, bd, ..) = civil(stamp_be);
    let hours = guess_hours(GUESS_ALPHABET, GUESS_LENGTH);
    let inlet = &SENSORS[0];
    let ucr = inlet.thresholds[1].raw;
    let reset_list = RESET_TYPES
        .iter()
        .map(|t| format!("`{t}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let elist: Vec<String> = RECORDS.iter().map(elist_line).collect();
    let iso = format!("{y}-{mo:02}-{d:02}");
    Lesson::new("datacentre", "bmc", "Remote management: BMC, IPMI, Redfish", 55)
    .summary("Say what a server's BMC is and does, walk its Redfish tree from the root to a failed fan and a supply without input, turn a sensor record's raw byte into degrees, decode SEL records as ipmitool prints them, and explain why IPMI over the LAN belongs on a separate management network with cipher suite 0 off.")
    .text(r##"
Lesson 5 ended: next, managing all this without walking to it. The sixteen nodes stand in a rented hall near Amsterdam, an hour away; node 7 has stopped answering, and its Linux with it. What still answers is a second, small computer inside the node.

**The BMC.** DMTF's Redfish specification (DSP0266 1.25.0, published 7 August 2026) defines a baseboard management controller as an "embedded device or service", and adds in a note: "Typically, an independent microprocessor or system-on-chip with associated firmware in a computer system that completes out-of-band systems monitoring and management-related tasks." Out of band means by its own path: its own processor, its own firmware and its own network port, powered whenever the node is plugged in, whether the node is switched on or not. NVIDIA's DGX B300 guide shows that from the outside: its power LED is "Green flashing (1 Hz): Standby (BMC booted)", and with fewer than three working power supplies "only the BMC is available".

One chip you will meet is ASPEED's AST2600, "ASPEED's 7th generation Server Management Processor, and also the world's first BMC SoC adopting 28nm" by ASPEED's page, with a "Dual-core ARM Cortex A7", an "Embedded ARM Cortex M3", a "Secure boot engine", "Remote presence (iKVM)" and a "2D Video Graphic Adapter with PCIe bus interface": the BMC is also the server's simple graphics card, which is how it can show the screen over the network. How common it is, ASPEED's page does not say; what I found is one vendor's statement. Lenovo's guide to the SR675 V3 (LP1611, 8 December 2026), the reference behind the model node: "XCC2 is based on the AST2600 baseboard management controller (BMC) using a dual-core ARM Cortex A9 service processor" (A9 in Lenovo's words; ASPEED, the maker, and Linux's device tree for the AST2600, `aspeed-g6.dtsi` at v7.0, say Cortex-A7), with "a dedicated RJ45 port at the rear" that "supports 10/100/1000 Mbps", and the option of sharing the OCP slot's network port with the BMC.

**On a module.** NVIDIA's DGX B300: "A new, replaceable DC-SCM (Datacenter-ready Secure Control Module) contains the BMC." DC-SCM is the name of an Open Compute Project specification (Revision 2.2, Version 1.0, by authors from Intel, Dell, Lenovo, MiTAC, Google and HPE; that NVIDIA's module follows it is my reading of the shared name, which NVIDIA's page does not cite): "The DC-SCM is designed to interface to an HPM to enable a common management and security infrastructure across platforms within a data center", the HPM, host processor module, being "the traditional CPU-memory complex but with the BMC and Security moved to the SCM". On the module it puts the BMC, "a specialized service processor that monitors the physical state of server", the BMC's flash, the BIOS flash, a CPLD, and optionally a root-of-trust security processor and a TPM.
"##)
    .text(r##"
**What it does.** NVIDIA lists what the DGX B300's BMC web interface controls: sensors, FRU (the inventory of replaceable parts), logs (an "IPMI event log"), remote control (KVM), power control ("Power On, Power Off, Power Cycle, Hard Reset, and ACP/Shutdown") and firmware updates. In general a BMC gives you **power control**; the **serial console over the LAN** (SOL) and **KVM**, the screen, keyboard and mouse over the network; **virtual media**, an image on your machine that the server sees as a drive and can boot from; **sensors** with thresholds; an **event log**; **firmware updates**, its own and the server's; and **inventory**. Redfish's specification (5.5.5) says that serial console, KVM-IP and virtual media "cannot be reasonably implemented as a RESTful interface": Redfish lets a client discover them and leaves their protocols to others.

Two protocols reach it. **IPMI**, the Intelligent Platform Management Interface, is binary, over UDP port 623; **Redfish** is JSON over HTTPS. NVIDIA's table of the DGX B300 BMC's open ports has both, 443 for the web interface and Redfish and 623 for "RMCP+" IPMI, among others (7582 for KVM, 5124 for CD media redirection). Lenovo's SR675 V3 lists IPMI 2.0 and "Redfish support (DMTF compliant)", and "IPMI via the Ethernet port (IPMI over LAN) is supported, however it is disabled by default".

**Not here.** None of the course's machines has a BMC. Run 28 (10 December 2026), read only, each command under `timeout`; laptopone's output, `[exit N]` being each command's exit status as the script printed it (`...` marks lines left out):

```
...
$ ls /dev/ipmi* 2>&1
ls: cannot access '/dev/ipmi*': No such file or directory
[exit 2]
$ ls /sys/class/ipmi 2>&1
ls: cannot access '/sys/class/ipmi': No such file or directory
[exit 2]
$ sudo -n dmidecode -t 38 2>&1 | head
# dmidecode 3.6
Getting SMBIOS data from sysfs.
SMBIOS 3.3.0 present.

[exit 0]
$ command -v ipmitool
[exit 1]
$ lsmod | grep -i ipmi
[exit 1]
...
```

No device node for the kernel's IPMI driver, no IPMI class, no `ipmi` module loaded, no SMBIOS type 38 record (the firmware's description of an IPMI device: `dmidecode` printed only its header), and no `ipmitool`. laptoptwo and laptopthree printed the same, but for their SMBIOS versions, and this server, a cloud virtual machine, has no `/dev/ipmi*`, no `/sys/class/ipmi` and no `ipmitool`. Nothing in this lesson touched a real BMC. The course's lab will run the stand-ins: DMTF's Redfish Mockup Server 1.3.0 over a 2026.2 mockup, and `ipmi_sim` 2.0.39 for IPMI on the loopback interface, with OpenBMC in QEMU as an option; none of them runs on this server. Every procedure on a real BMC below is from its documents, and marked NOT RUN.
"##)
    .multi(
        "standby",
        "Node 7 was shut down from Linux and is still plugged in, its BMC on the management network. Which of these can you still do over the network?",
        &[
            "Read node 7's inlet temperature through its BMC",
            "Power node 7 on through its BMC",
            "Log in to node 7's Linux over ssh",
            "Read node 7's kernel log with journalctl over ssh",
            "Power node 7 on and watch its firmware start on a serial console through its BMC",
        ],
        &[0, 1, 4],
        "The first, the second and the last. The BMC runs whenever the node is plugged in, with its own port, so its sensors, its power control and its serial console all answer; ssh and the journal need the host's Linux, which is off.\n\nThe tempting extra tick is ssh, from taking the management port for one of the host's: it belongs to the BMC, a different computer, on a different network. The tempting missed tick is powering on, from reading \"off\" as everything off: only the host is off, and turning it on is the BMC's first job.",
    )
    .hint("Which computer answers on the management port, and what powers it?")
    .text(r##"
**Redfish.** DSP0266 1.25.0 is the protocol; DMTF's schema bundle 2026.2 (16 September 2026, read in DMTF's mirror Redfish-Publications at tag 2026.2) defines the resources. HTTP/1.1 is required (section 6). Everything starts at `/redfish/v1/`, the service root, and "Services shall not require authentication to retrieve the service root and /redfish resources" (7.2.3); every other resource but the metadata, OData and OpenAPI documents needs authentication, and so does every write except the POST that creates a session (13.3.2). Each resource carries `@odata.id`, its own URI, and `@odata.type` in the form `#<ResourceType>.<Version>.<TermName>` (9.6.3): `#Fan.v1_6_0.Fan` is version 1.6.0 of the Fan schema, the newest in 2026.2. A link is an object that holds another resource's `@odata.id`; a **collection** has `Members`, a list of links, and `Members@odata.count`. From the root: `Systems`, the computer as its operating system sees it (power, boot); `Chassis`, the physical box (fans, supplies, sensors); `Managers`, the BMC itself; and services such as `SessionService`, `UpdateService` and `EventService`. A resource's `Status` has a `State` (such as `Enabled` or `Absent`) and a `Health`, which the Resource schema allows to be `OK`, `Warning` or `Critical`: "The health state of this resource in the absence of its dependent resources". `HealthRollup` is "The overall health state from the view of this resource", its own and everything below it.

The fans and supplies have moved. In 2026.2's Chassis schema (v1_29_0) `Thermal` is "deprecated in favor of the `ThermalSubsystem` link property", and `Power` likewise in favour of `PowerSubsystem`, both since Chassis v1_15_0: fans live at `Chassis/<id>/ThermalSubsystem/Fans`, supplies at `Chassis/<id>/PowerSubsystem/PowerSupplies`. DMTF's own mockup `public-rackmount1` still carries the old link, annotated `"Thermal@Redfish.Deprecated": "Please migrate to use /redfish/v1/Chassis/1U/ThermalSubsystem"`.

**A mock of node 7.** With no BMC to ask, I wrote a mock for this lesson: about 170 lines of Python's standard library, serving node 7's tree on 127.0.0.1 at a free port, read only but for one simulated `ComputerSystem.Reset` that changes a field in memory, with one fake user (`learner`, password `not-a-real-password`). It is not a BMC, and not a full Redfish service: it speaks plain HTTP, though Basic authentication requires HTTPS (13.3.3); it has no sessions; and it lacks `/redfish/v1/$metadata` and `/redfish/v1/odata`, which every service must have (6.7). What it implements against the schemas: `@odata.id` and `@odata.type` with 2026.2's newest versions, `Id` and `Name` on every resource (9.1), `Members` and `Members@odata.count` on collections (9.3), `Status` with `State`, `Health` and `HealthRollup`, `PowerState` and the `#ComputerSystem.Reset` action, a fan's `SpeedPercent` `Reading`, a supply's `LineInputStatus` and `PowerCapacityWatts`, and errors named from the Base message registry 1.24.0. It claims `"RedfishVersion": "1.25.0"`, the specification read here (DMTF's own 2026.2 mockup claims 1.15.0). The lab ships its own server; this one stays in my scratch folder. Its heart, the fans (`...` marks lines left out):

```
def fan(n, reading, health):
    return res(f"/Chassis/node07/ThermalSubsystem/Fans/Fan{n}", "#Fan.v1_6_0.Fan",
               f"Fan {n}", Status=ok(health), SpeedPercent={"Reading": reading})
...
    fans = [(1, 52, "OK"), (2, 51, "OK"), (3, 52, "OK"), (4, 0, "Critical"),
            (5, 53, "OK"), (6, 52, "OK")]
```

I started it, queried it with `curl`, and stopped it by its PID (10 December 2026; `...` marks lines left out):

```
$ curl -s http://127.0.0.1:57643/redfish/v1/
{
  "@odata.id": "/redfish/v1/",
  "@odata.type": "#ServiceRoot.v1_22_0.ServiceRoot",
  "Id": "RootService",
  "Name": "Root Service",
  "RedfishVersion": "1.25.0",
  "Systems": {
    "@odata.id": "/redfish/v1/Systems"
  },
  "Chassis": {
    "@odata.id": "/redfish/v1/Chassis"
  },
...
$ curl -s -i http://127.0.0.1:57643/redfish/v1/Chassis/node07
HTTP/1.1 401 Unauthorized
...
    "code": "Base.1.24.0.NoValidSession",
...
$ curl -s -u learner:not-a-real-password http://127.0.0.1:57643/redfish/v1/Chassis/node07
{
  "@odata.id": "/redfish/v1/Chassis/node07",
  "@odata.type": "#Chassis.v1_29_0.Chassis",
  "Id": "node07",
  "Name": "node07 chassis",
  "Status": {
    "State": "Enabled",
    "Health": "OK",
    "HealthRollup": "Critical"
  },
  "ThermalSubsystem": {
    "@odata.id": "/redfish/v1/Chassis/node07/ThermalSubsystem"
  },
...
```

The root answered without a password, the chassis only with one. The chassis itself is `OK`, but something below it is `Critical`. The figure is the same tree.
"##)
    .figure(
        fig("bmc-walk"),
        "Node 7's Redfish tree as the mock serves it, every @odata.type at 2026.2's newest version. You start at the root, its GET already made. Press a link to open what it points to: each resource you open is one GET, including one you go back to (the figure keeps no copies; a real client may), and Start again returns to the root and counts afresh. Health takes the Resource schema's three values, OK, Warning and Critical. Somewhere in the tree a fan has failed and a power supply has lost its input.",
    )
    .goal(
        "fan",
        "Find the failed fan, then start again at the root and reach it in the fewest GETs.",
        fig("bmc-walk"),
        "at=fan4&fewest=1",
        "Six GETs: the root, Chassis, node07, ThermalSubsystem, Fans and Fan4, which reports \"Health\": \"Critical\" with a reading of 0%. The chassis's own Health is OK but its HealthRollup is Critical, so the trouble is below it, and of its two subsystems the thermal one rolls up Critical. The collection, though, holds only links: which fan failed, nothing short of opening them tells you in this tree (Redfish defines query parameters that can return more in one GET; this lesson did not read that section, and the mock has none).\n\nThe tempting first move is Systems, which reports OK: fans belong to the chassis, the physical box, not to the computer the operating system sees. The other slip is looking for Thermal, the link 2026.2 deprecates; this tree has only ThermalSubsystem.",
    )
    .hint("Follow the HealthRollup that is not OK. Then press Start again and go straight there.")
    .goal(
        "psu",
        "Now find the power supply that has lost its input, and read the Health that says so.",
        fig("bmc-walk"),
        "at=psu3",
        "PSU3: \"LineInputStatus\": \"LossOfInput\", which the PowerSupply schema (v1_8_0) describes as \"No power detected at line input.\", and \"Health\": \"Warning\", \"A condition requires attention.\" The rollups lead there: PowerSubsystem's HealthRollup is Warning while its own Health is OK. Warning rather than Critical is the mock's choice, and a fair one for the model node: lesson 3's four supplies at N+N carry its 4 kW on any two.\n\nThe tempting stop is the chassis, whose Health reads OK: Health is the resource alone, \"in the absence of its dependent resources\". The rollup is the one to follow, and it says Critical at the chassis because the fan is worse than the supply.",
    )
    .hint("From the chassis, the other subsystem.")
    .number(
        "gets",
        "A script must read every fan's Health on node 7, starting from the service root and following links, one GET for each resource it opens and none opened twice. How many GETs?",
        f64::from(Walk::fans_read_gets()),
        "GETs",
        &format!(
            "{}: the root, Chassis, node07, ThermalSubsystem and Fans are five, and the six fans six more. The figure's fewest to one fan is {}, but a script that does not know which fan failed must open them all.\n\nThe tempting 6 counts only the fans, the slip of starting at their URIs: a client finds them only by following the links, which is what the links are for. The tempting 10 forgets the root's own GET, and 12 opens the Fans collection twice.",
            Walk::fans_read_gets(),
            Walk::min_gets(Walk::index("fan4")),
        ),
    )
    .hint("Count the resources on the way down, then add one for each fan.")
    .text(&[
        r##"
**Doing things.** A write in Redfish is an action: a POST to `<ResourceUri>/Actions/<QualifiedActionName>` (7.11). The system lists its `#ComputerSystem.Reset` with a `target` URI and the `ResetType@Redfish.AllowableValues` it accepts. The Resource schema in 2026.2 defines 15 reset types: "##,
        reset_list.as_str(),
        r##". A service offers those it supports: DMTF's `public-rackmount1` mockup offers nine, the mock five, and it turned a sixth down:

```
$ curl -s -i -u learner:not-a-real-password -X POST -H 'Content-Type: application/json' -d '{"ResetType": "PowerCycle"}' http://127.0.0.1:57643/redfish/v1/Systems/node07/Actions/ComputerSystem.Reset
HTTP/1.1 400 Bad Request
...
    "code": "Base.1.24.0.ActionParameterValueNotInList",
    "message": "The value 'PowerCycle' for the parameter 'ResetType' in the action 'ComputerSystem.Reset' is not in the list of acceptable values."
...
$ curl -s -i -u learner:not-a-real-password -X POST -H 'Content-Type: application/json' -d '{"ResetType": "ForceOff"}' http://127.0.0.1:57643/redfish/v1/Systems/node07/Actions/ComputerSystem.Reset
HTTP/1.1 204 No Content
...
```

After it the system's `PowerState` read `"Off"`: one field in the mock's memory, nothing more. On a real machine the schema's words matter: `ForceOff` is "Turn off the unit immediately (non-graceful shutdown)", and for a computer system that implements ACPI power-button functionality "shall perform an ACPI Power Button Override, commonly known as a four-second hold of the power button"; `GracefulShutdown` is "Shut down gracefully and power off"; `PowerCycle` "Behaves like a power removal, followed by a power restore to the resource"; `FullPowerCycle` "Behaves like removing utility lines, followed by restoring utility lines to the resource." On a real BMC (NOT RUN): `POST /redfish/v1/Systems/<id>/Actions/ComputerSystem.Reset` with `{"ResetType": "PowerCycle"}`, if it is offered, or `ipmitool ... chassis power cycle`.

**Sessions, events, logs, updates** (from DSP0266; NOT RUN). A service "Shall support both HTTP Basic authentication and Redfish session login authentication" (13.3.1). Basic sends the user and password with every request, and only over HTTPS (13.3.3). A session is a POST of `{"UserName": ..., "Password": ...}` to `/redfish/v1/SessionService/Sessions`; the answer, 201 Created, carries an `X-Auth-Token` header, which the client sends with every later request, and a `Location`, the session's own URI, whose DELETE logs out; an idle session times out (13.3.4). A script that makes many requests logs in once rather than sending the password each time. For events a client subscribes with a POST to the EventService's `Subscriptions`, or listens to server-sent events, and gets no history (12.1); history is in a `LogService`'s `LogEntry` members, and the LogEntry schema (v1_22_0) says that if an entry "represents an IPMI SEL entry", its `EntryType` "shall contain `SEL`". Firmware goes through the UpdateService, as a pull (`SimpleUpdate`: the service fetches the image from a URI) or a push to its `MultipartHttpPushUri` in two parts, `UpdateParameters` and `UpdateFile`, answered with 202 Accepted and a task to watch (12.7). NVIDIA's guide pushes to `/redfish/v1/UpdateService/upload` with `curl -k -u ...` (`-k` skips checking the BMC's certificate), and says its Redfish "follows the DSP0266 1.7.0 Specification and Redfish Schema 2019.1" with "basic authentication": a real BMC lags the standard by years. Virtual media and the console are each vendor's interface: Lenovo's XCC2 mounts ISO and image files over HTTPS, SFTP, CIFS and NFS and redirects the serial console over SSH (LP1611).

**OpenBMC.** Lenovo's and NVIDIA's BMCs run their vendors' firmware (NVIDIA's examples carry an `"Oem": {"Ami": ...}` block, which suggests AMI's, by my reading). OpenBMC is the open alternative, "a Linux Foundation project whose goal is to produce a customizable, open-source firmware stack for Baseboard Management Controllers": a Linux distribution built with Yocto, systemd and D-Bus, whose README lists "Full IPMI 2.0 Compliance with DCMI", "SSH based SOL", "Remote KVM" and "Virtual media". Its web server, bmcweb, "attempts to be a 'do everything' embedded webserver for OpenBMC": Redfish as "A protocol compliant, DBus to Redfish translator", KVM and the serial console over websockets, and Basic, cookie, mutual-TLS and session authentication.
"##,
    ]
    .concat())
    .text(r##"
**IPMI.** Intel publishes the IPMI 2.0 specification (revision 1.1 with its errata); its pages refused this machine, so what follows is from ipmitool 1.8.19 (30 August 2022, the last release; the project's repository is now archived), its manual and its source, and from the advisories below. IPMI 2.0 over the LAN is **RMCP+**, on UDP port 623 (ipmitool's `-p`: "Default is 623"), which `ipmitool -I lanplus` speaks. A session uses a **cipher suite**, a choice of authentication, integrity and encryption algorithms. ipmitool's manual gives the default as 17, which "specifies RAKP-HMAC-SHA256 authentication, HMAC-SHA256-128 integrity, and AES-CBC-128 encryption algorithms"; its source, given no `-C`, asks the BMC which suites it offers and takes 17 if it can, otherwise suite 3 (also when the BMC does not answer the question), which earlier versions used by default ("insecure", the manual says). Suite 0 is none, none and none (`lanplus.c`'s table). As you will type it (NOT RUN; `-E` takes the password from the environment variable `IPMITOOL_PASSWORD` or `IPMI_PASSWORD`, the first of which "takes precedence", where `-P` on the command line is "not recommended"):

```
ipmitool -I lanplus -H <bmc> -U <user> -E chassis power status
ipmitool -I lanplus -H <bmc> -U <user> -E sensor list
ipmitool -I lanplus -H <bmc> -U <user> -E sdr list
ipmitool -I lanplus -H <bmc> -U <user> -E sel elist
ipmitool -I lanplus -H <bmc> -U <user> -E fru print
ipmitool -I lanplus -H <bmc> -U <user> -E sol activate
```

`sensor list` "Lists sensors and thresholds in a wide table format"; `fru print` reads the inventory of replaceable parts; `sol activate` attaches you to the serial console.

**Sensor data records.** A BMC reads its sensors as raw bytes, and its sensor data record (SDR) repository says what each byte means. A full sensor record carries the sensor's number, type and unit, its thresholds as raw bytes, and the factors that turn a raw byte x into a value. ipmitool's `sdr_convert_sensor_reading`:

    y = (M × x + B × 10^Bexp) × 10^Rexp

with M and B ten-bit signed numbers and the two exponents four-bit signed ones (its `k1` and `k2`); x is unsigned, one's or two's complement as the record says, and a linearising function (ln, log10, 1/x and others) follows if the record names one. The figure's sensors are linear and unsigned.
"##)
    .figure(
        fig("bmc-sdr"),
        "A full sensor record as a model, converted by ipmitool's formula, y = (M × x + B × 10^Bexp) × 10^Rexp, linear and unsigned. Set the raw byte the sensor reads, and pick the sensor. The thresholds are raw bytes in the record. The model's rule: an upper threshold is passed when the reading reaches it, a lower one when the reading falls to it; real sensors add hysteresis, which the model leaves out. The event shown is the one for the worst threshold passed, as the SEL would have recorded it when the reading crossed it; event data 1 says that bytes 2 and 3 hold the reading and the threshold. M, B, the exponents and the thresholds are the model's.",
    )
    .goal(
        "crossing",
        "Find the raw byte at which the inlet sensor crosses its upper critical threshold.",
        fig("bmc-sdr"),
        "sensor=0&first=ucr",
        &format!(
            "{ucr} ({ucr:02X}h). (5 × {ucr} + (−200) × 10^−1) × 10^−1 = ({} − 20) / 10 = {} degrees C, the model's upper critical; {} gives {}. The record stores the threshold as that raw byte, so the BMC can compare bytes; the SEL records \"Upper Critical going high\" with event data {:02X}h {ucr:02X}h {ucr:02X}h: offset 9, then the reading, then the threshold.\n\nThe tempting 80 drops B and reads the sensor as x / 2; the tempting 120 keeps B but drops its exponent, (5x − 200) / 10. And {} is a byte late: in the model a threshold is crossed when the reading reaches it.",
            5 * u32::from(ucr),
            tidy(inlet.value(ucr), 2),
            ucr - 1,
            tidy(inlet.value(ucr - 1), 2),
            0x50 | inlet.thresholds[1].offset,
            ucr + 1,
        ),
    )
    .hint("Solve 40 = (5x − 20) / 10 for x, or step the byte up from 54.")
    .about(
        "reading",
        &format!(
            "Another sensor's full record gives M = {m}, B = {b}, B exponent {bexp}, R exponent {rexp}, linear and unsigned. It reads {raw:02X}h. What value does ipmitool print, in degrees C?"
        ),
        asked,
        0.05,
        "degrees C",
        &format!(
            "{}: {raw:02X}h is {raw}, and ({m} × {raw} + ({b}) × 10^{bexp}) × 10^{rexp} = ({} − {}) / 10 = {}.\n\nThe tempting {} uses B without its exponent; the tempting {} forgets the R exponent and is ten times too large. Reading {raw:02X}h as decimal digits is the other slip: the byte is hex.",
            tidy(asked, 2),
            m * i32::from(raw),
            -b * 10,
            tidy(asked, 2),
            tidy(f64::from(m * i32::from(raw) + b) / 10.0, 2),
            tidy(asked * 10.0, 2),
        ),
    )
    .hint("Hex to decimal first; then B × 10^Bexp before adding; then the whole times 10^Rexp.")
    .text(r##"
**The event log.** The SEL, the system event log, keeps 16-byte records in the BMC's own storage. ipmitool's source lays a standard record out: bytes 0 and 1, the record ID, little-endian; byte 2, the record type (02h for the standard one; C0h to DFh are OEM records with a timestamp, E0h to FFh OEM records without); bytes 3 to 6, the timestamp, seconds since 1970, little-endian; 7 and 8, the generator ID; 9, the event message revision; 10, the sensor type; 11, the sensor number; 12, the event direction in bit 7 (1 is deasserted) and the event type in bits 0 to 6 (01h for a threshold, 6Fh for a sensor-specific event); 13 to 15, three event data bytes, whose first holds the event's offset in its low four bits. A timestamp below 20000000h is printed as " Pre-Init ": the BMC's clock was not yet set.

`ipmitool sel elist` prints a line a record, its fields between ` | `: the ID in hex, the date (strftime's `%x`; ipmitool sets its locale from the environment, so the format is the machine's: 12/10/26 for 10 December 2026 in the C locale, the only one installed here to check, and differently in others), the time in the local time zone of the machine running ipmitool (its source has a `-Z` option for UTC), the sensor type with the SDR's name for the sensor, the event's description from ipmitool's tables, `Asserted` or `Deasserted`, and for a threshold event the reading and the threshold. Its manual shows no such line; the shape below is from its source. One part is a guess, not the standard: for a memory event (sensor type 0Ch) of sensor number 0 whose first data byte has bits 5 and 4 at 10b, the generic code prints `CPU n DIMM m` from the third data byte, n its low four bits and m its high four, under a `/*TODO*/` and skipped for Supermicro and Quanta machines. The model's vendor encodes its DIMMs that way; Dell's, decoded in ipmitool's OEM code, differ. A DIMM number from a SEL is only as good as the vendor's documentation of its bytes.
"##)
    .figure(
        fig("bmc-sel"),
        "Three records of node 7's SEL as a model. Press a byte to name its field; the elist line fills in as the fields each part needs are named. Dates and times are as ipmitool prints them on a machine whose locale is C and whose time zone is UTC. The SDR names are the model's repository (Inlet Temp is sensor 30h, PSU3 Status 53h, both from generator 0020h); the memory event's DIMM is in its third data byte as ipmitool's generic code reads it, the model's vendor's encoding.",
    )
    .goal(
        "decode",
        "Decode all three records: name every field of each.",
        fig("bmc-sel"),
        "decoded=3",
        &format!(
            "The three lines:\n\n    {}\n    {}\n    {}\n\nThe first is the inlet crossing its upper critical threshold, the byte the previous figure found; the third is PSU3 losing its input, which Redfish reported as LossOfInput. The second is a correctable memory error: sensor type 0Ch, event type 6Fh, offset 0, \"Correctable ECC\", and data 1 at 20h has bits 5 and 4 at 10b, so ipmitool reads the third data byte, 21h, as CPU 1 (its low four bits) and DIMM 2 (its high four).\n\nThe tempting misreading is the timestamp in the order it is stored: 10 6A 1A 6B read straight is 106A1A6Bh, a date in 1978, which ipmitool would print as Pre-Init. Every multi-byte field of a SEL record is little-endian.",
            elist[0], elist[1], elist[2],
        ),
    )
    .hint("Each record has eleven fields. A field spans one, two or four bytes; pressing any of its bytes names it.")
    .word(
        "stamp",
        &format!(
            "A SEL record's bytes 3 to 6 are {:02X} {:02X} {:02X} {:02X}. On what date, in UTC, was it logged? Answer as YYYY-MM-DD.",
            ASK_STAMP[0], ASK_STAMP[1], ASK_STAMP[2], ASK_STAMP[3]
        ),
        &[
            iso.as_str(),
            "7 August 2026",
            "7 Aug 2026",
            "August 7, 2026",
            "August 7 2026",
            "07-08-2026",
        ],
        &format!(
            "{y}-{mo:02}-{d:02}, at {h:02}:{mi:02}:{s:02} UTC. Little-endian, the last byte is the most significant: {stamp:08X}h = {} seconds since 1 January 1970 = {} days and {} s, which falls on {y}-{mo:02}-{d:02}.\n\nThe tempting answer reads the bytes as printed, {stamp_be:08X}h = {} seconds, {by}-{bmo:02}-{bd:02}: the slip of forgetting that the record stores the low byte first. Taking ipmitool's printed time for UTC is the other: it prints the local time of the machine it runs on, unless told otherwise.",
            grouped(u128::from(stamp)),
            grouped(u128::from(stamp / 86_400)),
            grouped(u128::from(stamp % 86_400)),
            grouped(u128::from(stamp_be)),
        ),
    )
    .hint("Reverse the bytes, turn the hex into seconds, divide by 86 400 for days since 1 January 1970.")
    .text(r##"
**Why IPMI stays off any network you do not control.** US-CERT's alert TA13-207A (26 July 2013, last revised 7 October 2016) says IPMI "provides low-level access to a system that can override operating system controls", and passes on Dan Farmer's findings: passwords kept in clear text on the BMC, one password often opening a whole group of machines, root on a BMC meaning full control of its server, old network services, remote consoles, few tools to watch them, and "Certain types of traffic to and from the BMC are not encrypted." It advises keeping the traffic, "usually UDP port 623", on a management VLAN; strong, unique passwords; encryption; disabling "cipher 0", which is "enabled by default on many IPMI enabled devices"; disabling anonymous logins; and wiping a BMC's flash at the end of its life. Farmer's own count, in "IPMI: Freight Train to Hell" (2013), among the servers that claimed IPMI 2.0 and where he could find a valid account: "Cipher 0 Enabled 20513, Total Scanned 35494, Percent Enabled 57.8". With suite 0, he writes, "any password may be used, as it will be ignored. A valid account is required for authentication"; NVD's CVE-2013-4782 records one vendor's case: "The Supermicro BMC implementation allows remote attackers to bypass authentication and execute arbitrary IPMI commands by using cipher suite 0 (aka cipher zero) and an arbitrary password."

The second flaw is the specification's own. CVE-2013-4786: "The IPMI 2.0 specification supports RMCP+ Authenticated Key-Exchange Protocol (RAKP) authentication, which allows remote attackers to obtain password hashes and conduct offline password guessing attacks by obtaining the HMAC from a RAKP message 2 response from a BMC." What the messages carry is in the comments of ipmitool's `lanplus_crypt.c`: the BMC's RAKP 2 brings an HMAC keyed with the user's password over both session IDs, both random numbers, the BMC's GUID, the role and the user name, every one of them sent in the clear in messages 1 and 2, before the console has proved anything. So anyone who reaches the port and knows a user name can take that HMAC home and try passwords against it. Farmer's paper: "It doesn't appear to be possible to turn off RAKP if version 2.0 is supported short of disabling IPMI over the channel"; his page "Leaky hashes in the RAKP Protocol": "no one else can disable this feature either, as it's part of the IPMI specification", only message 2 is needed, and the reply itself tells whether an account name is valid.
"##)
    .figure(
        fig("bmc-rakp"),
        "An IPMI 2.0 session over RMCP+, message by message, as ipmitool's lanplus code names and fills them (payload types 10h to 15h). The model: an admin's console on the management network proposes the algorithms of suite 17; with the attacker on the port, the console is the attacker's, who knows a valid user name but not its password, and proposes those of suite 0 when the BMC accepts them, otherwise those of 17. Step with Next. Press a message to mark it and read what it carries.",
    )
    .goal(
        "rakp",
        "Mark the message the attacker needs to guess the password offline, and set the BMC so that cipher suite 0 no longer works while the attacker can still reach UDP 623.",
        fig("bmc-rakp"),
        "marked=rakp2&cipher0=0&attacker=1",
        "RAKP 2, with suite 0 refused and the attacker still on the port. Refusing suite 0 stops the login with any password; it does nothing to RAKP 2, which the BMC sends to anyone who asks with a valid user name, before any proof, carrying an HMAC of everything in messages 1 and 2 keyed by the password. The attacker stops there and guesses at home. Only keeping the port out of reach (the attacker toggle) stops both.\n\nThe tempting mark is RAKP 3, the console's proof: it is keyed by the password too, but the attacker would have to send it, and cannot. The tempting setting is cipher 0 off as the whole fix: that is TA13-207A's advice and it is right, but CVE-2013-4786 is in the specification itself.",
    )
    .hint("Which message comes from the BMC, before the console proves anything, and is keyed with the password?")
    .about(
        "guess",
        &format!(
            "In the model, a password is {GUESS_LENGTH} characters from lowercase letters and digits ({GUESS_ALPHABET} symbols), and an offline guesser tries 20 million a second against a RAKP 2 HMAC (Farmer's undated page on RAKP, from the time of the 2013 finding, gives \"20M+ passwords/sec\" for hashcat and john; one current GPU is much faster, so the model's 20 million a second, taken for every suite, is generous to the defender). How many hours to try every password?"
        ),
        hours,
        0.5,
        "hours",
        &format!(
            "About {} hours: {GUESS_ALPHABET}^{GUESS_LENGTH} = {} passwords, / 20 000 000 a second = {} s, / 3 600 = {} h. On average the right one turns up halfway, in about {} h: less than a day.\n\nThe tempting {} divides the seconds by 60 and calls the minutes hours; the tempting {} hours counts only the 26 letters. Every character added multiplies the time by {GUESS_ALPHABET}, and mixed case and digits (62 symbols) at 8 characters take {} days; IPMI 2.0 allows up to 20 characters (ipmitool's manual), and NVIDIA asks 13 to 20 for the DGX B300's BMC.",
            tidy(hours, 1),
            grouped(u128::from(GUESS_ALPHABET).pow(8)),
            grouped(u128::from(GUESS_ALPHABET).pow(8) / 20_000_000),
            tidy(hours, 2),
            tidy(hours / 2.0, 1),
            grouped(u128::from(GUESS_ALPHABET).pow(8) / 20_000_000 / 60),
            tidy(guess_hours(26, GUESS_LENGTH), 1),
            tidy(guess_hours(62, GUESS_LENGTH) / 24.0, 0),
        ),
    )
    .hint("Alphabet to the power of the length, divided by the rate, divided by 3 600.")
    .text(r##"
**What to do.** Put every BMC on a **separate management network** that only administrators' machines reach, and never let UDP 623 or the BMC's HTTPS out of it (ipmitool's manual: enable IPMI over the LAN only in "'trusted' environments" or "where there is a dedicated secure 'management network'"). Give each BMC a **unique, strong password**, as long as the BMC takes, since RAKP lets anyone on the port guess offline. **Refuse cipher suite 0** (`ipmitool channel getciphers ipmi` lists the suites a channel offers; NOT RUN). And where Redfish does the job, **turn IPMI over the LAN off**, as Lenovo ships the SR675 V3.

Redfish is not safe by being newer. CVE-2024-54085: "AMI's SPx contains a vulnerability in the BMC where an Attacker may bypass authentication remotely through the Redfish Host Interface" (NVD 9.8; in CISA's catalogue of known exploited vulnerabilities since 25 June 2025); CVE-2022-40242 was a "MegaRAC Default Credentials Vulnerability". Nor is a BMC safe from its own host: CVE-2019-6260, nicknamed "pantsdown" in Stewart Smith's post on it (23 January 2019, which NVD's record links; the record itself does not use the name), says the bridges of ASPEED's AST2400 and AST2500 "allow arbitrary read and write access to the BMC's physical address space from the host". The management network keeps strangers off the port; updates and the host's own security are still needed, and updating firmware is the next lesson's.
"##)
    .text(
        "**What you can do now**

- Say what a BMC is, what powers it, what it does (power, console, KVM, virtual media, sensors, the event log, updates, inventory), and where it sits on a DGX B300.
- Walk a Redfish tree from /redfish/v1/ by its links, read @odata.id, @odata.type and Status, follow HealthRollup to a failed part, and count the GETs.
- Tell Basic authentication from a session's X-Auth-Token, and say what a ComputerSystem.Reset with ForceOff, PowerCycle or FullPowerCycle does.
- Turn a full sensor record's raw byte into a value with M, B and the exponents, and find the byte at which a threshold is crossed.
- Decode a 16-byte SEL record, its little-endian timestamp included, and read ipmitool's elist line, knowing which part is a vendor's encoding.
- Explain cipher suite 0 and RAKP's leaked HMAC, work out an offline guesser's time, and say why a separate management network comes first.

Next: the software inside the hardware.",
    )
}

// The Redfish tree: bmc-walk.

const V1: &str = "/redfish/v1";

/// One resource of node 7's tree, as the mock serves it.
#[derive(Debug)]
struct Res {
    /// Its name in a goal.
    key: &'static str,
    /// Its URI after `/redfish/v1`.
    path: &'static str,
    kind: &'static str,
    /// `Status.Health` and `Status.HealthRollup`; empty when absent.
    health: &'static str,
    rollup: &'static str,
    /// Other properties, as JSON lines.
    props: &'static [&'static str],
    /// Links: the property's name and the resource it points to.
    links: &'static [(&'static str, usize)],
    /// The resource above it.
    parent: usize,
}

const fn res(
    key: &'static str,
    path: &'static str,
    kind: &'static str,
    (health, rollup): (&'static str, &'static str),
    props: &'static [&'static str],
    links: &'static [(&'static str, usize)],
    parent: usize,
) -> Res {
    Res {
        key,
        path,
        kind,
        health,
        rollup,
        props,
        links,
        parent,
    }
}

const NONE: (&str, &str) = ("", "");
const FINE: (&str, &str) = ("OK", "");

static TREE: [Res; 23] = [
    res(
        "root",
        "/",
        "#ServiceRoot.v1_22_0.ServiceRoot",
        NONE,
        &[r#""RedfishVersion": "1.25.0""#],
        &[
            ("Systems", 1),
            ("Chassis", 3),
            ("Managers", 19),
            ("SessionService", 21),
            ("Links.Sessions", 22),
        ],
        0,
    ),
    res(
        "systems",
        "/Systems",
        "#ComputerSystemCollection.ComputerSystemCollection",
        NONE,
        &[r#""Members@odata.count": 1"#],
        &[("Members[0]", 2)],
        0,
    ),
    res(
        "system",
        "/Systems/node07",
        "#ComputerSystem.v1_29_0.ComputerSystem",
        FINE,
        &[
            r#""PowerState": "On""#,
            r##""Actions": {"#ComputerSystem.Reset": {...}}"##,
        ],
        &[],
        1,
    ),
    res(
        "chassis-list",
        "/Chassis",
        "#ChassisCollection.ChassisCollection",
        NONE,
        &[r#""Members@odata.count": 1"#],
        &[("Members[0]", 4)],
        0,
    ),
    res(
        "chassis",
        "/Chassis/node07",
        "#Chassis.v1_29_0.Chassis",
        ("OK", "Critical"),
        &[],
        &[("ThermalSubsystem", 5), ("PowerSubsystem", 13)],
        3,
    ),
    res(
        "thermal",
        "/Chassis/node07/ThermalSubsystem",
        "#ThermalSubsystem.v1_5_0.ThermalSubsystem",
        ("OK", "Critical"),
        &[],
        &[("Fans", 6)],
        4,
    ),
    res(
        "fans",
        "/Chassis/node07/ThermalSubsystem/Fans",
        "#FanCollection.FanCollection",
        NONE,
        &[r#""Members@odata.count": 6"#],
        &[
            ("Members[0]", 7),
            ("Members[1]", 8),
            ("Members[2]", 9),
            ("Members[3]", 10),
            ("Members[4]", 11),
            ("Members[5]", 12),
        ],
        5,
    ),
    res(
        "fan1",
        "/Chassis/node07/ThermalSubsystem/Fans/Fan1",
        "#Fan.v1_6_0.Fan",
        FINE,
        &[r#""SpeedPercent": {"Reading": 52}"#],
        &[],
        6,
    ),
    res(
        "fan2",
        "/Chassis/node07/ThermalSubsystem/Fans/Fan2",
        "#Fan.v1_6_0.Fan",
        FINE,
        &[r#""SpeedPercent": {"Reading": 51}"#],
        &[],
        6,
    ),
    res(
        "fan3",
        "/Chassis/node07/ThermalSubsystem/Fans/Fan3",
        "#Fan.v1_6_0.Fan",
        FINE,
        &[r#""SpeedPercent": {"Reading": 52}"#],
        &[],
        6,
    ),
    res(
        "fan4",
        "/Chassis/node07/ThermalSubsystem/Fans/Fan4",
        "#Fan.v1_6_0.Fan",
        ("Critical", ""),
        &[r#""SpeedPercent": {"Reading": 0}"#],
        &[],
        6,
    ),
    res(
        "fan5",
        "/Chassis/node07/ThermalSubsystem/Fans/Fan5",
        "#Fan.v1_6_0.Fan",
        FINE,
        &[r#""SpeedPercent": {"Reading": 53}"#],
        &[],
        6,
    ),
    res(
        "fan6",
        "/Chassis/node07/ThermalSubsystem/Fans/Fan6",
        "#Fan.v1_6_0.Fan",
        FINE,
        &[r#""SpeedPercent": {"Reading": 52}"#],
        &[],
        6,
    ),
    res(
        "power",
        "/Chassis/node07/PowerSubsystem",
        "#PowerSubsystem.v1_2_0.PowerSubsystem",
        ("OK", "Warning"),
        &[],
        &[("PowerSupplies", 14)],
        4,
    ),
    res(
        "psus",
        "/Chassis/node07/PowerSubsystem/PowerSupplies",
        "#PowerSupplyCollection.PowerSupplyCollection",
        NONE,
        &[r#""Members@odata.count": 4"#],
        &[
            ("Members[0]", 15),
            ("Members[1]", 16),
            ("Members[2]", 17),
            ("Members[3]", 18),
        ],
        13,
    ),
    res(
        "psu1",
        "/Chassis/node07/PowerSubsystem/PowerSupplies/PSU1",
        "#PowerSupply.v1_8_0.PowerSupply",
        FINE,
        &[
            r#""LineInputStatus": "Normal""#,
            r#""PowerCapacityWatts": 2600"#,
        ],
        &[],
        14,
    ),
    res(
        "psu2",
        "/Chassis/node07/PowerSubsystem/PowerSupplies/PSU2",
        "#PowerSupply.v1_8_0.PowerSupply",
        FINE,
        &[
            r#""LineInputStatus": "Normal""#,
            r#""PowerCapacityWatts": 2600"#,
        ],
        &[],
        14,
    ),
    res(
        "psu3",
        "/Chassis/node07/PowerSubsystem/PowerSupplies/PSU3",
        "#PowerSupply.v1_8_0.PowerSupply",
        ("Warning", ""),
        &[
            r#""LineInputStatus": "LossOfInput""#,
            r#""PowerCapacityWatts": 2600"#,
        ],
        &[],
        14,
    ),
    res(
        "psu4",
        "/Chassis/node07/PowerSubsystem/PowerSupplies/PSU4",
        "#PowerSupply.v1_8_0.PowerSupply",
        FINE,
        &[
            r#""LineInputStatus": "Normal""#,
            r#""PowerCapacityWatts": 2600"#,
        ],
        &[],
        14,
    ),
    res(
        "managers",
        "/Managers",
        "#ManagerCollection.ManagerCollection",
        NONE,
        &[r#""Members@odata.count": 1"#],
        &[("Members[0]", 20)],
        0,
    ),
    res(
        "bmc",
        "/Managers/bmc",
        "#Manager.v1_25_0.Manager",
        FINE,
        &[r#""ManagerType": "BMC""#],
        &[],
        19,
    ),
    res(
        "sessionservice",
        "/SessionService",
        "#SessionService.v1_2_0.SessionService",
        NONE,
        &[r#""SessionTimeout": 600"#],
        &[("Sessions", 22)],
        0,
    ),
    res(
        "sessions",
        "/SessionService/Sessions",
        "#SessionCollection.SessionCollection",
        NONE,
        &[r#""Members@odata.count": 0"#],
        &[],
        21,
    ),
];

/// The full URI of a resource of the tree.
fn uri(i: usize) -> String {
    if TREE[i].path == "/" {
        format!("{V1}/")
    } else {
        format!("{V1}{}", TREE[i].path)
    }
}

/// Walking node 7's tree from the root.
#[derive(Clone, Debug)]
pub struct Walk {
    at: usize,
    gets: u32,
}

impl Walk {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self { at: 0, gets: 1 }
    }

    /// The resource whose goal name is `key` (the root if none).
    fn index(key: &str) -> usize {
        TREE.iter().position(|r| r.key == key).unwrap_or(0)
    }

    /// The fewest GETs from the root, its own included, to open `to`.
    fn min_gets(to: usize) -> u32 {
        let mut dist = [u32::MAX; 23];
        dist[0] = 1;
        let mut queue = std::collections::VecDeque::from([0]);
        while let Some(i) = queue.pop_front() {
            for &(_, j) in TREE[i].links {
                if dist[j] == u32::MAX {
                    dist[j] = dist[i] + 1;
                    queue.push_back(j);
                }
            }
        }
        dist[to]
    }

    /// GETs to read every fan's Health from the root, nothing opened twice.
    fn fans_read_gets() -> u32 {
        let fans = Self::index("fans");
        Self::min_gets(fans) + u32::try_from(TREE[fans].links.len()).unwrap_or(0)
    }

    fn open(&mut self, i: usize) {
        self.at = i;
        self.gets += 1;
    }

    /// The resource's status as JSON, or nothing.
    fn status(r: &Res) -> Vec<String> {
        if r.health.is_empty() {
            return Vec::new();
        }
        let mut lines = vec![
            r#""Status": {"#.to_owned(),
            format!(r#"  "State": "Enabled", "Health": "{}""#, r.health),
        ];
        if !r.rollup.is_empty() {
            lines.push(format!(r#"  "HealthRollup": "{}""#, r.rollup));
        }
        lines.push("}".to_owned());
        lines
    }
}

impl Figure for Walk {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let r = &TREE[self.at];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-tiny lf-mono lf-bold",
            &format!("GET {}", uri(self.at)),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!("GETs so far: {}", self.gets),
        );
        let mut lines = vec![
            format!(r#""@odata.id": "{}""#, short(&uri(self.at))),
            format!(r#""@odata.type": "{}""#, r.kind),
        ];
        lines.extend(Self::status(r));
        lines.extend(r.props.iter().map(|p| (*p).to_owned()));
        let mut y = 54.0;
        for line in &lines {
            let class = if line.contains("Critical") {
                "lf-tiny lf-mono lf-bad"
            } else if line.contains("Warning") || line.contains("LossOfInput") {
                "lf-tiny lf-mono lf-warn"
            } else {
                "lf-tiny lf-mono"
            };
            svg.text((12.0, y), class, line);
            y += 14.0;
        }
        y += 4.0;
        if r.links.is_empty() {
            svg.text(
                (12.0, y + 10.0),
                "lf-small lf-muted",
                "No links further down.",
            );
        }
        for &(label, to) in r.links {
            let tail = tail(TREE[to].path);
            svg.hit(&format!("go:{to}"), &format!("Open {label}"), |s| {
                s.rect((8.0, y - 1.0, 384.0, 18.0), 3.0, "lf-bit");
                s.text(
                    (14.0, y + 11.5),
                    "lf-tiny lf-mono",
                    &format!("\"{label}\" → {tail}"),
                );
            });
            y += 21.0;
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("back", "Back up one level", self.at != 0),
            button("root", "Start again at the root", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("back") if self.at != 0 => {
                let up = TREE[self.at].parent;
                self.open(up);
            }
            Some("root") => {
                self.at = 0;
                self.gets = 1;
            }
            _ => {}
        }
        if let Some(to) = action.hit("go:").and_then(|s| s.parse::<usize>().ok())
            && TREE[self.at].links.iter().any(|&(_, j)| j == to)
        {
            self.open(to);
        }
    }

    fn readout(&self) -> String {
        let r = &TREE[self.at];
        let mut text = format!("GET number {}: {}, a {}.", self.gets, uri(self.at), r.kind);
        if !r.health.is_empty() {
            let _ = write!(text, " Health {}", r.health);
            if !r.rollup.is_empty() {
                let _ = write!(text, ", HealthRollup {}", r.rollup);
            }
            text.push('.');
        }
        for p in r.props {
            let _ = write!(text, " {p}.");
        }
        if r.links.is_empty() {
            text.push_str(" No links.");
        } else {
            let names: Vec<_> = r.links.iter().map(|(l, _)| *l).collect();
            let _ = write!(text, " Links: {}.", names.join(", "));
        }
        text
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "at" => TREE[self.at].key == want,
            "fewest" => flag(want, self.gets == Self::min_gets(self.at)),
            _ => false,
        })
    }
}

/// A URI shortened to fit: the last three parts after `/redfish/v1`.
fn short(uri: &str) -> String {
    let parts: Vec<_> = uri.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() <= 5 {
        uri.to_owned()
    } else {
        format!(".../{}", parts[parts.len() - 3..].join("/"))
    }
}

/// The last two parts of a path.
fn tail(path: &str) -> String {
    let parts: Vec<_> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() <= 2 {
        path.to_owned()
    } else {
        format!(".../{}", parts[parts.len() - 2..].join("/"))
    }
}

// A full sensor record: bmc-sdr.

/// A threshold of a sensor record: its name, short name, the offset of
/// its event, its raw byte, and whether it is an upper one.
#[derive(Debug)]
struct Threshold {
    name: &'static str,
    short: &'static str,
    offset: u8,
    raw: u8,
    upper: bool,
}

/// A linear, unsigned full sensor record (the model's factors).
#[derive(Debug)]
struct Record {
    name: &'static str,
    number: u8,
    kind: u8,
    unit: &'static str,
    m: i32,
    b: i32,
    bexp: i32,
    rexp: i32,
    /// Least severe first, uppers and lowers apart.
    thresholds: &'static [Threshold],
    /// The raw byte the figure starts at.
    start: u8,
}

/// `value` times ten to the `exp`, dividing for a negative one, so that
/// 400 / 10 is exactly 40.
fn ten(value: f64, exp: i32) -> f64 {
    if exp >= 0 {
        value * 10_f64.powi(exp)
    } else {
        value / 10_f64.powi(-exp)
    }
}

/// ipmitool's conversion of a raw unsigned byte, for a linear sensor.
fn linear(m: i32, b: i32, bexp: i32, rexp: i32, x: u8) -> f64 {
    ten(f64::from(m * i32::from(x)) + ten(f64::from(b), bexp), rexp)
}

impl Record {
    fn value(&self, x: u8) -> f64 {
        linear(self.m, self.b, self.bexp, self.rexp, x)
    }

    /// Whether the reading `x` has passed `t` (the model's rule: an upper
    /// threshold when reached, a lower one when fallen to).
    fn passed(t: &Threshold, x: u8) -> bool {
        if t.upper { x >= t.raw } else { x <= t.raw }
    }

    /// The worst threshold the reading `x` has passed.
    fn worst(&self, x: u8) -> Option<&Threshold> {
        self.thresholds
            .iter()
            .filter(|t| Self::passed(t, x))
            .max_by_key(|t| t.offset)
    }

    /// The SEL line for the worst threshold passed, in elist's shape.
    fn event(&self, x: u8) -> Option<String> {
        let t = self.worst(x)?;
        let desc = THRESHOLD_EVENTS[usize::from(t.offset)].trim_end();
        Some(format!(
            "{} {} | {desc} | Asserted | Reading {} {} Threshold {} {}",
            sensor_type(self.kind),
            self.name,
            ipmi_number(self.value(x)),
            if t.offset % 2 == 1 { ">" } else { "<" },
            ipmi_number(self.value(t.raw)),
            self.unit,
        ))
    }
}

/// A reading as ipmitool prints it: no decimals when whole, else two.
fn ipmi_number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}

/// ipmitool's threshold event descriptions, by offset (`ipmi_sel.h`; the
/// "going low" ones end in a space there).
const THRESHOLD_EVENTS: [&str; 12] = [
    "Lower Non-critical going low ",
    "Lower Non-critical going high",
    "Lower Critical going low ",
    "Lower Critical going high",
    "Lower Non-recoverable going low ",
    "Lower Non-recoverable going high",
    "Upper Non-critical going low ",
    "Upper Non-critical going high",
    "Upper Critical going low ",
    "Upper Critical going high",
    "Upper Non-recoverable going low ",
    "Upper Non-recoverable going high",
];

/// ipmitool's name for a sensor type (`ipmi_strings.c`), for those used.
fn sensor_type(kind: u8) -> &'static str {
    match kind {
        0x01 => "Temperature",
        0x02 => "Voltage",
        0x04 => "Fan",
        0x08 => "Power Supply",
        0x0C => "Memory",
        _ => "Unknown",
    }
}

static SENSORS: [Record; 3] = [
    Record {
        name: "Inlet Temp",
        number: 0x30,
        kind: 0x01,
        unit: "degrees C",
        m: 5,
        b: -200,
        bexp: -1,
        rexp: -1,
        thresholds: &[
            Threshold {
                name: "Upper non-critical",
                short: "unc",
                offset: 0x07,
                raw: 74,
                upper: true,
            },
            Threshold {
                name: "Upper critical",
                short: "ucr",
                offset: 0x09,
                raw: 84,
                upper: true,
            },
            Threshold {
                name: "Upper non-recoverable",
                short: "unr",
                offset: 0x0B,
                raw: 94,
                upper: true,
            },
        ],
        start: 54,
    },
    Record {
        name: "Fan 4",
        number: 0x44,
        kind: 0x04,
        unit: "RPM",
        m: 100,
        b: 0,
        bexp: 0,
        rexp: 0,
        thresholds: &[
            Threshold {
                name: "Lower non-critical",
                short: "lnc",
                offset: 0x00,
                raw: 8,
                upper: false,
            },
            Threshold {
                name: "Lower critical",
                short: "lcr",
                offset: 0x02,
                raw: 5,
                upper: false,
            },
            Threshold {
                name: "Lower non-recoverable",
                short: "lnr",
                offset: 0x04,
                raw: 3,
                upper: false,
            },
        ],
        start: 52,
    },
    Record {
        name: "12V",
        number: 0x60,
        kind: 0x02,
        unit: "Volts",
        m: 6,
        b: 0,
        bexp: 0,
        rexp: -2,
        thresholds: &[
            Threshold {
                name: "Lower critical",
                short: "lcr",
                offset: 0x02,
                raw: 180,
                upper: false,
            },
            Threshold {
                name: "Upper critical",
                short: "ucr",
                offset: 0x09,
                raw: 220,
                upper: true,
            },
        ],
        start: 200,
    },
];

/// One sensor record and the raw byte it reads.
#[derive(Clone, Debug)]
pub struct Sdr {
    sensor: usize,
    raw: u8,
}

impl Sdr {
    pub fn new(spec: &FigureSpec) -> Self {
        let sensor = usize::try_from(spec.whole("sensor", 0).clamp(0, 2)).unwrap_or(0);
        let raw = stop(spec.number("raw", f64::from(SENSORS[sensor].start)), 0, 255);
        Self {
            sensor,
            raw: u8::try_from(raw).unwrap_or(0),
        }
    }

    fn record(&self) -> &'static Record {
        &SENSORS[self.sensor]
    }

    /// The short name of the worst threshold passed, when the reading sits
    /// exactly on its raw byte: the byte at which it is crossed.
    fn first(&self) -> &'static str {
        match self.record().worst(self.raw) {
            Some(t) if t.raw == self.raw => t.short,
            _ => "none",
        }
    }
}

impl Figure for Sdr {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let r = self.record();
        let x = self.raw;
        let v = r.value(x);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("Full sensor record: {:02X}h {}", r.number, r.name),
        );
        svg.text(
            (8.0, 32.0),
            "lf-tiny",
            &format!(
                "Type {:02X}h {}, unit {}, linear, unsigned",
                r.kind,
                sensor_type(r.kind),
                r.unit
            ),
        );
        svg.text(
            (8.0, 50.0),
            "lf-small lf-mono",
            &format!(
                "M = {}, B = {}, Bexp = {}, Rexp = {}",
                r.m, r.b, r.bexp, r.rexp
            ),
        );
        svg.text(
            (8.0, 68.0),
            "lf-small lf-mono",
            &format!(
                "x = {x:02X}h = {x}: ({} × {x} + {} × 10^{}) × 10^{}",
                r.m, r.b, r.bexp, r.rexp
            ),
        );
        svg.text(
            (8.0, 92.0),
            "lf-big",
            &format!("= {} {}", ipmi_number(v), r.unit),
        );
        // The raw scale, 0 to 255, with the thresholds.
        let at = |raw: u8| 16.0 + f64::from(raw) * 368.0 / 255.0;
        svg.rect((16.0, 110.0, 368.0, 14.0), 3.0, "lf-box");
        for t in r.thresholds {
            let class = if Record::passed(t, x) {
                "lf-bad-line"
            } else {
                "lf-line"
            };
            svg.line((at(t.raw), 104.0), (at(t.raw), 130.0), class);
        }
        svg.circle((at(x), 117.0), 5.0, "lf-dot lf-flash");
        svg.text((16.0, 144.0), "lf-tiny lf-muted", "raw 0");
        svg.text((384.0, 144.0), "lf-tiny lf-muted lf-end", "raw 255");
        let mut y = 166.0;
        for t in r.thresholds {
            let passed = Record::passed(t, x);
            svg.text(
                (8.0, y),
                if passed {
                    "lf-small lf-bad"
                } else {
                    "lf-small"
                },
                &format!(
                    "{}: raw {} ({:02X}h) = {} {}, {}",
                    t.name,
                    t.raw,
                    t.raw,
                    ipmi_number(r.value(t.raw)),
                    r.unit,
                    if passed { "passed" } else { "not passed" }
                ),
            );
            y += 18.0;
        }
        y += 8.0;
        svg.text((8.0, y), "lf-small lf-bold", "The SEL would record:");
        y += 16.0;
        match (r.event(x), r.worst(x)) {
            (Some(line), Some(t)) => {
                for part in wrap(&line, 62) {
                    svg.text((8.0, y), "lf-tiny lf-mono", &part);
                    y += 14.0;
                }
                svg.text(
                    (8.0, y),
                    "lf-tiny lf-mono lf-muted",
                    &format!(
                        "type {:02X}h, sensor {:02X}h, event 01h, data {:02X}h {x:02X}h {:02X}h",
                        r.kind,
                        r.number,
                        0x50 | t.offset,
                        t.raw
                    ),
                );
            }
            _ => {
                svg.text((8.0, y), "lf-tiny", "Nothing: no threshold passed.");
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "raw",
                "Raw byte",
                (0.0, 255.0, 1.0),
                f64::from(self.raw),
                format!("{:02X}h = {}", self.raw, self.raw),
            ),
            pick(
                "sensor",
                "Sensor",
                &["Inlet Temp", "Fan 4", "12V"],
                self.sensor,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("raw") {
            self.raw = u8::try_from(stop(v, 0, 255)).unwrap_or(0);
        }
        if let Some(i) = action.picked("sensor") {
            self.sensor = i.min(2);
            self.raw = SENSORS[self.sensor].start;
        }
    }

    fn readout(&self) -> String {
        let r = self.record();
        let mut text = format!(
            "{} reads {:02X}h, {}: {} {}.",
            r.name,
            self.raw,
            self.raw,
            ipmi_number(r.value(self.raw)),
            r.unit
        );
        match r.event(self.raw) {
            Some(line) => {
                let _ = write!(text, " The SEL would record: {line}.");
            }
            None => text.push_str(" No threshold passed."),
        }
        text
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sensor" => want.parse::<usize>().is_ok_and(|s| s == self.sensor),
            "first" => self.first() == want,
            _ => false,
        })
    }
}

// SEL records: bmc-sel.

/// A SEL record's fields: name, first byte, byte after the last.
const FIELDS: [(&str, usize, usize); 11] = [
    ("Record ID", 0, 2),
    ("Record type", 2, 3),
    ("Timestamp", 3, 7),
    ("Generator ID", 7, 9),
    ("Event message revision", 9, 10),
    ("Sensor type", 10, 11),
    ("Sensor number", 11, 12),
    ("Event direction and type", 12, 13),
    ("Event data 1", 13, 14),
    ("Event data 2", 14, 15),
    ("Event data 3", 15, 16),
];

/// The model's three records of node 7's SEL.
const RECORDS: [[u8; 16]; 3] = [
    [
        0x11, 0x00, 0x02, 0x10, 0x6A, 0x1A, 0x6B, 0x20, 0x00, 0x04, 0x01, 0x30, 0x01, 0x59, 0x54,
        0x54,
    ],
    [
        0x12, 0x00, 0x02, 0x02, 0x6D, 0x1A, 0x6B, 0x20, 0x00, 0x04, 0x0C, 0x00, 0x6F, 0x20, 0xFF,
        0x21,
    ],
    [
        0x13, 0x00, 0x02, 0xC5, 0x6E, 0x1A, 0x6B, 0x20, 0x00, 0x04, 0x08, 0x53, 0x6F, 0x03, 0xFF,
        0xFF,
    ],
];

/// The model's SDR names: generator, sensor type, number, name.
const SDR_NAMES: [(u16, u8, u8, &str); 2] = [
    (0x0020, 0x01, 0x30, "Inlet Temp"),
    (0x0020, 0x08, 0x53, "PSU3 Status"),
];

/// The field a byte belongs to.
fn field_of(byte: usize) -> usize {
    FIELDS
        .iter()
        .position(|&(_, a, b)| (a..b).contains(&byte))
        .unwrap_or(0)
}

/// Seconds since 1970 as a UTC date and time.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn civil(secs: u32) -> (i64, u32, u32, u32, u32, u32) {
    let days = i64::from(secs / 86_400);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m as u32, d as u32, rem / 3600, rem % 3600 / 60, rem % 60)
}

fn stamp_of(rec: &[u8; 16]) -> u32 {
    u32::from_le_bytes([rec[3], rec[4], rec[5], rec[6]])
}

fn generator_of(rec: &[u8; 16]) -> u16 {
    u16::from_le_bytes([rec[7], rec[8]])
}

/// The SDR name of a record's sensor, if the model's repository has one.
fn sdr_name(rec: &[u8; 16]) -> Option<&'static str> {
    SDR_NAMES
        .iter()
        .find(|&&(g, t, n, _)| g == generator_of(rec) && t == rec[10] && n == rec[11])
        .map(|&(.., name)| name)
}

/// The event's description from ipmitool's tables, for those used.
fn event_desc(rec: &[u8; 16]) -> &'static str {
    let offset = rec[13] & 0x0F;
    match (rec[12] & 0x7F, rec[10], offset) {
        (0x01, _, o) if usize::from(o) < THRESHOLD_EVENTS.len() => {
            THRESHOLD_EVENTS[usize::from(o)].trim_end()
        }
        (0x6F, 0x0C, 0x00) => "Correctable ECC",
        (0x6F, 0x0C, 0x01) => "Uncorrectable ECC",
        (0x6F, 0x08, 0x03) => "Power Supply AC lost",
        _ => "Unknown",
    }
}

/// The parts of the elist line, each with the fields it needs.
fn elist_parts(rec: &[u8; 16]) -> Vec<(String, &'static [usize])> {
    fn part(text: String, needs: &'static [usize]) -> (String, &'static [usize]) {
        (text, needs)
    }
    let id = u16::from_le_bytes([rec[0], rec[1]]);
    let (y, mo, d, h, mi, s) = civil(stamp_of(rec));
    let sensor = match sdr_name(rec) {
        Some(name) => format!("{} {name}", sensor_type(rec[10])),
        None if rec[11] == 0 => sensor_type(rec[10]).to_owned(),
        None => format!("{} #0x{:02x}", sensor_type(rec[10]), rec[11]),
    };
    let mut parts = vec![
        part(format!("{id:4x}"), &[0]),
        part(format!("{mo:02}/{d:02}/{:02}", y % 100), &[1, 2]),
        part(format!("{h:02}:{mi:02}:{s:02} UTC"), &[2]),
        part(sensor, &[3, 5, 6]),
        part(event_desc(rec).to_owned(), &[5, 7, 8]),
        part(
            if rec[12] & 0x80 == 0 {
                "Asserted"
            } else {
                "Deasserted"
            }
            .to_owned(),
            &[7],
        ),
    ];
    if rec[12] & 0x7F == 0x01
        && let Some(r) = SENSORS
            .iter()
            .find(|r| r.number == rec[11] && r.kind == rec[10])
    {
        let high = (rec[13] & 0x0F) % 2 == 1;
        parts.push(part(
            format!(
                "Reading {} {} Threshold {} {}",
                ipmi_number(r.value(rec[14])),
                if high { ">" } else { "<" },
                ipmi_number(r.value(rec[15])),
                r.unit
            ),
            &[8, 9, 10],
        ));
    } else if rec[12] & 0x7F == 0x6F && rec[10] == 0x0C && rec[11] == 0 && rec[13] & 0x30 == 0x20 {
        parts.push(part(
            format!("CPU {} DIMM {}", rec[15] & 0x0F, rec[15] >> 4),
            &[8, 10],
        ));
    }
    parts
}

/// The whole line, as `ipmitool sel elist` prints it (with the time in
/// UTC).
fn elist_line(rec: &[u8; 16]) -> String {
    elist_parts(rec)
        .into_iter()
        .map(|(p, _)| p)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// What one field of a record says, in words.
fn explain(rec: &[u8; 16], field: usize) -> String {
    let (name, a, b) = FIELDS[field];
    let span = if b - a == 1 {
        format!("Byte {a}")
    } else {
        format!("Bytes {a} to {}", b - 1)
    };
    let what = match field {
        0 => format!(
            "little-endian, {:04X}h; printed in hex",
            u16::from_le_bytes([rec[0], rec[1]])
        ),
        1 => format!("{:02X}h, a standard record with a timestamp", rec[2]),
        2 => {
            let t = stamp_of(rec);
            let (y, mo, d, h, mi, s) = civil(t);
            format!(
                "little-endian, {t:08X}h = {} s since 1970 = {y}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC",
                grouped(u128::from(t))
            )
        }
        3 => format!(
            "little-endian, {:04X}h (the model's, the same on every record)",
            generator_of(rec)
        ),
        4 => format!("{:02X}h; elist does not print it", rec[9]),
        5 => format!("{:02X}h, {}", rec[10], sensor_type(rec[10])),
        6 => match sdr_name(rec) {
            Some(n) => format!("{:02X}h: the SDR names it {n}", rec[11]),
            None => format!(
                "{:02X}h: no SDR for it; for number 0 elist prints the type alone",
                rec[11]
            ),
        },
        7 => format!(
            "{:02X}h: bit 7 is {}, {}; event type {:02X}h, {}",
            rec[12],
            rec[12] >> 7,
            if rec[12] & 0x80 == 0 {
                "asserted"
            } else {
                "deasserted"
            },
            rec[12] & 0x7F,
            if rec[12] & 0x7F == 0x01 {
                "threshold"
            } else {
                "sensor-specific"
            }
        ),
        8 => {
            let mut s = format!(
                "{:02X}h: offset {}, {}",
                rec[13],
                rec[13] & 0x0F,
                event_desc(rec)
            );
            if rec[12] & 0x7F == 0x01 && rec[13] >> 4 == 0x5 {
                s.push_str("; bytes 2 and 3 hold the reading and the threshold");
            } else if rec[13] & 0x30 == 0x20 {
                s.push_str("; bits 5 and 4 at 10b: byte 3 holds an OEM code");
            } else {
                s.push_str("; bytes 2 and 3 unused");
            }
            s
        }
        9 => {
            if rec[12] & 0x7F == 0x01 {
                format!("{:02X}h = {}, the reading", rec[14], rec[14])
            } else {
                format!("{:02X}h, unused", rec[14])
            }
        }
        _ => {
            if rec[12] & 0x7F == 0x01 {
                format!("{:02X}h = {}, the threshold", rec[15], rec[15])
            } else if rec[13] & 0x30 == 0x20 {
                format!(
                    "{:02X}h: CPU {} (low four bits), DIMM {} (high four), as ipmitool reads it",
                    rec[15],
                    rec[15] & 0x0F,
                    rec[15] >> 4
                )
            } else {
                format!("{:02X}h, unused", rec[15])
            }
        }
    };
    format!("{span}, {name}: {what}.")
}

/// Naming the bytes of three SEL records.
#[derive(Clone, Debug)]
pub struct Sel {
    record: usize,
    named: [[bool; 11]; 3],
    last: Option<usize>,
}

impl Sel {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            record: usize::try_from(spec.whole("record", 0).clamp(0, 2)).unwrap_or(0),
            named: [[false; 11]; 3],
            last: None,
        }
    }

    fn decoded(&self) -> usize {
        self.named.iter().filter(|r| r.iter().all(|n| *n)).count()
    }
}

impl Figure for Sel {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let rec = &RECORDS[self.record];
        let named = &self.named[self.record];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "Record {} of 3: press a byte to name its field",
                self.record + 1
            ),
        );
        for (i, byte) in rec.iter().enumerate() {
            let x = 12.0 + i as f64 * 23.5;
            let f = field_of(i);
            svg.text((x + 11.0, 34.0), "lf-tiny lf-mid lf-muted", &i.to_string());
            let mut class = if named[f] {
                format!("lf-c{}", f % 6 + 1)
            } else {
                "lf-bit".to_owned()
            };
            if self.last == Some(f) {
                class.push_str(" lf-chosen");
            }
            svg.hit(
                &format!("cell:{i}"),
                &format!("Byte {i}, {byte:02X}h"),
                |s| {
                    s.rect((x, 40.0, 22.0, 26.0), 3.0, &class);
                    s.text(
                        (x + 11.0, 57.0),
                        "lf-small lf-mono lf-mid",
                        &format!("{byte:02X}"),
                    );
                },
            );
        }
        let mut y = 86.0;
        match self.last {
            Some(f) => {
                for line in wrap(&explain(rec, f), 66) {
                    svg.text((8.0, y), "lf-tiny", &line);
                    y += 13.0;
                }
            }
            None => {
                svg.text((8.0, y), "lf-tiny lf-muted", "No field named yet.");
                y += 13.0;
            }
        }
        y = y.max(130.0) + 6.0;
        svg.text(
            (8.0, y),
            "lf-small lf-bold",
            "ipmitool sel elist, part by part:",
        );
        y += 18.0;
        let labels = ["ID", "Date", "Time", "Sensor", "Event", "Direction", "Data"];
        for (k, (part, needs)) in elist_parts(rec).iter().enumerate() {
            let known = needs.iter().all(|&f| named[f]);
            svg.text((8.0, y), "lf-tiny lf-muted", labels[k.min(6)]);
            svg.text(
                (70.0, y),
                if known {
                    "lf-small lf-mono"
                } else {
                    "lf-small lf-mono lf-muted"
                },
                if known { part.trim_start() } else { "?" },
            );
            y += 18.0;
        }
        svg.text(
            (8.0, 322.0),
            "lf-small",
            &format!("Decoded: {} of 3 records", self.decoded()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick(
            "record",
            "Record",
            &["1 (ID 11h)", "2 (ID 12h)", "3 (ID 13h)"],
            self.record,
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("record") {
            self.record = i.min(2);
            self.last = None;
        }
        if let Some(i) = action.hit("cell:").and_then(|s| s.parse::<usize>().ok())
            && i < 16
        {
            let f = field_of(i);
            self.named[self.record][f] = true;
            self.last = Some(f);
        }
    }

    fn readout(&self) -> String {
        let rec = &RECORDS[self.record];
        let named = &self.named[self.record];
        let count = named.iter().filter(|n| **n).count();
        let mut text = format!("Record {}: {count} of 11 fields named.", self.record + 1);
        if let Some(f) = self.last {
            let _ = write!(text, " {}", explain(rec, f));
        }
        if named.iter().all(|n| *n) {
            let _ = write!(text, " Its elist line: {}.", elist_line(rec).trim_start());
        }
        let _ = write!(text, " {} of 3 records decoded.", self.decoded());
        text
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "decoded" => want.parse::<usize>().is_ok_and(|n| n == self.decoded()),
            _ => false,
        })
    }
}

// An IPMI session: bmc-rakp.

/// The six messages: goal name, name, payload type, from the console.
const MESSAGES: [(&str, &str, u8, bool); 6] = [
    ("open-req", "Open Session Request", 0x10, true),
    ("open-resp", "Open Session Response", 0x11, false),
    ("rakp1", "RAKP 1", 0x12, true),
    ("rakp2", "RAKP 2", 0x13, false),
    ("rakp3", "RAKP 3", 0x14, true),
    ("rakp4", "RAKP 4", 0x15, false),
];

/// One session, stepped.
#[derive(Clone, Debug)]
pub struct Rakp {
    /// Messages sent so far.
    step: usize,
    cipher0: bool,
    attacker: bool,
    marked: Option<usize>,
}

impl Rakp {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            step: 0,
            cipher0: !spec.flag("cipher0_off"),
            attacker: !spec.flag("attacker_off"),
            marked: None,
        }
    }

    /// The suite the console asks for.
    fn suite(&self) -> u8 {
        if self.attacker && self.cipher0 { 0 } else { 17 }
    }

    /// The messages the console's side ever sends in this setting.
    fn sent(&self) -> usize {
        if self.attacker && !self.cipher0 { 4 } else { 6 }
    }

    /// Whether the attacker leaves with an HMAC to guess against.
    fn leaks(&self) -> bool {
        self.attacker
    }

    /// Whether the attacker logs in without the password.
    fn opens(&self) -> bool {
        self.attacker && self.cipher0
    }

    /// What message `i` carries in this setting.
    fn carries(&self, i: usize) -> &'static str {
        let none = self.suite() == 0;
        match (i, none) {
            (0, true) => "console's session ID, role, suite 0's algorithms",
            (0, false) => "console's session ID, role, suite 17's algorithms",
            (1, _) => "BMC's session ID, the algorithms it accepts",
            (2, _) => "console's random Rm, the role, the user name",
            (3, true) => "BMC's random Rc, its GUID, and no HMAC",
            (3, false) => "Rc, GUID, HMAC keyed by the password",
            (4, true) => "no HMAC: any password passes",
            (4, false) => "HMAC keyed by the password: the proof",
            (_, true) => "no HMAC",
            (_, false) => "HMAC keyed by the session key",
        }
    }

    /// What the marked message gives an attacker.
    fn lesson(&self, i: usize) -> &'static str {
        match i {
            0 | 1 => "Session IDs and algorithms: nothing to guess against.",
            2 => "Sent by the console: the random number and the name go into RAKP 2's HMAC.",
            3 if self.suite() == 0 => {
                "With suite 0 it carries no HMAC; the attacker does not need one."
            }
            3 if self.attacker => {
                "The HMAC of everything in messages 1 and 2, keyed by the password: guess offline."
            }
            3 => {
                "The HMAC of everything in messages 1 and 2, keyed by the password: here only the admin receives it."
            }
            4 => {
                "The console's proof: an attacker would have to make it, and cannot without the password."
            }
            _ => "The BMC's proof, keyed by the session key: it comes only after RAKP 3.",
        }
    }

    fn outcome(&self) -> &'static str {
        if self.opens() {
            "The attacker asks for suite 0 and the session opens with any password. RAKP 2 would leak an HMAC offline too, with suite 17."
        } else if self.leaks() {
            "Suite 0 refused: no login without the password. But RAKP 2 brought the HMAC, and the attacker stops there to guess offline."
        } else {
            "The attacker cannot reach UDP 623: neither attack starts. The admin's session opens with suite 17."
        }
    }
}

impl Figure for Rakp {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            if self.attacker {
                "Attacker's console"
            } else {
                "Admin's console"
            },
        );
        svg.text((392.0, 16.0), "lf-small lf-bold lf-end", "BMC, UDP 623");
        for (i, &(_, name, payload, out)) in MESSAGES.iter().enumerate() {
            let y = 30.0 + i as f64 * 38.0;
            let shown = i < self.step;
            let never = i >= self.sent();
            let mut look = "lf-clear".to_owned();
            if self.marked == Some(i) {
                look = "lf-box lf-chosen".to_owned();
            }
            svg.hit(&format!("msg:{i}"), &format!("Mark {name}"), |s| {
                s.rect((4.0, y, 392.0, 34.0), 4.0, &look);
                let (a, b) = if out { (40.0, 360.0) } else { (360.0, 40.0) };
                let line = if !shown {
                    "lf-line lf-dash lf-thin"
                } else if i == 3 && self.leaks() {
                    "lf-bad-line"
                } else {
                    "lf-line"
                };
                s.arrow((a, y + 14.0), (b, y + 14.0), line);
                s.text(
                    (200.0, y + 10.0),
                    if shown {
                        "lf-small lf-mid lf-bold"
                    } else {
                        "lf-small lf-mid lf-muted"
                    },
                    &format!("{name} ({payload:02X}h)"),
                );
                let what = if shown {
                    self.carries(i)
                } else if never {
                    "never sent: the attacker stops after RAKP 2"
                } else {
                    "not sent yet"
                };
                s.text(
                    (200.0, y + 29.0),
                    if shown {
                        "lf-tiny lf-mid"
                    } else {
                        "lf-tiny lf-mid lf-muted"
                    },
                    what,
                );
            });
        }
        let mut y = 268.0;
        for line in wrap(self.outcome(), 64) {
            svg.text((8.0, y), "lf-tiny", &line);
            y += 13.0;
        }
        if let Some(i) = self.marked {
            for line in wrap(self.lesson(i), 64) {
                svg.text((8.0, y), "lf-tiny lf-accent", &line);
                y += 13.0;
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("next", "Next message", self.step < self.sent()),
            button("again", "Start again", self.step > 0),
            toggle("cipher0", "BMC accepts cipher suite 0", self.cipher0),
            toggle("attacker", "Attacker reaches UDP 623", self.attacker),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("next") => self.step = (self.step + 1).min(self.sent()),
            Some("again") => self.step = 0,
            Some("cipher0") => {
                self.cipher0 = !self.cipher0;
                self.step = 0;
            }
            Some("attacker") => {
                self.attacker = !self.attacker;
                self.step = 0;
            }
            _ => {}
        }
        if let Some(i) = action.hit("msg:").and_then(|s| s.parse::<usize>().ok())
            && i < MESSAGES.len()
        {
            self.marked = Some(i);
        }
    }

    fn readout(&self) -> String {
        let mut text = format!(
            "{} of {} messages sent; the BMC {} cipher suite 0; the attacker {} UDP 623. {}",
            self.step,
            self.sent(),
            if self.cipher0 { "accepts" } else { "refuses" },
            if self.attacker {
                "reaches"
            } else {
                "cannot reach"
            },
            self.outcome()
        );
        if let Some(i) = self.marked {
            let _ = write!(
                text,
                " Marked: {}, which carries {}. {}",
                MESSAGES[i].1,
                self.carries(i),
                self.lesson(i)
            );
        }
        text
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "marked" => self.marked.is_some_and(|i| MESSAGES[i].0 == want),
            "cipher0" => flag(want, self.cipher0),
            "attacker" => flag(want, self.attacker),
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

    /// The reset types the mock offers.
    const MOCK_RESETS: [&str; 5] = [
        "On",
        "ForceOff",
        "GracefulShutdown",
        "GracefulRestart",
        "ForceRestart",
    ];
    /// The Resource schema's `Health`, at 2026.2.
    const HEALTH: [&str; 3] = ["OK", "Warning", "Critical"];

    fn words(lesson: &Lesson) -> String {
        lesson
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
    fn the_lesson_has_its_shape() {
        let lesson = bmc();
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        let questions = lesson.questions().count();
        assert!(questions <= 10, "{questions} questions");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, learn_types::Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let mut texts = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {i}");
        }
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}') && !all.contains('\t'));
        assert!(all.ends_with("Next: the software inside the hardware."));
        assert!(all.starts_with("Lesson 5 ended: next, managing all this without walking to it."));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // GETs.
        assert_eq!(Walk::min_gets(Walk::index("fan4")), 6);
        assert_eq!(Walk::min_gets(Walk::index("psu3")), 6);
        assert_eq!(Walk::fans_read_gets(), 11);
        // The sensor question.
        let (m, b, bexp, rexp, raw) = ASK_SENSOR;
        assert_eq!(raw, 164);
        assert_eq!(tidy(linear(m, b, bexp, rexp, raw), 2), "24.2");
        assert_eq!(tidy(f64::from(m * i32::from(raw) + b) / 10.0, 2), "46.7");
        assert_eq!(m * i32::from(raw), 492);
        // The inlet's upper critical.
        let inlet = &SENSORS[0];
        assert_eq!(inlet.thresholds[1].raw, 84);
        assert_eq!(tidy(inlet.value(84), 2), "40");
        assert_eq!(tidy(inlet.value(83), 2), "39.5");
        assert_eq!(tidy(inlet.value(74), 2), "35");
        assert_eq!(tidy(inlet.value(94), 2), "45");
        assert_eq!(tidy(inlet.value(54), 2), "25");
        // The tempting 80 (no B) and 120 (B without its exponent).
        assert_eq!(tidy(linear(5, 0, 0, -1, 80), 2), "40");
        assert_eq!(tidy(linear(5, -200, 0, -1, 120), 2), "40");
        // The stamp.
        let t = u32::from_le_bytes(ASK_STAMP);
        assert_eq!(t, 1_786_113_000);
        assert_eq!(civil(t), (2026, 8, 7, 14, 30, 0));
        let be = u32::from_be_bytes(ASK_STAMP);
        assert_eq!(be, 3_907_745_130);
        assert_eq!(civil(be).0, 2093);
        assert_eq!((civil(be).1, civil(be).2), (10, 30));
        // The guesser.
        assert_eq!(36_u128.pow(8), 2_821_109_907_456);
        assert_eq!(tidy(guess_hours(36, 8), 2), "39.18");
        assert_eq!(tidy(guess_hours(36, 8) / 2.0, 1), "19.6");
        assert_eq!(tidy(guess_hours(26, 8), 1), "2.9");
        assert_eq!(tidy(guess_hours(62, 8) / 24.0, 0), "126");
        assert_eq!(36_u128.pow(8) / 20_000_000 / 60, 2350);
        // A date the record figure prints.
        assert_eq!(civil(1_796_893_200), (2026, 12, 10, 9, 0, 0));
    }

    #[test]
    fn the_tree_is_2026_2() {
        // Newest versions at Redfish-Publications tag 2026.2.
        let newest = [
            ("ServiceRoot", "v1_22_0"),
            ("ComputerSystem", "v1_29_0"),
            ("Chassis", "v1_29_0"),
            ("ThermalSubsystem", "v1_5_0"),
            ("Fan", "v1_6_0"),
            ("PowerSubsystem", "v1_2_0"),
            ("PowerSupply", "v1_8_0"),
            ("Manager", "v1_25_0"),
            ("SessionService", "v1_2_0"),
        ];
        for r in &TREE {
            let kind = r.kind.trim_start_matches('#');
            let parts: Vec<_> = kind.split('.').collect();
            if parts.len() == 2 {
                assert!(
                    parts[0].ends_with("Collection") && parts[0] == parts[1],
                    "{kind}"
                );
                let count = format!("\"Members@odata.count\": {}", r.links.len());
                assert!(r.props.contains(&count.as_str()), "{kind}");
            } else {
                assert_eq!(parts.len(), 3, "{kind}");
                assert_eq!(parts[0], parts[2]);
                assert!(
                    newest.contains(&(parts[0], parts[1])),
                    "{kind} is not 2026.2's newest"
                );
            }
            for h in [r.health, r.rollup] {
                assert!(h.is_empty() || HEALTH.contains(&h), "{h}");
            }
            // Every link goes down to a child, which names this as its parent.
            for &(label, j) in r.links {
                assert!(
                    TREE[TREE[j].parent].path == r.path || label.starts_with("Links."),
                    "{label}"
                );
            }
        }
        assert_eq!(HEALTH, ["OK", "Warning", "Critical"]);
        assert!(
            TREE.iter()
                .all(|r| !r.path.contains("/Thermal/") && !r.path.ends_with("/Power"))
        );
    }

    #[test]
    fn the_reset_types_are_the_schemas() {
        assert_eq!(RESET_TYPES.len(), 15);
        assert!(MOCK_RESETS.iter().all(|t| RESET_TYPES.contains(t)));
        let all = words(&bmc());
        let list = RESET_TYPES
            .iter()
            .map(|t| format!("`{t}`"))
            .collect::<Vec<_>>()
            .join(", ");
        assert!(all.contains(&format!("defines 15 reset types: {list}.")));
    }

    #[test]
    fn walking_to_the_fan() {
        let mut f = Walk::new(&fig("bmc-walk"));
        assert!(!f.reached("at=fan4&fewest=1") && !f.reached("at=psu3"));
        assert!(f.readout().contains("GET number 1"));
        // A detour through Systems and back, then the fan.
        f.act(&hit("go:1"));
        f.act(&hit("go:2"));
        f.act(&press("back"));
        f.act(&press("back"));
        assert_eq!((f.at, f.gets), (0, 5));
        for to in [3, 4, 5, 6, 10] {
            f.act(&hit(&format!("go:{to}")));
        }
        assert!(f.reached("at=fan4") && !f.reached("at=fan4&fewest=1"));
        assert!(f.draw().contains("Critical"));
        // Straight there.
        f.act(&press("root"));
        for to in [3, 4, 5, 6, 10] {
            f.act(&hit(&format!("go:{to}")));
        }
        assert_eq!(f.gets, 6);
        assert!(f.reached("at=fan4&fewest=1"));
        // A link that is not on the page does nothing.
        f.act(&hit("go:17"));
        assert!(f.reached("at=fan4"));
        // The supply.
        f.act(&press("root"));
        for to in [3, 4, 13, 14, 17] {
            f.act(&hit(&format!("go:{to}")));
        }
        assert!(f.reached("at=psu3"));
        assert!(f.readout().contains("LossOfInput") && f.readout().contains("Health Warning"));
        // Every resource draws, and fits.
        for i in 0..TREE.len() {
            let g = Walk { at: i, gets: 1 };
            assert!(!g.draw().is_empty());
            assert!(uri(i).chars().count() <= 62, "{}", uri(i));
        }
    }

    #[test]
    fn the_sensor_crosses_at_84() {
        // Over every byte of every sensor: the worst threshold passed and
        // the goal's "first" agree with the rule the caption states.
        for (s, r) in SENSORS.iter().enumerate() {
            for x in 0..=255_u8 {
                let f = Sdr { sensor: s, raw: x };
                let worst = r.worst(x);
                for t in r.thresholds {
                    let by_value = if t.upper {
                        r.value(x) >= r.value(t.raw)
                    } else {
                        r.value(x) <= r.value(t.raw)
                    };
                    assert_eq!(Record::passed(t, x), by_value);
                }
                assert_eq!(worst.is_some(), r.event(x).is_some());
                if f.first() != "none" {
                    assert_eq!(worst.map(|t| t.raw), Some(x));
                }
            }
        }
        let firsts: Vec<u8> = (0..=255_u8)
            .filter(|&x| Sdr { sensor: 0, raw: x }.reached("sensor=0&first=ucr"))
            .collect();
        assert_eq!(firsts, [84]);
        let f = Sdr::new(&fig("bmc-sdr"));
        assert_eq!(f.raw, 54);
        assert!(!f.reached("sensor=0&first=ucr"));
        assert!(f.readout().contains("No threshold passed"));
        assert_eq!(
            SENSORS[0].event(84).as_deref(),
            Some(
                "Temperature Inlet Temp | Upper Critical going high | Asserted | Reading 40 > Threshold 40 degrees C"
            )
        );
        assert_eq!(
            SENSORS[1].event(4).as_deref(),
            Some(
                "Fan Fan 4 | Lower Critical going low | Asserted | Reading 400 < Threshold 500 RPM"
            )
        );
        assert_eq!(
            SENSORS[2].event(221).as_deref(),
            Some(
                "Voltage 12V | Upper Critical going high | Asserted | Reading 13.26 > Threshold 13.20 Volts"
            )
        );
        let mut g = Sdr::new(&fig("bmc-sdr"));
        g.act(&set("raw", 84.0));
        assert!(g.draw().contains("data 59h 54h 54h"));
        g.act(&choose("sensor", 2));
        assert_eq!(g.raw, 200);
        assert_eq!(tidy(SENSORS[2].value(200), 2), "12");
    }

    #[test]
    fn the_records_decode_as_ipmitool_prints_them() {
        let lines: Vec<String> = RECORDS.iter().map(elist_line).collect();
        assert_eq!(
            lines[0],
            "  11 | 12/10/26 | 09:00:00 UTC | Temperature Inlet Temp | Upper Critical going high | Asserted | Reading 40 > Threshold 40 degrees C"
        );
        assert_eq!(
            lines[1],
            "  12 | 12/10/26 | 09:12:34 UTC | Memory | Correctable ECC | Asserted | CPU 1 DIMM 2"
        );
        assert_eq!(
            lines[2],
            "  13 | 12/10/26 | 09:20:05 UTC | Power Supply PSU3 Status | Power Supply AC lost | Asserted"
        );
        assert_eq!(stamp_of(&RECORDS[0]), 1_796_893_200);
        let read_straight =
            u32::from_be_bytes([RECORDS[0][3], RECORDS[0][4], RECORDS[0][5], RECORDS[0][6]]);
        assert_eq!(read_straight, 0x106A_1A6B);
        assert!(read_straight < 0x2000_0000, "Pre-Init");
        assert_eq!(civil(read_straight).0, 1978);
        // Every byte belongs to one field, and the fields tile the record.
        let mut next = 0;
        for &(_, a, b) in &FIELDS {
            assert_eq!(a, next);
            next = b;
        }
        assert_eq!(next, 16);
        // Decoding by pressing.
        let mut f = Sel::new(&fig("bmc-sel"));
        assert!(!f.reached("decoded=3"));
        for r in 0..3 {
            f.act(&choose("record", r));
            for (_, a, _) in FIELDS {
                f.act(&hit(&format!("cell:{a}")));
                assert!(!f.draw().is_empty());
            }
            assert!(f.readout().contains("Its elist line"));
        }
        assert!(f.reached("decoded=3"));
        f.act(&choose("record", 1));
        assert!(f.draw().contains("CPU 1 DIMM 2"));
        // Every field's words for every record.
        for rec in &RECORDS {
            for k in 0..11 {
                assert!(explain(rec, k).ends_with('.'));
            }
        }
        assert!(explain(&RECORDS[1], 10).contains("CPU 1 (low four bits), DIMM 2"));
        assert!(explain(&RECORDS[0], 2).contains("2026-12-10 09:00:00 UTC"));
    }

    #[test]
    fn only_rakp_2_with_cipher_0_off_meets_the_goal() {
        let goal = "marked=rakp2&cipher0=0&attacker=1";
        let mut met = 0;
        for cipher0 in [false, true] {
            for attacker in [false, true] {
                for marked in [None, Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)] {
                    let f = Rakp {
                        step: 6,
                        cipher0,
                        attacker,
                        marked,
                    };
                    if f.reached(goal) {
                        met += 1;
                        assert_eq!((cipher0, attacker, marked), (false, true, Some(3)));
                    }
                    // The readout's claims hold in every setting.
                    let r = f.readout();
                    assert_eq!(r.contains("offline"), f.leaks(), "{r}");
                    assert_eq!(r.contains("opens with any password"), f.opens(), "{r}");
                    assert!(!f.draw().is_empty());
                }
            }
        }
        assert_eq!(met, 1);
        let mut f = Rakp::new(&fig("bmc-rakp"));
        assert!(f.cipher0 && f.attacker && !f.reached(goal));
        f.act(&press("cipher0"));
        f.act(&hit("msg:3"));
        assert!(f.reached(goal));
        for _ in 0..9 {
            f.act(&press("next"));
        }
        assert_eq!(f.step, 4);
        assert!(f.draw().contains("never sent"));
    }
}
