//! Lesson 2: inside a GPU server.
//!
//! Its figures: an eight-GPU tray as labelled parts (twelve PSUs on two
//! feeds, twelve fans, two CPUs, four PCIe switches, eight NICs and eight
//! GPUs on a baseboard with its NVSwitch chips), whose PSUs, fans and
//! NICs can be pulled; a node's power by component for idle, inference
//! and training against what its PSUs give with a feed lost, and the GPU
//! cap that follows; and an NVL72 rack's eight power shelves on one
//! busbar, with its cold plates' coolant flow and temperatures.
//!
//! Sources, read on 10 December 2026: NVIDIA's DGX B300 User Guide,
//! "Introduction to NVIDIA DGX B300 System" (last updated 10 November
//! 2026); NVIDIA's DGX GB200 User Guide, "Hardware" (last updated 17
//! September 2026); NVIDIA's HGX, H200 and MGX product pages; Lenovo
//! Press LP2247 ("Lenovo ThinkSystem SR680a V3 with B200 Product Guide",
//! updated 29 September 2026); Lenovo Docs, "GPUs | ThinkSystem SR665";
//! the Open Compute Project's post "NVIDIA Contributes H100 Tensor Core
//! based HGX Baseboard Physical Spec to OCP OAI Project" (31 May 2022)
//! and its OAI wiki page; Forschungszentrum Jülich's JUPITER technical
//! page (last updated 26 June 2026); NVIDIA's developer blog posts on
//! ConnectX-8 (18 May 2025) and "Inside NVIDIA Blackwell Ultra" (22
//! August 2025) and its DGX B300 product page; Supermicro's NVIDIA
//! accelerators page; Lenovo Press LP1611 (SR675 V3, updated 8 December 2026)
//! and LP1608 (SR665 V3, updated 7 December 2026); Linux v7.0's
//! drivers/pci/pci.c and probe.c. PCI-SIG's pages could not be read
//! from this machine. The laptop output is Run 11 of laptop-runs.md
//! (10 December 2026). Every power split, fan count, switch count,
//! wiring of PSUs to feeds and coolant property inside a figure that is
//! not named as a vendor's is the model's.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![gpuserver()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "hgx-board" => Box::new(Board::new(spec)),
        "hgx-power" => Box::new(Power::new(spec)),
        "hgx-tray" => Box::new(Tray::new(spec)),
        _ => return None,
    })
}

// The numbers of the text.

/// kW one DGX B300 PSU gives (NVIDIA's specification summary; its power
/// table's 3.3 kW cannot be had at 200 V and 16 A).
const PSU_KW: f64 = 3.2;
/// The DGX B300's maximum and its power consumption, kW (NVIDIA), which
/// the lesson reads as its typical draw.
const NODE_MAX_KW: f64 = 15.0;
const NODE_TYPICAL_KW: f64 = 14.5;
/// The DGX B300's airflow at 70% PWM, PSU version (NVIDIA).
const NODE_CFM: f64 = 1500.0;
/// One ConnectX-8's rate, Gb/s (NVIDIA).
const NIC_GBPS: f64 = 800.0;
/// Air as the model takes it: kg/m³ and J/(kg K).
const AIR_RHO: f64 = 1.2;
const AIR_CP: f64 = 1005.0;
/// Coolant as the model takes it: water, J/(kg K), 1 kg a litre.
const WATER_CP: f64 = 4180.0;

/// Cubic metres a second in one cubic foot a minute.
fn cfm_m3s(cfm: f64) -> f64 {
    cfm * 0.3048_f64.powi(3) / 60.0
}

/// Kelvin rise of air carrying `kw` at `cfm`.
fn air_rise(kw: f64, cfm: f64) -> f64 {
    kw * 1000.0 / (cfm_m3s(cfm) * AIR_RHO * AIR_CP)
}

/// Kelvin rise of water carrying `kw` at `lpm` litres a minute.
fn water_rise(kw: f64, lpm: f64) -> f64 {
    kw * 1000.0 / (lpm / 60.0 * WATER_CP)
}

/// GB/s each way of a PCIe x16 link, after encoding, as lesson 1 counts
/// it: Gen 5 keeps 128 bits of 130, Gen 6 is counted at its full rate.
fn x16_gbs(gen6: bool) -> f64 {
    if gen6 {
        64.0 * 16.0 / 8.0
    } else {
        32.0 * 16.0 * 128.0 / 130.0 / 8.0
    }
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Watts as read, with thousands apart: "14 500".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn watts(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

/// Watts with one decimal when it has one: "1 037.5".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn watts1(value: f64) -> String {
    let tenths = (value * 10.0).round().max(0.0) as u128;
    if tenths.is_multiple_of(10) {
        grouped(tenths / 10)
    } else {
        format!("{}.{}", grouped(tenths / 10), tenths % 10)
    }
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

// The model's power split, watts, for idle, inference and training.

const LOADS: [&str; 3] = ["idle", "inference", "training"];
/// One GPU's demand.
const GPU_W: [f64; 3] = [150.0, 800.0, 1200.0];
/// Everything else, by group: name and watts for each load.
const REST: [(&str, [f64; 3]); 5] = [
    ("NVSwitch, PCIe sw", [400.0, 600.0, 800.0]),
    ("CPUs, memory", [400.0, 700.0, 900.0]),
    ("NICs, DPUs", [400.0, 500.0, 600.0]),
    ("Drives", [100.0, 150.0, 200.0]),
    ("Fans", [600.0, 1200.0, 2400.0]),
];

fn rest_w(load: usize) -> f64 {
    REST.iter().map(|(_, w)| w[load]).sum()
}

fn node_w(load: usize) -> f64 {
    8.0 * GPU_W[load] + rest_w(load)
}

#[allow(clippy::too_many_lines)]
fn gpuserver() -> Lesson {
    let nn = 6.0 * PSU_KW;
    let rise = air_rise(NODE_TYPICAL_KW, NODE_CFM);
    let cap8 = (4.0 * PSU_KW * 1000.0 - rest_w(2)) / 8.0;
    Lesson::new("datacentre", "gpuserver", "Inside a GPU server", 40)
    .summary("Take apart an eight-GPU server from its vendors' documents: the GPU baseboard against PCIe cards, its switches and one NIC a GPU, PSUs at N+N and what a lost feed does to the GPUs, the airflow that carries 14.5 kW away, and a liquid-cooled rack of 120 kW with its power shelves; and read a GPU's link and power from nvidia-smi.")
    .text(&format!(
        r##"
Lesson 1 ended with the model node's four GPUs competing with its NICs and drives for a socket's lanes. In a GPU server the order is reversed: the GPUs are the point, and the processors, memory and drives are there to feed them. No such machine is in reach here, so this lesson reads them from their vendors' documents, names each number's owner, and checks what can be checked on the learner's two laptops with a GPU.

**Modules, not cards.** NVIDIA's HGX page: "NVIDIA HGX is available in a single baseboard with eight NVIDIA Rubin, NVIDIA Blackwell, or NVIDIA Blackwell Ultra SXMs." An **SXM** is NVIDIA's GPU module, carried by the **baseboard** rather than standing in a slot. The same GPU also comes as a PCIe card, and NVIDIA's H200 page puts them side by side: the H200 SXM, "Up to 700W (configurable)"; the H200 NVL, "PCIe Dual-slot air-cooled", "Up to 600W (configurable)".

A card's slot gives little of that. Lenovo's documentation for the ThinkSystem SR665: "If your GPU adapter TDP is equal to or lower than 75 watts, the adapter can be powered directly by the riser slot. An extra power cable is needed for powering GPU adapters with TDP higher than 75 watts." So a 600 W card takes {} W or more through a cable. PCI-SIG's card specification names that cable's connector (12V-2x6, by its name in the press); PCI-SIG's pages could not be read from here, so its rating is not given in this lesson. A baseboard brings power to each module through the board itself.

The Open Compute Project has an open counterpart. Its post of 31 May 2022: the **OAM** specification "defines the common mezzanine form factor specification for an accelerator module", and the OAI group "will develop and define UBB (Universal Base Board) v2.0 physical design specifications based on the HGX specification", after NVIDIA contributed the "HGX-H100 GPU baseboard physical specification". Its wiki lists the OAM and UBB base specifications R2.0 v1.0, of 19 September 2023 by their file names.
"##,
        tidy(600.0 - 75.0, 0),
    ))
    .text(&format!(
        r##"
**What the baseboard joins.** Each GPU has two kinds of link. **NVLink** joins it to the other GPUs, through **NVSwitch** chips on the baseboard, so that every GPU reaches every other at the same rate; *More than one GPU in a machine* in *GPUs* is about them, and here they are only names. NVIDIA's HGX table gives HGX B300 and HGX B200 "Fifth generation" NVLink, "NVLink GPU-to-GPU bandwidth" of "1.8 TB/s" and "Total NVLink bandwidth" of "14.4 TB/s", which is 8 × 1.8. Lenovo's LP2247 lists the B200 at 900 GB/s of NVLink. NVIDIA's developer blog on Blackwell Ultra (22 August 2025) says what the 1.8 TB/s counts: "1.8 TB/s bidirectional (18 links x 100 GB/s)". Lenovo's 900 GB/s is then one direction, though LP2247 does not say so; and the same 900 GB/s on NVIDIA's H200 page ("NVIDIA NVLink™: 900GB/s") is Hopper's figure for both directions, as that blog's interconnect table, in bidirectional GB/s, gives it. Always ask which a number counts. The H200 card joins only "2- or 4-way" with an "NVIDIA NVLink bridge".

The other link is **PCIe**, to the host and to the NICs. NVIDIA lists the H200's as "PCIe Gen5: 128GB/s": twice the raw 64 GB/s of a Gen 5 x16, so both directions, against the {} GB/s each way after encoding that lesson 1 computed. Lenovo's SR680a V3 with eight B200 (LP2247, 29 September 2026) puts **PCIe switches** between them: its eight lower slots, for the network adapters, "connect to the processors and to the GPUs via a PCIe switch", and its rear fans cool "the GPUs, drive bays, and PCIe switches". A GPU and its NIC behind one switch talk without touching a processor, so the 192 GB/s link between the sockets of lesson 1's model (three xGMI links, theoretical, on a composite board) carries none of it; that is my reading of why the switches are there.

NVIDIA's DGX B300 goes further: "ConnectX-8 networking connects directly to GPUs via PCIe Gen6." A ConnectX-8 port runs at 800 Gb/s, {} GB/s each way, more than a Gen 5 x16's {} and less than the {} that Linux counts for Gen 6 x16. In that generation the switch moves into the NIC: NVIDIA's developer blog of 18 May 2025 says each ConnectX-8 integrates "48 lanes of PCIe Gen6 connectivity with an integrated PCIe Gen6 switch", and that "The optimized design replaces dedicated PCIe switches with ConnectX-8 SuperNICs", naming HGX B300 among the systems that have them. The tray figure below keeps Lenovo's separate switches, the B200 generation's.

A European machine shows the same plan at four GPUs. Jülich's page for JUPITER's Booster (updated 26 June 2026): "Each Booster node features four GH200 superchips, i.e. four GPUs each closely attached to a partner CPU"; "In a node, all GPUs are connected via NVLink 4"; "one GPU can transmit data to any other GPU in a node with 150 GB/s per direction"; and "Four latest-generation InfiniBand NDR HCAs are available in a node, each with 200 Gbit/s bandwidth"; and "A further PCIe Gen 5 connection exists per CPU towards its associated InfiniBand adapter (HCA)". So one network adapter for each GPU by count, reached through the GPU's partner CPU rather than through a PCIe switch.
"##,
        tidy(x16_gbs(false), 2),
        tidy(NIC_GBPS / 8.0, 0),
        tidy(x16_gbs(false), 2),
        tidy(x16_gbs(true), 0),
    ))
    .choice(
        "sxm",
        "Why are the eight GPUs of an HGX machine modules on one baseboard, rather than eight PCIe cards in slots?",
        &[
            "Power and links: an H200 SXM takes up to 700 W where Lenovo's riser slot gives 75, and the baseboard joins all eight by NVLink through NVSwitch, where H200 cards join two or four at a time by bridges",
            "A PCIe link is too slow to feed a GPU from the host at all, so the GPUs must be fed over NVLink instead",
            "A PCIe card cannot carry HBM, the GPU's stacked memory, so only a module can have 141 GB",
            "A card cannot be cooled by air, and a baseboard can be cooled by liquid",
        ],
        0,
        "Power and links. NVIDIA's own table gives the H200 SXM \"Up to 700W\" and the H200 NVL card \"Up to 600W\", which is 525 W beyond what Lenovo's SR665 lets a riser slot give; the SXM's comes through the baseboard. And the baseboard's NVSwitch chips join every GPU to every other, where the cards are joined by \"2- or 4-way NVIDIA NVLink bridge\".
\nThe other answers are tempting because each names a real difference, but NVIDIA's same table refutes them. Both forms have \"PCIe Gen5: 128GB/s\" to the host, both have \"141GB\" of memory, and the NVL is \"PCIe Dual-slot air-cooled\".",
    )
    .hint("Look at what NVIDIA's table gives the two forms of the H200 alike, and what it gives them differently.")
    .text(
        r##"
**One real machine: the DGX B300.** NVIDIA's DGX B300 User Guide, "Introduction to NVIDIA DGX B300 System" (last updated 10 November 2026), lists it as "8 x NVIDIA B300 Blackwell Ultra GPUs" with "8 x 288 GB = 2.3 TB total"; "2 x Intel® Xeon® Platinum 6776P processors"; "2 TB default (up to 4 TB)" of memory; "8 x OSFP ports provide connectivity to 8 x NVIDIA® ConnectX®-8 cards (cluster network)", "8 x 800 Gb/s InfiniBand/Ethernet"; "2 x dual-port NVIDIA® BlueField®-3 DPUs (storage and management networks)"; "8 x E1.S 3.84 TB NVMe self-encrypting drives" and "2 x 1.92 TB M.2 NVMe" for boot; "10 RU"; and a BMC on "A new, replaceable DC-SCM (Datacenter-ready Secure Control Module)", which lesson 6 talks to. (NVIDIA's own pages disagree: the user guide gives 8 × 288 GB = 2.3 TB, while the HGX table and the DGX B300 product page give "2.1 TB". It is not TB against TiB, for the same table gives the HGX B200 "1.4 TB", which is 8 × 180 GB in decimal units. NVIDIA does not say what its 2.1 TB counts; this lesson quotes the guide's figure and names it.)

One ConnectX-8 a GPU is the plan of *Topologies* in *Networks and interconnects*: NIC n of every server goes to the leaf of rail n, so that GPU n of one server reaches GPU n of another in one hop within a scalable unit. The two BlueField-3 DPUs (data processing units, network cards with their own processors) keep storage and management traffic off those rails.

**Power at N+N.** The guide: "Equipped with 12 power supplies for N+N power redundancy"; "The minimum number of required PSUs is six"; "The system only boots if at least three PSUs are operational. If fewer than three are operational, only the BMC is available"; and "Do not operate the system with PSUs depopulated." The machine's "Power consumption" is "14.5 kW", against a "15 kW system max"; this lesson reads the 14.5 kW as its typical draw (NVIDIA's product page says "~14 kW"). The rating of one PSU is given twice: "12 x 3.2 kW" in the specification summary, and "3.3 kW @ 200-240 V, 16 A" in the power specification table. At 200 V, 16 A is 3.2 kVA, so 3.3 kW cannot be had at the bottom of that range, and the summary's 3.2 kW is the number this lesson budgets on. **N+N** means that half the supplies can carry the machine alone. That the halves are two separate feeds, A and B, from two separate power paths, is how N+N is usually wired, and my reading of the guide; lesson 3 follows those paths. Lenovo's SR680a V3 has "Eight hot-swap redundant AC power supplies with up to N+N redundancy" of 3 200 W, for "Eight NVIDIA B200 1000W GPUs".
"##,
    )
    .about(
        "headroom",
        "With one feed lost, six of the DGX B300's PSUs remain. How many kW of headroom do they give above its 15 kW maximum, at the summary's 3.2 kW a PSU?",
        nn - NODE_MAX_KW,
        0.05,
        "kW",
        &format!(
            "{} kW. Six PSUs at 3.2 kW give {} kW; less the 15 kW maximum, {} kW, more than a quarter above what the machine can draw.
\nThe tempting {} kW takes the power table's 3.3 kW, {} kW from six, which a 16 A supply cannot give at 200 V. The tempting {} kW takes the 14.5 kW typical draw, not the maximum; a promise of redundancy is made against the most the machine can draw. And booting on three is not running on three: three PSUs give {} kW, less than the draw. The guide gives no reason for its six, but that is reason enough, and it forbids running with any pulled.",
            tidy(nn - NODE_MAX_KW, 1),
            tidy(nn, 1),
            tidy(nn - NODE_MAX_KW, 1),
            tidy(6.0 * 3.3 - NODE_MAX_KW, 1),
            tidy(6.0 * 3.3, 1),
            tidy(nn - NODE_TYPICAL_KW, 1),
            tidy(3.0 * PSU_KW, 1),
        ),
    )
    .hint("Six times one PSU's rating, less the maximum draw.")
    .figure(
        fig("hgx-board"),
        "An eight-GPU tray as a model, a composite. NVIDIA's DGX B300 gives its twelve 3.2 kW PSUs at N+N, its 15 kW maximum and 14.5 kW power consumption (read as typical), its 1 500 CFM (at 70% PWM) and its 800 Gb/s ConnectX-8 NICs, one a GPU. Lenovo's SR680a V3, a B200 machine, gives the PCIe switches between processors, GPUs and network slots; in the B300 generation NVIDIA moves them into the ConnectX-8s, so the separate switches here are the model's. The model's own: PSUs A1 to A6 on feed A and B1 to B6 on feed B; four PCIe switches, each with two GPUs and their two NICs below it and a x16 link up to one CPU; twelve fans sharing the 1 500 CFM equally and not speeding up when one is pulled (a real BMC speeds the others up, so the rise barely changes and the fan power climbs by lesson 4's cube law); and the power of each part in training, which adds up to NVIDIA's 14.5 kW typical (NVIDIA publishes no split; pulling a fan or a NIC takes its share off). N+N holds while either feed alone gives the 15 kW maximum. A GPU's network is its switch's working NICs shared equally between the switch's two GPUs; a switch with no NIC leaves its GPUs none, since sending through another switch is not modelled. Pick Inspect to read a part, Pull to take one out or put it back.",
    )
    .goal(
        "pullpsu",
        "Pull as many PSUs as you can while N+N still holds: either feed alone must still give the 15 kW maximum.",
        fig("hgx-board").set("mode", 1),
        "pulled=2&promise=1",
        &format!(
            "Two, one from each feed. Five PSUs on a feed give {} kW, still above 15; four give {} kW, below it. So each feed can spare one, and the second PSU pulled from the same feed breaks the promise even though ten remain, {} kW in all.
\nThe tempting six empties a whole feed: the node still runs on the other, but nothing is left to lose, N+0. And the model's arithmetic is not the vendor's rule: NVIDIA says \"Do not operate the system with PSUs depopulated\", and a pulled PSU is replaced, not budgeted for.",
            tidy(5.0 * PSU_KW, 1),
            tidy(4.0 * PSU_KW, 1),
            tidy(10.0 * PSU_KW, 1),
        ),
    )
    .hint("How many 3.2 kW PSUs does one feed need for 15 kW?")
    .goal(
        "halfnet",
        "Pull one NIC so that GPU 5's share of the network is halved.",
        fig("hgx-board").set("mode", 1),
        "nics_out=1&gpu5=400",
        "NIC 4 or NIC 5: either of the two NICs on GPU 5's switch. The one that is left carries both GPUs of the switch, 400 Gb/s each instead of 800, and GPU 4 loses as much as GPU 5. Pulling any other NIC leaves GPU 5 its 800.
\nThe tempting answer is only NIC 5, GPU 5's own rail. In the model a switch pools its NICs, so its two GPUs share whatever is left; a real collective library may instead route around the lost NIC another way, which the model does not try. And the job loses more than one GPU's share: an all-reduce waits for its slowest link (*All-reduce and the network under it*), so the whole step slows to the halved GPUs' pace.",
    )
    .hint("Which NICs sit on the same switch as GPU 5?")
    .text(&format!(
        r##"
**Air.** Every watt the node draws ends as heat, and the fans carry it out in air. The air warms by

    ΔT = P / (ρ × V × c)

with P the power, V the volume of air a second, ρ its density and c its specific heat. Take air as 1.2 kg/m³ and 1 005 J/(kg K) (the lesson's stated properties: both change with temperature and altitude). A cubic foot is 0.3048³ m³, so 1 CFM, a cubic foot a minute, is {} m³ a second.

NVIDIA's guide gives the DGX B300's airflow at 70% fan speed (PWM): "PSU: 1500 CFM" and "Busbar: 1350 CFM", and an inlet air temperature of "10 °C - 35 °C". The **busbar version** takes 54 V DC from a rack's busbar ("Includes a clip at the back of the DGX B300 system to connect to a busbar-equipped rack") instead of twelve PSUs, and weighs "271.17 lb (123 kg)" against "370.38 lbs (168 kg)": {} kg lighter. Lesson 3 is about busbars.
"##,
        tidy(cfm_m3s(1.0), 7),
        tidy(168.0 - 123.0, 0),
    ))
    .about(
        "rise",
        "By how many kelvin does the DGX B300's air warm when it carries the typical 14.5 kW at 1 500 CFM?",
        rise,
        0.3,
        "K",
        &format!(
            "About {} K. 1 500 CFM is {} m³/s; at 1.2 kg/m³ that is {} kg of air a second; 14 500 W / ({} kg/s × 1 005 J/(kg K)) = {} K. At the 15 kW maximum it is {} K, and the busbar version's 1 350 CFM gives {} K at 14.5 kW. Air that enters at the guide's top inlet temperature of 35 °C leaves at about {} °C.
\nThe tempting answers slip on units: forgetting the 60 seconds in a minute gives a rise sixty times too small, {} K; leaving CFM as cubic metres gives {} K. The fans move more air at full speed than at 70%, so the rise depends on how the BMC drives them.",
            tidy(rise, 1),
            tidy(cfm_m3s(NODE_CFM), 3),
            tidy(cfm_m3s(NODE_CFM) * AIR_RHO, 3),
            tidy(cfm_m3s(NODE_CFM) * AIR_RHO, 3),
            tidy(rise, 2),
            tidy(air_rise(NODE_MAX_KW, NODE_CFM), 1),
            tidy(air_rise(NODE_TYPICAL_KW, 1350.0), 1),
            tidy(35.0 + rise, 0),
            tidy(rise / 60.0, 2),
            tidy(14500.0 / (1500.0 / 60.0 * AIR_RHO * AIR_CP), 2),
        ),
    )
    .hint("Convert 1 500 cubic feet a minute to cubic metres a second first, then to kilograms a second.")
    .text(&format!(
        r##"
**Where the watts go.** No vendor quoted here splits its machine's power by part, so the next figure's split is the model's, chosen so that training adds up to the DGX B300's 14.5 kW typical draw: 8 GPUs at 1 200 W (Supermicro rates an HGX B300 GPU at 1 100 W, its 8U air-cooled system having "eight 1100W HGX B300 GPUs", and NVIDIA's blog gives Blackwell Ultra "Up to 1,400W"; the model's 1 200 W is its own), {} W for the NVSwitch chips and PCIe switches, {} W for the processors and memory, {} W for NICs and DPUs, {} W for drives and {} W for fans. Inference asks less of each, {} W in all, and idle {} W.

Lesson 1's model node makes the same promise in small: four 2.6 kW power supplies, two on each feed, and about 4 kW at the wall under load. With a feed lost, two supplies give 5.2 kW and the node runs on. That is the model's, after Lenovo's SR675 V3 (LP1611, updated 8 December 2026), a 3U server with "Up to four 1U hot-swap CFFv4 AC power supplies", whose table lists four 2600 W supplies at N+N; the same table needs three of them even at N+0 for its 700 W SXM5 model, so "about 4 kW" is a draw under load, not a maximum. With only two supplies, as many 2U servers ship (Lenovo's 2U SR665 V3, LP1608, has "Up to two hot-swap redundant AC power supplies"), one 2.6 kW supply could not carry 4 kW, and a lost supply would have to be met by drawing less.

That is what GPUs are built to do. `nvidia-smi --help-query-gpu` describes a clock reason "HW Power Brake Slowdown (reducing the core clocks by a factor of 2 or more)", "an indicator of External Power Brake Assertion being triggered (e.g. by the system power supply)", and a software one: "SW Power Scaling algorithm is reducing the clocks below requested clocks because the GPU is consuming too much power". The figure does not model the brake's halving; it caps the GPUs to what the PSUs that are left can give, all eight alike, and leaves the rest of the node its power. Real machines differ: some assert the power brake and halve the clocks, some cap through the BMC, and a supply pushed past its rating may shut down. The guide says none of this for the DGX B300, and Lenovo's LP1611 says of the SR675 V3 that "Power capping is not a supported feature"; the figure's even cap is the model's. Its GPU limit runs to NVIDIA's 1 400 W; a real limit is set by software such as `nvidia-smi`, and only between the `Min Power Limit` and `Max Power Limit` that `nvidia-smi -q` gives the GPU (laptopone's, below, are 1.00 W and 60.00 W).
"##,
        watts(REST[0].1[2]),
        watts(REST[1].1[2]),
        watts(REST[2].1[2]),
        watts(REST[3].1[2]),
        watts(REST[4].1[2]),
        watts(node_w(1)),
        watts(node_w(0)),
    ))
    .figure(
        fig("hgx-power"),
        "A node's power by component, the model's split (the text gives it), against what its PSUs give. NVIDIA's numbers: 3.2 kW a PSU, from the DGX B300's specification summary. The model's: PSUs installed in pairs, half on feed A and half on feed B (with fewer than twelve PSUs this is not a DGX B300, which the guide forbids running depopulated, but a node with its supplies); the GPU power limit (as `nvidia-smi --power-limit` sets one); and the rule that when the PSUs left cannot give what is asked, the eight GPUs are capped alike to what is left after everything else, which keeps its power (real machines may brake, cap through the BMC or lose a supply instead). N+N promises the draw from one feed; N+1 from all PSUs but one. Losing feed B takes half the PSUs away.",
    )
    .goal(
        "feedcap",
        "With 8 PSUs installed, training, and feed B lost, find the highest GPU power limit (in its 50 W steps) at which the GPUs are not capped.",
        fig("hgx-power"),
        "psus=8&load=2&lost=1&capped=0&highest=1",
        &format!(
            "950 W. Four PSUs are left, {} W. The rest of the node takes {} W in training, so the GPUs can have ({} − {}) / 8 = {} W each. At a limit of 950 W the node asks {} W and gets it; at 1 000 W it asks {} W, more than the PSUs give, and the GPUs are capped to {} W.
\nThe tempting {} W divides all of the {} W among the GPUs and forgets the fans, processors and switches, which take {} W of it. And at the model's 1 200 W demand the node asks {} W, which 8 PSUs promise at N+1 ({} W) but not at N+N ({} W): with this node, a feed lost is a training run slowed. It takes 10 PSUs, {} W from one feed, to keep that promise.",
            watts(4.0 * PSU_KW * 1000.0),
            watts(rest_w(2)),
            watts(4.0 * PSU_KW * 1000.0),
            watts(rest_w(2)),
            watts1(cap8),
            watts(8.0 * 950.0 + rest_w(2)),
            watts(8.0 * 1000.0 + rest_w(2)),
            watts1(cap8),
            watts(4.0 * PSU_KW * 1000.0 / 8.0),
            watts(4.0 * PSU_KW * 1000.0),
            watts(rest_w(2)),
            watts(node_w(2)),
            watts(7.0 * PSU_KW * 1000.0),
            watts(4.0 * PSU_KW * 1000.0),
            watts(5.0 * PSU_KW * 1000.0),
        ),
    )
    .hint("Take the rest of the node's training power from what four PSUs give, then share what is left among eight GPUs.")
    .text(
        r##"
**What Linux shows.** `nvidia-smi topo -m` prints a matrix of every GPU and NIC against every other, with a code for the path between them. On laptopone (Run 11, 10 December 2026; its header line, which `nvidia-smi` underlines with terminal codes, is left out):

```
$ nvidia-smi topo -m
GPU0	 X 	0-15	0		N/A

Legend:

  X    = Self
  SYS  = Connection traversing PCIe as well as the SMP interconnect between NUMA nodes (e.g., QPI/UPI)
  NODE = Connection traversing PCIe as well as the interconnect between PCIe Host Bridges within a NUMA node
  PHB  = Connection traversing PCIe as well as a PCIe Host Bridge (typically the CPU)
  PXB  = Connection traversing multiple PCIe bridges (without traversing the PCIe Host Bridge)
  PIX  = Connection traversing at most a single PCIe bridge
  NV#  = Connection traversing a bonded set of # NVLinks
```

With one GPU there is no pair to show, only the GPU against itself, its CPUs and its NUMA node. By the legend's own definitions, on an HGX machine the GPU pairs would read `NV#`, and a GPU and its NIC `PIX` or `PXB` when PCIe switches join them without the host bridge, or `NODE` or `SYS` when the path crosses the processor's host bridges or the link between the sockets: what lesson 1's crossed pairs would show. No machine with more than one GPU was in reach, so no such matrix is quoted here.

The link itself is in `nvidia-smi --query-gpu` and `nvidia-smi -q`. On laptopone (lines cut where marked; serial number, GPU UUID and GPU PDI replaced by `(removed)` before the text left the laptop):

```
$ cat /sys/bus/pci/devices/0000:01:00.0/power_state /sys/bus/pci/devices/0000:01:00.0/current_link_speed /sys/bus/pci/devices/0000:01:00.0/current_link_width /sys/bus/pci/devices/0000:01:00.0/max_link_speed /sys/bus/pci/devices/0000:01:00.0/max_link_width
D3cold
8.0 GT/s PCIe
8
16.0 GT/s PCIe
16
$ nvidia-smi --query-gpu=name,pcie.link.gen.current,pcie.link.gen.max,pcie.link.width.current,pcie.link.width.max,power.draw,power.limit,temperature.gpu,clocks.sm --format=csv
name, pcie.link.gen.current, pcie.link.gen.max, pcie.link.width.current, pcie.link.width.max, power.draw [W], power.limit [W], temperature.gpu, clocks.current.sm [MHz]
NVIDIA GeForce RTX 3050 Ti Laptop GPU, 3, 3, 8, 16, 14.00 W, [N/A], 36, 1485 MHz
$ cat /sys/bus/pci/devices/0000:01:00.0/power_state /sys/bus/pci/devices/0000:01:00.0/current_link_speed /sys/bus/pci/devices/0000:01:00.0/current_link_width
D0
8.0 GT/s PCIe
8
$ nvidia-smi -q
...
    Product Name                                       : NVIDIA GeForce RTX 3050 Ti Laptop GPU
...
    Serial Number                                      : (removed)
    GPU UUID                                           : (removed)
    GPU PDI                                            : (removed)
...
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
    Clocks Event Reasons
        Idle                                           : Active
        Applications Clocks Setting                    : Not Active
        SW Power Cap                                   : Not Active
        HW Slowdown                                    : Not Active
            HW Thermal Slowdown                        : Not Active
            HW Power Brake Slowdown                    : Not Active
...
    GPU Power Readings
        Average Power Draw                             : 14.26 W
        Instantaneous Power Draw                       : 14.52 W
        Current Power Limit                            : 60.00 W
        Requested Power Limit                          : 60.00 W
        Default Power Limit                            : 60.00 W
        Min Power Limit                                : 1.00 W
        Max Power Limit                                : 60.00 W
```

Lesson 1 found this GPU's link at 8 GT/s x8 with sysfs claiming 16 GT/s x16 and LnkCap 8 GT/s x16, and could not settle why from that output. `nvidia-smi -q` separates the two ends: `Device Max` is 4, the GPU's own Gen 4 (16 GT/s, the sysfs maximum), and `Host Max` is 3, the root port's Gen 3; the link runs at the lower. That explains the sysfs maximum, not LnkCap. Linux (v7.0, `pcie_get_supported_speeds` in drivers/pci/pci.c) takes `max_link_speed` from the device's Supported Link Speeds Vector, ignoring speeds above its Link Capabilities' maximum, as it found them when it set the device up; `lspci` reads Link Capabilities as they are now. That LnkCap now says 8 GT/s suggests the GPU lowered its advertised maximum to its host's after boot: my reading, not documented. The width, `16x` at most and `8x` now, stays as lesson 1 read it. And before `nvidia-smi` ran, sysfs gave the GPU's `power_state` as `D3cold`: powered off while idle, and woken by `nvidia-smi` (`D0` after). The link files, read in the same command just after, gave 8 GT/s x8 both times; a link is down while its device is in D3cold, so the output does not say whether reading them woke the GPU.
"##,
    )
    .text(
        r##"
laptoptwo's MX150, read the same minute (lines cut where marked):

```
$ sudo lspci -vv -s 01:00.0 | grep -E 'LnkCap:|LnkSta:'
		LnkCap:	Port #0, Speed 8GT/s, Width x4, ASPM L0s L1, Exit Latency L0s <512ns, L1 <16us
		LnkSta:	Speed 2.5GT/s (downgraded), Width x4
$ nvidia-smi --query-gpu=name,pcie.link.gen.current,pcie.link.gen.max,pcie.link.width.current,pcie.link.width.max,power.draw,power.limit,temperature.gpu,clocks.sm --format=csv
name, pcie.link.gen.current, pcie.link.gen.max, pcie.link.width.current, pcie.link.width.max, power.draw [W], power.limit [W], temperature.gpu, clocks.current.sm [MHz]
NVIDIA GeForce MX150, 1, 3, 4, 4, [N/A], [N/A], 41, 139 MHz
$ nvidia-smi -q
...
        GPU Link Info
            PCIe Generation
                Max                                    : 3
                Current                                : 1
                Device Current                         : 1
                Device Max                             : 3
                Host Max                               : 3
            Link Width
                Max                                    : 4x
                Current                                : 4x
...
    Performance State                                  : P8
...
    GPU Power Readings
        Average Power Draw                             : N/A
        Instantaneous Power Draw                       : N/A
        Current Power Limit                            : 5001.00 W
```

The help text of laptoptwo's driver (580.196.07) for these fields, read four minutes later (00:43 UTC, recorded in laptop-runs.md after Run 12), lines cut where marked:

```
$ nvidia-smi --help-query-gpu | grep -A3 -E "^\"pcie.link|^\"power.draw\"|^\"power.limit\"|hw_power_brake_slowdown\"|^\"clocks_event_reasons.hw_slowdown\"|^\"clocks_event_reasons.sw_power_cap\""
"pcie.link.gen.current"
The current PCI-E link generation. These may be reduced when the GPU is not in use. Deprecated, use pcie.link.gen.gpucurrent instead.
...
"pcie.link.gen.max"
The maximum PCI-E link generation possible with this GPU and system configuration. For example, if the GPU supports a higher PCIe generation than the system supports then this reports the system PCIe generation.

"pcie.link.gen.gpumax"
The maximum PCI-E link generation supported by this GPU.

"pcie.link.gen.hostmax"
The maximum PCI-E link generation supported by the root port corresponding to this GPU.

"pcie.link.width.current"
The current PCI-E link width. These may be reduced when the GPU is not in use.
...
"clocks_event_reasons.hw_power_brake_slowdown" or "clocks_throttle_reasons.hw_power_brake_slowdown"
HW Power Brake Slowdown (reducing the core clocks by a factor of 2 or more) is engaged. This is an indicator of External Power Brake Assertion being triggered (e.g. by the system power supply)
...
"power.draw"
The last measured power draw for the entire board, in watts. On Ampere or newer devices, returns average power draw over 1 sec. On older devices, returns instantaneous power draw. Only available if power management is supported. This reading is accurate to within +/- 5 watts.
...
"power.limit" or "gpu.power.requested_limit"
The software power limit in watts. Set by software like nvidia-smi. On Kepler devices Power Limit can be adjusted using [-pl | --power-limit=] switches.
```

The GPU was idle, so its link had dropped to Gen 1, `(downgraded)` in `lspci`'s words. No tool that puts a load on a GPU is installed on either laptop, so the link was not read under load; the help text says it "may be reduced when the GPU is not in use". And `5001.00 W` is no MX150's limit, though `nvidia-smi -q` gives it as the `Current Power Limit`, beside an `Average Power Draw` of `N/A`. The help says of `power.draw`: "Only available if power management is supported." My reading is that this GPU does not measure its own power and the number is a placeholder. On a server, the same fields and `HW Power Brake Slowdown` are where a lost PSU shows from Linux; the BMC's view of the same event is lesson 6's.
"##,
    )
    .choice(
        "linkgen",
        "laptoptwo's query says `pcie.link.gen.current` 1 and `pcie.link.gen.max` 3. What do you conclude, and what would you do on a server before calling a GPU's link faulty?",
        &[
            "Nothing yet: the link may drop its speed while the GPU is idle, so read it again while the GPU is busy, and compare the GPU's own maximum with the host's",
            "The link has failed down to Gen 1 and the GPU must be reseated",
            "The GPU is a Gen 1 device; its maximum of 3 is the slot's",
            "The driver is too old for Gen 3: update it and the link will run at Gen 3",
        ],
        0,
        "Read it again under load. NVIDIA's own help says of the current generation and width: \"These may be reduced when the GPU is not in use\", and the MX150 was idle at the time (`P8`, 139 MHz). A link that stays below its maximum while the GPU works is worth a ticket; one that drops at idle is saving power. Then compare the ends, as laptopone showed: `pcie.link.gen.max` is \"possible with this GPU and system configuration\", while `gpumax` and `hostmax` name each side.
\nReseating is the tempting answer, because `lspci` itself prints `(downgraded)`; but a link that comes back up under load is no fault. The maximum is not the slot's: laptoptwo's `Device Max`, 3, is the GPU's own. And no driver update raises a link above the lower of its two ends' maxima.",
    )
    .hint("What was the GPU doing when it was read?")
    .text(
        r##"
**A rack as one machine: the NVL72.** NVIDIA's DGX GB200 User Guide, "Hardware" (last updated 17 September 2026), describes a rack of "18x 1RU compute trays, each with 2 Grace CPUs and 4 Blackwell GPUs" and "9x 1RU NVLink switch trays", each with "2x NVLink NVSwitches, each of which has 72 NVLink ports". "The rack power consumption is approximately 120kW." Its power: "The power shelf uses six air-cooled 5.5kW PSUs in eight power shelves that provide N+N redundancy", "and the required input power of 33kW per power shelf"; they "convert AC power into nominal 50V-51V DC output and distribute it through the bus bar to the rack components". Its cooling: "The compute trays are cooled by liquid that runs up and down the rack through manifolds", "then through the cold plates that are attached to the CPUs and the GPUs in the tray"; "The rest of the components like networking and storage devices are air cooled". The page gives no coolant flow or temperature.

So an NVL72 is liquid where the DGX B300 is air, and one rack where the DGX B300 is one 10 RU machine of several in a rack. **MGX** is NVIDIA's third form: "an open modular reference architecture" of "over 100 combinations of modular designs" from which other makers build servers; NVIDIA lists its H200 NVL cards for "NVIDIA MGX™ H200 NVL partner and NVIDIA-Certified Systems with up to 8 GPUs".
"##,
    )
    .number(
        "nvl72",
        "How many kW can the NVL72's power shelves promise at N+N?",
        8.0 * 33.0 / 2.0,
        "kW",
        &format!(
            "{} kW. Eight shelves of six 5.5 kW PSUs, 33 kW a shelf, the figure NVIDIA gives as each shelf's required input and the lesson takes as what a shelf delivers, are {} kW installed; N+N promises the load from half of them, {} kW, {} kW above the rack's approximate 120 kW.
\nThe tempting {} kW is all that is installed: what the rack has with nothing lost. The tempting {} kW takes N+1, one shelf spare, which is not what NVIDIA promises.",
            tidy(8.0 * 33.0 / 2.0, 0),
            tidy(8.0 * 33.0, 0),
            tidy(8.0 * 33.0 / 2.0, 0),
            tidy(8.0 * 33.0 / 2.0 - 120.0, 0),
            tidy(8.0 * 33.0, 0),
            tidy(7.0 * 33.0, 0),
        ),
    )
    .hint("Shelves × PSUs a shelf × kW a PSU, then half of it.")
    .figure(
        fig("hgx-tray"),
        "An NVL72 rack as a model. NVIDIA's numbers: 18 compute trays and 9 NVLink switch trays, about 120 kW, eight power shelves of six 5.5 kW PSUs at N+N, 33 kW each, the figure NVIDIA gives as each shelf's required input (the model takes it as what a shelf delivers), cold plates on the CPUs and GPUs and air for the rest. The model's: all eight shelves feed one busbar, so the rack is carried while the working shelves give 120 kW or more; the liquid carries 85% of the rack's heat (NVIDIA gives no split); the coolant is water at 4 180 J/(kg K) and 1 kg a litre, and its outlet temperature is the inlet plus the liquid's heat over flow × specific heat, the balance lesson 4 builds on. Press a shelf to fail it or bring it back.",
    )
    .goal(
        "shelves",
        "Fail as many power shelves as you can while the rack's 120 kW is still carried.",
        fig("hgx-tray"),
        "failed=4&carried=1",
        &format!(
            "Four, any four. Four working shelves give {} kW, enough; three give {} kW, {} kW short. So the rack survives the loss of either half, as N+N promises, with {} kW to spare, and a fifth failure stops it.
\nThe tempting answer is two or three, from treating the 120 kW as needing more than half. With the model's one busbar it does not matter which four fail; if the shelves fed separate halves of the rack, which NVIDIA's page does not say, it would.",
            tidy(4.0 * 33.0, 0),
            tidy(3.0 * 33.0, 0),
            tidy(120.0 - 3.0 * 33.0, 0),
            tidy(4.0 * 33.0 - 120.0, 0),
        ),
    )
    .hint("How many 33 kW shelves does 120 kW need?")
    .text(&format!(
        r##"
**The running example in its rack.** The course's cluster is 16 of lesson 1's model nodes at about 4 kW each, in a rented hall near Amsterdam whose air-cooled racks are limited to 20 kW (the model's). Each rack also holds its own network switches, the model's 1 kW. A DGX B300 at 14.5 kW typical, {} kW at most, fits one to such a rack; an NVL72 at 120 kW needs a rack, power and coolant of its own. And at {} K the DGX B300's exhaust is the hall's problem: lesson 4 sizes the air for a rack.
"##,
        tidy(NODE_MAX_KW, 0),
        tidy(rise, 0),
    ))
    .number(
        "perrack",
        "How many of the model nodes, at 4 kW each, fit in one 20 kW rack that also holds 1 kW of switches?",
        4.0,
        "nodes",
        &format!(
            "Four: 4 × 4 + 1 = {} kW, under 20. Five would be 5 × 4 + 1 = {} kW, over it. Sixteen nodes need four racks.
\nThe tempting five divides 20 by 4 and forgets the switches, and leaves no room for \"about\": a node that draws a little over 4 kW in a hot week trips the rack's limit with five. Lesson 3 asks what a rack's limit protects.",
            tidy(4.0 * 4.0 + 1.0, 0),
            tidy(5.0 * 4.0 + 1.0, 0),
        ),
    )
    .hint("Take the switches off the 20 kW first.")
    .text(
        "**What you can do now**

- Say why an eight-GPU server carries its GPUs as modules on a baseboard, with NVLink and NVSwitch between them and PCIe switches or direct links to one NIC a GPU, and where a PCIe card fits instead.
- Read a vendor's power, redundancy, airflow and weight figures, say whose each number is, and check N+N against a maximum: how many PSUs can go, and what a lost feed does to the GPUs.
- Compute the warming of a server's air from its kW and CFM, and the usable power of a rack's shelves at N+N.
- Read a GPU's link generation and width, current against maximum, its power and its clock reasons from `nvidia-smi`, and tell an idle link from a faulty one.
- Fit nodes into a rack's power limit.

Next: where the kilowatts come from.",
    )
}

// The tray: hgx-board.

const PSUS: usize = 12;
const FANS: usize = 12;
const NICS: usize = 8;
/// Watts in training, the model's: one GPU, the NVSwitch chips, one PCIe
/// switch, one CPU with its memory, one NIC, the two DPUs, the drives,
/// one fan. They add up to NVIDIA's 14.5 kW typical.
const GPU_TRAIN_W: f64 = 1200.0;
const NVSWITCH_W: f64 = 600.0;
const PCIE_SW_W: f64 = 50.0;
const CPU_W: f64 = 450.0;
const NIC_W: f64 = 50.0;
const DPUS_W: f64 = 200.0;
const DRIVES_W: f64 = 200.0;
const FAN_W: f64 = 200.0;

fn psu_name(i: usize) -> String {
    format!("{}{}", if i < 6 { "A" } else { "B" }, i % 6 + 1)
}

/// An eight-GPU tray with parts that can be pulled.
#[derive(Clone, Debug)]
pub struct Board {
    psu: [bool; PSUS],
    fan: [bool; FANS],
    nic: [bool; NICS],
    pull: bool,
    said: String,
}

impl Board {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            psu: [true; PSUS],
            fan: [true; FANS],
            nic: [true; NICS],
            pull: spec.whole("mode", 0) == 1,
            said: "Every part in place.".to_owned(),
        }
    }

    fn out(parts: &[bool]) -> usize {
        parts.iter().filter(|p| !**p).count()
    }

    fn feed(&self, b: bool) -> usize {
        let range = if b { 6..12 } else { 0..6 };
        self.psu[range].iter().filter(|p| **p).count()
    }

    /// Either feed alone gives NVIDIA's maximum.
    #[allow(clippy::cast_precision_loss)]
    fn promise(&self) -> bool {
        [false, true]
            .iter()
            .all(|&b| self.feed(b) as f64 * PSU_KW >= NODE_MAX_KW - 1e-9)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_w(&self) -> f64 {
        8.0 * GPU_TRAIN_W
            + NVSWITCH_W
            + 4.0 * PCIE_SW_W
            + 2.0 * CPU_W
            + DPUS_W
            + DRIVES_W
            + (NICS - Self::out(&self.nic)) as f64 * NIC_W
            + (FANS - Self::out(&self.fan)) as f64 * FAN_W
    }

    #[allow(clippy::cast_precision_loss)]
    fn cfm(&self) -> f64 {
        (FANS - Self::out(&self.fan)) as f64 * NODE_CFM / FANS as f64
    }

    /// Gb/s one GPU gets: its switch's working NICs over its two GPUs.
    fn gpu_gbps(&self, g: usize) -> f64 {
        let s = g / 2;
        let k = [2 * s, 2 * s + 1].iter().filter(|&&n| self.nic[n]).count();
        f64::from(u8::try_from(k).unwrap_or(0)) * NIC_GBPS / 2.0
    }

    fn net_lost(&self) -> f64 {
        8.0 * NIC_GBPS - (0..8).map(|g| self.gpu_gbps(g)).sum::<f64>()
    }

    fn info(part: &str, i: usize) -> String {
        match part {
            "psu" => format!(
                "PSU {}: 3.2 kW (NVIDIA's), on feed {}.",
                psu_name(i),
                if i < 6 { "A" } else { "B" }
            ),
            "fan" => format!(
                "Fan {}: 125 CFM and 200 W in training (the model's).",
                i + 1
            ),
            "nic" => format!(
                "NIC {i}: ConnectX-8, 800 Gb/s, rail {i}; on PCIe switch {}; 50 W.",
                i / 2
            ),
            "gpu" => format!(
                "GPU {i}: 1 200 W in training; NVLink to NVSwitch; PCIe switch {}.",
                i / 2
            ),
            "sw" => format!(
                "PCIe switch {i}: x16 up to CPU {}; GPUs and NICs {} and {}; 50 W.",
                i / 2,
                2 * i,
                2 * i + 1
            ),
            "cpu" => format!(
                "CPU {i}, with memory: 450 W; PCIe switches {} and {} below it.",
                2 * i,
                2 * i + 1
            ),
            _ => "NVSwitch chips: NVLink between all eight GPUs; 600 W.".to_owned(),
        }
    }

    fn press(&mut self, part: &str, i: usize) {
        let info = Self::info(part, i);
        if !self.pull {
            self.said = info;
            return;
        }
        let slot = match part {
            "psu" => self.psu.get_mut(i),
            "fan" => self.fan.get_mut(i),
            "nic" => self.nic.get_mut(i),
            _ => None,
        };
        match slot {
            Some(p) => {
                *p = !*p;
                let name = match part {
                    "psu" => format!("PSU {}", psu_name(i)),
                    "fan" => format!("Fan {}", i + 1),
                    _ => format!("NIC {i}"),
                };
                self.said = format!("{name} {}.", if *p { "put back" } else { "pulled" });
            }
            None => self.said = "Only PSUs, fans and NICs are pulled in this model.".to_owned(),
        }
    }

    fn pulled_list(&self) -> String {
        let mut names: Vec<String> = Vec::new();
        names.extend((0..PSUS).filter(|&i| !self.psu[i]).map(psu_name));
        names.extend(
            (0..FANS)
                .filter(|&i| !self.fan[i])
                .map(|i| format!("F{}", i + 1)),
        );
        names.extend(
            (0..NICS)
                .filter(|&i| !self.nic[i])
                .map(|i| format!("NIC {i}")),
        );
        if names.is_empty() {
            "nothing".to_owned()
        } else {
            names.join(", ")
        }
    }

    fn rise(&self) -> Option<f64> {
        (self.cfm() > 0.0).then(|| air_rise(self.draw_w() / 1000.0, self.cfm()))
    }

    fn net_text(&self) -> String {
        let lost = self.net_lost();
        if lost == 0.0 {
            "every GPU has 800 Gb/s of network".to_owned()
        } else {
            let low: Vec<String> = (0..8)
                .filter(|&g| self.gpu_gbps(g) < NIC_GBPS)
                .map(|g| format!("GPU {g} {}", tidy(self.gpu_gbps(g), 0)))
                .collect();
            format!(
                "{} Gb/s of network lost ({} Gb/s)",
                grouped(lost as u128),
                low.join(", ")
            )
        }
    }
}

impl Figure for Board {
    fn size(&self) -> (u32, u32) {
        (400, 338)
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::too_many_lines,
        clippy::needless_range_loop
    )]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 12.0), "lf-small lf-bold", "PSUs, feed A");
        svg.text((392.0, 12.0), "lf-small lf-bold lf-end", "PSUs, feed B");
        for i in 0..PSUS {
            let x = 8.0 + i as f64 * 32.0;
            let on = self.psu[i];
            let name = psu_name(i);
            let label = format!("PSU {name}, {}", if on { "in" } else { "pulled" });
            svg.hit(&format!("psu:{i}"), &label, |s| {
                s.rect(
                    (x, 18.0, 28.0, 20.0),
                    3.0,
                    if on { "lf-c4" } else { "lf-box lf-fill-bad" },
                );
                s.text(
                    (x + 14.0, 32.0),
                    if on {
                        "lf-mid lf-small"
                    } else {
                        "lf-mid lf-small lf-bad"
                    },
                    &name,
                );
            });
        }
        for i in 0..FANS {
            let x = 8.0 + i as f64 * 32.0;
            let on = self.fan[i];
            let label = format!("Fan {}, {}", i + 1, if on { "in" } else { "pulled" });
            svg.hit(&format!("fan:{i}"), &label, |s| {
                s.rect(
                    (x, 44.0, 28.0, 18.0),
                    3.0,
                    if on { "lf-c5" } else { "lf-box lf-fill-bad" },
                );
                s.text(
                    (x + 14.0, 57.0),
                    if on {
                        "lf-mid lf-tiny"
                    } else {
                        "lf-mid lf-tiny lf-bad"
                    },
                    &format!("F{}", i + 1),
                );
            });
        }
        for c in 0..2 {
            let x = 8.0 + c as f64 * 196.0;
            svg.hit(
                &format!("cpu:{c}"),
                &format!("CPU {c} and its memory"),
                |s| {
                    s.rect((x, 70.0, 188.0, 20.0), 4.0, "lf-c3");
                    s.text(
                        (x + 94.0, 84.0),
                        "lf-mid lf-small",
                        &format!("CPU {c} and its memory"),
                    );
                },
            );
        }
        for sw in 0..4 {
            let x = 8.0 + sw as f64 * 97.0;
            svg.line((x + 46.0, 90.0), (x + 46.0, 100.0), "lf-line");
            svg.hit(&format!("sw:{sw}"), &format!("PCIe switch {sw}"), |s| {
                s.rect((x, 100.0, 92.0, 18.0), 3.0, "lf-c2");
                s.text(
                    (x + 46.0, 113.0),
                    "lf-mid lf-small",
                    &format!("PCIe sw {sw}"),
                );
            });
            for j in 0..2 {
                let n = 2 * sw + j;
                let nx = x + j as f64 * 47.0;
                let on = self.nic[n];
                let label = format!("NIC {n}, {}", if on { "in" } else { "pulled" });
                svg.hit(&format!("nic:{n}"), &label, |s| {
                    s.rect(
                        (nx, 124.0, 45.0, 18.0),
                        3.0,
                        if on { "lf-c1" } else { "lf-box lf-fill-bad" },
                    );
                    s.text(
                        (nx + 22.5, 137.0),
                        if on {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-small lf-bad"
                        },
                        &format!("NIC {n}"),
                    );
                });
            }
        }
        svg.rect((4.0, 148.0, 392.0, 74.0), 6.0, "lf-soft");
        for g in 0..8 {
            let x = 8.0 + (g / 2) as f64 * 97.0 + (g % 2) as f64 * 47.0;
            let label = format!("GPU {g}, {} Gb/s of network", tidy(self.gpu_gbps(g), 0));
            svg.hit(&format!("gpu:{g}"), &label, |s| {
                s.rect((x, 154.0, 45.0, 18.0), 3.0, "lf-c6");
                s.text((x + 22.5, 167.0), "lf-mid lf-small", &format!("GPU {g}"));
            });
        }
        svg.hit("nvs", "NVSwitch chips", |s| {
            s.rect((8.0, 178.0, 384.0, 18.0), 3.0, "lf-box");
            s.text(
                (200.0, 191.0),
                "lf-mid lf-small",
                "NVSwitch chips: NVLink between all 8 GPUs",
            );
        });
        svg.text(
            (200.0, 214.0),
            "lf-mid lf-tiny lf-muted",
            "HGX-style baseboard (the model's)",
        );
        svg.text((8.0, 238.0), "lf-tiny", &self.said);
        svg.text(
            (8.0, 256.0),
            "lf-small",
            &format!(
                "Draw {} W; feed A has {} PSUs, feed B {}",
                watts(self.draw_w()),
                self.feed(false),
                self.feed(true)
            ),
        );
        svg.text(
            (8.0, 274.0),
            if self.promise() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &if self.promise() {
                "N+N holds: either feed alone gives 15 kW".to_owned()
            } else {
                "N+N broken: one feed alone is under 15 kW".to_owned()
            },
        );
        let air = match self.rise() {
            Some(r) => format!(
                "Air {} CFM, warming {} K",
                grouped(self.cfm().round() as u128),
                tidy(r, 1)
            ),
            None => "No fans: no air moves".to_owned(),
        };
        svg.text(
            (8.0, 292.0),
            if Self::out(&self.fan) > 0 {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &air,
        );
        svg.text(
            (8.0, 310.0),
            if self.net_lost() > 0.0 {
                "lf-tiny lf-warn"
            } else {
                "lf-tiny"
            },
            &self.net_text(),
        );
        svg.text(
            (8.0, 330.0),
            "lf-tiny lf-muted",
            &format!("Pulled: {}", self.pulled_list()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Press to",
                &["Inspect", "Pull"],
                usize::from(self.pull),
            ),
            button("reset", "Put everything back", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.pull = i == 1;
        }
        if action.pressed() == Some("reset") {
            self.psu = [true; PSUS];
            self.fan = [true; FANS];
            self.nic = [true; NICS];
            self.said = "Every part in place.".to_owned();
        }
        if let Action::Hit(id) = action {
            if id == "nvs" {
                self.said = Self::info("nvs", 0);
            } else if let Some((part, i)) = id.split_once(':')
                && let Ok(i) = i.parse::<usize>()
            {
                let limit = match part {
                    "psu" => PSUS,
                    "fan" => FANS,
                    "nic" | "gpu" => 8,
                    "sw" => 4,
                    "cpu" => 2,
                    _ => 0,
                };
                if i < limit {
                    self.press(part, i);
                }
            }
        }
    }

    fn readout(&self) -> String {
        format!(
            "The tray draws {} W with {} of 12 PSUs ({} on feed A, {} on feed B), so N+N {}; {} of 12 fans move {} CFM{}; {}; pulled: {}.",
            watts(self.draw_w()),
            PSUS - Self::out(&self.psu),
            self.feed(false),
            self.feed(true),
            if self.promise() {
                "holds, either feed alone giving 15 kW or more"
            } else {
                "is broken, one feed alone giving less than 15 kW"
            },
            FANS - Self::out(&self.fan),
            grouped(self.cfm().round() as u128),
            self.rise().map_or(String::new(), |r| format!(
                ", warming the air by {} K",
                tidy(r, 1)
            )),
            self.net_text(),
            self.pulled_list(),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pulled" => is(want, Self::out(&self.psu) as f64),
            "promise" => flag(want, self.promise()),
            "nics_out" => is(want, Self::out(&self.nic) as f64),
            "fans_out" => is(want, Self::out(&self.fan) as f64),
            "gpu5" => is(want, self.gpu_gbps(5)),
            _ => false,
        })
    }
}

// A node's power: hgx-power.

/// A node's power against its PSUs.
#[derive(Clone, Debug)]
pub struct Power {
    load: usize,
    psus: u32,
    limit: u32,
    lost: bool,
}

impl Power {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            load: usize::try_from(spec.whole("load", 2).clamp(0, 2)).unwrap_or(2),
            psus: u32::try_from(spec.whole("psus", 12).clamp(2, 12)).unwrap_or(12) / 2 * 2,
            limit: u32::try_from(spec.whole("limit", 1200).clamp(400, 1400)).unwrap_or(1200),
            lost: spec.flag("lost"),
        }
    }

    fn gpu_want(&self, limit: u32) -> f64 {
        GPU_W[self.load].min(f64::from(limit))
    }

    fn asked(&self, limit: u32) -> f64 {
        8.0 * self.gpu_want(limit) + rest_w(self.load)
    }

    /// Watts the PSUs that are working give.
    fn available(&self) -> f64 {
        let n = if self.lost { self.psus / 2 } else { self.psus };
        f64::from(n) * PSU_KW * 1000.0
    }

    fn capped_at(&self, limit: u32) -> bool {
        self.asked(limit) > self.available() + 1e-9
    }

    fn capped(&self) -> bool {
        self.capped_at(self.limit)
    }

    /// Watts each GPU gets.
    fn gpu_gets(&self) -> f64 {
        if self.capped() {
            ((self.available() - rest_w(self.load)) / 8.0).max(0.0)
        } else {
            self.gpu_want(self.limit)
        }
    }

    fn drawn(&self) -> f64 {
        8.0 * self.gpu_gets() + rest_w(self.load)
    }

    fn nn(&self) -> f64 {
        f64::from(self.psus / 2) * PSU_KW * 1000.0
    }

    fn n1(&self) -> f64 {
        f64::from(self.psus - 1) * PSU_KW * 1000.0
    }

    /// Not capped here, and capped one step higher.
    fn highest(&self) -> bool {
        !self.capped() && self.limit < 1400 && self.capped_at(self.limit + 50)
    }

    fn down(&self) -> bool {
        self.available() < rest_w(self.load)
    }

    fn gpu_text(&self) -> String {
        if self.down() {
            "The PSUs left cannot carry even the rest of the node".to_owned()
        } else if self.capped() {
            format!(
                "GPUs capped at {} W each by the PSUs left",
                watts(self.gpu_gets())
            )
        } else {
            format!("GPUs run at {} W each, uncapped", watts(self.gpu_gets()))
        }
    }

    /// The same, inside a sentence.
    fn gpu_phrase(&self) -> String {
        if self.down() {
            "the PSUs left cannot carry even the rest of the node".to_owned()
        } else if self.capped() {
            format!(
                "the GPUs are capped at {} W each by the PSUs left",
                watts(self.gpu_gets())
            )
        } else {
            format!(
                "the GPUs run at {} W each, uncapped",
                watts(self.gpu_gets())
            )
        }
    }
}

impl Figure for Power {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let scale = 384.0 / 40_000.0;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} W asked of {} PSUs",
                LOADS[self.load],
                watts(self.asked(self.limit)),
                self.psus
            ),
        );
        // What is drawn, by component.
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!("Drawn: {} W", watts(self.drawn())),
        );
        let mut x = 8.0;
        let mut parts: Vec<(String, f64)> = vec![("GPUs".to_owned(), 8.0 * self.gpu_gets())];
        parts.extend(
            REST.iter()
                .map(|(name, w)| ((*name).to_owned(), w[self.load])),
        );
        for (i, (_, w)) in parts.iter().enumerate() {
            let width = w * scale;
            svg.rect(
                (x, 40.0, width.max(0.5), 14.0),
                0.0,
                &format!("lf-c{}", i + 1),
            );
            x += width;
        }
        let rows = [
            (
                format!(
                    "Available now: {} W{}",
                    watts(self.available()),
                    if self.lost { ", feed B lost" } else { "" }
                ),
                self.available(),
                self.drawn() <= self.available() + 1e-9,
            ),
            (
                format!("N+N promise, one feed: {} W", watts(self.nn())),
                self.nn(),
                self.asked(self.limit) <= self.nn() + 1e-9,
            ),
            (
                format!("N+1 promise, one PSU lost: {} W", watts(self.n1())),
                self.n1(),
                self.asked(self.limit) <= self.n1() + 1e-9,
            ),
        ];
        for (k, (label, w, ok)) in rows.iter().enumerate() {
            let y = 74.0 + k as f64 * 34.0;
            svg.text(
                (8.0, y),
                if *ok { "lf-small" } else { "lf-small lf-bad" },
                &format!("{label}{}", if *ok { "" } else { ": short" }),
            );
            svg.rect((8.0, y + 6.0, 384.0, 14.0), 3.0, "lf-box");
            svg.rect(
                (8.0, y + 6.0, (w * scale).clamp(0.5, 384.0), 14.0),
                3.0,
                if *ok { "lf-fill-good" } else { "lf-fill-bad" },
            );
        }
        for (i, (name, w)) in parts.iter().enumerate() {
            let x = 8.0 + (i % 2) as f64 * 196.0;
            let y = 178.0 + (i / 2) as f64 * 18.0;
            svg.rect((x, y - 9.0, 10.0, 10.0), 2.0, &format!("lf-c{}", i + 1));
            svg.text(
                (x + 16.0, y),
                "lf-small",
                &format!("{name} {} W", watts(*w)),
            );
        }
        svg.text(
            (8.0, 248.0),
            if self.capped() {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            &self.gpu_text(),
        );
        svg.text(
            (8.0, 268.0),
            "lf-tiny lf-muted",
            &format!(
                "GPU limit {} W; each PSU 3.2 kW (NVIDIA's DGX B300 figure)",
                watts(f64::from(self.limit))
            ),
        );
        svg.text(
            (8.0, 286.0),
            "lf-tiny lf-muted",
            "Bars to 40 kW. The split by component is the model's.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("load", "Load", &LOADS, self.load),
            slider(
                "psus",
                "PSUs installed",
                (2.0, 12.0, 2.0),
                f64::from(self.psus),
                self.psus.to_string(),
            ),
            slider(
                "limit",
                "GPU power limit",
                (400.0, 1400.0, 50.0),
                f64::from(self.limit),
                format!("{} W", watts(f64::from(self.limit))),
            ),
            toggle("lost", "Feed B lost", self.lost),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("load") {
            self.load = i.min(2);
        }
        if let Some(v) = action.set("psus") {
            self.psus = stop(v, 2, 12) / 2 * 2;
        }
        if let Some(v) = action.set("limit") {
            self.limit = stop(v / 50.0, 8, 28) * 50;
        }
        if action.pressed() == Some("lost") {
            self.lost = !self.lost;
        }
    }

    fn readout(&self) -> String {
        format!(
            "In {} with {} PSUs{} and a GPU limit of {} W, the node asks {} W of the {} W available and draws {} W; {}; N+N {} {} W and N+1 {} {} W.",
            LOADS[self.load],
            self.psus,
            if self.lost { " and feed B lost" } else { "" },
            watts(f64::from(self.limit)),
            watts(self.asked(self.limit)),
            watts(self.available()),
            watts(self.drawn()),
            self.gpu_phrase(),
            if self.asked(self.limit) <= self.nn() + 1e-9 {
                "holds within"
            } else {
                "fails, promising only"
            },
            watts(self.nn()),
            if self.asked(self.limit) <= self.n1() + 1e-9 {
                "holds within"
            } else {
                "fails, promising only"
            },
            watts(self.n1()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "psus" => is(want, f64::from(self.psus)),
            "load" => is(want, f64::from(u8::try_from(self.load).unwrap_or(0))),
            "lost" => flag(want, self.lost),
            "capped" => flag(want, self.capped()),
            "highest" => flag(want, self.highest()),
            "limit" => is(want, f64::from(self.limit)),
            _ => false,
        })
    }
}

// The NVL72: hgx-tray.

const SHELVES: usize = 8;
/// kW one shelf gives: six 5.5 kW PSUs, 33 kW, NVIDIA's required input
/// for a shelf, which the model takes as its output.
const SHELF_KW: f64 = 33.0;
/// The rack's power, NVIDIA's approximate figure.
const RACK_KW: f64 = 120.0;
/// The share of the rack's heat the liquid carries (the model's).
const LIQUID_SHARE: f64 = 0.85;

/// An NVL72 rack's shelves and coolant.
#[derive(Clone, Debug)]
pub struct Tray {
    failed: [bool; SHELVES],
    flow: u32,
    inlet: u32,
}

impl Tray {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            failed: [false; SHELVES],
            flow: u32::try_from(spec.whole("flow", 100).clamp(40, 300)).unwrap_or(100),
            inlet: u32::try_from(spec.whole("inlet", 30).clamp(20, 45)).unwrap_or(30),
        }
    }

    fn failed_count(&self) -> usize {
        self.failed.iter().filter(|f| **f).count()
    }

    #[allow(clippy::cast_precision_loss)]
    fn power(&self) -> f64 {
        (SHELVES - self.failed_count()) as f64 * SHELF_KW
    }

    fn carried(&self) -> bool {
        self.power() >= RACK_KW
    }

    fn outlet(&self) -> f64 {
        f64::from(self.inlet) + water_rise(RACK_KW * LIQUID_SHARE, f64::from(self.flow))
    }

    fn status(&self) -> String {
        if self.carried() {
            format!(
                "120 kW carried, {} kW to spare",
                tidy(self.power() - RACK_KW, 0)
            )
        } else {
            format!(
                "Short by {} kW: trays must be capped or stop",
                tidy(RACK_KW - self.power(), 0)
            )
        }
    }
}

impl Figure for Tray {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    #[allow(clippy::cast_precision_loss, clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "NVL72 rack: about 120 kW (NVIDIA's figure)",
        );
        svg.rect((8.0, 24.0, 180.0, 150.0), 6.0, "lf-c6");
        svg.text((98.0, 48.0), "lf-mid lf-small lf-bold", "18 compute trays");
        svg.text((98.0, 64.0), "lf-mid lf-tiny", "2 Grace, 4 Blackwell each");
        svg.text(
            (98.0, 94.0),
            "lf-mid lf-small lf-bold",
            "9 NVLink switch trays",
        );
        svg.text((98.0, 110.0), "lf-mid lf-tiny", "2 NVSwitch chips each");
        svg.text((98.0, 140.0), "lf-mid lf-tiny", "cold plates on CPUs, GPUs");
        svg.text((98.0, 156.0), "lf-mid lf-tiny", "networking, storage: air");
        for i in 0..SHELVES {
            let x = 200.0 + (i % 2) as f64 * 98.0;
            let y = 24.0 + (i / 2) as f64 * 38.0;
            let bad = self.failed[i];
            let label = format!(
                "Power shelf {}, {}",
                i + 1,
                if bad { "failed" } else { "working, 33 kW" }
            );
            svg.hit(&format!("shelf:{i}"), &label, |s| {
                s.rect(
                    (x, y, 92.0, 32.0),
                    4.0,
                    if bad { "lf-box lf-fill-bad" } else { "lf-c4" },
                );
                s.text(
                    (x + 46.0, y + 14.0),
                    "lf-mid lf-small",
                    &format!("Shelf {}", i + 1),
                );
                s.text(
                    (x + 46.0, y + 27.0),
                    if bad {
                        "lf-mid lf-tiny lf-bad"
                    } else {
                        "lf-mid lf-tiny"
                    },
                    if bad { "failed" } else { "33 kW" },
                );
            });
        }
        svg.text(
            (8.0, 196.0),
            "lf-small",
            &format!(
                "Shelves working: {} of 8, {} kW to the busbar",
                SHELVES - self.failed_count(),
                tidy(self.power(), 0)
            ),
        );
        svg.text(
            (8.0, 214.0),
            if self.carried() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &self.status(),
        );
        svg.text(
            (8.0, 236.0),
            "lf-small",
            &format!("Coolant {} L/min, in at {} °C", self.flow, self.inlet),
        );
        svg.text(
            (8.0, 254.0),
            "lf-small",
            &format!(
                "Liquid carries {} kW: out at {} °C",
                tidy(RACK_KW * LIQUID_SHARE, 0),
                tidy(self.outlet(), 1)
            ),
        );
        svg.text(
            (8.0, 278.0),
            "lf-tiny lf-muted",
            "Press a shelf to fail it or bring it back.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "flow",
                "Coolant flow",
                (40.0, 300.0, 10.0),
                f64::from(self.flow),
                format!("{} L/min", self.flow),
            ),
            slider(
                "inlet",
                "Coolant in",
                (20.0, 45.0, 1.0),
                f64::from(self.inlet),
                format!("{} °C", self.inlet),
            ),
            button("restore", "Bring every shelf back", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("flow") {
            self.flow = stop(v / 10.0, 4, 30) * 10;
        }
        if let Some(v) = action.set("inlet") {
            self.inlet = stop(v, 20, 45);
        }
        if action.pressed() == Some("restore") {
            self.failed = [false; SHELVES];
        }
        if let Some(i) = action.hit("shelf:").and_then(|i| i.parse::<usize>().ok())
            && i < SHELVES
        {
            self.failed[i] = !self.failed[i];
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} of 8 power shelves give {} kW against the rack's 120 kW: {}; coolant at {} L/min enters at {} °C and leaves the cold plates at {} °C carrying {} kW.",
            SHELVES - self.failed_count(),
            tidy(self.power(), 0),
            if self.carried() {
                format!(
                    "the rack is carried with {} kW to spare",
                    tidy(self.power() - RACK_KW, 0)
                )
            } else {
                format!(
                    "the rack is short by {} kW, so trays must be capped or stop",
                    tidy(RACK_KW - self.power(), 0)
                )
            },
            self.flow,
            self.inlet,
            tidy(self.outlet(), 1),
            tidy(RACK_KW * LIQUID_SHARE, 0),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "failed" => is(want, self.failed_count() as f64),
            "carried" => flag(want, self.carried()),
            "flow" => is(want, f64::from(self.flow)),
            "outlet_at_most" => want.parse::<f64>().is_ok_and(|x| self.outlet() <= x + 1e-9),
            _ => false,
        })
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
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

    #[test]
    fn the_numbers_of_the_text() {
        // Power at N+N.
        assert_eq!(tidy(6.0 * PSU_KW, 1), "19.2");
        assert_eq!(tidy(6.0 * PSU_KW - NODE_MAX_KW, 1), "4.2");
        assert_eq!(tidy(6.0 * 3.3, 1), "19.8");
        assert_eq!(tidy(6.0 * 3.3 - NODE_MAX_KW, 1), "4.8");
        assert_eq!(tidy(6.0 * PSU_KW - NODE_TYPICAL_KW, 1), "4.7");
        assert_eq!(tidy(3.0 * PSU_KW, 1), "9.6");
        assert_eq!(tidy(5.0 * PSU_KW, 1), "16");
        assert_eq!(tidy(4.0 * PSU_KW, 1), "12.8");
        assert_eq!(tidy(10.0 * PSU_KW, 1), "32");
        // 16 A at 200 V.
        assert_eq!(tidy(200.0 * 16.0 / 1000.0, 1), "3.2");
        assert_eq!(168 - 123, 45);
        assert_eq!(600 - 75, 525);
        // PCIe and the NIC.
        assert_eq!(tidy(x16_gbs(false), 2), "63.02");
        assert_eq!(tidy(x16_gbs(true), 0), "128");
        assert_eq!(tidy(2.0 * 32.0 * 16.0 / 8.0, 0), "128");
        assert!(NIC_GBPS / 8.0 > x16_gbs(false) && NIC_GBPS / 8.0 < x16_gbs(true));
        // Air.
        assert_eq!(tidy(cfm_m3s(1.0), 7), "0.0004719");
        assert_eq!(tidy(cfm_m3s(NODE_CFM), 3), "0.708");
        assert_eq!(tidy(cfm_m3s(NODE_CFM) * AIR_RHO, 3), "0.85");
        let rise = air_rise(NODE_TYPICAL_KW, NODE_CFM);
        assert_eq!(tidy(rise, 2), "16.98");
        assert_eq!(tidy(rise, 1), "17");
        assert_eq!(tidy(air_rise(NODE_MAX_KW, NODE_CFM), 1), "17.6");
        assert_eq!(tidy(air_rise(NODE_TYPICAL_KW, 1350.0), 1), "18.9");
        assert_eq!(tidy(35.0 + rise, 0), "52");
        assert_eq!(tidy(rise / 60.0, 2), "0.28");
        assert_eq!(
            tidy(14500.0 / (1500.0 / 60.0 * AIR_RHO * AIR_CP), 2),
            "0.48"
        );
        // The model's split adds up to NVIDIA's typical draw.
        assert_eq!(watts(node_w(2)), "14\u{202f}500");
        assert_eq!(watts(node_w(1)), "9\u{202f}550");
        assert_eq!(watts(node_w(0)), "3\u{202f}100");
        assert_eq!(watts(rest_w(2)), "4\u{202f}900");
        let board = Board::new(&fig("hgx-board"));
        assert!((board.draw_w() - node_w(2)).abs() < 1e-9);
        assert!(
            (NVSWITCH_W + 4.0 * PCIE_SW_W - REST[0].1[2]).abs() < 1e-9
                && (2.0 * CPU_W - REST[1].1[2]).abs() < 1e-9
                && (8.0 * NIC_W + DPUS_W - REST[2].1[2]).abs() < 1e-9
                && (DRIVES_W - REST[3].1[2]).abs() < 1e-9
                && (12.0 * FAN_W - REST[4].1[2]).abs() < 1e-9
                && (GPU_TRAIN_W - GPU_W[2]).abs() < 1e-9
        );
        // A lost feed with 8 PSUs.
        assert_eq!(watts(4.0 * PSU_KW * 1000.0), "12\u{202f}800");
        assert_eq!(tidy((12_800.0 - 4_900.0) / 8.0, 1), "987.5");
        assert_eq!(watts1((12_800.0 - 4_900.0) / 8.0), "987.5");
        assert_eq!(watts(8.0 * 950.0 + rest_w(2)), "12\u{202f}500");
        assert_eq!(watts(8.0 * 1000.0 + rest_w(2)), "12\u{202f}900");
        assert_eq!(watts(12_800.0 / 8.0), "1\u{202f}600");
        assert_eq!(watts(7.0 * PSU_KW * 1000.0), "22\u{202f}400");
        assert_eq!(watts(5.0 * PSU_KW * 1000.0), "16\u{202f}000");
        // Lesson 1's model node: two 2.6 kW supplies from one feed.
        assert_eq!(tidy(2.0 * 2.6, 1), "5.2");
        // The NVL72.
        assert_eq!(tidy(6.0 * 5.5, 0), "33");
        assert_eq!(tidy(8.0 * 33.0, 0), "264");
        assert_eq!(tidy(8.0 * 33.0 / 2.0, 0), "132");
        assert_eq!(tidy(7.0 * 33.0, 0), "231");
        assert_eq!(tidy(3.0 * 33.0, 0), "99");
        assert_eq!(tidy(RACK_KW * LIQUID_SHARE, 0), "102");
        assert_eq!(tidy(water_rise(102.0, 100.0), 1), "14.6");
        // Racks.
        assert_eq!(4 * 4 + 1, 17);
        assert_eq!(5 * 4 + 1, 21);
    }

    #[test]
    fn the_tray_starts_whole() {
        let f = Board::new(&fig("hgx-board"));
        assert!(f.promise());
        assert_eq!(f.feed(false), 6);
        assert_eq!(f.feed(true), 6);
        assert_eq!(f.net_lost(), 0.0);
        let d = f.draw();
        assert!(d.contains("Draw 14\u{202f}500 W"));
        assert!(d.contains("N+N holds"));
        assert!(d.contains("Air 1\u{202f}500 CFM, warming 17 K"));
        assert!(d.contains("NIC 7") && d.contains("GPU 7") && d.contains("B6"));
        assert!(f.readout().contains("12 of 12 PSUs"));
    }

    #[test]
    fn inspecting_changes_nothing() {
        let mut f = Board::new(&fig("hgx-board"));
        f.act(&hit("psu:0"));
        assert!(f.psu[0]);
        assert!(f.said.contains("PSU A1: 3.2 kW"));
        f.act(&hit("gpu:3"));
        assert!(f.said.contains("PCIe switch 1"));
        f.act(&hit("nvs"));
        assert!(f.said.contains("NVSwitch"));
        f.act(&choose("mode", 1));
        f.act(&hit("gpu:3"));
        assert!(f.said.contains("Only PSUs, fans and NICs"));
        f.act(&hit("psu:99"));
        assert_eq!(Board::out(&f.psu), 0);
    }

    #[test]
    fn two_psus_one_a_feed_is_the_most() {
        let goal = "pulled=2&promise=1";
        let mut f = Board::new(&fig("hgx-board").set("mode", 1));
        assert!(!f.reached(goal));
        f.act(&hit("psu:0"));
        f.act(&hit("psu:1"));
        assert!(!f.promise());
        assert!(!f.reached(goal));
        assert!(f.draw().contains("N+N broken"));
        f.act(&hit("psu:1"));
        f.act(&hit("psu:7"));
        assert!(f.reached(goal));
        // Every subset of PSUs: the promise never survives three pulled,
        // and two pulled keep it only one from each feed.
        let mut most = 0;
        for mask in 0u32..1 << 12 {
            let mut g = Board::new(&fig("hgx-board"));
            for i in 0..12 {
                g.psu[i] = mask >> i & 1 == 0;
            }
            if g.promise() {
                let n = mask.count_ones();
                most = most.max(n);
                if n == 2 {
                    assert_eq!((mask & 0x3f).count_ones(), 1);
                }
            }
        }
        assert_eq!(most, 2);
    }

    #[test]
    fn a_nic_on_gpu5s_switch_halves_it() {
        let goal = "nics_out=1&gpu5=400";
        let f = Board::new(&fig("hgx-board").set("mode", 1));
        assert!(!f.reached(goal));
        let mut hits = Vec::new();
        for n in 0..8 {
            let mut g = f.clone();
            g.act(&hit(&format!("nic:{n}")));
            if g.reached(goal) {
                hits.push(n);
                assert!((g.gpu_gbps(4) - 400.0).abs() < 1e-9);
                assert!(g.draw().contains("800 Gb/s of network lost"));
            }
        }
        assert_eq!(hits, vec![4, 5]);
        // Both NICs of a switch out: its GPUs have none.
        let mut g = f.clone();
        g.act(&hit("nic:4"));
        g.act(&hit("nic:5"));
        assert_eq!(g.gpu_gbps(5), 0.0);
        assert!((g.draw_w() - 14_400.0).abs() < 1e-9);
        g.act(&press("reset"));
        assert_eq!(g.net_lost(), 0.0);
    }

    #[test]
    fn a_pulled_fan_warms_the_air() {
        let mut f = Board::new(&fig("hgx-board").set("mode", 1));
        f.act(&hit("fan:0"));
        assert_eq!(tidy(f.cfm(), 0), "1375");
        assert_eq!(tidy(f.draw_w(), 0), "14300");
        assert_eq!(tidy(f.rise().unwrap_or(0.0), 1), "18.3");
        assert!(f.draw().contains("F1"));
        assert!(f.readout().contains("pulled: F1"));
        for i in 1..12 {
            f.act(&hit(&format!("fan:{i}")));
        }
        assert!(f.rise().is_none());
        assert!(f.draw().contains("No fans"));
    }

    #[test]
    fn the_split_and_the_budgets() {
        let f = Power::new(&fig("hgx-power"));
        assert!(!f.capped());
        assert_eq!(watts(f.drawn()), "14\u{202f}500");
        assert_eq!(watts(f.nn()), "19\u{202f}200");
        assert_eq!(watts(f.n1()), "35\u{202f}200");
        assert!(f.draw().contains("Drawn: 14\u{202f}500 W"));
        // 10 PSUs are the fewest for N+N in training; 6 and 8 hold only N+1,
        // and 4 neither.
        for (n, nn, n1) in [
            (8, false, true),
            (10, true, true),
            (6, false, true),
            (4, false, false),
        ] {
            let g = Power::new(&fig("hgx-power").set("psus", n));
            assert_eq!(g.asked(g.limit) <= g.nn(), nn, "{n}");
            assert_eq!(g.asked(g.limit) <= g.n1(), n1, "{n}");
        }
    }

    #[test]
    fn a_lost_feed_caps_above_950_w() {
        let goal = "psus=8&load=2&lost=1&capped=0&highest=1";
        let mut f = Power::new(&fig("hgx-power"));
        assert!(!f.reached(goal));
        f.act(&set("psus", 8.0));
        f.act(&press("lost"));
        assert!(f.capped());
        assert_eq!(tidy(f.gpu_gets(), 1), "987.5");
        assert!(f.draw().contains("GPUs capped at 988 W"));
        let mut hits = Vec::new();
        for step in 8..=28 {
            f.act(&set("limit", f64::from(step * 50)));
            if f.reached(goal) {
                hits.push(f.limit);
            }
        }
        assert_eq!(hits, vec![950]);
        f.act(&set("limit", 950.0));
        assert!(f.readout().contains("draws 12\u{202f}500 W"));
        // Inference with the feed lost is never capped.
        f.act(&choose("load", 1));
        f.act(&set("limit", 1400.0));
        assert!(!f.capped());
        // Two PSUs with a feed lost cannot carry training's rest.
        let mut g = Power::new(&fig("hgx-power").set("psus", 2).set("lost", 1));
        assert!(g.down());
        assert!(g.draw().contains("cannot carry"));
        g.act(&set("psus", 7.0));
        assert_eq!(g.psus, 6);
    }

    #[test]
    fn four_shelves_can_fail() {
        let goal = "failed=4&carried=1";
        let mut f = Tray::new(&fig("hgx-tray"));
        assert!(!f.reached(goal));
        assert_eq!(tidy(f.power(), 0), "264");
        assert_eq!(tidy(f.outlet(), 1), "44.6");
        assert!(f.draw().contains("out at 44.6 °C"));
        for i in [0, 2, 5, 7] {
            f.act(&hit(&format!("shelf:{i}")));
        }
        assert!(f.reached(goal));
        assert!(f.draw().contains("12 kW to spare"));
        f.act(&hit("shelf:1"));
        assert!(!f.carried());
        assert!(f.draw().contains("Short by 21 kW"));
        // Every subset: four is the most, and any four do.
        let mut most = 0;
        for mask in 0u32..1 << 8 {
            let mut g = Tray::new(&fig("hgx-tray"));
            for i in 0..8 {
                g.failed[i] = mask >> i & 1 == 1;
            }
            if g.carried() {
                most = most.max(mask.count_ones());
            }
            if mask.count_ones() == 4 {
                assert!(g.reached(goal));
            }
        }
        assert_eq!(most, 4);
        f.act(&press("restore"));
        assert_eq!(f.failed_count(), 0);
    }

    #[test]
    fn more_flow_cools_the_plates() {
        let mut f = Tray::new(&fig("hgx-tray"));
        f.act(&set("flow", 200.0));
        assert_eq!(tidy(f.outlet(), 1), "37.3");
        f.act(&set("flow", 1000.0));
        assert_eq!(f.flow, 300);
        f.act(&set("inlet", 40.0));
        assert!(f.readout().contains("enters at 40 °C"));
        assert!(f.reached("outlet_at_most=45"));
    }
}
