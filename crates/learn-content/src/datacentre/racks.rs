//! Lesson 5: racks, cabling and optics.
//!
//! Its figures: a 42U rack filled with servers, switches and PDUs against
//! power, heat, weight and space; an optical link's loss and reach from
//! its module, fibre, length and connections; a 12-fibre MPO trunk between
//! two patch panels with its cords, traced fibre by fibre; and three links
//! of a cluster against copper, AOC, multimode and single-mode.
//!
//! Sources, read on 10 December 2026: the OCP Open Rack V3 Base
//! Specification, revision 1.0 (22 September 2022; its pages dated 24
//! August 2022), and the OCP wiki page
//! "Open Rack/SpecsAndDesigns" (through WebFetch); Rittal's product page
//! for the VX IT 5309166; Equinix's pages for AM3 and AM4; Lenovo Press
//! LP1611 (SR675 V3, updated 8 December 2026); NVIDIA's pages for the
//! MCP4Y10-Nxxx passive DAC (last updated 31 August 2026), the MCA4J80-Nxxx
//! active copper cable (24 August 2026), the MFS1S00-VxxxE AOC (28 January
//! 2024), the MMS4X00-NS400 specification and the MMS4X00-NM pages (its
//! Application Overview last updated 14 October 2024); Stordis'
//! S-QSFP-400G-SR8 datasheet; FS's 400G QSFP-DD SR8 datasheet (through
//! WebFetch); Cisco's 400G QSFP Transceiver Modules Data Sheet (updated 15
//! September 2026, through WebFetch's summary); IEEE's 802.3cm and 802.3bs
//! project pages and adopted objectives; Cisco's white paper "Best
//! Practices for Deploying Multimode Bidirectional Pluggable Transceivers"
//! (updated 17 November 2026, through WebFetch); NVIDIA's DGX SuperPOD
//! Cabling Data Centers Design Guide, "Cable Latency" (last updated 19
//! November 2025); Linux v7.0's net/ethtool/netlink.c; Prysmian's BendBright XS datasheet (November 2023); the OSFP
//! MSA specification, revision 5.22 (9 August 2025), and its home page;
//! the QSFP-DD MSA hardware specification, revision 7.1 (25 June 2024);
//! ethtool v6.19's source (ethtool.c, netlink/module-eeprom.c, cmis.c,
//! sff-common.c)
//! and its ethtool.8.in; Leviton's application notes on MPO and duplex
//! polarity (2020). Not readable here: Supermicro's and HPE's NVL72 pages,
//! Corning's, Belden's and L-com's polarity pages, OFS's 802.3cm paper,
//! Stordis' DR4 datasheet. The laptop output is Run 23 of laptop-runs.md;
//! the server output was taken on 10 December 2026. Every weight, power,
//! price, loss and rule inside a figure that is not named as a vendor's,
//! a standard's or an operator's is the model's.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![racks()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "rack-fill" => Box::new(Fill::new(spec)),
        "rack-optic" => Box::new(Optic::new(spec)),
        "rack-mpo" => Box::new(Mpo::new(spec)),
        "rack-reach" => Box::new(Reach::new(spec)),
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

/// A whole number as read, with thousands apart.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

/// `value` rounded to `places`, with thousands apart.
fn spaced(value: f64, places: usize) -> String {
    let text = tidy(value, places);
    let (int, frac) = text.split_once('.').unwrap_or((text.as_str(), ""));
    let int = int.parse::<u128>().map_or_else(|_| int.to_owned(), grouped);
    if frac.is_empty() {
        int
    } else {
        format!("{int}.{frac}")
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

/// The parts joined as read: "a, b and c".
fn listed(parts: &[String]) -> String {
    match parts {
        [] => "nothing".to_owned(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// An option index from a figure's parameter.
fn index(spec: &FigureSpec, name: &str, default: i64, max: usize) -> usize {
    usize::try_from(spec.whole(name, default))
        .unwrap_or(0)
        .min(max)
}

// Numbers of the text from the sources.

/// EIA-310's rack unit and OCP's OpenU, mm.
const U_MM: f64 = 44.45;
const OU_MM: f64 = 48.0;
/// Standard gravity, m/s².
const GRAVITY: f64 = 9.806_65;
/// Rittal's VX IT 5309166: height, mm; its three load ratings, N; its
/// footprint, 0.8 m by 1.0 m, m².
const RITTAL_MM: f64 = 2000.0;
const RITTAL_N: [f64; 3] = [15_000.0, 12_000.0, 10_000.0];
const RITTAL_M2: f64 = 0.8;
/// Equinix's raised-floor ratings, AM3 and AM4, kN/m².
const AM3_KN_M2: f64 = 12.0;
const AM4_KN_M2: f64 = 15.0;
/// Prysmian's BendBright XS group index at 1310 nm, and light's speed in
/// a vacuum, m/s.
const GROUP_INDEX: f64 = 1.467;
const LIGHT: f64 = 299_792_458.0;
/// NVIDIA's 800G twin-port 2×DR4 OSFP, W at most; OSFP ports in 1U; a
/// DGX B300's OSFP ports.
const NM_W: f64 = 17.0;
const OSFP_PER_U: f64 = 36.0;
const DGX_OSFP: f64 = 8.0;

/// Kilograms that weigh `newtons` under standard gravity.
fn kg(newtons: f64) -> f64 {
    newtons / GRAVITY
}

/// Lesson 3's feed: 3 × 32 A at 400 V and a power factor of 0.95, kW.
fn feed_kw() -> f64 {
    3_f64.sqrt() * 400.0 * 32.0 / 1000.0 * 0.95
}

/// Nanoseconds light takes through `m` metres at a group index `index`.
fn fibre_ns(m: f64, index: f64) -> f64 {
    m * index / LIGHT * 1e9
}

#[allow(clippy::too_many_lines)]
fn racks() -> Lesson {
    let mm42 = 42.0 * U_MM;
    let node = Fill::alone(NODE).unwrap_or([0; 4]);
    let dgx = Fill::alone(DGX).unwrap_or([0; 4]);
    let storage = Fill::alone(STORAGE).unwrap_or([0; 4]);
    let one_u = Fill::alone(0).unwrap_or([0; 4]);
    let best = Fill::with(&[0, 0, 4, 0, 1, 2]);
    let heavy = Fill::with(&[0, 19, 0, 0, 1, 2]);
    let margin = Optic::margin(SR8, OM4, 60, 2);
    let longest = Optic::longest(SR8, OM4, 4).unwrap_or(0);
    let dr4 = Optic::longest(DR4, OS2, 4).unwrap_or(0);
    let row_open = Reach::new(&fig("rack-reach"));
    let mut row_patched = row_open.clone();
    row_patched.patched = true;
    Lesson::new("datacentre", "racks", "Racks, cabling and optics", 50)
    .summary("Measure a rack in units and kilograms, fill it against power, heat, weight and space, choose copper, AOC or fibre by reach and price, work a link's optical budget and an MPO trunk's polarity, read a module's power class and what ethtool shows of it, and turn a fibre's length into latency.")
    .text(&format!(r##"
Lesson 4 carried the heat away. Next: putting it in racks.

**The 19-inch rack.** A rack is a steel frame with two pairs of vertical **mounting angles**, front and rear, drilled in a repeating pattern; equipment is screwed or slid between them. Equipment for it has a front panel 19 inches wide, 482.6 mm, across the ears screwed to the angles; its body fits the narrower opening between them (Lenovo gives its SR675 V3 "Width: 448 mm", LP1611). That is why it is a **19-inch rack**. Height is counted in **rack units**, U: 44.45 mm (1.75 in) each, the figure OCP's Open Rack V3 specification gives for "44.45mm EIA310-D rack units (RU)". A 1U server is one unit tall; lesson 2's DGX B300 is 10 RU.

A real one: Rittal's VX IT 5309166, a "Network/server rack VX IT with vented doors, pre-configured, with 482.6 mm (19") mounting angles": "Width: 800 mm", "Height: 2,000 mm", "Depth: 1,000 mm", 42 U, its angles with a "pitch pattern in accordance with the standard EIA 310 E" and "depth-variable". The two documents name different editions of EIA-310 (D and E); neither edition was read here. The depth a server needs sets where the rear angles go: Lenovo's 3U SR675 V3, the model node's original, is "depth: 892 mm" (LP1611). The **rails** a server slides on are its vendor's, fitted between the angles. The rack is 800 mm wide, {} mm more than the 482.6 mm of a 19-inch front panel; my reading is that the room beside it is for cables and lesson 3's vertical PDUs.
"##,
        whole(800.0 - 482.6),
    ))
    .about(
        "units",
        "How tall, in millimetres, is the mounting space of a 42U rack?",
        mm42,
        0.05,
        "mm",
        &format!(
            "{} mm: 42 × 44.45 mm, a little under 1.87 m.\n\nThe tempting 2 000 mm is the Rittal's height on its data sheet: the frame, roof and base take the other {} mm. A rack's height in U is the space for equipment, not the size of the cabinet, which is what decides whether it passes under a door or a cable tray.",
            spaced(mm42, 1),
            tidy(RITTAL_MM - mm42, 1),
        ),
    )
    .hint("A rack unit is 44.45 mm.")
    .text(&format!(r##"
**Open Rack.** The Open Compute Project's own racks are wider inside. Its wiki lists both kinds, "(19-inch EIA compatible and 21-inch Open Rack)", and the Open Rack V3 Base Specification (revision 1.0, 22 September 2022; its pages dated 24 August 2022) says "The rack supports IT Gear spacing for both 48mm vertical OpenU systems or 44.45mm EIA310-D rack units (RU)": an **OpenU**, OU, is 48 mm, so the {} mm of 42 U would hold {} OU, {} whole ones. The same specification sets "no formal requirements for external dimensions such as depth, height, & width of the frame". What it fixes is the power: lesson 3's **busbar** up the back, headed "48V Busbar" with 51 V or 54 V as its nominal options, fed from shared power shelves; each piece of IT gear takes power through an input connector whose power and ground contacts are rated at least "100A continuous". The NVL72 of lesson 2 is built this way, its 1RU trays on a 50 to 51 V DC busbar fed by eight power shelves.

Why the largest operators chose it is not argued in anything read here. My reading: one shelf of large PSUs shared by a rack replaces two small ones in every server, so the conversion is done once a rack, at the shelf's efficiency; a tray slides onto the busbar with no cord to plug; and the wider bay leaves room for more boards side by side.
"##,
        spaced(mm42, 1),
        tidy(mm42 / OU_MM, 1),
        whole((mm42 / OU_MM).floor()),
    ))
    .text(&format!(r##"
**What fills a rack first.** Four limits. For GPU servers in this course's hall, in the order they bite:

- **Power.** The hall gives each rack the course's 20 kW; lesson 3's feed of 3 × 32 A at 400 V carries {} kW at a power factor of 0.95, so the hall's limit is the lower.
- **Cooling.** Every watt becomes heat (lesson 4), and air carries about 20 kW a rack in that lesson's model.
- **Weight.** Rittal rates the VX IT at "Load capacity 15,000 N" (both mounting levels together), "Max. load capacity (static) per enclosure to UL 2416 12,000 N" and "Dynamic load capacity (moving on transport module) up to 10,000 N". Under standard gravity, 9.806 65 m/s², those are {}, {} and {} kg. The floor has its own limit: Equinix gives AM3, in Amsterdam, "Floor Load Capacity Raised: 251 psf (12 kN/m 2 )" and AM4 "313 psf (15 kN/m 2 )". Spread over the Rittal's own 0.8 m × 1.0 m, 12 kN/m² is {} kN, {} kg for the rack and all in it; at AM4's rating, {} kg. Spreading it over the footprint alone is my simplification: how a hall shares its rating among tiles and aisles is its operator's rule, not read here; and a floor is also rated for point loads, the weight on each foot, castor or raised-floor pedestal, which a spread load hides. The course takes 1 000 kg a rack, rack included, as the model's limit.
- **Space.** 42 U, last. So a GPU rack in this hall is half empty on purpose: lesson 2's four nodes and two switches fill 14 of its 42 U, and the rest gets the blanking panels of lesson 4.
"##,
        tidy(feed_kw(), 1),
        whole(kg(RITTAL_N[0])),
        whole(kg(RITTAL_N[1])),
        whole(kg(RITTAL_N[2])),
        tidy(AM3_KN_M2 * RITTAL_M2, 1),
        whole(kg(AM3_KN_M2 * RITTAL_M2 * 1000.0)),
        whole(kg(AM4_KN_M2 * RITTAL_M2 * 1000.0)),
    ))
    .figure(
        fig("rack-fill"),
        "A 42U rack as a model. Pick a kind and add or remove one; press a box in the rack to pick its kind. From vendors: the rack's own 138 kg (Rittal's VX IT 5309166, net weight); the model node after Lenovo's SR675 V3 (LP1611), 3U and 39.5 kg (its SXM5 model), at lesson 2's 4 kW and four GPUs; the DGX B300 by NVIDIA, 10 RU, 168 kg, 15 kW maximum for power and 14.5 kW typical for heat, eight GPUs. The model's: a 1U server of 0.5 kW and 18 kg; a 2U storage server of 0.7 kW and 45 kg; a 1U switch of 0.5 kW and 10 kg (two are lesson 2's 1 kW); a PDU of 0U and 10 kg, at most two, A and B. Limits: power 20 kW (the hall's), heat 20 kW (air's, lesson 4), weight 1 000 kg with the rack, space 42 U; nothing is added past 42 U. The rack works when it has both PDUs, a switch if it has servers, and is within every limit. Its tightest limit is the one with the largest share used, power first on a tie. Switches are drawn at the top, everything else from the bottom.",
    )
    .goal(
        "mostgpu",
        "Fill the rack with as many GPUs as will work: within every limit, with both PDUs and a switch.",
        fig("rack-fill"),
        "gpus=16&fits=1",
        &format!(
            "16 GPUs: four model nodes, a switch and both PDUs, {} kW, {} U and {} kg; lesson 2's second switch makes it 17 kW and 14 U, still within. A fifth node needs {} kW with the switch. A DGX B300 holds eight GPUs at 15 kW: with one model node beside it, {} kW and 12 GPUs, and a second DGX B300 would make {} kW. Power stops it, and heat at the same point: in this hall every watt is heat and air carries what the hall feeds. The rack is {} U empty.\n\nThe tempting 52 GPUs are 13 nodes, the count by space alone. Space is the last limit to bite in a GPU rack; that is the half-empty rack.",
            tidy(f64::from(best.power()) / 1000.0, 1),
            best.used(),
            spaced(f64::from(best.weight()) / 10.0, 1),
            tidy(f64::from(Fill::with(&[0, 0, 5, 0, 1, 2]).power()) / 1000.0, 1),
            tidy(f64::from(Fill::with(&[0, 0, 1, 1, 1, 2]).power()) / 1000.0, 1),
            tidy(f64::from(Fill::with(&[0, 0, 0, 2, 1, 2]).power()) / 1000.0, 1),
            RACK_U - best.used(),
        ),
    )
    .hint("Add model nodes one at a time and watch the power bar.")
    .text(&format!(r##"
**Each limit on its own.** With two PDUs and one switch in the rack (1 U, 0.5 kW and 30 kg, so 168 kg with the rack), what is left for servers is 41 U, 19.5 kW of power and of heat, and 832 kg. Model nodes: {} by power and {} by heat (19.5 / 4, rounded down), {} by weight (832 / 39.5), {} by space (41 / 3). DGX B300s: {} by power (19.5 / 15) and {} by heat (19.5 / 14.5), {} by weight, {} by space. The figure prints these for the kind you pick.

GPU servers run out of power long before space or weight. Now predict before you try: a rack of the model's 2U storage servers, 0.7 kW and 45 kg each. Which limit stops it, and after how many?
"##,
        node[0], node[1], node[2], node[3],
        dgx[0], dgx[1], dgx[2], dgx[3],
    ))
    .goal(
        "heavy",
        "Fill the rack until its weight is over the limit while its power is still within it.",
        fig("rack-fill"),
        "weight=1&power=0",
        &format!(
            "Storage servers: 19 of them with a switch and both PDUs weigh {} kg at {} kW in {} U; 18 weigh {} kg. Alone, storage fits {} by power and heat, {} by weight and {} by space, the only kind of the four whose weight count is the smallest (1U servers: {} by power before {} by weight). The quick test is kilograms per kilowatt against the rack's 1 000 kg over 20 kW, 50 kg a kW: storage is {} kg a kW, a model node {} and a DGX B300 {} (my rule of thumb; it ignores the rack's own weight and the switch).\n\nThe tempting move is DGX B300s, the heaviest boxes at 168 kg. But a second one takes the rack to {} kW at only {} kg: power long before weight. What loads a floor first is many kilograms for each kilowatt, not the heaviest box.",
            spaced(f64::from(heavy.weight()) / 10.0, 1),
            tidy(f64::from(heavy.power()) / 1000.0, 1),
            heavy.used(),
            spaced(f64::from(Fill::with(&[0, 18, 0, 0, 1, 2]).weight()) / 10.0, 1),
            storage[0],
            storage[2],
            storage[3],
            one_u[0],
            one_u[2],
            tidy(45.0 / 0.7, 0),
            tidy(39.5 / 4.0, 1),
            tidy(168.0 / 15.0, 1),
            tidy(f64::from(Fill::with(&[0, 0, 0, 2, 1, 2]).power()) / 1000.0, 1),
            spaced(f64::from(Fill::with(&[0, 0, 0, 2, 1, 2]).weight()) / 10.0, 1),
        ),
    )
    .hint("Pick 2U storage and keep adding; the weight bar moves faster than the power bar.")
    .text(r##"
**Cables in a row.** Servers connect to switches, and where the switch stands is a choice. **Top of rack** (ToR): a switch in each rack, short cables inside it, and fewer, longer links from it to the next layer of the network. **End of row** (EoR): the switches stand in a rack at the end of the row, and every server's cable runs there. Long runs between racks end on **patch panels**, rows of ports fixed in a rack and joined behind by a permanent **trunk** cable, so a change is a short cord at the front, not a new cable under the floor; and every cable and port is **labelled** at both ends, because thousands of links cannot be traced by hand. These are the usual trade-offs as I know them; no document read for this lesson sets them out.

**Copper or light.** NVIDIA's passive **DAC** (direct-attach copper) for its twin-port 2 × 400G OSFP, the MCP4Y10, comes in lengths from 0.5 to 2 m, carries eight lanes of 100G PAM4, and NVIDIA calls DAC "the lowest-cost, lowest-latency, near zero power consuming" choice. Its **active copper** cable, the MCA4J80, adds an equalising chip to reach 5 m at 1.5 W an end. Past that: an **AOC** (active optical cable, transceivers and fibre sealed in one piece; NVIDIA's MFS1S00 for 200G runs up to 100 m at 4.35 W an end, typical), or separate transceivers and fibre. The networks course's *topologies* lesson gave the reason in cost: optical cables "have a higher fixed cost (y-intercept) but a lower cost per unit distance (slope)", with Kim, Dally, Scott and Abts' crossover "at 10m"; and its *fabrics* lesson gave the lane rates, HDR 50, NDR 100 and XDR 200 Gb/s. My reading: the faster the lane, the shorter the copper.
"##)
    .text(r##"
**Fibre.** **Multimode** fibre carries light from cheap 850 nm lasers (the VCSELs of Stordis' SR8 below) over tens of metres; its grades are OM3, OM4 and OM5. **Single-mode** fibre (OS2 is its cabling grade) uses 1310 nm and longer, and reaches kilometres. Which grade does what is from memory here: no cabling standard was read. What a link reaches is set by its **PMD** (physical medium dependent sublayer) in IEEE 802.3. The 802.3cm project (approved 30 January 2020) had as its objective "400 Gb/s operation over 8 pairs of MMF with lengths up to at least 100m": 400GBASE-SR8. FS gives its SR8 module "up to 70m using OM3 multimode fiber or 100m using OM4". 802.3bs (approved 6 December 2017) set objectives of "At least 500 m of SMF" and "At least 2 km of SMF", among others; Cisco gives its QSFP-400G-DR4 500 m with a maximum insertion loss of 3 dB, and FR4 (a later IEEE PMD) 2 km at 4 dB.

**The optical budget.** A transmitter sends at least some power, a receiver needs at least some, and everything between may lose no more than the difference, less what is set aside for penalties such as dispersion. Powers are in **dBm**, decibels above a milliwatt, so the difference is in dB and losses simply add. Stordis' 400G SR8: "Transmit min / max -6 dBm / 4 dBm", "Receiver min / max -7.9 dBm / 4 dBm (over-load)", "Power Budget 1.9 dB". That 1.9 dB equals −6 − (−7.9) is how Stordis chose its figures, not how IEEE builds a budget, which also sets power aside for penalties (Stordis lists a separate "Transmit and Dispersion Penalty"). IEEE's budget for these PMDs is 1.9 dB of **channel insertion loss** over 100 m of OM4: 3.5 dB/km of fibre and 1.5 dB for all connections together. Cisco's white paper "Best Practices for Deploying Multimode Bidirectional Pluggable Transceivers" (updated 17 November 2026, read through WebFetch) puts it "in line with IEEE (1.5 dB connection allocation plus 3.5 dB/km fiber attenuation at 850 nm)", citing IEEE 802.3 Clause 150's cabling model, with 0.35 dB of fibre and about 1.55 dB for connectors at 100 m; TIA-568 allows up to 0.75 dB a mated pair. That paper's figures are for 802.3cm's bidirectional PMD; the SR8 table of 802.3cm itself was not read. Each **connection** is a mated pair of connectors or a splice; single-mode fibre loses far less (Prysmian gives its BendBright XS fibre at most 0.35 dB/km at 1310 nm, for the fibre; cabled values are higher). What is left over is the **margin**, kept for dirt, ageing and repairs.
"##)
    .about(
        "margin",
        "Stordis' SR8 on 60 m of OM4 with two connections of 0.4 dB each, at 3.5 dB/km: how many dB of margin are left of its 1.9 dB budget?",
        f64::from(margin) / 1e6,
        0.005,
        "dB",
        &format!(
            "{} dB. The fibre: 0.06 km × 3.5 dB/km = 0.21 dB. The connections: 2 × 0.4 = 0.8 dB. Loss {} dB; margin 1.9 − {} = {} dB.\n\nThe tempting 1.69 dB forgets the connections. At the lengths inside a hall, connections cost more than the fibre: here almost four times as much. Taking 3.5 dB as per metre gives 210 dB of loss, a link that could never light.",
            tidy(f64::from(margin) / 1e6, 4),
            tidy(f64::from(Optic::loss(OM4, 60, 2)) / 1e6, 4),
            tidy(f64::from(Optic::loss(OM4, 60, 2)) / 1e6, 4),
            tidy(f64::from(margin) / 1e6, 4),
        ),
    )
    .hint("Fibre loss is dB/km × km; add 0.4 dB a connection; subtract from 1.9.")
    .figure(
        fig("rack-optic"),
        "One link as a model. Pick the module and the fibre, and set the length and the number of connections, each the model's 0.4 dB (TIA-568 allows up to 0.75 dB a mated pair); four of them, 1.6 dB, already exceed IEEE's 1.5 dB allocation for all connections. Budgets: SR8 1.9 dB (IEEE's channel insertion loss, as Cisco's white paper gives it, and Stordis' power budget), DR4 3 dB (Cisco's maximum insertion loss). Reaches: SR8 100 m on OM4 and 70 m on OM3 (FS), DR4 500 m on single-mode (Cisco). Fibre loss: 3.5 dB/km for OM3 and OM4 (IEEE's, as Cisco gives it), 0.35 dB/km for single-mode (Prysmian's fibre). The model's rules: SR8 runs only on multimode and DR4 only on single-mode; a link works when its loss is within the budget and its length within the reach. OM3 and OM4 differ here only in reach.",
    )
    .goal(
        "longest",
        "With SR8 on OM4 and four connections, find the longest run that still links (to the slider's 5 m).",
        fig("rack-optic"),
        "module=sr8&fibre=om4&conns=4&longest=1",
        &format!(
            "{longest} m: {} dB of fibre and 1.6 dB of connections, {} dB, within 1.9; {} m would be {} dB. Four connections take 1.6 dB of the 1.9, and the 0.3 dB left is {} m of fibre at 3.5 dB/km: with four of them, the connections, not the fibre, set how far this link reaches.\n\nThe tempting 100 m is SR8's reach on OM4. Reach is what the module can do with the budget to spare; four connections at 0.4 dB spend more of it than IEEE's connection allocation of 1.5 dB does, and the run must shrink.",
            tidy(f64::from(Optic::loss(OM4, longest, 0)) / 1e6, 4),
            tidy(f64::from(Optic::loss(OM4, longest, 4)) / 1e6, 4),
            longest + 5,
            tidy(f64::from(Optic::loss(OM4, longest + 5, 4)) / 1e6, 4),
            tidy((1_900_000.0 - 1_600_000.0) / 3500.0, 1),
        ),
    )
    .hint("Set four connections first, then shorten the run 5 m at a time from 100.")
    .choice(
        "triple",
        &format!("From SR8 over {longest} m of OM4 with four connections, which one change makes the longest working run at least three times as long?"),
        &[
            "OM3 in place of OM4",
            "Two connections instead of four",
            "DR4 modules on single-mode fibre",
            "SR8 modules on single-mode fibre",
        ],
        2,
        &format!(
            "DR4 on single-mode: {dr4} m, {} times as long. At {dr4} m its loss is {} dB of its 3 dB, so its reach stops it, not its budget.\n\nThe tempting change is fewer connections: with two, the loss would allow {} m of OM4, but SR8's reach on OM4 is 100 m, only {} times {longest}. OM3 is shorter still ({} m, its reach); and SR8's 850 nm multimode light on single-mode fibre is no link at all in this model.",
            tidy(f64::from(dr4) / f64::from(longest), 1),
            tidy(f64::from(Optic::loss(OS2, dr4, 4)) / 1e6, 4),
            tidy((1_900_000.0 - 800_000.0) / 3500.0, 0),
            tidy(100.0 / f64::from(longest), 2),
            Optic::longest(SR8, OM3, 4).unwrap_or(0),
        ),
    )
    .with(fig("rack-optic"))
    .text(&format!(r##"
**Form factors.** A transceiver is a module in a cage on the switch or NIC, shaped by a **multi-source agreement** (MSA) among vendors. QSFP-DD and OSFP have eight electrical lanes; SFP28 and QSFP28, older and smaller, have one and four (from memory: their MSAs were not read). The OSFP MSA's site: "8x high speed electrical lanes that support up to 400 Gbps (8x50G), 800 Gbps (8x100G), or 1.6 Tbps (8x200G)", and "Up to 36 OSFP ports are supported in 1 U front panel". The QSFP-DD hardware specification (revision 7.1, 25 June 2024) runs its lanes at 50 Gb/s (QSFP-DD), 100 (QSFP-DD800) and 200 (QSFP-DD1600).

Both define **power classes**, read from the module's own memory: QSFP-DD's Table 12 has classes of 1.5, 3.5, 7, 8, 10, 12, 14 and more than 14 W, and the OSFP specification (revision 5.22, 9 August 2025) the same steps, with up to 33.0 W for an OSFP or OSFP800 module and 42.9 W for an OSFP1600 (its Table 15-9). Why OSFP is the larger: "The standard OSFP form factor has an integrated heatsink for improved thermal performance". NVIDIA's twin-port 800G 2 × DR4 OSFP, the MMS4X00-NM, draws up to 17 W: 36 of them in 1U are {} W of optics alone, and a DGX B300's eight OSFP ports for ConnectX-8 at 800 Gb/s would draw {} W if each held a 17 W module; this twin-port part is a switch module, and a ConnectX-8 port takes a different one, not read here.
"##,
        whole(OSFP_PER_U * NM_W),
        whole(DGX_OSFP * NM_W),
    ))
    .text(r##"
**MPO.** Parallel modules give each lane its own fibre each way: SR8 has eight pairs, so Stordis' has an "MTP/MPO-16" connector; NVIDIA's 400G DR4 has four pairs on an "MPO-12/APC", eight of its twelve fibres used. An **MPO** connector holds a row of fibres; MPO trunks between patch panels, broken out at the panels into duplex ports, carry ordinary two-fibre links too.

**Polarity.** Every fibre must run from a transmitter to a receiver. A duplex link has two fibres that must cross on the way, once; cross them twice, or not at all, and transmitter meets transmitter and nothing lights. ANSI/TIA-568.3-D names three methods for it, as Leviton's application notes describe them: a **type A** trunk runs straight, position 1 to 1; **type B** reverses, so the fibre "from position 12 arrives in position 1"; **type C** swaps each pair. Patch cords are **A-to-B** (crossed) or **A-to-A** (straight): "Method A and Polarity A/A channels - will commonly require an A/A patch cord on one end and an A/B cords on the other. Method B, Method C and Polarity A/B channels - will commonly require A/B cords on both ends of the channel", and Method B "does require management by the installing contractor of cassettes in pre-determined pairs". The same care shows in NVIDIA's guide for its single-mode modules: "NVIDIA supplies crossover, single mode fiber cables up to 100-meters. For length from 100-to-500-meters, a crossover fiber segment must be implemented in the link".

The figure below covers duplex breakouts only. Parallel modules such as SR8 and DR4 plug an MPO straight in, and there the trunk's flips must bring each transmitter position onto a receiver position; and a key-up to key-up mating, Method B's, cannot take angled (APC) connectors such as the DR4's (reported from a Corning paper on polarity, which was not read here). TIA-568.3-D itself was not read, so nothing is said here of what it prescribes for parallel links.
"##)
    .figure(
        fig("rack-mpo"),
        "A 12-fibre trunk between two patch panels as a model. Each panel has six duplex ports; port n is trunk positions 2n − 1 and 2n. Your transceiver is at port 1 of the near panel; pick the far end and its port. A transceiver sends on its A side and receives on its B side; an A-to-B cord crosses the pair and an A-to-A cord does not; the trunk is type A (position i to i), B (i to 13 − i) or C (pairs swapped). The figure traces each transmitter's light to where it lands; a loopback plug joins its port's two fibres. Both panels are the same in the model: real Method B cassettes come in pairs (Leviton), which it does not model. The method named is Leviton's reading of TIA-568's.",
    )
    .goal(
        "duplex",
        "Wire a working duplex link by Method B.",
        fig("rack-mpo"),
        "method=b&up=1",
        "A type B trunk, A-to-B cords at both ends, and the far transceiver at port 6. Your transmitter's cord crosses it to position 2; the trunk takes 2 to 11, port 6's A side; the far cord crosses it to the far receiver; the far transmitter comes back the same way. Port 1 meets port 6 because a type B trunk reverses the row: with the far transceiver at port 1 the light lands on a port with nothing in it. In the model both panels are alike, so port 1 meets port 6; a real Method B channel uses a matched pair of cassettes so that port 1 meets port 1.\n\nThe rule beneath all three methods: a duplex link lights when the light crosses the pair an odd number of times. An A-to-B cord crosses once, an A-to-A cord not at all, a type A trunk not at all, a type B or C trunk once. Method A is 1 + 0 + 0, Methods B and C are 1 + 1 + 1. The tempting wiring is where the figure starts: a type A trunk with A-to-B cords at both ends crosses twice, and each transmitter meets the other.",
    )
    .hint("Pick the type B trunk and A-to-B cords, then find the far port where your light lands.")
    .goal(
        "ownrx",
        "Make your own receiver light from your own transmitter.",
        fig("rack-mpo"),
        "own=1",
        "A loopback plug at the far port your port reaches: port 1 through a type A or C trunk, port 6 through type B. The light goes out on one fibre and comes back on the other, so it crosses the trunk and your cord twice each and the plug once: always an odd count, and it lands on your receiver whatever the cords and the trunk type.\n\nSo a loopback test proves that the fibres are whole and which far port they reach, and that is all. The tempting conclusion, that a link which passed a loopback test is wired right, is wrong: put the far transceiver back with the wrong cord and both transmitters meet each other.",
    )
    .hint("Choose the loopback plug as the far end and move it along the ports.")
    .text(r##"
**What a module says about itself.** A pluggable module keeps a memory map its host can read: its identity, its power class and live diagnostics. `ethtool -m` reads it: "Retrieves and if possible decodes the EEPROM from plugin modules, e.g SFP+, QSFP. If the driver and module support it, the optical diagnostic information is also read and decoded." ethtool 6.19's source (netlink/module-eeprom.c) picks the decoder by the module's identifier: SFP by SFF-8079 and SFF-8472, QSFP, QSFP+ and QSFP28 by SFF-8636, and QSFP-DD, OSFP and the other CMIS kinds by **CMIS**, the common management interface now kept by the OIF. For a CMIS module it prints, among others, "Laser tx bias current (Channel 1)", "Transmit avg optical power (Channel 1)" and "Rcvr signal avg optical power (Channel 1)", and thresholds such as "Module temperature high alarm threshold". No optical module was within reach for this lesson, so no such output is shown.

This course's server is a cloud VM with a virtual NIC; ethtool 6.19 was already installed (10 December 2026, `...` marks lines left out):

```
$ ethtool -i enp0s6
driver: virtio_net
version: 1.0.0
...
bus-info: 0000:00:06.0
supports-statistics: yes
supports-test: no
supports-eeprom-access: no
...
$ ethtool -m enp0s6
netlink error: Operation not permitted
```

As an ordinary user the request is refused: the kernel reads module memory only for an administrator (Linux's net/ethtool/netlink.c marks the module-EEPROM request `GENL_UNS_ADMIN_PERM`). `supports-eeprom-access: no` in `-i` is about something else: the NIC's own EEPROM, which `ethtool -e` dumps (ethtool prints it from the driver's `eedump_len`), not a plugged module's.
"##)
    .text(&format!(r##"
The two laptops joined by a 1 Gb/s cable (Run 23) show the copper side. `ethtool -m` with sudo gives `netlink error: Operation not supported` at both ends: an RJ45 port has no module. What the link agreed, on laptopone:

```
$ ethtool enp3s0
netlink error: Operation not permitted
Settings for enp3s0:
...
	Speed: 1000Mb/s
	Duplex: Full
	Auto-negotiation: on
	master-slave cfg: preferred slave
	master-slave status: slave
	Port: Twisted Pair
...
```

and laptoptwo says `master-slave status: master`. Every error counter of `ethtool -S` is 0 at both ends. laptopone's `tx_packets: 6240691` and laptoptwo's `rx_packets: 6240348` are 343 apart; the other way, laptopone received 321 more than laptoptwo counts as sent, which no loss can explain: the two counters did not start together (laptoptwo was up 7:18 to laptopone's 7:44, so booted 26 minutes later). The numbers cannot show a loss; no error or `rx_missed` counter moved, though laptopone's `ip -s link` shows one TX packet dropped. The networks course's *measuring* lesson compared these counters with `ip -s link`. A cable test (`ethtool --cable-test`) would report each pair of the cable, but it takes the link down, so it was not run.

**Light in glass is slower.** Light crosses a vacuum at 299 792 458 m/s; a pulse in fibre at that speed divided by the fibre's **group index**. Prysmian gives BendBright XS an "Effective group index" of 1.467 at 1310 nm and 1.468 at 1550 nm. NVIDIA's guide for its twin-port 800G single-mode module says of its two fibre cables: "Both fibers should be the approximately same length to avoid inducing different latency delays in the fibers (4.5ns/meter)". That figure would mean a group index of {}, too low for silica; NVIDIA's DGX SuperPOD cabling guide (last updated 19 November 2025) says instead that "latency due to cable length is roughly 5 ns per meter, for both InfiniBand and Ethernet cables".
"##,
        tidy(LIGHT * 4.5e-9, 2),
    ))
    .about(
        "latency",
        "How many nanoseconds does light take through 100 m of BendBright XS at 1310 nm, one way, with its group index of 1.467?",
        fibre_ns(100.0, GROUP_INDEX),
        1.0,
        "ns",
        &format!(
            "About {} ns: 100 m × 1.467 / 299 792 458 m/s, {} ns a metre, in line with NVIDIA's \"roughly 5 ns per meter\"; the 4.5 ns a metre of NVIDIA's module guide would give {} ns, too little for glass.\n\nThe tempting {} ns forgets the index: that is light in a vacuum. Half a microsecond is what a 100 m run across a hall costs each way, on top of every switch, and no faster part buys it back; only a shorter cable does.",
            whole(fibre_ns(100.0, GROUP_INDEX)),
            tidy(fibre_ns(1.0, GROUP_INDEX), 2),
            whole(100.0 * 4.5),
            whole(fibre_ns(100.0, 1.0)),
        ),
    )
    .hint("Time = length × index / c.")
    .figure(
        fig("rack-reach"),
        "Three links of one cluster as a model: inside a rack (2 m), across a row (30 m) and to the next hall (300 m). Pick a medium for each. Reaches: passive DAC 2 m and active copper 5 m (NVIDIA's MCP4Y10 and MCA4J80), AOC 100 m (NVIDIA's MFS1S00, a 200GbE QSFP56 cable), SR8 on OM4 100 m (FS), DR4 on single-mode 500 m (Cisco). Power for a link, both ends: 0; 3 W (1.5 W an end, NVIDIA); 8.7 W (4.35 W an end, NVIDIA); 20 W (FS's \"<10W\" an end, taken as 10); 18 W (NVIDIA's 400G DR4, 9 W an end at most). Prices are the model's, in units a link: 1, 2, 4, 7 and 9. The model's rules: a medium works if it reaches; the hall link always runs through patch panels, the row link when you switch it so; only separate transceivers and fibre can pass a patch panel, because a DAC or AOC is one piece. Each reach is of its product at its own rate: the model ignores rate.",
    )
    .goal(
        "cheapest",
        "With the row cabled through patch panels, pick the cheapest medium that works for each of the three links.",
        fig("rack-reach"),
        "patched=1&cheapest=3",
        &format!(
            "A passive DAC in the rack (2 m is its longest), SR8 on OM4 across the row, DR4 on single-mode to the next hall: price {} units and {} W. Without patch panels the row's cheapest is an AOC, and the cluster costs {} units and {} W: the panels cost {} units and {} W on that link, paid for being able to change it with a cord at the front.\n\nThe tempting choice is single-mode everywhere, since it reaches everything: {} units and {} W.",
            row_patched.cheapest_price(),
            tidy(f64::from(row_patched.cheapest_dw()) / 10.0, 1),
            row_open.cheapest_price(),
            tidy(f64::from(row_open.cheapest_dw()) / 10.0, 1),
            row_patched.cheapest_price() - row_open.cheapest_price(),
            tidy(f64::from(row_patched.cheapest_dw() - row_open.cheapest_dw()) / 10.0, 1),
            row_open.price(),
            tidy(f64::from(row_open.deciwatts()) / 10.0, 1),
        ),
    )
    .hint("Switch the patch panels on first; then, for each link, the cheapest medium that reaches and can pass a panel.")
    .text(
        "**What you can do now**

- Turn rack units into millimetres and OpenU, and a rack's or a floor's rating in newtons or kN/m² into kilograms.
- Fill a rack against power, heat, weight and space, and say why GPU racks stop at power and storage racks at weight.
- Choose passive or active copper, an AOC, multimode or single-mode for a distance, and say what a patch panel changes.
- Work an optical budget from launch power and sensitivity, fibre and connection losses, and find the longest run that links.
- Wire an MPO trunk by Methods A, B and C, and say what a loopback test proves and what it does not.
- Name a module's form factor, power class and management interface, and read what `ethtool -i`, `-m` and `-S` show.
- Turn a length of fibre into latency from its group index.

Next: managing all this without walking to it.",
    )
}

// A 42U rack: rack-fill.

/// One kind of thing that goes in the rack.
#[derive(Clone, Copy, Debug)]
struct Kind {
    /// Its name in the pick, and in the readout, one and many.
    name: &'static str,
    one: &'static str,
    many: &'static str,
    /// Its short label beside the rack.
    short: &'static str,
    /// Height, U; power planned and heat given, W; weight, hectograms.
    u: u32,
    power: u32,
    heat: u32,
    hg: u32,
    gpus: u32,
}

/// The kinds, in the pick's order.
const KINDS: [Kind; 6] = [
    Kind {
        name: "1U server",
        one: "1U server",
        many: "1U servers",
        short: "1U server",
        u: 1,
        power: 500,
        heat: 500,
        hg: 180,
        gpus: 0,
    },
    Kind {
        name: "2U storage",
        one: "2U storage server",
        many: "2U storage servers",
        short: "storage",
        u: 2,
        power: 700,
        heat: 700,
        hg: 450,
        gpus: 0,
    },
    Kind {
        name: "Model node",
        one: "model node",
        many: "model nodes",
        short: "node",
        u: 3,
        power: 4000,
        heat: 4000,
        hg: 395,
        gpus: 4,
    },
    Kind {
        name: "DGX B300",
        one: "DGX B300",
        many: "DGX B300s",
        short: "DGX B300",
        u: 10,
        power: 15_000,
        heat: 14_500,
        hg: 1680,
        gpus: 8,
    },
    Kind {
        name: "Switch",
        one: "switch",
        many: "switches",
        short: "switch",
        u: 1,
        power: 500,
        heat: 500,
        hg: 100,
        gpus: 0,
    },
    Kind {
        name: "PDU",
        one: "PDU",
        many: "PDUs",
        short: "PDU, 0U",
        u: 0,
        power: 0,
        heat: 0,
        hg: 100,
        gpus: 0,
    },
];

const STORAGE: usize = 1;
const NODE: usize = 2;
const DGX: usize = 3;
const SWITCH: usize = 4;
const PDU: usize = 5;

/// The rack: height, U; its own weight, hectograms; the PDUs it takes.
const RACK_U: u32 = 42;
const RACK_HG: u32 = 1380;
const PDUS: u32 = 2;
/// The limits, in the order a tie is named: power and heat, W; weight
/// with the rack, hectograms; space, U.
const LIMITS: [&str; 4] = ["power", "heat", "weight", "space"];
const POWER_W: u32 = 20_000;
const HEAT_W: u32 = 20_000;
const WEIGHT_HG: u32 = 10_000;

/// A rack and what is in it.
#[derive(Clone, Debug)]
pub struct Fill {
    counts: [u32; 6],
    kind: usize,
}

impl Fill {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            counts: [0; 6],
            kind: index(spec, "kind", 2, 5),
        }
    }

    /// A rack holding `counts` of each kind.
    fn with(counts: &[u32; 6]) -> Self {
        Self {
            counts: *counts,
            kind: NODE,
        }
    }

    fn sum(&self, of: impl Fn(&Kind) -> u32) -> u32 {
        KINDS.iter().zip(self.counts).map(|(k, n)| of(k) * n).sum()
    }

    fn used(&self) -> u32 {
        self.sum(|k| k.u)
    }

    fn power(&self) -> u32 {
        self.sum(|k| k.power)
    }

    fn heat(&self) -> u32 {
        self.sum(|k| k.heat)
    }

    /// Weight with the rack, hectograms.
    fn weight(&self) -> u32 {
        RACK_HG + self.sum(|k| k.hg)
    }

    fn gpus(&self) -> u32 {
        self.sum(|k| k.gpus)
    }

    fn servers(&self) -> u32 {
        self.counts[..SWITCH].iter().sum()
    }

    /// Whether one more of `kind` goes in.
    fn room(&self, kind: usize) -> bool {
        if kind == PDU {
            self.counts[PDU] < PDUS
        } else {
            self.used() + KINDS[kind].u <= RACK_U
        }
    }

    /// Each limit's share used, in `LIMITS`' order.
    fn shares(&self) -> [f64; 4] {
        [
            f64::from(self.power()) / f64::from(POWER_W),
            f64::from(self.heat()) / f64::from(HEAT_W),
            f64::from(self.weight()) / f64::from(WEIGHT_HG),
            f64::from(self.used()) / f64::from(RACK_U),
        ]
    }

    /// The limits crossed, by name.
    fn over(&self) -> Vec<&'static str> {
        let crossed = [
            self.power() > POWER_W,
            self.heat() > HEAT_W,
            self.weight() > WEIGHT_HG,
        ];
        LIMITS
            .iter()
            .zip(crossed)
            .filter(|(_, c)| *c)
            .map(|(name, _)| *name)
            .collect()
    }

    fn fed(&self) -> bool {
        self.counts[PDU] == PDUS
    }

    fn networked(&self) -> bool {
        self.servers() == 0 || self.counts[SWITCH] > 0
    }

    fn fits(&self) -> bool {
        self.fed() && self.networked() && self.over().is_empty()
    }

    /// The limit with the largest share used, the first on a tie.
    fn tightest(&self) -> (usize, f64) {
        let shares = self.shares();
        let mut best = (0, shares[0]);
        for (i, s) in shares.iter().copied().enumerate().skip(1) {
            if s > best.1 + 1e-12 {
                best = (i, s);
            }
        }
        best
    }

    /// How many of server `kind` fit with two PDUs and a switch, by each
    /// limit alone, in `LIMITS`' order.
    fn alone(kind: usize) -> Option<[u32; 4]> {
        if kind >= SWITCH {
            return None;
        }
        let k = KINDS[kind];
        let sw = KINDS[SWITCH];
        let base_hg = RACK_HG + PDUS * KINDS[PDU].hg + sw.hg;
        Some([
            (POWER_W - sw.power) / k.power,
            (HEAT_W - sw.heat) / k.heat,
            (WEIGHT_HG - base_hg) / k.hg,
            (RACK_U - sw.u) / k.u,
        ])
    }

    /// What is wrong, in a few words, or how close the tightest limit is.
    fn verdict(&self) -> (bool, String) {
        let over = self.over();
        if !over.is_empty() {
            (false, format!("Over: {}", over.join(", ")))
        } else if !self.fed() {
            (false, "Needs PDUs A and B".to_owned())
        } else if !self.networked() {
            (false, "Servers need a switch".to_owned())
        } else {
            let (i, s) = self.tightest();
            (
                true,
                format!("Works; tightest: {}, {}%", LIMITS[i], whole(s * 100.0)),
            )
        }
    }

    fn group(&self, svg: &mut Svg, kind: usize, y: f64, h: f64) {
        let class = format!(
            "lf-c{}{}",
            kind + 1,
            if kind == self.kind { " lf-chosen" } else { "" }
        );
        svg.hit(&format!("kind:{kind}"), KINDS[kind].name, |s| {
            s.rect((30.0, y, 76.0, h), 1.5, &class);
        });
    }
}

impl Figure for Fill {
    fn size(&self) -> (u32, u32) {
        (400, 394)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-small lf-bold", "A 42U rack, front view");
        let (top, unit) = (26.0, 7.0);
        let bottom = top + f64::from(RACK_U) * unit;
        svg.rect((20.0, top, 96.0, bottom - top), 2.0, "lf-box");
        let mut labels: Vec<(f64, String)> = Vec::new();
        let mut y = bottom;
        for kind in [DGX, NODE, STORAGE, 0] {
            let n = self.counts[kind];
            if n == 0 {
                continue;
            }
            let h = f64::from(n * KINDS[kind].u) * unit;
            y -= h;
            self.group(&mut svg, kind, y, h);
            labels.push((y + h / 2.0, format!("{n} × {}", KINDS[kind].short)));
        }
        let switches = self.counts[SWITCH];
        if switches > 0 {
            let h = f64::from(switches) * unit;
            self.group(&mut svg, SWITCH, top, h);
            labels.push((top + h / 2.0, format!("{switches} × switch")));
        }
        let pdus = self.counts[PDU];
        let pdu_class = if self.kind == PDU {
            "lf-c6 lf-chosen"
        } else {
            "lf-c6"
        };
        for x in [22.0, 109.0]
            .into_iter()
            .take(usize::try_from(pdus).unwrap_or(0))
        {
            svg.hit(&format!("kind:{PDU}"), "PDU", |s| {
                s.rect((x, top + 2.0, 5.0, bottom - top - 4.0), 1.0, pdu_class);
            });
        }
        if pdus > 0 {
            labels.push((bottom - 6.0, format!("{pdus} × {}", KINDS[PDU].short)));
        }
        labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut last = f64::MIN;
        for (want, text) in labels {
            let at = (want + 3.5).max(last + 11.0);
            last = at;
            svg.line((117.0, want), (122.0, at - 3.5), "lf-rule");
            svg.text((124.0, at), "lf-tiny", &text);
        }
        if self.counts.iter().all(|n| *n == 0) {
            svg.text((68.0, 175.0), "lf-tiny lf-mid lf-muted", "empty");
        }
        let shares = self.shares();
        let rows = [
            format!(
                "Power: {} of 20 kW",
                tidy(f64::from(self.power()) / 1000.0, 1)
            ),
            format!(
                "Heat: {} of 20 kW",
                tidy(f64::from(self.heat()) / 1000.0, 1)
            ),
            format!(
                "Weight: {} of 1\u{202f}000 kg",
                spaced(f64::from(self.weight()) / 10.0, 1)
            ),
            format!("Space: {} of {RACK_U} U", self.used()),
        ];
        let over = self.over();
        let mut y0 = 40.0;
        for ((row, share), name) in rows.iter().zip(shares).zip(LIMITS) {
            let crossed = over.contains(&name);
            let label = if crossed {
                format!("{row}, over")
            } else {
                row.clone()
            };
            svg.text(
                (204.0, y0),
                if crossed {
                    "lf-small lf-bad"
                } else {
                    "lf-small"
                },
                &label,
            );
            svg.rect((204.0, y0 + 6.0, 188.0, 10.0), 2.0, "lf-box");
            let class = if crossed {
                "lf-fill-bad"
            } else if share >= 0.9 {
                "lf-fill-warn"
            } else {
                "lf-fill-good"
            };
            if share > 0.0 {
                svg.rect((204.0, y0 + 6.0, 188.0 * share.min(1.0), 10.0), 2.0, class);
            }
            y0 += 46.0;
        }
        svg.text(
            (204.0, 228.0),
            "lf-small lf-bold",
            &format!("GPUs: {}; {} U empty", self.gpus(), RACK_U - self.used()),
        );
        let (good, verdict) = self.verdict();
        svg.text(
            (204.0, 248.0),
            if good {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &verdict,
        );
        if let Some(by) = Self::alone(self.kind) {
            svg.text(
                (8.0, 348.0),
                "lf-small",
                &format!("Only {}, with 2 PDUs and a switch:", KINDS[self.kind].many),
            );
            svg.text(
                (8.0, 364.0),
                "lf-small",
                &format!(
                    "{} by power, {} by heat, {} by weight, {} by space",
                    by[0], by[1], by[2], by[3]
                ),
            );
        } else {
            svg.text(
                (8.0, 356.0),
                "lf-small",
                "Switches and PDUs serve the servers; pick a server to compare.",
            );
        }
        svg.text(
            (8.0, 386.0),
            "lf-tiny lf-muted",
            "Limits (the model's): 20 kW power, 20 kW heat, 1\u{202f}000 kg with the rack, 42 U.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = KINDS.iter().map(|k| k.name).collect();
        vec![
            pick("kind", "Kind", &names, self.kind),
            button("add", "Add one", self.room(self.kind)),
            button("remove", "Remove one", self.counts[self.kind] > 0),
            button(
                "empty",
                "Empty the rack",
                self.counts.iter().any(|n| *n > 0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("kind") {
            self.kind = i.min(5);
        }
        if let Some(i) = action.hit("kind:").and_then(|s| s.parse::<usize>().ok())
            && i < 6
        {
            self.kind = i;
        }
        match action.pressed() {
            Some("add") if self.room(self.kind) => self.counts[self.kind] += 1,
            Some("remove") => self.counts[self.kind] = self.counts[self.kind].saturating_sub(1),
            Some("empty") => self.counts = [0; 6],
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let parts: Vec<String> = KINDS
            .iter()
            .zip(self.counts)
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| counted(usize::try_from(n).unwrap_or(0), k.one, k.many))
            .collect();
        let over = self.over();
        let state = if !over.is_empty() {
            format!(
                "it is over its limit for {}",
                listed(&over.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
            )
        } else if !self.fed() {
            "it lacks its two PDUs, A and B".to_owned()
        } else if !self.networked() {
            "its servers have no switch".to_owned()
        } else {
            let (i, s) = self.tightest();
            format!(
                "it works, and its tightest limit is {} at {}%",
                LIMITS[i],
                whole(s * 100.0)
            )
        };
        format!(
            "The rack holds {}: {} of 42 U, {} of 20 kW, {} kW of heat and {} of 1\u{202f}000 kg, with {}; {state}.",
            listed(&parts),
            self.used(),
            tidy(f64::from(self.power()) / 1000.0, 1),
            tidy(f64::from(self.heat()) / 1000.0, 1),
            spaced(f64::from(self.weight()) / 10.0, 1),
            counted(usize::try_from(self.gpus()).unwrap_or(0), "GPU", "GPUs"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let over = self.over();
        all_wanted(goal, |key, want| match key {
            "gpus" => is(want, f64::from(self.gpus())),
            "fits" => flag(want, self.fits()),
            "weight" => flag(want, over.contains(&"weight")),
            "power" => flag(want, over.contains(&"power")),
            _ => false,
        })
    }
}

// One optical link: rack-optic.

const SR8: usize = 0;
const DR4: usize = 1;
const MODULES: [&str; 2] = ["400G SR8", "400G DR4"];
const MODULE_KEYS: [&str; 2] = ["sr8", "dr4"];
/// Each module's budget, millionths of a dB.
const BUDGET_UDB: [u32; 2] = [1_900_000, 3_000_000];
const OM3: usize = 0;
const OM4: usize = 1;
const OS2: usize = 2;
const FIBRES: [&str; 3] = ["OM3", "OM4", "Single-mode"];
const FIBRE_KEYS: [&str; 3] = ["om3", "om4", "os2"];
/// Each fibre's loss, millionths of a dB a metre.
const FIBRE_UDB_M: [u32; 3] = [3500, 3500, 350];
/// A connection's loss, millionths of a dB (the model's).
const CONN_UDB: u32 = 400_000;
/// The length slider, m.
const LEN_STEP: u32 = 5;
const LEN_MAX: u32 = 600;

/// A module, a fibre, a length and its connections.
#[derive(Clone, Debug)]
pub struct Optic {
    module: usize,
    fibre: usize,
    len: u32,
    conns: u32,
}

impl Optic {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            module: index(spec, "module", 0, 1),
            fibre: index(spec, "fibre", 1, 2),
            len: Self::length(spec.number("len", 100.0)),
            conns: stop(spec.number("conns", 2.0), 0, 8),
        }
    }

    fn length(value: f64) -> u32 {
        stop(value / f64::from(LEN_STEP), 1, LEN_MAX / LEN_STEP) * LEN_STEP
    }

    /// The module's reach on the fibre, m, or none if it does not run on it.
    fn reach(module: usize, fibre: usize) -> Option<u32> {
        match (module, fibre) {
            (SR8, OM3) => Some(70),
            (SR8, OM4) => Some(100),
            (DR4, OS2) => Some(500),
            _ => None,
        }
    }

    /// Loss, millionths of a dB.
    fn loss(fibre: usize, len: u32, conns: u32) -> u32 {
        FIBRE_UDB_M[fibre] * len + CONN_UDB * conns
    }

    /// Budget less loss, millionths of a dB.
    fn margin(module: usize, fibre: usize, len: u32, conns: u32) -> i32 {
        let budget = i64::from(BUDGET_UDB[module]);
        let loss = i64::from(Self::loss(fibre, len, conns));
        i32::try_from(budget - loss).unwrap_or(i32::MIN)
    }

    fn works(module: usize, fibre: usize, len: u32, conns: u32) -> bool {
        Self::reach(module, fibre).is_some_and(|r| len <= r)
            && Self::margin(module, fibre, len, conns) >= 0
    }

    /// The longest length on the slider that works.
    fn longest(module: usize, fibre: usize, conns: u32) -> Option<u32> {
        (1..=LEN_MAX / LEN_STEP)
            .rev()
            .map(|i| i * LEN_STEP)
            .find(|&len| Self::works(module, fibre, len, conns))
    }

    fn ok(&self) -> bool {
        Self::works(self.module, self.fibre, self.len, self.conns)
    }

    fn db(udb: f64) -> String {
        tidy(udb / 1e6, 4)
    }

    /// Why it does or does not link, in a few words.
    fn verdict(&self) -> String {
        let loss = f64::from(Self::loss(self.fibre, self.len, self.conns));
        let budget = f64::from(BUDGET_UDB[self.module]);
        match Self::reach(self.module, self.fibre) {
            None => format!(
                "No link: {} does not run on {}",
                MODULE_KEYS[self.module].to_uppercase(),
                FIBRES[self.fibre].to_lowercase()
            ),
            Some(r) if self.len > r => format!("No link: {} m is past the {r} m reach", self.len),
            Some(_) if loss > budget => format!(
                "No link: {} dB lost of a {} dB budget",
                Self::db(loss),
                Self::db(budget)
            ),
            Some(_) => format!(
                "Links, with {} dB to spare",
                Self::db(f64::from(Self::margin(
                    self.module,
                    self.fibre,
                    self.len,
                    self.conns
                )))
            ),
        }
    }
}

impl Figure for Optic {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let name = MODULE_KEYS[self.module].to_uppercase();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} over {} m of {}, {}",
                MODULES[self.module],
                self.len,
                FIBRES[self.fibre],
                counted(
                    usize::try_from(self.conns).unwrap_or(0),
                    "connection",
                    "connections"
                )
            ),
        );
        for x in [8.0, 328.0] {
            svg.rect((x, 30.0, 64.0, 30.0), 3.0, "lf-c1");
            svg.text((x + 32.0, 49.0), "lf-small lf-mid", &name);
        }
        let ok = self.ok();
        svg.line(
            (72.0, 45.0),
            (328.0, 45.0),
            if ok { "lf-good-line" } else { "lf-bad-line" },
        );
        let gaps = f64::from(self.conns + 1);
        for i in 1..=self.conns {
            let x = 72.0 + 256.0 * f64::from(i) / gaps;
            svg.rect((x - 3.0, 38.0, 6.0, 14.0), 1.0, "lf-c2");
        }
        svg.text(
            (200.0, 74.0),
            "lf-tiny lf-mid lf-muted",
            "boxes on the fibre: connections, 0.4 dB each",
        );
        // Loss against the budget: 64 units a dB, to 6 dB.
        let per_db = 64.0;
        let fibre = f64::from(FIBRE_UDB_M[self.fibre] * self.len) / 1e6;
        let conns = f64::from(CONN_UDB * self.conns) / 1e6;
        let budget = f64::from(BUDGET_UDB[self.module]) / 1e6;
        svg.text((8.0, 96.0), "lf-small", "Loss against the budget");
        svg.rect((8.0, 102.0, 384.0, 14.0), 0.0, "lf-box");
        let fw = (fibre * per_db).min(384.0);
        if fw > 0.0 {
            svg.rect((8.0, 102.0, fw, 14.0), 0.0, "lf-c1");
        }
        let cw = (conns * per_db).min(384.0 - fw);
        if cw > 0.0 {
            svg.rect((8.0 + fw, 102.0, cw, 14.0), 0.0, "lf-c2");
        }
        let bx = 8.0 + budget * per_db;
        svg.line((bx, 98.0), (bx, 120.0), "lf-accent-line");
        svg.text(
            (bx, 131.0),
            "lf-tiny lf-mid lf-accent",
            &format!("budget {} dB", tidy(budget, 2)),
        );
        svg.text(
            (8.0, 148.0),
            "lf-tiny",
            &format!(
                "fibre {} dB + connections {} dB = {} dB",
                tidy(fibre, 4),
                tidy(conns, 4),
                tidy(fibre + conns, 4)
            ),
        );
        // Length against the reach: 0.64 units a metre, to 600 m.
        let per_m = 384.0 / f64::from(LEN_MAX);
        svg.text((8.0, 172.0), "lf-small", "Length against the reach");
        svg.rect((8.0, 178.0, 384.0, 14.0), 0.0, "lf-box");
        svg.rect(
            (8.0, 178.0, f64::from(self.len) * per_m, 14.0),
            0.0,
            "lf-c3",
        );
        match Self::reach(self.module, self.fibre) {
            Some(r) => {
                let rx = 8.0 + f64::from(r) * per_m;
                svg.line((rx, 174.0), (rx, 196.0), "lf-accent-line");
                svg.text(
                    (rx, 207.0),
                    "lf-tiny lf-mid lf-accent",
                    &format!("reach {r} m"),
                );
            }
            None => {
                svg.text(
                    (200.0, 207.0),
                    "lf-tiny lf-mid lf-bad",
                    "no reach on this fibre",
                );
            }
        }
        svg.text(
            (8.0, 230.0),
            if ok {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &self.verdict(),
        );
        svg.text(
            (8.0, 252.0),
            "lf-tiny lf-muted",
            &format!(
                "Loss = {} dB/km × {} km + {} × 0.4 dB",
                tidy(f64::from(FIBRE_UDB_M[self.fibre]) / 1000.0, 2),
                tidy(f64::from(self.len) / 1000.0, 3),
                self.conns
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("module", "Module", &MODULES, self.module),
            pick("fibre", "Fibre", &FIBRES, self.fibre),
            slider(
                "len",
                "Length",
                (f64::from(LEN_STEP), f64::from(LEN_MAX), f64::from(LEN_STEP)),
                f64::from(self.len),
                format!("{} m", self.len),
            ),
            slider(
                "conns",
                "Connections",
                (0.0, 8.0, 1.0),
                f64::from(self.conns),
                counted(
                    usize::try_from(self.conns).unwrap_or(0),
                    "connection",
                    "connections",
                ),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("module") {
            self.module = i.min(1);
        }
        if let Some(i) = action.picked("fibre") {
            self.fibre = i.min(2);
        }
        if let Some(v) = action.set("len") {
            self.len = Self::length(v);
        }
        if let Some(v) = action.set("conns") {
            self.conns = stop(v, 0, 8);
        }
    }

    fn readout(&self) -> String {
        let loss = f64::from(Self::loss(self.fibre, self.len, self.conns));
        let reach = Self::reach(self.module, self.fibre).map_or_else(
            || "a fibre it does not run on".to_owned(),
            |r| format!("a reach of {r} m"),
        );
        format!(
            "A {} over {} m of {} with {} loses {} dB of its {} dB budget, against {reach}: {}.",
            MODULES[self.module],
            self.len,
            FIBRES[self.fibre],
            counted(
                usize::try_from(self.conns).unwrap_or(0),
                "connection",
                "connections"
            ),
            Self::db(loss),
            Self::db(f64::from(BUDGET_UDB[self.module])),
            self.verdict().to_lowercase(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "module" => want == MODULE_KEYS[self.module],
            "fibre" => want == FIBRE_KEYS[self.fibre],
            "conns" => is(want, f64::from(self.conns)),
            "works" => flag(want, self.ok()),
            "longest" => flag(
                want,
                self.ok() && !Self::works(self.module, self.fibre, self.len + LEN_STEP, self.conns),
            ),
            _ => false,
        })
    }
}

// An MPO trunk between two panels: rack-mpo.

const TRUNKS: [&str; 3] = ["Type A", "Type B", "Type C"];
const NEAR_CORDS: [&str; 2] = ["A-to-B cord", "A-to-A cord"];
const FAR_ENDS: [&str; 3] = [
    "A-to-B cord, transceiver",
    "A-to-A cord, transceiver",
    "Loopback plug",
];
const LOOPBACK: usize = 2;

/// Where a transmitter's light lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lands {
    /// On the receiver it should.
    Rx,
    /// On a transmitter: dark.
    Tx,
    /// On a port with nothing in it.
    Empty(u32),
}

/// A trunk, the near cord, the far end and its port.
#[derive(Clone, Debug)]
pub struct Mpo {
    trunk: usize,
    near: usize,
    far: usize,
    port: u32,
}

impl Mpo {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            trunk: index(spec, "trunk", 0, 2),
            near: index(spec, "near", 0, 1),
            far: index(spec, "far", 0, 2),
            port: stop(spec.number("port", 1.0), 1, 6),
        }
    }

    /// Where trunk position `pos` (1 to 12) arrives at the far panel.
    fn across(trunk: usize, pos: u32) -> u32 {
        match trunk {
            0 => pos,
            1 => 13 - pos,
            _ if pos % 2 == 1 => pos + 1,
            _ => pos - 1,
        }
    }

    /// The other end's side (0 for A, 1 for B) of a cord's `side`.
    fn cord(crossed: bool, side: u32) -> u32 {
        if crossed { 1 - side } else { side }
    }

    fn pos(port: u32, side: u32) -> u32 {
        2 * port - 1 + side
    }

    fn port_side(pos: u32) -> (u32, u32) {
        (pos.div_ceil(2), (pos + 1) % 2)
    }

    fn near_crossed(&self) -> bool {
        self.near == 0
    }

    fn far_crossed(&self) -> bool {
        self.far == 0
    }

    /// The trunk position the near transmitter enters.
    fn near_out(&self) -> u32 {
        Self::pos(1, Self::cord(self.near_crossed(), 0))
    }

    /// The trunk position the far transmitter enters, if there is one.
    fn far_out(&self) -> Option<u32> {
        (self.far != LOOPBACK).then(|| Self::pos(self.port, Self::cord(self.far_crossed(), 0)))
    }

    /// Where the near transmitter's light lands at the far end.
    fn forward(&self) -> Lands {
        let (port, side) = Self::port_side(Self::across(self.trunk, self.near_out()));
        if port != self.port {
            Lands::Empty(port)
        } else if self.far == LOOPBACK {
            let back = Self::across(self.trunk, Self::pos(port, 1 - side));
            let (home, side) = Self::port_side(back);
            if home == 1 && Self::cord(self.near_crossed(), side) == 1 {
                Lands::Rx
            } else {
                Lands::Tx
            }
        } else if Self::cord(self.far_crossed(), side) == 1 {
            Lands::Rx
        } else {
            Lands::Tx
        }
    }

    /// Where the far transmitter's light lands at the near end.
    fn backward(&self) -> Option<Lands> {
        let out = self.far_out()?;
        let (port, side) = Self::port_side(Self::across(self.trunk, out));
        Some(if port != 1 {
            Lands::Empty(port)
        } else if Self::cord(self.near_crossed(), side) == 1 {
            Lands::Rx
        } else {
            Lands::Tx
        })
    }

    fn up(&self) -> bool {
        self.far != LOOPBACK && self.forward() == Lands::Rx && self.backward() == Some(Lands::Rx)
    }

    fn own(&self) -> bool {
        self.far == LOOPBACK && self.forward() == Lands::Rx
    }

    /// The TIA-568 method this wiring is, by Leviton's description.
    fn method(&self) -> Option<char> {
        match (self.trunk, self.near, self.far) {
            (0, 0, 1) | (0, 1, 0) => Some('a'),
            (1, 0, 0) => Some('b'),
            (2, 0, 0) => Some('c'),
            _ => None,
        }
    }

    fn title(&self) -> String {
        if self.far == LOOPBACK {
            format!(
                "Loopback test through a type {} trunk",
                ["A", "B", "C"][self.trunk]
            )
        } else {
            self.method().map_or_else(
                || "No TIA-568 method".to_owned(),
                |m| format!("Method {}", m.to_ascii_uppercase()),
            )
        }
    }

    fn said(lands: Lands, whose: &str) -> String {
        match lands {
            Lands::Rx => format!("lights {whose} receiver"),
            Lands::Tx => format!("meets {whose} transmitter: dark"),
            Lands::Empty(p) => format!("lands on empty port {p}: dark"),
        }
    }
}

impl Figure for Mpo {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let yc = |pos: u32| 44.0 + f64::from(pos - 1) * 18.0;
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-small lf-bold", &self.title());
        // Panels.
        for x in [120.0, 254.0] {
            for pos in 1..=12 {
                svg.rect((x, yc(pos) - 8.0, 26.0, 16.0), 1.0, "lf-box");
                svg.text(
                    (x + 13.0, yc(pos) + 3.5),
                    "lf-tiny lf-mid",
                    &pos.to_string(),
                );
            }
        }
        for port in 2..=6 {
            svg.text(
                (114.0, yc(2 * port - 1) + 12.5),
                "lf-tiny lf-end lf-muted",
                &format!("port {port}"),
            );
        }
        for port in (1..=6).filter(|p| *p != self.port) {
            svg.text(
                (286.0, yc(2 * port - 1) + 12.5),
                "lf-tiny lf-muted",
                &format!("port {port}"),
            );
        }
        // The trunk.
        let far_lit = self.far_out();
        for pos in 1..=12 {
            let class = if pos == self.near_out() {
                "lf-accent-line"
            } else if far_lit.is_some_and(|f| Self::across(self.trunk, f) == pos) {
                "lf-good-line"
            } else {
                "lf-line lf-thin"
            };
            svg.line(
                (146.0, yc(pos)),
                (254.0, yc(Self::across(self.trunk, pos))),
                class,
            );
        }
        // Your transceiver and its cord.
        svg.rect((8.0, yc(1) - 12.0, 58.0, 42.0), 3.0, "lf-c1");
        svg.text((14.0, yc(1) + 4.0), "lf-tiny", "Tx");
        svg.text((14.0, yc(2) + 4.0), "lf-tiny", "Rx");
        svg.text((60.0, yc(1) + 13.0), "lf-tiny lf-end", "you");
        for side in 0..2 {
            let to = Self::pos(1, Self::cord(self.near_crossed(), side));
            svg.line(
                (66.0, yc(1 + side)),
                (120.0, yc(to)),
                if side == 0 {
                    "lf-accent-line"
                } else {
                    "lf-line"
                },
            );
        }
        // The far end.
        let (a, b) = (yc(2 * self.port - 1), yc(2 * self.port));
        if self.far == LOOPBACK {
            svg.path(
                &format!("M280 {a} H312 V{b} H280"),
                "lf-none lf-accent-line",
            );
            svg.text((318.0, (a + b) / 2.0 + 3.5), "lf-tiny", "loopback");
        } else {
            svg.rect((334.0, a - 12.0, 58.0, 42.0), 3.0, "lf-c2");
            svg.text((342.0, a + 4.0), "lf-tiny", "Tx");
            svg.text((342.0, b + 4.0), "lf-tiny", "Rx");
            for side in 0..2 {
                let from = Self::pos(self.port, Self::cord(self.far_crossed(), side));
                svg.line(
                    (280.0, yc(from)),
                    (334.0, if side == 0 { a } else { b }),
                    if side == 0 { "lf-good-line" } else { "lf-line" },
                );
            }
        }
        let forward = self.forward();
        let first = if self.far == LOOPBACK && forward != Lands::Rx {
            match forward {
                Lands::Empty(p) => format!("Your Tx lands on port {p}, not the plug: dark"),
                _ => "Your Tx comes back to your Tx: dark".to_owned(),
            }
        } else if self.far == LOOPBACK {
            "Your Tx comes back to your own Rx: lit".to_owned()
        } else {
            format!("Your Tx {}", Self::said(forward, "the far"))
        };
        svg.text(
            (8.0, 268.0),
            if forward == Lands::Rx {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &first,
        );
        let second = match self.backward() {
            Some(lands) => (
                lands == Lands::Rx,
                format!("Far Tx {}", Self::said(lands, "your")),
            ),
            None => (
                true,
                "A loopback proves the path, not the polarity".to_owned(),
            ),
        };
        svg.text(
            (8.0, 286.0),
            if second.0 {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &second.1,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("trunk", "Trunk", &TRUNKS, self.trunk),
            pick("near", "Your cord", &NEAR_CORDS, self.near),
            pick("far", "Far end", &FAR_ENDS, self.far),
            slider(
                "port",
                "Far port",
                (1.0, 6.0, 1.0),
                f64::from(self.port),
                format!("port {}", self.port),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("trunk") {
            self.trunk = i.min(2);
        }
        if let Some(i) = action.picked("near") {
            self.near = i.min(1);
        }
        if let Some(i) = action.picked("far") {
            self.far = i.min(2);
        }
        if let Some(v) = action.set("port") {
            self.port = stop(v, 1, 6);
        }
    }

    fn readout(&self) -> String {
        let wiring = format!(
            "A type {} trunk with {} at your port 1 and {} at far port {}",
            ["A", "B", "C"][self.trunk],
            ["an A-to-B cord", "an A-to-A cord"][self.near],
            [
                "an A-to-B cord and a transceiver",
                "an A-to-A cord and a transceiver",
                "a loopback plug",
            ][self.far],
            self.port,
        );
        let what = if self.far == LOOPBACK {
            if self.own() {
                "your transmitter lights your own receiver".to_owned()
            } else {
                "your transmitter's light does not come back to your receiver".to_owned()
            }
        } else {
            let back = self.backward().map_or_else(String::new, |l| {
                format!(", and the far transmitter {}", Self::said(l, "your"))
            });
            format!(
                "your transmitter {}{back}; the link is {}",
                Self::said(self.forward(), "the far"),
                if self.up() { "up" } else { "down" }
            )
        };
        let method = self.method().map_or_else(
            || "no TIA-568 method".to_owned(),
            |m| format!("Method {}", m.to_ascii_uppercase()),
        );
        format!("{wiring} ({method}): {what}.")
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "method" => {
                let mut chars = want.chars();
                matches!((chars.next(), chars.next()), (Some(c), None) if self.method() == Some(c))
            }
            "up" => flag(want, self.up()),
            "own" => flag(want, self.own()),
            _ => false,
        })
    }
}

// Copper, AOC or fibre for three links: rack-reach.

/// One medium: reach, m; price, units a link; power for a link, tenths of
/// a watt; whether it can pass a patch panel.
#[derive(Clone, Copy, Debug)]
struct Medium {
    name: &'static str,
    reach: u32,
    price: u32,
    dw: u32,
    panel: bool,
}

/// The media, cheapest first.
const MEDIA: [Medium; 5] = [
    Medium {
        name: "Passive DAC",
        reach: 2,
        price: 1,
        dw: 0,
        panel: false,
    },
    Medium {
        name: "Active copper",
        reach: 5,
        price: 2,
        dw: 30,
        panel: false,
    },
    Medium {
        name: "AOC",
        reach: 100,
        price: 4,
        dw: 87,
        panel: false,
    },
    Medium {
        name: "SR8 on OM4",
        reach: 100,
        price: 7,
        dw: 200,
        panel: true,
    },
    Medium {
        name: "DR4 single-mode",
        reach: 500,
        price: 9,
        dw: 180,
        panel: true,
    },
];

/// The three links: name, short name, distance, m.
const LINKS: [(&str, &str, u32); 3] = [
    ("In the rack", "rack", 2),
    ("Across the row", "row", 30),
    ("To the next hall", "hall", 300),
];

/// A medium for each link, and whether the row runs through panels.
#[derive(Clone, Debug)]
pub struct Reach {
    picks: [usize; 3],
    patched: bool,
}

impl Reach {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            picks: [
                index(spec, "rack", 4, 4),
                index(spec, "row", 4, 4),
                index(spec, "hall", 4, 4),
            ],
            patched: spec.flag("patched"),
        }
    }

    fn panels(&self, link: usize) -> bool {
        match link {
            0 => false,
            1 => self.patched,
            _ => true,
        }
    }

    fn works(&self, link: usize, medium: usize) -> bool {
        let m = MEDIA[medium];
        m.reach >= LINKS[link].2 && (m.panel || !self.panels(link))
    }

    fn cheapest(&self, link: usize) -> Option<usize> {
        (0..MEDIA.len()).find(|&m| self.works(link, m))
    }

    fn on_cheapest(&self) -> usize {
        (0..3)
            .filter(|&l| self.cheapest(l) == Some(self.picks[l]))
            .count()
    }

    fn price(&self) -> u32 {
        self.picks.iter().map(|&m| MEDIA[m].price).sum()
    }

    fn deciwatts(&self) -> u32 {
        self.picks.iter().map(|&m| MEDIA[m].dw).sum()
    }

    fn cheapest_price(&self) -> u32 {
        (0..3)
            .filter_map(|l| self.cheapest(l))
            .map(|m| MEDIA[m].price)
            .sum()
    }

    fn cheapest_dw(&self) -> u32 {
        (0..3)
            .filter_map(|l| self.cheapest(l))
            .map(|m| MEDIA[m].dw)
            .sum()
    }

    /// What the pick for `link` does, in a few words.
    fn status(&self, link: usize) -> (bool, String) {
        let m = MEDIA[self.picks[link]];
        if self.works(link, self.picks[link]) {
            match self.cheapest(link) {
                Some(c) if c == self.picks[link] => (true, format!("{}: works, cheapest", m.name)),
                Some(c) => (
                    true,
                    format!("{}: works; {} is cheaper", m.name, MEDIA[c].name),
                ),
                None => (true, format!("{}: works", m.name)),
            }
        } else if m.reach < LINKS[link].2 {
            (
                false,
                format!("{}: does not reach {} m", m.name, LINKS[link].2),
            )
        } else {
            (false, format!("{}: cannot pass a patch panel", m.name))
        }
    }
}

impl Figure for Reach {
    fn size(&self) -> (u32, u32) {
        (400, 298)
    }

    fn draw(&self) -> String {
        let x = |m: u32| 120.0 + f64::from(m).log10() * 90.0;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "How far each medium reaches (log scale)",
        );
        let mut y0 = 24.0;
        for (i, m) in MEDIA.iter().enumerate() {
            svg.text((8.0, y0 + 10.0), "lf-tiny", m.name);
            svg.rect(
                (120.0, y0 + 1.0, x(m.reach) - 120.0, 12.0),
                2.0,
                &format!("lf-c{}", i + 1),
            );
            svg.text(
                (x(m.reach) + 4.0, y0 + 10.0),
                "lf-tiny",
                &format!("{} m", m.reach),
            );
            y0 += 18.0;
        }
        svg.line((120.0, 116.0), (390.0, 116.0), "lf-rule");
        for (m, label) in [(1, "1 m"), (10, "10 m"), (100, "100 m"), (1000, "1 km")] {
            svg.line((x(m), 113.0), (x(m), 119.0), "lf-rule");
            // The last label ends at its tick, inside the figure.
            let (lx, class) = if m == 1000 {
                (x(m) + 2.0, "lf-tiny lf-end lf-muted")
            } else {
                (x(m), "lf-tiny lf-mid lf-muted")
            };
            svg.text((lx, 130.0), class, label);
        }
        for (_, short, d) in LINKS {
            svg.line(
                (x(d), 22.0),
                (x(d), 116.0),
                "lf-accent-line lf-dash lf-thin",
            );
            svg.text((x(d), 144.0), "lf-tiny lf-mid lf-accent", short);
        }
        let mut y = 168.0;
        for (link, (name, _, d)) in LINKS.iter().enumerate() {
            let through = if self.panels(link) {
                ", through panels"
            } else {
                ""
            };
            svg.text(
                (8.0, y),
                "lf-small lf-bold",
                &format!("{name}, {d} m{through}"),
            );
            let m = MEDIA[self.picks[link]];
            svg.text(
                (392.0, y),
                "lf-small lf-end lf-muted",
                &format!("price {}, {} W", m.price, tidy(f64::from(m.dw) / 10.0, 1)),
            );
            let (good, said) = self.status(link);
            svg.text(
                (8.0, y + 15.0),
                if good {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                &said,
            );
            y += 32.0;
        }
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "In all: price {}, {} W; {} of 3 links on their cheapest",
                self.price(),
                tidy(f64::from(self.deciwatts()) / 10.0, 1),
                self.on_cheapest()
            ),
        );
        svg.text(
            (8.0, 292.0),
            "lf-tiny lf-muted",
            "Reaches from vendors, each at its own rate; prices are the model's.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = MEDIA.iter().map(|m| m.name).collect();
        vec![
            pick("rack", "In the rack", &names, self.picks[0]),
            pick("row", "Across the row", &names, self.picks[1]),
            pick("hall", "To the next hall", &names, self.picks[2]),
            toggle("patched", "Row through patch panels", self.patched),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (link, id) in ["rack", "row", "hall"].into_iter().enumerate() {
            if let Some(i) = action.picked(id) {
                self.picks[link] = i.min(MEDIA.len() - 1);
            }
        }
        if action.pressed() == Some("patched") {
            self.patched = !self.patched;
        }
    }

    fn readout(&self) -> String {
        let mut parts = Vec::new();
        for (link, (name, _, d)) in LINKS.iter().enumerate() {
            let (_, said) = self.status(link);
            parts.push(format!(
                "{} ({d} m{}) {}",
                name.to_lowercase(),
                if self.panels(link) {
                    ", through panels"
                } else {
                    ""
                },
                said.replacen(": ", " ", 1).replace("; ", ", but ")
            ));
        }
        let mut out = listed(&parts);
        if let Some(first) = out.get(..1) {
            out = first.to_uppercase() + &out[1..];
        }
        let _ = write!(
            out,
            "; in all a price of {} units and {} W, with {} of 3 links on the cheapest medium that works.",
            self.price(),
            tidy(f64::from(self.deciwatts()) / 10.0, 1),
            self.on_cheapest()
        );
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "patched" => flag(want, self.patched),
            "cheapest" => is(
                want,
                f64::from(u32::try_from(self.on_cheapest()).unwrap_or(0)),
            ),
            _ => false,
        })
    }
}

#[cfg(test)]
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
        // Units.
        assert_eq!(spaced(42.0 * U_MM, 1), "1\u{202f}866.9");
        assert_eq!(tidy(RITTAL_MM - 42.0 * U_MM, 1), "133.1");
        assert_eq!(tidy(42.0 * U_MM / OU_MM, 1), "38.9");
        assert_eq!(whole((42.0 * U_MM / OU_MM).floor()), "38");
        assert_eq!(whole(800.0 - 482.6), "317");
        // Weight.
        assert_eq!(whole(kg(RITTAL_N[0])), "1\u{202f}530");
        assert_eq!(whole(kg(RITTAL_N[1])), "1\u{202f}224");
        assert_eq!(whole(kg(RITTAL_N[2])), "1\u{202f}020");
        assert_eq!(tidy(AM3_KN_M2 * RITTAL_M2, 1), "9.6");
        assert_eq!(whole(kg(AM3_KN_M2 * RITTAL_M2 * 1000.0)), "979");
        assert_eq!(whole(kg(AM4_KN_M2 * RITTAL_M2 * 1000.0)), "1\u{202f}224");
        assert_eq!(tidy(feed_kw(), 1), "21.1");
        assert_eq!(tidy(45.0 / 0.7, 0), "64");
        assert_eq!(tidy(39.5 / 4.0, 1), "9.9");
        assert_eq!(tidy(168.0 / 15.0, 1), "11.2");
        // Optics.
        assert_eq!(tidy(-6.0 - -7.9, 1), "1.9");
        assert_eq!(Optic::loss(OM4, 100, 0), 350_000);
        assert_eq!(tidy((1_900_000.0 - 1_600_000.0) / 3500.0, 1), "85.7");
        assert_eq!(tidy((1_900_000.0 - 800_000.0) / 3500.0, 0), "314");
        assert_eq!(whole(OSFP_PER_U * NM_W), "612");
        assert_eq!(whole(DGX_OSFP * NM_W), "136");
        // Latency.
        assert_eq!(whole(fibre_ns(100.0, GROUP_INDEX)), "489");
        assert_eq!(tidy(fibre_ns(1.0, GROUP_INDEX), 2), "4.89");
        assert_eq!(whole(fibre_ns(100.0, 1.0)), "334");
        assert_eq!(tidy(LIGHT * 4.5e-9, 2), "1.35");
        // The laptops (Run 23).
        assert_eq!(6_240_691 - 6_240_348, 343);
        assert_eq!(2_313_116 - 2_312_795, 321);
    }

    #[test]
    fn each_limit_alone() {
        assert_eq!(Fill::alone(0), Some([39, 39, 46, 41]));
        assert_eq!(Fill::alone(STORAGE), Some([27, 27, 18, 20]));
        assert_eq!(Fill::alone(NODE), Some([4, 4, 21, 13]));
        assert_eq!(Fill::alone(DGX), Some([1, 1, 4, 4]));
        assert_eq!(Fill::alone(SWITCH), None);
        // Only storage is stopped by weight first; GPU servers by power.
        for kind in 0..SWITCH {
            let by = Fill::alone(kind).unwrap_or([0; 4]);
            let least = by.iter().copied().min().unwrap_or(0);
            assert_eq!(by[2] == least && by[0] > least, kind == STORAGE, "{kind}");
        }
        for kind in [NODE, DGX] {
            let by = Fill::alone(kind).unwrap_or([0; 4]);
            assert!(by[0] < by[2] && by[0] < by[3]);
        }
    }

    #[test]
    fn the_most_gpus_are_sixteen() {
        let best = Fill::with(&[0, 0, 4, 0, 1, 2]);
        assert!(best.fits());
        assert_eq!(best.power(), 16_500);
        assert_eq!(best.used(), 13);
        assert_eq!(best.weight(), 3260);
        assert_eq!(Fill::with(&[0, 0, 4, 0, 2, 2]).power(), 17_000);
        assert!(Fill::with(&[0, 0, 4, 0, 2, 2]).fits());
        assert_eq!(Fill::with(&[0, 0, 5, 0, 1, 2]).power(), 20_500);
        assert_eq!(Fill::with(&[0, 0, 1, 1, 1, 2]).power(), 19_500);
        assert_eq!(Fill::with(&[0, 0, 1, 1, 1, 2]).gpus(), 12);
        assert_eq!(Fill::with(&[0, 0, 0, 2, 1, 2]).power(), 30_500);
        assert_eq!(Fill::with(&[0, 0, 0, 2, 1, 2]).weight(), 5040);
        // Five nodes with no switch would be 20 kW: the switch rule matters.
        assert!(!Fill::with(&[0, 0, 5, 0, 0, 2]).fits());
        // No rack that works holds more than 16 GPUs.
        let mut most = 0;
        for dgx in 0..=4 {
            for node in 0..=14 {
                for sw in 0..=2 {
                    for st in 0..=2 {
                        for one in 0..=2 {
                            let f = Fill::with(&[one, st, node, dgx, sw, 2]);
                            if f.used() <= RACK_U && f.fits() {
                                most = most.max(f.gpus());
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(most, 16);
        // The goal by the controls.
        let goal = "gpus=16&fits=1";
        let mut f = Fill::new(&fig("rack-fill"));
        assert!(!f.reached(goal));
        for _ in 0..4 {
            f.act(&press("add"));
        }
        f.act(&choose("kind", SWITCH));
        f.act(&press("add"));
        assert!(!f.reached(goal), "no PDUs yet");
        assert!(f.readout().contains("lacks its two PDUs"));
        f.act(&hit("kind:5"));
        for _ in 0..3 {
            f.act(&press("add"));
        }
        assert_eq!(f.counts[PDU], 2);
        assert!(f.reached(goal));
        assert!(f.readout().contains("16 GPUs"));
        assert!(f.readout().contains("tightest limit is power at 83%"));
        assert!(f.draw().contains("Works; tightest: power, 83%"));
        f.act(&choose("kind", NODE));
        f.act(&press("add"));
        assert!(!f.reached(goal));
        assert!(f.draw().contains("Power: 20.5 of 20 kW, over"));
    }

    #[test]
    fn storage_stops_at_weight() {
        let heavy = Fill::with(&[0, 19, 0, 0, 1, 2]);
        assert_eq!(heavy.weight(), 10_230);
        assert_eq!(heavy.power(), 13_800);
        assert_eq!(heavy.used(), 39);
        assert_eq!(Fill::with(&[0, 18, 0, 0, 1, 2]).weight(), 9780);
        let goal = "weight=1&power=0";
        let mut f = Fill::new(&fig("rack-fill"));
        assert!(!f.reached(goal));
        f.act(&choose("kind", STORAGE));
        for _ in 0..20 {
            f.act(&press("add"));
        }
        assert!(f.reached(goal));
        assert_eq!(f.weight(), 10_380);
        assert!(f.readout().contains("over its limit for weight"));
        // Space stops adding.
        for _ in 0..5 {
            f.act(&press("add"));
        }
        assert_eq!(f.counts[STORAGE], 21);
        assert_eq!(f.used(), 42);
        f.act(&press("remove"));
        assert_eq!(f.counts[STORAGE], 20);
        f.act(&press("empty"));
        assert_eq!(f.used(), 0);
        assert!(f.draw().contains("empty"));
        // No rack of DGX B300s alone crosses weight before power.
        for n in 1..=4 {
            let f = Fill::with(&[0, 0, 0, n, 1, 2]);
            assert!(!(f.weight() > WEIGHT_HG && f.power() <= POWER_W));
        }
    }

    #[test]
    fn the_rack_draws_its_labels() {
        let f = Fill::with(&[3, 2, 4, 1, 2, 2]);
        let svg = f.draw();
        for want in [
            "4 × node",
            "1 × DGX B300",
            "2 × storage",
            "3 × 1U server",
            "2 × switch",
            "2 × PDU, 0U",
            "Only model nodes",
            "4 by power, 4 by heat, 21 by weight, 13 by space",
        ] {
            assert!(svg.contains(want), "{want}");
        }
        assert!(
            f.readout()
                .starts_with("The rack holds 3 1U servers, 2 2U storage servers")
        );
    }

    #[test]
    fn the_optical_budget() {
        assert_eq!(Optic::loss(OM4, 60, 2), 1_010_000);
        assert_eq!(Optic::margin(SR8, OM4, 60, 2), 890_000);
        assert_eq!(
            tidy(f64::from(Optic::margin(SR8, OM4, 60, 2)) / 1e6, 4),
            "0.89"
        );
        assert_eq!(Optic::longest(SR8, OM4, 4), Some(85));
        assert_eq!(Optic::loss(OM4, 85, 4), 1_897_500);
        assert_eq!(Optic::loss(OM4, 90, 4), 1_915_000);
        assert_eq!(Optic::loss(OM4, 85, 0), 297_500);
        assert_eq!(Optic::longest(SR8, OM3, 4), Some(70));
        assert_eq!(Optic::longest(SR8, OM4, 2), Some(100));
        assert_eq!(Optic::longest(DR4, OS2, 4), Some(500));
        assert_eq!(Optic::loss(OS2, 500, 4), 1_775_000);
        assert_eq!(Optic::longest(SR8, OS2, 0), None);
        assert_eq!(Optic::longest(DR4, OM4, 0), None);
        assert_eq!(tidy(500.0 / 85.0, 1), "5.9");
        assert_eq!(tidy(100.0 / 85.0, 2), "1.18");
        // Only DR4 on single-mode triples 85 m with four connections.
        for (m, f) in [
            (SR8, OM3),
            (SR8, OM4),
            (SR8, OS2),
            (DR4, OM3),
            (DR4, OM4),
            (DR4, OS2),
        ] {
            let far = Optic::longest(m, f, 4).unwrap_or(0) >= 3 * 85;
            assert_eq!(far, (m, f) == (DR4, OS2));
        }
        for conns in 0..=8 {
            assert!(Optic::longest(SR8, OM4, conns).unwrap_or(0) <= 100);
        }
    }

    #[test]
    fn the_longest_goal_has_one_answer() {
        let goal = "module=sr8&fibre=om4&conns=4&longest=1";
        assert!(!Optic::new(&fig("rack-optic")).reached(goal));
        let mut hits = Vec::new();
        for module in 0..2 {
            for fibre in 0..3 {
                for conns in 0..=8 {
                    for step in 1..=LEN_MAX / LEN_STEP {
                        let mut f = Optic::new(&fig("rack-optic"));
                        f.act(&choose("module", module));
                        f.act(&choose("fibre", fibre));
                        f.act(&set("conns", f64::from(conns)));
                        f.act(&set("len", f64::from(step * LEN_STEP)));
                        if f.reached(goal) {
                            hits.push(f.len);
                        }
                    }
                }
            }
        }
        assert_eq!(hits, vec![85]);
        let mut f = Optic::new(&fig("rack-optic"));
        assert!(f.readout().contains("loses 1.15 dB of its 1.9 dB budget"));
        assert!(f.draw().contains("Links, with 0.75 dB to spare"));
        f.act(&set("conns", 4.0));
        assert!(
            f.draw()
                .contains("No link: 1.95 dB lost of a 1.9 dB budget")
        );
        f.act(&choose("fibre", OS2));
        assert!(
            f.draw()
                .contains("No link: SR8 does not run on single-mode")
        );
        f.act(&choose("module", DR4));
        f.act(&set("len", 600.0));
        assert!(f.draw().contains("No link: 600 m is past the 500 m reach"));
        assert!(f.draw().contains("reach 500 m"));
    }

    #[test]
    fn polarity_is_the_parity_of_crossings() {
        let mut methods = Vec::new();
        for trunk in 0..3 {
            for near in 0..2 {
                for far in 0..3 {
                    for port in 1..=6 {
                        let m = Mpo {
                            trunk,
                            near,
                            far,
                            port,
                        };
                        let mapped = if trunk == 1 { 6 } else { 1 };
                        if far == LOOPBACK {
                            assert_eq!(m.own(), port == mapped, "{m:?}");
                            assert!(!m.up());
                        } else {
                            let crossings = usize::from(near == 0)
                                + usize::from(trunk != 0)
                                + usize::from(far == 0);
                            assert_eq!(m.up(), port == mapped && crossings % 2 == 1, "{m:?}");
                            assert!(!m.own());
                        }
                        if m.up()
                            && let Some(c) = m.method()
                        {
                            methods.push((c, trunk, near, far, port));
                        }
                    }
                }
            }
        }
        assert_eq!(
            methods,
            vec![
                ('a', 0, 0, 1, 1),
                ('a', 0, 1, 0, 1),
                ('b', 1, 0, 0, 6),
                ('c', 2, 0, 0, 1)
            ]
        );
        // Type B with A-to-A cords both ends also lights, under no method.
        let odd = Mpo {
            trunk: 1,
            near: 1,
            far: 1,
            port: 6,
        };
        assert!(odd.up() && odd.method().is_none());
    }

    #[test]
    fn the_mpo_goals_by_the_controls() {
        let mut f = Mpo::new(&fig("rack-mpo"));
        assert!(!f.reached("method=b&up=1"));
        assert!(!f.reached("own=1"));
        assert!(f.draw().contains("Your Tx meets the far transmitter: dark"));
        f.act(&choose("trunk", 1));
        assert!(f.draw().contains("Your Tx lands on empty port 6: dark"));
        f.act(&set("port", 6.0));
        assert!(f.reached("method=b&up=1"));
        assert!(f.draw().contains("Method B"));
        assert!(f.readout().contains("the link is up"));
        f.act(&choose("far", LOOPBACK));
        assert!(f.reached("own=1"));
        assert!(f.draw().contains("Your Tx comes back to your own Rx: lit"));
        f.act(&choose("near", 1));
        assert!(f.reached("own=1"));
        f.act(&set("port", 1.0));
        assert!(!f.reached("own=1"));
        assert!(f.readout().contains("does not come back"));
    }

    #[test]
    fn the_cheapest_media() {
        let open = Reach::new(&fig("rack-reach"));
        let cheapest: Vec<_> = (0..3).map(|l| open.cheapest(l)).collect();
        assert_eq!(cheapest, vec![Some(0), Some(2), Some(4)]);
        let mut patched = open.clone();
        patched.patched = true;
        let cheapest: Vec<_> = (0..3).map(|l| patched.cheapest(l)).collect();
        assert_eq!(cheapest, vec![Some(0), Some(3), Some(4)]);
        assert_eq!(patched.cheapest_price(), 17);
        assert_eq!(patched.cheapest_dw(), 380);
        assert_eq!(open.cheapest_price(), 14);
        assert_eq!(open.cheapest_dw(), 267);
        assert_eq!(open.price(), 27);
        assert_eq!(open.deciwatts(), 540);
        let goal = "patched=1&cheapest=3";
        let mut hits = Vec::new();
        for patched in [false, true] {
            for a in 0..5 {
                for b in 0..5 {
                    for c in 0..5 {
                        let f = Reach {
                            picks: [a, b, c],
                            patched,
                        };
                        if f.reached(goal) {
                            hits.push((a, b, c));
                        }
                    }
                }
            }
        }
        assert_eq!(hits, vec![(0, 3, 4)]);
        let mut f = Reach::new(&fig("rack-reach"));
        assert!(!f.reached(goal));
        assert!(
            f.draw()
                .contains("DR4 single-mode: works; Passive DAC is cheaper")
        );
        f.act(&press("patched"));
        f.act(&choose("rack", 0));
        f.act(&choose("row", 2));
        assert!(f.draw().contains("AOC: cannot pass a patch panel"));
        f.act(&choose("row", 3));
        assert!(f.reached(goal));
        f.act(&choose("hall", 3));
        assert!(f.draw().contains("SR8 on OM4: does not reach 300 m"));
        assert!(
            f.readout()
                .starts_with("In the rack (2 m) Passive DAC works, cheapest, across the row")
        );
        assert!(
            Reach::new(&fig("rack-reach"))
                .readout()
                .contains("DR4 single-mode works, but Passive DAC is cheaper")
        );
    }
}
