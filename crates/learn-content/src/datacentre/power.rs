//! Lesson 3: power, from the grid to the rail.
//!
//! Its figures: the chain from the grid to the transistors as five
//! stages with adjustable efficiencies; a rack's two feeds from two UPSs,
//! with breakers to trip, UPSs to fail and a node's PSUs to pull; a PSU's
//! efficiency against load from the 80 PLUS points, two sharing against
//! one on standby; and a hall's PUE and energy reuse.
//!
//! Sources, read on 10 December 2026: Liander, "Aansluiting niet
//! overnemen"; Netbeheer Nederland, "Achtergronddocument
//! Spanningskwaliteit in Nederland, Resultaten 2025" (8 April 2026);
//! Schneider Electric White Paper 1, "The Different Types of UPS
//! Systems" (version 10); Vertiv's Liebert EXL S1 brochure (2017); ABB's
//! DPA 500 technical specification (2015); Digital Realty's ESG report
//! 2023 (June 2024); Raritan's PX3-5911U specification (28 May 2018) and
//! its blog "Rack PDU Power Rating vs. Load Capacity" (18 February 2015);
//! Mennekes' page on plug colours and clock positions; Schurter's C14,
//! C19 and C20 pages; Schneider Electric FAQ FA369327; Rittal's Ri4Power
//! handbook page on the rated diversity factor; CLEAResult's "80 PLUS PSU
//! ratings explained" (clearesult.com/80plus/80plus-psu-ratings-explained,
//! undated, read again with curl on 10 December 2026); Regulation (EU)
//! 2019/424, Annex II, read in legislation.gov.uk's copy; Delegated
//! Regulation (EU) 2024/1364, Article 3 and Annex III, read in lagen.nu's
//! English copy (celex 32024R1364); Directive (EU) 2023/1791, Article 12,
//! read in lagen.nu's copy, which is the Swedish text (the lesson gives it
//! in my words); the Commission's product page for servers and its news of
//! 21 September 2026; OCP's Open Rack V3 Base
//! Specification (24 August 2022) and ORv3 Power Shelf specification
//! (rev 1.0) and its Mt. Diablo specification (8 October 2026, read again
//! with curl); Infineon's
//! slides "Vertical and Substrate Power Delivery Concepts" (17 July 2023);
//! TI's TIDUFF4 (October 2025); Linux v7.0's powercap documentation,
//! powercap_sys.c, intel_rapl_msr.c, intel_rapl.h, arch/x86/events/rapl.c,
//! tools/power/x86/turbostat/turbostat.8 and power_supply_class
//! documentation; commit 3521ba1cc351 (psys, 2016); commit 949dd0104c49 ("powercap: restrict energy meter to
//! root access", 10 November 2020); The Green Grid's White Paper 49 (2012);
//! ISO/IEC 30134-2:2026, 30134-6 and 30134-9 by their titles and
//! overviews; CSC's news of 25 April 2023 on Kajaani; Jülich's effzett
//! 1-2024 and its press release of 13 May 2024; the Climate Neutral Data
//! Centre Pact's "CNDCP Initiative 2025". The laptop output is Run 18 of
//! laptop-runs.md (10 December 2026). Every efficiency, power factor, load
//! and heat-pump figure inside a figure that is not named as a vendor's,
//! a standard's or a law's is the model's.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![power()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "pwr-chain" => Box::new(Chain::new(spec)),
        "pwr-feeds" => Box::new(Feeds::new(spec)),
        "pwr-curve" => Box::new(Curve::new(spec)),
        "pwr-pue" => Box::new(Pue::new(spec)),
        _ => return None,
    })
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

/// Whole watts or kWh as read, with thousands apart.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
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

// Numbers of the text.

/// Line-to-line volts of the European low-voltage grid.
const LINE_V: f64 = 400.0;
/// A rack feed's breaker, amperes a phase.
const FEED_A: f64 = 32.0;
/// The power factor the feeds figure takes for a whole rack (the model's;
/// the EU's minimum for a server PSU at half load).
const RACK_PF: f64 = 0.95;
/// One of the model node's PSUs, kW (lesson 1).
const NODE_PSU_KW: f64 = 2.6;

/// kVA of a three-phase feed at `volts` line to line and `amps`.
fn three_phase_kva(volts: f64, amps: f64) -> f64 {
    3_f64.sqrt() * volts * amps / 1000.0
}

/// kW one 3 × 32 A feed carries at the rack's power factor.
fn feed_kw() -> f64 {
    three_phase_kva(LINE_V, FEED_A) * RACK_PF
}

/// Amperes a phase for `kw` on a three-phase feed at the rack's factor.
fn phase_amps(kw: f64) -> f64 {
    kw * 1000.0 / (3_f64.sqrt() * LINE_V * RACK_PF)
}

/// Facility energies of the PUE question, MWh a year: IT, cooling, UPS
/// and distribution, lighting and the rest.
const METERS: [f64; 4] = [21_900.0, 3_066.0, 876.0, 219.0];

fn meters_pue() -> f64 {
    METERS.iter().sum::<f64>() / METERS[0]
}

#[allow(clippy::too_many_lines)]
fn power() -> Lesson {
    Lesson::new("datacentre", "power", "Power: from the grid to the rail", 45)
    .summary("Follow a watt from the Dutch medium-voltage grid through the transformer, UPS, rack feeds, PSU and voltage regulator to the chips: work out each stage's loss, a feed's kVA and kW, what N, N+1 and 2N survive, why racks move to 48 V, what RAPL and a battery can and cannot measure, and what PUE does and does not see.")
    .text(r##"
Lesson 2 ended with a rack of four model nodes and their switches at 17 kW, and a DGX B300 that must survive losing a feed. This lesson follows the kilowatts back to where they come from, and forward to the transistor that spends them. One rule first: only qualified people work on electrical distribution, and nothing here teaches that work. What you learn is to read ratings and to do the arithmetic that says whether a rack, a feed or a hall is within them.

**From the grid.** A hall's power arrives at medium voltage. Liander, the grid operator for much of the Netherlands, says on its page on connections: "Bij aansluitingen vanaf 160 kVA is een transformator (trafo) nodig om de spanning te reduceren" (from 160 kVA a connection needs a transformer to lower the voltage), "Dit komt doordat aansluitingen vanaf deze grootte aangesloten zijn op het 10 kV-net (of hoger)", and "Omdat de meeste apparaten op 400 of 230 volt werken brengt de transformator de spanning terug". Netbeheer Nederland's report on voltage quality for 2025 (8 April 2026) defines medium voltage as "nominale spanning > 1 kV en < 35 kV". So the site's own **transformer** takes 10 kV or more down to the **low voltage** of every European socket: 230 V between a phase and neutral, 400 V between two phases, at 50 Hz. (400 / √3 = 230.9: the two numbers are the same three-phase supply seen two ways.) I could not read a Dutch grid operator's page that names 20 kV, so this lesson names only Liander's 10 kV.
"##)
    .text(r##"
**The chain.** From the transformer the power runs through a **low-voltage switchboard** (the breakers that divide it among the hall's circuits), a **UPS**, an uninterruptible power supply, then **PDUs** (power distribution units, the metered strips in each rack), then the server's **PSUs**, which turn 230 V AC into 12 V or 48 to 54 V DC, and last the **VRMs**, voltage regulators beside each chip that make the volt or less the transistors run on. Each stage turns some of its input into heat.

The UPS is the stage with a choice of design. IEC 62040-3 classifies a UPS by how its output depends on its input; Schneider Electric's White Paper 1 (version 10) explains the classes: a standby UPS "lacks circuitry to regulate output voltage or frequency in normal mode", so it is **VFD** (voltage and frequency dependent); a line-interactive one regulates voltage but "cannot regulate frequency", **VI**; and "a double conversion on-line UPS operating in on-line normal mode can regulate both output voltage and frequency", **VFI**. Double conversion rectifies the mains to DC and makes new AC from it, and pays for that in heat. Vertiv's brochure for its Liebert EXL S1 (2017), a 400 V UPS of 100 to 1 200 kW, gives "VFI according to IEC/EN 62040 definition (%) up to 97%" and "VFD according to IEC/EN 62040 definition (%) up to 99%", the second in its ECO mode, which "allows the energy flow to pass through the bypass line". ABB's specification for its DPA 500 (2015, its 480 V North American version) gives the efficiency against load in normal mode: "100% load 96.28 % 75% load 96.46 50% load 96.41 25% load 95.47". The UPS's batteries carry the load until the **generators** start and take over. Neither data sheet gives a battery time, and I found no vendor page that did, so this lesson gives none. Some Dutch generators burn HVO, a renewable diesel: Digital Realty's ESG report for 2023 says it "continues to expand its use of hydrotreated vegetable oil (HVO)" and names "France, Spain, and the Netherlands" among its markets, without naming sites.
"##)
    .figure(
        fig("pwr-chain"),
        "The chain from the grid to the transistors as a model, for 100 kW drawn from the grid. The model's defaults: transformer 99%, UPS 97% (Vertiv's \"up to 97%\" in double conversion), switchboard, PDU and cables 99.5%, PSU 96% (what the EU requires of a single-output server PSU at half load), VRM 90% (the model's: no vendor figure was read). Each stage's range is the model's; the UPS's top of 99% is Vertiv's ECO-mode figure and the PSU's top of 96.5% is 80 PLUS Ruby's figure at half load. Each stage is a fixed efficiency: real ones change with load, as the PSU figure below shows. Fans and everything else on a server's 12 V rail are left out. Pick a stage (or press its box) and set its efficiency.",
    )
    .goal(
        "worth",
        "Change one stage, within its range, to raise the share that reaches the transistors as far as any single change can.",
        fig("pwr-chain"),
        "changed=1&e2e_at_least=87.1",
        "The VRM to 95%: 82.6% becomes 87.1%, 4.6 kW more of every 100 kW reaching the chips. The stages multiply, so any stage's efficiency scales the end result by the same factor, and the stage worth most is the one with the most room: the VRM can gain 5 points, the UPS only 2 (to 84.3%), the PSU half a point (to 83.0%).\n\nThe tempting answer is the UPS, because it is the biggest box and ECO mode is a switch away; but its 2 points are worth less than the VRM's 5, and ECO mode gives up the VFI regulation that double conversion buys. The tempting reading of the losses as an order of importance also fails: the VRM loses most watts (9.2 kW) because it is the least efficient, not because it comes last.",
    )
    .hint("The share that arrives is the product of the five efficiencies. Which one can rise by the largest factor?")
    .goal(
        "eighty",
        "From the defaults, make exactly one change that brings the end-to-end share down to 80.0%.",
        fig("pwr-chain"),
        "changed=1&near80=1",
        "The UPS at 94% (80.0%) or the PSU at 93% (also 80.0%, to a tenth). 80 / 82.555 = 0.969: any stage multiplied by 0.969 does it, so the UPS's 0.97 becomes 0.940 and the PSU's 0.96 becomes 0.930. The VRM would have to drop to 87.2%, between its steps of 87.0% (79.8%) and 87.5% (80.3%); the transformer and the distribution cannot go low enough in their ranges.\n\nThe tempting slip is to subtract: taking the 2.6 points off one stage, a UPS at 94.4% or a PSU at 93.4%, gives 80.3%, not 80. A stage's efficiency is a share of what reaches that stage, not of what reaches the chips, so the stages multiply and the change must be a factor.",
    )
    .hint("Divide 80 by 82.555, then multiply one stage's efficiency by that.")
    .text(r##"
**The PSU and the law.** A PSU's efficiency depends on its load, and both the industry's label and the EU's law are written as efficiencies at fixed loads. The 80 PLUS programme (CLEAResult's page "80 PLUS PSU ratings explained") has a table for "230V, 277V Internal Redundant" supplies, the kind servers carry in pairs: Titanium is 90% at 10% load, 94% at 20%, 96% at 50% and 91% at 100%, and Platinum 88, 90, 94 and 91%. The EU's Regulation 2019/424 on servers, Annex II (the Commission's product page says the regulation "is under review"), sets the floor for every server sold in the EU: "From 1 January 2023", a single-output PSU must reach 90% at 10% load, 94% at 20%, 96% at 50% and 91% at 100%, with a power factor of at least 0.95 at 50%. Those are the Titanium numbers: since 2023 the law asks of a server PSU what the top common label asked before. A multi-output PSU must reach 90, 94 and 91% at 20, 50 and 100%.

The curve has a peak near half load and falls at both ends, and a pair of redundant PSUs shares the load between them. The model node's four 2.6 kW supplies carry about 4 kW, 1 kW each, 38% of their rating. Whether two supplies sharing a load waste more than one carrying it while the other waits depends on where on the curve they sit.
"##)
    .figure(
        fig("pwr-curve"),
        "A PSU's efficiency against its load as a model of one 2.6 kW supply (the model node's). The points are the 80 PLUS Titanium figures for redundant 230 V supplies, which are also the EU's minimum for a single-output server PSU since 2023: 90% at 10% load, 94% at 20%, 96% at 50%, 91% at 100%. The model's: straight lines between those points; below 10% load a fixed loss equal to the loss at 10% (28.9 W); and a supply on standby that draws nothing (a real one draws a little and must take over at once, which is why most servers share). Two sharing put half the load on each; standby puts all of it on one. Set the load and pick the arrangement.",
    )
    .goal(
        "standby",
        "Find the highest load, in the slider's 50 W steps, at which one supply carrying it all, the other on standby, still wastes less than two sharing it.",
        fig("pwr-curve"),
        "standby_better=1&highest=1",
        "1 600 W, 62% of one supply's rating. There, one supply loses 86.9 W against 89.2 W for two at 800 W each; at 1 650 W one loses 93.2 W against 90.8 W for two. Below that load, two supplies sit low on the curve where efficiency falls and each pays its own fixed loss; above it, one supply climbs past its peak towards 91%.\n\nThe tempting answer is 1 300 W, half the rating, from the thought that one supply is better only while it stays at or below its 96% peak. But two supplies at 650 W each run at 25% load, 94.3% in the model, and pay twice: the single supply wins well past its peak. The model node's 1 kW a supply puts a pair at 2 000 W, above the crossover: there sharing saves about 43 W, so in the model the node's sharing is also the cheaper arrangement.",
    )
    .hint("Move the load up in 50 W steps and compare the two losses in the readout.")
    .text(r##"
**Why 48 V.** The PSU's DC output still has to travel along the board to the VRMs, and the current it needs for a given power is I = P / V. For 1 kW, 12 V needs 83.3 A and 48 V needs 20.8 A, a quarter. The heat in a conductor is I²R, so in the same copper the loss falls with the square: a sixteenth. Texas Instruments' design guide TIDUFF4 (October 2025): "The architecture shifts to a higher voltage for distribution, 48V, from 12V, to reduce I²R losses." The last step, to the chip, is where currents grow: Infineon's slides of 17 July 2023 show chips moving to "<1V" and say "200 µOhm PDN: only 12.5W loss at 250A, but 200W at 1000A". Take the model node's 700 W GPU at 0.8 V (the model's voltage): it needs 875 A, which is why the VRMs sit as close to the chip as they can.

The Open Compute Project's **Open Rack V3** moves the PSUs out of the servers into **power shelves** that feed a **busbar** running up the back of the rack. Its base specification (24 August 2022) offers a nominal 51 V, "between 46V and 52V", or 54 V, "between 52V and 56V", and rates each server's connector to the busbar at "100A continuous". The ORv3 power shelf specification (rev 1.0): "6x 3kW rectifier slots. Output power: 15kW with N+1", from "200-277 V nominal" a phase; one supplier lists its ORv3 busbar at 18 kW and 48 V DC. Lesson 2's DGX B300 busbar version takes 54 V DC, and the NVL72's shelves give "50V-51V". The next step is already written down: OCP's Mt. Diablo specification (8 October 2026), from Microsoft, Meta and Google, puts the power in a rack of its own, "from 800kW to 1MW+", and feeds the IT racks at "±400VDC or differential 800Vdc": 400 V either side of a midpoint, 800 V between the poles.
"##)
    .number(
        "ratio",
        "The same 1 kW is carried at 12 V and at 48 V through the same conductor. How many times larger is the I²R loss at 12 V?",
        16.0,
        "times",
        "16. At 12 V the current is 1 000 / 12 = 83.3 A; at 48 V it is 20.8 A, four times less. The loss is I²R, so (83.3 / 20.8)² = 4² = 16 with R unchanged.\n\nThe tempting 4 compares currents, not losses: the square is the whole point. Going the other way, Infineon's own figure shows it: 250 A in 200 µΩ is 12.5 W, four times the current, 1 000 A, is 200 W, sixteen times the loss.",
    )
    .hint("Work out each current from I = P / V, then square their ratio.")
    .text(r##"
**The rack's feeds.** A rack is fed by circuits from the hall's PDUs or busways, each behind its own breaker. One phase at 230 V and 16 A is 3.68 kVA, at 32 A 7.36 kVA; three phases at 400 V and 32 A are √3 × 400 × 32 = 22.2 kVA. Raritan's specification for its PX3-5911U rack PDU (28 May 2018) prints exactly that: "400V, 3s Wye", "32A, 22.2kVA", an "IEC 60309 3P+N+E 6h 32A (4P5W)" plug, "Power Capacity: 21.1kVA at 380V, 23.0kVA at 415V", "Nominal Output Voltage: 230V" at "(42) IEC320 C13, 10A" and "(6) IEC320 C19, 16A" outlets, six branch breakers, and metering to "ISO/IEC 62053-21 1%". The plug is the red industrial **IEC 60309** ("CEE") connector; Mennekes: "Most red plugs are made for voltages between 380 and 480 V", and the earth pin's clock position, "400 V = 6 h", keeps a plug out of the wrong socket. The outlets are **IEC 60320** couplers: Schurter rates its C14 inlet "10 A / 250 VAC; 50 Hz" by IEC and "15 A" by UL, and its C19 outlet "16 A / 250 VAC; 50 Hz".

**kVA is not kW.** A rating in kVA is volts times amperes, which is what heats a cable and trips a breaker. The power a load turns into work, kW, is kVA times its power factor. Schneider's page for its APC AP8886 calls a similar 32 A three-phase PDU "22kW 230V 32A": kW only at a power factor of 1. A rack of server PSUs at the EU's minimum of 0.95 gets 22.2 × 0.95 = 21.1 kW from that feed.

**What a rating means.** Raritan's blog (18 February 2015): "In North America circuits are to be loaded to 80% of their maximum capacity", while "In Europe and other parts of the world circuits are simply described at their rated capacity, e.g., 16A and 32A." The 80% rule is North American; I found no European rule like it. What European standards define is the rating itself: Schneider's FAQ on its iC60 breakers says IEC 60898-1 testing "is to be done at temperature reference 30°C", so a breaker's rated current is what it carries at that ambient; and IEC 61439-1's **rated diversity factor** is, in Rittal's words, "the factor with which the outgoing feeders of a low-voltage switchgear may be continuously and simultaneously operated, with due regard for reciprocal thermal influences". In IEC practice the margin sits in the rating's conditions, the reference temperature and the board's diversity factor, rather than in a flat 80%. How much an operator keeps below a feed's rating beyond that is its own practice and its contract with you, not a European rule.
"##)
    .about(
        "feedkva",
        "What apparent power, in kVA, can one three-phase feed at 400 V between phases and 32 A a phase carry?",
        three_phase_kva(LINE_V, FEED_A),
        0.1,
        "kVA",
        "22.2 kVA: √3 × 400 V × 32 A = 22 170 VA, which is Raritan's \"32A, 22.2kVA\". The same with the phase voltage: 3 × 230.9 V × 32 A.\n\nThe tempting 12.8 kVA multiplies 400 V by 32 A and forgets that three phases each carry 32 A (it is the √3 slip); the tempting 38.4 kVA multiplies 3 × 400 × 32, counting line-to-line voltage three times. And 22.2 is kVA, not kW: at a power factor of 0.95 the rack gets 21.1 kW of it. An 80% cut to 17.7 kVA would be the North American rule applied where it does not hold.",
    )
    .hint("Three phases: √3 × line voltage × current a phase.")
    .text(r##"
**Redundancy.** **N** is just enough capacity: one UPS, one feed, lose it and the load is gone. **N+1** adds one spare unit to a group that shares a load, such as two UPS modules in parallel where one could carry it all. **2N** doubles the whole path: feed A from one UPS and feed B from another, so that either path alone carries everything. Lesson 2's machines are built to ride on such feeds, their PSUs at N+N, half on each: the DGX B300's six PSUs on the surviving feed give 6 × 3.2 = 19.2 kW against its 15 kW maximum; the model node's two 2.6 kW supplies on one feed give 5.2 kW against about 4 kW; the NVL72's four remaining shelves give 132 kW against about 120. A dual-corded server divides its draw across both feeds, so each feed normally carries about half the rack, and when one trips the other must take all of it.

Breakers are also **selective**: each is chosen so that the one nearest a fault opens first and the ones upstream stay closed, so a short in one PDU takes out that PDU's circuit and not the hall.

The hall in the running example limits an air-cooled rack to 20 kW, the model's. One 32 A feed carries 21.1 kW at a power factor of 0.95. That a rack's limit stays below what one of its feeds carries alone is my reading of what such a limit protects: on a 2N rack, losing a feed is survivable only if the other can carry everything.
"##)
    .figure(
        fig("pwr-feeds"),
        "A rack on two 3 × 32 A feeds as a model. The model's: each node draws what you set (the model node draws about 4 kW) through four 2.6 kW PSUs, two on feed A and two on feed B, shared equally among those that work (node 1's four can be pulled); 1 kW of switches with one supply on each feed; a power factor of 0.95 for the whole rack and three balanced phases, so one feed carries 21.1 kW, 32 A a phase; a breaker that trips at once when its feed is over 32 A (a real one takes longer the smaller the overload); a node shuts down when the supplies it has left cannot give its draw (real ones may cap instead, as lesson 2 showed); a failed UPS loses its output (real UPSs switch to a static bypass on an internal fault, which the model leaves out). 2N feeds A from UPS 1 and B from UPS 2; N+1 feeds both from the two UPSs in parallel, either able to carry the rack; N feeds both from UPS 1 alone. The PDUs' own branch breakers are not modelled. Press a breaker to trip it, a UPS to fail it, a PSU of node 1 to pull it.",
    )
    .goal(
        "dark",
        "Load the rack so that both feeds look comfortable while both are on (each at or below its rating), and yet the whole rack goes dark when you trip one breaker by hand.",
        fig("pwr-feeds"),
        "hand=1&ups=0&pulled=0&fine=1&dark=1",
        "Any rack above 21.1 kW whose nodes draw 5 kW or less does it (the sliders reach 8 × 5 + 1 = 41 kW): for example six nodes at 4 kW and the switches, 25 kW, 12.5 kW and 19 A a phase on each feed. Trip A and B must carry 25 kW, 38.0 A a phase; in the model its breaker trips at once and the rack is dark (a real 32 A breaker at 1.19 times its rating may hold for a long time while the cable and PDU run over their rating, which is no better). Each feed looked fine at 59% of its rating, because 2N's promise is not about each feed's load but about the total against one feed. Nodes at 5.5 or 6 kW instead shut down when they lose a feed, since two 2.6 kW supplies give 5.2 kW, and the switches stay up on the other feed.\n\nThe tempting setting is five nodes at 4 kW, 21 kW, past the hall's 20 kW limit: it survives, with 31.9 A on the last feed, 62 W short of its limit. And the 80% thinking misleads the other way: 21 kW is 99.7% of a feed: within the rating, and survivable in this model, but only if the breaker, board and cable were rated for continuous full load at their real temperature.",
    )
    .hint("2N survives a lost feed only while the whole rack fits on one feed. What is one feed's limit in kW?")
    .goal(
        "onepsu",
        "With lesson 2's rack (four nodes at 4 kW), pull one PSU of node 1 and lose one feed so that node 1 goes down and every other node stays up.",
        fig("pwr-feeds"),
        "pulled=1&live=1&node1=0&others=1",
        "Pull a PSU on one feed, then lose the other: pull A1 and trip B (or fail UPS 2 in 2N). Node 1 is left with A2 alone, 2.6 kW against its 4 kW, and goes down; the other nodes keep two supplies on A, 5.2 kW each, and feed A carries 13 kW. Pull and lose on the same side and node 1 keeps both its B supplies and stays up.\n\nThe tempting reading is that one pulled PSU of four costs nothing, since three supplies still give 7.8 kW. Before the feed was lost that was true; but N+N is a promise about each half, and a pulled PSU breaks it for its node, silently, until the other feed goes. A pulled PSU is replaced, not budgeted around.",
    )
    .hint("Node 1 needs two supplies on whichever feed survives.")
    .text(r##"
**Measuring.** Every layer has its own meter: the hall's meters at the transformer and the UPS; the PDU's per-outlet meters (Raritan's 1%); each PSU's input and output, read through the BMC (lesson 6); and inside the server the CPU's **RAPL** (Running Average Power Limit) energy counters and the GPU's `power.draw`, "for the entire board" in `nvidia-smi`'s words. They never add up to the wall, because each sees only its own part and none sees the losses between them: the PDU outlet sees the PSU's input, RAPL sees a processor package after its VRM, the GPU its board.

Linux shows RAPL through **powercap**. Its documentation (v7.0) describes "power zones" with "energy monitoring attributes (energy_uj, max_energy_range_uj)", and adds "Since Intel RAPL doesn't provide instantaneous power value, there is no power_uw attribute": you take two readings and divide by the time between them. The driver names its domains `package`, `core`, `uncore`, `dram` and `psys`; the kernel's header calls package the "entire package/socket", and on AMD the driver sets up only package and core. `psys`, added in 2016 for "controlling entire SoC instead of just CPU package", depends on the maker: "not all Skylake systems will support PSys". None of them is the wall. package, core and dram are parts of the processor and memory; psys, where the maker wires it, is meant as the whole platform's draw (turbostat's manual at v7.0: "Watts consumed by the whole platform (RAPL PSYS)"; the 2016 commit: "useful for thermal and power control when source of power/thermal is not just CPU/GPU"), which still leaves out the adapter's own loss, and laptoptwo's, below, shows it cannot be trusted unchecked. Since the PLATYPUS attack, which read keys from unprivileged power readings (CVE-2020-8694), Linux makes `energy_uj` readable by root only: commit 949dd0104c49, "powercap: restrict energy meter to root access" (10 November 2020), and v7.0's powercap_sys.c still sets it `S_IRUSR`.

On laptopthree (Run 18, 10 December 2026, Ubuntu's kernel 7.0.0-48), first as a user; then a script read each domain's directory, name and `energy_uj` with `sudo cat`, at idle and again 7.2 s apart during a 10 s busy loop on all eight threads. This is an excerpt: `...` marks lines left out, and from the two readings under load the `intel-rapl-mmio` and `uncore` lines are left out too.

```
$ grep . /sys/class/powercap/*/name
/sys/class/powercap/intel-rapl-mmio:0/name:package-0
/sys/class/powercap/intel-rapl-mmio:0:0/name:dram
/sys/class/powercap/intel-rapl:0/name:package-0
/sys/class/powercap/intel-rapl:0:0/name:core
/sys/class/powercap/intel-rapl:0:1/name:uncore
/sys/class/powercap/intel-rapl:0:2/name:dram
/sys/class/powercap/intel-rapl:1/name:psys
$ ls -l /sys/class/powercap/intel-rapl:0/energy_uj
-r-------- 1 root root 4096 Dec 10 03:04 /sys/class/powercap/intel-rapl:0/energy_uj
$ cat /sys/class/powercap/intel-rapl:0/energy_uj
cat: /sys/class/powercap/intel-rapl:0/energy_uj: Permission denied
...
intel-rapl:0 package-0 15177161524
intel-rapl:0:0 core 7596560020
intel-rapl:0:2 dram 6001279863
intel-rapl:1 psys 36447443925
...
intel-rapl:0 package-0 15475050654
intel-rapl:0:0 core 7889905033
intel-rapl:0:2 dram 6003431164
intel-rapl:1 psys 36870665986
elapsed_ns 7232209066
```

The package used 15 475 050 654 − 15 177 161 524 = 297 889 130 µJ, 297.9 J in 7.23 s: about 41.2 W (the time brackets both sets of reads, so "about"), against 0.59 W idle. The core, inside the package, took 40.6 W of it, memory 0.30 W, psys 58.5 W. laptopone's Ryzen 7 5700U, whose driver offers only package and core, read 1.47 W idle and 32.9 W loaded, of which its core domain read only 3.72 W: the driver reads AMD's core counter, which Linux's perf driver describes as "consumption of a single physical core", so that is probably one core of eight (my inference). Its GPU's `power.draw` read 16.06 W once `nvidia-smi` had woken it. laptoptwo's i5-8265U read 1.87 and 29.0 W, and its psys did not follow the load at all (11.28 W idle, 11.36 W loaded), which nothing read here explains.
"##)
    .text(r##"
Without a meter, two readings come near a whole laptop's draw: psys where the maker supports it, and the battery's rate while it runs on battery. The kernel's power-supply class gives `_NOW` attributes as "momentary/instantaneous values", and a battery's draw is everything after the charger, still not the wall. In Run 18 all three laptops were on AC, two with full batteries and the third at 99% and not charging, and their batteries read nothing useful:

```
AC online=1
BAT0 status=Not charging power_now=0 current_now= voltage_now=12289000
```

and `upower -d` gave `energy-rate: 0 W` on each. To see a laptop's draw this way you would unplug it, which the lab does properly; a socket meter is the only way to see the wall itself.
"##)
    .choice(
        "rapl",
        "laptopthree's package read about 41.2 W under load, its core 40.6 W and its memory 0.30 W. What would a meter in its wall socket have read?",
        &[
            "More than 41.2 W: the package is one consumer behind its VRM; psys's 58.5 W is the platform's own estimate after the adapter, and only a socket meter sees the adapter's loss too",
            "About 82.0 W, the package, core and memory added together",
            "41.2 W: the package domain is the whole processor, and a laptop is mostly processor",
            "Less than 41.2 W, because RAPL counts energy the chip asks for, not energy it uses",
        ],
        0,
        "More than 41.2 W. The kernel calls the package domain the \"entire package/socket\", so it is one consumer, fed through its VRM; memory, drives and screen lie outside it. psys, 58.5 W here, is meant as the whole platform's draw, but it is the platform's own estimate after the adapter, and on laptoptwo it did not even follow the load; only a socket meter sees the adapter's loss too. The battery could have given the machine's draw after the charger, but it was on AC and read 0.\n\nThe tempting 82.0 W adds domains that nest: the core is inside the package (40.6 of the 41.2 W), so adding them counts the core twice; only dram is a separate domain, and 41.5 W for package and memory is still not the wall. The tempting 41.2 W takes the package for the whole laptop, which psys's own reading already contradicts.",
    )
    .hint("Which domains sit inside which, and which losses sit between the socket and the processor?")
    .text(r##"
**PUE.** The hall's own measure is **power usage effectiveness**: the facility's energy over the IT equipment's energy. The Green Grid's White Paper 49 (2012) defines it as "the ratio of total facilities energy to IT equipment energy", and prefers energy over a year to a moment's power ("energy-based sampling more accurately reflects long-term energy use"). It is standardised as ISO/IEC 30134-2, whose second edition appeared in January 2026, and the EU's Delegated Regulation 2024/1364 writes it as "PUE = EDC/EIT". The facility side holds, in White Paper 49's words, UPS systems, switchgear, generators, PDUs, batteries "and distribution losses external to the IT equipment", and the cooling. So a PSU's and a server fan's losses count as IT: a more efficient PSU lowers the facility's total and the IT's alike, and with the overheads unchanged it even raises PUE slightly, since the IT's energy is the denominator (my reading of the definition). Reused heat lowers no PUE either: White Paper 49 says including reuse "obfuscates results". CSC's news of 25 April 2023 on its Kajaani hall: "LUMI's PUE value with excess heat utilization is 1.24 and without 1.04", because "the priming of the heat with heat pumps will consume energy"; that heat gives "20% of Kajaani's annual district heat". Reuse has its own measure, the **ERF** (ISO/IEC 30134-6: "the ratio of energy being reused divided by the sum of all energy consumed"), and water its own, the **WUE** (ISO/IEC 30134-9).

The EU now asks for these numbers. The Energy Efficiency Directive (EU) 2023/1791, Article 12, has Member States require, by 15 May 2024 and every year after, the owners and operators of data centres with an installed IT power demand of at least 500 kW to publish the information in its Annex VII. Delegated Regulation 2024/1364 has them report the meters behind these numbers (total and IT energy, water, reused and renewable energy) to a European database, first by 15 September 2024 and then by 15 May each year, and defines PUE, WUE, ERF and the renewable energy factor from them. On 21 September 2026 the Commission proposed a rating scheme on top, whose first labels are "expected to be displayed in 2027". The industry's own pact, the Climate Neutral Data Centre Pact: "By January 1, 2025 new data centers operating at full capacity in cool climates will meet an annual PUE target of 1.3, and 1.4 for new data centers operating at full capacity in warm climates. Existing data centers will achieve these same targets by January 1, 2030." Jülich houses JUPITER in a modular data centre of "around 50 containers" with "hot water cooling" from "36 to over 40 degrees Celsius", and estimates its draw at "around 11 megawatts"; no FZJ page I read gives its PUE. Nor could I find a Dutch co-location operator's own measured annual PUE for a named site, or a PUE for SURF's Snellius.
"##)
    .figure(
        fig("pwr-pue"),
        "A hall's year as a model, for an IT load of 1 MW all year (8 760 MWh). The model's: cooling as a share of the IT energy; the UPS's losses at the efficiency you set (on the IT load only); lighting and the rest as a share; and heat reuse, when on, that captures 60% of the IT's heat and lifts it with heat pumps of a coefficient of performance of 4, whose electricity counts in the facility's energy, as CSC says LUMI's does. The values are chosen so that the defaults can be set to CSC's two numbers; they are not CSC's data. Heat taken by the heat pumps is not taken off the cooling, which a real hall would gain. ERF is the heat delivered over the facility's energy, as 2024/1364 defines it.",
    )
    .goal(
        "lumi",
        "Without heat reuse, bring the hall to LUMI's 1.04; then switch heat reuse on and read 1.24.",
        fig("pwr-pue"),
        "reuse=1&pue=1.24",
        "For example cooling 2%, the UPS at 99% (1.0% loss) and the rest at 1% give 1.04; reuse adds the heat pumps' 0.6 / (4 − 1) = 0.20 of the IT's energy, so PUE rises to 1.24, while the hall now delivers 7 008 MWh of heat a year and its ERF goes from 0 to 0.65. The change that makes the hall better for Kajaani makes its PUE worse: that is why CSC quotes two numbers.\n\nThe tempting reading is that heat reuse should lower PUE, since the heat is no longer wasted. PUE only divides electricity by electricity, so it cannot see heat leaving for a town; the ERF is there for that. And reaching 1.04 by cutting cooling alone is not possible here: the UPS's loss and the rest must come down too.",
    )
    .hint("PUE is 1 plus each overhead as a share of the IT's energy. The heat pumps add 0.6 / (COP − 1).")
    .about(
        "pue",
        "A hall's meters read, over a year: IT equipment 21 900 MWh; cooling 3 066 MWh; UPS and distribution losses 876 MWh; lighting and offices 219 MWh; and 4 000 MWh of heat delivered to a district network. What is its PUE?",
        meters_pue(),
        0.005,
        "",
        "1.19. The facility's energy is 21 900 + 3 066 + 876 + 219 = 26 061 MWh, and 26 061 / 21 900 = 1.19. The IT load averaged 21 900 / 8 760 = 2.5 MW.\n\nThe tempting 1.01 subtracts the 4 000 MWh of heat, which no PUE does (it is the ERF's business); the tempting 0.19 divides only the overheads by the IT's energy and forgets the IT's own share. A PSU's or a fan's losses would already sit inside the 21 900.",
    )
    .hint("Facility energy over IT energy; heat delivered is not in either.")
    .text(
        "**What you can do now**

- Name each stage from the 10 kV grid to a chip's rail, what it does and roughly what it loses, and say which improvement is worth most in a chain that multiplies.
- Work out a feed's kVA from its voltage and current, its kW from the power factor, and say what a 16 A or 32 A rating means in Europe and where the 80% rule comes from.
- Say what N, N+1 and 2N survive, and check that a rack on two feeds still fits on one.
- Read a PSU's efficiency from the 80 PLUS points and the EU's 2019/424, and say when one supply on standby wastes less than two sharing.
- Explain 48 V and busbars by I = P / V and I²R.
- Read RAPL's domains as root, turn two readings into watts, and say what RAPL, `nvidia-smi` and a battery do not see.
- Compute PUE from a hall's meters and say why heat reuse does not lower it.

Next: where the heat goes.",
    )
}

// The chain: pwr-chain.

/// Each stage: name, short name, default, lowest and highest, step, all in
/// tenths of a percent.
const STAGES: [(&str, &str, u32, u32, u32, u32); 5] = [
    ("Transformer", "Trafo", 990, 970, 995, 5),
    ("UPS", "UPS", 970, 900, 990, 5),
    ("Switchboard, PDU, cables", "PDU", 995, 980, 999, 1),
    ("Server PSU", "PSU", 960, 880, 965, 5),
    ("VRM to the chips", "VRM", 900, 850, 950, 5),
];
/// kW drawn from the grid in the chain figure.
const GRID_KW: f64 = 100.0;

/// The chain from the grid to the transistors.
#[derive(Clone, Debug)]
pub struct Chain {
    eff: [u32; 5],
    stage: usize,
}

impl Chain {
    pub fn new(spec: &FigureSpec) -> Self {
        let stage = usize::try_from(spec.whole("stage", 1).clamp(0, 4)).unwrap_or(1);
        Self {
            eff: STAGES.map(|s| s.2),
            stage,
        }
    }

    fn e(&self, i: usize) -> f64 {
        f64::from(self.eff[i]) / 1000.0
    }

    /// The share of the grid's power that reaches the transistors.
    fn end(&self) -> f64 {
        (0..5).map(|i| self.e(i)).product()
    }

    fn changed(&self) -> usize {
        self.eff
            .iter()
            .zip(STAGES.iter())
            .filter(|(e, s)| **e != s.2)
            .count()
    }

    /// kW lost in each stage.
    fn lost(&self) -> [f64; 5] {
        let mut p = GRID_KW;
        let mut out = [0.0; 5];
        for (i, o) in out.iter_mut().enumerate() {
            *o = p * (1.0 - self.e(i));
            p *= self.e(i);
        }
        out
    }

    fn pct(per_mille: u32) -> String {
        format!("{}.{}%", per_mille / 10, per_mille % 10)
    }

    fn set_eff(&mut self, value: f64) {
        let (_, _, _, lo, hi, step) = STAGES[self.stage];
        let v = stop(value, lo, hi);
        self.eff[self.stage] = lo + (v - lo + step / 2) / step * step;
        self.eff[self.stage] = self.eff[self.stage].min(hi);
    }
}

impl Figure for Chain {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold", "Grid 100 kW");
        svg.text(
            (392.0, 14.0),
            "lf-small lf-bold lf-end",
            &format!("Chips {} kW", tidy(GRID_KW * self.end(), 1)),
        );
        let lost = self.lost();
        for (i, (name, short, ..)) in STAGES.iter().enumerate() {
            let x = 8.0 + i as f64 * 78.0;
            let chosen = i == self.stage;
            svg.hit(&format!("stage:{i}"), name, |s| {
                s.rect(
                    (x, 26.0, 70.0, 46.0),
                    5.0,
                    if chosen { "lf-c2 lf-chosen" } else { "lf-c2" },
                );
                s.text((x + 35.0, 44.0), "lf-mid lf-small lf-bold", short);
                s.text((x + 35.0, 62.0), "lf-mid lf-small", &Self::pct(self.eff[i]));
            });
            if i < 4 {
                svg.arrow((x + 70.0, 49.0), (x + 78.0, 49.0), "lf-line");
            }
            svg.text(
                (x + 35.0, 90.0),
                "lf-mid lf-small lf-warn",
                &format!("−{} kW", tidy(lost[i], 2)),
            );
        }
        // A bar: what reaches the chips and what each stage loses.
        let scale = 384.0 / GRID_KW;
        let mut x = 8.0;
        let used = GRID_KW * self.end();
        svg.rect((x, 104.0, used * scale, 20.0), 0.0, "lf-fill-good");
        x += used * scale;
        for (i, l) in lost.iter().enumerate() {
            svg.rect(
                (x, 104.0, (l * scale).max(0.5), 20.0),
                0.0,
                &format!("lf-c{}", i + 1),
            );
            x += l * scale;
        }
        svg.text(
            (8.0, 142.0),
            "lf-small",
            &format!(
                "{} of the grid's power reaches the chips",
                Self::pct((self.end() * 1000.0).round() as u32)
            ),
        );
        let (name, _, default, lo, hi, _) = STAGES[self.stage];
        svg.text((8.0, 166.0), "lf-small lf-bold", &format!("Chosen: {name}"));
        svg.text(
            (8.0, 184.0),
            "lf-small",
            &format!(
                "Range {} to {}; default {}",
                Self::pct(lo),
                Self::pct(hi),
                Self::pct(default)
            ),
        );
        svg.text(
            (8.0, 204.0),
            if self.changed() == 0 {
                "lf-small lf-muted"
            } else {
                "lf-small lf-accent"
            },
            &format!(
                "{} changed from the defaults",
                if self.changed() == 1 {
                    "1 stage".to_owned()
                } else {
                    format!("{} stages", self.changed())
                }
            ),
        );
        svg.text(
            (8.0, 236.0),
            "lf-tiny lf-muted",
            "Bar: green reaches the chips; each tint is one stage's loss.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (_, _, _, lo, hi, step) = STAGES[self.stage];
        let shorts: Vec<&str> = STAGES.iter().map(|s| s.1).collect();
        vec![
            pick("stage", "Stage", &shorts, self.stage),
            slider(
                "eff",
                "Efficiency, tenths of a percent",
                (f64::from(lo), f64::from(hi), f64::from(step)),
                f64::from(self.eff[self.stage]),
                Self::pct(self.eff[self.stage]),
            ),
            button("reset", "Defaults", self.changed() > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("stage") {
            self.stage = i.min(4);
        }
        if let Some(i) = action.hit("stage:").and_then(|s| s.parse::<usize>().ok())
            && i < 5
        {
            self.stage = i;
        }
        if let Some(v) = action.set("eff") {
            self.set_eff(v);
        }
        if action.pressed() == Some("reset") {
            self.eff = STAGES.map(|s| s.2);
        }
    }

    fn readout(&self) -> String {
        let lost = self.lost();
        format!(
            "Of 100 kW from the grid, {} kW reach the chips ({}); the transformer at {} loses {} kW, the UPS at {} loses {} kW, the distribution at {} loses {} kW, the PSU at {} loses {} kW and the VRM at {} loses {} kW.",
            tidy(GRID_KW * self.end(), 2),
            Self::pct((self.end() * 1000.0).round() as u32),
            Self::pct(self.eff[0]),
            tidy(lost[0], 2),
            Self::pct(self.eff[1]),
            tidy(lost[1], 2),
            Self::pct(self.eff[2]),
            tidy(lost[2], 2),
            Self::pct(self.eff[3]),
            tidy(lost[3], 2),
            Self::pct(self.eff[4]),
            tidy(lost[4], 2),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "changed" => is(want, self.changed() as f64),
            "e2e_at_least" => want
                .parse::<f64>()
                .is_ok_and(|w| self.end() * 100.0 >= w - 1e-9),
            "near80" => flag(want, (self.end() - 0.8).abs() < 0.0005),
            _ => false,
        })
    }
}

// The PSU's curve: pwr-curve.

/// The 80 PLUS Titanium points for redundant 230 V supplies, which are
/// also the EU's 2023 minimum for single-output server PSUs.
const CURVE: [(f64, f64); 4] = [(0.1, 0.90), (0.2, 0.94), (0.5, 0.96), (1.0, 0.91)];

/// A PSU's efficiency at `x` of its rating, between 10% and 100%.
fn psu_eff(x: f64) -> f64 {
    let x = x.clamp(0.1, 1.0);
    for w in CURVE.windows(2) {
        let ((a, ea), (b, eb)) = (w[0], w[1]);
        if x <= b {
            return ea + (eb - ea) * (x - a) / (b - a);
        }
    }
    CURVE[3].1
}

/// Watts one PSU loses delivering `x` of its rating: below 10%, the
/// loss at 10% (the model's).
fn psu_loss_w(x: f64) -> f64 {
    let rated = NODE_PSU_KW * 1000.0;
    if x < 0.1 {
        0.1 * rated * (1.0 / CURVE[0].1 - 1.0)
    } else {
        x * rated * (1.0 / psu_eff(x) - 1.0)
    }
}

/// Two PSUs sharing a load, or one with the other on standby.
#[derive(Clone, Debug)]
pub struct Curve {
    load: u32,
    standby: bool,
}

impl Curve {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            load: stop(spec.number("load", 1000.0) / 50.0, 2, 52) * 50,
            standby: spec.flag("standby"),
        }
    }

    fn rated() -> f64 {
        NODE_PSU_KW * 1000.0
    }

    fn shared_loss(load: u32) -> f64 {
        2.0 * psu_loss_w(f64::from(load) / 2.0 / Self::rated())
    }

    fn standby_loss(load: u32) -> f64 {
        psu_loss_w(f64::from(load) / Self::rated())
    }

    fn standby_better_at(load: u32) -> bool {
        Self::standby_loss(load) < Self::shared_loss(load)
    }

    fn highest(&self) -> bool {
        Self::standby_better_at(self.load)
            && self.load < 2600
            && !Self::standby_better_at(self.load + 50)
    }

    fn eff_at(load_w: f64) -> f64 {
        let x = load_w / Self::rated();
        x * Self::rated() / (x * Self::rated() + psu_loss_w(x))
    }
}

impl Figure for Curve {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // Axes: load 0 to 100% across 40..380, efficiency 80 to 100% over 200..30.
        let px = |x: f64| 40.0 + x * 340.0;
        let py = |e: f64| 200.0 - (e - 0.80) / 0.20 * 170.0;
        svg.line((40.0, 30.0), (40.0, 200.0), "lf-rule");
        svg.line((40.0, 200.0), (380.0, 200.0), "lf-rule");
        for e in [0.80, 0.85, 0.90, 0.95, 1.0] {
            svg.text(
                (34.0, py(e) + 4.0),
                "lf-tiny lf-end lf-muted",
                &format!("{}%", tidy(e * 100.0, 0)),
            );
            svg.line((40.0, py(e)), (380.0, py(e)), "lf-rule lf-dash");
        }
        for x in [0.0, 0.25, 0.5, 0.75, 1.0] {
            svg.text(
                (px(x), 214.0),
                "lf-tiny lf-mid lf-muted",
                &format!("{}%", tidy(x * 100.0, 0)),
            );
        }
        svg.text(
            (210.0, 228.0),
            "lf-tiny lf-mid lf-muted",
            &format!("Load on one PSU (of {} W)", whole(Self::rated())),
        );
        let mut d = String::new();
        for k in 1..=100 {
            let x = f64::from(k) / 100.0;
            let e = Self::eff_at(x * Self::rated());
            let _ = write!(
                d,
                "{}{:.1} {:.1} ",
                if k == 1 { "M" } else { "L" },
                px(x),
                py(e)
            );
        }
        svg.path(&d, "lf-none lf-accent-line");
        for (x, e) in CURVE {
            svg.circle((px(x), py(e)), 3.0, "lf-dot");
        }
        let load = f64::from(self.load);
        let (shared_x, single_x) = (load / 2.0 / Self::rated(), load / Self::rated());
        svg.circle(
            (px(shared_x), py(Self::eff_at(load / 2.0))),
            5.0,
            if self.standby { "lf-box" } else { "lf-on" },
        );
        svg.circle(
            (px(single_x), py(Self::eff_at(load))),
            5.0,
            if self.standby { "lf-on" } else { "lf-box" },
        );
        svg.text((48.0, 44.0), "lf-tiny", "filled: the arrangement picked");
        let (sh, sb) = (Self::shared_loss(self.load), Self::standby_loss(self.load));
        svg.text(
            (8.0, 250.0),
            "lf-small",
            &format!(
                "Two sharing, {} W each: {} W lost",
                whole(load / 2.0),
                tidy(sh, 1)
            ),
        );
        svg.text(
            (8.0, 268.0),
            "lf-small",
            &format!(
                "One on standby, {} W on one: {} W lost",
                whole(load),
                tidy(sb, 1)
            ),
        );
        svg.text(
            (8.0, 286.0),
            if sb < sh {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &if sb < sh {
                format!("Standby saves {} W", tidy(sh - sb, 1))
            } else {
                format!("Sharing saves {} W", tidy(sb - sh, 1))
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "load",
                "Load on the pair",
                (100.0, 2600.0, 50.0),
                f64::from(self.load),
                format!("{} W", whole(f64::from(self.load))),
            ),
            pick(
                "mode",
                "Arrangement",
                &["Both share", "One on standby"],
                usize::from(self.standby),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("load") {
            self.load = stop(v / 50.0, 2, 52) * 50;
        }
        if let Some(i) = action.picked("mode") {
            self.standby = i == 1;
        }
    }

    fn readout(&self) -> String {
        let (sh, sb) = (Self::shared_loss(self.load), Self::standby_loss(self.load));
        format!(
            "At {} W, two PSUs sharing lose {} W and one carrying it all loses {} W, so {} saves {} W; the {} arrangement is picked.",
            whole(f64::from(self.load)),
            tidy(sh, 1),
            tidy(sb, 1),
            if sb < sh { "standby" } else { "sharing" },
            tidy((sh - sb).abs(), 1),
            if self.standby { "standby" } else { "shared" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "standby_better" => flag(want, Self::standby_better_at(self.load)),
            "highest" => flag(want, self.highest()),
            "load" => is(want, f64::from(self.load)),
            _ => false,
        })
    }
}

// The rack's feeds: pwr-feeds.

const TOPOS: [&str; 3] = ["N", "N+1", "2N"];
/// kW of the rack's switches (lesson 2's).
const SWITCH_KW: f64 = 1.0;
/// Node 1's PSU names: two on feed A, two on feed B.
const PSU_NAMES: [&str; 4] = ["A1", "A2", "B1", "B2"];

/// What a rack's feeds carry after every trip has settled.
#[derive(Clone, Debug, PartialEq)]
struct Settled {
    live: [bool; 2],
    over: [bool; 2],
    up: Vec<bool>,
    kw: [f64; 2],
}

/// A rack on two feeds from two UPSs.
#[derive(Clone, Debug)]
pub struct Feeds {
    topo: usize,
    nodes: u32,
    /// Each node's draw in half kilowatts.
    half_kw: u32,
    hand: [bool; 2],
    ups: [bool; 2],
    pulled: [bool; 4],
}

impl Feeds {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            topo: usize::try_from(spec.whole("topo", 2).clamp(0, 2)).unwrap_or(2),
            nodes: u32::try_from(spec.whole("nodes", 4).clamp(1, 8)).unwrap_or(4),
            half_kw: stop(spec.number("kw", 4.0) * 2.0, 6, 12),
            hand: [false; 2],
            ups: [false; 2],
            pulled: [false; 4],
        }
    }

    fn node_kw(&self) -> f64 {
        f64::from(self.half_kw) / 2.0
    }

    fn demand(&self) -> f64 {
        f64::from(self.nodes) * self.node_kw() + SWITCH_KW
    }

    /// Whether each feed's UPS side gives power.
    fn sourced(&self) -> [bool; 2] {
        match self.topo {
            0 => [!self.ups[0]; 2],
            1 => [!self.ups[0] || !self.ups[1]; 2],
            _ => [!self.ups[0], !self.ups[1]],
        }
    }

    #[allow(clippy::needless_range_loop)]
    fn settle(&self) -> Settled {
        let src = self.sourced();
        let mut over = [false; 2];
        loop {
            let live = [0, 1].map(|f| src[f] && !self.hand[f] && !over[f]);
            let mut kw = [0.0; 2];
            let mut up = Vec::new();
            for n in 0..self.nodes {
                let has = |i: usize| n != 0 || !self.pulled[i];
                let a = f64::from(u8::from(live[0]) * (u8::from(has(0)) + u8::from(has(1))));
                let b = f64::from(u8::from(live[1]) * (u8::from(has(2)) + u8::from(has(3))));
                let ok = (a + b) * NODE_PSU_KW >= self.node_kw() - 1e-9 && a + b > 0.0;
                if ok {
                    kw[0] += self.node_kw() * a / (a + b);
                    kw[1] += self.node_kw() * b / (a + b);
                }
                up.push(ok);
            }
            let n_live = f64::from(u8::from(live[0]) + u8::from(live[1]));
            if n_live > 0.0 {
                for f in 0..2 {
                    if live[f] {
                        kw[f] += SWITCH_KW / n_live;
                    }
                }
            }
            let mut tripped = false;
            for f in 0..2 {
                if live[f] && kw[f] > feed_kw() + 1e-9 {
                    over[f] = true;
                    tripped = true;
                }
            }
            if !tripped {
                return Settled { live, over, up, kw };
            }
        }
    }

    fn fine(&self) -> bool {
        self.demand() / 2.0 <= feed_kw() + 1e-9
    }

    fn feed_text(s: &Settled, f: usize) -> String {
        let name = if f == 0 { "A" } else { "B" };
        if s.live[f] {
            format!(
                "Feed {name}: {} kW, {} A a phase of 32",
                tidy(s.kw[f], 1),
                tidy(phase_amps(s.kw[f]), 1)
            )
        } else if s.over[f] {
            format!("Feed {name}: tripped by overload")
        } else {
            format!("Feed {name}: dead")
        }
    }

    fn up_count(s: &Settled) -> usize {
        s.up.iter().filter(|u| **u).count()
    }
}

impl Figure for Feeds {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::too_many_lines,
        clippy::needless_range_loop
    )]
    fn draw(&self) -> String {
        let s = self.settle();
        let mut svg = Svg::new();
        // UPSs.
        for u in 0..2 {
            let x = 8.0 + u as f64 * 200.0;
            let absent = self.topo == 0 && u == 1;
            let label = if absent {
                "UPS 2, not used in N".to_owned()
            } else {
                format!(
                    "UPS {}, {}",
                    u + 1,
                    if self.ups[u] { "failed" } else { "working" }
                )
            };
            svg.hit(&format!("ups:{u}"), &label, |g| {
                g.rect(
                    (x, 8.0, 184.0, 24.0),
                    4.0,
                    if absent {
                        "lf-box"
                    } else if self.ups[u] {
                        "lf-box lf-fill-bad"
                    } else {
                        "lf-c3"
                    },
                );
                g.text(
                    (x + 92.0, 24.0),
                    if absent {
                        "lf-mid lf-small lf-muted"
                    } else {
                        "lf-mid lf-small"
                    },
                    &if absent {
                        "UPS 2 (not in N)".to_owned()
                    } else {
                        format!("UPS {}{}", u + 1, if self.ups[u] { ": failed" } else { "" })
                    },
                );
            });
        }
        svg.text(
            (200.0, 46.0),
            "lf-mid lf-tiny lf-muted",
            match self.topo {
                0 => "N: UPS 1 feeds both A and B",
                1 => "N+1: both UPSs in parallel feed A and B",
                _ => "2N: UPS 1 feeds A, UPS 2 feeds B",
            },
        );
        // Breakers.
        for f in 0..2 {
            let x = 8.0 + f as f64 * 200.0;
            let name = if f == 0 { "A" } else { "B" };
            let state = if self.hand[f] {
                "tripped"
            } else if s.over[f] {
                "overload"
            } else if s.live[f] {
                "live"
            } else {
                "dead"
            };
            svg.hit(
                &format!("brk:{f}"),
                &format!("Breaker {name}, {state}"),
                |g| {
                    g.rect(
                        (x, 54.0, 184.0, 24.0),
                        4.0,
                        if s.live[f] {
                            "lf-c1"
                        } else {
                            "lf-box lf-fill-bad"
                        },
                    );
                    g.text(
                        (x + 92.0, 70.0),
                        if s.live[f] {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-small lf-bad"
                        },
                        &format!("Feed {name} breaker: {state}"),
                    );
                },
            );
        }
        // Node 1 and its PSUs.
        svg.rect((4.0, 86.0, 392.0, 150.0), 6.0, "lf-soft");
        let node1_up = s.up.first().copied().unwrap_or(false);
        svg.text(
            (12.0, 104.0),
            if node1_up {
                "lf-small lf-bold"
            } else {
                "lf-small lf-bold lf-bad"
            },
            &format!(
                "Node 1, {} kW: {}",
                tidy(self.node_kw(), 1),
                if node1_up { "up" } else { "down" }
            ),
        );
        for (i, name) in PSU_NAMES.iter().enumerate() {
            let x = 160.0 + i as f64 * 58.0;
            let on = !self.pulled[i];
            svg.hit(
                &format!("psu:{i}"),
                &format!("Node 1 PSU {name}, {}", if on { "in" } else { "pulled" }),
                |g| {
                    g.rect(
                        (x, 92.0, 52.0, 18.0),
                        3.0,
                        if on { "lf-c4" } else { "lf-box lf-fill-bad" },
                    );
                    g.text(
                        (x + 26.0, 105.0),
                        if on {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-small lf-bad"
                        },
                        &format!("PSU {name}"),
                    );
                },
            );
        }
        // The other nodes.
        for n in 1..self.nodes {
            let k = n - 1;
            let x = 12.0 + f64::from(k % 4) * 96.0;
            let y = 118.0 + f64::from(k / 4) * 26.0;
            let up = s.up.get(n as usize).copied().unwrap_or(false);
            svg.rect(
                (x, y, 88.0, 20.0),
                3.0,
                if up { "lf-c6" } else { "lf-box lf-fill-bad" },
            );
            svg.text(
                (x + 44.0, y + 14.0),
                if up {
                    "lf-mid lf-small"
                } else {
                    "lf-mid lf-small lf-bad"
                },
                &format!("Node {}: {}", n + 1, if up { "up" } else { "down" }),
            );
        }
        let any = s.live[0] || s.live[1];
        svg.rect(
            (12.0, 176.0, 376.0, 20.0),
            3.0,
            if any { "lf-c5" } else { "lf-box lf-fill-bad" },
        );
        svg.text(
            (200.0, 190.0),
            "lf-mid lf-small",
            &format!("Switches, 1 kW: {}", if any { "up" } else { "down" }),
        );
        svg.text(
            (12.0, 222.0),
            if self.demand() > 20.0 + 1e-9 {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &format!(
                "Rack asks {} kW; the hall allows 20 kW",
                tidy(self.demand(), 1)
            ),
        );
        svg.text(
            (8.0, 256.0),
            if s.live[0] {
                "lf-small"
            } else {
                "lf-small lf-bad"
            },
            &Self::feed_text(&s, 0),
        );
        svg.text(
            (8.0, 274.0),
            if s.live[1] {
                "lf-small"
            } else {
                "lf-small lf-bad"
            },
            &Self::feed_text(&s, 1),
        );
        svg.text(
            (8.0, 296.0),
            if any {
                "lf-small lf-bold"
            } else {
                "lf-small lf-bold lf-bad"
            },
            &if any {
                format!("{} of {} nodes up", Self::up_count(&s), self.nodes)
            } else {
                "The rack is dark".to_owned()
            },
        );
        svg.text(
            (8.0, 318.0),
            "lf-tiny lf-muted",
            "One feed: 22.2 kVA, 21.1 kW at a power factor of 0.95 (the model's).",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("topo", "Redundancy", &TOPOS, self.topo),
            slider(
                "nodes",
                "Nodes",
                (1.0, 8.0, 1.0),
                f64::from(self.nodes),
                self.nodes.to_string(),
            ),
            slider(
                "kw",
                "Each node draws",
                (3.0, 6.0, 0.5),
                self.node_kw(),
                format!("{} kW", tidy(self.node_kw(), 1)),
            ),
            button("reset", "Close breakers, repair all", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("topo") {
            self.topo = i.min(2);
        }
        if let Some(v) = action.set("nodes") {
            self.nodes = stop(v, 1, 8);
        }
        if let Some(v) = action.set("kw") {
            self.half_kw = stop(v * 2.0, 6, 12);
        }
        if action.pressed() == Some("reset") {
            self.hand = [false; 2];
            self.ups = [false; 2];
            self.pulled = [false; 4];
        }
        if let Action::Hit(id) = action
            && let Some((part, i)) = id.split_once(':')
            && let Ok(i) = i.parse::<usize>()
        {
            match part {
                "brk" if i < 2 => self.hand[i] = !self.hand[i],
                "ups" if i < 2 && !(self.topo == 0 && i == 1) => self.ups[i] = !self.ups[i],
                "psu" if i < 4 => self.pulled[i] = !self.pulled[i],
                _ => {}
            }
        }
    }

    fn readout(&self) -> String {
        let s = self.settle();
        format!(
            "In {}, {} at {} kW and the switches ask {} kW, {} kW a feed with both on; {}; {}; {}.",
            TOPOS[self.topo],
            if self.nodes == 1 {
                "1 node".to_owned()
            } else {
                format!("{} nodes", self.nodes)
            },
            tidy(self.node_kw(), 1),
            tidy(self.demand(), 1),
            tidy(self.demand() / 2.0, 1),
            Self::feed_text(&s, 0),
            Self::feed_text(&s, 1),
            if s.live[0] || s.live[1] {
                format!("{} of {} nodes are up", Self::up_count(&s), self.nodes)
            } else {
                "the rack is dark".to_owned()
            },
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let s = self.settle();
        let count = |b: &[bool]| b.iter().filter(|x| **x).count() as f64;
        all_wanted(goal, |key, want| match key {
            "hand" => is(want, count(&self.hand)),
            "ups" => is(want, count(&self.ups)),
            "pulled" => is(want, count(&self.pulled)),
            "fine" => flag(want, self.fine()),
            "dark" => flag(want, !s.live[0] && !s.live[1]),
            "live" => is(want, count(&s.live)),
            "node1" => flag(want, s.up.first().copied().unwrap_or(false)),
            "others" => flag(want, s.up.iter().skip(1).all(|u| *u)),
            "nodes" => is(want, f64::from(self.nodes)),
            _ => false,
        })
    }
}

// The hall's PUE: pwr-pue.

/// The IT load, kW, all year.
const IT_KW: f64 = 1000.0;
const HOURS: f64 = 8760.0;
/// Heat reuse: the share of the IT's heat captured, and the heat pumps'
/// coefficient of performance (the model's).
const CAPTURE: f64 = 0.6;
const COP: f64 = 4.0;

/// A hall's energy over a year.
#[derive(Clone, Debug)]
pub struct Pue {
    cooling: u32,
    /// UPS efficiency in tenths of a percent.
    ups: u32,
    other: u32,
    reuse: bool,
}

impl Pue {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cooling: stop(spec.number("cooling", 10.0), 1, 40),
            ups: stop(spec.number("ups", 960.0) / 5.0, 180, 198) * 5,
            other: stop(spec.number("other", 2.0), 0, 5),
            reuse: spec.flag("reuse"),
        }
    }

    /// Each part of the facility's energy as a share of the IT's: IT,
    /// cooling, UPS losses, the rest, heat pumps.
    fn parts(&self) -> [f64; 5] {
        [
            1.0,
            f64::from(self.cooling) / 100.0,
            1000.0 / f64::from(self.ups) - 1.0,
            f64::from(self.other) / 100.0,
            if self.reuse {
                CAPTURE / (COP - 1.0)
            } else {
                0.0
            },
        ]
    }

    fn pue(&self) -> f64 {
        self.parts().iter().sum()
    }

    /// Heat delivered, as a share of the IT's energy.
    fn heat(&self) -> f64 {
        if self.reuse {
            CAPTURE + CAPTURE / (COP - 1.0)
        } else {
            0.0
        }
    }

    fn erf(&self) -> f64 {
        self.heat() / self.pue()
    }

    fn mwh(share: f64) -> f64 {
        share * IT_KW * HOURS / 1000.0
    }
}

impl Figure for Pue {
    fn size(&self) -> (u32, u32) {
        (400, 260)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let names = [
            "IT",
            "Cooling",
            "UPS losses",
            "Lighting, rest",
            "Heat pumps",
        ];
        let parts = self.parts();
        let scale = 384.0 / 1.7;
        svg.text((8.0, 14.0), "lf-small lf-bold", "Facility energy a year");
        let mut x = 8.0;
        for (i, p) in parts.iter().enumerate() {
            let w = (p * scale).min(392.0 - x);
            if w > 0.0 {
                svg.rect((x, 22.0, w.max(0.5), 22.0), 0.0, &format!("lf-c{}", i + 1));
            }
            x += w;
        }
        for (i, (name, p)) in names.iter().zip(parts.iter()).enumerate() {
            let lx = 8.0 + (i % 2) as f64 * 196.0;
            let ly = 66.0 + (i / 2) as f64 * 18.0;
            svg.rect((lx, ly - 9.0, 10.0, 10.0), 2.0, &format!("lf-c{}", i + 1));
            svg.text(
                (lx + 16.0, ly),
                "lf-small",
                &format!("{name} {} MWh", whole(Self::mwh(*p))),
            );
        }
        svg.text((8.0, 136.0), "lf-small lf-bold", "Heat delivered a year");
        if self.heat() > 0.0 {
            svg.rect((8.0, 144.0, self.heat() * scale, 16.0), 0.0, "lf-fill-good");
        } else {
            svg.rect((8.0, 144.0, 384.0, 16.0), 0.0, "lf-box");
        }
        svg.text(
            (8.0, 178.0),
            "lf-small",
            &format!("{} MWh", whole(Self::mwh(self.heat()))),
        );
        svg.text(
            (8.0, 206.0),
            "lf-big",
            &format!("PUE {}", tidy(self.pue(), 2)),
        );
        svg.text(
            (200.0, 206.0),
            "lf-big",
            &format!("ERF {}", tidy(self.erf(), 2)),
        );
        svg.text(
            (8.0, 232.0),
            "lf-tiny lf-muted",
            "PUE = facility energy / IT energy; ERF = heat reused / facility energy.",
        );
        svg.text(
            (8.0, 250.0),
            "lf-tiny lf-muted",
            "IT load 1 MW all year; heat pumps' COP 4, 60% of the heat captured (the model's).",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cooling",
                "Cooling, % of IT",
                (1.0, 40.0, 1.0),
                f64::from(self.cooling),
                format!("{}%", self.cooling),
            ),
            slider(
                "ups",
                "UPS efficiency",
                (900.0, 990.0, 5.0),
                f64::from(self.ups),
                format!("{}.{}%", self.ups / 10, self.ups % 10),
            ),
            slider(
                "other",
                "Lighting and the rest, % of IT",
                (0.0, 5.0, 1.0),
                f64::from(self.other),
                format!("{}%", self.other),
            ),
            toggle("reuse", "Heat reuse with heat pumps", self.reuse),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("cooling") {
            self.cooling = stop(v, 1, 40);
        }
        if let Some(v) = action.set("ups") {
            self.ups = stop(v / 5.0, 180, 198) * 5;
        }
        if let Some(v) = action.set("other") {
            self.other = stop(v, 0, 5);
        }
        if action.pressed() == Some("reuse") {
            self.reuse = !self.reuse;
        }
    }

    fn readout(&self) -> String {
        let p = self.parts();
        format!(
            "With cooling at {}% of the IT's energy, the UPS at {}.{}% and the rest at {}%{}, the hall uses {} MWh a year for {} MWh of IT: PUE {}, and it delivers {} MWh of heat, an ERF of {}.",
            self.cooling,
            self.ups / 10,
            self.ups % 10,
            self.other,
            if self.reuse {
                format!(", and heat pumps taking {} MWh", whole(Self::mwh(p[4])))
            } else {
                String::new()
            },
            whole(Self::mwh(self.pue())),
            whole(Self::mwh(1.0)),
            tidy(self.pue(), 2),
            whole(Self::mwh(self.heat())),
            tidy(self.erf(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "reuse" => flag(want, self.reuse),
            "pue" => want
                .parse::<f64>()
                .is_ok_and(|w| (self.pue() - w).abs() < 0.005),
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
    #[allow(clippy::cast_precision_loss)]
    fn the_numbers_of_the_text() {
        // The grid.
        assert_eq!(tidy(400.0 / 3_f64.sqrt(), 1), "230.9");
        // The chain.
        let c = Chain::new(&fig("pwr-chain"));
        assert_eq!(tidy(c.end() * 100.0, 1), "82.6");
        assert_eq!(tidy(c.end() * 100.0, 3), "82.555");
        let lost = c.lost();
        assert_eq!(tidy(lost[0], 2), "1");
        assert_eq!(tidy(lost[1], 2), "2.97");
        assert_eq!(tidy(lost[4], 1), "9.2");
        assert_eq!(tidy(c.end() / 0.9 * 0.95 * 100.0, 1), "87.1");
        assert_eq!(tidy((c.end() / 0.9 * 0.95 - c.end()) * 100.0, 1), "4.6");
        assert_eq!(tidy(c.end() / 0.97 * 0.99 * 100.0, 1), "84.3");
        assert_eq!(tidy(c.end() / 0.96 * 0.965 * 100.0, 1), "83");
        assert_eq!(tidy(0.8 / c.end(), 3), "0.969");
        assert_eq!(tidy(0.97 * 0.8 / c.end(), 3), "0.94");
        assert_eq!(tidy(0.96 * 0.8 / c.end(), 3), "0.93");
        assert_eq!(tidy(0.9 * 0.8 / c.end() * 100.0, 1), "87.2");
        assert_eq!(tidy(c.end() / 0.9 * 0.87 * 100.0, 1), "79.8");
        assert_eq!(tidy(c.end() / 0.9 * 0.875 * 100.0, 1), "80.3");
        // 48 V.
        assert_eq!(tidy(1000.0 / 12.0, 1), "83.3");
        assert_eq!(tidy(1000.0 / 48.0, 1), "20.8");
        assert_eq!(tidy((48.0_f64 / 12.0).powi(2), 0), "16");
        assert_eq!(tidy(250.0_f64.powi(2) * 200e-6, 1), "12.5");
        assert_eq!(tidy(1000.0_f64.powi(2) * 200e-6, 0), "200");
        assert_eq!(tidy(700.0 / 0.8, 0), "875");
        assert_eq!(6 * 3, 18);
        assert_eq!(5 * 3, 15);
        // Feeds.
        assert_eq!(tidy(230.0 * 16.0 / 1000.0, 2), "3.68");
        assert_eq!(tidy(230.0 * 32.0 / 1000.0, 2), "7.36");
        assert_eq!(tidy(three_phase_kva(400.0, 32.0), 1), "22.2");
        assert_eq!(
            whole(three_phase_kva(400.0, 32.0) * 1000.0),
            "22\u{202f}170"
        );
        assert_eq!(tidy(three_phase_kva(380.0, 32.0), 1), "21.1");
        assert_eq!(tidy(three_phase_kva(415.0, 32.0), 1), "23");
        assert_eq!(tidy(feed_kw(), 1), "21.1");
        assert_eq!(tidy(400.0 * 32.0 / 1000.0, 1), "12.8");
        assert_eq!(tidy(3.0 * 400.0 * 32.0 / 1000.0, 1), "38.4");
        assert_eq!(tidy(three_phase_kva(400.0, 32.0) * 0.8, 1), "17.7");
        assert_eq!(tidy(2.0 * feed_kw(), 1), "42.1");
        assert_eq!(tidy(phase_amps(12.5), 0), "19");
        assert_eq!(tidy(phase_amps(25.0), 1), "38");
        assert_eq!(tidy(c.end() / 0.97 * 0.944 * 100.0, 1), "80.3");
        assert_eq!(tidy(c.end() / 0.96 * 0.934 * 100.0, 1), "80.3");
        assert_eq!(tidy(phase_amps(21.0), 1), "31.9");
        assert_eq!(tidy(phase_amps(25.0) / FEED_A, 2), "1.19");
        assert_eq!(tidy(8.0 * 5.0 + SWITCH_KW, 0), "41");
        assert_eq!(tidy((feed_kw() - 21.0) * 1000.0, 0), "62");
        assert_eq!(tidy(21.0 / feed_kw() * 100.0, 1), "99.7");
        assert_eq!(tidy(12.5 / feed_kw() * 100.0, 0), "59");
        // Lesson 2's machines on one feed.
        assert_eq!(tidy(6.0 * 3.2, 1), "19.2");
        assert_eq!(tidy(2.0 * NODE_PSU_KW, 1), "5.2");
        assert_eq!(tidy(3.0 * NODE_PSU_KW, 1), "7.8");
        assert_eq!(4 * 33, 132);
        assert_eq!(tidy(4.0 * 4.0 + SWITCH_KW, 0), "17");
        assert_eq!(tidy(3.0 * 4.0 + SWITCH_KW, 0), "13");
        assert_eq!(tidy(1.0 / NODE_PSU_KW * 100.0, 0), "38");
        // The curve.
        assert_eq!(tidy(psu_loss_w(0.05), 1), "28.9");
        assert_eq!(tidy(psu_eff(0.25) * 100.0, 1), "94.3");
        assert_eq!(tidy(1600.0 / 2600.0 * 100.0, 0), "62");
        // RAPL on laptopthree (Run 18).
        let pkg_j = (15_475_050_654_u64 - 15_177_161_524) as f64 / 1e6;
        assert_eq!(15_475_050_654_u64 - 15_177_161_524, 297_889_130);
        assert_eq!(tidy(pkg_j, 1), "297.9");
        assert_eq!(tidy(pkg_j / 7.232_209_066, 1), "41.2");
        assert_eq!(tidy(7.232_209_066, 2), "7.23");
        let core = (7_889_905_033_u64 - 7_596_560_020) as f64 / 1e6 / 7.232_209_066;
        let dram = (6_003_431_164_u64 - 6_001_279_863) as f64 / 1e6 / 7.232_209_066;
        let psys = (36_870_665_986_u64 - 36_447_443_925) as f64 / 1e6 / 7.232_209_066;
        assert_eq!(tidy(core, 1), "40.6");
        assert_eq!(tidy(dram, 2), "0.3");
        assert_eq!(tidy(psys, 1), "58.5");
        assert_eq!(tidy(pkg_j / 7.232_209_066 + core + dram, 1), "82");
        assert_eq!(tidy(pkg_j / 7.232_209_066 + dram, 1), "41.5");
        let idle = (15_124_127_175_u64 - 15_121_112_168) as f64 / 1e6 / 5.080_503_005;
        assert_eq!(tidy(idle, 2), "0.59");
        // laptopone and laptoptwo.
        let one_idle = (36_342_886_652_u64 - 36_335_437_361) as f64 / 1e6 / 5.051_263_976;
        let one_load = (36_612_648_077_u64 - 36_379_274_327) as f64 / 1e6 / 7.092_904_745;
        assert_eq!(tidy(one_idle, 2), "1.47");
        assert_eq!(tidy(one_load, 1), "32.9");
        let two_idle = (33_128_641_020_u64 - 33_119_164_909) as f64 / 1e6 / 5.080_494_753;
        let two_load = (33_369_766_135_u64 - 33_159_588_512) as f64 / 1e6 / 7.257_053_311;
        assert_eq!(tidy(two_idle, 2), "1.87");
        assert_eq!(tidy(two_load, 1), "29");
        let psys2_idle = (205_313_520_233_u64 - 205_256_211_115) as f64 / 1e6 / 5.080_494_753;
        let psys2_load = (205_410_570_705_u64 - 205_328_118_828) as f64 / 1e6 / 7.257_053_311;
        assert_eq!(tidy(psys2_idle, 2), "11.28");
        assert_eq!(tidy(psys2_load, 2), "11.36");
        // PUE.
        assert_eq!(tidy(meters_pue(), 2), "1.19");
        assert_eq!(whole(METERS.iter().sum::<f64>()), "26\u{202f}061");
        assert_eq!(tidy(METERS[0] / 8760.0, 1), "2.5");
        assert_eq!(
            tidy((METERS.iter().sum::<f64>() - 4000.0) / METERS[0], 2),
            "1.01"
        );
        assert_eq!(
            tidy((METERS[1] + METERS[2] + METERS[3]) / METERS[0], 2),
            "0.19"
        );
        assert_eq!(tidy(CAPTURE / (COP - 1.0), 2), "0.2");
    }

    #[test]
    fn the_chain_takes_its_controls() {
        let mut c = Chain::new(&fig("pwr-chain"));
        assert!(c.draw().contains("Chips 82.6 kW"));
        assert!(c.readout().contains("82.56 kW reach the chips (82.6%)"));
        c.act(&hit("stage:4"));
        assert_eq!(c.stage, 4);
        c.act(&set("eff", 951.0));
        assert_eq!(c.eff[4], 950);
        c.act(&set("eff", 2000.0));
        assert_eq!(c.eff[4], 950);
        c.act(&choose("stage", 2));
        c.act(&set("eff", 983.4));
        assert_eq!(c.eff[2], 983);
        assert_eq!(c.changed(), 2);
        assert!(c.draw().contains("2 stages changed"));
        c.act(&press("reset"));
        assert_eq!(c.changed(), 0);
    }

    /// Every single-stage change: which reach each goal.
    fn single_changes(goal: &str) -> Vec<(usize, u32)> {
        let mut hits = Vec::new();
        for (i, s) in STAGES.iter().enumerate() {
            let mut v = s.3;
            while v <= s.4 {
                let mut c = Chain::new(&fig("pwr-chain"));
                c.act(&choose("stage", i));
                c.act(&set("eff", f64::from(v)));
                if c.reached(goal) {
                    hits.push((i, v));
                }
                v += s.5;
            }
        }
        hits
    }

    #[test]
    fn the_vrm_is_worth_most() {
        let goal = "changed=1&e2e_at_least=87.1";
        assert!(!Chain::new(&fig("pwr-chain")).reached(goal));
        assert_eq!(single_changes(goal), vec![(4, 950)]);
    }

    #[test]
    fn eighty_by_the_ups_or_the_psu() {
        let goal = "changed=1&near80=1";
        assert!(!Chain::new(&fig("pwr-chain")).reached(goal));
        assert_eq!(single_changes(goal), vec![(1, 940), (3, 930)]);
        // Two changes never count.
        let mut c = Chain::new(&fig("pwr-chain"));
        c.act(&set("eff", 940.0));
        c.act(&choose("stage", 0));
        c.act(&set("eff", 985.0));
        assert!(!c.reached(goal));
    }

    #[test]
    fn standby_wins_up_to_1600_w() {
        let goal = "standby_better=1&highest=1";
        let mut f = Curve::new(&fig("pwr-curve"));
        assert!(!f.reached(goal));
        assert!(f.readout().contains("standby saves"));
        let mut hits = Vec::new();
        for step in 2..=52 {
            f.act(&set("load", f64::from(step * 50)));
            if f.reached(goal) {
                hits.push(f.load);
            }
        }
        assert_eq!(hits, vec![1600]);
        assert_eq!(tidy(Curve::standby_loss(1600), 1), "86.9");
        assert_eq!(tidy(Curve::shared_loss(1600), 1), "89.2");
        assert_eq!(tidy(Curve::standby_loss(1650), 1), "93.2");
        assert_eq!(tidy(Curve::shared_loss(1650), 1), "90.8");
        // The model node's 1 kW a supply: a pair at 2 000 W, where sharing wins.
        assert_eq!(tidy(Curve::shared_loss(2000), 1), "100.2");
        assert_eq!(tidy(Curve::standby_loss(2000), 1), "143.4");
        assert_eq!(
            tidy(Curve::standby_loss(2000) - Curve::shared_loss(2000), 0),
            "43"
        );
        assert!(!Curve::standby_better_at(2000));
        // Standby wins everywhere below, sharing everywhere above.
        assert!((2..=32).all(|s| Curve::standby_better_at(s * 50)));
        assert!((33..=52).all(|s| !Curve::standby_better_at(s * 50)));
        f.act(&set("load", 2600.0));
        assert!(f.draw().contains("Sharing saves"));
        f.act(&choose("mode", 1));
        assert!(f.readout().contains("standby arrangement"));
        // The curve meets its points.
        for (x, e) in CURVE {
            assert!((psu_eff(x) - e).abs() < 1e-12);
        }
    }

    #[test]
    fn lesson_twos_rack_rides_through_a_lost_feed() {
        let mut f = Feeds::new(&fig("pwr-feeds"));
        let s = f.settle();
        assert_eq!(s.live, [true, true]);
        assert_eq!(tidy(s.kw[0], 1), "8.5");
        assert!(f.draw().contains("Feed A: 8.5 kW, 12.9 A a phase of 32"));
        f.act(&hit("brk:0"));
        let s = f.settle();
        assert_eq!(s.live, [false, true]);
        assert_eq!(tidy(s.kw[1], 1), "17");
        assert_eq!(tidy(phase_amps(17.0), 1), "25.8");
        assert_eq!(Feeds::up_count(&s), 4);
        // Five nodes at 4 kW survive, by little.
        f.act(&set("nodes", 5.0));
        assert!(f.settle().live[1]);
        assert!(f.draw().contains("31.9 A"));
        f.act(&set("nodes", 6.0));
        assert!(f.reached("hand=1&ups=0&pulled=0&fine=1&dark=1"));
        assert!(f.draw().contains("The rack is dark"));
        assert!(f.draw().contains("Feed B breaker: overload"));
    }

    #[test]
    fn dark_needs_more_than_one_feed() {
        let goal = "hand=1&ups=0&pulled=0&fine=1&dark=1";
        assert!(!Feeds::new(&fig("pwr-feeds")).reached(goal));
        let mut biggest = 0.0_f64;
        let mut not_dark = 0;
        // Over every setting: dark after one trip exactly when the rack
        // asks more than one feed carries and no more than two.
        for topo in 0..3 {
            for nodes in 1..=8 {
                for half in 6..=12 {
                    let mut f = Feeds::new(&fig("pwr-feeds"));
                    f.act(&choose("topo", topo));
                    f.act(&set("nodes", f64::from(nodes)));
                    f.act(&set("kw", f64::from(half) / 2.0));
                    let demand = f.demand();
                    let healthy = f.settle();
                    assert_eq!(healthy.live, [demand <= 2.0 * feed_kw() + 1e-9; 2]);
                    f.act(&hit("brk:1"));
                    let dark = f.reached(goal);
                    let node_kw = f64::from(half) / 2.0;
                    // A node over 5.2 kW cannot ride on one feed: the
                    // nodes drop and the switches alone stay on.
                    let one_feed = if node_kw > 2.0 * NODE_PSU_KW {
                        SWITCH_KW
                    } else {
                        demand
                    };
                    assert_eq!(
                        dark,
                        one_feed > feed_kw() && demand <= 2.0 * feed_kw() + 1e-9,
                        "{topo} {nodes} {half}"
                    );
                    if dark {
                        assert!(half <= 10, "dark only with nodes at 5 kW or less");
                        biggest = biggest.max(demand);
                    } else if half > 10 && demand > feed_kw() && f.fine() {
                        // Nodes at 5.5 or 6 kW drop; the switches stay up.
                        assert!(f.settle().live[0]);
                        assert_eq!(Feeds::up_count(&f.settle()), 0);
                        not_dark += 1;
                    }
                }
            }
        }
        // The largest dark rack is 8 × 5 + 1 kW; seven racks a topology
        // (5.5 kW at 4 to 7 nodes, 6 kW at 4 to 6) look fine and stay lit.
        assert_eq!(tidy(biggest, 1), "41");
        assert_eq!(not_dark, 21);
    }

    #[test]
    fn one_pulled_psu_and_the_other_feed() {
        let goal = "pulled=1&live=1&node1=0&others=1";
        let mut f = Feeds::new(&fig("pwr-feeds"));
        assert!(!f.reached(goal));
        f.act(&hit("psu:0"));
        assert!(!f.reached(goal));
        assert!(f.settle().up[0]);
        f.act(&hit("brk:1"));
        assert!(f.reached(goal));
        assert_eq!(tidy(f.settle().kw[0], 1), "13");
        assert!(f.draw().contains("Node 1, 4 kW: down"));
        // The same side keeps node 1 up.
        f.act(&press("reset"));
        f.act(&hit("psu:0"));
        f.act(&hit("brk:0"));
        assert!(!f.reached(goal));
        assert!(f.settle().up[0]);
        // A failed UPS 2 in 2N does the same as breaker B.
        f.act(&press("reset"));
        f.act(&hit("psu:1"));
        f.act(&hit("ups:1"));
        assert!(f.reached(goal));
        // Every single pull and single lost feed: exactly the opposite pairs.
        let mut hits = Vec::new();
        for p in 0..4 {
            for b in 0..2 {
                let mut g = Feeds::new(&fig("pwr-feeds"));
                g.act(&hit(&format!("psu:{p}")));
                g.act(&hit(&format!("brk:{b}")));
                if g.reached(goal) {
                    hits.push((p, b));
                }
            }
        }
        assert_eq!(hits, vec![(0, 1), (1, 1), (2, 0), (3, 0)]);
    }

    #[test]
    fn the_topologies_differ_on_a_failed_ups() {
        for (topo, both_live) in [(0, false), (1, true), (2, false)] {
            let mut f = Feeds::new(&fig("pwr-feeds"));
            f.act(&choose("topo", topo));
            f.act(&hit("ups:0"));
            let s = f.settle();
            assert_eq!(s.live[0] && s.live[1], both_live, "{topo}");
            // The rack of four nodes stays up in N+1 and 2N, dark in N.
            assert_eq!(Feeds::up_count(&s) == 4, topo != 0, "{topo}");
        }
        // UPS 2 is not there in N.
        let mut f = Feeds::new(&fig("pwr-feeds").set("topo", 0));
        f.act(&hit("ups:1"));
        assert!(!f.ups[1]);
        assert!(f.draw().contains("UPS 2 (not in N)"));
        assert!(f.readout().contains("In N, 4 nodes at 4 kW"));
    }

    #[test]
    fn lumi_numbers_from_the_hall() {
        let goal = "reuse=1&pue=1.24";
        let mut f = Pue::new(&fig("pwr-pue"));
        assert!(!f.reached(goal));
        assert_eq!(tidy(f.pue(), 2), "1.16");
        assert!(f.draw().contains("PUE 1.16"));
        f.act(&set("cooling", 2.0));
        f.act(&set("ups", 990.0));
        f.act(&set("other", 1.0));
        assert!(f.reached("reuse=0&pue=1.04"));
        f.act(&press("reuse"));
        assert!(f.reached(goal));
        assert_eq!(tidy(f.erf(), 2), "0.65");
        assert_eq!(whole(Pue::mwh(f.heat())), "7\u{202f}008");
        assert!(f.readout().contains("PUE 1.24"));
        // Reuse always adds 0.2 to PUE and never lowers it; the goal holds
        // exactly where the hall without reuse reads 1.04.
        for cooling in 1..=40 {
            for ups in 180..=198 {
                for other in 0..=5 {
                    let mut g = Pue::new(&fig("pwr-pue"));
                    g.act(&set("cooling", f64::from(cooling)));
                    g.act(&set("ups", f64::from(ups * 5)));
                    g.act(&set("other", f64::from(other)));
                    let before = g.pue();
                    g.act(&press("reuse"));
                    assert!((g.pue() - before - 0.2).abs() < 1e-9);
                    assert_eq!(g.reached(goal), (before - 1.04).abs() < 0.005);
                }
            }
        }
        // Cooling alone cannot reach 1.04 at the default UPS and rest.
        for cooling in 1..=40 {
            let mut g = Pue::new(&fig("pwr-pue"));
            g.act(&set("cooling", f64::from(cooling)));
            assert!(!g.reached("reuse=0&pue=1.04"));
        }
    }
}
