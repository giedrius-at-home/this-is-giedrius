# hw-doctor

The build of the course *Datacentre and hardware*: a hardware diagnosis
toolkit, written from the documents, that names the failing part and
its slot in a fleet of servers without accusing a healthy one.

- **SMBIOS**: the entry point and structure table a machine describes
  itself in, by DMTF's DSP0134 3.10.0.
- **IPMI**: the BMC's sensor data records, converted with their signed
  factors, and its system event log.
- **NVMe**: the SMART / Health Information log page, 512 bytes with
  128-bit counters.
- **The kernel's lines**: EDAC memory errors mapped to a slot, machine
  check status words, NVIDIA's Xids, and the PCIe link files in sysfs.
- **Redfish**: a client that reads a whole service by following its
  links, never by guessing a path.
- **A diagnosis** that turns it all into one line of work per failing
  part, and a fleet report with the firmware that has drifted.
- **HTTP/1.1** over a `TcpStream`, written by you, so that the Redfish
  client can talk to a real service.
- **Part two, optional**: your own laptops' SMBIOS table and NVMe log,
  decoded by your code beside `dmidecode` and `nvme smart-log`.

This folder is the starter. The modules you write hold their whole
public interface with its documentation, and every body is a `todo!`.
The tests in `tests/` are the specification. There are no dependencies,
and the crate forbids `unsafe`. Your part is about 1 200 lines, in eight
modules; the rest is given.

## Start

Copy the folder into a repository of your own, then run the first
milestone's tests:

```bash
mkdir -p ~/code && cp -r learn/builds/hw-doctor ~/code/hw-doctor
cd ~/code/hw-doctor && git init && cargo test --test m1_smbios
```

The course built and tested it with Rust 1.99.1; the let chains in the
given code need 1.88 or later.

Every test fails at a `todo!`. Open `src/smbios.rs` beside
`tests/m1_smbios.rs` and make them pass one at a time; then the next
milestone. A milestone is done when its tests pass and all the earlier
ones still do.

What is given, complete and tested, marked `GIVEN` at its top:

| Module | What it is |
|---|---|
| `json` | a small JSON parser and writer, for Redfish |
| `rng` | the seeded generator the fleet is drawn from |
| `model` | the course's model server: its slots, sensors, thresholds and names, as a vendor's manual would list them |
| `transport` | how a Redfish client asks for a resource, so the same client runs on the fleet's trees and on a socket |
| `fleet` | 24 servers, each with its SMBIOS table, sensor records, event log, kernel log, PCIe files, NVMe pages, `nvidia-smi` states and Redfish tree, in the real formats |
| `faults` | the planter, which breaks seven parts in every fleet, and the score of a diagnosis against it |
| `server` | a Redfish service over HTTP/1.1 on 127.0.0.1, for milestone 8 |
| `main.rs` | the program that takes the measurements and decodes your own files |

Yours to write, one milestone each: `smbios`, `ipmi`, `nvme`, `kernel`,
`redfish`, `diagnose`, `report` and `http`.

## The rules

1. **Write it yourself.** Do not copy from dmidecode, ipmitool,
   nvme-cli, the kernel, a Redfish library or any other code, and do
   not have an assistant write it. Ask for an explanation of an error
   or a piece of Rust as you would ask a colleague.
2. **The tests are the specification.** Do not change them.
3. **Predict, then measure.** Write down each number you expect, and
   why, before you run `hwdoc measure`, and record both on the build's
   page.
4. **Publish it** with a README of your own (see the end).

## The model fleet

Every fleet is drawn from a seed, so a failing test fails the same way
every time. The servers are the course's model: two sockets of 12
memory channels each (letters A to L, two DIMMs a channel, 48 DIMMs of
64 GiB), six fans, four supplies on two feeds, four NVMe bays, four
NICs and four GPUs, each GPU on a riser. `src/model.rs` lists every
name, address and sensor number.

The planter breaks seven parts in each fleet, on six servers, one of
them with two faults: a DIMM failing (uncorrectable errors, or
corrected ones spreading over many pages), a fan stopped, a supply
without input, a drive wearing out, a GPU fallen off the bus, firmware
left behind, and a link degraded by its riser or by a loose card. The
firmware fault never falls on the canary, which runs a newer BIOS
(2.10.0) on purpose.

The healthy servers are not spotless. That is the point of the build.
Any of them may carry:

- a few stray corrected memory errors, sometimes with the labels file
  naming the neighbouring DIMM;
- a weak cell: a hundred or more corrected errors, all in one page;
- an error the driver could not place (`unknown memory`);
- a hot day: the inlet past its upper non-critical threshold of 35
  degrees, in the event log;
- a fan reading the BMC missed;
- a supply that lost its input for a few seconds and got it back;
- a drive with a media error or two, long ago;
- an idle GPU whose link has dropped to 2.5 GT/s at full width, as
  PCIe power management does.

A rule that fires on any of these accuses a good part.

## The formats, and where each is from

Each was read at the version named here. Where the course could not
read a document, it says so.

- **SMBIOS**: DMTF DSP0134 3.10.0, read in full. The 64-bit entry point
  (`_SM3_`, section 5.2.2, Table 2), the structure header and its
  strings (sections 6.1.2 and 6.1.3, Table 3), and types 0, 1, 4, 16,
  17 and 19, with type 17's Extended Size in section 7.18.5. Only the 64-bit
  entry point is decoded: the 32-bit `_SM_` one is older.
- **IPMI**: Intel's *IPMI v2.0 rev. 1.1* specification is a page that
  refused the course's reader, so the record layouts here are taken
  from ipmitool's source at tag `IPMITOOL_1_8_19` (`ipmi_sdr.h`,
  `ipmi_sel.h`, `ipmi_sdr.c`), and described in the course's own
  words. The only section numbers given are those ipmitool's comments
  cite: Table 43-1 (the full sensor record), Table 43-15 (the unit
  codes), Table 42-2 (the threshold event offsets: even going low, odd
  going high), Table 42-3 (the sensor type codes and their
  sensor-specific offsets) and Table 29-6 (event data 1). Of the full
  sensor record the decoder keeps the sensor number, type and event
  type, the units, the linearization, M, B, the exponents, the analog
  data format, the readable threshold mask, the six thresholds and the
  name; of the event log, the record id and type, the timestamp, the
  generator, the sensor type and number, the direction, the event
  type and the three data bytes. The OEM records' bytes are the
  vendor's; the model's are its own.
- **NVMe**: the SMART / Health Information log page as Linux v7.0's
  `include/linux/nvme.h` declares it (`struct nvme_smart_log`), with
  the data unit of 1 000 × 512 bytes that nvme-cli v2.16 prints by. The
  NVMe Base Specification itself was not the document read.
- **EDAC**: the format strings of `drivers/edac/edac_mc.c` in Linux
  v7.0, `"%d CE %s%son %s (%s page:0x%lx offset:0x%lx grain:%ld
  syndrome:0x%lx%s%s)\n"` for a corrected error and `"%d UE %s%son %s
  (%s page:0x%lx offset:0x%lx grain:%ld%s%s)\n"` for an uncorrected
  one, each after the prefix `"EDAC MC%d: "` that `edac_mc_printk`
  (`edac_mc.h`) puts first.
- **Machine checks**: the status word's bits as the errors lesson gives
  them, with `arch/x86/kernel/cpu/mce/core.c` of Linux v7.0 for the
  lines. The fleet logs a corrected memory error both as an EDAC line
  and as a machine check, to teach the two side by side; a real kernel
  prints the machine check of an error that EDAC or its corrected-error
  collector has handled only when booted with `mce=print_all`
  (`__print_mce` runs `if (mca_cfg.print_all || !(err->m.kflags))`).
- **PCIe links**: the sysfs files `current_link_speed`,
  `max_link_speed`, `current_link_width` and `max_link_width` as Linux
  v7.0's `drivers/pci/pci-sysfs.c` writes them (the strings from
  `pci_speed_string` in `drivers/pci/probe.c`), and
  `aer_dev_correctable` as `drivers/pci/pcie/aer.c` writes it (its ABI
  page's sample shows older names). A width of 255 is the kernel's
  "unknown" (`PCIE_LNK_WIDTH_UNKNOWN`), not a link to compare. The
  kernel's own line about a slow link names the device that limits it,
  usually the port above the card, as the errors lesson's example does.
- **Xid**: NVIDIA's driver line `NVRM: Xid (PCI:0000:9c:00): 79, ...`,
  as the operations course's GPU health lesson gives it; NVIDIA shows
  the address both after `PCI:` and bare, so the fleet writes both. Xid
  79 is "GPU has fallen off the bus".
- **Redfish**: DMTF DSP0266 1.25.0 and the 2026.2 schema bundle: links
  are `@odata.id`, a part's health is its own `Status.Health`, and
  `HealthRollup` is its children's. A long collection comes in pages,
  each but the last with a `Members@odata.nextLink` to the next
  (clauses 7.2.2 and 9.6.12; the link is opaque, so follow it as
  given), and the model's event log does. `/redfish/v1` is the root
  `/redfish/v1/` (clause 6.7, Table 5).
- **HTTP**: RFC 9112 for the message, RFC 9110 for interim (1xx)
  responses, RFC 4648 for base64 and RFC 7617 for Basic
  authentication. The client follows RFC 9112's body rules: chunked
  last in `Transfer-Encoding` means chunked, any other coding last
  means the body runs to the close (6.3); `Content-Length` and chunk
  sizes are digits only, and two different lengths are an error, while
  a list of one repeated value is that value; a folded header line is
  joined with a space (5.2); `Transfer-Encoding` in an HTTP/1.0
  response is an error (6.1). After a response with both
  `Transfer-Encoding` and `Content-Length` it closes the connection.

## Where it is simpler than the real thing

- **A model, not a vendor.** A real board's channel letters, sensor
  numbers and labels come from its own manual and tables; here they
  come from `src/model.rs`.
- **Linear sensors only.** Sensors whose linearization is not linear
  are left unconverted.
- **Plain HTTP on 127.0.0.1.** A real BMC speaks HTTPS. The bytes of
  HTTP/1.1 inside TLS are the same.
- **One day of logs.** The rules count errors over the day the fleet
  was collected.
- **No IPMI over the network.** The sensor records and the event log
  arrive as bytes, as `ipmitool sdr dump` and a saved SEL would give
  them; RMCP+ is not part of the build.

## The milestones

Each command is run from the crate's folder.

| | Module | Command |
|---|---|---|
| 1 | `smbios` | `cargo test --test m1_smbios` |
| 2 | `ipmi` | `cargo test --test m2_ipmi` |
| 3 | `nvme` | `cargo test --test m3_nvme` |
| 4 | `kernel` | `cargo test --test m4_kernel` |
| 5 | `redfish` | `cargo test --test m5_redfish` |
| 6 | `diagnose` | `cargo test --test m6_diagnosis` |
| 7 | `report` | `cargo test --test m7_fleet` |
| 8 | `http` | `cargo test --test m8_http` |

The diagnosis rules of milestone 6 are the course's teaching rules, not
a vendor's:

- **DIMM**: any uncorrectable error; or 100 or more corrected errors in
  the day over at least 10 distinct pages; or Redfish says its health
  is not `OK` (`Critical` counts as uncorrectable errors, to replace
  now; anything else, such as `Warning`, as corrected errors spreading,
  to replace soon). The slot comes from the error's place (controller, row,
  channel), found among the SMBIOS Device Locators, never from the
  label. A place the table does not list is reported as unreadable.
- **Fan**: its reading at or past a critical threshold, or Redfish not
  `OK`. A missing reading is unreadable, not a fault.
- **Supply**: Redfish's `LineInputStatus` not `Normal`, or the last
  "AC lost" event of the SEL still asserted.
- **Drive**: a critical warning of spare, reliability or read-only;
  spare below its threshold; or 10 media errors or more.
- **GPU**: an Xid 79, a GPU gone from the PCIe bus, or Redfish's
  `State` of `Absent`.
- **Link**: narrower than its maximum, or slower than its maximum when
  the GPU is not idle (`nvidia-smi` at P8 or above). A slow link, or 100
  corrected AER errors or more, points at the riser; a narrow one at
  the card's seating.

## How the tests are written

They are deterministic: every fleet comes from its seed, and the only
thing that is not is milestone 8's socket. Those tests bind 127.0.0.1,
and fail where they cannot. In a sandbox that forbids it, set
`HWDOC_ALLOW_NO_SOCKET=1` and they pass, each printing one line that
says it skipped and how many have so far (see them with
`cargo test --test m8_http -- --nocapture`); then milestone 8 is not
tested. The course's own runs, and its CI, bind and run them all.

The decoders are tested on the documents' own examples, on bytes worked
by hand in the tests' comments, on the model fleet, and on the cases a
decoder gets wrong: a checksum over a fixed length, a string counted
from zero, a negative M, a timestamp read the wrong way round, a
128-bit counter cut to 64, a speed compared as text, a crawl that
fetches a resource twice. Every cut of a table short of its end must
be an error, never a panic.

The diagnosis is graded against the planter on 20 seeded fleets
(milestone 6) and 20 more (milestone 7): every fault on the right
server and part, and nothing else. A test reads `src/diagnose.rs` and
`src/report.rs` and fails if they look at the planter.

## The report

`report` turns the diagnoses into lines, sorted by urgency, then
server, then part. The reference's `hwdoc report 1`:

```text
[NOW] node13: replace fan Fan6
[NOW] node21: drain and return GPU in slot GPU1
[NOW] node24: restore input to PSU2: check its feed, then the supply
[SOON] node02: replace DIMM in slot CPU2_DIMM_D1
[SOON] node08: copy off and replace drive in Bay 2
[SOON] node14: swap the riser of slot GPU2
[PLAN] node21: update NVMe from 1.2.4 to 1.3.0
```

What could not be read follows, one line each, as
`[UNREAD] node05: Fan3 has no reading`.

`NOW` is a part that has failed (an uncorrectable error, a fan, a
supply, a GPU), `SOON` one that is failing, `PLAN` firmware. The
fleet's firmware version is the most common one, the newest on a tie,
and only a server behind it is reported.

## The program

`src/main.rs` is given; it stands on your library.

```bash
cargo build --release && alias hwdoc=target/release/hwdoc
```

```text
hwdoc measure            the three measurements
hwdoc measure decode     the decoding rate, once milestones 1 to 3 pass
hwdoc measure requests   the crawl's requests, once milestone 5 passes
hwdoc measure found      found and accused, once milestones 1 to 7 pass
hwdoc report SEED        the report for fleet SEED
hwdoc smbios EP TABLE    decode a saved entry point and table
hwdoc nvme PAGE          decode a saved SMART log page
hwdoc links              this machine's PCIe links, from sysfs
```

## What to measure

Record these on the build's page, each beside the number you predicted.
Each can be taken as soon as the milestones it stands on pass, and not
before: the program stops at the first `todo!` it meets. `hwdoc measure
decode` needs milestones 1 to 3 (it decodes SMBIOS, SDR, SEL and NVMe
bytes), `hwdoc measure requests` milestone 5 (the crawl), and `hwdoc
measure found` all of 1 to 7 (the diagnosis and the report).
`hwdoc measure` alone runs the three in that order.

The numbers below are the course's, from the reference solution on a
2-core Arm server (Neoverse-N1, Linux 7.0), release build, two runs.
Yours will differ in the rate; the counts should not.

```bash
hwdoc measure
```

```text
decoded 2226005 records in 1283 rounds: 2224793 records a second
requests for one server's tree (101 resources): yours 101, a crawl without a list of what it read 185
over 100 fleets, 700 planted faults: yours found 700, missed 0, accused 0 healthy; naive rules found 656, missed 44, accused 8911 healthy
```

A second run, `hwdoc measure decode` alone while the server was busy
compiling, decoded 1 922 546 records a second; the counts were the
same.

**1. Requests.** The tree of one server has 101 resources, and
a crawl that keeps a list of what it has read makes one GET for each.
A crawl that remembers only the path it took to a resource reads a
resource again whenever a second link leads to it: a chassis that
lists its drives, a system that lists its storage, which lists the
same drives. Predict the second number from the tree's shape before
you run it.

**2. Found and accused.** 100 fleets, 700 planted faults. The naive
rules (in `src/main.rs`) replace the DIMM an EDAC line's label names on
any error, a fan that is not at `OK` or has no reading, a supply on any
"AC lost" event, a drive with any warning, media error or error log
entry, a GPU on any Xid, and a card on any drop in width or speed,
idle or not. Count, from the noise listed
above, how many good parts each rule should accuse per fleet, and
compare. The naive rules miss 44: the failing DIMMs whose labels file
names the neighbour, about four in ten. They replace the neighbour
instead.

**3. Decoding rate.** Records a second over a whole fleet: SMBIOS
structures, sensor records, event records and NVMe pages. Predict it
from the sizes, then look at what the decoders allocate.

## Part two: your own machines (optional, not graded)

Not tested, and the course has NOT RUN these commands: they need root
on your own laptop, and the course's server has none of these files to
read. Reading `/sys/firmware/dmi/tables` needs root; save the files
once, then decode them as yourself. The shell, not `sudo`, opens the
files after `>`, so they are already yours.

`ep.bin` and `dmi.bin` hold your machine's serial number, its UUID,
its DIMMs' serial numbers and any asset tags. Keep them out of every
repository: the starter's `.gitignore` already leaves out `*.bin`, and
do not paste any of those numbers into your write-up. The NVMe SMART
page holds no serial number (the controller's Identify data does), but
it is ignored with the rest.

```bash
sudo cat /sys/firmware/dmi/tables/smbios_entry_point > ep.bin
sudo cat /sys/firmware/dmi/tables/DMI > dmi.bin
hwdoc smbios ep.bin dmi.bin
sudo dmidecode -t 17
```

```bash
sudo nvme get-log /dev/nvme0 --log-id=2 --log-len=512 --rae --raw-binary > smart.bin
hwdoc nvme smart.bin
sudo nvme smart-log /dev/nvme0
```

The `nvme get-log` options are those of nvme-cli v2.16's manual page
(`--log-id`, `--log-len`, `--rae`, `--raw-binary`); log 2 is the SMART
/ Health log. `--rae` ("Retain an Asynchronous Event") keeps a health
event the drive has pending, which reading the log would otherwise
clear. A laptop older than SMBIOS 3.0 has only a 32-bit entry point,
which `hwdoc smbios` refuses; say so in your write-up rather than
working round it.

```bash
hwdoc links
```

reads `/sys/bus/pci/devices` as yourself. Compare a GPU's link idle
and under load. Reading a device's link files can wake it from runtime
suspend (the kernel resumes it to read its configuration space), so a
laptop's sleeping GPU may wake and show a different link from the one
it slept at. A width of 255 is "unknown", not a link to compare.

Compare each field your code prints with the tool's. Where they
differ, find out which is right from the bytes.

To try the Redfish client on a real service without a BMC, DMTF's
Redfish Mockup Server serves a mockup over plain HTTP on 127.0.0.1;
point `HttpClient` at it. NOT RUN by the course either.

## Going further

None of this is tested.

- **The 32-bit entry point** (`_SM_`), for older machines.
- **More structure types**: 9 (slots), 39 (power supplies), 41
  (onboard devices).
- **Non-linear sensors**: the linearization functions.
- **Error windows**: count corrected errors over a sliding 24 hours
  across several days of logs, as the errors lesson's figure does.
- **HTTPS**: put your client behind a TLS library in a separate
  crate, and talk to a real BMC.

## Publishing

Push the repository when the eight milestones pass, and write its
README for a stranger. Replace this file: it is the course's. What a
reader wants to find:

- what it reads, in two sentences, and how to run it;
- one record decoded byte by byte: an SMBIOS type 17 or an SEL entry;
- the measurements, with your predictions beside them and the machine;
- what it does not do, and what you would do next.

Then enter the repository's address on the build's page in the app.
