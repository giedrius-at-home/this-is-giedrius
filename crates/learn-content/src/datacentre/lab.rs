//! The lab: your own machines: inventory, power, burn-in and a BMC on loopback.
//!
//! Its material is under `learn/labs/datacentre`: a small Redfish tree
//! (`tree.json`) and a read-only server for it (`rfserve.py`), a walker
//! that lists every resource not OK (`rfwalk.py`), three SEL records
//! (`sel.bin`) and their decoder (`sel.py`), a temperature watcher that can
//! stop a load (`temps.py`), a bounded GPU load (`gpuload.py`) and a
//! checklist for opening a laptop. Part one was run on the course's 2-core
//! ARM server as an ordinary user; part two on the learner's laptops on 10
//! December 2026 (Run 34 of the laptop runs, and earlier runs cited by
//! number). What could not be run is marked so. The tests rebuild the SEL
//! bytes, count the tree's resources that are not OK, and compute every
//! answer.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new(
        "datacentre",
        "lab",
        "Your own machines: inventory, power, burn-in and a BMC on loopback",
        90,
    )
    .lab()
    .summary("Ask a virtual machine what it is made of and what it hides, read every PCIe link from sysfs, walk a Redfish service on loopback to a failed fan, decode SEL records by hand, then on your own laptops take an inventory, read their power, run a short burn-in inside limits you set, read their firmware, talk to a simulated BMC over Redfish and IPMI, and, if you choose, open one with its maker's manual.")
    .text(
        r#"*Working safely in a hall* ended: "Next: the lab, on your own machines." Here it is: the course on machines you can touch, in two parts. It is practice, not a qualification: nothing in it makes you fit to work on live equipment in a hall (*Working safely in a hall*).

**Part one** needs one Linux machine and no root: your server. It asks a virtual machine what it is made of, reads PCIe links from sysfs, asks the firmware about itself, walks a small Redfish service on loopback, and decodes SEL records by hand. Every output quoted in part one came from the course's server, a 2-core ARM virtual machine (aarch64, kernel 7.0, Python 3.14.4) at a cloud provider whose name is shown as `(cloud)`. Nothing in part one needs sudo, installs anything or loads a kernel module.

**Part two** needs your Linux laptops and root on them. It was run on laptopone, laptoptwo and laptopthree on 10 December 2026, as Run 34 of the laptop runs (earlier runs are cited by their number), and the output is quoted with the laptop's name. Serials, UUIDs, MAC addresses and the like were replaced by `(removed)` on the laptop before the output left it: do the same before you paste yours anywhere. What was not run says **not run** and why. Every load in part two is short, bounded by `timeout`, and watched against a limit you set first."#,
    )
    .multi(
        "vmhide",
        "Before you run the first task: as an ordinary user on a Linux machine, which of these reads will be refused?",
        &[
            "`/sys/class/dmi/id/product_serial`",
            "`/sys/class/dmi/id/product_uuid`",
            "`/sys/class/dmi/id/product_name`",
            "`/sys/class/dmi/id/bios_version`",
            "`/sys/firmware/dmi/tables/DMI`, the raw SMBIOS table",
        ],
        &[0, 1, 4],
        "The serial, the UUID and the raw table. The kernel exports each SMBIOS field as its own file and makes the ones that identify one machine (the serials and the UUID) readable by root only (asset tags stay readable); the model name and the firmware version are for everyone. The raw table is root's for the same reason: it holds every field, the serials and the UUID among them, so reading it would get round the per-field rule.\n\nThe tempting slip is to think a virtual machine has nothing to hide. It may well have a serial and a UUID, set by the hypervisor, and the kernel guards the files the same way; what a VM hides is the host, which none of these files describe.",
    )
    .task(
        r##"**Get the lab, and let the virtual machine describe itself.** From the root of the repository, on your server:

```bash
cp -r learn/labs/datacentre ~/datacentre-lab
```

```bash
cd ~/datacentre-lab
```

Read `README.md` first, then each program before you run it. Now the processor and its memory node:

```bash
lscpu
```

On the course's server (cut at `...`):

```
Architecture:                            aarch64
CPU op-mode(s):                          32-bit, 64-bit
Byte Order:                              Little Endian
CPU(s):                                  2
On-line CPU(s) list:                     0,1
Vendor ID:                               ARM
Model name:                              Neoverse-N1
...
Thread(s) per core:                      1
Core(s) per socket:                      2
Socket(s):                               1
...
NUMA node(s):                            1
NUMA node0 CPU(s):                       0,1
...
```

```bash
cat /sys/devices/system/node/node0/cpulist
```

`0-1`: one node, both CPUs in it. Now the firmware's description of the machine, one line of each file:

```bash
cd /sys/class/dmi/id && head -n 1 sys_vendor product_name product_version bios_vendor bios_version bios_date chassis_type product_serial product_uuid chassis_serial; cd ~/datacentre-lab
```

```
==> sys_vendor <==
QEMU

==> product_name <==
KVM Virtual Machine

==> product_version <==
virt-7.2

==> bios_vendor <==
(cloud)

==> bios_version <==
20260902

==> bios_date <==
Sep-02-2026

==> chassis_type <==
1
head: cannot open 'product_serial' for reading: Permission denied
head: cannot open 'product_uuid' for reading: Permission denied
head: cannot open 'chassis_serial' for reading: Permission denied
```

QEMU and KVM, a machine type `virt-7.2`, the cloud's own firmware, and chassis type 1, which SMBIOS calls "Other". The three refusals are the identifying fields. The raw table:

```bash
ls -l /sys/firmware/dmi/tables
```

```
total 0
-r-------- 1 root root 369 Dec  9 17:47 DMI
-r-------- 1 root root  24 Dec  9 17:47 smbios_entry_point
```

369 bytes of SMBIOS for the whole machine, readable by root alone: it holds the serials too, so it cannot be more open than they are. (`sudo dmidecode` reads it; on a laptop in part two you will.) Now the PCIe tree and one device in detail:

```bash
lspci -t
```

```
-[0000:00]-+-00.0
           +-01.0
           +-02.0
           +-03.0-[01]--
           +-03.1-[02]--
...
           +-05.6-[17]--
           +-05.7-[18]----00.0
           \-06.0
```

```bash
lspci -vv -s 00:01.0
```

```
00:01.0 Display controller: Red Hat, Inc. Virtio 1.0 GPU (rev 01)
	Subsystem: (cloud) Device 1100
...
	Capabilities: <access denied>
	Kernel driver in use: virtio-pci
	Kernel modules: virtio_pci
```

Twenty-four root ports (`03.0` to `05.7`), all empty but the last, and virtio devices: a paravirtual GPU, not a card. `lspci -vv` as a user stops at `Capabilities: <access denied>`: the capability list (link speeds, AER) is in the device's configuration space past its first 64 bytes, which the kernel gives to root only. The disks:

```bash
lsblk -e 7
```

```
NAME    MAJ:MIN RM  SIZE RO TYPE MOUNTPOINTS
sda       8:0    0   50G  0 disk
|-sda1    8:1    0   49G  0 part /
|-sda13   8:13   0  923M  0 part /boot
`-sda15   8:15   0   99M  0 part /boot/efi
```

(`-e 7` leaves out loop devices.) One 50 GB block volume: what lies under it (drives, RAID, a network) the guest cannot see. On your own server the names and numbers will differ; the refusals will not."##,
    )
    .multi(
        "misseat",
        "The next task prints, for every PCIe device, the speed and width its link trained at (`current_link_*`), the most it can do (`max_link_*`) and its count of corrected AER errors. Predict: which of these could a card show that is not fully seated in its slot?",
        &[
            "A current width below the max of both the card and its port",
            "A current speed below the max of both ends",
            "A corrected-error count that grows while the card works",
            "A max width below the card's datasheet",
            "A port whose max width falls to match the card",
        ],
        &[0, 1, 2],
        "The first three. A link trains to what both ends and the contacts between them carry: lanes that do not make contact are left out, a marginal connection may only hold a lower speed, and one that holds but is poor shows as corrected errors (*Reading hardware errors*: a link trained below its capability is a card not fully seated, a damaged riser or cable, or a slot wired narrower than the card).\n\nThe tempting slip is the max fields. `max_link_speed` and `max_link_width` are read from each device's link capabilities register, what the silicon can do; seating does not change them. Only the current fields and the counters move.",
    )
    .task(
        r##"**Every PCIe link from sysfs, and the firmware's own view.** One line per device: the speed and width now, the maximum, and the total of corrected AER errors (a `-` where the device has no AER counters):

```bash
for d in /sys/bus/pci/devices/*; do [ -r $d/current_link_speed ] || continue; echo "${d##*/} now $(cat $d/current_link_speed) x$(cat $d/current_link_width), max $(cat $d/max_link_speed) x$(cat $d/max_link_width), AER corrected $(awk '/TOTAL/ {print $2}' $d/aer_dev_correctable 2>/dev/null || echo -)"; done
```

On the course's server (cut at `...`):

```
0000:00:02.0 now Unknown x0, max Unknown x255, AER corrected -
0000:00:03.0 now 16.0 GT/s PCIe x32, max 16.0 GT/s PCIe x32, AER corrected 0
0000:00:03.1 now 16.0 GT/s PCIe x32, max 16.0 GT/s PCIe x32, AER corrected 0
...
0000:00:05.6 now 16.0 GT/s PCIe x32, max 16.0 GT/s PCIe x32, AER corrected 0
0000:00:05.7 now 2.5 GT/s PCIe x1, max 16.0 GT/s PCIe x32, AER corrected 0
0000:18:00.0 now 2.5 GT/s PCIe x1, max 2.5 GT/s PCIe x1, AER corrected -
```

Read it as the previous question did. The empty virtual root ports claim 16 GT/s x32: emulated links carry no lanes, and these are numbers QEMU reports, not anything measured. `05.7` is the port with a device behind it, and it trained at 2.5 GT/s x1 because the device behind it, `18:00.0`, can do no more. That is the rule for every link: it trains to the lower of both ends, so a port below its max is a fault only when the device could do more. `00:02.0`, QEMU's USB controller, is a PCIe device with no link of its own on the root bus: the kernel shows the link files for every PCIe device (`pcie_dev_attrs_are_visible()` in `drivers/pci/pci-sysfs.c`) and prints `Unknown` (and x255, its "width unknown") when there is no link to report. The devices the loop skipped (`00:00.0`, `00:01.0`, `00:06.0`) have no PCIe capability and so no link files. Devices with `-` have no AER capability to count with.

The firmware's own list of what it could update, through fwupd (read only; `refresh` and `update` are not part of this lab on the server: `refresh` downloads, `update` flashes):

```bash
fwupdmgr get-devices
```

On the course's server, fwupd 2.1.6 (identifiers replaced by `(removed)`; cut at `...`):

```
...
QEMU KVM Virtual Machine
│
├─Unknown Device:
│     Device ID:          (removed)
│     Vendor:             PNP:RHT
│     GUID:               (removed) ← DRM\VEN_RHT&DEV_1234
│
└─BlockVolume:
      Device ID:          (removed)
      Summary:            SCSI device
      Current version:    1.0
      Vendor:             (CLOUD) (SCSI:(CLOUD))
      GUIDs:              (removed) ← SCSI\VEN_(CLOUD)&DEV_BlockVolume
...
```

Nothing a guest may flash: the VM's firmware belongs to the cloud. If `fwupdmgr` is not installed, this prints `command not found`; leave it at that here. And Secure Boot:

```bash
mokutil --sb-state
```

```
This system doesn't support Secure Boot
```

It exits with status 255. On a laptop with UEFI it prints `SecureBoot enabled` or `SecureBoot disabled` (laptopone, Run 27: `SecureBoot disabled`)."##,
    )
    .number(
        "notok",
        "Predict before you walk it. The lab's Redfish tree is node 7 of *Remote management: BMC, IPMI, Redfish*: one system and one chassis; under the chassis a thermal subsystem with six fans and a power subsystem with four supplies; one fan has failed (`Health` Critical) and one supply has lost its input (`Health` Warning). Each parent's `Status` has `Health` for itself and `HealthRollup` for itself and everything under it; the system's `Status` has no rollup and none of the parts is under it. How many resources will `rfwalk.py` list as not OK, counting a resource whose `Health` or `HealthRollup` is anything but OK?",
        5.0,
        "resources",
        "5: Fan4 and PSU3 themselves, then the rollups above them: the thermal subsystem (Critical, from Fan4), the power subsystem (Warning, from PSU3), and the chassis (Critical, the worst below it). Each of the three parents keeps `Health` OK, because the subsystem itself works; only its rollup says something below does not. The system stays OK: the fans and supplies hang under the chassis, not under it.\n\nThe tempting answers are 2, reading only `Health` and missing the rollups that point the way down, and 6, counting the system, which a real BMC might roll up through its links but this tree does not.",
    )
    .task(
        r##"**A Redfish service on loopback.** `rfserve.py` serves `tree.json` on 127.0.0.1 only, read only, on a port the kernel picks. Start it in the background and keep its process ID:

```bash
python3 -I rfserve.py 0 &
```

```bash
RF=$!
```

```
serving 29 resources on http://127.0.0.1:34157/redfish/v1/
```

Your port will differ; put yours in a variable:

```bash
PORT=34157
```

The service root, which a client may read without a password:

```bash
curl -s http://127.0.0.1:$PORT/redfish/v1/ | python3 -m json.tool
```

```
{
    "@odata.id": "/redfish/v1/",
    "@odata.type": "#ServiceRoot.v1_22_0.ServiceRoot",
    "Id": "RootService",
    "Name": "Root Service",
    "RedfishVersion": "1.25.0",
    "Systems": {
        "@odata.id": "/redfish/v1/Systems"
...
```

Every link is an `@odata.id`. Anything past the root wants a user:

```bash
curl -s -i http://127.0.0.1:$PORT/redfish/v1/Chassis/node07
```

```
HTTP/1.1 401 Unauthorized
...
WWW-Authenticate: Basic realm="rfserve"

{
  "error": {
    "code": "Base.1.24.0.NoValidSession",
...
```

The lab's user is `learner` with the password `not-a-real-password` (made up for this lab; a real BMC's password never goes on a command line where other users can read it in the process list). Follow the links by hand, reading `Status` at each step and predicting where to go next:

```bash
curl -s -u learner:not-a-real-password http://127.0.0.1:$PORT/redfish/v1/Chassis/node07
```

```
{
  "@odata.id": "/redfish/v1/Chassis/node07",
  "@odata.type": "#Chassis.v1_29_0.Chassis",
  "Id": "node07",
  "Name": "node07 chassis",
  "ChassisType": "RackMount",
  "Status": {
    "State": "Enabled",
    "Health": "OK",
    "HealthRollup": "Critical"
  },
  "ThermalSubsystem": {
    "@odata.id": "/redfish/v1/Chassis/node07/ThermalSubsystem"
  },
  "PowerSubsystem": {
    "@odata.id": "/redfish/v1/Chassis/node07/PowerSubsystem"
  }
}
```

The rollup is Critical, the chassis itself OK: go down. `ThermalSubsystem` says the same, and its `Fans` collection lists `Fan1` to `Fan6`. Before you read them, which one do you expect? Then:

```bash
curl -s -u learner:not-a-real-password http://127.0.0.1:$PORT/redfish/v1/Chassis/node07/ThermalSubsystem/Fans/Fan4
```

```
{
  "@odata.id": "/redfish/v1/Chassis/node07/ThermalSubsystem/Fans/Fan4",
  "@odata.type": "#Fan.v1_6_0.Fan",
  "Id": "Fan4",
  "Name": "Fan 4",
  "Status": {
    "State": "Enabled",
    "Health": "Critical"
  },
  "SpeedPercent": {
    "Reading": 0
  }
}
```

Do the same down `PowerSubsystem` to `PowerSupplies/PSU3`: `Health` Warning and `"LineInputStatus": "LossOfInput"`. Now let a program follow every link, each once, without a user first:

```bash
python3 -I rfwalk.py http://127.0.0.1:$PORT
```

```
no Status other than OK in the 1 resource read
error: 401 /redfish/v1/Systems
error: 401 /redfish/v1/Chassis
error: 401 /redfish/v1/Managers
error: 401 /redfish/v1/SessionService
error: 401 /redfish/v1/SessionService/Sessions
6 GETs, 1 resource read, 5 errors
```

It exits with status 1. With the user:

```bash
python3 -I rfwalk.py http://127.0.0.1:$PORT --user learner:not-a-real-password
```

```
not OK:
  /redfish/v1/Chassis/node07
      Chassis.v1_29_0.Chassis: Health OK, HealthRollup Critical
  /redfish/v1/Chassis/node07/ThermalSubsystem
      ThermalSubsystem.v1_5_0.ThermalSubsystem: Health OK, HealthRollup Critical
  /redfish/v1/Chassis/node07/PowerSubsystem
      PowerSubsystem.v1_2_0.PowerSubsystem: Health OK, HealthRollup Warning
  /redfish/v1/Chassis/node07/ThermalSubsystem/Fans/Fan4
      Fan.v1_6_0.Fan: Health Critical
  /redfish/v1/Chassis/node07/PowerSubsystem/PowerSupplies/PSU3
      PowerSupply.v1_8_0.PowerSupply: Health Warning
log entries not OK:
  /redfish/v1/Managers/bmc/LogServices/SEL/Entries/17
      Critical 2026-12-10T09:00:00Z Inlet Temp: Upper Critical going high, reading 40 degrees C, threshold 40 degrees C
  /redfish/v1/Managers/bmc/LogServices/SEL/Entries/18
      Warning 2026-12-10T09:12:34Z Memory: Correctable ECC, CPU 1 DIMM 2 (the vendor's encoding)
  /redfish/v1/Managers/bmc/LogServices/SEL/Entries/19
      Warning 2026-12-10T09:20:05Z PSU3 Status: Power Supply AC lost
29 GETs, 29 resources read, 0 errors
```

Twenty-nine resources in 29 GETs: one request per resource, the cost a monitoring loop pays every round. The three log entries are the BMC's SEL as Redfish shows it; the next task reads the same records as bytes. Stop the server by the ID you kept:

```bash
kill $RF
```"##,
    )
    .number(
        "selgap",
        "Two SEL records' timestamps, as `xxd` shows them in bytes 3 to 6: the first `10 6a 1a 6b`, the third `c5 6e 1a 6b`. How many seconds apart were they logged?",
        1205.0,
        "s",
        "1205. A SEL timestamp is four bytes little-endian: the first is 6B1A6A10h and the third 6B1A6EC5h. Their difference is 6EC5h − 6A10h = 4B5h = 1205 s, 20 minutes 5 seconds: 09:00:00 and 09:20:05.\n\nThe tempting slip is reading the bytes in the order they are stored, 106A1A6Bh and C56E1A6Bh: their difference is some 3 thousand million seconds, nearly a century, the sign that the byte order is wrong.",
    )
    .hint("Reverse the four bytes of each, then subtract.")
    .task(
        r##"**The SEL, byte by byte.** `sel.bin` holds the three records of *Remote management*'s `bmc-sel` figure, 16 bytes each:

```bash
xxd sel.bin
```

```
00000000: 1100 0210 6a1a 6b20 0004 0130 0159 5454  ....j.k ...0.YTT
00000010: 1200 0202 6d1a 6b20 0004 0c00 6f20 ff21  ....m.k ....o .!
00000020: 1300 02c5 6e1a 6b20 0004 0853 6f03 ffff  ....n.k ...So...
```

Decode the first line on paper before you run anything: bytes 0 and 1 the record ID (little-endian: 0011h, 17); byte 2 the record type (02h, standard); bytes 3 to 6 the timestamp (little-endian); 7 and 8 the generator (0020h, the BMC); 9 the event message revision; 10 the sensor type (01h, temperature); 11 the sensor number; 12 the event direction and type (01h: asserted, threshold); 13 to 15 the event data (59h: offset 9, upper critical going high; then the reading and the threshold, raw). Then check yourself:

```bash
python3 -I sel.py sel.bin
```

The first record (the other two follow in the same form):

```
sel.bin: 48 bytes, 3 records of 16
record 1, bytes 0 to 15:
  record id      0011h (17)
  record type    02h  standard, with a timestamp
  timestamp      6B1A6A10h = 1796893200 s = 2026-12-10 09:00:00 UTC
  generator id   0020h
  evm revision   04h
  sensor type    01h  Temperature
  sensor number  30h  Inlet Temp (the model's SDR)
  event dir/type 01h  asserted, threshold
  event data     59h 54h 54h  (offset 9)
  elist:
      11 | 12/10/26 | 09:00:00 UTC | Temperature Inlet Temp | Upper Critical going high | Asserted | Reading 40 > Threshold 40 degrees C
...
```

And the lines alone, as `ipmitool sel elist` prints them in the C locale with the time zone UTC (ipmitool's dates follow the machine's locale and zone, so a real BMC's may look different):

```bash
python3 -I sel.py sel.bin --elist
```

```
  11 | 12/10/26 | 09:00:00 UTC | Temperature Inlet Temp | Upper Critical going high | Asserted | Reading 40 > Threshold 40 degrees C
  12 | 12/10/26 | 09:12:34 UTC | Memory | Correctable ECC | Asserted | CPU 1 DIMM 2
  13 | 12/10/26 | 09:20:05 UTC | Power Supply PSU3 Status | Power Supply AC lost | Asserted
```

The record IDs print in hex (11h is 17). The reading's 40 degrees comes from the raw 54h through the model's sensor record, `(5 × 84 − 200 × 10⁻¹) × 10⁻¹`; without that record a decoder can only print the raw bytes, which you will see on a simulated BMC in part two."##,
    )
    .text(
        r#"**Part two: your laptops.** Your run is the test of this lab. Each laptop reports differently: one names its memory slots `P0 CHANNEL A`, another `ChannelA-DIMM0`; one has no `lspci`; one GPU reports its power and another `[N/A]`. Note as you go what differs on yours, and why.

Three things a server has that these laptops do not, checked on all three: no BMC (Run 28: no `/dev/ipmi*`, no IPMI class, nothing in SMBIOS type 38), one power supply (an adapter and a battery, not two supplies that can each carry the load), and no ECC (Run 29: `Error Correction Type: None` from `sudo dmidecode -t 16` on all three, and `/sys/devices/system/edac/mc` holding only `power`, `subsystem` and `uevent`, no memory controller). That is what these two Acers and this ThinkPad said. Check yours with the same two reads before you assume either way.

Rules for every load in part two: on AC power, on a hard surface with the vents clear, one load at a time, temperatures watched, a limit chosen before you start and below what your machine reports as its own, and the load stopped at once past it. No load at all on a laptop whose fan does not report or does not turn: laptopthree's fan read `0 RPM` at idle in `sensors` (Run 34), which may be a fan the firmware stops while the machine is cool; the lab did not load it to find out, and ran read-only commands only there. The packages part two uses are in the README, with what three of them change at boot (`openipmi` loads the IPMI drivers at every start, `fwupd` downloads the firmware catalogue as soon as it is installed and then about hourly, and adds a module): read it before you install anything, and note what you already have so that you can remove only what you added. The lab's run unpacked them into its own folder instead, and installed nothing. Do not run `sensors-detect` for this lab: its manual says it scans buses and chips for sensors and that two of its steps "can cause trouble on some systems"; `sensors` reads what the kernel already loaded."#,
    )
    .choice(
        "trained",
        "laptopone's GPU reports, through `sudo lspci -vv`, `LnkCap: Port #0, Speed 8GT/s, Width x16` and `LnkSta: Speed 8GT/s, Width x8 (downgraded)`. Its root port, `00:01.1`, reports a maximum of 8.0 GT/s x8 in sysfs. What should you do?",
        &[
            "Nothing: the link trained to the lower of its two ends, and the port has 8 lanes",
            "Reseat the GPU: half its lanes are not making contact",
            "Nothing yet: the GPU is idle, and its width will rise to x16 under load",
            "Update the GPU's firmware, which caps the link at x8",
        ],
        0,
        "Nothing. A link trains to what both ends support, and this port is wired for 8 lanes: the GPU's x16 can never be used in this laptop. lspci's `(downgraded)` compares the status with the device's own capability only, not with its port. At 8 GT/s with 128b/130b coding, 8 lanes carry about 63 Gb/s each way (8 × 8 × 128 / 130).\n\nThe tempting slip is the idle GPU: that is what laptoptwo's MX150 does with its speed (`LnkSta: Speed 2.5GT/s (downgraded)` at idle in power state P8, Run 11), which a GPU lowers to save power and raises under load. A width that matches the port is the design, not a power state. Reseating is for a link below what both ends can do.",
    )
    .task(
        r##"**Inventory.** First, before you install anything for part two, note which of its packages each laptop already has, so that at the end you remove only what you added (the README lists them and what three of them change at boot):

```bash
dpkg -l lm-sensors lshw usbutils pciutils smartmontools nvme-cli stress-ng memtester fio ipmitool openipmi python3-venv linux-tools-common linux-tools-$(uname -r) fwupd 2>/dev/null | grep ^ii
```

Then, on each laptop, as root, what it is made of. The firmware's tables (types 0, 1, 4 and 17: firmware, system, processor, memory devices):

```bash
sudo dmidecode -t 0,1,4,17
```

laptopone, Run 34 (cut at `...`):

```
BIOS Information
	Vendor: Insyde Corp.
	Version: V1.08
	Release Date: 09/15/2021
...
System Information
	Manufacturer: Acer
	Product Name: Aspire A715-42G
...
	Serial Number: (removed)
	UUID: (removed)
...
Processor Information
	Socket Designation: FP6
...
	Version: AMD Ryzen 7 5700U with Radeon Graphics
...
	Core Count: 8
	Core Enabled: 8
	Thread Count: 16
...
Memory Device
...
	Size: 8 GB
	Form Factor: SODIMM
	Locator: DIMM 0
	Bank Locator: P0 CHANNEL A
	Type: DDR4
	Speed: 3200 MT/s
...
```

Write down each memory device's `Locator` and `Bank Locator`: if you open the laptop, they are how you find its slots. `Form Factor: SODIMM` does not prove a removable module: whether memory is soldered, the maker's manual says. The rest of the hardware in one list, the USB devices, and the sensors:

```bash
sudo lshw -short
```

```bash
lsusb
```

```bash
sensors
```

laptopone's `sensors` (Run 34, cut at `...`):

```
...
nvme-pci-0200
Adapter: PCI adapter
Composite:    +37.9 C  (low  =  -0.1 C, high = +76.8 C)
                       (crit = +79.8 C)

amdgpu-pci-0500
...
edge:         +38.0 C
PPT:           9.00 W
...
k10temp-pci-00c3
Adapter: PCI adapter
Tctl:         +53.1 C
...
```

The NVMe drive states its own high and critical temperatures; `k10temp` states none, and neither does the Nvidia GPU here (it is behind its own driver: `nvidia-smi -q` lists its slowdown and shutdown temperatures, 97 C and 100 C on laptopone in Run 11). Now each PCIe link that matters, capability against status (laptopthree has no `lspci`: read `/sys/bus/pci/devices/*/current_link_*` and `max_link_*` as in part one instead):

```bash
sudo lspci -vv | grep -E '^[0-9a-f]|LnkCap:|LnkSta:'
```

The GPU and the drive in health terms:

```bash
nvidia-smi -q
```

```bash
sudo nvme smart-log /dev/nvme0
```

```bash
sudo smartctl -a /dev/nvme0
```

laptopone's `nvme smart-log` (Run 34, cut at `...`):

```
critical_warning			: 0
temperature				: 31 °C (304 K, 87 °F)
available_spare				: 100%
available_spare_threshold		: 10%
percentage_used				: 7%
Data Units Read				: 115438788 (59.10 TB)
Data Units Written			: 33481415 (17.14 TB)
media_errors				: 0
num_err_log_entries			: 0
```

A SATA drive has no `nvme` view: laptoptwo's Micron SSD is `sudo smartctl -a /dev/sda`, with attributes its maker names (Run 29). Make a table, one row per laptop. The lab's three:

| | cores / threads | memory | GPU link, trained of capable | drive: spare, used |
| --- | --- | --- | --- | --- |
| laptopone | 8 / 16 | 2 × 8 GB SODIMM, `P0 CHANNEL A`, `P0 CHANNEL B` | 8 GT/s x8 of x16 (port x8) | NVMe 100%, 7% |
| laptoptwo | 4 / 8 | 2 × 4 GB SODIMM, `ChannelA-DIMM0`, `ChannelB-DIMM0`, 2667 MT/s modules at 2400 | MX150: x4 of x4, 2.5 GT/s idle | SATA SSD, attribute 202 at 093 (Run 29) |
| laptopthree | 4 / 8 | 2 × 16 GB SODIMM, `ChannelA-DIMM0`, `ChannelB-DIMM0`, 3200 MT/s modules at 2667 | no GPU | NVMe 100%, 3% (Run 29) |

Sources: Run 34 for `dmidecode`, `lshw`, `lsusb` and `sensors`; Run 11 and Run 29 for the links, `nvidia-smi -q`, `smartctl` and `nvme`. Your table is the baseline the rest of part two compares against."##,
    )
    .multi(
        "wall",
        "A plug-in meter at the wall reads a laptop under a CPU and GPU load. RAPL's package power and `nvidia-smi`'s `power.draw`, added, come to less. Which of these are reasons?",
        &[
            "RAPL's package domain does not include the display, the drive, the Wi-Fi card, the fans or the memory modules",
            "The adapter loses some power turning mains into the laptop's DC, and the voltage regulators inside lose more",
            "A battery that is charging takes power the components do not",
            "RAPL counts energy, not power, so its watts are always low",
        ],
        &[0, 1, 2],
        "The first three. The wall sees everything behind the plug: every component, the regulators that feed them and the adapter's own losses, plus whatever goes into the battery. RAPL's package domain measures (or models) the processor package alone, and `power.draw` the GPU board alone, so their sum is a floor, not a total (*Power*).\n\nThe tempting slip is the fourth: RAPL does count energy, in microjoules, but energy over a measured time is a power, which is what turbostat prints. That is why it is not low; the gap is what it never measured.",
    )
    .task(
        r##"**Power: the package, the GPU, and the wall.** A plug-in energy meter between the wall and the adapter is the only reading of the whole laptop. If you have one, read it at idle, under the CPU load and under the GPU load of the next task. **Not run** in this lab: none of the three laptops had a meter.

RAPL, the processor's own energy counter, through turbostat. `--no-msr` tells turbostat not to read the processor's model-specific registers itself, but it still loads the `msr` module: its `check_msr_driver()` runs `modprobe msr` whatever `--no-msr` says (`tools/power/x86/turbostat/turbostat.c`, kernel 7.0), and on laptopone `lsmod` showed `msr` after, not before. So check first, and note the answer:

```bash
lsmod | grep -c '^msr '
```

```bash
sudo turbostat --quiet --no-msr --show PkgWatt,Busy%,Bzy_MHz --interval 5 --num_iterations 1
```

laptopone at idle, Run 34 (the first line is the whole package, then one line per CPU; cut at `...`):

```
Busy%	Bzy_MHz	PkgWatt
0.49	2207	1.39
0.92	2281	1.39
0.15	2211
...
```

The burn-in runs turbostat once more; unloading `msr` comes after that. Without turbostat, RAPL's counter can be read twice and divided by the time between (the file is root's: `-r--------`, Run 18):

```bash
sudo cat /sys/class/powercap/intel-rapl:0/energy_uj
```

The name says Intel, but the AMD laptop has the same files: Run 18 found domains `package-0` and `core` on laptopone (Ryzen 7 5700U), and on the Intel laptops `uncore`, `dram` and `psys` as well. At idle, laptopone's package drew 1.47 W, and 32.90 W during a 10-second load on every CPU (Run 18). The GPU's own reading:

```bash
nvidia-smi --query-gpu=power.draw --format=csv
```

laptopone's RTX 3050 Ti read 16.06 W just after `nvidia-smi` woke it (Run 18); laptoptwo's MX150 prints `[N/A]`: it does not measure its own power. So on laptoptwo the GPU's share is unknown, and only the wall would tell the whole."##,
    )
    .number(
        "workers",
        "stress-ng's manual says, of the number of workers: \"specifying a zero value will select the number of processors available as defined by sysconf(_SC_NPROCESSORS_CONF)\". On a laptop with 8 cores and 2 hardware threads per core, all online, how many CPU workers does `stress-ng --cpu 0` start?",
        16.0,
        "workers",
        "16. `_SC_NPROCESSORS_CONF` counts the processors the kernel configured, and to the kernel each hardware thread is a processor: 8 cores × 2 threads. laptopone's run said so: `dispatching hogs: 16 cpu`.\n\nThe tempting answer is 8, the cores: `dmidecode`'s Core Count and `lscpu`'s Core(s) per socket both print the cores, but the kernel schedules threads, and stress-ng counts what the kernel counts.",
    )
    .task(
        r##"**A burn-in, inside limits you set.** Short and bounded: two minutes of CPU, one pass over 256 MB of memory, one gigabyte written to a file, one minute of GPU. A real burn-in runs for hours with the vendor's tools; this one shows the method. On AC power, on a hard surface. First the limits. Every sensor has its own: the drive's are lower than the processor's (laptopone's NVMe: `high` 76.8 C, `crit` 79.8 C). `temps.py` gives each sensor its `crit` minus 5 C, or its `high` if lower, and prints them at the start; check that list before the load begins. A sensor that states no limit gets none unless you give one: the processor's limit is its maker's stated maximum for your processor (look yours up), and below any `high` or `crit` that `sensors` prints for it. laptopone's `k10temp` printed none, and the lab chose 95 C there without a maker's figure. Health before:

```bash
sudo nvme smart-log /dev/nvme0
```

```bash
ls /sys/devices/system/edac/mc
```

```bash
sudo dmesg | grep -c -i -E 'mce|machine check|hardware error|edac.*(CE|UE)|aer.*error'
```

laptopone printed `1` for the last, and the same after the burn-in. The CPU, in the background under `timeout`, then the watcher at once, which stops the load (`$!`, the `timeout` process, which passes the signal on) if any sensor reaches its limit. Not as root: stress-ng's manual warns that as root it "will adjust out of memory settings on Linux systems to make the stressors unkillable in low memory situations":

```bash
timeout 130 stress-ng --cpu 0 --timeout 120s --metrics-brief &
```

```bash
python3 -I temps.py 170 --every 5 --limit k10temp=95 --stop $!
```

`--limit k10temp=95` is laptopone's choice; name your own processor's sensor and limit, or none if it states one. laptopone, Run 34, ran an earlier `temps.py` that applied one limit, 95 C, to every sensor, so its output has no list of limits; the per-device limits were tested on a fake sensor tree, not on a laptop. Its watcher started 10 s before the load (cut at `...`):

```
# degrees C, the hottest reading of each hwmon device
   0.0 s  nvme 30.9  k10temp 41.4  mt7921_phy0 38.0  amdgpu 38.0
...
  15.0 s  nvme 30.9  k10temp 84.2  mt7921_phy0 38.0  amdgpu 49.0
...
  60.0 s  nvme 30.9  k10temp 84.9  mt7921_phy0 38.0  amdgpu 56.0
  65.0 s  nvme 30.9  k10temp 82.0  mt7921_phy0 38.0  amdgpu 54.0
...
 120.0 s  nvme 30.9  k10temp 75.8  mt7921_phy0 40.0  amdgpu 56.0
...
 145.0 s  nvme 30.9  k10temp 56.5  mt7921_phy0 38.0  amdgpu 49.0
```

```
...
stress-ng: info:  [318723] dispatching hogs: 16 cpu
...
stress-ng: info:  [318723] passed: 16: cpu (16)
stress-ng: info:  [318723] failed: 0
...
```

k10temp's `Tctl` reached 84.2 C within 5 s of the load's start (15.0 s on the watcher's clock), peaked at 84.9 C, then settled near 75 C while still fully busy. `Tctl` is AMD's control temperature, the value the platform steers its cooling by; the kernel's k10temp documentation quotes AMD that it "does _not_ represent an actual physical temperature", and on some AMD processors it is offset from the die's. turbostat, run 70 s into the load from a second terminal with the same command as the idle reading, read 100% busy at 3201 MHz and 24.94 W for the package, where Run 18's 10-second load read 32.90 W. My reading, not from documentation: the firmware let the package run hot and high for about a minute, then held it to a lower sustained power.

Memory: one pass over 256 MB, as root so that memtester can lock the memory it tests (its manual: "Run memtester as root so that it can mlock the memory it tests"). Keep it well under what `free -m` shows as available. This step runs unwatched: memtester runs as root, and `temps.py` as you may not signal a root process (it would say so and leave the load running). It is bounded by `timeout 600`; watch `sensors` in a second terminal and stop it with Ctrl-C if anything passes its limit:

```bash
sudo timeout 600 memtester 256M 1
```

laptopone (its progress counters cut):

```
...
want 256MB (268435456 bytes)
got  256MB (268435456 bytes), trying mlock ...locked.
Loop 1/1:
  Stuck Address       : ok
...
  16-bit Writes       : ok
Done.
```

The drive: one gigabyte to a file in the lab's folder, never to a device, written and read back with a checksum, and then removed, with the watcher on (the drive's own limits are the ones that matter here). `--direct=1` bypasses the page cache, and fails on a home folder that does not offer it (tmpfs, eCryptfs): run it elsewhere on the drive then, not without the flag. laptopone ran fio without the watcher; the command for you:

```bash
timeout 300 fio --name=burn --filename=fio.dat --size=1G --rw=write --bs=1M --direct=1 --ioengine=libaio --iodepth=8 --verify=crc32c &
```

```bash
python3 -I temps.py 120 --every 5 --limit k10temp=95 --stop $!
```

laptopone's fio (cut at `...`):

```
burn: (groupid=0, jobs=1): err= 0: pid=319436: Thu Dec 10 07:42:56 2026
  read: IOPS=2752, BW=2753MiB/s (2886MB/s)(1024MiB/372msec)
...
  write: IOPS=1467, BW=1467MiB/s (1538MB/s)(1024MiB/698msec); 0 zone resets
...
```

```bash
rm fio.dat
```

`err= 0`; the read line is fio reading the file back to verify it. NVMe's Data Units Written went from 33481415 to 33483573: 2158 units of 1000 × 512 bytes (the NVMe specification's unit, rounded up), about 1.1 GB, the gigabyte and other writes in that interval. Against the 17.14 TB the drive had written in its life, 1 GiB is negligible wear. The GPU: one minute through the driver's own library, watched with its temperature and power (laptops with an Nvidia GPU only):

```bash
timeout 70 python3 -I gpuload.py 60 &
```

```bash
python3 -I temps.py 100 --every 5 --gpu --limit k10temp=95 --stop $!
```

`temps.py` stops the load only on the hwmon sensors; the GPU's own temperature is in its line for you to watch against `nvidia-smi -q`'s slowdown temperature. laptopone (its watcher ran without `--limit` here, and started 10 s before the load; the clock-event bit mask masked; cut at `...`). Its first line, k10temp 85.4 C just after memtester and fio, was the run's highest reading:

```
   0.0 s  nvme 33.9  k10temp 85.4  mt7921_phy0 40.0  amdgpu 48.0  gpu 47, 16.82 W, (removed)
   5.0 s  nvme 32.9  k10temp 71.6  mt7921_phy0 40.0  amdgpu 47.0  gpu 48, 15.69 W, (removed)
...
  15.0 s  nvme 32.9  k10temp 59.8  mt7921_phy0 40.0  amdgpu 50.0  gpu 65, 59.96 W, (removed)
...
  70.0 s  nvme 34.9  k10temp 69.2  mt7921_phy0 42.0  amdgpu 61.0  gpu 79, 59.92 W, (removed)
  75.0 s  nvme 34.9  k10temp 66.5  mt7921_phy0 42.0  amdgpu 60.0  gpu 60, 7.94 W, (removed)
...
```

```
NVIDIA GeForce RTX 3050 Ti Laptop GPU: 1024 blocks of 256 threads, 20000 multiply-adds each, for 60 s
26551 launches in 60.0 s, longest 2.5 ms, about 4640 GFLOP/s
```

The GPU held 60 W and rose to 79 C, 18 below its slowdown temperature. After all four, the same three reads as before: laptopone showed no change in `media_errors` (0), no EDAC controller to count, and no new error lines. On a server with ECC, a corrected-error count that grows under the burn-in is the finding (*Reading hardware errors*). Last, the `msr` module: if `lsmod` printed 0 before the first turbostat, unload it again (turbostat loaded it; nothing else of yours uses it):

```bash
sudo rmmod msr
```

Optional and **not run**: memtest86+ from a USB stick, overnight. It runs instead of the operating system, so it reaches memory that memtester cannot (memtester's manual: "the maximum amount of memory that memtester can test will be less than the total amount of memory installed in the system"); it needs a reboot into it, which this lab's run did not do. Its own site gives the image and instructions."##,
    )
    .text(
        r#"**Before any firmware update.** A firmware update that fails or does not fit the machine can leave it unable to start. So, if you update at all: only an update made for your exact model and hardware revision, its release notes read first, the adapter connected and the battery charged, and nothing else running. The update is optional and your decision; this lab is complete without it.

Two consequences to settle before, not after. A disk key sealed to the TPM may depend on the firmware: systemd-cryptenroll's manual (systemd 262) describes PCR 0 as "Core system firmware executable code; changes on firmware updates" and PCR 7 as "Secure Boot state; changes when UEFI SecureBoot mode is enabled/disabled, or firmware certificates (PK, KEK, db, dbx, …) changes.", and advises: "In order to allow firmware and OS version updates, it is typically not advisable to use PCRs such as 0 and 2, …". If your disk's key is sealed to PCR 0, or to PCR 7 and the update changes db or dbx, it will not unseal at the next boot: have the passphrase or the recovery key at hand first. And Secure Boot itself is a setting this lab never changes."#,
    )
    .task(
        r##"**Firmware: what is there, and what is offered.** fwupd lists the devices it can update, fetches the vendors' catalogue, and compares. **Not run** on the laptops: fwupd is installed on none of the three (Run 27), and installing it was outside this lab's run. What follows is from fwupd 2.1.6's own help on the course's server, where `get-devices` was run in part one. If you want it:

```bash
sudo apt install fwupd
```

```bash
fwupdmgr get-devices
```

Its help: "Get all devices that support firmware updates". On the server it listed two devices, neither of them the VM's firmware; what a laptop lists is the laptop's. Then:

```bash
fwupdmgr refresh
```

"Refresh metadata from remote server": it downloads the catalogue from the Linux Vendor Firmware Service. Then:

```bash
fwupdmgr get-updates
```

"Gets the list of updates for all specified devices, or all devices if unspecified": it lists, does not install. A laptop whose maker does not publish there gets nothing here; its updates come from the maker's own site, by the maker's own method. Installing is `fwupdmgr update` ("Updates all specified devices to latest firmware version, or all devices if unspecified"): read the text step above again before you type it, and name the one device you mean: `fwupdmgr update <DEVICE-ID>`. Installing fwupd also downloads the catalogue at once (its install script starts `fwupd-refresh.service`), enables an hourly download, and loads `i2c_dev` at every start (see the README); `sudo apt purge fwupd` when you are done, if you installed it for this lab. Without fwupd, the versions are still readable: laptopone's `dmidecode -t 0` said `Version: V1.08`, `Release Date: 09/15/2021`; the drive's firmware is in `sudo nvme id-ctrl /dev/nvme0` as `fr`, the GPU's VBIOS in `nvidia-smi -q` (Run 27)."##,
    )
    .choice(
        "cipher0",
        "In the next task, a simulated BMC answers `ipmitool -I lanplus -C 0 ... -P wrong mc info` with its full device information, while the same command without `-C 0` fails with \"Unable to establish IPMI v2 / RMCP+ session\". Why?",
        &[
            "Cipher suite 0 authenticates nobody: no algorithm checks the password, so any password is accepted for a valid user",
            "Cipher suite 0 is the simulator's debug mode, which real BMCs do not have",
            "With -C 0, ipmitool sends no password, and the simulator lets passwordless logins through",
            "Cipher suite 0 encrypts with the user name instead of the password",
        ],
        0,
        "Cipher suite 0 is none, none and none: no authentication, no integrity, no encryption (*Remote management*). With no algorithm that proves the password, the BMC ignores it; only the user name has to exist. Dan Farmer counted it enabled on 57.8% of the BMCs he scanned in 2013, and NVD's CVE-2013-4782 records one vendor's: \"by using cipher suite 0 (aka cipher zero) and an arbitrary password\". The fix is to refuse suite 0, and to keep IPMI on a management network.\n\nThe tempting answer is the debug mode: suite 0 is in the IPMI specification and on real BMCs, which is exactly why the advisories exist. The simulator merely offers it, as `channel getciphers` shows.",
    )
    .task(
        r##"**A BMC on loopback.** Your laptops have no BMC, so run two on loopback: DMTF's Redfish Mockup Server, which serves a published mockup of a real-looking server, and OpenIPMI's `ipmi_sim`, which speaks IPMI over UDP. Both listen on your own machine only.

**Redfish.** The Mockup Server is not on PyPI: get its release 1.3.0 from DMTF's repository (`DMTF/Redfish-Mockup-Server`, tag `1.3.0`), and the mockup `public-rackmount1` from `DMTF/Redfish-Publications` at tag `2026.2` (folder `mockups/public-rackmount1`), into `~/datacentre-lab`. Its requirements into a virtual environment of their own:

```bash
python3 -m venv ~/datacentre-lab/venv
```

```bash
~/datacentre-lab/venv/bin/pip install -r Redfish-Mockup-Server-1.3.0/requirements.txt
```

On laptopone, `python3 -m venv` failed for want of `ensurepip` (the package `python3-venv` was not installed); the run used `--without-pip` and pip's wheel instead, and installed `requests` 2.34.2, `grequests` 0.7.0, `multipart` 2.0.2 and their dependencies (gevent 26.9.0 among them). Then the server, on 127.0.0.1 only. A Redfish-Publications mockup has no `/redfish/v1` folders at its top, so it needs `-S` (short form); without it the server printed "ERROR: Invalid Mockup Directory--no /redfish directory at top. Aborting":

```bash
venv/bin/python Redfish-Mockup-Server-1.3.0/redfishMockupServer.py -H 127.0.0.1 -p 8000 -S -D public-rackmount1 &
```

```bash
MOCK=$!
```

```bash
python3 -I rfwalk.py http://127.0.0.1:8000
```

laptopone, Run 34 (cut at `...`):

```
not OK:
  /redfish/v1/Chassis/1U/PowerSubsystem/PowerSupplies/Bay1
      PowerSupply.v1_8_0.PowerSupply: Health Warning
  /redfish/v1/Chassis/1U/Sensors/CPU1Temp
      Sensor.v1_14_0.Sensor: Health Warning
  /redfish/v1/Systems/437XR1138R2
      ComputerSystem.v1_29_0.ComputerSystem: Health OK, HealthRollup Warning
...
log entries not OK:
  /redfish/v1/Managers/BMC/LogServices/Log/Entries/1
      Critical 2012-03-07T14:44:00Z System May be Melting
...
258 GETs, 258 resources read, 0 errors
```

The same walker, a different tree: 258 resources, and here the system rolls its processors' and storage's warnings up. The Mockup Server takes no password and accepts writes: a `PATCH` of `AssetTag` answered `HTTP/1.0 204 No Content` and was kept until the server stopped. In the build you point your own client at it.

```bash
kill $MOCK
```

**IPMI.** From the `openipmi` package, `ipmi_sim` with its example `lan.conf` and `ipmisim1.emu` (in `/etc/ipmi/` when installed). Copy both into the lab's folder and remove from your copy the line that names `lan_config_program` (it would run a helper script that changes a network interface) and the `startcmd` lines (each would launch a QEMU virtual machine); send the simulator no `chassis power` commands. If you installed `openipmi` rather than unpacking it, its boot script now loads the IPMI drivers at every start: `sudo systemctl disable openipmi`, or purge it at the end. The simulator keeps its state in a folder of its own:

```bash
mkdir state
```

```bash
ipmi_sim -c lan.conf -f ipmisim1.emu -s state
```

It takes the terminal as its console (`IPMI Simulator version 1.0.13`, `Opened UDP port 9001`). (Ubuntu's openipmi is 2.0.37; `ipmi_sim` prints the simulator's own version, 1.0.13, set in `lanserv/Makefile.am` and unchanged in 2.0.39: `PVERSION="1.0.13"` in that file at both tags v2.0.37 and v2.0.39 of OpenIPMI's repository, `cminyard/openipmi` on GitHub, read through its API.) In a second terminal, the user and password are the example's own:

```bash
ipmitool -I lanplus -U ipmiusr -P test -p 9001 -H localhost mc info
```

```
Device ID                 : 0
Device Revision           : 3
Firmware Revision         : 9.08
IPMI Version              : 2.0
Manufacturer ID           : 4753
...
```

```bash
ipmitool -I lanplus -U ipmiusr -P test -p 9001 -H localhost sdr list
```

Empty: `Get SDR 0000 command failed: Requested sensor, data, or record not found`, as the simulator's README shows. Its SDRs must be compiled and copied into the state folder first (`README.ipmi_sim` in the OpenIPMI source). Now push its temperature sensor over every threshold: type at the simulator's console

```
sensor_set_value 0x20 0 1 0xa5 1
```

and read the log:

```bash
ipmitool -I lanplus -U ipmiusr -P test -p 9001 -H localhost sel list
```

```
   1 |  Pre-Init  |0000036775| Temperature #0x01 | Upper Non-critical going high | Asserted
   2 |  Pre-Init  |0000036775| Temperature #0x01 | Upper Critical going high | Asserted
   3 |  Pre-Init  |0000036775| Temperature #0x01 | Upper Non-recoverable going high | Asserted
```

Three thresholds crossed at once (the example sets them at 70h, 90h and A0h; A5h is above all three). `Pre-Init` because the timestamp, 36775, is below 20000000h: a count of seconds, not a date, as on a BMC whose clock was never set. My reading: 36775 s is 10 h 12 min 55 s, laptopone's uptime at that moment, so the simulator counted from the laptop's start. Without an SDR, `Temperature #0x01` is all it can name. Save the records raw and decode them with the lab's decoder:

```bash
ipmitool -I lanplus -U ipmiusr -P test -p 9001 -H localhost sel writeraw sim-sel.bin
```

```bash
python3 -I sel.py sim-sel.bin --elist
```

On the course's server, with the file copied from laptopone, it printed the same three lines as `sel list`. And the cipher suites, then the question's experiment:

```bash
ipmitool -I lanplus -U ipmiusr -P test -p 9001 -H localhost channel getciphers ipmi
```

It lists suites 0 to 11: suite 0 among them, suite 17 not. ipmitool asks for 17 when a BMC offers it, and 3 otherwise.

Run the next two only against the simulator on your own loopback. Trying a login with a wrong password against a BMC you do not administer, even to "test" cipher 0, is unauthorised access to a computer and an offence in the Netherlands and most other countries. To check a real BMC, read its suites with `channel getciphers` as its administrator.

```bash
ipmitool -I lanplus -C 0 -U ipmiusr -P wrong -p 9001 -H localhost mc info
```

```bash
ipmitool -I lanplus -U ipmiusr -P wrong -p 9001 -H localhost mc info
```

The first answered with the device information; the second: `Error: Unable to establish IPMI v2 / RMCP+ session`. Stop the simulator with Ctrl-C in its terminal (the lab's run sent it SIGTERM by its process ID). (Each ipmitool line also began with `IANA PEN registry open failed`: ipmitool had been unpacked into a folder, not installed, and did not find its list of manufacturer numbers.) Optional and **not run**: OpenBMC, a real BMC's firmware, in QEMU, from the OpenBMC project's own documentation."##,
    )
    .task(
        r##"**Opening one laptop (optional), putting it back, and the last readings.** **Not run** in this lab: no laptop was opened. Open one only with the maker's service manual for your exact model (for a ThinkPad, Lenovo's user guide or Hardware Maintenance Manual; for an Acer, what its support page offers for the model; no guide for your model means you do not open it). Read the warranty first. The lab's checklist:

```bash
cat checklist.md
```

What Lenovo's manuals ask before the base cover comes off, for the models they cover: shut down and unplug the adapter and every cable ("Do not remove the base cover assembly when your computer is connected to ac power. Otherwise, there might be a risk of short circuits."), turn off Fast Startup, and disable the built-in battery in the firmware setup (Config, Power), which turns the computer off. Disable or disconnect the battery as your manual says, before anything else inside is touched. Static precautions as in *Working safely in a hall*. Never defeat an interlock or a seal. Inside, find the memory against the `Locator` and `Bank Locator` you wrote down, the drive against `lsblk`, and the fans; look, and take out nothing the manual does not tell you to.

Put it back as the manual says, re-enable or reconnect the battery, boot, and take the last readings to compare with your table:

```bash
sudo dmidecode -t 17
```

```bash
sudo nvme smart-log /dev/nvme0
```

```bash
ls /sys/devices/system/edac/mc
```

The same memory, the same drive with no new media errors, and no new controller: the machine as it was. When you are done with the whole lab, on each machine, undo what you installed for it. If you installed `openipmi` and keep it, stop its boot script from loading the IPMI drivers at every start:

```bash
sudo systemctl disable openipmi
```

Otherwise remove the packages you installed for this lab, only those missing from the list you noted from `dpkg -l` before (this line names two as an example; name yours):

```bash
sudo apt purge openipmi fwupd
```

Then the lab's folder:

```bash
rm -rf ~/datacentre-lab
```"##,
    )
    .text(
        "**What you can do now**

- Say what a virtual machine reports about itself, what it refuses an ordinary user, and why the raw SMBIOS table is root's.
- Read every PCIe link's speed, width and corrected errors from sysfs, and tell a link trained to its narrower end from a fault.
- Walk a Redfish service by its links from the root to a failed part, follow the health rollups down, and let a program do the same.
- Decode a SEL record by hand, timestamp and all, and say why a simulated BMC's dates read Pre-Init.
- Take an inventory of a laptop and keep it as a baseline.
- Read a processor's and a GPU's power, and say why they do not add up to the wall.
- Run a short burn-in inside limits you set, with health read before and after.
- Read firmware versions, and say what an update risks before you make one.
- Talk to a BMC over Redfish and IPMI on loopback, and show what cipher suite 0 lets through.

Next: the build.",
    )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    const TREE: &str = include_str!("../../../../learn/labs/datacentre/tree.json");
    const SEL_BIN: &[u8] = include_bytes!("../../../../learn/labs/datacentre/sel.bin");
    const SEL_PY: &str = include_str!("../../../../learn/labs/datacentre/sel.py");
    const RFSERVE_PY: &str = include_str!("../../../../learn/labs/datacentre/rfserve.py");
    const TEMPS_PY: &str = include_str!("../../../../learn/labs/datacentre/temps.py");
    const GPULOAD_PY: &str = include_str!("../../../../learn/labs/datacentre/gpuload.py");
    const MATERIAL: [&str; 8] = [
        TREE,
        SEL_PY,
        RFSERVE_PY,
        TEMPS_PY,
        GPULOAD_PY,
        include_str!("../../../../learn/labs/datacentre/rfwalk.py"),
        include_str!("../../../../learn/labs/datacentre/README.md"),
        include_str!("../../../../learn/labs/datacentre/checklist.md"),
    ];

    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Every command of the tasks, one per bash block.
    fn commands() -> Vec<String> {
        tasks()
            .split("```bash\n")
            .skip(1)
            .map(|b| b.split("```").next().unwrap().trim_end().to_owned())
            .collect()
    }

    fn everything() -> String {
        let mut all: Vec<String> = lab()
            .steps
            .iter()
            .map(|s| match s {
                Step::Do { body } | Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{q:?}"),
                Step::Figure { .. } => String::new(),
            })
            .collect();
        all.push(lab().summary);
        all.join("\n")
    }

    fn answer(key: &str) -> Answer {
        let id = format!("datacentre.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// The bytes of an xxd dump starting at its line `00000000:`.
    fn dump(text: &str, lines: usize) -> Vec<u8> {
        let at = text.find("00000000:").expect("a dump");
        let mut bytes = Vec::new();
        for line in text[at..].lines().take(lines) {
            let hex = line[line.find(':').unwrap() + 1..].trim_start();
            let groups = &hex[..hex.find("  ").unwrap_or(hex.len())];
            for g in groups.split(' ') {
                for i in (0..g.len()).step_by(2) {
                    bytes.push(u8::from_str_radix(&g[i..i + 2], 16).unwrap());
                }
            }
        }
        bytes
    }

    /// `value` within `tol` of `want`.
    fn near(value: f64, want: f64, tol: f64) {
        assert!((value - want).abs() <= tol, "{value} is not {want}");
    }

    fn le32(b: &[u8]) -> u32 {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "datacentre.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        // It opens where the safety lesson left off and ends as asked.
        let Some(Step::Text { body }) = lab.steps.last() else {
            unreachable!()
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the build."));
        let all = tasks();
        for run in [
            "python3 -I rfserve.py 0 &",
            "python3 -I rfwalk.py http://127.0.0.1:$PORT",
            "xxd sel.bin",
            "python3 -I sel.py sel.bin",
            "python3 -I temps.py",
            "python3 -I gpuload.py 60",
            "python3 -I sel.py sim-sel.bin",
            "cat checklist.md",
        ] {
            assert!(all.contains(run), "{run} is never run");
        }
        // Servers started in the background are stopped by the PID kept.
        assert!(all.contains("RF=$!") && all.contains("kill $RF"));
        assert!(all.contains("MOCK=$!") && all.contains("kill $MOCK"));
        assert!(all.contains("-H 127.0.0.1"));
        // What was not run says so; no em dash.
        assert!(all.matches("**Not run**").count() + all.matches("**not run**").count() >= 4);
        assert!(!everything().contains('\u{2014}'));
    }

    #[test]
    fn every_command_is_safe() {
        let cmds = commands();
        assert!(cmds.len() > 40, "{}", cmds.len());
        for c in &cmds {
            assert_eq!(c.lines().count(), 1, "{c}");
            assert!(!c.contains("/tmp"), "{c}");
            // Nothing written to a device, no module loaded, no flashing.
            assert!(
                !c.contains("of=/dev") && !c.contains("--filename=/dev"),
                "{c}"
            );
            assert!(!c.contains("modprobe"), "{c}");
            assert!(!c.contains("fwupdmgr update") && !c.contains("fwupdmgr install"));
            // Every load is bounded, and stress-ng never runs as root.
            if c.starts_with("dpkg -l ") {
                continue;
            }
            for load in ["stress-ng", "memtester", "gpuload.py", "fio --name"] {
                if c.contains(load) {
                    assert!(c.contains("timeout "), "{c}");
                }
            }
            if c.contains("stress-ng") {
                assert!(!c.contains("sudo"));
                assert!(c.contains("--timeout 120s"));
            }
            if c.contains("temps.py") {
                assert!(c.starts_with("python3 -I temps.py"));
            }
        }
        // memtester tests a small, fixed amount, once.
        assert!(cmds.iter().any(|c| c.ends_with("memtester 256M 1")));
        // fio writes a file in the lab's folder, watched, then removed.
        let fio = cmds
            .iter()
            .position(|c| c.starts_with("timeout 300 fio "))
            .unwrap();
        assert!(cmds[fio].contains("--filename=fio.dat --size=1G"));
        assert!(cmds[fio + 1].starts_with("python3 -I temps.py"));
        assert_eq!(cmds[fio + 2], "rm fio.dat");
        // Every watcher of a load stops it; none sets one limit for all.
        for c in cmds.iter().filter(|c| c.contains("temps.py")) {
            assert!(c.contains("--stop $!"), "{c}");
            assert!(!c.contains("--limit 9"), "{c}");
        }
        // msr is unloaded only after the last turbostat; and what the lab
        // installed is purged before the folder goes.
        let all = tasks();
        assert!(all.find("sudo rmmod msr").unwrap() > all.rfind("turbostat --quiet").unwrap());
        assert!(
            all.find("sudo rmmod msr").unwrap() > all.find("same command as the idle").unwrap()
        );
        assert!(all.contains("sudo systemctl disable openipmi"));
        assert!(cmds.iter().any(|c| c.starts_with("sudo apt purge")));
        // The cipher-0 experiment is fenced by its warning.
        let warn = all.find("is unauthorised access to a computer").unwrap();
        assert!(warn < all.find("-C 0 -U ipmiusr -P wrong").unwrap());
        // The load's PID is taken at once, from the command before.
        for (i, c) in cmds.iter().enumerate() {
            if c.contains("--stop $!") {
                assert!(cmds[i - 1].ends_with(" &"), "{c}");
            }
        }
        // The last command removes what the lab wrote.
        assert_eq!(cmds.last().unwrap(), "rm -rf ~/datacentre-lab");
    }

    #[test]
    fn the_sel_bytes_are_the_quoted_ones() {
        let all = tasks();
        let quoted = dump(&all, 3);
        assert_eq!(quoted, SEL_BIN);
        assert_eq!(SEL_BIN.len(), 48);
        // Record 1: ID 17, standard, the inlet's upper critical (offset 9).
        let r1 = &SEL_BIN[..16];
        assert_eq!(u16::from_le_bytes([r1[0], r1[1]]), 17);
        assert_eq!(r1[2], 0x02);
        assert_eq!(le32(&r1[3..7]), 1_796_893_200);
        assert_eq!(u16::from_le_bytes([r1[7], r1[8]]), 0x20);
        assert_eq!(
            (r1[10], r1[11], r1[12], r1[13] & 0x0f),
            (0x01, 0x30, 0x01, 9)
        );
        // 2026-12-10 09:00:00 UTC: 20 797 days and 9 hours after 1970.
        assert_eq!(20_797 * 86_400 + 9 * 3_600, 1_796_893_200);
        // The model's conversion: (5 x - 20) / 10 at 54h is 40.
        assert_eq!((5 * 0x54 - 20) / 10, 40);
        // Record 2: correctable ECC, CPU 1 DIMM 2; data 1 is 20h.
        let r2 = &SEL_BIN[16..32];
        assert_eq!((r2[10], r2[12], r2[13], r2[15]), (0x0c, 0x6f, 0x20, 0x21));
        assert_eq!((r2[15] & 0x0f, r2[15] >> 4), (1, 2));
        // Record 3: PSU3, AC lost (offset 3).
        let r3 = &SEL_BIN[32..48];
        assert_eq!((r3[10], r3[11], r3[13] & 0x0f), (0x08, 0x53, 3));
        // The gap the question asks for, and the slip it names.
        let gap = le32(&r3[3..7]) - le32(&r1[3..7]);
        assert_eq!(gap, 1205);
        assert!(right("selgap", "1205"));
        assert!(!right("selgap", "1200"));
        let straight = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        assert!(straight(&r3[3..7]) - straight(&r1[3..7]) > 3_000_000_000);
        // Below 20000000h a timestamp is Pre-Init: the simulator's 36775,
        // which is 10 h 12 min 55 s.
        let pre: u32 = all
            .split("|  Pre-Init  |")
            .nth(1)
            .and_then(|t| t.get(..10))
            .and_then(|t| t.parse().ok())
            .unwrap();
        assert!(pre < 0x2000_0000);
        assert_eq!(pre, 10 * 3_600 + 12 * 60 + 55);
        assert!(SEL_PY.contains("0x20000000"));
    }

    #[test]
    fn the_tree_has_five_resources_not_ok() {
        // One chunk per resource, keyed by its @odata.id at the top level.
        let chunks: Vec<&str> = TREE.split("\n \"/redfish/v1").skip(1).collect();
        assert_eq!(chunks.len(), 29);
        let bad = |c: &str| {
            c.lines().any(|l| {
                let l = l.trim();
                (l.starts_with("\"Health\":") || l.starts_with("\"HealthRollup\":"))
                    && !l.contains("\"OK\"")
            })
        };
        let not_ok: Vec<&str> = chunks
            .iter()
            .filter(|c| bad(c))
            .map(|c| c.lines().next().unwrap())
            .collect();
        assert_eq!(not_ok.len(), 5, "{not_ok:?}");
        assert!(right("notok", "5"));
        assert!(!right("notok", "6"));
        assert!(tasks().contains("29 GETs, 29 resources read, 0 errors"));
        // The tree is written to the 2026.2 versions the lesson read.
        for t in [
            "#ServiceRoot.v1_22_0.ServiceRoot",
            "#Chassis.v1_29_0.Chassis",
            "#Fan.v1_6_0.Fan",
            "#PowerSupply.v1_8_0.PowerSupply",
            "#LogEntry.v1_22_0.LogEntry",
            "\"LossOfInput\"",
        ] {
            assert!(TREE.contains(t), "{t}");
        }
        // rfserve binds loopback only.
        assert!(RFSERVE_PY.contains("\"127.0.0.1\""));
    }

    #[test]
    fn the_other_answers_follow() {
        // 8 cores of 2 threads: stress-ng's 0 means 16 workers.
        assert_eq!(8 * 2, 16);
        assert!(right("workers", "16"));
        assert!(!right("workers", "8"));
        assert!(tasks().contains("dispatching hogs: 16 cpu"));
        // 8 GT/s, 8 lanes, 128b/130b: about 63 Gb/s each way.
        near(8.0 * 8.0 * 128.0 / 130.0, 63.0, 0.1);
        assert_eq!(answer("trained").check(&Given::Choice(0)), Ok(true));
        assert_eq!(answer("cipher0").check(&Given::Choice(0)), Ok(true));
        assert_eq!(
            answer("vmhide").check(&Given::Multi(vec![0, 1, 4])),
            Ok(true)
        );
        assert_eq!(
            answer("misseat").check(&Given::Multi(vec![0, 1, 2])),
            Ok(true)
        );
        assert_eq!(answer("wall").check(&Given::Multi(vec![0, 1, 2])), Ok(true));
        // fio's 1 GiB in NVMe data units of 512 000 bytes, rounded up, and
        // the units laptopone counted.
        assert_eq!((1_u64 << 30).div_ceil(512_000), 2_098);
        assert_eq!(33_483_573 - 33_481_415, 2_158);
        // The GPU at 79 C under a slowdown at 97 C.
        assert_eq!(97 - 79, 18);
        // Farmer's count.
        near(20_513.0 / 35_494.0 * 100.0, 57.8, 0.05);
        // The watcher stops a load by signal, not by name.
        assert!(TEMPS_PY.contains("os.kill(a.stop, signal.SIGTERM)"));
        assert!(GPULOAD_PY.contains("60"));
    }

    #[test]
    fn nothing_identifying_is_shown() {
        let mut texts = vec![everything()];
        texts.extend(MATERIAL.iter().map(|m| (*m).to_owned()));
        for text in &texts {
            for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
                // No UUID-shaped token: 8-4-4-4-12 hex digits.
                let parts: Vec<&str> = word.split('-').collect();
                let uuid = parts.len() == 5
                    && parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
                    && parts
                        .iter()
                        .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()));
                assert!(!uuid, "{word}");
                // No long run of hex digits (device IDs, fingerprints).
                let hex = word.len() >= 16 && word.chars().all(|c| c.is_ascii_hexdigit());
                assert!(!hex, "{word}");
            }
            // No address in 100.64.0.0/10, where a tailnet's live.
            for t in text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
                let o: Vec<u32> = t.split('.').filter_map(|x| x.parse().ok()).collect();
                assert!(
                    !(o.len() == 4 && o[0] == 100 && (64..128).contains(&o[1])),
                    "{t}"
                );
            }
            // No MAC-shaped token.
            for t in text.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')) {
                let parts: Vec<&str> = t.trim_matches(':').split(':').collect();
                assert!(
                    !(parts.len() == 6 && parts.iter().all(|p| p.len() == 2)),
                    "{t}"
                );
            }
        }
    }
}
