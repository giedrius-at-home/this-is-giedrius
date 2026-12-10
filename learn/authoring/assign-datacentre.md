# Assignments: "Datacentre and hardware" (course id `datacentre`)

> **Machines:** read `learn/authoring/laptops.md` first. It gives the learner's three machines as they are (`laptopone`, `laptoptwo`, `laptopthree`; two small GPUs, not three) and overrides any older names or GPU assumptions below.

Nine lessons, a lab and a build. Your prompt names YOUR section; the others are
here so that you know what your neighbours cover and do not repeat it. The
outlines are a guide, not a source: check every fact, field, offset and number
yourself against ONE named version of a primary source, the one pinned here
(each checked to exist on 9 December 2026 unless marked "writer must verify"):

- **DMTF SMBIOS Reference Specification DSP0134 3.10.0** (Published 2026-07-30,
  supersedes 3.9.0;
  https://www.dmtf.org/sites/default/files/standards/documents/DSP0134_3.10.0.pdf).
  Its notice lets anyone "reproduce DMTF specifications ... provided that
  correct attribution is given". Read: structure header (Type, Length, Handle),
  formatted area then strings, each structure "terminated by a double-null
  (0000h)"; the 64-bit entry point `_SM3_` ("5F 53 4D 33 5F"); types 0, 1, 4,
  16, 17, 19. Leads seen there: type 4 Socket Designation 04h, Max Speed 14h
  (MHz), Core Count 23h; type 17 Size 0Ch, Device Locator 10h ("the
  physically-labeled socket or board position"), Extended Size 1Ch. Re-read
  each.
- **DMTF Redfish Specification DSP0266 1.25.0** (Published 2026-08-07,
  supersedes 1.24.1;
  https://www.dmtf.org/sites/default/files/standards/documents/DSP0266_1.25.0.pdf)
  and **schema bundle DSP8010 2026.2**, read in the DMTF's read-only mirror
  https://github.com/DMTF/Redfish-Publications at tag `2026.2` (16 September
  2026; `json-schema/`, and DSP2043 mockups in `mockups/`, e.g.
  `public-rackmount1`, `public-power-shelf`, `public-liquid-cooled-server`).
  Newest versions at that tag: ServiceRoot v1_22_0, Fan v1_6_0,
  ThermalSubsystem v1_5_0, PowerSubsystem v1_2_0, PowerSupply v1_8_0, Memory
  v1_24_0, LogEntry v1_22_0, PCIeDevice v1_23_0, Drive v1_22_0,
  SoftwareInventory v1_15_0. Whether 2026.2 was published with 1.25.0: writer
  must verify (dmtf.org refuses automated fetches of its HTML; its PDFs load).
- **IPMI v2.0 rev. 1.1** with its errata addendum (Intel:
  https://www.intel.com/content/www/us/en/products/docs/servers/ipmi/ipmi-second-gen-interface-spec-v2-rev1-1.html;
  no further updates planned), behind terms the writer must read before
  reproducing tables (else own words with section numbers: SEL records 32, full
  sensor records 43). Weaknesses from public advisories: CISA/US-CERT
  **TA13-207A** (26 July 2013, revised 7 October 2016,
  https://www.cisa.gov/news-events/alerts/2013/07/26/risks-using-intelligent-platform-management-interface-ipmi:
  "cipher 0" on by default on many devices, anonymous logins, default
  passwords, passwords stored in clear text, UDP 623 kept to a management
  network); **CVE-2013-4786**, a flaw of the specification: RAKP "allows remote
  attackers to obtain password hashes and conduct offline password guessing
  attacks by obtaining the HMAC from a RAKP message 2 response from a BMC";
  **CVE-2013-4782**, one vendor's cipher-zero bypass (Supermicro); both read
  from the NVD API.
- **NVM Express Base Specification 2.4** as the storage outline pinned it:
  SMART / Health Information log (Log Identifier 02h, 512 bytes). Cross-checked
  with libnvme's `struct nvme_smart_log`: byte 0 Critical Warning, 1-2
  Composite Temperature (K), 3 Available Spare, 4 its Threshold, 5 Percentage
  Used, 32-47 Data Units Read, 48-63 Data Units Written, 128-143 Power On
  Hours, 144-159 Unsafe Shutdowns, 160-175 Media and Data Integrity Errors,
  176-191 Error Log Entries. Quote the specification, not libnvme.
- **Linux at tag `v7.0`** (git.kernel.org, `?h=v7.0`):
  `Documentation/admin-guide/RAS/main.rst` (EDAC's sysfs tree, `dimm_ce_count`,
  `dimm_label`; documented lines such as `EDAC MC0: CE page 0x283, offset
  0xce0, grain 8, syndrome 0x6ec3, row 0, channel 1 "DIMM_B1": amd76x_edac` and
  a UE line), `Documentation/arch/x86/x86_64/machinecheck.rst` ("Uncorrected
  errors typically cause a machine check (often with panic), corrected ones
  cause a machine check log entry"), `ABI/testing/sysfs-mce`,
  `PCI/pcieaer-howto.rst`, `power/powercap/powercap.rst`. **rasdaemon v1.0.1**
  (28 November 2026).
- **Lab tools**, newest upstream (Ubuntu 26.04 may package older: this server
  has fwupd 2.1.6 and nvme-cli 2.16; writer must verify the rest on
  launchpad.net): fwupd 2.1.10 with the LVFS (https://fwupd.org,
  https://lvfs.readthedocs.io); stress-ng V0.22.03; memtest86+ v9.10 (GPL,
  boots from USB); fio 3.43; smartmontools 7.5; lm-sensors, lshw, dmidecode,
  turbostat, ipmitool: writer must verify versions.
- **Remote-management emulators**: DMTF **Redfish Mockup Server 1.3.0** (4
  September 2026, BSD 3-Clause, https://github.com/DMTF/Redfish-Mockup-Server;
  `python redfishMockupServer.py -D <mockup dir> -p 8000`, default
  127.0.0.1:8000; imports `grequests` and `multipart`: a virtual environment;
  PATCH and POST in memory: writer must verify). DMTF **Redfish Interface
  Emulator 1.2.2** (September 2025, BSD, Flask; idle a year). **OpenIPMI
  2.0.39** `ipmi_sim` (6 December 2026, https://github.com/cminyard/openipmi,
  LGPL-2.1 and GPL-2.0: run it, never copy it): `ipmi_sim lan.conf -f
  ipmisim1.emu -s <statedir>`, unprivileged, port 9001, SDRs empty until copied
  in (`lanserv/README.ipmi_sim`). **OpenBMC** in QEMU (openbmc/docs
  `development/dev-environment.md`: `qemu-system-arm -m 256 -M romulus-bmc
  -nographic`, user networking to 127.0.0.1:2443 and UDP 2623, login
  root/0penBmc; licence: writer must verify). Recommendation in lesson 6.
- **Machines, vendor numbers as the vendor's**: NVIDIA **DGX B300** User Guide,
  "Introduction"
  (https://docs.nvidia.com/dgx/dgxb300-user-guide/introduction-to-dgxb300.html):
  8 B300 GPUs of 288 GB, 2 Xeon 6776P, 2 TB memory, 8 ConnectX-8 at 800 Gb/s
  (OSFP), 2 BlueField-3, 8 × 3.84 TB E1.S and 2 × 1.92 TB M.2 NVMe; 12 PSUs
  (3.2 kW in one table, 3.3 kW in the power section: writer must say which),
  N+N, six minimum, boots on three; 14.5 kW typical, 15 kW maximum; air, 1 500
  CFM (PSU version) or 1 350 CFM (busbar) at 70% PWM; inlet 10 to 35 °C; 10 RU;
  168 kg (PSU) or 123 kg (busbar); BMC on a DC-SCM module with Redfish and
  IPMI. NVIDIA **DGX GB200** User Guide, "Hardware"
  (https://docs.nvidia.com/dgx/dgxgb200-user-guide/hardware.html): NVL72 rack
  of about 120 kW, 18 compute trays (2 Grace, 4 Blackwell), 9 NVLink switch
  trays, 8 power shelves of six 5.5 kW PSUs (33 kW input each), N+N, 50-51 V DC
  busbar, cold plates on CPUs and GPUs, networking and storage air-cooled.
  **OCP Open Rack V3 Base Specification** rev 1.0 (2022,
  https://www.opencompute.org/documents/open-rack-base-specification-version-3-pdf)
  and **ORv3 Power Shelf** rev 1.0.1
  (https://www.opencompute.org/documents/ocp-open-rack-v3-power-shelf-rev-1-0-1-pdf/):
  48 V busbar, 21-inch bay, OU; "18 kW, 15 kW at N+1" comes from vendors' OCP
  listings: writer must verify in the specification. One OCP GPU platform (OAM
  with UBB, or Meta's Grand Teton): writer must pick and verify one.
- **CPUs and buses**: AMD EPYC 9005 datasheet
  (https://www.amd.com/content/dam/amd/en/documents/epyc-business-docs/datasheets/amd-epyc-9005-series-processor-datasheet.pdf:
  "up to 12 DDR5-6400 memory channels, 128 PCIe Gen 5 I/O lanes (up to 160 in
  2-socket servers)"; its architecture overview 58462 says 6000 MT/s: writer
  must settle 1DPC against 2DPC); Intel Xeon 6900P (12 channels, DDR5-6400 or
  MRDIMM 8800, 96 PCIe 5.0 lanes, CXL 2.0 on 64 of them per Intel's deck:
  writer must verify on Intel's pages); PCI-SIG (https://pcisig.com: PCIe 7.0
  released 11 June 2025 at 128 GT/s, 8.0 announced at 256 GT/s; each
  generation's rate and encoding from there); CXL 4.0 (18 November 2025, 128
  GT/s,
  https://computeexpresslink.org/wp-content/uploads/2025/11/CXL_4.0-White-Paper_FINAL.pdf).
- **Power and efficiency rules**: 80 PLUS (CLEAResult,
  https://www.clearesult.com/80plus/program-details: 230 V EU Titanium 90, 94,
  96, 91% at 10, 20, 50, 100% load; Platinum 92, 94, 90% at 20, 50, 100%:
  writer must verify on the programme's own table); Regulation (EU)
  **2019/424** (servers; Annex II on PSU efficiency) as amended by **(EU)
  2021/341**, "under review" per the Commission's product page: writer must
  check EUR-Lex for any later amending act and say so if none; Energy
  Efficiency Directive **(EU) 2023/1791** Article 12 and Delegated Regulation
  **(EU) 2024/1364** (sites of 500 kW installed IT power or more report KPIs to
  the European database by 15 May for the previous year; a rating scheme
  amending it was proposed 21 September 2026: status writer must verify);
  **ISO/IEC 30134-2** (PUE), **30134-9** (WUE) and **EN 50600** are sold: quote
  only free summaries, named; **Climate Neutral Data Centre Pact** ("CNDCP
  Initiative 2025", https://www.climateneutraldatacentre.net: annual PUE 1.3 in
  cool and 1.4 in warm climates for new sites from 1 January 2025 at full
  capacity, existing sites by 1 January 2030; WUE targets "location and source
  sensitive": no 0.4 L/kWh was found, state none unless found in writing).
  **ASHRAE TC 9.9** "Thermal Guidelines" 5th edition (2021) is sold; secondary
  sources give recommended 18-27 °C and allowable A1 15-32, A2 10-35, A3 5-40,
  A4 5-45 °C, and disagree on class H1: writer must find a free ASHRAE page and
  quote only it.
- **European sites** (only what a page says): LUMI at CSC Kajaani (CSC pages
  give PUE about 1.04 without and 1.24 with heat reuse in one place, "below
  1.05" and 1.31 with 26.7 GWh of heat for 2023 in another; heat to Loiste's
  district network, about 20% of Kajaani's: writer must pick one dated CSC page
  per number); JUPITER (FZJ, https://www.fz-juelich.de/en/jsc/jupiter/tech; a
  modular datacentre of about 50 containers by Eviden, BullSequana XH3000 with
  warm water; inlet temperatures and power seen only in vendor and press pages:
  writer must verify on FZJ or JSC pages); Snellius at Digital Realty AMS17,
  Amsterdam Science Park, liquid cooling there per Digital Realty (2 December
  2026; writer must find a SURF page). Dutch context: Rijksoverheid, "Kabinet
  beperkt mogelijkheid tot vestiging hyperscale datacentra" (10 June 2022,
  https://www.rijksoverheid.nl/actueel/nieuws/2022/06/10/kabinet-beperkt-mogelijkheid-tot-vestiging-hyperscale-datacentra;
  over 10 ha and 70 MW); grid congestion (Netbeheer Nederland's capacity map),
  Amsterdam's own datacentre policy and the Dutch Data Center Association's
  yearly report: writer must verify all three.
- **Studies**: Backblaze, "What SMART Stats Tell Us About Hard Drives"
  (https://www.backblaze.com/blog/what-smart-stats-indicate-hard-drive-failures/,
  Andy Klein, 2016 by its image path: writer must verify the date): SMART 5,
  187, 188, 197, 198; "Failed drives with one or more of our five SMART stats
  greater than zero: 76.7%", operational drives 4.2%. Pinheiro, Weber and
  Barroso, "Failure Trends in a Large Disk Drive Population" (FAST 2007):
  "After the first scan error, drives are 39 times more likely to fail within
  60 days"; "over 56% of them have no count in any of the four strong SMART
  signals"; higher temperatures not associated with more failures in the low
  and middle ranges.
- **Safety**: Low Voltage Directive 2014/35/EU (context); Directive 2003/10/EC,
  Article 3 (lower action value 80 dB(A) and 135 dB(C) peak, upper 85 and 137,
  limit 87 and 140 counted after protection); IEC 60825-1 (laser classes;
  edition: writer must verify); EN 50110-1 and NEN 3140 (writer must verify
  editions and the Dutch roles); EN 15004 (gas suppression) and oxygen
  reduction (writer must find guidance); Directive 90/269/EEC (manual
  handling). Laptops: Lenovo's HMMs and user guides at download.lenovo.com
  (current guides: disable the built-in battery first; "Do not remove the base
  cover assembly when your computer is connected to ac power"); Acer's support
  pages give user manuals per model, service guides only for some older models:
  writer must verify for his models; never unofficial copies.

The source wins over this outline (say so in your report); "writer must verify"
marks what could not be confirmed here.

This is the fifth and last course of the stage "Infrastructure": what is in a
server, a rack and a hall, and working on it with your hands. Lean by title on
*How bits move* (bytes, endianness: every record here), *Fluent Linux* ("Asking
the kernel what is going on"), *Performance engineering* ("Memory bandwidth",
"The roofline"), *GPUs* ("More than one GPU in a machine" taught NVLink and
NVSwitch: lesson 2 is their power and plumbing), "Storage systems" ("Disks and
flash" taught NVMe and the SMART / Health fields: lesson 8 uses them as
evidence), "Networks and interconnects" (rates by generation, topologies,
"optical cables are dear and long": lesson 5 is the cable and transceiver
themselves) and "Operating a cluster": its "GPU health" decides what to DO with
an Xid or a throttling GPU, its "Failure" has the DRAM and disk field studies,
the Weibull and `fail-bathtub`, its "Capacity" used PUE and LUMI's numbers, its
"Metrics" has node_exporter's `hwmon` and `edac` collectors. Name them; repeat
none. The line: there a signal becomes a decision; here the hardware behind the
signal, the record's bytes, and the part to replace.

After this course he can say where a server's lanes and bandwidth run out;
follow power from grid to rail and say what a tripped feed does; size air or
coolant for a rack and fill one; choose a cable for a reach; walk Redfish, talk
IPMI and keep it off open networks; plan firmware updates and burn-in; read an
error record down to the slot; know what a site induction covers; and he has
written a toolkit that names the failing part in a fleet.

What is and is not on this machine (Ubuntu 26.04.1, kernel 7.0.0, AArch64,
checked 9 December 2026): a cloud virtual machine (QEMU `virt-7.2` under KVM;
Neoverse-N1, 2 cores, 1 socket, 1 NUMA node, 12 GB), no root, nothing may be
installed. Readable, shown as a VM's: `lscpu`, `/proc/cpuinfo`,
`/proc/meminfo`, `/sys/devices/system/node`, `cpu*/topology`, `cache/index*`;
`/sys/class/dmi/id/*` (vendor, "KVM Virtual Machine", BIOS date;
`product_serial`, `product_uuid`, `chassis_serial` give "Permission denied";
mask the cloud provider's name as `<cloud>`);
`/sys/firmware/dmi/tables/{DMI,smbios_entry_point}` exist at mode 0400 root;
`lsblk` (one 50 GB volume); `lspci -nn` and `-t` (QEMU host bridge, virtio GPU,
XHCI, 24 root ports), while `lspci -vv` prints `Capabilities: <access denied>`;
`/sys/bus/pci/devices/*/current_link_speed`, `current_link_width`, `max_link_*`
readable (root ports claim 16.0 GT/s at width 32: a virtual device's numbers)
and `aer_dev_correctable` (all 0); `/sys/class/thermal` has only cooling
devices (24 `PCIe_Port_Link_Speed_…`, the PCIe bandwidth controller, and 2
`Processor`); `/sys/class/hwmon` empty; `/sys/devices/system/edac/mc` with no
controller; no `/sys/devices/system/machinecheck` (x86 only), no
`/sys/class/powercap`; `fwupdmgr get-devices` works unprivileged (fwupd 2.1.6:
the VM and its volume); `mokutil --sb-state`: "This system doesn't support
Secure Boot"; `nvme version` 2.16, no device. Refused: `dmesg` ("read kernel
buffer failed: Operation not permitted"), `turbostat` (no build for this
kernel), `perf`. Absent: `dmidecode`, `lshw`, `ipmitool`, `ipmi_sim`,
`smartctl`, `sensors`, `stress-ng`, `memtester`, `fio`, `rasdaemon`, `numactl`,
QEMU, `nvidia-smi`. Python 3.14.4 standard library only (no `grequests`, so no
Mockup Server here); `curl`; Rust. Everything about real hardware, a BMC,
firmware, a laptop or a hall is written from the named documents, marked **not
run** in your report, its output described in words or shown as the document
shows it, never invented. Figures are models and say so; vendor numbers in them
are named as the vendor's.

Files are `crates/learn-content/src/datacentre/<file>.rs`; lesson ids
`datacentre.<name>`. Prefixes `srv-`, `hgx-`, `pwr-`, `cool-`, `rack-`, `bmc-`,
`fw-`, `herr-`, `hall-`: unused in `crates/learn-content/src` and all outlines.

The running example is the training cluster of the networks and storage
outlines made physical: **16 GPU nodes of 4 GPUs**, each the outline's model
server, stated once and used everywhere (the model's, not a product): two
sockets of 12 DDR5-6400 channels, four 700 W GPUs, four 400 Gb/s NICs, four
NVMe drives, four 2.6 kW PSUs at N+N, two on each of feeds A and B (5.2 kW
from one feed), about 4 kW at the wall under load (the model's; Lenovo's SR675
V3, LP1611, lists four 2 600 W supplies at N+N for four GPUs); in a
rented hall near Amsterdam whose air-cooled racks are limited to 20 kW (the
model's). Beside it, real products with their vendors' numbers: the DGX B300
(14.5 kW, 10U, 168 kg) and the GB200 NVL72 rack (about 120 kW, liquid). The
third is his `tp` (ThinkPad), `acer5` and `acer7` (Acers with Nvidia GPUs), as
operations named them.

## 1. server.rs · `datacentre.server` · prefix `srv-` · "Inside a server: board, CPUs, memory, drives, cards"

Cover: a server opened part by part against its block diagram: sockets, DIMM
slots, PCIe slots and risers, boot and NVMe drives, the NIC (OCP NIC 3.0 by
name: writer must verify), PSUs, fans, the BMC; 1U, 2U, 4U, sleds; memory:
channels, DIMMs per channel and why the top speed holds at one per channel
(AMD's 6400 against 6000 MT/s, settled by the writer), DDR5's two 32-bit
subchannels per DIMM (writer must verify a JEDEC or vendor summary), on-die ECC
against the side-band ECC of RDIMMs, which is what reports errors (lesson 8);
bandwidth = channels × 8 bytes × rate (DDR5-6400: 51.2 GB/s a channel, 614.4
GB/s for 12; MRDIMM 8800: 844.8 GB/s), against "The roofline" by name;
population rules from one named vendor guide (balanced channels, or bandwidth
and interleaving suffer); NUMA as Linux shows it (the VM's one node, real);
PCIe: lanes, GT/s and encoding (x16 a direction: Gen 3 15.75, Gen 4 31.5, Gen 5
63.0 GB/s with 128b/130b; Gen 6 64 GT/s PAM4 with FLITs, Gen 7 128 GT/s: from
PCI-SIG), a socket's lane budget (EPYC 9005: 128; 160 for two sockets, as lanes
also join the sockets), bifurcation, switches, retimers; CXL in a paragraph
(memory expanders; 4.0 at 128 GT/s); M.2, U.2, E1.S, E3.S (SNIA SFF numbers:
writer must verify); SMBIOS as the firmware's parts table (decoded in lesson
8). Show the VM's real output and what a VM hides.
Figures: `srv-dimms` (a two-socket board, 12 labelled slots a socket; he places
32 or 64 GB DIMMs, one or two per channel, at a speed; capacity, bandwidth a
socket, the speed the population allows by a stated rule, a warning for
unbalanced layouts; goals: 768 GB at full bandwidth; the capacity with a third
of the bandwidth lost); `srv-lanes` (the node's lane budget: four GPUs, four
NICs, four NVMe and a boot drive wired direct or through a PCIe switch he adds;
lanes used against 128 or 160, each device's bandwidth, and whether a
GPU-to-NIC path crosses the socket link; goals: everything at full width within
budget; a layout where every GPU's NIC sits behind the other socket);
`srv-numa` (threads he places, memory first-touch or interleaved; local and
remote accesses and bandwidth by a stated model; goal: the placement that
halves bandwidth with no code change); `srv-pcie` (generation, width, encoding;
raw and usable GB/s and the time to move a tensor; goal: the narrowest Gen 5
link moving 10 GB in under a second).
Calculations: bandwidth of a population; lanes for a node; x16 GB/s by
generation; why the VM's width 32 is no physical slot.
Run here: `lscpu`, `node0/meminfo`, `lspci -t`, `lspci -vv`'s refusal, the
sysfs link files, `/sys/class/dmi/id/*` with the denied serials.
Next: the server built around GPUs.

## 2. gpuserver.rs · `datacentre.gpuserver` · prefix `hgx-` · "Inside a GPU server"

Cover: when eight GPUs are the point and the CPUs serve them: the GPU baseboard
(NVIDIA's HGX; OCP's UBB with OAM modules, from the specification picked)
against PCIe cards; module power far beyond a slot's 75 W (PCI-SIG's slot limit
and the 12V-2x6 connector: writer must verify); NVLink and NVSwitch only by
name; the DGX B300 from its guide: one ConnectX-8 per GPU into the
rail-optimised network of "Topologies", BlueField-3s for storage and
management; power at N+N, 6 × 3.3 kW = 19.8 kW against 15 kW, and what booting
on three (9.9 kW) means (writer must quote the guide); the busbar version 45 kg
lighter; 14.5 kW in 1 500 CFM is a 17 K rise at 1.2 kg/m³ and 1 005 J/(kg K)
(stated air properties); the NVL72's eight 33 kW shelves at N+N (264 kW
installed, 132 kW usable against 120 kW), cold plates plus air; MGX as NVIDIA's
modular reference (writer must verify); what he can check from Linux
(`nvidia-smi topo -m`, `nvidia-smi -q`'s PCIe link generation and width,
current against maximum) and in the BMC (lesson 6).
Figures: `hgx-board` (a GPU tray as labelled boxes: baseboard, PCIe switches,
NICs, CPUs, drives, PSUs, fans; he presses one for its power and links, and
removes PSUs, fans or NICs; power in use, redundancy left, bandwidth lost;
goals: the most PSUs removed while N+N still holds its promise; the NIC whose
loss halves one GPU's network); `hgx-power` (a node's power by component for
idle, inference or training against the PSU budget at N+N and N+1, vendor
figures and the model's split labelled apart; goal: the load at which losing a
feed caps the GPUs); `hgx-tray` (the NVL72: trays, shelves, coolant; he fails
shelves and changes coolant flow; power left and cold-plate outlet temperature
by lesson 4's balance; goal: the most shelves lost with 120 kW still carried).
Calculations: N+N headroom; kelvin rise from CFM and kW; NVL72 usable power;
running-example nodes per 20 kW rack (four at 4 kW, not five).
Run here: nothing of a GPU.
Next: where the kilowatts come from.

## 3. power.rs · `datacentre.power` · prefix `pwr-` · "Power: from the grid to the rail"

Cover: the chain, each step with its job and loss: medium voltage (10 or 20 kV
in the Netherlands: writer must verify a Dutch grid operator's page) and the
site transformer; low-voltage switchboard; UPS (double conversion, batteries
for minutes because generators start), generators (HVO at some Dutch sites:
writer must verify); PDUs and rack feeds, single and three phase at 230/400 V
(√3 × 400 V × 32 A ≈ 22 kW at unity power factor: why racks have the limits
they have); the PSU, AC to 12 V or 48-54 V, its efficiency against load (80
PLUS; EU 2019/424 Annex II as the law for servers sold in the EU: quote it);
VRMs making about 0.8 V at hundreds of amperes; why 48 V (a quarter of the
current, a sixteenth of the I²R loss in the same conductor); ORv3's shelf and
busbar; redundancy N, N+1, 2N, A and B feeds from separate UPSs, and what a
tripped feed or lost PSU does at each level (lesson 2's machines by name);
selectivity in a sentence; measuring: PDU meters, the PSU over the BMC, RAPL
(`energy_uj` root-only since the PLATYPUS disclosure: writer must verify),
`nvidia-smi`, and why they never add up to the wall; PUE as ISO/IEC 30134-2
defines it (facility over IT energy, over a year) and what it does not see (PSU
and fan losses count as IT; heat reuse lowers no PUE, which is why LUMI has two
numbers: "Capacity" quoted them, give the definition only); ERF and WUE named;
the EU reporting rule over 500 kW; the CNDCP targets.
Figures: `pwr-chain` (grid to rail as labelled stages, each efficiency
adjustable in a stated range; watts lost per stage and the share reaching the
transistors; the model's default 0.99, 0.97, 0.995, 0.96, 0.90 gives 82.6%;
goals: the stage whose improvement is worth most; 80% end to end with one
change); `pwr-feeds` (a rack's PSUs on A and B from two UPSs, N, N+1 or 2N,
the model node's four PSUs at N+N among them; he
trips a breaker, fails a UPS, pulls a PSU; what stays up, what loses
redundancy, and whether the surviving feed overloads when the rack draws more
than half the two feeds' rating; goal: a rack that looks fine on both feeds and
goes dark when one trips); `pwr-curve` (efficiency against load from the 80
PLUS points, two PSUs sharing against one with the other in standby; goal: the
load below which standby saves energy); `pwr-pue` (IT load, cooling, UPS and
lighting losses, heat sold; PUE and energy reused; goal: a change that improves
the balance and worsens PUE).
Calculations: end-to-end efficiency; three-phase kW of a feed; current at 12 V
against 48 V for 1 kW and the loss ratio; PSUs for N+1 and 2N (the model
node's four PSUs at N+N); PUE from stated
meters.
Run here: nothing; the VM has no powercap. The lab measures his laptops.
Next: where the heat goes.

## 4. cooling.rs · `datacentre.cooling` · prefix `cool-` · "Cooling: air, liquid, and what limits density"

Cover: every watt of lesson 3 becomes heat; P = ṁ c_p ΔT worked for air (14.5
kW at ΔT 15 K: 0.80 m³/s, about 1 700 CFM) and water (120 kW at ΔT 10 K: 2.87
kg/s, about 172 L/min), and the volumetric heat-capacity ratio of water to air
(about 3 500, computed from stated properties); server fans, front to back, fan
curve against impedance, the fan laws (flow ∝ speed, pressure ∝ speed², power ∝
speed³: 20% more air costs 1.73 times the power); the hall: aisles,
containment, CRAH units, chilled water, free cooling (CSC's page for Kajaani;
Dutch hours only if a page states them); ASHRAE classes as warranty limits (the
DGX B300's 10-35 °C beside A2); recirculation and bypass; what limits air
(flow, fan power, noise: a few tens of kW a rack); liquid: rear-door
exchangers, cold plates with a CDU and the facility loop, warm water (JUPITER's
and the XH3000's temperatures only as FZJ or Eviden publish them), the heat
still left to air; immersion, single- and two-phase, from one named OCP
Advanced Cooling Solutions document (writer must verify); heat reuse (LUMI to
Loiste, JUPITER's campus as planned) and why warmer water is worth more; GPU
thermals are "GPU health"'s.
Figures: `cool-air` (one server: inlet temperature, heat and fan speed he sets;
flow, outlet temperature, fan power by the cube law against the model's
reference, a component limit; goals: the inlet at which fan power doubles to
hold the limit; the fan speed with the lowest total power that meets it);
`cool-aisle` (six racks, containment on or off, a blanking-panel gap;
recirculated share and hottest inlet by a stated mixing model; goal: one gap
that pushes a rack past A1's allowable inlet); `cool-loop` (CDU, flow, supply
temperature, rack heat; return temperature, liquid and air shares by a split he
picks, and whether the return water is usable for a stated district network;
goals: the flow that keeps 120 kW at ΔT 10 K; a supply temperature that makes
the heat reusable without a heat pump); `cool-density` (rack power from 5 to
150 kW against air, rear door, cold plate and immersion with the model's
limits; goal: where air stops and the first technology that carries the NVL72).
Calculations: airflow for a load and ΔT; coolant flow; fan power at a new
speed; ΔT from the DGX B300's CFM (17 K); the heat-capacity ratio.
Run here: `ls /sys/class/thermal /sys/class/hwmon` on the VM (no sensors), as
the reason the numbers are models.
Next: putting it in racks.

## 5. racks.rs · `datacentre.racks` · prefix `rack-` · "Racks, cabling and optics"

Cover: the 19-inch rack and EIA-310's rack unit (1.75 in, 44.45 mm; 42U is
1 866.9 mm; edition: writer must verify a free summary), depth, rails; OCP's
Open Rack V3 (21-inch bays, OU, lesson 3's busbar) and why hyperscalers chose
it; what limits a rack, in the order they bite: power, cooling, weight (a named
rack's static and rolling load ratings; a named hall's floor loading: writer
must verify), then space, so racks are half empty on purpose; patch panels,
top-of-rack against end-of-row, labels; copper: passive and active DAC, AOC,
and where each stops (a named vendor's cable guide against the IEEE 802.3 PMD);
form factors SFP28, QSFP28, QSFP-DD, OSFP (the MSAs, http://www.qsfp-dd.com and
https://osfpmsa.org: writer must verify current revisions and power classes)
and why OSFP is larger (an 800G module's heat); fibre: single-mode and
multimode, OM3, OM4, OM5, and reach by PMD (400GBASE-SR8 at least 100 m on OM4
and 70 m on OM3, IEEE 802.3cm; 400GBASE-DR4 and 800GBASE-DR8 at least 500 m:
writer must verify clauses); MPO with 8, 12 or 16 fibres and polarity methods
A, B, C (TIA-568 by name; writer must find a free primary or vendor
description), and why a mispolarised trunk links nothing; the optical budget:
launch power, sensitivity, loss per km, per connector and splice, margin; a
module's own monitoring (`ethtool -m`; SFF-8636 or CMIS by form factor: writer
must verify); fibre latency about 5 ns a metre (from a stated index).
Figures: `rack-fill` (a 42U rack with the model's 20 kW and 1 000 kg; he drags
in 1U and 2U servers, the running example's nodes, a DGX B300 by its vendor's
numbers, switches, a PDU; space, power, heat and weight bars, the first limit
named; goals: the most GPU nodes in the rack; a rack stopped by weight before
power); `rack-optic` (a link built from transceiver, fibre type and length,
connectors and splices; loss by a stated budget against the PMD's maximum
channel loss and reach; goal: the longest OM4 run with four connectors that
still works for SR8, and the fibre change that triples it); `rack-mpo` (a
12-fibre trunk between panels with type A or B cords and a polarity method;
which transmitter meets which receiver; goal: a working duplex link under
method B, and a wiring that lights a receiver from its own transmitter);
`rack-reach` (rate and distance against DAC, AOC, multimode, single-mode with
the model's power and relative price; goal: the cheapest medium in the rack,
across the row, to the next hall).
Calculations: units to millimetres; nodes per rack by each limit; a link's loss
budget; the fibre a reach needs; one-way latency of 100 m.
Run here: `ethtool -i` and `-m` on the VM's virtual NIC (writer must check what
it prints or refuses); the rest from documents.
Next: managing all this without walking to it.

## 6. bmc.rs · `datacentre.bmc` · prefix `bmc-` · "Remote management: BMC, IPMI, Redfish"

Cover: the BMC, a small computer with its own port, power and firmware, alive
on standby power (an ASPEED AST2600 is common: writer must find a vendor's
statement): power control, serial-over-LAN and KVM, virtual media, sensors, the
event log, firmware updates, inventory; the DGX B300's BMC on a DC-SCM module
(OCP's specification: writer must verify); IPMI 2.0: RMCP+ over UDP 623,
sessions and cipher suites; the SDR, whose full sensor records turn a raw byte
into degrees (y = (M x + B × 10^Bexp) × 10^Rexp, section 43); the SEL's 16-byte
records (record id, type 02h, timestamp, generator, sensor type and number,
event direction and type, three data bytes, section 32); FRU data; `ipmitool`
as he will type it (`-I lanplus`, `sensor`, `sdr list`, `sel elist`, `chassis
power status`, `sol activate`; version: writer must verify); why IPMI is unsafe
on any network he does not control: TA13-207A's list, and RAKP (CVE-2013-4786),
a flaw of the specification that no firmware fixes: anyone who reaches the port
can ask for a user's HMAC and guess offline; hence a separate management
network, unique strong passwords, cipher 0 off, IPMI over LAN off where Redfish
exists; Redfish: HTTPS and JSON from `/redfish/v1/`, links by `@odata.id`,
collections and members, `Systems`, `Chassis`, `Managers`, `UpdateService`,
`EventService`, sessions (`X-Auth-Token`) against basic authentication,
`ThermalSubsystem`/`Fans` and `PowerSubsystem`/`PowerSupplies` replacing the
old `Thermal` and `Power` (writer must verify the deprecation at 2026.2),
`Status` with `State` and `Health`, `LogServices`/`LogEntry`, versions in
`@odata.type`; OpenBMC and bmcweb in a paragraph. The lab's choice: **Redfish
Mockup Server 1.3.0** (BSD, maintained, unprivileged on 127.0.0.1) over a
2026.2 mockup, and **`ipmi_sim` 2.0.39** for IPMI on loopback; OpenBMC in QEMU
optional (closest to real, heavier); not the Interface Emulator (age). None
runs on this server: say so.
Figures: `bmc-walk` (the running example's node as a Redfish tree, every
resource with `@odata.id` and `@odata.type` from 2026.2; he follows links from
the root; a few lines of the current JSON; a failed fan and a PSU without input
hidden in it; goals: the failed fan in the fewest GETs; the PSU and the
`Health` that says so); `bmc-sdr` (a full sensor record's linearisation and a
raw byte he sets; value, thresholds and the event the SEL would record; goal:
the raw byte at which an inlet sensor crosses upper critical); `bmc-sel` (16
hex cells of a SEL record he presses to name; the decoded line beside it in
`ipmitool sel elist`'s shape as its documentation shows; goal: three records
decoded, one a correctable memory error with the DIMM in its data bytes as this
model's vendor encodes it); `bmc-rakp` (an IPMI session stepped: open session,
RAKP 1 to 4 and what each carries; toggles for cipher 0 and for an attacker who
reaches UDP 623; goal: the message an attacker needs to guess offline, and the
setting that stops cipher 0 but not that).
Calculations: GETs to a resource; a sensor's value; a SEL timestamp to a date
(little-endian seconds since 1970); hours an offline guesser needs for a stated
password space and rate (the model's).
Run here: nothing of a BMC; the lab's own standard-library tree may be shown
with real `curl` output.
Next: the software inside the hardware.

## 7. firmware.rs · `datacentre.firmware` · prefix `fw-` · "Firmware and burn-in"

Cover: everything has firmware (UEFI, BMC, NICs, drives, the GPU's VBIOS and
its own processors, PSUs, CPLDs), and versions drifting across a fleet are a
fault in themselves; updating: vendor tools, Redfish `UpdateService`
(`SimpleUpdate`, multipart push: DSP0266 1.25.0 by section), UEFI capsules
(`UpdateCapsule`, capsules on disk: UEFI 2.11 by section, writer must verify),
fwupd with the LVFS on Linux laptops and some servers (signed metadata, devices
by GUID, `get-devices` run here for real, `get-updates`, `update`; which of his
models the LVFS covers: Lenovo widely, Acer writer must verify); the safe
order: release notes, exact model and revision, AC power, never interrupt, one
machine first, keep the old image and know the rollback (dual-bank flash;
recovery jumpers); Secure Boot (PK, KEK, db, dbx; shim and MOK; `mokutil
--sb-state` run here) and measured boot (PCRs extended stage by stage,
attestation) at overview level; burn-in: the bathtub of "Failure" by name, not
redrawn; what each test finds (memtest86+, `memtester`, `stress-ng`, `fio` with
SMART before and after, a sustained GPU load, a sustained transfer); what to
record before and after; how long (a public vendor or site statement: writer
must find one, else say none was found); acceptance as a signed checklist per
node.
Figures: `fw-fleet` (16 nodes with BIOS, BMC, NIC and drive versions from a
seeded model and a compatibility rule from the model's "vendor"; he schedules
waves with a canary; nodes out, mismatches left, a bad version the canary
catches; goals: the target set everywhere in the fewest waves with the BMC
before the BIOS; a plan that bricks a node by its order); `fw-flash` (one
update as a state machine: download, verify signature, stage, write bank B,
switch, reboot, verify; power cut, bad image or an interrupted write injected
anywhere, for single- and dual-bank devices; goals: the failure that bricks
single-bank and is harmless on dual-bank; every failure recovered on
dual-bank); `fw-burnin` (tests and hours he picks against a stated population
of latent faults, each test's detection chance per hour the model's; faults
caught, node-hours, faults left; goals: the cheapest plan catching 90% of
memory and drive faults; the test without which GPU faults pass whatever the
hours); `fw-boot` (the chain firmware, shim, GRUB, kernel checked against db
and dbx, PCRs extended; he signs, revokes or swaps a stage; goal: a change that
still boots under Secure Boot but changes a PCR, so attestation fails).
Calculations: node-hours of a burn-in; waves for a fleet; faults expected
through a plan; a PCR after two extends of stated digests (SHA-256 of the
concatenation, computed in the test).
Run here: `fwupdmgr get-devices`, `mokutil --sb-state`; every update NOT RUN.
Next: when something breaks.

## 8. errors.rs · `datacentre.errors` · prefix `herr-` · "Reading hardware errors: memory, disks, GPUs"

Cover: from a symptom to a part and a slot. Memory: correctable and
uncorrectable, SECDED and what server memory adds (chipkill or SDDC: a whole
DRAM device lost and still corrected; one vendor's name for it, writer must
verify), patrol scrubbing, the machine-check architecture (banks of status
registers; x86's log entry; on ARM the RAS extension and firmware-first
reporting through APEI/GHES, a sentence each), EDAC (`mc*/dimm*/dimm_ce_count`,
`dimm_label`, `dimm_location`, the documented lines) and rasdaemon (`ras-mc-ctl
--summary`, `--errors`: verify in v1.0.1); from address or channel to the
physical slot, where SMBIOS type 17's Device Locator meets the silkscreen, and
why a wrong label sends a technician to the wrong DIMM; the policy: replace a
DIMM whose correctable errors climb past a threshold a day before it goes
uncorrectable (the studies are "Failure"'s: cite by name), page offlining in a
sentence. Disks: SATA SMART 5, 187, 188, 197, 198 and raw values; the NVMe
health fields as "Disks and flash" taught them, read as evidence (spare against
threshold, percentage used, media errors, critical warning bits); what SMART
predicts and what it cannot (Backblaze's 76.7% against 4.2%; Pinheiro's 39
times and 56%): a rising count is a reason to act, a clean one no promise.
PCIe: AER correctable and uncorrectable counts (`aer_dev_correctable`, real
here), a link trained below capability (`current_link_*` against `max_link_*`)
as the sign of a mis-seated card, riser or cable. GPUs: the records beside the
Xid that "GPU health" acts on: `nvidia-smi -q`'s ECC counts, retired pages or
row remapping (which GPUs have which, from NVIDIA's documentation), its PCIe
section, a GPU fallen off the bus (Xid 79 by name) seen in `lspci` as gone or
reading all FFs. One event appears in kernel log, SEL and Redfish `LogEntry`,
with clocks that disagree.
Figures: `herr-dimm` (correctable errors a day over 60 days from a seeded model
of a healthy DIMM, a weak cell and a failing device; threshold and window he
sets; when each is replaced and whether a UE came first; goals: a rule that
replaces the failing DIMM before its first UE and never the healthy one; why
"any CE" fails); `herr-edac` (eight log lines in the documented shapes with
their sysfs counters; he maps each to socket, channel and slot through a type
17 table beside it; goal: the slot to open, and the line whose label disagrees
with the table); `herr-smart` (a drive's attributes over months, SATA or NVMe,
from a seeded model; a policy of three rules he writes; failures caught and
healthy drives pulled; goal: more than half caught with under 5% healthy
pulled, and why none catches all); `herr-pcie` (a node's devices with max and
current speed and width and AER counts; he reseats, swaps a riser, moves a
card; goal: the card trained at x8 Gen 4 instead of x16 Gen 5, and the
bandwidth it lost).
Calculations: CE rate against a threshold; slot from channel and index; spare
used from log bytes; bandwidth lost by a down-trained link; the most a SMART
rule can catch by the studies' numbers.
Run here: `ls -R /sys/devices/system/edac`, the PCIe link and AER files,
`dmesg`'s refusal; `rasdaemon`, `smartctl`, `nvme`, `nvidia-smi` NOT RUN.
Next: the hall itself.

## 9. safety.rs · `datacentre.safety` · prefix `hall-` · "Working safely in a hall"

Cover: say in the first step that this lesson is awareness, what a site
induction will cover and why, and NOT a qualification: nobody works on an
installation, lifts equipment or enters a hall on the strength of a lesson.
Access: escorted until inducted, badges, mantraps, logs, and why (lesson 6's
management network is in that room). Electricity: what is present (230/400 V
AC, the 48-54 V busbar at high current, stored energy in UPS batteries and
capacitors); the LVD as the rule for products, EN 50110-1 and NEN 3140 for work
and the roles a Dutch site assigns (writer must verify); lock-out/tag-out as a
sequence (notify, isolate, lock, tag, verify absent, work, restore); arc flash
at overview level and why only qualified people open panels; hot-swap only what
the vendor's guide allows (PSUs, fans). Lifting: the DGX B300 at 168 kg needs a
lift and a team per its guide (writer must quote it); manual-handling rules;
rails rated for the load. Rack tipping: anti-tip feet, load bottom up, one
device out at a time. Optics: IEC 60825-1 classes; most transceivers Class 1,
but never look into a fibre or an MPO end; use a meter and an inspection scope.
Heat and noise: hot-aisle temperatures from lesson 4; noise against 2003/10/EC
(writer must find a measured hall level from a public source, else say none),
hearing protection. Fire: aspirating detection by name, inert-gas or chemical
suppression (EN 15004; the end of 3M's Novec 1230: writer must verify),
oxygen-reduction rooms and the rules for entering one (writer must find Dutch
or German guidance), what the alarm means for a person inside. Liquid leaks and
quick disconnects; ESD; change windows, method statements, two-person rules,
RMA with drives wiped or destroyed.
Figures: `hall-loto` (an isolation as steps he orders on a model PDU and rack,
with possible mistakes: the forgotten B feed, the skipped verification, the
UPS's stored energy; goals: a sequence that leaves nothing live; the omission
that keeps the rack powered through its second feed); `hall-tip` (a rack with
devices at heights and weights, feet on or off, one device out on rails; centre
of gravity by a stated model; goals: the heaviest device that may be extended
at the top with feet off; a loading order that keeps it safe with them on);
`hall-noise` (hours per zone at the model's levels, protection with a stated
attenuation; daily exposure L_EX,8h by the directive's formula against 80, 85,
87 dB(A); goal: the longest unprotected stay in a hot aisle under the lower
action value); `hall-gas` (an oxygen-reduced room or a gas release with its
hold time, and who may enter when by rules the figure states as its model;
goal: the state that requires leaving at once).
Calculations: daily exposure from levels and hours (logarithmic sum); moment
about the tipping edge; persons needed by a stated handling limit.
Run here: nothing.
Next: the lab, on his own machines.

## Lab. lab.rs · `datacentre.lab` · "Your own machines: inventory, power, burn-in and a BMC on loopback"

(Follow `brief-lab-data.md`.) Material: `learn/labs/datacentre/`: `rfserve.py`
(standard library, serves a small Redfish tree on 127.0.0.1), the tree as JSON
written to the 2026.2 schemas, `rfwalk.py`, `sel.bin` (a few SEL records built
from section 32) with `sel.py`, an opening checklist, a README. The map's build
title names lab and build together, as in operations: the lab has the title
above, the build keeps the map's.

Part one, on the server, run here by you: (1) the VM's description: `lscpu`,
`/sys/devices/system/node`, `/sys/class/dmi/id/*` with the denied serials, `ls
-l /sys/firmware/dmi/tables` and why the raw table is root's, `lspci -t`,
`lspci -vv`'s refusal, `lsblk`; questions on what a VM hides. (2) PCIe from
sysfs: speed, width and AER counters for every device in a one-line loop;
predict what a mis-seated card would show. (3) `fwupdmgr get-devices` and
`mokutil --sb-state` (nothing else of fwupd: `refresh` downloads). (4) Redfish:
start `rfserve.py` (pid captured, killed at the end), `curl -s
http://127.0.0.1:<port>/redfish/v1/ | python3 -m json.tool`, follow `@odata.id`
by hand to the fans and PSUs, predict the failed fan from `Status` before
reading it; then `rfwalk.py` lists every resource not `OK`. (5) `xxd sel.bin`;
decode the first 16 bytes on paper (little-endian timestamp), then `sel.py`.

Part two, on his laptops with root: every task **NOT RUN**, from the named
documentation, output described in words; the first text step says his run is
the test of this lab, that each laptop reports differently and he notes what
differs, and that laptops have no BMC, one power supply and usually no ECC
(writer must verify typical ThinkPad and Acer models; "check yours": `dmidecode
-t 16`'s Error Correction Type, a controller in `/sys/devices/system/edac/mc`).
(7) Inventory: `sudo dmidecode -t 0,1,4,17`, `sudo lshw -short`, `sudo lspci
-vv` (`LnkCap` against `LnkSta` for the GPU and NVMe), `lsusb`, `nvidia-smi
-q`, `sudo nvme smart-log /dev/nvme0`, `sudo smartctl -a`, `sensors`; a table
per laptop (cores, memory slots or soldered, GPU link trained against capable,
NVMe spare and percentage used). (8) Power: a plug-in meter at the wall if he
has one (idle, CPU load, GPU load) against RAPL (`sudo turbostat --quiet --show
PkgWatt`, or `energy_uj` read twice as root; AMD support: writer must verify)
and `nvidia-smi --query-gpu=power.draw --format=csv`; why they do not add up.
(9) Burn-in inside limits he sets, on AC, on a hard surface, `sensors` and
`nvidia-smi` watched in a second terminal: `stress-ng --cpu` with `--timeout`,
`memtester` well under free memory, `fio` on a file in his home (never a raw
device), a GPU load (the GPUs course's program), each stopped at once past the
vendor's stated limit; memtest86+ from USB optional overnight; SMART and EDAC
before and after. (10) Firmware: `fwupdmgr get-devices`, `refresh`,
`get-updates`; first a text step: flashing can brick a machine; only an update
for the exact model and revision, notes read, AC connected, battery charged;
the update is OPTIONAL and his decision, the lab complete without it; its
effect on PCRs and TPM-sealed disk keys (writer must verify). (11) Opening one
laptop, OPTIONAL: only with the maker's manual for the exact model (Lenovo's
HMM; for Acer what its support page offers, and no guide means no opening),
warranty read, ESD precautions, AC unplugged, the built-in battery disabled or
disconnected first as the manual says, no interlock defeated; find memory, NVMe
and fans against `dmidecode`'s Device Locator. (12) A BMC on loopback: a
virtual environment with the Redfish Mockup Server 1.3.0 serving
`public-rackmount1` from Redfish-Publications 2026.2, walked by `rfwalk.py` and
later his Rust client; `ipmi_sim` with `lan.conf` and `ipmisim1.emu`, then
`ipmitool -I lanplus -U ipmiusr -P test -p 9001 -H localhost mc info`, `sdr
list` (empty until the SDRs are copied in, as its README shows), `sel list`;
OpenBMC in QEMU optional. (13) Put back, and a last SMART and EDAC reading.
Next: the build.

## Build. build.rs · "Diagnose and repair your own machines"

(Follow `brief-build-data.md`.) Starter `learn/builds/hw-doctor/`, reference
`learn/builds/.reference/hw-doctor/`, build id `hwdoc` (unused in
`learn/builds/` and every outline). Standard library only, no `unsafe`, no
dependencies; about 1 200 lines for him. Opening, flashing and stressing
machines need root and hands and cannot be graded: they are the lab. The graded
core is a diagnosis toolkit over a simulated fleet that decodes the real
formats from their specifications.

The starter GIVES, complete, tested and marked as given (as `table-log` gave
its JSON): (a) a small JSON module; (b) a **simulated fleet**, seeded, of 24
servers of the running example's model, each exposing: a Redfish tree following
DSP8010 2026.2 (Systems, Chassis with Fans and PowerSupplies, Memory,
PCIeDevices, Drives, Managers, FirmwareInventory, LogEntry), served through a
trait and, in milestone 8, over HTTP/1.1 on 127.0.0.1; an SDR repository of
full sensor records and a SEL laid out as IPMI 2.0 sections 43 and 32 describe
(the README says which fields are kept and that OEM bytes are the model's);
SMBIOS tables as bytes per DSP0134 3.10.0 (types 0, 1, 4, 16, 17, 19, 127); a
kernel log with EDAC and machine-check lines in the shapes `RAS/main.rst`
documents, and PCIe link and AER attributes as sysfs gives them; NVMe SMART /
Health pages as 512 bytes per NVMe 2.4; `nvidia-smi -q`-like GPU state and Xid
lines in the shapes NVIDIA's "Xid Errors" page shows (pinned by operations);
healthy servers with noise (a few CEs, a hot day, a missed reading) so naive
rules misfire; and (c) a **fault planter** placing on seeded servers: a DIMM
with climbing CEs; a failed fan with a rising inlet-to-outlet delta; a PSU
without input, so redundancy is lost; a drive with media errors and falling
spare; a GPU off the bus (gone from the PCIe tree, an Xid 79 line, `State`
absent in Redfish); a firmware version behind the fleet's; a card trained at
lower width or speed than it can (a mis-seated cable or riser).

Milestones:
1. SMBIOS: find and check `_SM3_` (checksum, table length), walk structures by
   Length and double null, decode types 0, 1, 4, 17 (strings by index, type
   17's Extended Size and its MB/KB bit); typed errors for truncated tables,
   never a panic; bytes worked in the tests' comments;
2. IPMI: SEL event records and full sensor records with linearisation (signed
   fields as the specification says) and thresholds;
3. NVMe health: critical-warning bits, kelvin to °C, spare and threshold,
   percentage used, 128-bit little-endian counters, data units of 1 000 × 512
   bytes; typed errors for short pages;
4. kernel lines: EDAC CE/UE and machine-check summaries to typed events with
   controller, channel and label, mapped to a DIMM through milestone 1's Device
   Locator; PCIe readings to "trained below capability" and AER counts;
5. Redfish client: walk from `/redfish/v1/` by `@odata.id` only (a test serves
   unconventional ids), read `@odata.type` versions, collect every `Health` not
   `OK`, follow `LogServices`, count GETs, never fetch twice;
6. diagnosis: findings per server naming part, slot, bay or id and the evidence
   records; tests run 20 seeds with every planted fault: each found on the
   right server and slot, no healthy server accused, two faults on one server
   handled; a test refuses code that reads the planter's state;
7. the fleet view: firmware compared across the fleet, and a report sorted by
   urgency with actions (replace DIMM in slot …, reseat card in slot …, replace
   PSU …, drain and return GPU …) in a format the README fixes;
8. the real thing: Redfish over HTTP/1.1 with `std::net::TcpStream` (GET,
   `Content-Length` and chunked, a timeout, basic or session authentication);
   one test serves the tree from a thread on 127.0.0.1 and skips with one clear
   line if it cannot bind; an optional part, NOT graded and NOT RUN by the
   writer: his laptops' real data read as root (`sudo cat
   /sys/firmware/dmi/tables/DMI > dmi.bin`; the NVMe log with `nvme get-log
   --log-id=2 --log-len=512 --raw-binary`: writer must verify the options in
   nvme-cli 2.16) decoded and compared with `dmidecode` and `nvme smart-log`,
   and his client against the lab's Mockup Server.

IPMI's tables go in the README only as Intel's terms allow (else in its own
words with section numbers); SMBIOS, Redfish, NVMe and the kernel's documents
are quotable with attribution. Tests deterministic apart from milestone 8's
loopback; the reference suite well under a minute on two shared cores. Measures
(he predicts first): GETs against a client that fetches every link; findings,
misses and false accusations over 100 seeds against a naive rule set (any CE,
any SMART count, any warning); records decoded a second.

The map's description promises what tests cannot grade; change it in `map.rs`
to: "Your own hardware diagnosis toolkit: SMBIOS, IPMI and NVMe health records
decoded from their specifications, a Redfish client, and a diagnosis that names
the failing part and slot in a simulated fleet; then your own laptops
inventoried, measured and burned in." The title stays "Diagnose and repair your
own machines": the lab carries the hands-on work, as the operations lab carries
its build's provisioning.
